"""tomBinder：校正のために、画像を調べる（校正の「読み直しの違い」「・の抜け」「パ行・バ行」「ページの順」。仕様書15章）。

NDLOCR-Lite の文字認識モデル（PARSeq 30／50／100字用）で、ページごとに
- ノンブル（ページ番号）を読む
- パ行・バ行の字を、前後2字ずつの短い切り抜きで読み直し、反対の字（パ ↔ バ）とどちらが確からしいかを比べる
  （行をまるごと読むと、長い行は字が縮んで、濁点と半濁点が見分けられないことがある。ndlocr-lite の課題72）
- 本文の行を広めに切り抜いて読み直す（今の行との違いは、アプリの側で探す）。1字どうしの違いは、パ行・バ行と同じ
  短い切り抜きで比べ、今の字のほうが確からしければ keep に入れる（読み直しのほうの読み違いを、一覧に出さないため）

使い方：python check_image.py --src <ndlocr-lite/src>   （標準入力に JSON）
  入力  {"jobs": [{"id": "0001", "image": "…", "nombre": [x, y, w, h] か null,
                   "lines": [{"box": […], "text": "画像にある字だけの行", "at": [[3, "ボ"]]}],
                   "reads": [{"box": […], "text": "画像にある字だけの行"}]}]}
  出力  1ページごとに1行。{"id": "0001", "nombre": "12", "pb": [[行, 何文字目か, 点]], "reads": [["読み", [何文字目か]]]}
        点は反対の字のほうが確からしいほど大きい（0より大きければ、読み違いらしい）。判定できない字は出さない
        読めない画像のページは {"id": "0001", "error": "…"}
"""
import argparse
import difflib
import json
import re
import sys
import unicodedata

import cv2
import numpy as np

from ndl_models import load_models, read_wide

# 30字用のモデルがこれより強く今の字だと言えば、ほかのモデルには聞かない（速さのため。結果は変わらない）
SURE = -4.0


def load(path):
    """画像を読む（日本語のパスも読めるよう np.fromfile で。読めなければ None）"""
    try:
        return cv2.imdecode(np.fromfile(path, np.uint8), cv2.IMREAD_COLOR)
    except (OSError, cv2.error):
        return None


def read_nombre(rec, img, box):
    """ノンブルの数字（読めなければ空）"""
    x, y, w, h = (int(v) for v in box)
    c = img[max(0, y - 4) : y + h + 4, max(0, x - 4) : x + w + 4]
    if c.size == 0:
        return ""
    if h < w * 2:
        # 横長でない切り抜きは、縦書きとみて90度回される。左右に紙の色の余白を足して横長にする
        paper = int(np.percentile(c, 90))
        c = np.pad(c, ((2, 2), (c.shape[0], c.shape[0]), (0, 0)), constant_values=paper)
    return re.sub(r"[^0-9]", "", unicodedata.normalize("NFKC", rec.read(c) or ""))


def read_scores(rec, c):
    """読んだ文字と、字の位置ごとの確からしさ（対数）"""
    o = rec.session.run(rec.output_names, {rec.input_names[0]: rec.preprocess(c)})[0][0]
    best = o.argmax(1)
    end = np.where(best == 0)[0]
    n = int(end[0]) if end.size else len(best)
    top = o.max(1, keepdims=True)
    lp = o - top - np.log(np.exp(o - top).sum(1, keepdims=True))
    return "".join(rec.charlist[j - 1] for j in best[:n]), lp


def swap_score(recs, index, img, box, text, i, other):
    """text の i 文字目が other（反対の字）らしい点。前後の字が一緒に読めたときだけ数える（なければ None）"""
    x, y, w, h = (int(v) for v in box)
    n = len(text)
    vertical = h >= w
    pos, size = (y, h) if vertical else (x, w)
    u = size / n
    mid = pos + u * (i + 0.5)
    a, b = max(0, int(mid - u * 2.5)), int(mid + u * 2.5)
    c = img[a:b, max(0, x) : x + w] if vertical else img[max(0, y) : y + h, a:b]
    if c.size == 0:
        return None
    now, total, hit = text[i], 0.0, False
    for m in (30, 50, 100):
        t, lp = read_scores(recs[m], c)
        at = [
            j
            for j, z in enumerate(t)
            if z in (now, other)
            and ((j > 0 and i > 0 and t[j - 1] == text[i - 1]) or (j + 1 < len(t) and i + 1 < n and t[j + 1] == text[i + 1]))
        ]
        if len(at) == 1:
            total += float(lp[at[0], index[other]] - lp[at[0], index[now]])
            hit = True
            if m == 30 and total < SURE:
                break
    return total if hit else None


def flat(c):
    """書き方だけの差（全角と半角・ダーシ・引用符・山括弧）をならした字（core/src/differ.rs の flat と同じ見方）"""
    c = unicodedata.normalize("NFKC", c)
    for group in ("―—─–‐-", "〝〟“”\"", "‘’'", "〈<", "〉>", "・·"):
        if c in group:
            return group[0]
    return c


def keeps(recs, index, img, box, text, read):
    """今の行 text と読み直した行 read で違う字のうち、短い切り抜きで見ると今の字のほうが確からしいもの（何文字目か）"""
    out = []
    for op, a, b, c, d in difflib.SequenceMatcher(None, text, read, False).get_opcodes():
        if op != "replace" or b - a != d - c:
            continue
        for i, other in zip(range(a, b), read[c:d]):
            if text[i] in index and other in index and flat(text[i]) != flat(other):
                s = swap_score(recs, index, img, box, text, i, other)
                if s is not None and s <= 0:
                    out.append(i)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True)
    a = ap.parse_args()
    req = json.load(sys.stdin)

    sys.path.insert(0, a.src)
    recs, charlist = load_models(a.src)
    index = {c: j + 1 for j, c in enumerate(charlist)}

    for job in req["jobs"]:
        img = load(job["image"])
        if img is None:
            print(json.dumps({"id": job["id"], "error": "画像を読めません"}, ensure_ascii=False), flush=True)
            continue
        nombre = read_nombre(recs[30], img, job["nombre"]) if job.get("nombre") else ""
        rgb = img[:, :, ::-1]  # ocr.py と同じ色の並びで読む
        pb = []
        for k, ln in enumerate(job["lines"]):
            for i, other in ln["at"]:
                d = swap_score(recs, index, rgb, ln["box"], ln["text"], i, other)
                if d is not None:
                    pb.append([k, i, round(d, 1)])
        reads = []
        for ln in job.get("reads", []):
            t = read_wide(recs, img, ln["box"])
            reads.append([t, keeps(recs, index, rgb, ln["box"], ln["text"], t)])
        print(json.dumps({"id": job["id"], "nombre": nombre, "pb": pb, "reads": reads}, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
