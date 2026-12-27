// 行の枠を手で直す（段階9、仕様書8章）。対照編集の画像の上で、枠を足す・分ける・まとめる・消す・位置と大きさを直す。
// 操作そのもの（足す・分ける・保存の流れ・取り消しなど。Android 版と共有）は frames_core.js。ここは帯・取っ手・マウスとキー。
// 足した・分けた・大きさを直した枠は、すぐ読み直す（エンジンがなければ「読み直す」の印）。
// editor.js の ED・renderSvg・selectLine・reocrLines などを使う

var FR = {
  on: false, // 「枠を直す」か「ここは無視」の間
  ignore: false, // 「ここは無視」の間（囲んだ行・押した行を無視にする）
  undo: [], // 操作の前の行（取り消し用。ページを移ると消える）
  drag: null, // 描く・動かす・大きさを変える途中
  split: null, // 分ける位置を選んでいる途中 { i, axis, at }
  eatClick: false, // ドラッグの直後の click を無視する
  busy: false,
  nudge: null, // 矢印キーで動かしている途中 { i, box, timer }
};

function frameReset() {
  FR.undo = [];
  FR.split = null;
  FR.drag = null;
  if (FR.nudge) clearTimeout(FR.nudge.timer);
  FR.nudge = null;
  frameHint();
}

function frameMode(on, ignore = false) {
  FR.on = on;
  FR.ignore = on && ignore;
  FR.split = null;
  $("ed-frame").classList.toggle("on", on && !ignore);
  $("ed-ignore").classList.toggle("on", FR.ignore);
  $("ed-frame-bar").hidden = !on;
  for (const id of ["fr-split", "fr-merge", "fr-del"]) $(id).hidden = FR.ignore;
  $("ed-stage").classList.toggle("framing", on);
  applyFrameVis(); // 枠を隠していても、直している間は出す（段階10①）
  if (on && ED.view === "tate") setEdView("img");
  if (on && document.activeElement?.classList?.contains("ln-text")) document.activeElement.blur();
  frameDecorate();
  frameHint();
  menuSync();
}

function frameHint(text) {
  const h = $("fr-hint");
  if (!h) return;
  h.textContent =
    text ??
    (FR.ignore
      ? "本文に入れない所をドラッグで囲むか、枠をクリック（もう一度で戻す・Escで終わる）"
      : FR.split
      ? keyLabel("区切りの位置をクリック（⇧で向きを変える・Escでやめる）")
      : keyLabel("空いたところをドラッグで足す・取っ手で大きさ・⌥クリックで分ける・⌫で消す"));
  frameButtons();
}

/** 帯のボタン（分ける・まとめる・消す・戻す）が使えるか。行を選び直すたびに合わせる */
function frameButtons() {
  if (!$("fr-undo")) return;
  $("fr-undo").disabled = !FR.undo.length || FR.busy;
  const sel = ED.page && ED.sel >= 0;
  $("fr-split").disabled = !sel || FR.busy;
  $("fr-del").disabled = !sel || FR.busy;
  $("fr-merge").disabled = !(sel && ED.anchor != null && ED.anchor !== ED.sel) || FR.busy;
}

// ───────── 取っ手・区切りの線・描いている枠 ─────────

function frameDecorate() {
  const svg = $("ed-svg");
  if (!svg) return;
  svg.querySelector(".fr-deco")?.remove();
  if (!FR.on || !ED.page) return;
  frameButtons(); // 行を選び直したとき（selectLine から呼ばれる）にボタンも合わせる
  const g = svgEl("g", { class: "fr-deco" });
  const s = ED.zoom.scale || 1;
  const l = ED.page.lines[ED.sel];
  const nb = FR.nudge && FR.nudge.i === ED.sel ? FR.nudge.box : null;
  const box = FR.drag?.box || nb || (l && l.box);
  if (FR.drag?.box) g.append(svgEl("rect", { x: box[0], y: box[1], width: box[2], height: box[3], class: "fr-ghost", "vector-effect": "non-scaling-stroke" }));
  if (nb && !FR.drag) g.append(svgEl("rect", { x: nb[0], y: nb[1], width: nb[2], height: nb[3], class: "fr-ghost", "vector-effect": "non-scaling-stroke" }));
  if (l && !FR.split && !FR.ignore && (!FR.drag || FR.drag.kind !== "draw")) {
    const hs = 9 / s; // 取っ手の大きさ（画面で 9px）
    const [x, y, w, h] = box;
    const pts = {
      nw: [x, y], n: [x + w / 2, y], ne: [x + w, y], e: [x + w, y + h / 2],
      se: [x + w, y + h], s: [x + w / 2, y + h], sw: [x, y + h], w: [x, y + h / 2],
    };
    for (const [k, [px, py]] of Object.entries(pts)) {
      const r = svgEl("rect", { x: px - hs / 2, y: py - hs / 2, width: hs, height: hs, class: "fr-handle h-" + k, "data-h": k, "vector-effect": "non-scaling-stroke" });
      g.append(r);
    }
  }
  if (FR.split && FR.split.at != null) {
    const b = ED.page.lines[FR.split.i]?.box;
    if (b) {
      const a = FR.split.at;
      const ln = FR.split.axis === "x"
        ? { x1: a, y1: b[1] - 4 / s, x2: a, y2: b[1] + b[3] + 4 / s }
        : { x1: b[0] - 4 / s, y1: a, x2: b[0] + b[2] + 4 / s, y2: a };
      g.append(svgEl("line", { ...ln, class: "fr-cut", "vector-effect": "non-scaling-stroke" }));
    }
  }
  svg.append(g);
}

// ───────── frames_core.js から呼ばれるもの ─────────

function frameBusy() {
  frameHint("…");
}
function frameReady() {
  frameHint();
}
function frameFailed(e) {
  setSaveState(String(e), "ng");
}
function frameUndone() {
  setSaveState("枠の操作を取り消しました", "ok");
}

/** 保存したあと：足した・分けた・大きさを直した枠を読み直す */
async function frameDone(r, read) {
  if (r.ignored) setSaveState(`${r.ignored}にしました`, "ok"); // 長い知らせは、上の帯のボタンを動かしてしまう
  if (!read.length) return;
  if (engineOk) await reocrLines(read);
  else setSaveState("OCRエンジンがないので、足した枠には「読み直す」の印を付けました", "ok");
}

/** 分ける行の入力欄にカーソルがあれば、その位置 */
function frameTextAt(i) {
  const inp = $("ed-lines").querySelector(`.ln[data-i="${i}"] input`);
  return inp && ED.lastInput === inp ? frameCaretAt(inp.value, inp.selectionStart ?? 0) : null;
}

/** 保存したページを読み直し、sel 行目を選ぶ */
async function frameReload(sel) {
  const b = currentBook();
  const id = b.pages[ED.idx].id;
  const p = await invoke("load_page", { dir: b.dir, id });
  p.lines.forEach((l, k) => {
    l._o = k;
    l._was = l.box.slice();
  });
  ED.page = p;
  ED.lastIdx = -2;
  ED.lastSaved = undefined;
  ED.anchor = null;
  ED.sel = -1;
  syncLastJoin();
  renderHeader();
  renderSvg();
  const top = $("ed-lines").scrollTop;
  renderLines();
  $("ed-lines").scrollTop = top;
  $("ed-ruby-all").hidden = !p.lines.some((l) => l.rubies && l.rubies.length);
  if (sel >= 0 && sel < p.lines.length) selectLine(sel, "image-nofocus");
  if (ED.view === "tate") refreshPreview(false);
  frameDecorate();
  menuSync();
}

/** 新しくできた行に、エンジンがなければ「読み直す」の印を付ける（Mac でもあとでまとめて読めるように） */
function frameMark(l) {
  l._base = true;
  if (!engineOk && l.flag == null) {
    l.flag = FR_FLAG;
    l.cands = null;
  }
  return l;
}

/** 分ける位置を選ぶ（i 行目。縦書きは左右、横書きは上下に分けるのが初め。⇧で向きを変える） */
function frameStartSplit(i = ED.sel) {
  const l = ED.page?.lines[i];
  if (!l) return;
  if (!FR.on || FR.ignore) frameMode(true);
  if (ED.sel !== i) selectLine(i, "image-nofocus");
  FR.split = { i, axis: isVert(l.box) ? "x" : "y", at: null };
  frameDecorate();
  frameHint();
}

/** 読まない領域のメニュー */
function markMenu(k, e) {
  const m = ED.page?.marks?.[k];
  if (!m) return;
  popupMenu([{ id: "frame_mark:" + k, label: `この領域（${markRoles(m)}）を行にする` }], e);
}

// ───────── ポインタ ─────────

function frameHit(e) {
  const g = e.target.closest?.("g[data-i]");
  return g ? Number(g.dataset.i) : -1;
}

$("ed-svg").addEventListener(
  "pointerdown",
  (e) => {
    if (!FR.on || !ED.page || e.button !== 0 || FR.busy) return;
    const p = framePoint(e);
    // 分ける位置
    if (FR.split) {
      const b = ED.page.lines[FR.split.i]?.box;
      e.preventDefault();
      e.stopPropagation();
      if (b && p[0] > b[0] && p[0] < b[0] + b[2] && p[1] > b[1] && p[1] < b[1] + b[3]) {
        const { i, axis } = FR.split;
        FR.split = null;
        frameSplit(i, axis, axis === "x" ? p[0] : p[1]);
      }
      return;
    }
    const h = e.target.dataset?.h;
    const hit = frameHit(e);
    if (FR.ignore) {
      // 本文に入れない所：どこから引いても囲む。動かさずに離したら、その枠だけ
      e.preventDefault();
      FR.drag = { kind: "draw", p0: p, hit, orig: null, box: null, moved: false, mark: null };
      $("ed-svg").setPointerCapture(e.pointerId);
      return;
    }
    if (e.altKey && hit >= 0) {
      e.preventDefault();
      e.stopPropagation();
      frameStartSplit(hit);
      return;
    }
    let kind = null;
    if (h && ED.sel >= 0) kind = "resize";
    else if (hit >= 0 && hit === ED.sel) kind = "move";
    else if (hit < 0) kind = "draw";
    if (!kind) return; // ほかの枠は click で選ぶ
    e.preventDefault();
    const l = ED.page.lines[ED.sel];
    FR.drag = { kind, h, p0: p, orig: l ? l.box.slice() : null, box: null, moved: false, mark: e.target.dataset?.m ?? null };
    $("ed-svg").setPointerCapture(e.pointerId);
  },
  true
);

$("ed-svg").addEventListener("pointermove", (e) => {
  if (!FR.on || !ED.page) return;
  const p = framePoint(e);
  if (FR.split) {
    const b = ED.page.lines[FR.split.i]?.box;
    if (!b) return;
    const axis = isVert(b) !== e.shiftKey ? "x" : "y"; // 縦書きは左右に分ける（⇧で上下）
    FR.split.axis = axis;
    const inside = p[0] > b[0] && p[0] < b[0] + b[2] && p[1] > b[1] && p[1] < b[1] + b[3];
    FR.split.at = inside ? (axis === "x" ? p[0] : p[1]) : null;
    frameDecorate();
    return;
  }
  const d = FR.drag;
  if (!d) return;
  const dx = p[0] - d.p0[0], dy = p[1] - d.p0[1];
  if (!d.moved && Math.hypot(dx, dy) * ED.zoom.scale < 3) return;
  d.moved = true;
  d.box = frameDragBox(d, p);
  frameDecorate();
});

function frameDragEnd(e) {
  const d = FR.drag;
  if (!d) return;
  FR.drag = null;
  try {
    $("ed-svg").releasePointerCapture(e.pointerId);
  } catch (_) {}
  if (FR.ignore) {
    frameDecorate();
    if (e.type === "pointercancel") return;
    const idxs = d.box ? linesInBox(d.box) : d.hit >= 0 ? [d.hit] : [];
    if (idxs.length) frameIgnore(idxs);
    else if (d.box) setSaveState("行がありません", "");
    return;
  }
  if (!d.moved || !d.box) {
    frameDecorate();
    if (d.kind === "draw" && d.mark != null) {
      // 読まない領域を押した：「この領域を行にする」
      markMenu(Number(d.mark), e);
      return;
    }
    if (d.kind === "draw" && ED.sel >= 0) {
      // 空いたところを押しただけ：選んだ行を解く
      ED.anchor = null;
      selectLine(ED.sel, "image-nofocus");
    }
    return;
  }
  FR.eatClick = true;
  setTimeout(() => (FR.eatClick = false), 0);
  const box = frameClip(d.box, ED.size);
  if (!box) {
    frameDecorate();
    return;
  }
  if (d.kind === "draw") frameAdd(box);
  else frameSetBox(ED.sel, box);
}
$("ed-svg").addEventListener("pointerup", frameDragEnd);
$("ed-svg").addEventListener("pointercancel", frameDragEnd);

// ───────── キー（枠を直している間、入力欄の外で） ─────────

document.addEventListener(
  "keydown",
  (e) => {
    if (currentView !== "edit" || !FR.on || e.isComposing || isTextField(document.activeElement)) return;
    if (document.querySelector("dialog[open]")) return; // ダイアログの間は効かせない
    const cmd = e.metaKey || e.ctrlKey;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (FR.split) {
        FR.split = null;
        frameDecorate();
        frameHint();
      } else frameMode(false);
    } else if (FR.ignore) {
      return; // 「ここは無視」の間は、枠を消す・動かすキーは効かせない
    } else if ((e.key === "Backspace" || e.key === "Delete") && !cmd && ED.sel >= 0) {
      e.preventDefault();
      e.stopPropagation();
      frameDelete();
    } else if (e.key.startsWith("Arrow") && !cmd && !e.altKey && ED.sel >= 0) {
      // 矢印キーで1px（⇧で10px）動かす。少し待ってからまとめて直す
      e.preventDefault();
      e.stopPropagation();
      const i = ED.sel;
      const step = e.shiftKey ? 10 : 1;
      const v = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
      if (!FR.nudge || FR.nudge.i !== i) FR.nudge = { i, box: ED.page.lines[i].box.slice(), timer: null };
      FR.nudge.box[0] += v[0];
      FR.nudge.box[1] += v[1];
      clearTimeout(FR.nudge.timer);
      FR.nudge.timer = setTimeout(() => {
        const n = FR.nudge;
        FR.nudge = null;
        if (n && ED.page) frameSetBox(n.i, n.box);
      }, 700);
      frameDecorate();
    }
  },
  true
);

// ───────── ボタン ─────────

$("ed-frame").onclick = () => frameMode(!FR.on || FR.ignore);
$("ed-ignore").onclick = () => ED.page && frameMode(!FR.ignore, true);
$("fr-split").onclick = () => frameStartSplit();
$("fr-merge").onclick = () => frameMerge();
$("fr-del").onclick = () => frameDelete();
$("fr-undo").onclick = () => frameUndo();
