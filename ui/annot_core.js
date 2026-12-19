// 注記の入れ方（Mac 版と Android 版で共有。2026-11-27）。どの注記で、どこに何の文字を入れるかだけを決める。
// 画面には触らない（入力欄への書き込み・メニュー・帯は ui/editor.js と mobile/ui/annot.js が受け持つ）。
// ui/ が元で、Android 版へはビルドの前に mobile/ui/ へ写す（aozora.js と同じ。mobile の tauri.conf.json）。
// 注記の書き方は仕様書9章と、05_SoraEPUB注記連携仕様.md。

const toZen = (n) => String(n).replace(/[0-9]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 0xfee0));

/** 範囲で囲む注記（選んでいなければ始めと終わりを入れて、その間にカーソル） */
const WRAPS = {
  bouten: ["［＃傍点］", "［＃傍点終わり］"],
  bousen: ["［＃傍線］", "［＃傍線終わり］"],
  bold: ["［＃太字］", "［＃太字終わり］"],
  tcy: ["［＃縦中横］", "［＃縦中横終わり］"],
  small: ["［＃１段階小さな文字］", "［＃小さな文字終わり］"],
  wari: ["［＃割り注］", "［＃割り注終わり］"],
  // ほかの文字飾り（段階7。menu.rs の ANNOT_DECOS と同じ）
  wsesame: ["［＃白ゴマ傍点］", "［＃白ゴマ傍点終わり］"],
  circle: ["［＃丸傍点］", "［＃丸傍点終わり］"],
  wcircle: ["［＃白丸傍点］", "［＃白丸傍点終わり］"],
  bousen2: ["［＃二重傍線］", "［＃二重傍線終わり］"],
  kusari: ["［＃鎖線］", "［＃鎖線終わり］"],
  hasen: ["［＃破線］", "［＃破線終わり］"],
  nami: ["［＃波線］", "［＃波線終わり］"],
  italic: ["［＃斜体］", "［＃斜体終わり］"],
  small2: ["［＃２段階小さな文字］", "［＃小さな文字終わり］"],
  large: ["［＃１段階大きな文字］", "［＃大きな文字終わり］"],
  large2: ["［＃２段階大きな文字］", "［＃大きな文字終わり］"],
  h1: ["［＃大見出し］", "［＃大見出し終わり］"],
  h2: ["［＃中見出し］", "［＃中見出し終わり］"],
  h3: ["［＃小見出し］", "［＃小見出し終わり］"],
};
/** 「その他▾」「ほかの文字飾り」に出す名前 */
const DECO_LABELS = {
  wsesame: "白ゴマ傍点", circle: "丸傍点", wcircle: "白丸傍点", bousen2: "二重傍線", kusari: "鎖線", hasen: "破線", nami: "波線",
  italic: "斜体", small2: "２段階小さな文字", large: "１段階大きな文字", large2: "２段階大きな文字",
  h1: "大見出し", h2: "中見出し", h3: "小見出し",
};
/** 範囲の注記（段階7）：種類 → [始まり（n は字数）, 終わり] */
const RANGES = {
  rindent: [(n) => `［＃ここから${toZen(n)}字下げ］`, "［＃ここで字下げ終わり］"],
  rchitsuki: [() => "［＃ここから地付き］", "［＃ここで地付き終わり］"],
  // 地付き揃え（SoraEPUB の拡張注記。まとまりを地に寄せ、行頭をそろえる。上は最低2字あける。2026-11-17）
  rchisoroe: [(n) => `［＃ここから地付き揃え${chisoroeTsume(n)}］`, "［＃ここで地付き揃え終わり］"],
  rraise: [(n) => `［＃ここから地から${toZen(n)}字上げ］`, "［＃ここで字上げ終わり］"],
  rcenter: [() => "［＃ここから中央揃え］", "［＃ここで中央揃え終わり］"],
  rsmall: [() => "［＃ここから１段階小さな文字］", "［＃ここで小さな文字終わり］"],
  ryoko: [() => "［＃ここから横組み］", "［＃ここで横組み終わり］"],
};
/** 行頭の注記（カーソルが行頭の注記の中かすぐ後ろにあれば、その注記と置き換える） */
const HEAD_RE = /^［＃(?:(?:天から)?[０-９0-9]+字下げ|地付き揃え(?:、[０-９0-9]+字詰め)?|地付き|地から[０-９0-9]+字上げ|中央揃え)］/;

/** 地付き揃えの字詰め（2026-11-17）：n が5以上なら「、○字詰め」を付ける（1 は字詰めなし） */
function chisoroeTsume(n) {
  return n >= 5 ? `、${toZen(n)}字詰め` : "";
}
/** 地付き揃えの字詰めを選ぶメニューの字数（1＝字詰めなし） */
const CHISOROE_NS = [1, 10, 15, 20, 25, 30];

/** 注記の字数を 1〜60 に収める（数でなければ 2） */
function annotCount(n) {
  return Math.min(60, Math.max(1, Number(n) || 2));
}

/** 範囲の注記を、行 a〜b の最初の行の頭と最後の行の後ろに入れる（skip(行) が真の行（柱・ノンブル）は端にしない）。
 *  part："open"＝始まりだけ、"close"＝終わりだけ（ページをまたぐ範囲用）。
 *  ls の行の text を書き換え、書き換えた行の番号を返す */
function rangeEdit(ls, a, b, kind, n, part, skip) {
  while (a < b && skip(ls[a])) a++;
  while (b > a && skip(ls[b])) b--;
  const [open, close] = RANGES[kind];
  if (part !== "close") ls[a].text = open(n) + ls[a].text;
  if (part !== "open") ls[b].text = ls[b].text + close;
  return a === b ? [a] : [a, b];
}

/** 範囲の注記を、1つの入力欄のカーソルの位置に入れる（2026-11-27）。v・s・e は annotEdit と同じ。
 *  part："open"＝始まりだけをカーソルの位置（選んでいればその前）に、"close"＝終わりだけをカーソルの位置（選んでいればその後ろ）に。
 *  両方のときは、文字を選んでいればその前後を囲み、選んでいなければカーソルから行の終わりまでを囲む */
function rangeCaretEdit(kind, n, part, v, s, e) {
  const [open, close] = RANGES[kind];
  const o = open(n);
  const put = (from, to, text, caret) => ({ from, to, text, caret });
  if (part === "open") return put(s, s, o, e + o.length);
  if (part === "close") return put(e, e, close, e + close.length);
  const sel = v.slice(s, e);
  if (sel) return put(s, e, o + sel + close, s + o.length + sel.length + close.length);
  return put(s, v.length, o + v.slice(s) + close, s + o.length);
}

/** 入力欄の中に入れる注記。v は入力欄の文字、s〜e は選んでいる範囲（カーソルなら s＝e）。
 *  { from, to, text, caret }（from〜to を text に置き換え、カーソルを caret に）を返す。知らない種類なら null */
function annotEdit(kind, n, v, s, e) {
  const sel = v.slice(s, e);
  const put = (from, to, text, caret) => ({ from, to, text, caret });
  if (kind === "ruby") {
    return sel ? put(s, e, "｜" + sel + "《》", e + 2) : put(s, s, "《》", s + 1);
  }
  if (WRAPS[kind]) {
    const [o, c] = WRAPS[kind];
    return sel ? put(s, e, o + sel + c, s + o.length + sel.length + c.length) : put(s, s, o + c, s + o.length);
  }
  if (kind === "gaiji") {
    const t = "※［＃「" + sel + "」、U+］";
    return put(s, e, t, sel ? s + t.length - 1 : s + 4);
  }
  if (kind === "indent" || kind === "chitsuki" || kind === "chisoroe" || kind === "center" || kind === "raise") {
    const note = {
      indent: `［＃${toZen(n)}字下げ］`, chitsuki: "［＃地付き］", chisoroe: `［＃地付き揃え${chisoroeTsume(n)}］`, center: "［＃中央揃え］", raise: `［＃地から${toZen(n)}字上げ］`,
    }[kind];
    // カーソルの位置に入れる（2026-11-27。それまではいつも行の頭）。カーソルが行の頭の注記の中かすぐ後ろなら置き換える。
    // 行の頭にあるときだけ「この行から新しい段落」になる（行の途中の地付き・字上げは「ここから後ろを地に寄せる」）
    const old = HEAD_RE.exec(v)?.[0] ?? "";
    if (s <= old.length) {
      const caret = e >= old.length ? e - old.length + note.length : note.length;
      return put(0, old.length, note, caret);
    }
    return put(s, s, note, e + note.length);
  }
  if (kind === "tailchi" || kind === "tailraise") {
    // 文字列の末尾の地付き・字上げ（段階7）：カーソルの位置（選んでいればその前）から後ろを地に寄せる
    const note = kind === "tailchi" ? "［＃地付き］" : `［＃地から${toZen(n)}字上げ］`;
    return put(s, s, note, e + note.length);
  }
  if (kind === "chap") {
    // 章（SoraEPUB の拡張注記。目次の項目になる。2026-11-17）：選んだ文字か、この行の文字（注記・ルビを除く）を名前にして行頭に
    const name = (sel || v).replace(/［＃[^］]*］/g, "").replace(/《[^》]*》/g, "").replace(/[｜|]/g, "").trim();
    const note = `［＃章：${name}］`;
    return put(0, 0, note, name ? e + note.length : 4);
  }
  if (kind === "chapimg" || kind === "fig") {
    // 章扉・図（挿絵）：カーソルの位置に。選んだ文字は題・キャプションになる。カーソルは画像の名前の（）の中へ
    const head = kind === "fig" ? "［＃図（" : "［＃章扉（";
    const note = head + "）" + (kind === "fig" ? "入る" : "") + (sel ? "：" + sel : "") + "］";
    return put(s, e, note, s + head.length);
  }
  if (kind === "pagebreak" || kind === "hr" || kind === "pagecenter") {
    // ページの左右中央（2026-11-18）：扉・献辞などのページの中身を、ページの左右の中央に置く（一行で置く注記）
    // 区切り線は種類と長さまで書く（SoraEPUB が読むのはこの形だけ）
    const note = { pagebreak: "［＃改ページ］", hr: "［＃区切り線、実線、１０字］", pagecenter: "［＃ページの左右中央］" }[kind];
    return put(e, e, note, e + note.length);
  }
  if (kind === "warinl") {
    // 割注の中の改行（右の行と左の行の境目）
    return put(e, e, "［＃改行］", e + 5);
  }
  return null;
}
