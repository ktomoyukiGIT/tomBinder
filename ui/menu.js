// メニューバーと右クリックメニュー（段階6、仕様書8章）
// ・メニューの項目が選ばれると Rust から "menu" イベントで id が届く（右クリックメニューは "ctx." 付き）
// ・画面の状態に合わせて、使えない項目を灰色に、チェックを付け外しする（menu_state）
// main.js・shelf.js・editor.js・reader.js の関数と変数を使うので、最後に読み込む

const MENU = {
  sent: {}, // id → 最後に送った状態（変わったものだけ送る）
  queued: false,
};

/** 状態をまとめて計算する。{ id: { enabled, checked } } */
function menuStateNow() {
  const v = currentView;
  const b = typeof currentBook === "function" ? currentBook() : null;
  const inBook = !!b && (v === "book" || v === "edit" || v === "read");
  const pg = v === "edit" && !!ED.page;
  const line = pg && ED.sel >= 0 ? ED.page.lines[ED.sel] : null;
  const n = b ? b.pages.length : 0;
  const S = {};
  const set = (id, enabled, checked) => (S[id] = checked === undefined ? { enabled: !!enabled } : { enabled: !!enabled, checked: !!checked });

  set("settings", true);
  set("view_shelf", true);
  set("view_ocr", true);
  set("open_folder", !running);
  set("open_pdf", !running);
  set("install_engine", !running && !engineInstalling);
  const unread = b ? b.pages.filter((p) => p.ready && !p.ruby_read).length : 0;
  set("read_ruby", v === "book" && unread > 0 && !rubyRunning);
  set("export", inBook);
  set("reveal", inBook);
  set("save", pg);
  set("search", inBook);
  set("rules", inBook);
  set("proof", inBook);
  set("trail_next", window.trailCan && window.trailCan(1));
  set("trail_prev", window.trailCan && window.trailCan(-1));

  for (const r of ROLES) set("role:" + r, !!line, line && line.role === r);
  set("indent", !!line, line && line.indent);
  set("join", line && !isSkipped(line) && !forcedJoin(ED.sel), line && (line.joins || forcedJoin(ED.sel)));
  set("continues", pg && lastTextIdx() >= 0, pg && ED.page.continues);
  set("blank_cycle", line && !isSkipped(line) && !forcedJoin(ED.sel));
  set("ruby_all", pg && ED.page.lines.some((l) => l.rubies && l.rubies.length));
  set("reocr_line", !!line && engineOk);
  set("reocr_page", v === "edit" && ED.idx >= 0 && !running && engineOk);
  set("status", pg, pg && ED.page.status === "確認済み");
  // 行の枠を手で直す（段階9）
  const multi = !!line && ED.anchor != null && ED.anchor !== ED.sel;
  set("frame_mode", pg, FR.on && !FR.ignore);
  set("frame_ignore", pg, FR.ignore);
  set("picture", pg, pg && ED.page.picture);
  set("frame_split", !!line && !FR.busy);
  set("frame_merge", multi && !FR.busy);
  set("frame_delete", !!line && !FR.busy);
  set("frame_undo", pg && FR.undo.length > 0 && !FR.busy);

  const canAnnot = pg && (ED.sel >= 0 || (ED.lastInput && ED.lastInput.isConnected));
  // 注記の項目はまとめて（Rust 側で「annot:」で始まる項目すべてに当てる）。範囲の注記は行を選んでいれば
  set("annot:*", canAnnot);

  set("view_tate", v === "edit", ED.view === "tate");
  set("wide", v === "edit", ED.wide);
  set("annot_bar", v === "edit", ED.annotBar);
  set("legend", v === "edit" && ED.view === "img", ED.legend);
  set("hide_frames", v === "edit" && ED.view === "img", ED.hideFrames);
  const zoomable = true; // 本棚・一覧・一括OCRは画面全体の拡大縮小
  set("zoom_in", zoomable);
  set("zoom_out", zoomable);
  set("zoom_page", zoomable);
  set("zoom_width", v === "edit" && ED.view === "img");
  set("read", inBook && v !== "read");
  set("reload", v === "read" || v === "book" || v === "shelf");

  set("prev", v === "edit" && ED.idx > 0);
  set("next", v === "edit" && ED.idx < n - 1);
  set("done_next", pg);
  set("next_todo", (v === "edit" || v === "book") && b && nextTodo(v === "edit" ? ED.idx : -1) >= 0);
  set("back", v === "book" || v === "edit" || v === "read");
  return S;
}

/** 状態が変わった項目だけ Rust に送る（呼ばれるたびに送らず、まとめて1回）。
 *  main.js の仮の menuSync を置き換える */
menuSync = function () {
  if (MENU.queued) return;
  MENU.queued = true;
  setTimeout(() => {
    MENU.queued = false;
    let S;
    try {
      S = menuStateNow();
    } catch (_) {
      return; // 読み込みの途中など
    }
    const items = [];
    for (const [id, st] of Object.entries(S)) {
      const key = JSON.stringify(st);
      if (MENU.sent[id] === key) continue;
      MENU.sent[id] = key;
      items.push({ id, ...st });
    }
    if (items.length) invoke("menu_state", { items }).catch(() => {});
  }, 0);
};

// 選択やフォーカスが変わったら状態を見直す
for (const ev of ["focusin", "mouseup", "keyup"]) document.addEventListener(ev, menuSync, true);

// ───────── 項目が選ばれたとき ─────────

async function goShelf() {
  if (await showView("shelf")) loadShelf();
}
async function goBook() {
  if (await showView("book")) renderGrid();
}

const MENU_ACTIONS = {
  settings: openSettings,
  view_shelf: goShelf,
  view_ocr: () => showView("ocr"),
  open_book: () => openFolder(null),
  open_folder: async () => {
    if (await showView("ocr")) $("btn-pick").click();
  },
  open_pdf: async () => {
    if (await showView("ocr")) $("btn-pick-pdf").click();
  },
  install_engine: async () => {
    if (await showView("ocr")) installEngine();
  },
  read_ruby: () => currentView === "book" && $("btn-book-ruby").click(),
  export: () => {
    const msg = currentView === "read" ? $("rd-msg") : $("book-msg");
    if (currentView === "edit") {
      // 対照編集からは、保存してからページ一覧で書き出す
      goBook().then(() => window.exportBook($("book-msg")));
    } else window.exportBook(msg);
  },
  reveal: () => currentBook() && invoke("reveal", { path: currentBook().dir }),
  save: () => flushSave(),
  search: () => window.openSearch(),
  trail_next: () => window.trailStep(1),
  trail_prev: () => window.trailStep(-1),
  rules: () => window.openRules(),
  proof: () => window.openProof(),

  indent: () => ED.sel >= 0 && setIndent(ED.sel, !ED.page.lines[ED.sel].indent),
  join: () => ED.page && ED.sel >= 0 && setJoin(ED.sel, !ED.page.lines[ED.sel].joins),
  continues: () => ED.page && setContinues(!ED.page.continues),
  blank_cycle: () => ED.page && ED.sel >= 0 && cycleBlank(),
  ruby_all: insertAllRubies,
  reocr_line: () => reocrLine(),
  flag_line: () => ED.page && ED.sel >= 0 && setFlag(ED.sel, ED.page.lines[ED.sel].flag != null ? null : ""),
  line_up: () => moveSel(-1),
  line_down: () => moveSel(1),
  reocr_page: () => reocrPage(),
  frame_mode: () => ED.page && frameMode(!FR.on || FR.ignore),
  frame_ignore: () => ED.page && frameMode(!FR.ignore, true),
  picture: () => ED.page && setPicture(!ED.page.picture),
  frame_split: () => frameStartSplit(),
  frame_merge: () => frameMerge(),
  frame_delete: () => frameDelete(),
  frame_undo: () => frameUndo(),
  status: toggleStatus,

  view_tate: () => setEdView(ED.view === "tate" ? "img" : "tate"),
  wide: toggleWide,
  annot_bar: () => setAnnotBar(!ED.annotBar),
  legend: () => setLegend(!ED.legend),
  hide_frames: () => setHideFrames(!ED.hideFrames),
  zoom_in: () => (currentView === "read" ? setReadSize(RD.size + 2) : currentView === "edit" ? edZoom(1.25) : uiZoom(1.1)),
  zoom_out: () => (currentView === "read" ? setReadSize(RD.size - 2) : currentView === "edit" ? edZoom(0.8) : uiZoom(1 / 1.1)),
  zoom_page: () => (currentView === "read" ? setReadSize(18) : currentView === "edit" ? edZoom(0) : uiZoom(0)),
  zoom_width: () => setZoomMode("width"),
  read: () => currentBook() && window.openReader(currentView === "edit" ? ED.idx : null),
  reload: async () => {
    if (currentView === "read") renderReader(null);
    else if (currentView === "book" && currentBook()) openBook(currentBook().dir);
    else if (currentView === "shelf") loadShelf();
  },

  prev: () => gotoPage(ED.idx - 1),
  next: () => gotoPage(ED.idx + 1),
  done_next: doneAndNext,
  next_todo: () => {
    if (currentView === "edit") {
      const k = nextTodo(ED.idx);
      if (k >= 0) gotoPage(k);
    } else if (currentView === "book") {
      const k = nextTodo(-1);
      if (k >= 0) window.openEditor(k);
    }
  },
  back: () => {
    if (currentView === "edit") backToList();
    else if (currentView === "read") goBook();
    else if (currentView === "book") goShelf();
  },
};

function runMenu(id) {
  if (id.startsWith("shelf_")) {
    window.shelfAction(id);
  } else if (id.startsWith("page_")) {
    window.pageAction(id);
  } else if (id.startsWith("role:")) {
    if (currentView === "edit" && ED.sel >= 0) setRole(ED.sel, id.slice(5));
  } else if (id.startsWith("blank:")) {
    if (currentView === "edit" && ED.sel >= 0) setBlank(ED.sel, Number(id.slice(6)));
  } else if (id.startsWith("frame_mark:")) {
    if (currentView === "edit") frameFromMark(Number(id.slice(11)));
  } else if (id.startsWith("annot:")) {
    // annot:種類（:字数）。種類には「.open」「.close」（範囲の始まり・終わりだけ）が付くことがある
    const [, kind, n] = id.split(":");
    if (currentView === "edit") applyAnnot(kind, n);
  } else if (MENU_ACTIONS[id]) {
    MENU_ACTIONS[id]();
  }
}

listen("menu", (ev) => {
  let id = String(ev.payload);
  if (id.startsWith("ctx.")) id = id.slice(4);
  // チェックの付く項目は、押した時点でメニュー側のチェックが反転するので、送った状態を忘れて送り直す
  delete MENU.sent[id];
  try {
    runMenu(id);
  } finally {
    setTimeout(menuSync, 50);
  }
});

menuSync();
