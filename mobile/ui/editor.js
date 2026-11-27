// 対照編集（Android 版。仕様書11章）：「画像」「エディタ」「縦書き」のタブを切り替えて見比べる。
// 注記の帯は annot.js、縦書きのタブと通し読みは tate.js（段階8の③）。
// どちらのタブでも選んでいる行は同じ。変更は少し待ってから自動で保存（edited_by "Android"）。
// 行のつながり（joins・continues）の扱いは Mac 版（ui/editor.js）と同じ。

const ROLES = ["本文", "見出し", "柱", "ノンブル", "その他", "割注"];
const AUTOSAVE_MS = 1500;
const SVGNS = "http://www.w3.org/2000/svg";

const ED = {
  idx: -1, // ページ一覧の何番目か
  page: null, // load_page の結果（null なら未OCR）
  size: [0, 0],
  sel: -1,
  dirty: false,
  saving: null,
  timer: null,
  tab: "img",
  zoom: { mode: "page", scale: 1 },
  lastIdx: -2,
  lastSaved: undefined,
  crop: true, // エディタのタブで、選んだ行の画像を出すか
  anchor: null, // 数行を選んだときの起点（範囲の注記用。段階8の③）
  keepAnchor: false,
  lastInput: null, // 注記を入れる先（最後に使った入力欄）と、そのときの選択範囲
  lastSel: [0, 0],
  hideFrames: false, // 枠を隠すか（段階10①。アプリを閉じるまで。「枠」の間は出す）
};
try {
  const t = localStorage.getItem("tbm-tab");
  if (t === "text" || t === "tate") ED.tab = t;
  ED.crop = localStorage.getItem("tbm-crop") !== "0";
} catch (_) {}

function isLow(l) {
  return !l.hand && l.conf < (BOOK?.low_conf ?? 0.9);
}
function svgEl(tag, attrs) {
  const e = document.createElementNS(SVGNS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}

// ───────── ページを開く ─────────

async function openEditor(i) {
  if (currentView !== "edit" && !(await goDeeper("edit"))) return;
  await loadPageAt(i);
}

/** keepSel：同じページを開き直すとき（通し読みや食い違いの選択から戻ったとき）、選んでいた行を保つ */
async function loadPageAt(i, keepSel = false) {
  const b = BOOK;
  if (!b || i < 0 || i >= b.pages.length) return;
  const entry = b.pages[i];
  const sel = keepSel && ED.idx === i ? ED.sel : -1;
  ED.idx = i;
  ED.sel = -1;
  ED.anchor = null;
  ED.lastInput = null;
  if (window.frameReset) frameReset(); // 枠の操作の取り消しの記録（段階9）
  ED.dirty = false;
  ED.page = null;
  setMsg("");
  if (entry.ready) {
    try {
      ED.page = await invoke("load_page", { dir: b.dir, id: entry.id });
    } catch (e) {
      setMsg(String(e));
    }
  } else {
    setMsg("このページはまだOCRされていません（OCRは Mac で）。");
  }
  // 両方で直したページ（段階8の③）
  renderPageFlag();
  if (ED.page && entry.conflicts) setMsg("このページは Mac と両方で直されていて、食い違いがあります。押すと残すほうを選べます ›", () => openConflict(ED.idx));
  renderBar();
  $("ed-prev").disabled = i === 0;
  $("ed-next").disabled = i === b.pages.length - 1;
  $("ed-donext").disabled = !ED.page;

  const img = $("ed-img");
  img.onload = () => {
    if (!ED.page) ED.size = [img.naturalWidth, img.naturalHeight];
    applyZoom();
  };
  img.src = imageUrl(entry.image, "full");
  if (ED.page) {
    // ファイルの何行目かと、開いたときの枠（Mac でOCRし直したページに古い画面を保存しないため。2026-11-15）
    ED.page.lines.forEach((l, k) => {
      l._o = k;
      l._was = l.box.slice();
    });
    ED.size = ED.page.size;
    ED.lastIdx = -2;
    ED.lastSaved = undefined;
    syncLastJoin();
  }
  if (ED.page && sel >= ED.page.lines.length) ED.sel = -1;
  else if (ED.page) ED.sel = sel;
  renderSvg();
  renderLines();
  renderCrop();
  renderSelLine();
  ED.zoom.mode = ED.zoom.mode === "custom" ? "page" : ED.zoom.mode;
  applyZoom();
  $("ed-pane").scrollTo(0, 0);
  $("ed-lines").scrollTop = 0;
  setTab(ED.tab);
}

// 通し読み・食い違いの選択から戻ったとき：ページを開き直す（よそで変わっているかもしれないので）
restoreHooks.edit = () => loadPageAt(ED.idx, true);

function setMsg(t, onclick = null) {
  const m = $("ed-msg");
  m.textContent = t;
  m.hidden = !t;
  m.onclick = onclick;
  m.classList.toggle("link", !!onclick);
}

/** 上の帯：ページ番号・確認済み・保存の状態 */
function renderBar() {
  const b = BOOK;
  setTitle(`${ED.idx + 1}／${b.pages.length}`);
  const right = $("bar-right");
  right.replaceChildren();
  const sv = document.createElement("span");
  sv.id = "ed-save";
  right.append(sv);
  if (!ED.page) return;
  const st = document.createElement("button");
  const done = ED.page.status === "確認済み";
  st.className = "status " + (done ? "done" : "todo");
  st.textContent = done ? "✓確認済み" : "未確認";
  st.onclick = () => {
    ED.page.status = ED.page.status === "確認済み" ? "未確認" : "確認済み";
    renderBar();
    markDirty();
  };
  right.append(st);
}

function setSaveState(text, cls = "") {
  const s = $("ed-save");
  if (!s) return;
  s.textContent = text;
  s.className = cls;
}

// ───────── タブ ─────────

function setTab(t) {
  ED.tab = t;
  try {
    localStorage.setItem("tbm-tab", t);
  } catch (_) {}
  $("tab-img").hidden = t !== "img";
  $("tab-text").hidden = t !== "text";
  $("tab-tate").hidden = t !== "tate";
  for (const b of document.querySelectorAll("#ed-tabs .tabbtn")) b.classList.toggle("on", b.dataset.tab === t);
  if (t !== "text" && document.activeElement?.tagName === "TEXTAREA") document.activeElement.blur();
  if (t === "img") {
    applyZoom();
    if (ED.sel >= 0) scrollImageTo(ED.sel);
  } else if (t === "text") {
    renderCrop();
    $("ed-lines").querySelectorAll("textarea").forEach(autoHeight);
    if (ED.sel >= 0) rowOf(ED.sel)?.scrollIntoView({ block: "center" });
  } else {
    refreshPreview(true); // tate.js
  }
  showAnnotBar();
}
for (const b of document.querySelectorAll("#ed-tabs .tabbtn")) b.onclick = () => setTab(b.dataset.tab);

// ───────── 画像のタブ ─────────

function applyZoom() {
  const [W, H] = ED.size;
  const pane = $("ed-pane");
  if (!W || !H || pane.clientWidth === 0) return;
  const pw = pane.clientWidth - 8, ph = pane.clientHeight - 8;
  let s = ED.zoom.scale;
  if (ED.zoom.mode === "page") s = Math.min(pw / W, ph / H);
  else if (ED.zoom.mode === "width") s = pw / W;
  s = Math.max(0.05, Math.min(8, s));
  ED.zoom.scale = s;
  const st = $("ed-stage");
  st.style.width = W * s + "px";
  st.style.height = H * s + "px";
  $("ed-svg").setAttribute("viewBox", `0 0 ${W} ${H}`);
  for (const b of document.querySelectorAll("#ed-zoom [data-z]")) b.classList.toggle("on", b.dataset.z === ED.zoom.mode);
  if (window.frameDecorate) frameDecorate();
}

/** f 倍に拡大する。(cx, cy) は画面上の中心（省けば表示の中心） */
function zoomBy(f, cx, cy) {
  const pane = $("ed-pane");
  const r = pane.getBoundingClientRect();
  const px = cx === undefined ? pane.clientWidth / 2 : cx - r.left;
  const py = cy === undefined ? pane.clientHeight / 2 : cy - r.top;
  const st = $("ed-stage");
  const old = ED.zoom.scale;
  const ix = (pane.scrollLeft + px - st.offsetLeft) / old;
  const iy = (pane.scrollTop + py - st.offsetTop) / old;
  ED.zoom.mode = "custom";
  ED.zoom.scale = Math.min(8, Math.max(0.05, old * f));
  applyZoom();
  pane.scrollLeft = ix * ED.zoom.scale + st.offsetLeft - px;
  pane.scrollTop = iy * ED.zoom.scale + st.offsetTop - py;
}

for (const b of document.querySelectorAll("#ed-zoom [data-z]")) {
  b.onclick = () => {
    ED.zoom.mode = b.dataset.z;
    applyZoom();
    if (ED.sel >= 0) scrollImageTo(ED.sel);
  };
}
// 枠を隠す（段階10①）：目の形のボタン。隠している間は斜線が付く
function applyFrameVis() {
  $("ed-stage").classList.toggle("noframes", ED.hideFrames && !(window.FR && FR.on));
  $("ed-eye").classList.toggle("hidden-frames", ED.hideFrames);
  $("ed-eye").title = ED.hideFrames ? "枠を出す" : "枠を隠す";
}
$("ed-eye").onclick = () => {
  ED.hideFrames = !ED.hideFrames;
  applyFrameVis();
};
for (const b of document.querySelectorAll("#ed-zoom [data-zf]")) b.onclick = () => zoomBy(Number(b.dataset.zf));

// 2本指で拡大・縮小。「全体」のときは左右のスワイプでページを移る
(() => {
  const pane = $("ed-pane");
  let pinch = null, swipe = null;
  const dist = (t) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
  pane.addEventListener("touchstart", (e) => {
    if (e.touches.length === 2) {
      pinch = { d: dist(e.touches), cx: (e.touches[0].clientX + e.touches[1].clientX) / 2, cy: (e.touches[0].clientY + e.touches[1].clientY) / 2 };
      swipe = null;
    } else if (e.touches.length === 1 && ED.zoom.mode === "page" && !(window.FR && FR.on)) {
      swipe = { x: e.touches[0].clientX, y: e.touches[0].clientY, t: Date.now() };
    }
  }, { passive: true });
  pane.addEventListener("touchmove", (e) => {
    if (pinch && e.touches.length === 2) {
      e.preventDefault();
      const d = dist(e.touches);
      const cx = (e.touches[0].clientX + e.touches[1].clientX) / 2;
      const cy = (e.touches[0].clientY + e.touches[1].clientY) / 2;
      zoomBy(d / pinch.d, cx, cy);
      // 2本指で動かす（枠を直している間は1本指で動かせないため）
      pane.scrollLeft -= cx - pinch.cx;
      pane.scrollTop -= cy - pinch.cy;
      pinch.d = d;
      pinch.cx = cx;
      pinch.cy = cy;
    }
  }, { passive: false });
  pane.addEventListener("touchend", (e) => {
    if (e.touches.length < 2) pinch = null;
    if (swipe && e.changedTouches.length) {
      const dx = e.changedTouches[0].clientX - swipe.x;
      const dy = e.changedTouches[0].clientY - swipe.y;
      if (Math.abs(dx) > 70 && Math.abs(dx) > Math.abs(dy) * 2 && Date.now() - swipe.t < 600) {
        // 縦書きの本は右から左へ進むので、右へ払うと次のページ
        gotoPage(ED.idx + (dx > 0 ? 1 : -1));
      }
      swipe = null;
    }
  });
})();

function lineGroup(i) {
  const l = ED.page.lines[i];
  const [x, y, w, h] = l.box;
  const g = svgEl("g", { "data-i": i });
  g.setAttribute(
    "class",
    `lb r-${roleClass(l.role)}` + (isLow(l) ? " low" : "") + (i === ED.sel ? " sel" : "") + (inRange(i) ? " inrange" : "") + (l.flag != null ? " flagged" : "") + (l.hand ? " hand" : "")
  );
  // 押しやすいよう、見えない少し広い枠を下に敷く
  const pad = Math.max(6, Math.min(w, h) * 0.3);
  g.append(svgEl("rect", { x: x - pad, y: y - pad, width: w + pad * 2, height: h + pad * 2, class: "hit" }));
  g.append(svgEl("rect", { x, y, width: w, height: h, class: "box", "vector-effect": "non-scaling-stroke" }));
  if (l.indent) {
    const yy = y - Math.max(3, w * 0.25);
    g.append(svgEl("line", { x1: x, y1: yy, x2: x + w, y2: yy, class: "tick", "vector-effect": "non-scaling-stroke" }));
  }
  if (breaksAfter(i)) {
    const vertical = h >= w;
    const d = Math.max(6, (vertical ? w : h) * 0.55);
    const pts = vertical
      ? `${x},${y + h + 3} ${x + w},${y + h + 3} ${x + w / 2},${y + h + 3 + d}`
      : `${x + w + 3},${y} ${x + w + 3},${y + h} ${x + w + 3 + d},${y + h / 2}`;
    g.append(svgEl("polygon", { points: pts, class: "brk" }));
    // この後の空行（段階10②）：三角の先に、空行の数だけ短い線
    for (let k = 0; k < (l.blank || 0); k++) {
      const gap = d * 0.55;
      const a = vertical
        ? { x1: x, x2: x + w, y1: y + h + 6 + d + gap * (k + 1), y2: y + h + 6 + d + gap * (k + 1) }
        : { y1: y, y2: y + h, x1: x + w + 6 + d + gap * (k + 1), x2: x + w + 6 + d + gap * (k + 1) };
      g.append(svgEl("line", { ...a, class: "blk", "vector-effect": "non-scaling-stroke" }));
    }
  }
  g.addEventListener("click", (e) => {
    e.stopPropagation();
    if (window.FR && FR.on) {
      // 枠を直している間は選ぶだけ（段階9）
      if (!FR.eatClick && ED.sel !== i) selectLine(i);
      return;
    }
    // 選んでいる枠をもう一度押すと、エディタのその行へ
    if (ED.sel === i) {
      setTab("text");
      focusLine(i);
    } else selectLine(i);
  });
  return g;
}

function renderSvg() {
  const svg = $("ed-svg");
  svg.replaceChildren();
  if (!ED.page) return;
  (ED.page.marks || []).forEach((m, k) => {
    const [x, y, w, h] = m.box;
    svg.append(svgEl("rect", { x, y, width: w, height: h, class: "mark", "data-m": k, "vector-effect": "non-scaling-stroke" }));
  });
  ED.page.lines.forEach((_, i) => svg.append(lineGroup(i)));
  if (window.frameDecorate) frameDecorate();
}
function refreshLineSvg(i) {
  const old = $("ed-svg").querySelector(`g[data-i="${i}"]`);
  if (old) old.replaceWith(lineGroup(i));
}

function scrollImageTo(i) {
  const l = ED.page?.lines[i];
  if (!l || ED.zoom.mode === "page") return;
  const pane = $("ed-pane"), st = $("ed-stage"), s = ED.zoom.scale;
  const x = st.offsetLeft + l.box[0] * s, y = st.offsetTop + l.box[1] * s;
  const w = l.box[2] * s, h = l.box[3] * s;
  const vis = x >= pane.scrollLeft && x + w <= pane.scrollLeft + pane.clientWidth && y >= pane.scrollTop && y + h <= pane.scrollTop + pane.clientHeight;
  if (vis) return;
  pane.scrollTo({ left: x + w / 2 - pane.clientWidth / 2, top: Math.min(y - 16, y + h / 2 - pane.clientHeight / 2), behavior: "smooth" });
}

/** 画像のタブの下：選んでいる行のテキスト（押すとエディタへ） */
function renderSelLine() {
  const el = $("ed-selline");
  const l = ED.page?.lines[ED.sel];
  el.hidden = !l || (window.FR && FR.on); // 枠を直している間は下の帯（段階9）
  if (!l) return;
  el.innerHTML = `<span class="no">${ED.sel + 1}</span>${l.role !== "本文" ? `<span class="role r-${roleClass(l.role)}">${esc(l.role)}</span>` : ""}<span class="tx">${esc(l.text) || "（空）"}</span><span class="go">直す ›</span>`;
}
$("ed-selline").onclick = () => {
  setTab("text");
  focusLine(ED.sel);
};

// ───────── エディタのタブ：選んだ行の画像 ─────────

/** 選んだ行のあたりの画像（縦書きの行は左の細い欄、横書きの行は上の帯） */
function renderCrop() {
  const box = $("ed-crop");
  const l = ED.page?.lines[ED.sel];
  const tab = $("tab-text");
  if (!ED.crop || !l || ED.tab !== "text") {
    box.hidden = true;
    tab.classList.remove("crop-v", "crop-h");
    return;
  }
  const [W, H] = ED.size;
  const [x, y, w, h] = l.box;
  const vertical = h >= w;
  tab.classList.toggle("crop-v", vertical);
  tab.classList.toggle("crop-h", !vertical);
  box.hidden = false;
  // 前後の行も少し見えるように広げる
  let vx, vy, vw, vh;
  if (vertical) {
    vx = x - w * 1.6;
    vw = w * 4.2;
    vy = y - w * 0.5;
    vh = h + w;
  } else {
    vy = y - h * 1.6;
    vh = h * 4.2;
    vx = x - h * 0.5;
    vw = w + h;
  }
  vx = Math.max(0, vx);
  vy = Math.max(0, vy);
  vw = Math.min(W - vx, vw);
  vh = Math.min(H - vy, vh);
  const svg = svgEl("svg", { viewBox: `${vx} ${vy} ${vw} ${vh}`, preserveAspectRatio: "xMidYMin meet" });
  const im = svgEl("image", { x: 0, y: 0, width: W, height: H });
  im.setAttribute("href", imageUrl(BOOK.pages[ED.idx].image, "full"));
  svg.append(im, svgEl("rect", { x, y, width: w, height: h, class: "cropsel", "vector-effect": "non-scaling-stroke" }));
  // 欄の幅（縦）か高さ（横）に合わせた大きさ
  if (vertical) {
    const cw = box.clientWidth || 96;
    svg.setAttribute("width", cw);
    svg.setAttribute("height", (vh * cw) / vw);
  } else {
    const cw = box.clientWidth || 360;
    const ch = Math.min(140, (vh * cw) / vw);
    svg.setAttribute("width", (vw * ch) / vh);
    svg.setAttribute("height", ch);
  }
  box.replaceChildren(svg);
  box.scrollTop = 0;
  box.scrollLeft = 0;
}
$("ed-crop").addEventListener("click", () => setTab("img"));

// ───────── 行のつながり（joins） ─────────
// つながりの決まり（isSkipped・breaksAfter・syncLastJoin など）は ui/lines.js（Mac 版と共有。ビルドの前に写す）

function joinLabel(i) {
  const l = ED.page.lines[i];
  if (forcedJoin(i)) return "割注へ";
  const last = i === lastTextIdx();
  if (!last && l.joins && endTailNext(i)) return "末尾へ";
  return l.joins ? (last ? "次頁へ" : "つなぐ") : "改行" + (l.blank > 0 ? `＋空${l.blank}` : ""); // 空行は段階10②
}
function setJoin(i, v) {
  const l = ED.page.lines[i];
  if (!l || isSkipped(l) || forcedJoin(i)) return;
  if (i === lastTextIdx()) ED.page.continues = v;
  l.joins = v;
  if (v) l.blank = 0; // つなぐなら空行はない（段階10②）
  if (i === lastTextIdx()) ED.lastSaved = undefined;
  refreshRows();
  markDirty();
}
/** この後の空行の数（段階10②）。1以上なら段落の終わり（最後の行なら次のページに続かない） */
function setBlank(i, n) {
  const l = ED.page?.lines[i];
  if (!l || isSkipped(l) || forcedJoin(i)) return;
  l.blank = Math.max(0, Math.min(3, n));
  if (l.blank > 0) {
    if (i === lastTextIdx()) {
      ED.page.continues = false;
      ED.lastSaved = undefined;
    }
    l.joins = false;
  }
  refreshRows();
  markDirty();
}
function blankSheet(i) {
  const l = ED.page.lines[i];
  sheet([0, 1, 2, 3].map((n) => ({ label: n ? `空行 ${n}行` : "なし", on: (l.blank || 0) === n, act: () => setBlank(i, n) })), `${i + 1}行目の後の空行`);
}
function setRole(i, r) {
  ED.page.lines[i].role = r;
  syncLastJoin();
  refreshRows();
  markDirty();
}
function setIndent(i, v) {
  ED.page.lines[i].indent = v;
  refreshRow(i);
  refreshLineSvg(i);
  markDirty();
}

// ───────── エディタのタブ：行の一覧 ─────────

function rowOf(i) {
  return $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
}

function renderLines() {
  const box = $("ed-lines");
  box.replaceChildren();
  if (!ED.page) return;
  ED.page.lines.forEach((l, i) => {
    const row = document.createElement("div");
    row.className = "ln";
    row.dataset.i = i;
    row.innerHTML = `
      <div class="ln-head">
        <span class="no">${i + 1}</span>
        <button class="role"></button>
        <span class="flags"></span>
      </div>
      <div class="hl-wrap"><div class="hl-back"><div class="hl-inner"></div></div><textarea rows="1" spellcheck="false" autocapitalize="off" autocomplete="off"></textarea></div>
      <div class="rubies"></div>
      <div class="flagbox"></div>
      <div class="ocr"></div>
      <div class="tools">
        <button class="t-indent">字下げ</button>
        <button class="t-join"></button>
        <button class="t-role">役割…</button>
      </div>`;
    const ta = row.querySelector("textarea");
    ta.value = l.text;
    ta.addEventListener("focus", () => {
      selectLine(i, true);
      ED.lastInput = ta;
    });
    // 注記を入れる先と選択範囲を覚えておく（帯やメニューを押すと入力欄から外れることがあるため）
    const remember = () => {
      if (document.activeElement === ta) {
        ED.lastInput = ta;
        ED.lastSel = [ta.selectionStart, ta.selectionEnd];
      }
    };
    for (const ev of ["keyup", "pointerup", "select", "input"]) ta.addEventListener(ev, remember);
    ta.addEventListener("input", () => {
      // 1行のテキストなので改行は入れない（貼り付けなど）
      if (/[\r\n]/.test(ta.value)) {
        const p = ta.selectionStart;
        ta.value = ta.value.replace(/[\r\n]+/g, "");
        ta.selectionStart = ta.selectionEnd = Math.max(0, p - 1);
      }
      l.text = ta.value;
      autoHeight(ta);
      refreshOcr(i);
      refreshRubies(i);
      if (i === ED.sel) renderSelLine();
      markDirty();
    });
    ta.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.isComposing && e.keyCode !== 229) {
        e.preventDefault();
        if (i + 1 < ED.page.lines.length) focusLine(i + 1);
        else ta.blur();
      }
    });
    row.querySelector(".role").onclick = () => roleSheet(i);
    row.querySelector(".t-role").onclick = () => roleSheet(i);
    row.querySelector(".t-indent").onclick = () => setIndent(i, !ED.page.lines[i].indent);
    row.querySelector(".t-join").onclick = () => setJoin(i, !ED.page.lines[i].joins);
    onLongPress(row.querySelector(".ln-head"), () => lineSheet(i));
    row.querySelector(".ln-head").addEventListener("click", (e) => {
      if (e.target.closest("button")) return;
      focusLine(i);
    });
    box.append(row);
    refreshRow(i);
    refreshRubies(i);
  });
  renderRubyAll();
  if (ED.tab === "text") requestAnimationFrame(() => box.querySelectorAll("textarea").forEach(autoHeight));
}

/** 入力欄の高さを中身に合わせ、注記の色分け（AZ.highlight）を描き直す */
function autoHeight(ta) {
  ta.style.height = "auto";
  ta.style.height = ta.scrollHeight + "px";
  const inner = ta.parentNode.querySelector(".hl-inner");
  if (inner) inner.innerHTML = AZ.highlight(ta.value) + "\n ";
}

/** 画面の外（注記のボタン・ルビの札など）から行の文字を変えたあと */
function updateLineText(i) {
  const l = ED.page.lines[i];
  const ta = rowOf(i)?.querySelector("textarea");
  if (ta && ta.value !== l.text) ta.value = l.text;
  if (ta) {
    autoHeight(ta);
    requestAnimationFrame(() => autoHeight(ta)); // 行を選んで欄の幅が変わったあとにも合わせる
  }
  refreshRow(i);
  refreshRubies(i);
  renderRubyAll();
  if (i === ED.sel) renderSelLine();
  markDirty();
}

// ───────── 読み取ったルビの札（Mac 版の fillMeta と同じ） ─────────
// ルビを本文に入れる決まり（rubyNotation・insertRubyInto など）は ui/lines.js

function refreshRubies(i) {
  const box = rowOf(i)?.querySelector(".rubies");
  if (!box) return;
  const l = ED.page.lines[i];
  box.replaceChildren();
  if (l.ruby && !(l.rubies && l.rubies.length)) {
    const s = document.createElement("span");
    s.className = "rb-none";
    s.textContent = "ルビあり（まだ読んでいない）";
    box.append(s);
  }
  for (const r of l.rubies || []) {
    const inText = rubyInText(l, r);
    const b = document.createElement("button");
    b.className = "rb-chip" + (inText ? " in" : "");
    b.textContent = (inText ? "✓ " : "") + `${r.base}《${r.text}》`;
    b.onclick = (e) => {
      e.stopPropagation();
      if (inText) return toast("このルビは本文に入っています");
      if (insertRubyInto(l, r)) updateLineText(i);
      else toast(`本文に「${r.base}」が見つかりません`);
    };
    box.append(b);
  }
  box.hidden = !box.childElementCount;
}

/** 本文に入っていない読み取ったルビがあれば、上に「ルビをすべて入れる」を出す */
function renderRubyAll() {
  const box = $("ed-lines");
  let bar = box.querySelector(".rb-all");
  const n = ED.page ? ED.page.lines.reduce((k, l) => k + (l.rubies || []).filter((r) => !rubyInText(l, r)).length, 0) : 0;
  if (!n) {
    bar?.remove();
    return;
  }
  if (!bar) {
    bar = document.createElement("button");
    bar.className = "rb-all";
    bar.onclick = () => {
      let k = 0;
      ED.page.lines.forEach((l, i) => {
        let changed = false;
        for (const r of l.rubies || []) if (insertRubyInto(l, r)) changed = true;
        if (changed) {
          k++;
          updateLineText(i);
        }
      });
      toast(k ? `${k}行にルビを入れました` : "入れられるルビはありませんでした");
    };
    box.prepend(bar);
  }
  bar.textContent = `読み取ったルビをすべて入れる（${n}）`;
}

function refreshOcr(i) {
  const l = ED.page.lines[i];
  const o = rowOf(i)?.querySelector(".ocr");
  if (!o) return;
  o.hidden = l.text === l.ocr || (l.hand && !l.ocr);
  o.textContent = "OCR：" + l.ocr;
}

function refreshRow(i) {
  const row = rowOf(i);
  if (!row) return;
  const l = ED.page.lines[i];
  row.className =
    "ln r-" + roleClass(l.role) + (isLow(l) ? " low" : "") + (isSkipped(l) ? " dim" : "") + (i === ED.sel ? " sel" : "") + (inRange(i) ? " inrange" : "") +
    (l.flag != null ? " flagged" : "") + (l.hand ? " hand" : "");
  const rb = row.querySelector(".role");
  rb.textContent = l.role;
  rb.className = "role r-" + roleClass(l.role);
  rb.hidden = l.role === "本文";
  const flags = [];
  if (isLow(l)) flags.push(`<span class="f-low">自信度 ${Math.round(l.conf * 100)}%</span>`);
  if (l.hand) flags.push('<span class="f-hand">手で直した枠</span>');
  if (l.indent) flags.push('<span class="f-indent">字下げ</span>');
  if (!isSkipped(l)) {
    const j = joinLabel(i);
    if (j !== "つなぐ") flags.push(`<span class="f-join${j.startsWith("改行") ? " brk" : ""}">${j}</span>`);
  }
  row.querySelector(".flags").innerHTML = flags.join("");
  const ti = row.querySelector(".t-indent");
  ti.classList.toggle("on", !!l.indent);
  const tj = row.querySelector(".t-join");
  tj.hidden = isSkipped(l);
  tj.disabled = forcedJoin(i);
  tj.textContent = joinLabel(i);
  tj.classList.toggle("brk", joinLabel(i).startsWith("改行"));
  refreshOcr(i);
  refreshFlag(i);
}

/** 役割や continues が変わったあと、全行の札と画像の印を合わせる */
function refreshRows() {
  syncLastJoin();
  ED.page.lines.forEach((_, i) => {
    refreshRow(i);
    refreshLineSvg(i);
  });
  renderSelLine();
}

function roleSheet(i) {
  const l = ED.page.lines[i];
  sheet(ROLES.map((r) => ({ label: r, on: l.role === r, act: () => setRole(i, r) })), `${i + 1}行目の役割`);
}

/** 行を長押ししたときのメニュー（Mac の右クリックの代わり） */
function lineSheet(i) {
  const l = ED.page.lines[i];
  const rangeItem =
    ED.sel >= 0 && ED.sel !== i
      ? [{ label: `${ED.sel + 1}行目からここまでを選ぶ（範囲の注記用）`, act: () => extendRange(i) }]
      : [];
  sheet(
    [
      { label: "注記を入れる…", act: () => annotSheet(i) },
      ...rangeItem,
      "-",
      { label: l.flag != null ? "「読み直す」の印・メモを直す…" : "「読み直す」の印を付ける…（あとで Mac で読み直す）", act: () => flagLine(i) },
      { label: "枠を直す（足す・分ける・消す・大きさ）…", act: () => frameOpenFor(i) },
      { label: ED.page.reocr != null ? "このページの「OCRし直す」の印…" : "このページに「OCRし直す」の印を付ける…（行が抜けているなど）", act: flagPage },
      "-",
      ...ROLES.map((r) => ({ label: "役割：" + r, on: l.role === r, act: () => setRole(i, r) })),
      "-",
      { label: "段落の頭（字下げ）", on: !!l.indent, act: () => setIndent(i, !l.indent) },
      ...(isSkipped(l) || forcedJoin(i) ? [] : [{ label: "次の行につなぐ", on: !!l.joins, act: () => setJoin(i, !l.joins) }]),
      ...(isSkipped(l) || forcedJoin(i) ? [] : [{ label: `この後に空行…（${l.blank ? l.blank + "行" : "なし"}）`, act: () => blankSheet(i) }]),
      ...(l.text !== l.ocr ? [{ label: "OCRの原文に戻す", act: () => resetToOcr(i) }] : []),
    ],
    `${i + 1}行目`
  );
}

// ───────── 読み直しの印（2026-11-14） ─────────
// 出先で OCR の失敗に気づいたら印（とメモ）を付けておき、Mac の「印の行を読み直す」「印のページをOCRし直す」で
// まとめて片付ける。読み直した候補（l.cands）はファイルに入るので、ここでも選べる

const LINE_PRESETS = ["字が違う", "字が抜けている", "ルビが本文に混ざった", "行が分かれている", "割注"];
const PAGE_PRESETS = ["行が抜けている", "枠がおかしい", "読み順が違う", "割注・ルビがおかしい"];

function refreshFlag(i) {
  const box = rowOf(i)?.querySelector(".flagbox");
  if (!box) return;
  const l = ED.page.lines[i];
  box.replaceChildren();
  box.hidden = l.flag == null;
  if (l.flag == null) return;
  const tag = document.createElement("button");
  tag.className = "flag-tag";
  tag.textContent = "読み直す" + (l.flag ? "：" + l.flag : "");
  tag.onclick = (e) => {
    e.stopPropagation();
    flagLine(i);
  };
  box.append(tag);
  for (const c of l.cands || []) {
    const b = document.createElement("button");
    b.className = "cand-chip";
    b.textContent = c.text;
    b.title = c.how;
    b.onclick = (e) => {
      e.stopPropagation();
      l.text = c.text;
      l.flag = null;
      l.cands = null;
      updateLineText(i);
      refreshLineSvg(i);
      toast("候補にして、印を外しました");
    };
    box.append(b);
  }
  const note = document.createElement("span");
  note.className = "flag-note";
  note.textContent = !l.cands ? "Mac の「印の行を読み直す」で候補が出ます" : l.cands.length ? "候補を押すと本文に入り、印が外れます" : "読み直しても違う読みはありませんでした";
  box.append(note);
}

function setLineFlag(i, note) {
  const l = ED.page.lines[i];
  if (note == null || l.flag == null) l.cands = null;
  l.flag = note;
  refreshRow(i);
  refreshLineSvg(i);
  markDirty();
}

function flagLine(i) {
  const l = ED.page.lines[i];
  flagDialog({
    title: `${i + 1}行目に「読み直す」の印`,
    presets: LINE_PRESETS,
    note: l.flag,
    onSave: (note) => setLineFlag(i, note),
  });
}

function flagPage() {
  flagDialog({
    title: `${ED.idx + 1}ページに「OCRし直す」の印（Mac でOCRし直すと、このページの修正は消えます）`,
    presets: PAGE_PRESETS,
    note: ED.page.reocr,
    onSave: (note) => {
      ED.page.reocr = note;
      renderPageFlag();
      markDirty();
    },
  });
}

/** 上の「OCRし直す」の印（押すとメモを直す・外す） */
function renderPageFlag() {
  const b = $("ed-pageflag");
  const r = ED.page?.reocr;
  b.hidden = r == null;
  if (r != null) b.textContent = "このページは「OCRし直す」" + (r ? "：" + r : "") + "　›";
}
$("ed-pageflag").onclick = () => ED.page && flagPage();

/** 印のメモを書く画面。note が undefined/null なら新しく付ける。onSave(メモ) か onSave(null)（外す） */
function flagDialog({ title, presets, note, onSave }) {
  const had = note != null;
  $("flag-title").textContent = title;
  const ta = $("flag-note");
  ta.value = note || "";
  const pr = $("flag-presets");
  pr.replaceChildren();
  for (const p of presets) {
    const b = document.createElement("button");
    b.textContent = p;
    b.onclick = () => {
      const parts = ta.value.split("・").map((s) => s.trim()).filter(Boolean);
      const k = parts.indexOf(p);
      if (k >= 0) parts.splice(k, 1);
      else parts.push(p);
      ta.value = parts.join("・");
      mark();
    };
    pr.append(b);
  }
  const mark = () => {
    const parts = ta.value.split("・").map((s) => s.trim());
    for (const b of pr.children) b.classList.toggle("on", parts.includes(b.textContent));
  };
  ta.oninput = mark;
  mark();
  $("flag-off").hidden = !had;
  $("flag-ok").textContent = had ? "直す" : "印を付ける";
  const close = () => {
    $("flag-dlg").hidden = true;
    $("flag-bg").hidden = true;
  };
  $("flag-ok").onclick = () => {
    close();
    onSave(ta.value.replace(/[\r\n]+/g, " ").trim());
  };
  $("flag-off").onclick = () => {
    close();
    onSave(null);
  };
  $("flag-cancel").onclick = close;
  $("flag-bg").onclick = close;
  $("flag-bg").hidden = false;
  $("flag-dlg").hidden = false;
}

function resetToOcr(i) {
  ED.page.lines[i].text = ED.page.lines[i].ocr;
  updateLineText(i);
}

function selectLine(i, fromInput = false) {
  if (!ED.page || i < 0 || i >= ED.page.lines.length) return;
  const prev = ED.sel;
  ED.sel = i;
  if (!ED.keepAnchor && ED.anchor != null) {
    ED.anchor = null;
    markRange();
  }
  if (prev >= 0 && prev !== i) {
    refreshRow(prev);
    refreshLineSvg(prev);
  }
  refreshRow(i);
  refreshLineSvg(i);
  renderSelLine();
  renderCrop();
  showAnnotBar();
  markPreviewSel(); // tate.js
  if (window.frameDecorate) frameDecorate();
  if (window.frameBar) frameBar();
  if (ED.tab === "img") scrollImageTo(i);
  else if (fromInput) setTimeout(() => rowOf(i)?.scrollIntoView({ block: "nearest" }), 250); // キーボードが出たあと
}

/** 行の選択を外す（注記の帯も閉じる。Android の戻るから。2026-11-18） */
function deselectLine() {
  const prev = ED.sel;
  if (prev < 0) return;
  ED.sel = -1;
  if (ED.anchor != null) {
    ED.anchor = null;
    markRange();
  }
  if (document.activeElement?.blur) document.activeElement.blur();
  refreshRow(prev);
  refreshLineSvg(prev);
  renderSelLine();
  renderCrop();
  showAnnotBar();
  markPreviewSel();
  if (window.frameDecorate) frameDecorate();
  if (window.frameBar) frameBar();
}
window.deselectLine = deselectLine;

// ───────── 数行の選択（範囲の注記用。Mac 版の ⇧クリックの代わりに、行の長押しメニューから） ─────────
// 選んでいる範囲（selRange・inRange）は ui/lines.js

function markRange() {
  if (!ED.page) return;
  for (const row of $("ed-lines").querySelectorAll(".ln")) row.classList.toggle("inrange", inRange(Number(row.dataset.i)));
  for (const g of $("ed-svg").querySelectorAll("g[data-i]")) g.classList.toggle("inrange", inRange(Number(g.dataset.i)));
}
/** いま選んでいる行から i までを選ぶ */
function extendRange(i) {
  if (ED.anchor == null) ED.anchor = ED.sel >= 0 ? ED.sel : i;
  ED.keepAnchor = true;
  try {
    selectLine(i);
  } finally {
    ED.keepAnchor = false;
  }
  markRange();
  const r = selRange();
  toast(`${r[0] + 1}〜${r[1] + 1}行目を選びました。注記の帯の「範囲▾」で囲めます`);
}

function focusLine(i) {
  const ta = rowOf(i)?.querySelector("textarea");
  if (!ta) return;
  selectLine(i);
  ta.focus();
  rowOf(i).scrollIntoView({ block: "center" });
}

// ───────── 保存 ─────────

function currentEdit() {
  const p = ED.page;
  return {
    status: p.status,
    continues: !!p.continues,
    // src：画面の各行がファイルの何行目か（新しい行は null）。base：枠を手で直した行の中身（段階9。frames.js）
    lines: p.lines.map((l) => ({
      src: l._o ?? null,
      ...(l._was && l._o != null ? { was: l._was } : {}),
      ...(l._base ? { base: plainLine(l) } : {}),
      text: l.text,
      role: l.role,
      indent: !!l.indent,
      joins: l.joins == null ? null : !!l.joins,
      blank: l.blank || 0, // この後の空行（段階10②）
      flag: l.flag ?? null,
    })),
    reocr: p.reocr ?? null, // 「OCRし直す」の印（2026-11-14）
    ...(p._marks ? { marks: p.marks } : {}), // 読まない領域を行にしたとき（段階9）
  };
}

function markDirty() {
  ED.dirty = true;
  setSaveState("未保存", "dirty");
  clearTimeout(ED.timer);
  ED.timer = setTimeout(flushSave, AUTOSAVE_MS);
}

/** 未保存の変更があれば保存する。成功（または変更なし）なら true */
async function flushSave() {
  clearTimeout(ED.timer);
  if (ED.saving) await ED.saving;
  if (!ED.page || !ED.dirty) return true;
  const id = BOOK.pages[ED.idx].id;
  const edit = currentEdit();
  const sent = ED.page.lines.slice();
  const sentMarks = ED.page._marks;
  ED.dirty = false;
  setSaveState("保存中…");
  let ok = true;
  ED.saving = (async () => {
    try {
      const s = await invoke("save_page", { dir: BOOK.dir, id, edit });
      // ファイルは送った並びになったので、各行の「ファイルの何行目か」を付け直す（段階9）
      if (ED.page && BOOK.pages[ED.idx]?.id === id) {
        sent.forEach((l, k) => {
          l._o = k;
          l._was = l.box.slice();
          delete l._base;
        });
        if (sentMarks) delete ED.page._marks;
      }
      updatePageSummary(s);
      if (!ED.dirty) setSaveState("保存済み", "ok");
    } catch (e) {
      ok = false;
      ED.dirty = true;
      setSaveState("保存できません", "ng");
      toast(String(e), 6000);
    }
  })();
  await ED.saving;
  ED.saving = null;
  if (ok && ED.dirty) return flushSave();
  return ok;
}

leaveHooks.edit = flushSave;
// アプリが裏に回ったら保存
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") flushSave();
});

async function gotoPage(i) {
  if (!BOOK || i < 0 || i >= BOOK.pages.length) return;
  if (!(await flushSave())) return;
  await loadPageAt(i);
}

$("ed-prev").onclick = () => gotoPage(ED.idx - 1);
$("ed-next").onclick = () => gotoPage(ED.idx + 1);
$("ed-donext").onclick = async () => {
  if (!ED.page) return;
  if (ED.page.status !== "確認済み") {
    ED.page.status = "確認済み";
    markDirty();
  }
  if (!(await flushSave())) return;
  // 未確認だけを見ているときは、次の未確認のページへ
  let k = ED.idx + 1;
  if (FILTER === "todo") while (k < BOOK.pages.length && !pageVisible(BOOK.pages[k])) k++;
  if (k < BOOK.pages.length) await loadPageAt(k);
  else {
    renderBar();
    setSaveState("保存済み（最後です）", "ok");
  }
};

window.addEventListener("resize", () => {
  if (currentView !== "edit") return;
  if (ED.zoom.mode !== "custom") applyZoom();
  renderCrop();
  // キーボードの出し入れで幅が変わると折り返しも変わる
  if (ED.tab === "text") $("ed-lines").querySelectorAll("textarea").forEach(autoHeight);
});
