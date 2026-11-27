// 縦書き（Android 版、段階8の③）：対照編集の「縦書き」のタブ（このページを前後とつないだプレビュー）と、通し読み。
// 組み方は Mac 版と同じ（Rust の page_preview・book_text と aozora.js の AZ.renderParas）。
// editor.js の ED・currentEdit・selectLine・focusLine・setTab・gotoPage、main.js の BOOK・goDeeper などを使う。

const PV = {
  size: 18, // 文字の大きさ（px。プレビューと通し読みで共通）
  seq: 0,
};
try {
  const v = Number(localStorage.getItem("tbm-tate-size"));
  if (v >= 12 && v <= 32) PV.size = v;
} catch (_) {}

function setTateSize(v) {
  PV.size = Math.min(32, Math.max(12, v));
  $("ed-preview").style.fontSize = PV.size + "px";
  $("rd-body").style.fontSize = PV.size + "px";
  try {
    localStorage.setItem("tbm-tate-size", String(PV.size));
  } catch (_) {}
}

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function pageState(pi) {
  const p = BOOK.pages[pi];
  return p ? (p.status === "確認済み" ? "done" : p.ready ? "todo" : "none") : "none";
}

/** 縦書きの中で、要素が見える位置まで横に送る（ctx：右に残す余白） */
function scrollTateTo(box, elm, ctx, onlyIfHidden) {
  const br = box.getBoundingClientRect();
  const r = elm.getBoundingClientRect();
  if (onlyIfHidden && r.left >= br.left && r.right <= br.right) return;
  box.scrollLeft += r.right - (br.right - ctx);
}

// ───────── 縦書きのタブ（このページ） ─────────

function previewMark(pi) {
  const here = pi === ED.idx;
  const m = el("button", "pm " + pageState(pi) + (here ? " here" : ""), String(pi + 1));
  if (!here) m.onclick = () => gotoPage(pi);
  return m;
}

/** scroll：このページの始まりまで送る（タブを開いたとき・ページを移ったとき） */
async function refreshPreview(scroll) {
  const pv = $("ed-preview");
  pv.style.fontSize = PV.size + "px";
  if (ED.tab !== "tate") return;
  if (!ED.page) {
    pv.replaceChildren(el("div", "pv-empty", "このページはまだOCRされていません。"));
    return;
  }
  const seq = ++PV.seq;
  let r;
  try {
    r = await invoke("page_preview", { dir: BOOK.dir, index: ED.idx, edit: currentEdit() });
  } catch (e) {
    if (seq === PV.seq) pv.replaceChildren(el("div", "pv-empty", "表示できません：" + e));
    return;
  }
  if (seq !== PV.seq) return; // もっと新しい表示を待っている
  const keep = pv.scrollLeft;
  const frag = AZ.renderParas(r.paras, {
    mark: (piece) => previewMark(piece.page),
    piece: (piece, span) => {
      if (piece.page === ED.idx) {
        span.classList.add("cur");
        span.dataset.i = piece.line;
        // 押すとその行を選ぶ。選んでいる行をもう一度押すと、エディタのその行へ
        span.onclick = () => {
          if (ED.sel === piece.line) {
            setTab("text");
            focusLine(piece.line);
          } else selectLine(piece.line);
        };
      } else {
        span.classList.add("ctx");
      }
    },
  });
  pv.replaceChildren(frag);
  if (!r.paras.some((p) => p.pieces.some((x) => x.page === ED.idx && x.text))) {
    pv.prepend(el("div", "pv-empty", "このページには本文がありません"));
  }
  markPreviewSel();
  if (scroll) {
    const first = pv.querySelector(".rs.cur") || pv.querySelector(".pm.here");
    pv.scrollLeft = 0;
    if (first) scrollTateTo(pv, first, 16 + PV.size * 1.85 * 2, false);
  } else {
    pv.scrollLeft = keep;
  }
}

/** プレビューで、選んでいる行を目立たせる */
function markPreviewSel() {
  if (ED.tab !== "tate") return;
  const pv = $("ed-preview");
  for (const x of pv.querySelectorAll(".rs.sel")) x.classList.remove("sel");
  const spans = pv.querySelectorAll(`.rs.cur[data-i="${ED.sel}"]`);
  for (const x of spans) x.classList.add("sel");
  if (spans[0]) scrollTateTo(pv, spans[0], 24, true);
}

$("pv-smaller").onclick = () => setTateSize(PV.size - 2);
$("pv-larger").onclick = () => setTateSize(PV.size + 2);
$("pv-read").onclick = () => openReader(ED.idx);

// ───────── 通し読み ─────────

const RD = { page: null }; // 開いたとき・戻ったときに送るページ

function readerMark(pi) {
  const m = el("button", "pm " + pageState(pi), String(pi + 1));
  m.dataset.p = pi;
  m.onclick = (e) => {
    e.stopPropagation();
    openFromReader(pi, null);
  };
  return m;
}

/** 通し読みから対照編集へ。line があればエディタのタブでその行を選ぶ */
async function openFromReader(pi, line) {
  RD.page = pi;
  if (!(await goDeeper("edit"))) return;
  if (line != null) ED.tab = "text";
  await loadPageAt(pi);
  if (line != null && ED.page && line < ED.page.lines.length) {
    selectLine(line);
    rowOf(line)?.scrollIntoView({ block: "center" });
  }
}

async function renderReader() {
  setTitle(BOOK.title);
  const bar = $("bar-right");
  const mk = (t, f, label) => {
    const b = document.createElement("button");
    b.className = "barbtn";
    b.textContent = t;
    b.setAttribute("aria-label", label);
    b.onclick = f;
    return b;
  };
  bar.replaceChildren(mk("小", () => setTateSize(PV.size - 2), "文字を小さく"), mk("大", () => setTateSize(PV.size + 2), "文字を大きく"), mk("↻", renderReader, "読み直す"));
  const body = $("rd-body");
  body.style.fontSize = PV.size + "px";
  body.replaceChildren(el("div", "pv-empty", "組んでいます…"));
  let bt;
  try {
    bt = await invoke("book_text", { dir: BOOK.dir });
    // 確認済みの印も新しくしておく
    BOOK = await invoke("open_book", { dir: BOOK.dir });
  } catch (e) {
    body.replaceChildren(el("div", "pv-empty", String(e)));
    return;
  }
  if (currentView !== "read") return;
  const nParas = bt.paras.filter((p) => p.pieces.some((x) => x.text)).length;
  const chars = bt.paras.reduce((n, p) => n + p.pieces.reduce((m, x) => m + [...x.text].length, 0), 0);
  let info = `${bt.pages}ページ・${nParas}段落・約${chars.toLocaleString()}字`;
  if (bt.unchecked) info += `・未確認 ${bt.unchecked}`;
  if (bt.not_ready) info += `・未OCR ${bt.not_ready}`;
  $("rd-info").textContent = info + "　ページの印を押すとそのページへ、文を押すとその行を直せます";
  const frag = AZ.renderParas(bt.paras, {
    mark: (piece) => readerMark(piece.page),
    piece: (piece, span) => {
      span.dataset.p = piece.page;
      if (piece.line != null) span.onclick = () => openFromReader(piece.page, piece.line);
    },
  });
  body.replaceChildren(frag);
  body.scrollLeft = 0; // 縦書きの始まり（右端）
  if (RD.page != null) {
    const m = body.querySelector(`.pm[data-p="${RD.page}"]`);
    if (m) {
      scrollTateTo(body, m, body.clientWidth / 2, false);
      m.classList.add("hit");
      setTimeout(() => m.classList.remove("hit"), 1600);
    }
  }
}

/** 通し読みを開く。page を渡すと、そのページの境目まで送る */
async function openReader(page) {
  if (!BOOK) return;
  RD.page = page;
  if (!(await goDeeper("read"))) return;
  await renderReader();
}
// 対照編集から戻ったとき：直した内容を入れて組み直し、開いていたページまで送る
restoreHooks.read = () => {
  if (ED.idx >= 0) RD.page = ED.idx;
  return renderReader();
};
