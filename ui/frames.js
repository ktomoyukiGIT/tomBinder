// 行の枠を手で直す（段階9、仕様書8章）。対照編集の画像の上で、枠を足す・分ける・まとめる・消す・位置と大きさを直す。
// 操作のたびに、それまでの変更を保存してから行を組み直し、すぐ保存してページを読み直す（保存は editor.js の flushSave。
// 行ごとの src と base で送る）。足した・分けた・大きさを直した枠は、すぐ読み直す（エンジンがなければ「読み直す」の印）。
// editor.js の ED・renderSvg・selectLine・flushSave・reocrLines などを使う

var FR = {
  on: false, // 「枠を直す」の間
  undo: [], // 操作の前の行（取り消し用。ページを移ると消える）
  drag: null, // 描く・動かす・大きさを変える途中
  split: null, // 分ける位置を選んでいる途中 { i, axis, at }
  eatClick: false, // ドラッグの直後の click を無視する
  busy: false,
  nudge: null, // 矢印キーで動かしている途中 { i, box, timer }
};
const FR_MIN = 6; // 足す枠の最小の大きさ（画像の座標）
const FR_FLAG = "枠を直した";

function frameReset() {
  FR.undo = [];
  FR.split = null;
  FR.drag = null;
  if (FR.nudge) clearTimeout(FR.nudge.timer);
  FR.nudge = null;
  frameHint();
}

function frameMode(on) {
  FR.on = on;
  FR.split = null;
  $("ed-frame").classList.toggle("on", on);
  $("ed-frame-bar").hidden = !on;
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
    (FR.split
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

/** 画像の座標（ポインタの位置から） */
function framePoint(e) {
  const r = $("ed-svg").getBoundingClientRect();
  return [(e.clientX - r.left) / ED.zoom.scale, (e.clientY - r.top) / ED.zoom.scale];
}

const isVert = (b) => b[3] >= b[2];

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
  if (l && !FR.split && (!FR.drag || FR.drag.kind !== "draw")) {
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

// ───────── 操作の共通の流れ ─────────

/** 操作の前の行（取り消し用）。保存のあとで取る */
function frameSnapshot() {
  return {
    lines: ED.page.lines.map((l) => JSON.parse(JSON.stringify(plainLine(l)))),
    marks: JSON.parse(JSON.stringify(ED.page.marks || [])),
  };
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
  renderLines();
  $("ed-ruby-all").hidden = !p.lines.some((l) => l.rubies && l.rubies.length);
  if (sel >= 0 && sel < p.lines.length) selectLine(sel, "image-nofocus");
  if (ED.view === "tate") refreshPreview(false);
  frameDecorate();
  menuSync();
}

/** 枠の操作をする。fn は ED.page.lines を変え、{ sel: 選ぶ行, read: 読み直す行 } を返す（やめるなら null） */
async function frameChange(fn) {
  if (!ED.page || FR.busy) return;
  FR.busy = true;
  frameHint("…");
  try {
    if (!(await flushSave())) return;
    const snap = frameSnapshot();
    let r;
    try {
      r = await fn();
    } catch (e) {
      setSaveState(String(e), "ng");
      return;
    }
    if (!r) return;
    FR.undo.push(snap);
    if (FR.undo.length > 30) FR.undo.shift();
    ED.dirty = true;
    const ok = await flushSave();
    const ls = ED.page.lines;
    const sel = r.sel ? ls.indexOf(r.sel) : Math.min(ED.sel, ls.length - 1);
    const read = (r.read || []).map((l) => ls.indexOf(l)).filter((k) => k >= 0);
    if (!ok) {
      // 保存できなければ、ファイルのとおりに戻す
      FR.undo.pop();
      await frameReload(ED.sel);
      return;
    }
    await frameReload(sel);
    if (read.length) {
      if (engineOk) await reocrLines(read);
      else setSaveState("OCRエンジンがないので、足した枠には「読み直す」の印を付けました", "ok");
    }
  } finally {
    FR.busy = false;
    frameHint();
  }
}

/** i 行目の前の行（柱・ノンブルを除く）の joins を、自動判定し直すようにする */
function frameResetJoinBefore(i) {
  const ls = ED.page.lines;
  let k = i - 1;
  while (k >= 0 && isSkipped(ls[k])) k--;
  if (k >= 0) {
    ls[k].joins = null;
    ls[k]._base = true;
  }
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

function frameOp(op, lines) {
  const b = currentBook();
  return invoke("frame_op", { dir: b.dir, id: b.pages[ED.idx].id, op, lines: lines.map(plainLine) });
}

// ───────── 足す・分ける・まとめる・消す・位置と大きさ ─────────

function frameAdd(box) {
  return frameChange(async () => {
    const out = await frameOp({ op: "add", box: box.map(Math.round) }, ED.page.lines);
    const nl = frameMark(out.lines[0]);
    nl._o = null;
    ED.page.lines.splice(out.at, 0, nl);
    frameResetJoinBefore(out.at);
    return { sel: nl, read: [nl] };
  });
}

/** i 行目を axis（"x"＝左右、"y"＝上下）の at の位置で分ける。入力欄にカーソルがあれば、テキストもそこで分ける */
function frameSplit(i, axis, at) {
  return frameChange(async () => {
    const l = ED.page.lines[i];
    if (!l) return null;
    const inp = $("ed-lines").querySelector(`.ln[data-i="${i}"] input`);
    let textAt = null;
    if (inp && ED.lastInput === inp) {
      const c = [...inp.value.slice(0, inp.selectionStart ?? 0)].length;
      if (c > 0 && c < [...inp.value].length) textAt = c;
    }
    const op = { op: "split", axis, cut: Math.round(at) };
    if (textAt != null) op.text_at = textAt;
    const out = await frameOp(op, [l]);
    const [a, c] = out.lines.map(frameMark);
    a._o = l._o;
    c._o = null;
    ED.page.lines.splice(i, 1, a, c);
    return { sel: a, read: [a, c] };
  });
}

function frameMerge() {
  const r = selRange();
  if (!r || r[1] <= r[0]) return;
  return frameChange(async () => {
    const [a, b] = r;
    const ls = ED.page.lines.slice(a, b + 1);
    const out = await frameOp({ op: "merge" }, ls);
    const m = frameMark(out.lines[0]);
    m._o = ls[0]._o;
    ED.page.lines.splice(a, b - a + 1, m);
    return { sel: m, read: [m] };
  });
}

function frameDelete() {
  const r = selRange();
  if (!r) return;
  return frameChange(async () => {
    const [a, b] = r;
    ED.page.lines.splice(a, b - a + 1);
    const ls = ED.page.lines;
    return { sel: ls[Math.min(a, ls.length - 1)] || null, read: [] };
  });
}

/** 読まない領域（marks の k 番目。柱・ノンブル・図版など）を行にする。領域は除き、行はすぐ読み直す */
function frameFromMark(k) {
  return frameChange(async () => {
    const m = ED.page.marks?.[k];
    if (!m) return null;
    const out = await frameOp({ op: "add", box: m.box }, ED.page.lines);
    const nl = frameMark(out.lines[0]);
    nl._o = null;
    ED.page.lines.splice(out.at, 0, nl);
    frameResetJoinBefore(out.at);
    // 同じ位置に重なった領域（柱とノンブルの両方など）もまとめて除く
    ED.page.marks = ED.page.marks.filter((x) => String(x.box) !== String(m.box));
    ED.page._marks = true;
    return { sel: nl, read: [nl] };
  });
}

function frameSetBox(i, box) {
  return frameChange(async () => {
    const l = ED.page.lines[i];
    if (!l) return null;
    l.box = box.map(Math.round);
    l.hand = true;
    l.cands = null;
    frameMark(l);
    return { sel: l, read: [l] };
  });
}

async function frameUndo() {
  if (!FR.undo.length || FR.busy || !ED.page) return;
  FR.busy = true;
  try {
    if (!(await flushSave())) return;
    const snap = FR.undo.pop();
    const sel = ED.sel;
    ED.page.lines = snap.lines.map((l) => ({ ...l, _o: null, _base: true }));
    ED.page.marks = snap.marks;
    ED.page._marks = true;
    ED.dirty = true;
    if (await flushSave()) await frameReload(Math.min(sel, snap.lines.length - 1));
    setSaveState("枠の操作を取り消しました", "ok");
  } finally {
    FR.busy = false;
    frameHint();
  }
}

/** 分ける位置を選ぶ（i 行目。縦書きは左右、横書きは上下に分けるのが初め。⇧で向きを変える） */
function frameStartSplit(i = ED.sel) {
  const l = ED.page?.lines[i];
  if (!l) return;
  if (!FR.on) frameMode(true);
  if (ED.sel !== i) selectLine(i, "image-nofocus");
  FR.split = { i, axis: isVert(l.box) ? "x" : "y", at: null };
  frameDecorate();
  frameHint();
}

/** 同じ位置に重なった領域の役割（「柱・ノンブル」など） */
function markRoles(m) {
  return [...new Set(ED.page.marks.filter((x) => String(x.box) === String(m.box)).map((x) => x.role))].join("・");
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
  if (d.kind === "draw") {
    d.box = [Math.min(p[0], d.p0[0]), Math.min(p[1], d.p0[1]), Math.abs(dx), Math.abs(dy)];
  } else if (d.kind === "move") {
    const o = d.orig;
    d.box = [o[0] + dx, o[1] + dy, o[2], o[3]];
  } else {
    let [x, y, w, h] = d.orig;
    let x2 = x + w, y2 = y + h;
    if (d.h.includes("w")) x = Math.min(x + dx, x2 - FR_MIN);
    if (d.h.includes("e")) x2 = Math.max(x2 + dx, x + FR_MIN);
    if (d.h.includes("n")) y = Math.min(y + dy, y2 - FR_MIN);
    if (d.h.includes("s")) y2 = Math.max(y2 + dy, y + FR_MIN);
    d.box = [x, y, x2 - x, y2 - y];
  }
  frameDecorate();
});

function frameDragEnd(e) {
  const d = FR.drag;
  if (!d) return;
  FR.drag = null;
  try {
    $("ed-svg").releasePointerCapture(e.pointerId);
  } catch (_) {}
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
  const [W, H] = ED.size;
  const b = d.box;
  const box = [Math.max(0, b[0]), Math.max(0, b[1]), 0, 0];
  box[2] = Math.min(W, b[0] + b[2]) - box[0];
  box[3] = Math.min(H, b[1] + b[3]) - box[1];
  if (box[2] < FR_MIN || box[3] < FR_MIN) {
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

$("ed-frame").onclick = () => frameMode(!FR.on);
$("fr-split").onclick = () => frameStartSplit();
$("fr-merge").onclick = () => frameMerge();
$("fr-del").onclick = () => frameDelete();
$("fr-undo").onclick = () => frameUndo();
