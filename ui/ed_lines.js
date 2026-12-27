// 対照編集：右の行ごとのテキスト（行の一覧・つなぐ／改行・ルビの札・行の入れ替え・役割と字下げ・数行の選択・入力欄のキー）
// （editor.js から分けた。2026-11-27）。行の決まりそのものは lines.js（Android 版と共有）

// ───────── 右：行ごとのテキスト ─────────

function rowClass(l, i) {
  return (
    "ln r-" + roleClass(l.role) +
    (isLow(l) ? " low" : "") +
    (l.ruby ? " ruby" : "") +
    (isSkipped(l) ? " dim" : "") +
    (i === ED.sel ? " sel" : "") +
    (inRange(i) ? " inrange" : "") +
    (l.flag != null ? " flagged" : "") +
    (l.hand ? " hand" : "")
  );
}

// ───────── 行の「つながる」スイッチ（joins） ─────────
// つながりの決まり（isSkipped・breaksAfter・syncLastJoin など）は ui/lines.js（Android 版と共有）

function fillJoinButton(btn, i) {
  const l = ED.page.lines[i];
  const last = i === lastTextIdx();
  const forced = forcedJoin(i);
  const tail = !last && !forced && !!l.joins && endTailNext(i);
  btn.hidden = isSkipped(l);
  btn.disabled = forced;
  btn.classList.toggle("on", !!l.joins || forced);
  btn.classList.toggle("last", last);
  btn.classList.toggle("forced", forced);
  const blank = !l.joins && !forced && l.blank > 0 ? `＋空${l.blank}` : ""; // この後の空行（段階10②）
  btn.textContent = forced ? "割注へ" : tail ? "末尾へ" : l.joins ? (last ? "次頁へ" : "つなぐ") : "改行" + blank;
  btn.title = forced
    ? "次の行が割注なので、必ずつなぎます（割注は行の中に入ります）"
    : tail
    ? keyLabel("次の行（地付き・字上げ）を、この行の末尾に続けて地に寄せます（署名・日付など）。「改行」にすると独立した行になります（⌘K）")
    : last
    ? keyLabel("ページの最後の行：次のページの最初の行につなぐか（「次のページに続く」と同じ）（⌘K）")
    : keyLabel("次の行に改行せずつなぐか、ここで改行して段落を分けるか（⌘K）");
  if (blank) btn.title += `\nこの後に空行×${l.blank}（${keyLabel("⇧⌘K")} で数を変える）`;
}
/** 役割や continues が変わったあと、全行のスイッチと画像の印を合わせる */
function refreshJoins() {
  syncLastJoin();
  ED.page.lines.forEach((_, i) => {
    const btn = $("ed-lines").querySelector(`.ln[data-i="${i}"] .tog.join`);
    if (btn) fillJoinButton(btn, i);
    refreshLineSvg(i);
  });
}
/** 行 i の前の行（柱・ノンブル・無視を除く）のスイッチを合わせる（行頭の地付きで「末尾へ」の表示が変わるため） */
function refreshJoinBefore(i) {
  const ls = ED.page.lines;
  let k = i - 1;
  while (k >= 0 && isSkipped(ls[k])) k--;
  if (k < 0) return;
  const btn = $("ed-lines").querySelector(`.ln[data-i="${k}"] .tog.join`);
  if (btn) fillJoinButton(btn, k);
}
function setJoin(i, v) {
  const l = ED.page.lines[i];
  if (!l || isSkipped(l) || forcedJoin(i)) return;
  if (i === lastTextIdx()) ED.page.continues = v;
  l.joins = v;
  if (v) l.blank = 0; // つなぐなら空行はない（段階10②）
  refreshJoins();
  markDirty();
}
/** この後の空行の数（段階10②）。1以上なら段落の終わり（改行。最後の行なら次のページに続かない） */
function setBlank(i, n) {
  const l = ED.page?.lines[i];
  if (!l || isSkipped(l) || forcedJoin(i)) return;
  l.blank = Math.max(0, Math.min(3, n));
  if (l.blank > 0) {
    if (i === lastTextIdx()) ED.page.continues = false;
    l.joins = false;
  }
  refreshJoins();
  markDirty();
}
/** ⇧⌘K：0→1→2→3→0 */
function cycleBlank(i = ED.sel) {
  const l = ED.page?.lines[i];
  if (l) setBlank(i, ((l.blank || 0) + 1) % 4);
}
function blankItems(l) {
  return [0, 1, 2, 3].map((n) => ({ id: "blank:" + n, label: n ? toZen(n) + "行" : "なし", checked: (l.blank || 0) === n }));
}

// ───────── ルビ ─────────
// ルビを本文に入れる決まり（rubyNotation・insertRubyInto など）は ui/lines.js

function fillMeta(meta, l) {
  meta.replaceChildren();
  if (isLow(l)) meta.append(el("span", "bd low", `自信度 ${Math.round(l.conf * 100)}%`));
  if (l.hand) meta.append(el("span", "bd hand", "手で直した枠"));
  if (l.ruby && !(l.rubies && l.rubies.length)) meta.append(el("span", "bd ruby", "ルビあり"));
  for (const r of l.rubies || []) {
    const inText = rubyInText(l, r);
    const chip = el("button", "rb-chip" + (inText ? " in" : ""), `${r.base}《${r.text}》`);
    chip.tabIndex = -1;
    chip.title = inText ? "読み取ったルビ（本文に入っています）" : "読み取ったルビ。押すと本文に入れます";
    chip.onclick = () => {
      const i = ED.page.lines.indexOf(l);
      if (insertRubyInto(l, r)) updateLineText(i);
    };
    meta.append(chip);
  }
  // 行の読み直しの候補（段階6）。押すと本文をその読みにする
  for (const c of l._cands || []) {
    const same = c.text === l.text;
    const chip = el("button", "rc-chip" + (same ? " in" : ""), c.text);
    chip.tabIndex = -1;
    chip.title = `読み直しの候補（${c.how}）` + (same ? "：いまの本文と同じ" : "。押すと本文をこの読みにします");
    chip.onclick = () => {
      const i = ED.page.lines.indexOf(l);
      l.text = c.text;
      updateLineText(i);
    };
    meta.append(chip);
  }
  if (l._cands && !l._cands.length) meta.append(el("span", "bd low", "読み直しても読めませんでした"));
  // 「読み直す」の印（Android などで付ける。2026-11-14）と、まとめて読み直した候補（l.cands）
  if (l.flag != null) {
    const f = el("button", "flag-tag", "読み直す" + (l.flag ? "：" + l.flag : "") + "　✕");
    f.tabIndex = -1;
    f.title = "「読み直す」の印。押すと印を外す（候補も消える）";
    f.onclick = () => setFlag(ED.page.lines.indexOf(l), null);
    meta.append(f);
    for (const c of l.cands || []) {
      const chip = el("button", "rc-chip", c.text);
      chip.tabIndex = -1;
      chip.title = `まとめて読み直した候補（${c.how}）。押すと本文をこの読みにして、印を外す`;
      chip.onclick = () => {
        const i = ED.page.lines.indexOf(l);
        l.text = c.text;
        l.flag = null;
        l.cands = null;
        updateLineText(i);
        refreshLineSvg(i);
      };
      meta.append(chip);
    }
    if (l.cands && !l.cands.length) meta.append(el("span", "bd low", "読み直しても違う読みはありませんでした"));
    if (!l.cands) meta.append(el("span", "note inline", "（ページ一覧の「印の行を読み直す」で候補を出せます）"));
  }
  if (l.text !== l.ocr && !(l.hand && !l.ocr)) meta.append(el("span", "ocr", "OCR：" + l.ocr));
  meta.hidden = !meta.childElementCount;
}

function renderLines() {
  const box = $("ed-lines");
  box.replaceChildren();
  ED.page.lines.forEach((l, i) => {
    const row = el("div", rowClass(l, i));
    row.dataset.i = i;

    const top = el("div", "ln-top");
    const no = el("span", "no", String(i + 1));
    no.title = "押すと行を選ぶ。上下にドラッグすると行を移す";
    no.onclick = (e) => {
      if (ED.dragged) return (ED.dragged = false);
      e.shiftKey ? extendRange(i, "image-nofocus") : selectLine(i, "text");
    };
    no.addEventListener("pointerdown", (e) => startLineDrag(e, i, no));

    const input = el("input", "ln-text");
    input.type = "text";
    input.spellcheck = false;
    input.value = l.text;
    input.addEventListener("focus", () => {
      ED.lastInput = input;
      selectLine(i, "text");
    });
    input.addEventListener("input", () => {
      l.text = input.value;
      fillMeta(meta, l);
      refreshJoinBefore(i);
      if (ED.sel === i) syncWideFrom(input);
      markDirty();
    });
    input.addEventListener("keydown", (e) => lineKeydown(e, i, input));

    // 字下げ（段落の頭）：ありのときだけ常に出す（なしのときは、選んだ行とマウスを載せた行だけ）
    const ind = el("button", "tog ind" + (l.indent ? " on" : ""), "字下げ");
    ind.title = "段落の頭（字下げあり）かどうか";
    ind.tabIndex = -1;
    ind.onclick = () => setIndent(i, !l.indent);

    // つなぐ／改行：「改行」と最後の行は常に出す（「つなぐ」は、選んだ行とマウスを載せた行だけ）
    const jn = el("button", "tog join");
    jn.tabIndex = -1;
    fillJoinButton(jn, i);
    jn.onclick = () => setJoin(i, !l.joins);

    // 役割：本文以外は小さな札で示す。変えるときは札を押すか、右クリック・メニュー（編集＞行の役割）
    const tag = el("button", "role-tag");
    tag.tabIndex = -1;
    tag.onclick = (e) => {
      selectLine(i, "text");
      popupMenu(roleItems(l), e);
    };
    fillRoleTag(tag, l);

    top.append(no, tag, hlWrap(input), ind, jn);
    const meta = el("div", "ln-meta");
    fillMeta(meta, l);
    row.append(top, meta);
    row.addEventListener("contextmenu", (e) => lineContextMenu(i, e));
    // ⇧クリック（入力欄の外）：ここまでの数行を選ぶ（範囲の注記用。段階7）
    row.addEventListener("mousedown", (e) => {
      if (!e.shiftKey || e.target === input || e.target.closest("button")) return;
      e.preventDefault();
      extendRange(i, "image-nofocus");
    });
    box.append(row);
  });
}

// ───────── 行の入れ替え（2026-11-13。OCRの読み順が違うとき） ─────────

/** from 行目を、いまの ins 行目の前へ移す（ins＝行数なら最後へ） */
function moveLine(from, ins) {
  const ls = ED.page?.lines;
  if (!ls || from < 0 || from >= ls.length || ins < 0 || ins > ls.length) return;
  if (ins > from) ins--;
  if (ins === from) return;
  const lastLine = ls[ED.lastIdx];
  const [l] = ls.splice(from, 1);
  ls.splice(ins, 0, l);
  ED.lastIdx = lastLine ? ls.indexOf(lastLine) : -2;
  ED.anchor = null;
  syncLastJoin();
  renderSvg();
  renderLines();
  ED.sel = -1;
  selectLine(ins, "image-nofocus");
  markDirty();
}
/** 選んでいる行を上（-1）・下（+1）の行と入れ替える */
function moveSel(d) {
  if (!ED.page || ED.sel < 0) return;
  moveLine(ED.sel, d < 0 ? ED.sel - 1 : ED.sel + 2);
}

/** 行番号を上下にドラッグして行を移す（押しただけなら行を選ぶ） */
function startLineDrag(e, i, handle) {
  if (e.button !== 0 || e.shiftKey || !ED.page) return;
  e.preventDefault(); // 文字の選択を始めない
  const box = $("ed-lines");
  const y0 = e.clientY;
  let dragging = false;
  let ins = -1;
  const rowOf = (k) => box.querySelector(`.ln[data-i="${k}"]`);
  const clear = () => {
    for (const r of box.querySelectorAll(".drop-before, .drop-after")) r.classList.remove("drop-before", "drop-after");
  };
  const move = (ev) => {
    if (!dragging) {
      if (Math.abs(ev.clientY - y0) < 5) return;
      dragging = true;
      rowOf(i)?.classList.add("dragging");
      document.body.classList.add("line-dragging"); // ドラッグ中は画面のどこでも文字を選ばない
      window.getSelection()?.removeAllRanges();
    }
    // 端に近ければ流す
    const br = box.getBoundingClientRect();
    if (ev.clientY < br.top + 24) box.scrollTop -= 12;
    else if (ev.clientY > br.bottom - 24) box.scrollTop += 12;
    const n = ED.page.lines.length;
    ins = n;
    for (let k = 0; k < n; k++) {
      const r = rowOf(k)?.getBoundingClientRect();
      if (r && ev.clientY < r.top + r.height / 2) {
        ins = k;
        break;
      }
    }
    clear();
    if (ins < n) rowOf(ins)?.classList.add("drop-before");
    else rowOf(n - 1)?.classList.add("drop-after");
  };
  const up = () => {
    handle.removeEventListener("pointermove", move);
    handle.removeEventListener("pointerup", up);
    handle.removeEventListener("pointercancel", up);
    clear();
    rowOf(i)?.classList.remove("dragging");
    document.body.classList.remove("line-dragging");
    if (dragging) {
      ED.dragged = true; // 続いて来る click で行を選び直さない
      setTimeout(() => (ED.dragged = false), 0);
      if (ins >= 0) moveLine(i, ins);
    }
  };
  handle.setPointerCapture(e.pointerId);
  handle.addEventListener("pointermove", move);
  handle.addEventListener("pointerup", up);
  handle.addEventListener("pointercancel", up);
}

function fillRoleTag(tag, l) {
  tag.textContent = l.role;
  tag.hidden = l.role === "本文";
  tag.className = "role-tag r-" + roleClass(l.role);
  tag.title = `役割：${l.role}（押すと変えられます）`;
}

// ───────── 行の役割・字下げ（段階6：メニュー・右クリックから） ─────────

function setRole(i, r) {
  if (r === IGNORED && ED.page?.lines[i]) return ignoreLine(i); // 選んだ行をまとめて。もう一度で本文に戻す
  const l = ED.page?.lines[i];
  if (!l || !ROLES.includes(r) || l.role === r) return;
  l.role = r;
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  if (row) {
    row.className = rowClass(l, i);
    fillRoleTag(row.querySelector(".role-tag"), l);
  }
  refreshJoins(); // 最後の行が変わることがある
  if (ED.sel === i) $("ed-wide-no").textContent = `${i + 1}行目（${l.role}）`;
  markDirty();
}

function setIndent(i, v) {
  const l = ED.page?.lines[i];
  if (!l) return;
  l.indent = v;
  $("ed-lines").querySelector(`.ln[data-i="${i}"] .tog.ind`)?.classList.toggle("on", v);
  refreshLineSvg(i);
  markDirty();
}

function roleItems(l) {
  return ROLES.map((r) => ({ id: "role:" + r, label: r, checked: l.role === r }));
}

/** 右クリックメニュー（Tauri のメニュー）。選ばれた項目は menu.js に "ctx." 付きで届く */
function popupMenu(items, e) {
  e?.preventDefault();
  e?.stopPropagation();
  invoke("popup_menu", { items }).catch(() => {});
}

/** 行の右クリック：その行を選び、役割・字下げ・つなぐと、よく使う注記を出す */
function lineContextMenu(i, e) {
  if (!ED.page) return;
  e.preventDefault();
  e.stopPropagation();
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  const inp = row?.querySelector("input");
  const inInput = e.currentTarget === row && e.target === inp;
  if (inp) ED.lastInput = inp; // 注記はこの行に入れる
  // 数行を選んでいて、その中の行なら選び直さない（範囲の注記をメニューから入れられるように）
  if (!inRange(i)) selectLine(i, e.currentTarget === row ? "text" : "image-nofocus");
  const l = ED.page.lines[i];
  const last = i === lastTextIdx();
  const items = [
    ...roleItems(l),
    { sep: true },
    { id: "indent", label: "段落の頭（字下げあり）", checked: !!l.indent },
    { id: "join", label: last ? "次のページにつなぐ" : "次の行につなぐ", checked: !!l.joins, enabled: !isSkipped(l) },
    { label: "この後に空行", items: blankItems(l), enabled: !isSkipped(l) && !forcedJoin(i) },
    { sep: true },
    { id: "annot:ruby", label: "ルビ" },
    { id: "annot:bouten", label: "傍点" },
    { id: "annot:tcy", label: "縦中横" },
    { id: "annot:wari", label: "割注" },
    { id: "annot:gaiji", label: "外字…" },
    { label: "字下げ", items: indentItems() },
    { id: "annot:chitsuki", label: "地付き" },
    { label: "地付き揃え", items: chisoroeItems("chisoroe") },
    { label: "地から字上げ", items: numItems("raise", "字上げ") },
    ...tailItems(),
    { label: "範囲", items: rangeItems() },
    { sep: true },
    { id: "line_up", label: "上の行と入れ替える", enabled: i > 0 },
    { id: "line_down", label: "下の行と入れ替える", enabled: i < ED.page.lines.length - 1 },
    { sep: true },
    { id: "reocr_line", label: "この行を読み直す" },
    { sep: true },
    { id: "frame_mode", label: "枠を直す", checked: !!(window.FR && FR.on && !FR.ignore) },
    { id: "frame_split", label: "枠を分ける…" },
    ...(ED.anchor != null && ED.anchor !== ED.sel ? [{ id: "frame_merge", label: "選んだ行の枠をまとめる" }] : []),
    { id: "frame_delete", label: ED.anchor != null && ED.anchor !== ED.sel ? "選んだ行（枠）を消す" : "この行（枠）を消す" },
    { id: "flag_line", label: l.flag != null ? "「読み直す」の印を外す" : "「読み直す」の印を付ける（あとでまとめて読み直す）" },
  ];
  if (inInput) items.push({ sep: true }, { predef: "cut" }, { predef: "copy" }, { predef: "paste" });
  popupMenu(items);
}

function indentItems() {
  return [1, 2, 3, 4, 5, 6].map((n) => ({ id: "annot:indent:" + n, label: toZen(n) + "字下げ" }));
}

/** l.text を変えたあと、入力欄と目印を合わせる */
function updateLineText(i) {
  const l = ED.page.lines[i];
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  if (!row) return;
  const inp = row.querySelector("input");
  inp.value = l.text;
  inp._hl?.();
  fillMeta(row.querySelector(".ln-meta"), l);
  refreshJoinBefore(i);
  if (ED.sel === i) syncWideFrom(inp);
  markDirty();
}

function selectLine(i, from) {
  if (!ED.page) return;
  const prev = ED.sel;
  ED.sel = i;
  if (!ED.keepAnchor && ED.anchor != null) {
    ED.anchor = null;
    markRange();
  }
  if (prev !== i) {
    for (const r of $("ed-lines").querySelectorAll(".ln.sel")) r.classList.remove("sel");
    for (const g of $("ed-svg").querySelectorAll("g.sel")) g.classList.remove("sel");
    $("ed-lines").querySelector(`.ln[data-i="${i}"]`)?.classList.add("sel");
    const g = $("ed-svg").querySelector(`g[data-i="${i}"]`);
    if (g) {
      g.classList.add("sel");
      g.parentNode.append(g); // 枠を最前面に
    }
  }
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  if (from === "image-nofocus") {
    row?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  } else if (from === "image" || from === "preview") {
    row?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    row?.querySelector("input")?.focus({ preventScroll: true });
  } else if (from === "wide") {
    row?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    scrollImageTo(i, false);
  } else {
    scrollImageTo(i, false);
  }
  if (prev !== i && from !== "wide") showWide();
  markPreviewSel(from !== "preview");
  if (window.frameDecorate) frameDecorate();
  menuSync();
}

// ───────── 数行の選択（段階7。範囲の注記を入れるため） ─────────
// 選んでいる範囲（selRange・inRange）は ui/lines.js

/** 範囲の印（行と画像の枠） */
function markRange() {
  for (const row of $("ed-lines").querySelectorAll(".ln")) row.classList.toggle("inrange", inRange(Number(row.dataset.i)));
  for (const g of $("ed-svg").querySelectorAll("g[data-i]")) g.classList.toggle("inrange", inRange(Number(g.dataset.i)));
}
/** 起点（いま選んでいる行）から i までを選ぶ */
function extendRange(i, how) {
  if (!ED.page) return;
  if (ED.anchor == null) ED.anchor = ED.sel >= 0 ? ED.sel : i;
  ED.keepAnchor = true;
  try {
    if (how === "focus") focusLine(i);
    else selectLine(i, how);
    if (ED.sel !== i) selectLine(i, how);
  } finally {
    ED.keepAnchor = false;
  }
  markRange();
  menuSync();
}

function focusLine(i, caret) {
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  const inp = row?.querySelector("input");
  if (!inp) return;
  inp.focus({ preventScroll: true });
  row.scrollIntoView({ block: "nearest" });
  const pos = Math.min(caret ?? inp.value.length, inp.value.length);
  inp.setSelectionRange(pos, pos);
}

function lineKeydown(e, i, input) {
  if (e.isComposing || e.keyCode === 229) return; // 日本語入力の変換中は触らない
  const n = ED.page.lines.length;
  if ((e.key === "ArrowDown" || e.key === "ArrowUp") && e.shiftKey && !e.metaKey && !e.ctrlKey && !e.altKey) {
    // ⇧↓／⇧↑：選ぶ行を広げる・縮める（範囲の注記用。段階7）
    e.preventDefault();
    const j = i + (e.key === "ArrowDown" ? 1 : -1);
    if (j >= 0 && j < n) extendRange(j, "focus");
    return;
  }
  if ((e.key === "ArrowDown" || e.key === "Enter") && !e.metaKey && !e.ctrlKey && !e.altKey) {
    e.preventDefault();
    if (i + 1 < n) focusLine(i + 1, e.key === "Enter" ? 0 : input.selectionStart);
  } else if (e.key === "ArrowUp" && !e.metaKey && !e.ctrlKey && !e.altKey) {
    e.preventDefault();
    if (i > 0) focusLine(i - 1, input.selectionStart);
  } else if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    input.blur();
  }
}
