#!/usr/bin/env python3
"""マニュアルの画面写真用の「試しの本」を作る。

作り物の文章を縦書きの画像（1ページ＝1枚）にして、
samples/[見本太郎] 灯台の手紙/ に 0001.png… として書き出す。
書籍の本文を写さずに画面写真を撮るためのもの（文章はこのスクリプトのために作ったもの）。

  python3 scripts/make_sample_book.py

Pillow（pip install pillow）と、macOS のヒラギノ明朝が要る。
"""
import os
import re
import sys

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(HERE, "samples", "[見本太郎] 灯台の手紙")
FONT = "/System/Library/Fonts/ヒラギノ明朝 ProN.ttc"

W, H = 1240, 1754          # A5 くらいの縦長
FS = 38                    # 本文の字の大きさ
RS = 17                    # ルビの字の大きさ
TOP, BOTTOM = 190, 170     # 天・地のあき
RIGHT, LEFT = 140, 140     # 右・左のあき
COL = 70                   # 行の送り
ROWS = (H - TOP - BOTTOM) // FS
TITLE = "灯台の手紙"

# 縦書きで回す字・右上に寄せる字
ROTATE = set("「」『』（）ー―…〈〉")
SHIFT = set("、。")
SMALL = set("ぁぃぅぇぉっゃゅょァィゥェォッャュョ")

# 本文（作り物）。｜親文字《読み》がルビ。"#見出し " で始まる行は見出し、"#地付き " は地に付ける行、"" は1行あき
TEXT = [
    "#見出し 第一章　岬の家",
    "岬の先の灯台には、もう誰も住んでいない。それでも夜になると、灯りは決まった間合いで海を照らしている。",
    "｜湊《みなと》の郵便局に勤める｜千草《ちぐさ》は、月に一度だけ、その灯台あての手紙を預かる。差出人の名はいつも同じで、宛名には「灯台守さま」とだけ書いてある。",
    "「また来てるよ」",
    "局長が封筒を机に置いた。薄い水色の紙で、角が少し丸くなっている。",
    "「届ける先がないのに、どうして毎月来るんでしょう」",
    "「さあね。でも、届けるのが私たちの仕事だから」",
    "千草は封筒を鞄に入れ、自転車で岬への坂を上った。風が強く、海は｜鈍色《にびいろ》に光っていた。",
    "",
    "灯台の扉には鍵がかかっていない。中に入ると、らせん階段の下に小さな木の箱があって、これまでの手紙がきちんと重ねて入れてある。誰が整えているのか、千草は知らない。",
    "箱の蓋の裏には、細い字で「ありがとう」と書いてあった。先月までは、なかった字だった。",
    "千草はしばらくその字を見つめてから、新しい手紙を一番上に置いた。外に出ると、日はもう海の向こうに沈みかけていて、背中の上で灯りがゆっくりと回り始めた。",
    "#見出し 第二章　水色の封筒",
    "次の月、手紙は二通届いた。一通はいつもの水色の封筒で、もう一通は白い封筒だった。白いほうの宛名は「郵便局の方へ」となっている。",
    "千草は局長と顔を見合わせ、白い封筒を開けた。中には便箋が一枚だけ入っていて、こう書いてあった。",
    "「毎月、灯台まで手紙を運んでくださって、ありがとうございます。父が灯台守をしていたころから、私は手紙を書き続けています。返事が来ないことは分かっていますが、あの箱が少しずつ重くなっていくと思うと、それだけで心が落ち着くのです」",
    "読み終えた千草は、便箋をそっと畳んだ。",
    "「返事、書いてもいいでしょうか」",
    "局長は少し考えてから、小さくうなずいた。",
    "#地付き 見本太郎",
]


def parse(par):
    """｜親文字《読み》を分けて、[(字, ルビ or None, ルビの始まりか, ルビの字数)] にする"""
    out = []
    pos = 0
    for m in re.finditer(r"｜([^《]+)《([^》]+)》", par):
        for ch in par[pos:m.start()]:
            out.append((ch, None, 0))
        base, ruby = m.group(1), m.group(2)
        for k, ch in enumerate(base):
            out.append((ch, ruby if k == 0 else None, len(base) if k == 0 else 0))
        pos = m.end()
    for ch in par[pos:]:
        out.append((ch, None, 0))
    return out


def layout():
    """段落を行に分ける。戻り値は [(種類, [(字, ルビ, 親の字数)])]（種類は body・head・blank）"""
    cols = []
    for par in TEXT:
        if par == "":
            cols.append(("blank", []))
            continue
        if par.startswith("#見出し "):
            cols.append(("blank", []))
            cols.append(("head", [(c, None, 0) for c in "　　　" + par[5:]]))
            cols.append(("blank", []))
            continue
        if par.startswith("#地付き "):
            name = par[5:]
            cols.append(("body", [("　", None, 0)] * (ROWS - 1 - len(name)) + [(c, None, 0) for c in name]))
            continue
        chars = parse(par)
        if not par.startswith(("「", "　")):
            chars = [("　", None, 0)] + chars
        while chars:
            n = ROWS
            # 行頭に句読点・閉じ括弧が来ないよう、ぶら下げる
            if len(chars) > n and chars[n][0] in "、。」』）":
                n += 1
            # ルビの途中で切らない
            while 0 < n < len(chars) and any(chars[j][2] and j + chars[j][2] > n for j in range(max(0, n - 4), n)):
                n -= 1
            cols.append(("body", chars[:n]))
            chars = chars[n:]
    return cols


def draw_char(img, d, font, ch, x, y, size):
    """(x, y) の升目（左上）に1字を縦書きで置く"""
    if ch in ROTATE:
        tmp = Image.new("L", (size * 2, size * 2), 0)
        td = ImageDraw.Draw(tmp)
        td.text((size // 2, size // 2), ch, font=font, fill=255)
        tmp = tmp.rotate(-90, center=(size, size))
        img.paste((30, 30, 30), (x - size // 2, y - size // 2), tmp)
    elif ch in SHIFT:
        d.text((x + size * 0.6, y - size * 0.55), ch, font=font, fill=(30, 30, 30))
    elif ch in SMALL:
        d.text((x + size * 0.1, y - size * 0.1), ch, font=font, fill=(30, 30, 30))
    else:
        d.text((x, y), ch, font=font, fill=(30, 30, 30))


def render(page_cols, page_no, path):
    img = Image.new("RGB", (W, H), (250, 248, 242))
    d = ImageDraw.Draw(img)
    font = ImageFont.truetype(FONT, FS, index=0)
    rfont = ImageFont.truetype(FONT, RS, index=0)
    hfont = ImageFont.truetype(FONT, int(FS * 1.25), index=1)
    sfont = ImageFont.truetype(FONT, 22, index=0)
    x = W - RIGHT - FS
    for kind, chars in page_cols:
        if kind == "head":
            for r, (ch, _, _) in enumerate(chars):
                draw_char(img, d, hfont, ch, x - 6, TOP + r * int(FS * 1.25), int(FS * 1.25))
        for r, (ch, ruby, nb) in enumerate(chars if kind == "body" else []):
            y = TOP + r * FS
            draw_char(img, d, font, ch, x, y, FS)
            if ruby:
                span = nb * FS
                step = min(RS, span / len(ruby)) if len(ruby) > 0 else RS
                y0 = y + (span - step * len(ruby)) / 2
                for k, rc in enumerate(ruby):
                    d.text((x + FS + 2, y0 + k * step), rc, font=rfont, fill=(30, 30, 30))
        x -= COL
    # 柱（左上に書名）とノンブル（左下にページ番号）
    hashira = TITLE
    for k, ch in enumerate(hashira):
        d.text((LEFT - 60, 70 + k * 24), ch, font=sfont, fill=(60, 60, 60))
    d.text((W // 2 - 10, H - 95), str(page_no), font=sfont, fill=(60, 60, 60))
    img.save(path)


def render_title(path):
    img = Image.new("RGB", (W, H), (250, 248, 242))
    d = ImageDraw.Draw(img)
    big = ImageFont.truetype(FONT, 72, index=1)
    mid = ImageFont.truetype(FONT, 40, index=0)
    x = W // 2 + 40
    for k, ch in enumerate(TITLE):
        d.text((x, 420 + k * 90), ch, font=big, fill=(30, 30, 30))
    for k, ch in enumerate("見本太郎"):
        d.text((x - 160, 760 + k * 50), ch, font=mid, fill=(30, 30, 30))
    img.save(path)


def main():
    if not os.path.exists(FONT):
        sys.exit("ヒラギノ明朝が見つかりません：" + FONT)
    os.makedirs(OUT, exist_ok=True)
    per_page = (W - RIGHT - LEFT) // COL
    cols = layout()
    pages = [cols[i:i + per_page] for i in range(0, len(cols), per_page)]
    render_title(os.path.join(OUT, "0001.png"))
    for i, pc in enumerate(pages):
        render(pc, i + 1, os.path.join(OUT, f"{i + 2:04d}.png"))
    print(f"{len(pages) + 1} ページを書き出しました：{OUT}")


if __name__ == "__main__":
    main()
