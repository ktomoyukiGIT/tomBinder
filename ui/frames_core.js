// 行の枠を手で直す操作の、Mac 版と Android 版で同じ部分（段階9、仕様書8章。ui/ が元で、ビルドの前に mobile/ui/ へ写す）：
// 足す・分ける・まとめる・消す・無視にする・読まない領域を行にする・位置と大きさ・取り消しと、枠の座標の計算。
// 帯・取っ手の見た目・ポインタの扱い・読み直し方は、それぞれの frames.js。
//
// 操作のたびに、それまでの変更を保存してから行を組み直し、すぐ保存してページを読み直す
// （保存は common.js の flushSave。行ごとの src と base で送る）。
//
// それぞれの frames.js で決めておくもの：
//   FR                     状態（undo・busy など）
//   frameBusy()            操作を始めた（FR.busy の間）の表示
//   frameReady()           操作が終わったときの表示
//   frameReload(sel)       保存したページを読み直して、sel 行目を選ぶ
//   frameMark(l)           新しくできた行・大きさを直した行の印
//   frameTextAt(i)         分けるときに、テキストも分ける位置（何文字目か。なければ null）
//   frameDone(r, read)     保存して読み直したあと（r は操作の結果、read は読み直す行の番号。無視にしたときは r.ignored）
//   frameFailed(e)         操作に失敗した
//   frameUndone()          取り消した

const FR_MIN = 6; // 足す枠の最小の大きさ（画像の座標）
const FR_FLAG = "枠を直した";

const isVert = (b) => b[3] >= b[2];

/** 画像の座標（ポインタの位置から） */
function framePoint(e) {
  const r = $("ed-svg").getBoundingClientRect();
  return [(e.clientX - r.left) / ED.zoom.scale, (e.clientY - r.top) / ED.zoom.scale];
}

/** ドラッグの途中の枠。d は { kind: "draw"・"move"・"resize", h: 取っ手, p0: 始めの点, orig: 元の枠 }、p は今の点 */
function frameDragBox(d, p) {
  const dx = p[0] - d.p0[0], dy = p[1] - d.p0[1];
  if (d.kind === "draw") return [Math.min(p[0], d.p0[0]), Math.min(p[1], d.p0[1]), Math.abs(dx), Math.abs(dy)];
  let [x, y, w, h] = d.orig;
  if (d.kind === "move") return [x + dx, y + dy, w, h];
  let x2 = x + w, y2 = y + h;
  if (d.h.includes("w")) x = Math.min(x + dx, x2 - FR_MIN);
  if (d.h.includes("e")) x2 = Math.max(x2 + dx, x + FR_MIN);
  if (d.h.includes("n")) y = Math.min(y + dy, y2 - FR_MIN);
  if (d.h.includes("s")) y2 = Math.max(y2 + dy, y + FR_MIN);
  return [x, y, x2 - x, y2 - y];
}

/** 枠を画像の中に収める。小さすぎれば null */
function frameClip(b, [W, H]) {
  const box = [Math.max(0, b[0]), Math.max(0, b[1]), 0, 0];
  box[2] = Math.min(W, b[0] + b[2]) - box[0];
  box[3] = Math.min(H, b[1] + b[3]) - box[1];
  return box[2] < FR_MIN || box[3] < FR_MIN ? null : box;
}

/** 読まない領域のうち、m と同じ位置に重なったもの（柱とノンブルの両方など） */
const sameMark = (m) => (x) => String(x.box) === String(m.box);
/** 同じ位置に重なった領域の役割（「柱・ノンブル」など） */
function markRoles(m) {
  return [...new Set(ED.page.marks.filter(sameMark(m)).map((x) => x.role))].join("・");
}

// ───────── 操作の共通の流れ ─────────

/** 操作の前の行（取り消し用）。保存のあとで取る */
function frameSnapshot() {
  return {
    lines: ED.page.lines.map((l) => JSON.parse(JSON.stringify(plainLine(l)))),
    marks: JSON.parse(JSON.stringify(ED.page.marks || [])),
  };
}

/** 枠の操作をする。fn は ED.page.lines を変え、{ sel: 選ぶ行, read: 読み直す行, msg: 知らせ, marked: 読み直しの印を付けたと知らせるか }
 *  を返す（やめるなら null） */
async function frameChange(fn) {
  if (!ED.page || FR.busy) return;
  FR.busy = true;
  frameBusy();
  try {
    if (!(await flushSave())) return;
    const snap = frameSnapshot();
    let r;
    try {
      r = await fn();
    } catch (e) {
      frameFailed(e);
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
    await frameDone(r, read);
  } finally {
    FR.busy = false;
    frameReady();
  }
}

/** i 行目の前の行（柱・ノンブル・無視を除く）の joins を、自動判定し直すようにする */
function frameResetJoinBefore(i) {
  const ls = ED.page.lines;
  let k = i - 1;
  while (k >= 0 && isSkipped(ls[k])) k--;
  if (k >= 0) {
    ls[k].joins = null;
    ls[k]._base = true;
  }
}

function frameOp(op, lines) {
  const b = currentBook();
  return invoke("frame_op", { dir: b.dir, id: b.pages[ED.idx].id, op, lines: lines.map(plainLine) });
}

/** 枠 box の行を作って、読む順の位置に入れる。[入れた行, 位置] */
async function frameInsert(box) {
  const out = await frameOp({ op: "add", box }, ED.page.lines);
  const nl = frameMark(out.lines[0]);
  nl._o = null;
  ED.page.lines.splice(out.at, 0, nl);
  frameResetJoinBefore(out.at);
  return [nl, out.at];
}

// ───────── 足す・分ける・まとめる・消す・位置と大きさ ─────────

function frameAdd(box) {
  return frameChange(async () => {
    const [nl, at] = await frameInsert(box.map(Math.round));
    return { sel: nl, read: [nl], msg: `${at + 1}行目に足しました。`, marked: true };
  });
}

/** i 行目を axis（"x"＝左右、"y"＝上下）の at の位置で分ける。入力欄にカーソルがあれば、テキストもそこで分ける */
function frameSplit(i, axis, at) {
  return frameChange(async () => {
    const l = ED.page.lines[i];
    if (!l) return null;
    const textAt = frameTextAt(i);
    const op = { op: "split", axis, cut: Math.round(at) };
    if (textAt != null) op.text_at = textAt;
    const out = await frameOp(op, [l]);
    const [a, c] = out.lines.map(frameMark);
    a._o = l._o;
    c._o = null;
    ED.page.lines.splice(i, 1, a, c);
    return { sel: a, read: [a, c], msg: "分けました。", marked: true };
  });
}

/** 入力欄の値 value の、UTF-16 の位置 pos が何文字目か（端なら null。テキストは分けない） */
function frameCaretAt(value, pos) {
  const c = [...value.slice(0, pos)].length;
  return c > 0 && c < [...value].length ? c : null;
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
    return { sel: m, read: [m], msg: `${b - a + 1}行をまとめました` };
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

/** 枠 box の中の行（枠の真ん中が入っているもの）の番号 */
function linesInBox(box) {
  const inside = ([x, y, w, h]) => x + w / 2 >= box[0] && x + w / 2 <= box[0] + box[2] && y + h / 2 >= box[1] && y + h / 2 <= box[1] + box[3];
  return ED.page.lines.flatMap((l, i) => (inside(l.box) ? [i] : []));
}

/** 行 idxs を「無視」（書き出し・校正・検索に入れない）にする。どれももう無視なら、本文に戻す。
 *  前の行は、間の行がなくなる（戻る）ので、つなぐ・改行を自動判定し直す */
function frameIgnore(idxs) {
  if (!idxs.length) return;
  return frameChange(async () => {
    const ls = idxs.map((i) => ED.page.lines[i]);
    const back = ls.every((l) => l.role === IGNORED);
    const moved = idxs.filter((i) => isSkipped(ED.page.lines[i]) === back);
    for (const l of ls) l.role = back ? "本文" : IGNORED;
    for (const i of moved) frameResetJoinBefore(i);
    return { ignored: back ? "本文" : IGNORED, msg: back ? `${ls.length}行を本文に戻しました` : `${ls.length}行を無視にしました` };
  });
}

/** 役割を「無視」に（もう無視なら本文に戻す）。i が数行の選択の中なら、選んだ行をまとめて */
function ignoreLine(i) {
  const [a, b] = inRange(i) ? selRange() : [i, i];
  return frameIgnore(Array.from({ length: b - a + 1 }, (_, k) => a + k));
}

/** 読まない領域（marks の k 番目。柱・ノンブル・図版など）を行にする。領域は除く */
function frameFromMark(k) {
  return frameChange(async () => {
    const m = ED.page.marks?.[k];
    if (!m) return null;
    const [nl, at] = await frameInsert(m.box);
    // 同じ位置に重なった領域もまとめて除く
    ED.page.marks = ED.page.marks.filter((x) => !sameMark(m)(x));
    ED.page._marks = true;
    return { sel: nl, read: [nl], msg: `読まない領域を${at + 1}行目にしました。`, marked: true };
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
    frameUndone();
  } finally {
    FR.busy = false;
    frameReady();
  }
}
