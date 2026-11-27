"""tomBinder：行を読み直す（段階6）。

対照編集で選んだ行の枠を切り抜き、NDLOCR-Lite の文字認識モデル（PARSeq 30／50／100字用）で読む。
ocr.py と同じ切り抜き方では同じ結果になるので、切り抜き方と画像の整え方を変えた数通りで読み、
違う読みを候補として返す。

使い方：python read_lines.py --src <ndlocr-lite/src>   （標準入力に JSON）
  入力  {"image": "<画像のパス>", "lines": [{"key": 3, "box": [x, y, w, h]}]}
  出力  {"results": [{"key": 3, "candidates": [{"text": "…", "how": "広めに切り抜き"}]}]}
候補は「そのまま」（ocr.py とほぼ同じ読み）が先頭。同じ読みは1つにまとめる

まとめて読み直す（2026-11-14。「読み直す」の印の行を、モデルを一度だけ読み込んで読む）：
  入力  {"jobs": [{"id": "0001", "image": "…", "lines": [{"key": 3, "box": […]}]}]}
  出力  1ページ読むごとに {"done": 1, "total": 5} の行、最後に {"jobs": [{"id": "0001", "results": […]}]}
        読めない画像のページは {"id": "0001", "error": "…"}
"""
import argparse
import json
import os
import re
import sys

import cv2
import numpy as np

MODELS = {30: "parseq-ndl-24x256-30", 50: "parseq-ndl-24x384-50", 100: "parseq-ndl-24x768-100"}


def find_model(src, prefix):
    d = os.path.join(src, "model")
    for f in sorted(os.listdir(d)):
        if f.startswith(prefix) and f.endswith(".onnx"):
            return os.path.join(d, f)
    raise SystemExit(f"認識モデル {prefix}*.onnx が見つかりません：{d}")


def crop(img, x, y, w, h, along=0.0, across=0.0):
    """枠を切り抜く。along：行の方向に字の幅の何倍広げるか、across：行と直角の方向に行幅の何倍広げるか"""
    H, W = img.shape[:2]
    vertical = h >= w
    size = w if vertical else h  # 字の大きさの目安＝行の幅
    if vertical:
        dx, dy = int(round(w * across)), int(round(size * along))
    else:
        dx, dy = int(round(size * along)), int(round(h * across))
    x0, y0 = max(0, x - dx), max(0, y - dy)
    x1, y1 = min(W, x + w + dx), min(H, y + h + dy)
    if x1 <= x0 or y1 <= y0:
        return None
    return img[y0:y1, x0:x1]


def enhance(c):
    """薄い字・かすれた字のために、明るさをそろえて白黒をはっきりさせる"""
    g = cv2.cvtColor(c, cv2.COLOR_BGR2GRAY)
    g = cv2.createCLAHE(clipLimit=2.0, tileGridSize=(4, 4)).apply(g)
    _, bw = cv2.threshold(g, 0, 255, cv2.THRESH_BINARY + cv2.THRESH_OTSU)
    return cv2.cvtColor(bw, cv2.COLOR_GRAY2BGR)


def clean(s):
    return re.sub(r"\s+", "", s or "")


def guess_chars(w, h):
    """枠の形から字数を見積もる（縦書きは高さ÷幅）"""
    return max(h, w) / max(1, min(h, w))


def cascade(recs, c, chars):
    """見積もった字数に合うモデルから読み、ocr.py と同じく字数が多ければ大きいモデルに回す。
    （30字用のモデルに長い行を読ませると、字を落として短く返すことがある）"""
    n = 30 if chars <= 22 else 50 if chars <= 40 else 100
    t = clean(recs[n].read(c))
    if n == 30 and len(t) >= 25:
        n, t = 50, clean(recs[50].read(c))
    if n == 50 and len(t) >= 45:
        t = clean(recs[100].read(c))
    return t


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True)
    a = ap.parse_args()
    req = json.load(sys.stdin)

    sys.path.insert(0, a.src)
    from parseq import PARSEQ  # NDLOCR-Lite の認識器
    from yaml import safe_load

    with open(os.path.join(a.src, "config", "NDLmoji.yaml"), encoding="utf-8") as f:
        charlist = list(safe_load(f)["model"]["charset_train"])
    recs = {n: PARSEQ(model_path=find_model(a.src, p), charlist=charlist) for n, p in MODELS.items()}

    if "jobs" in req:
        jobs = req["jobs"]
        res = []
        for k, job in enumerate(jobs):
            img = load(job["image"])
            if img is None:
                res.append({"id": job.get("id"), "error": "画像を読めません：" + job["image"]})
            else:
                res.append({"id": job.get("id"), "results": read_lines(recs, img, job["lines"])})
            print(json.dumps({"done": k + 1, "total": len(jobs)}), flush=True)
        print(json.dumps({"jobs": res}, ensure_ascii=False), flush=True)
        return

    img = load(req["image"])
    if img is None:
        raise SystemExit("画像を読めません：" + req["image"])
    print(json.dumps({"results": read_lines(recs, img, req["lines"])}, ensure_ascii=False), flush=True)


def load(path):
    """画像を読む（日本語のパスも読めるよう np.fromfile で。読めなければ None）"""
    try:
        return cv2.imdecode(np.fromfile(path, np.uint8), cv2.IMREAD_COLOR)
    except OSError:
        return None


def read_lines(recs, img, lines):
    out = []
    for ln in lines:
        x, y, w, h = (int(v) for v in ln["box"])
        chars = guess_chars(w, h)
        wide = crop(img, x, y, w, h, along=0.6, across=0.12)
        plain = crop(img, x, y, w, h)
        tries = [
            ("そのまま", plain, False),
            ("広めに切り抜き", wide, False),
            ("白黒にして", plain, True),
            ("広めに切り抜き・白黒", wide, True),
        ]
        cands, seen = [], set()
        for how, c, bw in tries:
            if c is None or c.size == 0:
                continue
            if bw:
                c = enhance(c)
            t = cascade(recs, c, chars)
            if t and t not in seen:
                seen.add(t)
                cands.append({"text": t, "how": how})
        # 100字用のモデルにも聞く（短い行を長い行のモデルで読むと直ることがある）
        if plain is not None and plain.size:
            t = clean(recs[100].read(plain))
            if t and t not in seen:
                cands.append({"text": t, "how": "100字用モデル"})
        out.append({"key": ln.get("key"), "candidates": cands})
    return out


if __name__ == "__main__":
    main()
