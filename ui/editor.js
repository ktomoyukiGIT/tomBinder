// 対照編集（仕様書5.2）
// 左：画像と行の枠、右：行ごとのテキスト。変更は少し待ってから pages/NNNN.json に自動保存する。
// 段階5：注記の入力（色分け・ボタン・広い入力欄）と、ページの縦書きプレビュー
// main.js の $ / invoke / showView / viewLeaveHooks / imageUrl、shelf.js の currentBook、aozora.js の AZ などを使う
//
// 2026-11-27に役割ごとに分けた（中身と並びは変えていない）。このファイルは共通の状態（ED）とページを開くところ。
//   ed_image.js：左の画像と枠・拡大縮小
//   ed_lines.js：右の行の一覧・つなぐ／改行・ルビの札・行の入れ替え・役割と字下げ・数行の選択
//   ed_annot.js：入力欄の色分け・注記の入力・枠の説明と枠を隠す・広い入力欄
//   ed_preview.js：ページの縦書きプレビュー
//   ed_save.js：保存・行の読み直し・ページのOCRし直し・読み直しの印
//   ed_tools.js：上の帯・キー・開いたときの表示の初期化（最後に読み込む）
// index.html でこの順に読み込む。読み込みのときに動く処理があるので、順を入れ替えない

// 割注（⌥⌘6）・無視（⌥⌘7）はあとから足したもの。それまでのキーを変えないよう最後に置く
const ROLES = ["本文", "見出し", "柱", "ノンブル", "その他", "割注", IGNORED];

const ED = {
  idx: -1, // ページ一覧の何番目か
  page: null, // load_page の結果（null なら未OCR）
  size: [0, 0],
  sel: -1, // 選んでいる行
  dirty: false,
  saving: null, // 保存中の Promise
  timer: null,
  zoom: { mode: "page", scale: 1 },
  lastInput: null, // 最後にフォーカスのあった入力欄（ルビ注記ボタン用）
  lastIdx: -2, // 最後の行（joins を continues にそろえる行）。役割の変更で入れ替わる
  lastSaved: undefined, // その行が最後になる前の joins
  from: "book", // どこから開いたか（"book"＝ページ一覧、"read"＝通し読み）。戻る先になる
  view: "img", // 左の表示（"img"＝画像と枠、"tate"＝縦書きプレビュー）
  pvSize: 18, // プレビューの文字の大きさ
  pvTimer: null,
  pvSeq: 0,
  wide: false, // 広い入力欄を出しているか
  annotBar: true, // 注記のボタンの帯を出すか（段階6：表示メニューで切り替え）
  legend: false, // 枠の色の説明を出すか（段階6）
  hideFrames: false, // 枠を隠すか（段階10①。アプリを閉じるまで覚える。「枠を直す」の間は出す）
  anchor: null, // 範囲の選択の起点（段階7。⇧クリック・⇧↑↓で数行を選ぶ。null なら1行だけ）
  keepAnchor: false,
  picBefore: null, // 「画像のページ」にする前の状態（未確認・確認済み）
};
try {
  if (localStorage.getItem("tb-ed-view") === "tate") ED.view = "tate";
  const v = Number(localStorage.getItem("tb-pv-size"));
  if (v >= 12 && v <= 32) ED.pvSize = v;
  ED.wide = localStorage.getItem("tb-ed-wide") === "1";
  ED.annotBar = localStorage.getItem("tb-ed-annotbar") !== "0";
  ED.legend = localStorage.getItem("tb-ed-legend") === "1";
} catch (_) {}
function saveFlag(key, on) {
  try {
    localStorage.setItem(key, on ? "1" : "0");
  } catch (_) {}
}

// ───────── ページを開く ─────────

window.openEditor = async (i, from = "book") => {
  ED.from = from;
  $("ed-back").textContent = from === "read" ? "← 通し読み" : "← 一覧";
  $("ed-back").title = (from === "read" ? "通し読みへ" : "ページ一覧へ") + "（Esc）";
  if (currentView === "edit") {
    if (!(await flushSave())) return;
  } else if (!(await showView("edit"))) {
    return;
  }
  await loadPageAt(i);
};

async function loadPageAt(i) {
  const b = currentBook();
  if (!b || i < 0 || i >= b.pages.length) return;
  const entry = b.pages[i];
  ED.idx = i;
  ED.sel = -1;
  ED.anchor = null;
  ED.picBefore = null;
  if (window.frameReset) frameReset(); // 枠の操作の取り消しの記録（段階9）
  if (ED.locked) {
    // OCRし直している途中でほかのページへ移った（そのページは終わるまで「未OCR」として出る）
    editLock(false);
    ED.reocr = false;
  }
  ED.dirty = false;
  ED.lastInput = null;
  setSaveState("");
  $("ed-pageno").textContent = `${i + 1} ／ ${b.pages.length}`;
  $("ed-orig").textContent = entry.original;
  $("ed-prev").disabled = i === 0;
  $("ed-next").disabled = i === b.pages.length - 1;

  ED.page = null;
  if (entry.ready) {
    try {
      ED.page = await invoke("load_page", { dir: b.dir, id: entry.id });
    } catch (e) {
      setSaveState(String(e), "ng");
    }
  }
  const img = $("ed-img");
  img.onload = () => {
    if (!ED.page) {
      ED.size = [img.naturalWidth, img.naturalHeight];
      applyZoom();
    }
  };
  img.src = imageUrl(entry.image, "full");

  const ready = !!ED.page;
  for (const id of ["ed-status", "ed-done-next", "ed-picture", "ed-ignore"]) $(id).disabled = !ready;
  for (const bt of document.querySelectorAll("#ed-annot button")) bt.disabled = !ready;
  $("ed-ruby-all").hidden = !ready || !ED.page.lines.some((l) => l.rubies && l.rubies.length);
  $("ed-empty").hidden = ready;
  renderReocrFlag();
  renderPicture();
  if (!ready) {
    $("ed-empty").textContent = "このページはまだOCRされていません。";
    $("ed-lines").replaceChildren();
    $("ed-svg").replaceChildren();
    $("ed-summary").textContent = "";
    $("ed-status").textContent = entry.status;
    $("ed-status").className = "status-btn";
    showWide();
    if (ED.view === "tate") refreshPreview(true);
    return;
  }
  // ファイルの何行目か（行を入れ替えたときの保存用）と、開いたときの枠（OCRし直したページに古い画面を保存しないため）
  ED.page.lines.forEach((l, k) => {
    l._o = k;
    l._was = l.box.slice();
  });
  ED.size = ED.page.size;
  ED.lastIdx = -2; // 最後の行の記録を取り直す
  ED.lastSaved = undefined;
  syncLastJoin();
  renderHeader();
  renderSvg();
  renderLines();
  applyZoom();
  $("ed-imgpane").scrollTo(0, 0);
  $("ed-lines").scrollTop = 0;
  showWide();
  if (ED.view === "tate") refreshPreview(true);
  menuSync();
}

function renderHeader() {
  const p = ED.page;
  const done = p.status === "確認済み";
  $("ed-status").textContent = done ? "✓ 確認済み" : "未確認";
  $("ed-status").className = "status-btn " + (done ? "done" : "todo");
  const skip = p.lines.filter((l) => l.role === IGNORED).length;
  const low = p.lines.filter(isLow).length;
  const ruby = p.lines.filter((l) => l.ruby).length;
  const changed = p.lines.filter((l) => l.text !== l.ocr).length;
  $("ed-summary").textContent =
    `${p.lines.length}行・自信度低 ${low}・ルビ ${ruby}` + (changed ? `・修正 ${changed}` : "") + (skip ? `・無視 ${skip}` : "");
}

/** 「画像のページ」の表示：上の帯のボタン・右の説明・薄い枠と行 */
function renderPicture() {
  const on = !!ED.page?.picture;
  $("ed-picture").classList.toggle("on", on);
  $("ed-picnote").hidden = !on;
  document.querySelector("#view-edit .ed-body").classList.toggle("picture", on);
}
