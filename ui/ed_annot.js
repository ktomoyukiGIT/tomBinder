// 対照編集：入力欄の色分け・注記の入力（注記の帯とメニュー）・枠の説明と枠を隠す・広い入力欄（editor.js から分けた。2026-11-27）
// 注記の文字と入れる位置は annot_core.js（Android 版と共有）

// ───────── 注記の入力（段階5） ─────────

/** 入力欄の下に、注記の部分を色付けした層を重ねる（入力欄の文字はそのまま。日本語入力の邪魔をしない） */
function hlWrap(input) {
  const wrap = el("div", "hl-wrap" + (input.tagName === "TEXTAREA" ? " multi" : ""));
  const back = el("div", "hl-back");
  const inner = el("div", "hl-inner");
  back.append(inner);
  input.replaceWith?.(wrap);
  wrap.append(back, input);
  const scroll = () => {
    inner.style.transform = `translate(${-input.scrollLeft}px, ${-input.scrollTop}px)`;
  };
  const sync = () => {
    inner.innerHTML = AZ.highlight(input.value) + (input.tagName === "TEXTAREA" ? "\n " : "");
    if (input.tagName === "TEXTAREA") {
      // 中身に合わせて高さを変える（スクロールバーで折り返し幅がずれないように）
      input.style.height = "auto";
      input.style.height = input.scrollHeight + 2 + "px";
    }
    scroll();
  };
  input.addEventListener("input", sync);
  for (const ev of ["scroll", "keyup", "keydown", "mouseup", "mousemove", "focus", "select"]) input.addEventListener(ev, scroll);
  input.addEventListener("blur", () => setTimeout(scroll, 0));
  input._hl = sync;
  sync();
  return wrap;
}

/** 注記を入れる先：いまの入力欄か、最後に使った入力欄 */
function annotTarget() {
  const a = document.activeElement;
  if (a && (a.classList?.contains("ln-text") || a.id === "ed-wide-text")) return a;
  return ED.lastInput && ED.lastInput.isConnected ? ED.lastInput : null;
}

/** from〜to を text に置き換え、カーソルを caret に。⌘Z で戻せるよう、できれば insertText を使う */
function replaceRange(inp, from, to, text, caret) {
  inp.focus();
  inp.setSelectionRange(from, to);
  let ok = false;
  try {
    ok = document.execCommand("insertText", false, text);
  } catch (_) {}
  if (!ok) {
    inp.value = inp.value.slice(0, from) + text + inp.value.slice(to);
    inp.dispatchEvent(new Event("input"));
  }
  inp.setSelectionRange(caret, caret);
  inp._hl?.();
}

// 注記の文字と入れる位置は ui/annot_core.js（Android 版と共有）が決める。ここでは入力欄・行への書き込みだけ

/** 範囲の注記を入れる。part："open"＝始まりだけ、"close"＝終わりだけ（ページをまたぐ範囲用）。
 *  入力欄にカーソルがあれば、その位置に入れる（rangeCaretEdit。2026-11-27）。ただし数行を選んで始まりと終わりの
 *  両方を入れるときは、最初の行の頭と最後の行の後ろに入れる（柱・ノンブル・無視は端にしない） */
function applyRange(kind, n, part) {
  const r = selRange();
  const inp = annotTarget();
  if (inp && !inp.disabled && (part || !r || r[0] === r[1])) {
    const v = inp.value;
    const s = inp.selectionStart ?? v.length, e = inp.selectionEnd ?? s;
    const ed = rangeCaretEdit(kind, n, part, v, s, e);
    return replaceRange(inp, ed.from, ed.to, ed.text, ed.caret);
  }
  if (!r) return;
  const changed = rangeEdit(ED.page.lines, r[0], r[1], kind, n, part, isSkipped);
  for (const i of changed) updateLineText(i);
  for (const i of changed) refreshLineSvg(i);
}

/** 注記を入れる。kind は "ruby" など。字数のある種類は n、範囲は "rindent.open" のように始まり・終わりだけも */
function applyAnnot(kind, n = 2) {
  n = annotCount(n);
  const [k0, part] = kind.split(".");
  if (RANGES[k0]) return applyRange(k0, n, part);
  const inp = annotTarget();
  if (!inp || inp.disabled) return;
  const v = inp.value;
  const s = inp.selectionStart ?? v.length, e = inp.selectionEnd ?? s;
  const ed = annotEdit(kind, n, v, s, e);
  if (ed) replaceRange(inp, ed.from, ed.to, ed.text, ed.caret);
}

/** 地付き揃えの字詰めを選ぶメニュー */
function chisoroeItems(kind) {
  return CHISOROE_NS.map((n) => ({ id: `annot:${kind}:${n}`, label: n === 1 ? "字詰めなし" : toZen(n) + "字詰め" }));
}
/** 字数を選ぶメニュー（id は annot:種類:字数） */
function numItems(kind, unit) {
  return [1, 2, 3, 4, 5, 6].map((n) => ({ id: `annot:${kind}:${n}`, label: toZen(n) + unit }));
}
/** 「その他▾」：ほかの文字飾りと区切り線 */
function decoItems() {
  return [
    ...Object.entries(DECO_LABELS).map(([k, label]) => ({ id: "annot:" + k, label })),
    { sep: true },
    { id: "annot:hr", label: "区切り線（独立した1行になる）" },
  ];
}
/** 「章・図▾」：章・章扉・図（挿絵）（SoraEPUB の拡張注記。2026-11-17） */
function chapItems() {
  return [
    { id: "annot:chap", label: "章（この行か選んだ文字を目次の項目に）［＃章：名前］" },
    { id: "annot:chapimg", label: "章扉（画像）［＃章扉（画像）：題］" },
    { id: "annot:fig", label: "図・挿絵（画像）［＃図（画像）入る：キャプション］" },
    { sep: true },
    { id: "annot:pagecenter", label: "ページの左右中央［＃ページの左右中央］（扉・献辞などのページの頭に）" },
    { sep: true },
    { id: "", label: "画像の名前は英数字と _ - . だけ（フォルダは / で）。キャプションの改行は ／", enabled: false },
  ];
}
/** 「末尾▾」：カーソルから後ろを地に寄せる */
function tailItems() {
  return [{ id: "annot:tailchi", label: "ここから後ろを地付き" }, { label: "ここから後ろを字上げ", items: numItems("tailraise", "字上げ") }];
}
/** 「範囲▾」：選んだ行（⇧クリック・⇧↑↓で数行）を範囲の注記で囲む */
function rangeItems() {
  const r = selRange();
  const what = r && r[1] > r[0] ? `${r[1] - r[0] + 1}行` : "1行";
  return [
    { label: `範囲の字下げ（${what}）`, items: numItems("rindent", "字下げ") },
    { id: "annot:rchitsuki", label: `範囲の地付き（${what}）` },
    { label: `範囲の地付き揃え（${what}。地に寄せ、行頭をそろえる）`, items: chisoroeItems("rchisoroe") },
    { label: `範囲の字上げ・地寄せ（${what}）`, items: numItems("rraise", "字上げ") },
    { id: "annot:rcenter", label: `範囲の中央揃え（${what}）` },
    { id: "annot:rsmall", label: `範囲の小さな文字（${what}）` },
    { id: "annot:ryoko", label: `横組み（${what}）` },
    { sep: true },
    { label: "始まりだけ入れる（カーソルの位置）", items: [
      { label: "字下げ", items: numItems("rindent.open", "字下げ") },
      { id: "annot:rchitsuki.open", label: "地付き" },
      { label: "地付き揃え", items: chisoroeItems("rchisoroe.open") },
      { label: "字上げ", items: numItems("rraise.open", "字上げ") },
      { id: "annot:rcenter.open", label: "中央揃え" },
      { id: "annot:rsmall.open", label: "小さな文字" },
      { id: "annot:ryoko.open", label: "横組み" },
    ] },
    { label: "終わりだけ入れる（カーソルの位置）", items: [
      { id: "annot:rindent.close", label: "字下げ終わり" },
      { id: "annot:rchitsuki.close", label: "地付き終わり" },
      { id: "annot:rchisoroe.close", label: "地付き揃え終わり" },
      { id: "annot:rraise.close", label: "字上げ終わり" },
      { id: "annot:rcenter.close", label: "中央揃え終わり" },
      { id: "annot:rsmall.close", label: "小さな文字終わり" },
      { id: "annot:ryoko.close", label: "横組み終わり" },
    ] },
    { sep: true },
    { id: "", label: keyLabel("数行を選ぶ：行番号などを⇧クリック、入力欄で⇧↓／⇧↑"), enabled: false },
  ];
}
/** 注記の帯の「▾」のボタン → メニュー */
const ANNOT_POPUPS = {
  indent: () => numItems("indent", "字下げ"),
  raise: () => numItems("raise", "字上げ"),
  tail: tailItems,
  range: rangeItems,
  deco: decoItems,
  chapfig: chapItems,
};

for (const b of document.querySelectorAll("#ed-annot [data-a]")) {
  b.addEventListener("mousedown", (e) => e.preventDefault()); // 入力欄のフォーカスと選択範囲を保つ
  // 字下げ・字上げ・範囲などはメニューを出す
  b.onclick = (e) => (ANNOT_POPUPS[b.dataset.a] ? popupMenu(ANNOT_POPUPS[b.dataset.a](), e) : applyAnnot(b.dataset.a));
}

function setAnnotBar(on) {
  ED.annotBar = on;
  saveFlag("tb-ed-annotbar", on);
  $("ed-annot").hidden = !on;
}
function setLegend(on) {
  ED.legend = on;
  saveFlag("tb-ed-legend", on);
  $("ed-legend").hidden = !on || ED.view === "tate";
}

// 枠を隠す（段階10①）：行の枠・読まない領域・ルビの点線・字下げの線・改行の三角・選んだ行の光りをすべて隠す
function setHideFrames(on) {
  ED.hideFrames = on;
  applyFrameVis();
  menuSync();
}
function applyFrameVis() {
  const hide = ED.hideFrames && !(window.FR && FR.on);
  $("ed-stage").classList.toggle("noframes", hide);
  const b = $("ed-hideframes");
  b.classList.toggle("on", ED.hideFrames);
  b.textContent = ED.hideFrames ? "枠を出す" : "枠を隠す";
  b.title = (ED.hideFrames ? "隠した枠を出す" : "枠を隠して画像の字を見やすくする") + keyLabel("（⇧⌘H）");
}
$("ed-hideframes").onclick = () => setHideFrames(!ED.hideFrames);

// ───────── 広い入力欄（段階5） ─────────

const wideTa = $("ed-wide-text");
$("ed-wide-box").append(hlWrap(wideTa));

/** 選んでいる行を広い入力欄に出す */
function showWide() {
  $("ed-wide").hidden = !ED.wide;
  $("ed-wide-btn").classList.toggle("on", ED.wide);
  if (!ED.wide) return;
  const l = ED.page && ED.sel >= 0 ? ED.page.lines[ED.sel] : null;
  wideTa.disabled = !l;
  $("ed-wide-no").textContent = l ? `${ED.sel + 1}行目（${l.role}）` : "";
  if (document.activeElement !== wideTa || !l) {
    wideTa.value = l ? l.text : "";
    wideTa._hl();
  }
}
/** 行の入力欄で直したとき、広い入力欄にも写す */
function syncWideFrom(input) {
  if (!ED.wide || document.activeElement === wideTa) return;
  wideTa.value = input.value;
  wideTa._hl();
}
wideTa.addEventListener("focus", () => {
  ED.lastInput = wideTa;
});
wideTa.addEventListener("input", () => {
  const i = ED.sel;
  const l = ED.page?.lines[i];
  if (!l) return;
  const v = wideTa.value.replace(/[\r\n]/g, "");
  if (v !== wideTa.value) {
    const c = wideTa.selectionStart;
    wideTa.value = v;
    wideTa.setSelectionRange(Math.min(c, v.length), Math.min(c, v.length));
    wideTa._hl();
  }
  l.text = v;
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  if (row) {
    const inp = row.querySelector("input");
    inp.value = v;
    inp._hl?.();
    fillMeta(row.querySelector(".ln-meta"), l);
  }
  markDirty();
});
wideTa.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return;
  if (e.key === "Enter" && !e.metaKey && !e.ctrlKey && !e.altKey) {
    e.preventDefault();
    const n = ED.page ? ED.page.lines.length : 0;
    const j = ED.sel + (e.shiftKey ? -1 : 1);
    if (j < 0 || j >= n) return;
    selectLine(j, "wide");
    const l = ED.page.lines[j];
    $("ed-wide-no").textContent = `${j + 1}行目（${l.role}）`;
    wideTa.value = l.text;
    wideTa._hl();
    wideTa.setSelectionRange(0, 0);
  } else if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    wideTa.blur();
  }
});

function toggleWide() {
  ED.wide = !ED.wide;
  saveFlag("tb-ed-wide", ED.wide);
  // 行の入力欄のカーソル位置を、広い入力欄に引き継ぐ
  const from = document.activeElement?.classList?.contains("ln-text") ? document.activeElement : null;
  showWide();
  menuSync();
  if (ED.wide && !wideTa.disabled) {
    const c = from ? from.selectionStart : wideTa.value.length;
    wideTa.focus();
    wideTa.setSelectionRange(c, c);
  } else if (!ED.wide && ED.sel >= 0) {
    focusLine(ED.sel);
  }
}
$("ed-wide-btn").addEventListener("mousedown", (e) => e.preventDefault());
$("ed-wide-btn").onclick = toggleWide;
