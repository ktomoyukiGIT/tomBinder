// 対照編集：ページの縦書きプレビュー（editor.js から分けた。2026-11-27）

// ───────── ページの縦書きプレビュー（段階5） ─────────

/** 画面で直している内容（保存とプレビューで共通） */

function currentEdit() {
  const p = ED.page;
  return {
    status: p.status,
    continues: !!p.continues,
    // src：画面の各行がファイルの何行目か（行の入れ替え・枠の編集。新しい行は null）。
    // base：枠を手で直した行の中身（段階9。frames.js）。joins が null なら Rust 側で自動判定
    lines: p.lines.map((l) => ({
      src: l._o ?? null,
      ...(l._was && l._o != null ? { was: l._was } : {}),
      ...(l._base ? { base: plainLine(l) } : {}),
      text: l.text,
      role: l.role,
      indent: !!l.indent,
      joins: l.joins == null ? null : !!l.joins,
      flag: l.flag ?? null,
      blank: l.blank || 0, // この後の空行（段階10②）
    })),
    reocr: p.reocr ?? null, // 「OCRし直す」の印（2026-11-14）
    ...(p._marks ? { marks: p.marks } : {}), // 読まない領域を行にしたとき（段階9）
  };
}

function setEdView(v) {
  ED.view = v;
  try {
    localStorage.setItem("tb-ed-view", v);
  } catch (_) {}
  for (const b of document.querySelectorAll("#ed-viewmode [data-v]")) b.classList.toggle("on", b.dataset.v === v);
  const tate = v === "tate";
  $("ed-imgpane").hidden = tate;
  $("ed-preview").hidden = !tate;
  $("ed-zoommode").hidden = tate;
  $("ed-legend").hidden = tate || !ED.legend;
  $("ed-zoom-out").title = tate ? "文字を小さく" : "縮小";
  $("ed-zoom-in").title = tate ? "文字を大きく" : "拡大";
  if (tate) refreshPreview(true);
  else {
    applyZoom();
    if (ED.sel >= 0) scrollImageTo(ED.sel, true);
  }
  menuSync();
}

function schedulePreview() {
  if (ED.view !== "tate") return;
  clearTimeout(ED.pvTimer);
  ED.pvTimer = setTimeout(() => refreshPreview(false), 200);
}

function setPreviewSize(v) {
  ED.pvSize = Math.min(32, Math.max(12, v));
  $("ed-preview").style.fontSize = ED.pvSize + "px";
  try {
    localStorage.setItem("tb-pv-size", String(ED.pvSize));
  } catch (_) {}
}

/** 縦書きの段落の中で、要素が見える位置まで横に送る（ctx：右に残す余白） */
function scrollPreviewTo(elm, ctx, onlyIfHidden) {
  const pv = $("ed-preview");
  const pr = pv.getBoundingClientRect();
  const r = elm.getBoundingClientRect();
  if (onlyIfHidden && r.left >= pr.left && r.right <= pr.right) return;
  // 縦書きは右から始まるので、要素の右端をプレビューの右端（から ctx だけ内側）にそろえる
  pv.scrollLeft += r.right - (pr.right - ctx);
}

function previewMark(pi) {
  const b = currentBook();
  const p = b.pages[pi];
  const here = pi === ED.idx;
  const st = p ? (p.status === "確認済み" ? "done" : p.ready ? "todo" : "none") : "none";
  const m = el("button", "pm " + st + (here ? " here" : ""), String(pi + 1));
  m.tabIndex = -1;
  m.title = here ? "このページの始まり" : `${pi + 1}ページ（押すとそのページへ）`;
  if (!here) m.onclick = () => gotoPage(pi);
  return m;
}

async function refreshPreview(scroll) {
  const pv = $("ed-preview");
  pv.style.fontSize = ED.pvSize + "px";
  if (!ED.page) {
    pv.replaceChildren(el("div", "note pad", "このページはまだOCRされていません。"));
    return;
  }
  const seq = ++ED.pvSeq;
  const b = currentBook();
  let r;
  try {
    r = await invoke("page_preview", { dir: b.dir, index: ED.idx, edit: currentEdit() });
  } catch (e) {
    if (seq === ED.pvSeq) pv.replaceChildren(el("div", "note pad", "表示できません：" + e));
    return;
  }
  if (seq !== ED.pvSeq) return; // もっと新しい表示を待っている
  const keep = pv.scrollLeft;
  const frag = AZ.renderParas(r.paras, {
    mark: (piece) => previewMark(piece.page),
    piece: (piece, span) => {
      if (piece.page === ED.idx) {
        span.classList.add("cur");
        span.dataset.i = piece.line;
        span.title = `${piece.line + 1}行目`;
        span.onclick = () => selectLine(piece.line, "preview");
      } else {
        span.classList.add("ctx");
        span.title = `${piece.page + 1}ページ（前後のページ）`;
      }
    },
  });
  pv.replaceChildren(frag);
  if (!r.paras.some((p) => p.pieces.some((x) => x.page === ED.idx && x.text))) {
    pv.prepend(el("div", "pv-empty", "このページには本文がありません"));
  }
  markPreviewSel(false);
  if (scroll) {
    const first = pv.querySelector(".rs.cur") || pv.querySelector(".pm.here");
    pv.scrollLeft = 0;
    if (first) scrollPreviewTo(first, 32 + ED.pvSize * 1.85 * 3, false);
  } else {
    pv.scrollLeft = keep;
  }
}

/** プレビューで、選んでいる行を目立たせる */
function markPreviewSel(scroll) {
  if (ED.view !== "tate") return;
  const pv = $("ed-preview");
  for (const x of pv.querySelectorAll(".rs.sel")) x.classList.remove("sel");
  const spans = pv.querySelectorAll(`.rs.cur[data-i="${ED.sel}"]`);
  for (const x of spans) x.classList.add("sel");
  if (scroll && spans[0]) scrollPreviewTo(spans[0], 40, true);
}

for (const b of document.querySelectorAll("#ed-viewmode [data-v]")) b.onclick = () => setEdView(b.dataset.v);
$("ed-preview").addEventListener(
  "wheel",
  (e) => {
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      e.preventDefault();
      $("ed-preview").scrollLeft -= e.deltaY;
    }
  },
  { passive: false }
);
