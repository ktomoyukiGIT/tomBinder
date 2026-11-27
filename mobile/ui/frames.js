// 行の枠を手で直す（Android 版。段階9、仕様書8章）。画像のタブの「枠」で、枠を足す・分ける・消す・まとめる・
// 位置と大きさを直す。操作のたびに保存して、ページを読み直す（保存の形は Mac 版の ui/frames.js と同じ）。
// Android では読めないので、足した・分けた・大きさを直した枠には「読み直す」の印（枠を直した）を付け、Mac の
// 「印の行を読み直す」で読む。候補はここでも選べる。
// 1本指：描く・動かす・取っ手・区切りの線。2本指：拡大・縮小・移動（editor.js）

var FR = {
  on: false,
  undo: [],
  add: false, // 「＋」を押して、描くのを待っている
  drag: null,
  split: null, // { i, axis, at }
  eatClick: false,
  busy: false,
  pointers: 0,
};
const FR_MIN = 6;
const FR_FLAG = "枠を直した";

function frameReset() {
  FR.undo = [];
  FR.add = false;
  FR.split = null;
  FR.drag = null;
  frameBar();
}

function frameMode(on) {
  FR.on = on;
  FR.add = false;
  FR.pointers = 0;
  FR.split = null;
  $("ed-stage").classList.toggle("framing", on);
  $("fr-toggle").classList.toggle("on", on);
  applyFrameVis(); // 枠を隠していても、直している間は出す（段階10①）
  frameDecorate();
  frameBar();
}

/** 長押しのメニューから：その行を選んで「枠」に入る */
function frameOpenFor(i) {
  setTab("img");
  if (!FR.on) frameMode(true);
  selectLine(i);
}

const isVert = (b) => b[3] >= b[2];

function framePoint(e) {
  const r = $("ed-svg").getBoundingClientRect();
  return [(e.clientX - r.left) / ED.zoom.scale, (e.clientY - r.top) / ED.zoom.scale];
}

// ───────── 下の帯 ─────────

function frameBar() {
  const bar = $("fr-bar");
  if (!bar) return;
  bar.hidden = !FR.on;
  $("ed-selline").hidden = FR.on || !ED.page?.lines[ED.sel];
  if (!FR.on) return;
  bar.replaceChildren();
  const btn = (label, act, opt = {}) => {
    const b = document.createElement("button");
    b.textContent = label;
    b.disabled = !!opt.disabled || FR.busy;
    if (opt.on) b.classList.add("on");
    b.onclick = act;
    bar.append(b);
    return b;
  };
  const hint = (t) => {
    const s = document.createElement("span");
    s.className = "fr-hint";
    s.textContent = t;
    bar.append(s);
  };
  if (FR.split) {
    const vert = FR.split.axis === "x";
    hint("線を動かして位置を決める");
    btn(vert ? "｜左右に" : "―上下に", () => {
      const b = ED.page.lines[FR.split.i].box;
      FR.split.axis = vert ? "y" : "x";
      FR.split.at = FR.split.axis === "x" ? b[0] + b[2] / 2 : b[1] + b[3] / 2;
      frameDecorate();
      frameBar();
    });
    btn("決定", () => {
      const { i, axis, at } = FR.split;
      FR.split = null;
      frameSplit(i, axis, at);
    });
    btn("やめる", () => {
      FR.split = null;
      frameDecorate();
      frameBar();
    });
    return;
  }
  const sel = ED.page && ED.sel >= 0;
  const multi = sel && ED.anchor != null && ED.anchor !== ED.sel;
  btn("＋足す", () => {
    FR.add = !FR.add;
    frameBar();
    if (FR.add) toast("指で枠を描いてください");
  }, { on: FR.add });
  btn("分ける", frameStartSplit, { disabled: !sel });
  if (multi) btn("まとめる", frameMerge);
  btn("消す", frameDelete, { disabled: !sel });
  btn("元に戻す", frameUndo, { disabled: !FR.undo.length });
  btn("完了", () => frameMode(false));
}

// ───────── 取っ手・区切りの線・描いている枠 ─────────

function frameDecorate() {
  const svg = $("ed-svg");
  svg.querySelector(".fr-deco")?.remove();
  if (!FR.on || !ED.page) return;
  const g = svgEl("g", { class: "fr-deco" });
  const s = ED.zoom.scale || 1;
  const l = ED.page.lines[ED.sel];
  if (FR.drag?.box) {
    const b = FR.drag.box;
    g.append(svgEl("rect", { x: b[0], y: b[1], width: b[2], height: b[3], class: "fr-ghost", "vector-effect": "non-scaling-stroke" }));
  }
  if (l && !FR.split && (!FR.drag || FR.drag.kind !== "draw")) {
    const [x, y, w, h] = FR.drag?.box || l.box;
    const vs = 12 / s, hs = 34 / s; // 見た目は 12px、触れる範囲は 34px
    const pts = {
      nw: [x, y], n: [x + w / 2, y], ne: [x + w, y], e: [x + w, y + h / 2],
      se: [x + w, y + h], s: [x + w / 2, y + h], sw: [x, y + h], w: [x, y + h / 2],
    };
    for (const [k, [px, py]] of Object.entries(pts)) {
      g.append(svgEl("rect", { x: px - hs / 2, y: py - hs / 2, width: hs, height: hs, class: "fr-hit", "data-h": k }));
      g.append(svgEl("rect", { x: px - vs / 2, y: py - vs / 2, width: vs, height: vs, class: "fr-handle", "vector-effect": "non-scaling-stroke" }));
    }
  }
  if (FR.split) {
    const b = ED.page.lines[FR.split.i]?.box;
    if (b) {
      const a = FR.split.at;
      const ln = FR.split.axis === "x"
        ? { x1: a, y1: b[1] - 6 / s, x2: a, y2: b[1] + b[3] + 6 / s }
        : { x1: b[0] - 6 / s, y1: a, x2: b[0] + b[2] + 6 / s, y2: a };
      g.append(svgEl("line", { ...ln, class: "fr-cut", "vector-effect": "non-scaling-stroke" }));
    }
  }
  svg.append(g);
}

// ───────── 操作の共通の流れ（Mac 版と同じ） ─────────

function frameSnapshot() {
  return {
    lines: ED.page.lines.map((l) => JSON.parse(JSON.stringify(plainLine(l)))),
    marks: JSON.parse(JSON.stringify(ED.page.marks || [])),
  };
}

async function frameReload(sel) {
  const p = await invoke("load_page", { dir: BOOK.dir, id: BOOK.pages[ED.idx].id });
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
  renderSvg();
  renderLines();
  if (sel >= 0 && sel < p.lines.length) selectLine(sel);
  renderSelLine();
  renderCrop();
  frameDecorate();
}

async function frameChange(fn) {
  if (!ED.page || FR.busy) return;
  FR.busy = true;
  frameBar();
  try {
    if (!(await flushSave())) return;
    const snap = frameSnapshot();
    let r;
    try {
      r = await fn();
    } catch (e) {
      toast(String(e), 4000);
      return;
    }
    if (!r) return;
    FR.undo.push(snap);
    if (FR.undo.length > 30) FR.undo.shift();
    ED.dirty = true;
    const ok = await flushSave();
    const ls = ED.page.lines;
    const sel = r.sel ? ls.indexOf(r.sel) : Math.min(ED.sel, ls.length - 1);
    if (!ok) {
      FR.undo.pop();
      await frameReload(ED.sel);
      return;
    }
    await frameReload(sel);
    if (r.msg) toast(r.msg);
  } finally {
    FR.busy = false;
    frameBar();
  }
}

function frameResetJoinBefore(i) {
  const ls = ED.page.lines;
  let k = i - 1;
  while (k >= 0 && isSkipped(ls[k])) k--;
  if (k >= 0) {
    ls[k].joins = null;
    ls[k]._base = true;
  }
}

/** 新しくできた行・大きさを直した行に「読み直す」の印を付ける（Mac でまとめて読む） */
function frameMark(l) {
  l._base = true;
  if (l.flag == null) l.flag = FR_FLAG;
  l.cands = null;
  return l;
}

function frameOp(op, lines) {
  return invoke("frame_op", { dir: BOOK.dir, id: BOOK.pages[ED.idx].id, op, lines: lines.map(plainLine) });
}

const READ_MSG = "「読み直す」の印を付けました（Mac の「印の行を読み直す」で読めます）";

function frameAdd(box) {
  return frameChange(async () => {
    const out = await frameOp({ op: "add", box: box.map(Math.round) }, ED.page.lines);
    const nl = frameMark(out.lines[0]);
    nl._o = null;
    ED.page.lines.splice(out.at, 0, nl);
    frameResetJoinBefore(out.at);
    return { sel: nl, msg: `${out.at + 1}行目に足しました。` + READ_MSG };
  });
}

function frameSplit(i, axis, at) {
  return frameChange(async () => {
    const l = ED.page.lines[i];
    if (!l) return null;
    // エディタのタブで、その行の入力欄にカーソルを置いていれば、テキストもそこで分ける
    let textAt = null;
    const ta = rowOf(i)?.querySelector("textarea");
    if (ta && ED.lastInput === ta) {
      const c = [...ta.value.slice(0, ED.lastSel?.[0] ?? 0)].length;
      if (c > 0 && c < [...ta.value].length) textAt = c;
    }
    const op = { op: "split", axis, cut: Math.round(at) };
    if (textAt != null) op.text_at = textAt;
    const out = await frameOp(op, [l]);
    const [a, c] = out.lines.map(frameMark);
    a._o = l._o;
    c._o = null;
    ED.page.lines.splice(i, 1, a, c);
    return { sel: a, msg: "分けました。" + READ_MSG };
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
    return { sel: m, msg: `${b - a + 1}行をまとめました` };
  });
}

function frameDelete() {
  const r = selRange();
  if (!r) return;
  return frameChange(async () => {
    const [a, b] = r;
    ED.page.lines.splice(a, b - a + 1);
    const ls = ED.page.lines;
    return { sel: ls[Math.min(a, ls.length - 1)] || null, msg: (b > a ? `${b - a + 1}行を` : "") + "消しました（「元に戻す」で戻せます）" };
  });
}

/** 読まない領域（marks の k 番目。柱・ノンブル・図版など）を行にする。領域は除き、「読み直す」の印を付ける */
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
    return { sel: nl, msg: `読まない領域を${out.at + 1}行目にしました。` + READ_MSG };
  });
}

function frameSetBox(i, box) {
  return frameChange(async () => {
    const l = ED.page.lines[i];
    if (!l) return null;
    l.box = box.map(Math.round);
    l.hand = true;
    frameMark(l);
    return { sel: l };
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
    toast("元に戻しました");
  } finally {
    FR.busy = false;
    frameBar();
  }
}

function frameStartSplit() {
  const l = ED.page?.lines[ED.sel];
  if (!l) return;
  const axis = isVert(l.box) ? "x" : "y";
  FR.split = { i: ED.sel, axis, at: axis === "x" ? l.box[0] + l.box[2] / 2 : l.box[1] + l.box[3] / 2 };
  FR.add = false;
  frameDecorate();
  frameBar();
}

// ───────── 指の操作 ─────────

const svgNode = $("ed-svg");
svgNode.addEventListener("pointerdown", (e) => {
  if (!FR.on || !ED.page || FR.busy) return;
  FR.pointers++;
  if (FR.pointers > 1) {
    // 2本目の指：拡大・移動なので、描くのをやめる
    FR.drag = null;
    frameDecorate();
    return;
  }
  const p = framePoint(e);
  if (FR.split) {
    FR.drag = { kind: "cut" };
    frameCut(p);
    svgNode.setPointerCapture(e.pointerId);
    return;
  }
  const h = e.target.dataset?.h;
  const g = e.target.closest?.("g[data-i]");
  const hit = g ? Number(g.dataset.i) : -1;
  let kind = null;
  if (h && ED.sel >= 0) kind = "resize";
  else if (FR.add) kind = "draw";
  else if (hit >= 0 && hit === ED.sel) kind = "move";
  else if (hit < 0 && e.target.dataset?.m != null) {
    // 読まない領域を押した：「この領域を行にする」（段階9）
    // 指を離したあとで出す（すぐ出すと、続く click で閉じてしまう）
    FR.markTap = { k: Number(e.target.dataset.m), p };
    return;
  }
  if (!kind) return;
  e.preventDefault();
  const l = ED.page.lines[ED.sel];
  FR.drag = { kind, h, p0: p, orig: l ? l.box.slice() : null, box: null, moved: false };
  svgNode.setPointerCapture(e.pointerId);
});

function frameCut(p) {
  const b = ED.page.lines[FR.split.i]?.box;
  if (!b) return;
  const m = 2; // 端から少し内側
  FR.split.at = FR.split.axis === "x" ? Math.min(b[0] + b[2] - m, Math.max(b[0] + m, p[0])) : Math.min(b[1] + b[3] - m, Math.max(b[1] + m, p[1]));
  frameDecorate();
}

svgNode.addEventListener("pointermove", (e) => {
  const d = FR.drag;
  if (!FR.on || !d || FR.pointers > 1) return;
  const p = framePoint(e);
  if (d.kind === "cut") return frameCut(p);
  const dx = p[0] - d.p0[0], dy = p[1] - d.p0[1];
  if (!d.moved && Math.hypot(dx, dy) * ED.zoom.scale < 6) return;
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

function frameUp(e) {
  FR.pointers = Math.max(0, FR.pointers - 1);
  if (FR.markTap) {
    const { k, p } = FR.markTap;
    FR.markTap = null;
    const q = framePoint(e);
    const m = ED.page?.marks?.[k];
    if (m && Math.hypot(q[0] - p[0], q[1] - p[1]) * ED.zoom.scale < 10) {
      const roles = [...new Set(ED.page.marks.filter((x) => String(x.box) === String(m.box)).map((x) => x.role))].join("・");
      setTimeout(() => sheet([{ label: `この領域（${roles}）を行にする`, act: () => frameFromMark(k) }], `${roles}（文字を読まない領域）`), 350);
    }
    return;
  }
  const d = FR.drag;
  if (!d) return;
  FR.drag = null;
  try {
    svgNode.releasePointerCapture(e.pointerId);
  } catch (_) {}
  if (d.kind === "cut") return;
  if (!d.moved || !d.box) {
    frameDecorate();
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
  if (d.kind === "draw") {
    FR.add = false;
    frameAdd(box);
  } else frameSetBox(ED.sel, box);
}
svgNode.addEventListener("pointerup", frameUp);
svgNode.addEventListener("pointercancel", frameUp);

$("fr-toggle").onclick = () => ED.page && frameMode(!FR.on);
