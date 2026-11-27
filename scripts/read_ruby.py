"""tomBinder：NDLOCR-Lite の文字認識モデルでルビを読む。

NDLOCR-Lite の ocr.py はルビの位置（BLOCK TYPE="ルビ"）だけを出して文字は読まないので、
ルビの領域を切り抜いて、同じ認識モデル（PARSeq）に通す。
離れたルビが一つの領域にまとまっていることがあるので、空白で区切ってから1つずつ読む。

使い方：python read_ruby.py --src <ndlocr-lite/src> --book <本のフォルダ> [--ids 0001,0002]
出力：1ページ1行のJSON  {"id": "0001", "segments": [{"box": [x, y, w, h], "text": "るび"}]}
"""
import argparse
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

import cv2
import numpy as np

MODEL30 = "parseq-ndl-24x256-30"


def find_model(src):
    d = os.path.join(src, "model")
    for f in sorted(os.listdir(d)):
        if f.startswith(MODEL30) and f.endswith(".onnx"):
            return os.path.join(d, f)
    raise SystemExit(f"認識モデル {MODEL30}*.onnx が見つかりません：{d}")


def segments_of(gray, x, y, w, h):
    """ルビ領域を、縦方向の空白で区切った部分に分ける（画像全体の座標で返す）"""
    H, W = gray.shape
    x0, y0, x1, y1 = max(0, x), max(0, y), min(W, x + w), min(H, y + h)
    crop = gray[y0:y1, x0:x1]
    if crop.size == 0:
        return []
    _, bw = cv2.threshold(crop, 0, 255, cv2.THRESH_BINARY_INV + cv2.THRESH_OTSU)
    ink = (bw > 0).sum(axis=1)
    rows = ink > 0
    if not rows.any():
        return []
    # 一つのルビの中の字間（木乃伊《ミイラ》のように散らして組まれることもある）より広い空白で区切る
    min_gap = max(6, int(round(w * 2.5)))
    segs, start, gap = [], None, 0
    for i, r in enumerate(rows):
        if r:
            if start is None:
                start = i
            gap = 0
            end = i
        elif start is not None:
            gap += 1
            if gap >= min_gap:
                segs.append((start, end))
                start, gap = None, 0
    if start is not None:
        segs.append((start, end))
    out = []
    for s, e in segs:
        if e - s + 1 < max(3, w * 0.3):  # 点のような小さなもの
            continue
        out.append([x0, y0 + s, x1 - x0, e - s + 1])
    return out


def overlap(a, b):
    """小さい方の面積に対する重なりの割合"""
    ix = min(a[0] + a[2], b[0] + b[2]) - max(a[0], b[0])
    iy = min(a[1] + a[3], b[1] + b[3]) - max(a[1], b[1])
    if ix <= 0 or iy <= 0:
        return 0.0
    return ix * iy / max(1, min(a[2] * a[3], b[2] * b[3]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", required=True)
    ap.add_argument("--book", required=True)
    ap.add_argument("--ids", default="")
    a = ap.parse_args()

    sys.path.insert(0, a.src)
    from parseq import PARSEQ  # NDLOCR-Lite の認識器
    from yaml import safe_load

    with open(os.path.join(a.src, "config", "NDLmoji.yaml"), encoding="utf-8") as f:
        charlist = list(safe_load(f)["model"]["charset_train"])
    rec = PARSEQ(model_path=find_model(a.src), charlist=charlist)

    with open(os.path.join(a.book, "project.json"), encoding="utf-8") as f:
        project = json.load(f)
    pages = project["pages"]
    # 画像のフォルダ：対象フォルダの中の本（段階7）は ".."（元の画像）、それまでの本は images/
    images_dir = os.path.normpath(os.path.join(a.book, project.get("images", "images")))
    want = set(filter(None, a.ids.split(",")))
    for p in pages:
        if want and p["id"] not in want:
            continue
        xml_path = os.path.join(a.book, "ocr", p["id"] + ".xml")
        if not os.path.isfile(xml_path):
            continue
        root = ET.parse(xml_path).getroot()
        blocks = [b for b in root.iter("BLOCK") if b.get("TYPE") == "ルビ"]
        result = {"id": p["id"], "segments": []}
        if blocks:
            img = cv2.imdecode(np.fromfile(os.path.join(images_dir, p["image"]), np.uint8), cv2.IMREAD_COLOR)
            if img is None:
                continue
            gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
            seen = []
            for b in blocks:
                x, y, w, h = (int(float(b.get(k, 0))) for k in ("X", "Y", "WIDTH", "HEIGHT"))
                for sx, sy, sw, sh in segments_of(gray, x, y, w, h):
                    # 同じ場所が二重に検出されていれば一度だけ読む
                    if any(overlap([sx, sy, sw, sh], o) > 0.5 for o in seen):
                        continue
                    seen.append([sx, sy, sw, sh])
                    m = 2
                    crop = img[max(0, sy - m): sy + sh + m, max(0, sx - m): sx + sw + m]
                    text = re.sub(r"\s+", "", rec.read(crop))
                    if text:
                        result["segments"].append({"box": [sx, sy, sw, sh], "text": text})
        print(json.dumps(result, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
