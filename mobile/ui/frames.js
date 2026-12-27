// 行の枠を手で直す（Android 版。段階9、仕様書8章）。画像のタブの「枠」で、枠を足す・分ける・消す・まとめる・
// 位置と大きさを直す。操作そのもの（足す・分ける・保存の流れ・取り消しなど。Mac 版と共有）は frames_core.js。
// Android では読めないので、足した・分けた・大きさを直した枠には「読み直す」の印（枠を直した）を付け、Mac の
// 「印の行を読み直す」で読む。候補はここでも選べる。
// 1本指：描く・動かす・取っ手・区切りの線。2本指：拡大・縮小・移動（editor.js）

var FR = {
  on: false,
  ignore: false, // 「ここは無視」の間（囲んだ行・押した行を無視にする）
  undo: [],
  add: false, // 「＋」を押して、描くのを待っている
  drag: null,
  split: null, // { i, axis, at }
  eatClick: false,
  busy: false,
  pointers: 0,
};

function frameReset() {
  FR.undo = [];
  FR.add = false;
  FR.split = null;
  FR.drag = null;
  frameBar();
}

function frameMode(on, ignore = false) {
  FR.on = on;
  FR.ignore = on && ignore;
  FR.add = false;
  FR.pointers = 0;
  FR.split = null;
  $("ed-stage").classList.toggle("framing", on);
  $("fr-toggle").classList.toggle("on", on && !ignore);
  $("ig-toggle").classList.toggle("on", FR.ignore);
  applyFrameVis(); // 枠を隠していても、直している間は出す（段階10①）
  frameDecorate();
  frameBar();
}

/** 長押しのメニューから：その行を選んで「枠」に入る */
function frameOpenFor(i) {
  setTab("img");
  if (!FR.on || FR.ignore) frameMode(true);
  selectLine(i);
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
  if (FR.ignore) {
    hint("本文に入れない所を指で囲む。枠を1つずつ押しても（もう一度で戻る）");
    btn("元に戻す", frameUndo, { disabled: !FR.undo.length });
    btn("完了", () => frameMode(false));
    return;
  }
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
  if (l && !FR.split && !FR.ignore && (!FR.drag || FR.drag.kind !== "draw")) {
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

// ───────── frames_core.js から呼ばれるもの ─────────

const frameBusy = () => frameBar();
const frameReady = () => frameBar();
const frameFailed = (e) => toast(String(e), 4000);
const frameUndone = () => toast("元に戻しました");

/** 保存したあと：したことを知らせる（読み直しは Mac で） */
function frameDone(r) {
  if (r.msg) toast(r.msg + (r.marked ? READ_MSG : ""));
}

/** エディタのタブで、分ける行の入力欄にカーソルを置いていれば、その位置 */
function frameTextAt(i) {
  const ta = rowOf(i)?.querySelector("textarea");
  return ta && ED.lastInput === ta ? frameCaretAt(ta.value, ED.lastSel?.[0] ?? 0) : null;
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
  const top = $("ed-lines").scrollTop;
  renderLines();
  requestAnimationFrame(() => ($("ed-lines").scrollTop = top)); // 入力欄の高さが決まったあとで
  if (sel >= 0 && sel < p.lines.length) selectLine(sel);
  renderSelLine();
  renderCrop();
  frameDecorate();
}

/** 新しくできた行・大きさを直した行に「読み直す」の印を付ける（Mac でまとめて読む） */
function frameMark(l) {
  l._base = true;
  if (l.flag == null) l.flag = FR_FLAG;
  l.cands = null;
  return l;
}

const READ_MSG = "「読み直す」の印を付けました（Mac の「印の行を読み直す」で読めます）";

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
  if (FR.ignore) kind = "draw"; // どこから引いても囲む。動かさずに離したら、その枠だけ
  else if (h && ED.sel >= 0) kind = "resize";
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
  FR.drag = { kind, h, hit, p0: p, orig: l ? l.box.slice() : null, box: null, moved: false };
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
  d.box = frameDragBox(d, p);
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
      const roles = markRoles(m);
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
  if (FR.ignore) {
    frameDecorate();
    if (e.type === "pointercancel") return;
    const idxs = d.box ? linesInBox(d.box) : d.hit >= 0 ? [d.hit] : [];
    if (idxs.length) frameIgnore(idxs);
    else if (d.box) toast("囲んだ中に、行の枠がありません");
    return;
  }
  if (!d.moved || !d.box) {
    frameDecorate();
    return;
  }
  FR.eatClick = true;
  setTimeout(() => (FR.eatClick = false), 0);
  const box = frameClip(d.box, ED.size);
  if (!box) {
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

$("fr-toggle").onclick = () => ED.page && frameMode(!FR.on || FR.ignore);
/** 「無視」のボタン：本文に入れない所を囲むか、ページごと画像にするか */
$("ig-toggle").onclick = () => {
  if (!ED.page) return;
  if (FR.ignore) return frameMode(false);
  sheet(
    [
      { label: "ここは無視（本文に入れない所を囲む）", act: () => frameMode(true, true) },
      { label: "このページは画像（文字を使わない）", on: !!ED.page.picture, act: () => setPicture(!ED.page.picture) },
    ],
    "本文に入れない（書き出し・校正・検索に出ません）"
  );
};
