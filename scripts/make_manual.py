#!/usr/bin/env python3
"""マニュアル（docs/manual/*.md）を、1つの HTML と PDF にまとめる。

  python3 scripts/make_manual.py          # HTML と PDF
  python3 scripts/make_manual.py --html   # HTML だけ

できるもの：docs/manual/tomBinder-manual.html・tomBinder-manual.pdf
PDF は Google Chrome（headless）で印刷して作り、Ghostscript（gs）があれば小さくする。
Python のほかのライブラリは要らない。
マニュアルで使っている Markdown の書き方（見出し・段落・箇条書き・表・コード・引用・
太字・リンク・画像）だけを変換する。章の前後の案内の行（前：…｜目次｜次：…）は省き、
章へのリンクは HTML の中の見出しへのリンクにする。
"""
import html
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAN = os.path.join(HERE, "docs", "manual")
OUT_HTML = os.path.join(MAN, "tomBinder-manual.html")
OUT_PDF = os.path.join(MAN, "tomBinder-manual.pdf")
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"

CHAPTER_RE = re.compile(r"^(\d\d)-[a-z]+\.md$")


# ───────── 文の中の書き方 ─────────

def link_target(url):
    """章のファイルへのリンクを、HTML の中の見出しへのリンクにする"""
    if url == "README.md":
        return "#toc"
    m = re.match(r"^(\d\d)-[a-z]+\.md(#.*)?$", url)
    if m:
        return "#ch" + m.group(1)
    return url


def inline(s):
    out = []
    pos = 0
    # `コード` を先に取り出す（中は変換しない）
    for m in re.finditer(r"`([^`]+)`", s):
        out.append(inline_text(s[pos:m.start()]))
        out.append("<code>" + html.escape(m.group(1)) + "</code>")
        pos = m.end()
    out.append(inline_text(s[pos:]))
    return "".join(out)


def inline_text(s):
    s = html.escape(s, quote=False)
    s = re.sub(r"!\[([^\]]*)\]\(([^)]+)\)",
               lambda m: f'<img src="{html.escape(m.group(2))}" alt="{m.group(1)}">', s)
    s = re.sub(r"\[([^\]]+)\]\(([^)]+)\)",
               lambda m: f'<a href="{html.escape(link_target(m.group(2)))}">{m.group(1)}</a>', s)
    s = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", s)
    return s


# ───────── かたまり（段落・箇条書き・表など） ─────────

LIST_RE = re.compile(r"^(\s*)([-*]|\d+\.)\s+(.*)$")


def indent_of(line):
    return len(line) - len(line.lstrip(" "))


def parse_blocks(lines, ids):
    out = []
    i = 0
    n = len(lines)
    while i < n:
        line = lines[i]
        st = line.strip()
        if not st:
            i += 1
            continue
        if st.startswith("<!--"):
            while i < n and "-->" not in lines[i]:
                i += 1
            i += 1
            continue
        if st.startswith("```"):
            i += 1
            buf = []
            while i < n and not lines[i].strip().startswith("```"):
                buf.append(lines[i])
                i += 1
            i += 1
            out.append("<pre><code>" + html.escape("\n".join(buf)) + "</code></pre>")
            continue
        m = re.match(r"^(#{1,6})\s+(.*)$", st)
        if m:
            level = len(m.group(1))
            text = m.group(2)
            hid = ids(level)
            out.append(f'<h{level} id="{hid}">{inline(text)}</h{level}>')
            i += 1
            continue
        if re.match(r"^-{3,}$", st):
            out.append("<hr>")
            i += 1
            continue
        if st.startswith("|"):
            rows = []
            while i < n and lines[i].strip().startswith("|"):
                rows.append(lines[i].strip())
                i += 1
            out.append(table(rows))
            continue
        if st.startswith(">"):
            buf = []
            while i < n and lines[i].strip().startswith(">"):
                buf.append(re.sub(r"^\s*>\s?", "", lines[i]))
                i += 1
            out.append("<blockquote>" + "".join(parse_blocks(buf, ids)) + "</blockquote>")
            continue
        m = LIST_RE.match(line)
        if m:
            i, block = parse_list(lines, i, ids)
            out.append(block)
            continue
        # 段落：空行かほかのかたまりまで
        buf = []
        while i < n and lines[i].strip() and not starts_block(lines[i]):
            buf.append(lines[i].strip())
            i += 1
        # 画像だけの段落は、説明（alt）を下に添えた図にする
        m = re.match(r"^!\[([^\]]*)\]\(([^)]+)\)$", buf[0]) if len(buf) == 1 else None
        if m:
            # 写真を押すと元の大きさで開く（スマホでは縮んで字が読みにくいため）
            src = html.escape(m.group(2))
            out.append(f'<figure><a href="{src}"><img src="{src}" alt="{html.escape(m.group(1))}"></a>'
                       f'<figcaption>{inline(m.group(1))}<span class="tap">（押すと大きく見られます）</span></figcaption></figure>')
            continue
        out.append("<p>" + "<br>".join(inline(b) for b in buf) + "</p>")
    return out


def starts_block(line):
    st = line.strip()
    return (st.startswith(("```", "|", ">", "<!--", "#")) or re.match(r"^-{3,}$", st)
            or LIST_RE.match(line) is not None)


def parse_list(lines, i, ids):
    first = LIST_RE.match(lines[i])
    base = len(first.group(1))
    ordered = first.group(2)[0].isdigit()
    items = []
    n = len(lines)
    while i < n:
        # 項目のあいだの空行は飛ばす（空行のあとも同じ箇条書きの項目なら続ける）
        j = i
        while j < n and not lines[j].strip():
            j += 1
        if j < n and j > i:
            mj = LIST_RE.match(lines[j])
            if mj and len(mj.group(1)) == base and mj.group(2)[0].isdigit() == ordered:
                i = j
        m = LIST_RE.match(lines[i])
        if not m or len(m.group(1)) != base or m.group(2)[0].isdigit() != ordered:
            break
        width = len(m.group(1)) + len(m.group(2)) + 1
        body = [m.group(3)]
        i += 1
        while i < n:
            ln = lines[i]
            if not ln.strip():
                # 空行のあとに字下げした行が続けば、同じ項目の続き
                j = i
                while j < n and not lines[j].strip():
                    j += 1
                if j < n and indent_of(lines[j]) > base and not (LIST_RE.match(lines[j]) and indent_of(lines[j]) == base):
                    body.extend([""] * (j - i))
                    i = j
                    continue
                break
            if indent_of(ln) <= base:
                break
            body.append(ln[min(width, indent_of(ln)):] if indent_of(ln) >= width else ln.strip())
            i += 1
        items.append(body)
    tag = "ol" if ordered else "ul"
    parts = []
    for body in items:
        blocks = parse_blocks(body, ids)
        # 段落1つだけなら <p> を外す（詰めた箇条書き）
        if blocks and blocks[0].startswith("<p>") and (len(blocks) == 1 or not blocks[1].startswith("<p>")):
            blocks[0] = blocks[0][3:-4]
        parts.append("<li>" + "".join(blocks) + "</li>")
    return i, f"<{tag}>" + "".join(parts) + f"</{tag}>"


def table(rows):
    def cells(r):
        r = r.strip()
        if r.startswith("|"):
            r = r[1:]
        if r.endswith("|"):
            r = r[:-1]
        return [c.strip() for c in r.split("|")]
    head = cells(rows[0])
    body = [cells(r) for r in rows[2:]] if len(rows) > 1 and re.match(r"^\|[\s:|-]+\|?$", rows[1]) else [cells(r) for r in rows[1:]]
    h = "".join(f"<th>{inline(c)}</th>" for c in head)
    b = "".join("<tr>" + "".join(f"<td>{inline(c)}</td>" for c in r) + "</tr>" for r in body)
    return f"<table><thead><tr>{h}</tr></thead><tbody>{b}</tbody></table>"


# ───────── 章をまとめる ─────────

def strip_nav(lines):
    """章の前後の案内の行（「[目次](README.md)」を含む行）と、その前の区切り線を省く"""
    out = [l for l in lines if "[目次](README.md)" not in l]
    while out and (not out[-1].strip() or out[-1].strip() == "---"):
        out.pop()
    return out


def version():
    with open(os.path.join(HERE, "src-tauri", "tauri.conf.json"), encoding="utf-8") as f:
        return json.load(f).get("version", "")


def build_html():
    files = sorted(f for f in os.listdir(MAN) if CHAPTER_RE.match(f))
    with open(os.path.join(MAN, "README.md"), encoding="utf-8") as f:
        readme = f.read().splitlines()
    # 目次の章の README から、前書き（目次の前まで）と目次を取る
    intro, toc = [], []
    cur = intro
    for l in readme[1:]:
        if l.startswith("## 目次"):
            cur = toc
            continue
        cur.append(l)
    toc = [l for l in toc if not l.startswith("くわしい決まり")]
    intro = [l for l in intro if not l.startswith("1つにまとめた版")]  # まとめた版の中では自分を指すので省く
    tail = [l for l in readme if l.startswith("くわしい決まり")]

    chapters = []
    for f in files:
        no = CHAPTER_RE.match(f).group(1)
        with open(os.path.join(MAN, f), encoding="utf-8") as fp:
            lines = strip_nav(fp.read().splitlines())
        count = {"n": 0}

        def ids(level, no=no, count=count):
            if level == 1:
                return "ch" + no
            count["n"] += 1
            return f"ch{no}-{count['n']}"
        chapters.append('<section class="chapter">' + "".join(parse_blocks(lines, ids)) + "</section>")

    noid = lambda level: "x"
    ver = version()
    body = (
        '<header class="cover">'
        '<p class="kicker">自炊画像から青空文庫形式のテキストへ</p>'
        "<h1>tomBinder マニュアル</h1>"
        f'<p class="ver">バージョン {html.escape(ver)}（公開ベータ）</p>'
        + "".join(parse_blocks(intro, noid))
        + "</header>"
        + '<nav id="toc" class="toc"><h2>目次</h2>' + "".join(parse_blocks(toc, noid))
        + "".join(parse_blocks(tail, noid)) + "</nav>"
        + "".join(chapters)
        + '<footer class="foot">tomBinder（MIT License）／ OCR：NDLOCR-Lite（国立国会図書館 NDLラボ、CC BY 4.0）</footer>'
    )
    return PAGE.replace("{{VER}}", html.escape(ver)).replace("{{BODY}}", body)


PAGE = """<!doctype html>
<html lang="ja">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>tomBinder マニュアル {{VER}}</title>
<style>
:root {
  --bg: #fbfaf7; --fg: #23211d; --muted: #6b665d; --line: #dcd7cc;
  --accent: #2f5d8a; --code-bg: #f0ede6; --th-bg: #f2efe8; --quote: #8a6d2f;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #1c1b19; --fg: #e8e4dc; --muted: #a39d92; --line: #3b3833;
    --accent: #8fb6dd; --code-bg: #2a2825; --th-bg: #26241f; --quote: #d2b06a;
  }
}
/* キーの記号（⇧⌘⌥⌫↵ など）は、ヒラギノだと細くて読みにくいので、別の字体で描く */
@font-face { font-family: "TBKeys"; src: local("Lucida Grande"), local("LucidaGrande"); unicode-range: U+2190-21FF, U+2318, U+2325, U+232B, U+238B; }
* { box-sizing: border-box; }
html { -webkit-text-size-adjust: 100%; }
body {
  margin: 0; background: var(--bg); color: var(--fg);
  font-family: "TBKeys", "Hiragino Sans", "Hiragino Kaku Gothic ProN", "Yu Gothic", "Noto Sans JP", sans-serif;
  font-size: 16px; line-height: 1.85; letter-spacing: 0.02em;
}
main { max-width: 820px; margin: 0 auto; padding: 32px 16px 80px; }
h1, h2, h3, h4 { line-height: 1.4; font-weight: 700; }
.chapter h1 {
  font-size: 1.7em; margin: 3.2em 0 0.8em; padding-bottom: 0.3em;
  border-bottom: 3px solid var(--accent);
}
h2 { font-size: 1.3em; margin: 2.2em 0 0.6em; padding-left: 0.5em; border-left: 5px solid var(--accent); }
h3 { font-size: 1.1em; margin: 1.8em 0 0.5em; }
h4 { font-size: 1em; margin: 1.4em 0 0.4em; }
p { margin: 0.6em 0; }
a { color: var(--accent); text-decoration: none; }
a:hover { text-decoration: underline; }
strong { font-weight: 700; }
code {
  font-family: "SF Mono", Menlo, Consolas, monospace; font-size: 0.88em;
  background: var(--code-bg); padding: 0.1em 0.35em; border-radius: 4px;
}
pre { background: var(--code-bg); padding: 12px 14px; border-radius: 6px; overflow-x: auto; line-height: 1.5; }
/* 文の中の長いファイルの場所などは、どこでも折り返す（スマホで横にはみ出さないように） */
:not(pre) > code { overflow-wrap: anywhere; word-break: break-all; }
pre code { background: none; padding: 0; font-size: 0.86em; }
ul, ol { padding-left: 1.6em; margin: 0.5em 0; }
li { margin: 0.25em 0; }
li > ul, li > ol { margin: 0.2em 0; }
table { border-collapse: collapse; width: 100%; margin: 0.8em 0; font-size: 0.94em; display: block; overflow-x: auto; }
thead, tbody { width: 100%; }
th, td { border: 1px solid var(--line); padding: 6px 10px; text-align: left; vertical-align: top; }
th { background: var(--th-bg); white-space: nowrap; }
blockquote { margin: 0.8em 0; padding: 0.4em 1em; border-left: 4px solid var(--quote); color: var(--muted); }
blockquote p { margin: 0.3em 0; }
hr { border: 0; border-top: 1px solid var(--line); margin: 2em 0; }
img { max-width: 100%; height: auto; border: 1px solid var(--line); border-radius: 6px; }
figure { margin: 1.2em 0; text-align: center; }
figure img { display: block; margin: 0 auto; }
figure img[src*="android"] { max-width: 320px; }
figcaption { margin-top: 0.4em; font-size: 0.86em; color: var(--muted); }
.cover { padding: 24px 0 8px; }
.cover h1 { font-size: 2.2em; margin: 0.1em 0 0.2em; }
.cover .kicker { color: var(--muted); margin: 0; }
.cover .ver { color: var(--muted); margin: 0 0 1.4em; }
.toc { margin: 2em 0; padding: 4px 20px 12px; border: 1px solid var(--line); border-radius: 8px; }
.toc h2 { border: 0; padding: 0; margin: 0.8em 0 0.4em; }
.toc ol { padding-left: 1.8em; }
.foot { margin-top: 4em; padding-top: 1em; border-top: 1px solid var(--line); color: var(--muted); font-size: 0.85em; }

@page { size: A4; margin: 18mm 16mm 20mm; }
@page { @bottom-center { content: counter(page); font-size: 9pt; color: #777; } }
@media print {
  :root { --bg: #fff; --fg: #111; --muted: #555; --line: #bbb; --accent: #1f4f7f; --code-bg: #f1f1f1; --th-bg: #f1f1f1; --quote: #8a6d2f; }
  body { font-size: 10.5pt; line-height: 1.75; background: #fff; }
  main { max-width: none; padding: 0; }
  .cover { padding-top: 60mm; }
  .cover h1 { font-size: 28pt; }
  .toc { break-before: page; border: 0; padding: 0; }
  .chapter { break-before: page; }
  .chapter h1 { margin-top: 0; }
  h1, h2, h3, h4 { break-after: avoid; }
  table, pre, blockquote, img, figure { break-inside: avoid; }
  figure img { max-height: 120mm; width: auto; }
  figure img[src*="android"] { max-height: 110mm; }
  table { display: table; }
  a { color: inherit; }
  .tap { display: none; }
}
</style>
</head>
<body>
<main>
{{BODY}}
</main>
</body>
</html>
"""


def build_pdf():
    if not os.path.exists(CHROME):
        sys.exit("Google Chrome が見つからないので PDF を作れません：" + CHROME)
    tmp = OUT_PDF + ".tmp"
    subprocess.run([
        CHROME, "--headless=new", "--disable-gpu", "--no-pdf-header-footer",
        "--print-to-pdf=" + tmp, "file://" + OUT_HTML,
    ], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    # Chrome の PDF は字体を丸ごと入れて大きい（約6MB）ので、Ghostscript があれば
    # 使う字だけに絞って書き直す（見た目・文字の検索・リンクはそのまま。約1MB）
    gs = shutil.which("gs")
    if gs:
        small = OUT_PDF + ".small"
        r = subprocess.run([
            gs, "-q", "-sDEVICE=pdfwrite", "-dNOPAUSE", "-dBATCH", "-dCompatibilityLevel=1.6",
            "-sOutputFile=" + small, tmp,
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if r.returncode == 0 and os.path.getsize(small) > 0:
            os.replace(small, tmp)
        elif os.path.exists(small):
            os.remove(small)
    else:
        print("（Ghostscript がないので、PDF は小さくしていません。brew install ghostscript で入れられます）")
    os.replace(tmp, OUT_PDF)


def main():
    page = build_html()
    tmp = OUT_HTML + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(page)
    os.replace(tmp, OUT_HTML)
    print("HTML：" + OUT_HTML)
    if "--html" not in sys.argv:
        build_pdf()
        print("PDF ：" + OUT_PDF)


if __name__ == "__main__":
    main()
