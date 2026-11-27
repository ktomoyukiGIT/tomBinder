// 対照編集：左の画像と行の枠・拡大縮小（editor.js から分けた。2026-11-27）
// editor.js の ED などを使う。読み込む順は index.html（editor.js → ed_image.js → ed_lines.js → ed_annot.js → ed_preview.js → ed_save.js → ed_tools.js）

// ───────── 左：画像と枠 ─────────

function applyZoom() {
  const [W, H] = ED.size;
  if (!W || !H) return;
  const pane = $("ed-imgpane");
  const pw = pane.clientWidth - 24, ph = pane.clientHeight - 24;
  let s = ED.zoom.scale;
  if (ED.zoom.mode === "page") s = Math.min(pw / W, ph / H);
  else if (ED.zoom.mode === "width") s = pw / W;
  s = Math.max(0.05, s);
  ED.zoom.scale = s;
  const st = $("ed-stage");
  st.style.width = W * s + "px";
  st.style.height = H * s + "px";
  $("ed-svg").setAttribute("viewBox", `0 0 ${W} ${H}`);
  if (window.frameDecorate) frameDecorate();
}

function setZoomMode(mode) {
  ED.zoom.mode = mode;
  for (const b of document.querySelectorAll(".ed-tools [data-z]")) b.classList.toggle("on", b.dataset.z === mode);
  applyZoom();
  if (ED.sel >= 0) scrollImageTo(ED.sel, true);
}

function zoomBy(f) {
  const pane = $("ed-imgpane");
  // 表示の中心を保つ
  const cx = (pane.scrollLeft + pane.clientWidth / 2) / ED.zoom.scale;
  const cy = (pane.scrollTop + pane.clientHeight / 2) / ED.zoom.scale;
  ED.zoom.mode = "custom";
  ED.zoom.scale = Math.min(8, Math.max(0.05, ED.zoom.scale * f));
  for (const b of document.querySelectorAll(".ed-tools [data-z]")) b.classList.remove("on");
  applyZoom();
  pane.scrollLeft = cx * ED.zoom.scale - pane.clientWidth / 2;
  pane.scrollTop = cy * ED.zoom.scale - pane.clientHeight / 2;
}

function svgEl(tag, attrs) {
  const e = document.createElementNS(SVGNS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}

function lineGroup(i) {
  const l = ED.page.lines[i];
  const [x, y, w, h] = l.box;
  const g = svgEl("g", { "data-i": i });
  g.setAttribute(
    "class",
    `lb r-${roleClass(l.role)}` + (isLow(l) ? " low" : "") + (l.ruby ? " ruby" : "") + (i === ED.sel ? " sel" : "") + (inRange(i) ? " inrange" : "") + (l.flag != null ? " flagged" : "") + (l.hand ? " hand" : "")
  );
  g.append(svgEl("rect", { x, y, width: w, height: h, "vector-effect": "non-scaling-stroke" }));
  if (l.indent) {
    // 字下げ：枠の上に短い横線
    const yy = y - Math.max(3, w * 0.25);
    g.append(svgEl("line", { x1: x, y1: yy, x2: x + w, y2: yy, class: "tick", "vector-effect": "non-scaling-stroke" }));
  }
  for (const r of l.rubies || []) {
    // 読み取ったルビの位置（選んだ行だけ表示）
    const [rx, ry, rw, rh] = r.box;
    g.append(svgEl("rect", { x: rx - 1, y: ry - 1, width: rw + 2, height: rh + 2, class: "rbox", "vector-effect": "non-scaling-stroke" }));
  }
  if (breaksAfter(i)) {
    // 改行する行：行末に小さな三角（縦書きは下端の下、横書きは右端の右）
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
  if (l.ruby) {
    // ルビ：枠の右に点線
    g.append(svgEl("line", { x1: x + w + 2, y1: y, x2: x + w + 2, y2: y + h, class: "rb", "vector-effect": "non-scaling-stroke" }));
  }
  const t = svgEl("title", {});
  t.textContent = `${i + 1}：${l.text}（${l.role}・` + (l.hand ? "手で直した枠）" : `自信度 ${Math.round(l.conf * 100)}%）`);
  g.append(t);
  g.addEventListener("click", (e) => {
    e.stopPropagation();
    if (window.FR && FR.eatClick) return; // 枠を動かした直後（段階9）
    if (e.shiftKey) extendRange(i, "image-nofocus");
    else selectLine(i, window.FR && FR.on ? "image-nofocus" : "image"); // 枠を直している間は入力欄に移らない（⌫で枠を消せるように）
  });
  g.addEventListener("contextmenu", (e) => lineContextMenu(i, e));
  return g;
}

function renderSvg() {
  const svg = $("ed-svg");
  svg.replaceChildren();
  (ED.page.marks || []).forEach((m, k) => {
    const [x, y, w, h] = m.box;
    const r = svgEl("rect", { x, y, width: w, height: h, class: "mark", "data-m": k, "vector-effect": "non-scaling-stroke" });
    const t = svgEl("title", {});
    t.textContent = `${m.role}（文字を読まない領域）`;
    r.append(t);
    // 右クリック（枠を直している間は押すだけでも。frames.js）で「この領域を行にする」（段階9）
    r.addEventListener("contextmenu", (e) => markMenu(k, e));
    svg.append(r);
  });
  ED.page.lines.forEach((_, i) => svg.append(lineGroup(i)));
  if (window.frameDecorate) frameDecorate();
}

function refreshLineSvg(i) {
  const old = $("ed-svg").querySelector(`g[data-i="${i}"]`);
  if (old) old.replaceWith(lineGroup(i));
}

function scrollImageTo(i, center) {
  const l = ED.page?.lines[i];
  if (!l) return;
  const pane = $("ed-imgpane");
  const st = $("ed-stage");
  const s = ED.zoom.scale;
  const ox = st.offsetLeft, oy = st.offsetTop;
  const x = ox + l.box[0] * s, y = oy + l.box[1] * s, w = l.box[2] * s, h = l.box[3] * s;
  const vis =
    x >= pane.scrollLeft && x + w <= pane.scrollLeft + pane.clientWidth &&
    y >= pane.scrollTop && y + h <= pane.scrollTop + pane.clientHeight;
  if (vis && !center) return;
  pane.scrollTo({
    left: x + w / 2 - pane.clientWidth / 2,
    top: Math.min(y - 20, y + h / 2 - pane.clientHeight / 2),
    behavior: "smooth",
  });
}
