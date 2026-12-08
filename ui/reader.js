// 通し読み（仕様書5.3）と書き出し（6章）
// 注記の見た目は aozora.js（段階5）
// 1冊分を結合して縦書きで表示する。ページの境目に印を出し、印を押すとそのページの対照編集へ。
// main.js の $ / invoke / showView、shelf.js の currentBook / el を使う

const RD = {
  size: 18, // 文字の大きさ（px）
};
try {
  const v = Number(localStorage.getItem("tb-read-size"));
  if (v >= 12 && v <= 32) RD.size = v;
} catch (_) {}

function pageMark(pi) {
  const b = currentBook();
  const p = b.pages[pi];
  const st = p ? (p.status === "確認済み" ? "done" : p.ready ? "todo" : "none") : "none";
  const m = el("button", "pm " + st, String(pi + 1));
  m.dataset.p = pi;
  m.title = `${pi + 1}ページ（${p ? p.original : ""}・${p ? p.status : ""}）。押すと対照編集へ`;
  m.onclick = (e) => {
    e.stopPropagation();
    window.openEditor(pi, "read");
  };
  return m;
}

async function renderReader(scrollToPage) {
  const b = currentBook();
  if (!b) return;
  $("rd-title").textContent = b.title;
  $("rd-msg").hidden = true;
  const body = $("rd-body");
  let bt;
  try {
    bt = await invoke("book_text", { dir: b.dir });
  } catch (e) {
    body.replaceChildren(el("div", "note pad", String(e)));
    return;
  }
  // ページ一覧の状態（確認済みかどうか）も新しくしておく
  try {
    const nb = await invoke("open_book", { dir: b.dir });
    b.pages = nb.pages;
  } catch (_) {}

  const nParas = bt.paras.filter((p) => p.pieces.some((x) => x.text)).length;
  const chars = bt.paras.reduce((n, p) => n + p.pieces.reduce((m, x) => m + [...x.text].length, 0), 0);
  let info = `${bt.pages}ページ・${nParas}段落・約${chars.toLocaleString()}字`;
  if (bt.unchecked) info += `・未確認 ${bt.unchecked}ページ`;
  if (bt.not_ready) info += `・未OCR ${bt.not_ready}ページ`;
  $("rd-info").textContent = info;

  const frag = AZ.renderParas(bt.paras, {
    mark: (piece) => pageMark(piece.page),
    piece: (piece, span) => {
      span.dataset.p = piece.page;
      span.title = `${piece.page + 1}ページ（ダブルクリックで対照編集へ）`;
      span.ondblclick = () => window.openEditor(piece.page, "read");
    },
  });
  body.replaceChildren(frag);
  body.style.fontSize = RD.size + "px";
  if (scrollToPage != null) {
    const m = body.querySelector(`.pm[data-p="${scrollToPage}"]`);
    if (m) {
      m.scrollIntoView({ block: "center", inline: "center" });
      m.classList.add("hit");
      setTimeout(() => m.classList.remove("hit"), 1600);
    }
  } else {
    body.scrollLeft = 0; // 縦書きの始まり（右端）
  }
}

/** 通し読みを開く。page を渡すと、そのページの境目まで送る（対照編集から戻ったとき） */
window.openReader = async (page = null) => {
  if (!(await showView("read"))) return;
  await renderReader(page);
};

// 縦書きは横に送るので、上下のスクロールを左右に変える
$("rd-body").addEventListener(
  "wheel",
  (e) => {
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      e.preventDefault();
      $("rd-body").scrollLeft -= e.deltaY;
    }
  },
  { passive: false }
);

function setReadSize(v) {
  RD.size = Math.min(32, Math.max(12, v));
  $("rd-body").style.fontSize = RD.size + "px";
  try {
    localStorage.setItem("tb-read-size", String(RD.size));
  } catch (_) {}
}
$("rd-smaller").onclick = () => setReadSize(RD.size - 2);
$("rd-larger").onclick = () => setReadSize(RD.size + 2);
$("rd-reload").onclick = () => renderReader(null);
$("rd-back").onclick = async () => {
  if (await showView("book")) window.renderGrid();
};
$("rd-export").onclick = () => window.exportBook($("rd-msg"));

document.addEventListener("keydown", (e) => {
  if (currentView !== "read" || e.isComposing || e.metaKey || e.ctrlKey) return;
  if (document.querySelector("dialog[open]")) return; // 検索と置換などのダイアログの間は効かせない
  const body = $("rd-body");
  const step = body.clientWidth * 0.9;
  if (e.key === "ArrowLeft" || e.key === "PageDown" || (e.key === " " && !e.shiftKey)) {
    e.preventDefault();
    body.scrollBy({ left: -step, behavior: "smooth" });
  } else if (e.key === "ArrowRight" || e.key === "PageUp" || (e.key === " " && e.shiftKey)) {
    e.preventDefault();
    body.scrollBy({ left: step, behavior: "smooth" });
  } else if (e.key === "Escape") {
    e.preventDefault();
    $("rd-back").onclick();
  }
});

// ───────── 書き出し ─────────

/** 青空文庫形式で書き出す。結果は msgEl に出す */
window.exportBook = async (msgEl) => {
  const b = currentBook();
  if (!b) return;
  msgEl.hidden = false;
  msgEl.className = msgEl.id === "rd-msg" ? "rd-msg" : "note inline";
  msgEl.textContent = "書き出し先を選んでください…";
  let r;
  try {
    r = await invoke("export_aozora", { dir: b.dir });
  } catch (e) {
    msgEl.textContent = "書き出せませんでした：" + e;
    msgEl.classList.add("ng");
    return;
  }
  if (!r) {
    msgEl.hidden = true;
    return;
  }
  msgEl.replaceChildren();
  msgEl.append(`書き出しました（${r.paras}段落・${r.chars.toLocaleString()}字）：`);
  const a = el("a", "link", r.path);
  a.onclick = () => invoke("reveal", { path: r.path });
  a.title = REVEAL_LABEL;
  msgEl.append(a);
  const warn = [];
  if (r.unchecked) warn.push(`未確認のページが ${r.unchecked} あります`);
  if (r.not_ready) warn.push(`OCRしていないページが ${r.not_ready} あります`);
  if (warn.length) msgEl.append(el("span", "warn", "　" + warn.join("・")));
};
