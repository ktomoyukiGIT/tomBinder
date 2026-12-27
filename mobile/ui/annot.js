// 注記の入力（Android 版、段階8の③）。エディタのタブの下の帯と、行の長押しメニューの「注記を入れる…」。
// 入るものと使い方は Mac 版（ui/ed_annot.js の applyAnnot。仕様書9章）と同じ。
// editor.js の ED・rowOf・updateLineText・selRange・refreshLineSvg、main.js の sheet・toast を使う。

// 注記の文字と入れる位置（WRAPS・RANGES・annotEdit など）は ui/annot_core.js（Mac 版と共有。ビルドの前に写す）

// 入力欄の選択範囲を覚えておく（帯やメニューを押すと入力欄から外れることがあるため）
document.addEventListener("selectionchange", () => {
  const a = document.activeElement;
  if (a && a.tagName === "TEXTAREA" && a.closest("#ed-lines")) {
    ED.lastInput = a;
    ED.lastSel = [a.selectionStart, a.selectionEnd];
  }
});

/** 注記を入れる先：いまの入力欄か、最後に使った入力欄（なければ選んでいる行の末尾） */
function annotTarget() {
  const a = document.activeElement;
  if (a && a.tagName === "TEXTAREA" && a.closest("#ed-lines")) return { inp: a, s: a.selectionStart, e: a.selectionEnd };
  if (ED.lastInput && ED.lastInput.isConnected) {
    const n = ED.lastInput.value.length;
    return { inp: ED.lastInput, s: Math.min(ED.lastSel[0], n), e: Math.min(ED.lastSel[1], n) };
  }
  const inp = ED.sel >= 0 ? rowOf(ED.sel)?.querySelector("textarea") : null;
  return inp ? { inp, s: inp.value.length, e: inp.value.length } : null;
}

/** from〜to を text に置き換え、カーソルを caret に（できれば insertText で。元に戻せるように） */
function replaceRange(inp, from, to, text, caret) {
  inp.focus({ preventScroll: true });
  inp.setSelectionRange(from, to);
  let ok = false;
  try {
    ok = document.execCommand("insertText", false, text);
  } catch (_) {}
  if (!ok || inp.value.slice(from, from + text.length) !== text) {
    inp.value = inp.value.slice(0, from) + text + inp.value.slice(ok ? from + text.length : to);
    inp.dispatchEvent(new Event("input"));
  }
  inp.setSelectionRange(caret, caret);
  ED.lastInput = inp;
  ED.lastSel = [caret, caret];
}

/** 範囲の注記を入れる。part："open"＝始まりだけ、"close"＝終わりだけ（ページをまたぐ範囲用）。
 *  入力欄にカーソルがあれば、その位置に入れる（rangeCaretEdit。2026-11-27）。ただし数行を選んで始まりと終わりの
 *  両方を入れるときは、最初の行の頭と最後の行の後ろに入れる（柱・ノンブル・無視は端にしない） */
function applyRange(kind, n, part) {
  const r = selRange();
  const t = annotTarget();
  if (t && (part || !r || r[0] === r[1])) {
    const ed = rangeCaretEdit(kind, n, part, t.inp.value, t.s, t.e);
    return replaceRange(t.inp, ed.from, ed.to, ed.text, ed.caret);
  }
  if (!r) return toast("先に行を選んでください");
  for (const i of rangeEdit(ED.page.lines, r[0], r[1], kind, n, part, isSkipped)) {
    updateLineText(i);
    refreshLineSvg(i);
  }
}

/** 注記を入れる。kind は "ruby" など。字数のある種類は n、範囲は "rindent.open" のように始まり・終わりだけも */
function applyAnnot(kind, n = 2) {
  if (!ED.page) return;
  n = annotCount(n);
  const [k0, part] = kind.split(".");
  if (RANGES[k0]) return applyRange(k0, n, part);
  const t = annotTarget();
  if (!t) return toast("先に行を選んでください");
  const ed = annotEdit(kind, n, t.inp.value, t.s, t.e);
  if (ed) replaceRange(t.inp, ed.from, ed.to, ed.text, ed.caret);
}

// ───────── メニュー（sheet の形） ─────────

function chisoroeItems(kind) {
  return CHISOROE_NS.map((n) => ({ label: n === 1 ? "字詰めなし" : toZen(n) + "字詰め", act: () => applyAnnot(kind, n) }));
}
function numItems(kind, unit) {
  return [1, 2, 3, 4, 5, 6].map((n) => ({ label: toZen(n) + unit, act: () => applyAnnot(kind, n) }));
}
function decoItems() {
  return [
    ...Object.entries(DECO_LABELS).map(([k, label]) => ({ label, act: () => applyAnnot(k) })),
    "-",
    { label: "区切り線（独立した1行になる）", act: () => applyAnnot("hr") },
  ];
}
function tailItems() {
  return [
    { label: "ここから後ろを地付き", act: () => applyAnnot("tailchi") },
    { label: "ここから後ろを字上げ", items: numItems("tailraise", "字上げ") },
  ];
}
function rangeItems() {
  const r = selRange();
  const what = r ? (r[1] > r[0] ? `${r[0] + 1}〜${r[1] + 1}行目` : `${r[0] + 1}行目`) : "行を選んでいません";
  const one = (k, label) => ({ label, act: () => applyAnnot(k) });
  return [
    { label: "範囲の字下げ", items: numItems("rindent", "字下げ") },
    one("rchitsuki", "範囲の地付き"),
    { label: "範囲の地付き揃え（地に寄せ、行頭をそろえる）", items: chisoroeItems("rchisoroe") },
    { label: "範囲の字上げ・地寄せ", items: numItems("rraise", "字上げ") },
    one("rcenter", "範囲の中央揃え"),
    one("rsmall", "範囲の小さな文字"),
    one("ryoko", "横組み"),
    "-",
    {
      label: "始まりだけ入れる（カーソルの位置）",
      items: [
        { label: "字下げ", items: numItems("rindent.open", "字下げ") },
        one("rchitsuki.open", "地付き"),
        { label: "地付き揃え", items: chisoroeItems("rchisoroe.open") },
        { label: "字上げ", items: numItems("rraise.open", "字上げ") },
        one("rcenter.open", "中央揃え"),
        one("rsmall.open", "小さな文字"),
        one("ryoko.open", "横組み"),
      ],
    },
    {
      label: "終わりだけ入れる（カーソルの位置）",
      items: [
        one("rindent.close", "字下げ終わり"),
        one("rchitsuki.close", "地付き終わり"),
        one("rchisoroe.close", "地付き揃え終わり"),
        one("rraise.close", "字上げ終わり"),
        one("rcenter.close", "中央揃え終わり"),
        one("rsmall.close", "小さな文字終わり"),
        one("ryoko.close", "横組み終わり"),
      ],
    },
    "-",
    { label: `対象：${what}（数行は、行の頭の長押し「…からここまでを選ぶ」で）`, disabled: true, act: () => {} },
  ];
}
/** 章・章扉・図（挿絵）（SoraEPUB の拡張注記。2026-11-17） */
function chapItems() {
  const one = (k, label) => ({ label, act: () => applyAnnot(k) });
  return [
    one("chap", "章（この行か選んだ文字を目次の項目に）"),
    one("chapimg", "章扉（画像）：題"),
    one("fig", "図・挿絵（画像）入る：キャプション"),
    one("pagecenter", "ページの左右中央（扉・献辞などのページの頭に）"),
    "-",
    { label: "画像の名前は英数字と _ - . だけ。キャプションの改行は ／", disabled: true, act: () => {} },
  ];
}
/** 帯の「▾」のボタン → メニュー */
const ANNOT_POPUPS = {
  indent: ["字下げ", () => numItems("indent", "字下げ")],
  raise: ["字上げ（地寄せ）", () => numItems("raise", "字上げ")],
  tail: ["文字列の末尾", tailItems],
  range: ["範囲の注記", rangeItems],
  deco: ["ほかの文字飾り", decoItems],
  chapfig: ["章・図", chapItems],
};

/** 行の長押しメニューの「注記を入れる…」：すべての注記 */
function annotSheet(i) {
  const ta = rowOf(i)?.querySelector("textarea");
  if (ta && ED.lastInput !== ta) {
    ED.lastInput = ta;
    ED.lastSel = [ta.value.length, ta.value.length];
  }
  const one = (k, label) => ({ label, act: () => applyAnnot(k) });
  sheet(
    [
      one("ruby", "ルビ　｜親文字《》"),
      one("bouten", "傍点"),
      one("bousen", "傍線"),
      one("bold", "太字"),
      one("tcy", "縦中横"),
      one("small", "小さな文字"),
      one("gaiji", "外字　※［＃「説明」、U+］"),
      one("wari", "割注"),
      one("warinl", "割注の中の改行"),
      "-",
      { label: "字下げ", items: numItems("indent", "字下げ") },
      one("chitsuki", "地付き"),
      { label: "地付き揃え", items: chisoroeItems("chisoroe") },
      { label: "字上げ・地寄せ", items: numItems("raise", "字上げ") },
      one("center", "中央揃え"),
      { label: "文字列の末尾", items: tailItems() },
      { label: "範囲の注記", items: rangeItems() },
      { label: "ほかの文字飾り・区切り線", items: decoItems() },
      one("pagebreak", "改ページ"),
      { label: "章・章扉・図（挿絵）", items: chapItems() },
    ],
    `${i + 1}行目に注記を入れる（カーソルの位置・選んだ文字に）`
  );
}

/** 帯を出すのは、エディタのタブで行を選んでいるときだけ */
function showAnnotBar() {
  $("ed-annot").hidden = !(ED.tab === "text" && ED.page && ED.sel >= 0);
}

function annotButton(b) {
  const a = b.dataset.a;
  if (ANNOT_POPUPS[a]) {
    const [title, items] = ANNOT_POPUPS[a];
    sheet(items(), title);
  } else applyAnnot(a);
}

// 帯のボタン：指で押しても入力欄から外れない（キーボードが閉じない）よう、touchstart を止めて自分で扱う。
// 帯は横に送れるので、指が動いたら送るだけにする
(() => {
  const bar = $("ed-annot");
  let t = null;
  bar.addEventListener(
    "touchstart",
    (e) => {
      const b = e.target.closest("button");
      if (!b || e.touches.length !== 1) return;
      e.preventDefault();
      t = { b, x: e.touches[0].clientX, left: bar.scrollLeft, moved: false };
      b.classList.add("press");
    },
    { passive: false }
  );
  bar.addEventListener(
    "touchmove",
    (e) => {
      if (!t) return;
      const dx = e.touches[0].clientX - t.x;
      if (Math.abs(dx) > 8) t.moved = true;
      if (t.moved) {
        bar.scrollLeft = t.left - dx;
        t.b.classList.remove("press");
      }
    },
    { passive: true }
  );
  bar.addEventListener("touchend", () => {
    if (!t) return;
    t.b.classList.remove("press");
    if (!t.moved) annotButton(t.b);
    t = null;
  });
  bar.addEventListener("touchcancel", () => {
    t?.b.classList.remove("press");
    t = null;
  });
  // マウス（Mac で試すとき）
  for (const b of bar.querySelectorAll("button")) {
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", () => annotButton(b));
  }
})();
