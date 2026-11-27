"""tomBinder：PDF のページを画像にして、フォルダに書き出す（自炊した PDF から本を作るため）。

スキャナーが作る PDF は、たいてい1ページにページ全体の画像が1枚入っているので、それをそのまま
取り出す（画質が落ちない）。そうでないページ（文字や図を描いたページ・画像が何枚もあるページ・
回転させたページ・解像度の低い画像のページ）は、300dpi で描いて PNG にする。
OCR エンジン（エンジンパック）の Python で動かす（pypdf と pypdfium2 を使う）。

使い方：python pdf_pages.py --pdf <PDF> --out <フォルダ>
出力：1ページごとに {"done": n, "total": m}、最後に {"out": フォルダ, "pages": m}
"""
import argparse
import json
import os
import sys

RENDER_DPI = 300
MIN_DPI = 100  # 取り出した画像がこれより粗ければ、描き直す


def take_image(page, path_base):
    """ページ全体の画像が1枚だけなら、そのまま書き出す。書き出せたら True"""
    if page.rotation % 360:
        return False
    imgs = page.images
    if len(imgs) != 1:
        return False
    im = imgs[0]
    ext = os.path.splitext(im.name)[1].lower()
    if ext not in (".jpg", ".jpeg", ".png"):
        return False
    width_pt = float(page.mediabox.width)
    if width_pt <= 0 or im.image.size[0] / (width_pt / 72) < MIN_DPI:
        return False
    with open(path_base + (".jpg" if ext == ".jpeg" else ext), "wb") as f:
        f.write(im.data)
    return True


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pdf", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    import pypdfium2 as pdfium
    from pypdf import PdfReader

    os.makedirs(a.out, exist_ok=True)
    reader = PdfReader(a.pdf)
    doc = pdfium.PdfDocument(a.pdf)
    n = len(doc)
    digits = max(4, len(str(n)))
    for i in range(n):
        base = os.path.join(a.out, f"{i + 1:0{digits}d}")
        try:
            done = take_image(reader.pages[i], base)
        except Exception:
            done = False
        if not done:
            doc[i].render(scale=RENDER_DPI / 72).to_pil().save(base + ".png")
        print(json.dumps({"done": i + 1, "total": n}), flush=True)
    print(json.dumps({"out": a.out, "pages": n}, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    try:
        main()
    except Exception as e:  # 画面に出す
        print(json.dumps({"error": str(e)}, ensure_ascii=False), flush=True)
        sys.exit(1)
