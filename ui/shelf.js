// 本棚（本の一覧）とページ一覧（仕様書5.1）
// main.js の $ / invoke / showView、common.js の el / imageUrl を使う

let book = null; // 開いている本（open_book の結果）
let bookFilter = "all";

// サムネイルは見えそうになってから読み込む（WebKit の loading="lazy" はスクロールする枠の中で効かないことがある）
const thumbObserver = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      const img = e.target;
      img.src = img.dataset.src;
      thumbObserver.unobserve(img);
    }
  },
  { root: $("view-book"), rootMargin: "800px 0px" }
);

// ───────── 本棚 ─────────

async function loadShelf() {
  const lib = await invoke("list_books");
  $("shelf-dir").textContent = lib.dir;
  const list = $("shelf-list");
  list.replaceChildren();
  $("shelf-empty").hidden = lib.books.length > 0;
  for (const b of lib.books) {
    const card = el("button", "book-card");
    const cover = el("div", "cover");
    if (b.cover) {
      const img = el("img");
      img.src = imageUrl(b.cover, "thumb");
      cover.append(img);
    }
    const info = el("div", "info");
    info.append(el("div", "title", b.title));
    const pct = b.pages ? Math.round((b.checked / b.pages) * 100) : 0;
    info.append(el("div", "note inline", `${b.pages}ページ・確認済み ${b.checked}（${pct}%）`));
    const bar = el("div", "progress thin");
    const fill = el("div");
    fill.style.width = pct + "%";
    bar.append(fill);
    info.append(bar);
    if (!b.ocr_finished) info.append(el("span", "tag warn", b.pages ? "OCR未完了" : "処理データなし"));
    const where = b.inplace
      ? "対象フォルダ：" + b.source_dir
      : "処理データ：" + b.dir + (b.source_exists ? "（右クリックで対象フォルダの中へ移せます）" : "");
    info.append(el("div", "path where", where));
    card.append(cover, info);
    card.onclick = () => openShelfBook(b);
    card.oncontextmenu = (e) => shelfContextMenu(b, e);
    list.append(card);
  }
}

/** 本棚の本を開く（一括OCRの続きもできるよう、フォルダとして開く） */
function openShelfBook(b) {
  return openFolder(b.dir);
}

// 本棚の右クリック：開く・Finderで表示・対象フォルダへ移す・本棚から外す・削除
let shelfCtx = null;
function shelfContextMenu(b, e) {
  e.preventDefault();
  shelfCtx = b;
  const items = [
    { id: "shelf_open", label: "開く" },
    { id: "shelf_reveal", label: "処理データフォルダを" + REVEAL_LABEL },
  ];
  if (!b.inplace) items.push({ id: "shelf_move", label: "対象フォルダの中へ移す…", enabled: b.source_exists && b.pages > 0 });
  items.push({ id: "shelf_meta", label: "書名・著者を直す…", enabled: b.pages > 0 });
  items.push({ sep: true });
  if (b.inplace) items.push({ id: "shelf_unlist", label: "本棚から外す（ファイルは残す）" });
  items.push({ id: "shelf_delete", label: `削除…（処理データを${TRASH_NAME}へ）` });
  invoke("popup_menu", { items }).catch(() => {});
}
window.shelfAction = async (id) => {
  const b = shelfCtx;
  if (!b) return;
  if (id === "shelf_open") return openShelfBook(b);
  if (id === "shelf_meta") return openMetaDialog(b);
  if (id === "shelf_move") {
    try {
      const to = await invoke("move_into_source", { dir: b.dir });
      if (to) showMsg($("shelf-msg"), `「${b.title}」の処理データを移しました：`, to);
    } catch (e) {
      showMsg($("shelf-msg"), String(e));
    }
    if (book && book.dir === b.dir) book = null;
    return loadShelf();
  }
  if (id === "shelf_reveal") return invoke("reveal", { path: b.dir });
  if (id === "shelf_unlist") {
    await invoke("unlist_book", { dir: b.dir });
    return loadShelf();
  }
  if (id === "shelf_delete") {
    try {
      const done = await invoke("delete_book", { dir: b.dir });
      if (done) showMsg($("shelf-msg"), `「${b.title}」を${TRASH_NAME}に入れました`);
    } catch (e) {
      showMsg($("shelf-msg"), String(e));
    }
    if (book && book.dir === b.dir) book = null;
    return loadShelf();
  }
};
window.loadShelf = loadShelf;
$("btn-shelf-reload").onclick = loadShelf;
$("btn-shelf-open").onclick = () => openFolder(null);

// 本棚ボタン：どの画面からでも一度で本棚へ（2026-11-27。それまでは対照編集・通し読みからはページ一覧へ戻っていた）。
// ページ一覧へ戻るのは、対照編集・通し読みの「戻る」や Esc
$("nav-shelf").onclick = async () => {
  if (await showView("shelf")) loadShelf();
};

// ───────── ページ一覧 ─────────

async function openBook(dir) {
  try {
    book = await invoke("open_book", { dir });
  } catch (e) {
    alertBox(String(e));
    return;
  }
  bookFilter = "all";
  $("book-msg").hidden = true;
  for (const b of $("book-filter").children) b.classList.toggle("on", b.dataset.f === "all");
  if (await showView("book")) {
    renderGrid();
    $("view-book").scrollTop = 0;
  }
}
window.openBook = openBook;

function alertBox(msg) {
  // window.alert は WebView によっては出ないので、本棚の下に表示する
  const n = $("shelf-empty");
  n.hidden = false;
  n.textContent = msg;
}

function statusClass(s) {
  return s === "確認済み" ? "done" : s === "未確認" ? "todo" : "none";
}

function renderGrid() {
  if (!book) return;
  $("book-title").textContent = book.title;
  const done = book.pages.filter((p) => p.status === "確認済み").length;
  const nConf = book.pages.filter((p) => p.conflicts).length;
  const nFlag = book.pages.filter((p) => p.flags || p.reocr != null).length;
  $("book-count").textContent =
    `${book.pages.length}ページ・確認済み ${done}・未確認 ${book.pages.length - done}` +
    (nConf ? `・食い違い ${nConf}` : "") +
    (nFlag ? `・印 ${nFlag}` : "");
  // 読み直しの印（2026-11-14）
  const todoLines = book.pages.reduce((n, p) => n + (p.flags_todo || 0), 0);
  $("btn-book-reread").hidden = !todoLines || rereadRunning;
  $("btn-book-reread").textContent = `印の行を読み直す（${todoLines}行）`;
  const reocrIds = book.pages.filter((p) => p.reocr != null).map((p) => p.id);
  $("btn-book-reocr").hidden = !reocrIds.length || running;
  $("btn-book-reocr").textContent = `印のページをOCRし直す（${reocrIds.length}）`;
  const unread = book.pages.filter((p) => p.ready && !p.ruby_read).length;
  $("btn-book-ruby").hidden = unread === 0 || rubyRunning;
  const notReady = book.pages.filter((p) => !p.ready).length;
  $("btn-book-ocr").hidden = notReady === 0 || running;
  $("btn-book-ocr").textContent = `未OCRのページをOCR（${notReady}）`;
  $("btn-book-cancel").hidden = !(running && bookOcr);
  $("btn-book-ruby").textContent = `ルビを読む（${unread}ページ）`;
  const grid = $("book-grid");
  thumbObserver.disconnect();
  grid.replaceChildren();
  book.pages.forEach((p, i) => {
    if (bookFilter === "flag" ? !(p.flags || p.reocr != null) : bookFilter !== "all" && p.status !== bookFilter) return;
    const card = el("div", "page-card " + statusClass(p.status) + (p.conflicts ? " conflict" : ""));
    card.dataset.i = i;
    card.tabIndex = 0;
    card.setAttribute("role", "button");
    const th = el("div", "thumb");
    const img = el("img");
    img.alt = "";
    img.dataset.src = imageUrl(p.image, "thumb");
    thumbObserver.observe(img);
    th.append(img, el("span", "badge " + (p.picture ? "pic" : statusClass(p.status)), p.picture ? "画像" : p.status === "確認済み" ? "✓ 確認済み" : p.status));
    // 両方で直したページ（Syncthing の食い違い。段階8の③）：押すと残すほうを選ぶ
    if (p.conflicts) {
      const cb = el("span", "badge conflict", "食い違い");
      cb.title = `${DESKTOP_NAME} と Android の両方で直されたページです。押すと残すほうを選べます`;
      th.append(cb);
    }
    if (p.reocr != null) {
      const rb = el("span", "badge reocr", "OCRし直す");
      rb.title = "「OCRし直す」の印" + (p.reocr ? "：" + p.reocr : "");
      th.append(rb);
    }
    const cap = el("div", "cap");
    cap.append(el("b", null, String(i + 1)), el("span", "path", p.original));
    const meta = el("div", "meta");
    if (p.picture) meta.append(el("span", null, "文字を使わない"));
    else if (p.ready) {
      meta.append(el("span", null, `${p.lines}行`));
      if (p.low) meta.append(el("span", "m-low", `低${p.low}`));
      if (p.ruby) meta.append(el("span", "m-ruby", `ルビ${p.ruby}`));
      if (p.continues) meta.append(el("span", "m-cont", "続く"));
      if (p.flags) {
        const f = el("span", "m-flag", `印${p.flags}`);
        f.title = p.flags_todo ? `「読み直す」の印 ${p.flags}行（まだ読み直していない行 ${p.flags_todo}）` : `「読み直す」の印 ${p.flags}行（読み直し済み。候補を選ぶ）`;
        meta.append(f);
      }
    }
    card.append(th, cap, meta);
    card.onclick = () => (p.conflicts ? openConflict(i) : window.openEditor(i));
    card.oncontextmenu = (e) => {
      e.preventDefault();
      pageCtx = i;
      invoke("popup_menu", {
        items: [
          { id: "page_open", label: "開く" },
          ...(p.conflicts ? [{ id: "page_conflict", label: "食い違いを選ぶ…" }] : []),
          { sep: true },
          { id: "page_picture", label: "このページは画像（文字を使わない）", checked: p.picture, enabled: p.ready && !p.conflicts },
          { sep: true },
          { id: "page_reocr", label: p.ready ? "このページをOCRし直す…" : "このページをOCR", enabled: !running },
        ],
      }).catch(() => {});
    };
    card.onkeydown = (e) => e.key === "Enter" && window.openEditor(i);
    grid.append(card);
  });
}
window.renderGrid = renderGrid;

// ───────── 食い違ったページの選択（段階8の③。並べ方は conflict.js） ─────────

async function openConflict(i) {
  const p = book.pages[i];
  let v;
  try {
    v = await invoke("conflict_view", { dir: book.dir, id: p.id });
  } catch (e) {
    // もう選ばれていた（Android で選んで同期された）など
    book = await invoke("open_book", { dir: book.dir });
    renderGrid();
    $("book-msg").hidden = false;
    $("book-msg").textContent = String(e);
    return;
  }
  const dlg = $("dlg-conflict");
  $("cf-title").textContent = `${i + 1}ページの食い違い（${p.original}）`;
  $("cf-body").replaceChildren(
    CF.render(v, {
      onKeep: async (file, k) => {
        try {
          const s = await invoke("resolve_conflict", { dir: book.dir, id: p.id, keep: file });
          window.updatePageSummary(s);
          dlg.close();
          renderGrid();
          $("book-msg").hidden = false;
          $("book-msg").textContent = `${i + 1}ページは ${"ABCDEFGH"[k]} を残しました（もう一方は _tomBinder/discarded に移しました）`;
        } catch (e) {
          await invoke("confirm", { title: "残せませんでした", message: String(e), ok: "OK" }).catch(() => {});
        }
      },
      onLater: () => {
        dlg.close();
        window.openEditor(i);
      },
    })
  );
  dlg.showModal();
  $("cf-body").scrollTop = 0;
}
$("cf-close").onclick = () => $("dlg-conflict").close();

/** 保存後などに1ページ分の要約を差し替える */
window.updatePageSummary = (summary) => {
  if (!book) return;
  const i = book.pages.findIndex((p) => p.id === summary.id);
  if (i >= 0) book.pages[i] = summary;
};
window.currentBook = () => book;

for (const b of $("book-filter").children) {
  b.onclick = () => {
    bookFilter = b.dataset.f;
    for (const x of $("book-filter").children) x.classList.toggle("on", x === b);
    renderGrid();
  };
}
$("btn-book-back").onclick = async () => {
  if (await showView("shelf")) loadShelf();
};
// ルビを読む（まだ読んでいないページだけ）
let rubyRunning = false;
$("btn-book-ruby").onclick = async () => {
  if (!book) return;
  const ids = book.pages.filter((p) => p.ready && !p.ruby_read).map((p) => p.id);
  rubyRunning = true;
  menuSync();
  $("btn-book-ruby").hidden = true;
  const msg = $("book-msg");
  msg.hidden = false;
  msg.textContent = "ルビを読み取っています…";
  try {
    const r = await invoke("read_ruby", { dir: book.dir, ids });
    msg.textContent = r.message + "。かなのルビは本文に入れてあります（読み違いがあるので対照編集で確かめてください）";
  } catch (e) {
    msg.textContent = String(e);
  }
  rubyRunning = false;
  const dir = book.dir;
  book = await invoke("open_book", { dir });
  renderGrid();
  menuSync();
};
listen("ruby-progress", (ev) => {
  if (!rubyRunning) return;
  const [done, total] = ev.payload;
  $("book-msg").textContent = `ルビを読み取っています… ${done}／${total} ページ`;
});

$("btn-book-read").onclick = () => book && window.openReader();

// ───────── ページの OCR をやり直す（段階6） ─────────
let pageCtx = -1;
let bookOcr = false; // ページ一覧から OCR を始めたか

/** ids のページを OCR し直す。OCR済みのページがあれば、修正が消えることを確かめる */
async function ocrPages(ids) {
  if (!book || running) return;
  const done = book.pages.filter((p) => ids.includes(p.id) && p.ready);
  if (done.length) {
    const ok = await invoke("confirm", {
      title: "OCRし直す",
      message:
        `${done.length === 1 ? (book.pages.indexOf(done[0]) + 1) + "ページ" : done.length + "ページ"}をOCRし直します。\n` +
        "そのページで直した文字・役割・確認済みの印などは消えます。",
      ok: "OCRし直す",
    });
    if (!ok) return;
  }
  const msg = $("book-msg");
  msg.hidden = false;
  msg.textContent = "OCRを始めています…";
  try {
    await invoke("ocr_pages", { dir: book.dir, ids });
    running = true;
    bookOcr = true;
    // OCRし直すページはファイルがいったん消えるので、終わるまで「未OCR」として扱う（開いても読みに行かない）
    for (const p of book.pages) if (ids.includes(p.id)) p.ready = false;
    updateButtons();
    renderGrid();
  } catch (e) {
    msg.textContent = String(e);
  }
}
window.pageAction = (id) => {
  if (!book || pageCtx < 0) return;
  if (id === "page_open") return window.openEditor(pageCtx);
  if (id === "page_conflict") return openConflict(pageCtx);
  if (id === "page_reocr") return ocrPages([book.pages[pageCtx].id]);
  if (id === "page_picture") return togglePicture(pageCtx);
};
/** ページ一覧から、画像のページにする・やめる */
async function togglePicture(i) {
  const p = book.pages[i];
  try {
    window.updatePageSummary(await invoke("set_picture", { dir: book.dir, id: p.id, on: !p.picture }));
    renderGrid();
  } catch (e) {
    $("book-msg").hidden = false;
    $("book-msg").textContent = String(e);
  }
}
$("btn-book-ocr").onclick = () => ocrPages([]);

// ───────── 読み直しの印（2026-11-14） ─────────

let rereadRunning = false;
$("btn-book-reocr").onclick = () => book && ocrPages(book.pages.filter((p) => p.reocr != null).map((p) => p.id));
$("btn-book-reread").onclick = async () => {
  if (!book || rereadRunning) return;
  const msg = $("book-msg");
  msg.hidden = false;
  msg.textContent = "印の行を読み直しています…（モデルを読み込んでいます）";
  rereadRunning = true;
  renderGrid();
  const dir = book.dir;
  try {
    const r = await invoke("reread_flagged", { dir });
    let m = r.lines
      ? `${r.pages}ページ・${r.lines}行を読み直しました。候補は行の下に出ます（Android でも選べます）`
      : "読み直す行はありませんでした";
    if (r.errors.length) m += "\n読めなかったページ：" + r.errors.join("、");
    msg.textContent = m;
  } catch (e) {
    msg.textContent = String(e);
  } finally {
    rereadRunning = false;
    if (book && book.dir === dir) {
      book = await invoke("open_book", { dir });
      if (currentView === "book") renderGrid();
    }
  }
};
listen("reread-progress", (ev) => {
  if (!rereadRunning) return;
  const p = ev.payload;
  if (p.done) $("book-msg").textContent = `印の行を読み直しています… ${p.done}／${p.total} ページ`;
});
$("btn-book-cancel").onclick = () => invoke("cancel_ocr");
listen("ocr-progress", (ev) => {
  if (!bookOcr) return;
  const p = ev.payload;
  $("book-msg").hidden = false;
  $("book-msg").textContent =
    p.phase === "ruby"
      ? `ルビを読み取っています… ${p.done}／${p.total} ページ`
      : p.phase === "reread"
        ? `字が少ない行を読み直しています… ${p.done}／${p.total} ページ`
        : `OCR中… ${p.done}／${p.total} ページ`;
});
listen("ocr-done", async (ev) => {
  if (!bookOcr) return;
  bookOcr = false;
  const d = ev.payload;
  let m = d.message;
  if (d.failed && d.failed.length) m += "\n変換できなかったページ：" + d.failed.join("、");
  $("book-msg").hidden = false;
  $("book-msg").textContent = m;
  // ページ一覧・対照編集から始めたOCR（いま開いている本）なので、本の場所の書き方に関わらず読み直す（2026-11-15）
  if (book) {
    book = await invoke("open_book", { dir: book.dir });
    if (currentView === "book") renderGrid();
    else if (currentView === "edit" && typeof reloadCurrentPage === "function") reloadCurrentPage();
  }
});
$("btn-book-export").onclick = () => book && window.exportBook($("book-msg"));

// 起動時は本棚
showView("shelf").then(loadShelf);

// ───────── 書名・著者（書き出しの1行目・2行目） ─────────

let metaTarget = null;
/** 書名・著者の画面を出す（b は本棚の本か、開いている本） */
function openMetaDialog(b) {
  metaTarget = b;
  $("meta-title").value = b.title || "";
  $("meta-author").value = b.author || "";
  $("meta-msg").textContent = "";
  $("dlg-meta").showModal();
  $("meta-title").focus();
}
async function saveMeta() {
  const b = metaTarget;
  if (!b) return;
  const title = $("meta-title").value.trim();
  const author = $("meta-author").value.trim();
  try {
    await invoke("set_book_meta", { dir: b.dir, title, author });
  } catch (e) {
    $("meta-msg").textContent = String(e);
    return;
  }
  $("dlg-meta").close();
  if (book && book.dir === b.dir) {
    book.title = title;
    book.author = author;
    $("book-title").textContent = title;
  }
  if (currentView === "shelf") loadShelf();
}
$("btn-book-meta").onclick = () => book && openMetaDialog(book);
$("meta-cancel").onclick = () => $("dlg-meta").close();
$("meta-save").onclick = saveMeta;
for (const id of ["meta-title", "meta-author"]) {
  $(id).addEventListener("keydown", (e) => {
    // 日本語入力の確定の Enter（WKWebView では keyCode 229）では保存しない
    if (e.key === "Enter" && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      saveMeta();
    }
  });
}
