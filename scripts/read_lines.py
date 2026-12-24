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
  "only": "広めに切り抜き" を付けると、その切り抜き方の1通りだけで読む（校正の「括弧の対」。速い）
"""
import argparse
import json
import sys

import cv2
import numpy as np

from ndl_models import cascade, clean, crop, guess_chars, load_models


def enhance(c):
    """薄い字・かすれた字のために、明るさをそろえて白黒をはっきりさせる"""
    g = cv2.cvtColor(c, cv2.COLOR_BGR2GRAY)
    g = cv2.createCLAHE(clipLimit=2.0, tileGridSize=(4, 4)).apply(g)
    _, bw = cv2.threshold(g, 0, 255, cv2.THRESH_BINARY + cv2.THRESH_OTSU)
    return cv2.cvtColor(bw, cv2.COLOR_GRAY2BGR)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True)
    a = ap.parse_args()
    req = json.load(sys.stdin)

    sys.path.insert(0, a.src)
    recs, _ = load_models(a.src)

    if "jobs" in req:
        jobs = req["jobs"]
        res = []
        for k, job in enumerate(jobs):
            img = load(job["image"])
            if img is None:
                res.append({"id": job.get("id"), "error": "画像を読めません：" + job["image"]})
            else:
                res.append({"id": job.get("id"), "results": read_lines(recs, img, job["lines"], job.get("only"))})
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


def read_lines(recs, img, lines, only=None):
    out = []
    for ln in lines:
        x, y, w, h = (int(v) for v in ln["box"])
        chars = guess_chars(w, h)
        wide = crop(img, x, y, w, h, along=0.6, across=0.12)
        plain = crop(img, x, y, w, h)
        tries = [
            ("そのまま", plain, False),
            ("広めに切り抜き", wide, False),  # ndl_models.read_wide と同じ読み
            ("白黒にして", plain, True),
            ("広めに切り抜き・白黒", wide, True),
        ]
        cands, seen = [], set()
        for how, c, bw in tries:
            if c is None or c.size == 0 or (only and how != only):
                continue
            if bw:
                c = enhance(c)
            t = cascade(recs, c, chars)
            if t and t not in seen:
                seen.add(t)
                cands.append({"text": t, "how": how})
        # 100字用のモデルにも聞く（短い行を長い行のモデルで読むと直ることがある）
        if plain is not None and plain.size and not only:
            t = clean(recs[100].read(plain))
            if t and t not in seen:
                cands.append({"text": t, "how": "100字用モデル"})
        out.append({"key": ln.get("key"), "candidates": cands})
    return out


if __name__ == "__main__":
    main()
