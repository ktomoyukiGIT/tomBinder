// 対照編集：上の帯（ページの移動・確認済み・拡大など）・キー・開いたときの表示の初期化（editor.js から分けた。2026-11-27）
// 最後に読み込む（ほかの ed_*.js の関数を、読み込みのときに呼ぶため）

// ───────── ツールバー ─────────

async function gotoPage(i) {
  const b = currentBook();
  if (!b || i < 0 || i >= b.pages.length) return;
  if (!(await flushSave())) return;
  await loadPageAt(i);
}

async function backToList() {
  if (ED.from === "read") {
    await window.openReader(ED.idx);
    return;
  }
  if (!(await showView("book"))) return;
  renderGrid();
  const card = $("book-grid").querySelector(`[data-i="${ED.idx}"]`);
  card?.scrollIntoView({ block: "center" });
}

$("ed-back").onclick = backToList;
$("ed-prev").onclick = () => gotoPage(ED.idx - 1);
$("ed-next").onclick = () => gotoPage(ED.idx + 1);
$("ed-status").onclick = toggleStatus;
function setContinues(v) {
  if (!ED.page) return;
  ED.page.continues = v;
  const k = lastTextIdx();
  if (v && k >= 0) ED.page.lines[k].blank = 0; // 次のページに続くなら空行はない（段階10②）
  refreshJoins(); // 最後の行のスイッチと連動
  markDirty();
}
function toggleStatus() {
  if (!ED.page) return;
  ED.page.status = ED.page.status === "確認済み" ? "未確認" : "確認済み";
  markDirty();
}
/** 次の未確認のページ（OCR済みのもの）。なければ -1 */
function nextTodo(from) {
  const ps = currentBook()?.pages || [];
  for (let k = from + 1; k < ps.length; k++) if (ps[k].ready && ps[k].status !== "確認済み") return k;
  return -1;
}
async function doneAndNext() {
  if (!ED.page) return;
  if (ED.page.status !== "確認済み") {
    ED.page.status = "確認済み";
    markDirty();
  }
  if (!(await flushSave())) return;
  const b = currentBook();
  if (ED.idx + 1 < b.pages.length) await loadPageAt(ED.idx + 1);
  else setSaveState("保存済み（最後のページです）", "ok");
}
$("ed-done-next").onclick = doneAndNext;
function insertAllRubies() {
  if (!ED.page) return;
  ED.page.lines.forEach((l, i) => {
    let changed = false;
    for (const r of l.rubies || []) changed = insertRubyInto(l, r) || changed;
    if (changed) updateLineText(i);
  });
}
$("ed-ruby-all").onclick = insertAllRubies;

for (const b of document.querySelectorAll(".ed-tools [data-z]")) b.onclick = () => setZoomMode(b.dataset.z);
function edZoom(f) {
  if (f === 0) return ED.view === "tate" ? setPreviewSize(18) : setZoomMode("page");
  if (ED.view === "tate") setPreviewSize(ED.pvSize + (f > 1 ? 2 : -2));
  else zoomBy(f);
}
$("ed-zoom-in").onclick = () => edZoom(1.25);
$("ed-zoom-out").onclick = () => edZoom(0.8);
setEdView(ED.view);
setAnnotBar(ED.annotBar);
setLegend(ED.legend);
applyFrameVis();
window.addEventListener("resize", () => {
  if (currentView === "edit" && ED.zoom.mode !== "custom") applyZoom();
});

// キー：⌘S・⌘J などメニューにある操作はメニュー（menu.rs・menu.js）が受け持つ。ここではメニューにないキーだけ
const isTextField = (a) =>
  a instanceof HTMLTextAreaElement || a instanceof HTMLSelectElement || (a instanceof HTMLInputElement && a.type !== "checkbox");
document.addEventListener("keydown", (e) => {
  if (currentView !== "edit" || e.isComposing) return;
  if (document.querySelector("dialog[open]")) return; // 検索と置換などのダイアログの間は効かせない
  const cmd = e.metaKey || e.ctrlKey;
  const plain = !cmd && !e.altKey && !e.shiftKey;
  if (cmd && (e.key === "+" || e.key === ";")) {
    // ⌘＋（JISキーボードの ⌘; も）。⌘= はメニューの「拡大」
    e.preventDefault();
    edZoom(1.25);
  } else if (plain && (e.key === "ArrowLeft" || e.key === "ArrowRight") && !isTextField(document.activeElement)) {
    // ← が前のページ、→ が次のページ（入力欄の中では文字の移動のまま）
    e.preventDefault();
    gotoPage(ED.idx + (e.key === "ArrowRight" ? 1 : -1));
  } else if (e.key === "Escape" && !isTextField(document.activeElement)) {
    e.preventDefault();
    // 校正・検索の一覧から来ていれば、その一覧へ（trail.js）
    if (window.trailActive && window.trailActive()) window.trailBack();
    else backToList();
  }
});
