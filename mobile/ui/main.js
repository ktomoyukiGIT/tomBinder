// tomBinder Android 版（確認・修正用。仕様書11章）
// 画面：許可 → 本棚 → ページ一覧 → 対照編集（画像／エディタのタブ）。フォルダを選ぶ画面は本棚から。
// Android の「戻る」は history で受ける（深い画面へ進むたびに pushState）。

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const IS_ANDROID = /Android/.test(navigator.userAgent);

function esc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

// ───────── 知らせ・下から出るメニュー ─────────

let toastTimer = null;
function toast(msg, ms = 2600) {
  const t = $("toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), ms);
}

/** items: [{label, on?, danger?, disabled?, act}]・[{label, items}]（もう一段のメニュー）か "-"（区切り）。
 *  title は上の小さな見出し */
function sheet(items, title = "") {
  const s = $("sheet");
  s.replaceChildren();
  if (title) {
    const h = document.createElement("div");
    h.className = "sh-title";
    h.textContent = title;
    s.append(h);
  }
  for (const it of items) {
    if (it === "-") {
      s.append(Object.assign(document.createElement("hr")));
      continue;
    }
    const b = document.createElement("button");
    b.textContent = (it.on ? "✓ " : "") + it.label + (it.items ? " ›" : "");
    if (it.danger) b.className = "danger";
    if (it.disabled) b.disabled = true;
    // メニューを押しても入力欄から外れない（注記を入れる先の選択範囲を保つ）
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.onclick = () => {
      if (it.items) return sheet(it.items, it.label);
      closeSheet();
      it.act();
    };
    s.append(b);
  }
  const c = document.createElement("button");
  c.className = "cancel";
  c.textContent = "閉じる";
  c.onclick = closeSheet;
  s.append(c);
  s.hidden = false;
  $("sheet-bg").hidden = false;
}
function closeSheet() {
  $("sheet").hidden = true;
  $("sheet-bg").hidden = true;
}
$("sheet-bg").onclick = closeSheet;

/** 長押し（指を500ms動かさずに置く）。Mac で試すときは右クリックでも */
function onLongPress(el, fn) {
  let timer = null, sx = 0, sy = 0, fired = false;
  el.addEventListener("pointerdown", (e) => {
    fired = false;
    sx = e.clientX;
    sy = e.clientY;
    clearTimeout(timer);
    timer = setTimeout(() => {
      fired = true;
      fn(e);
    }, 500);
  });
  const cancel = () => clearTimeout(timer);
  el.addEventListener("pointermove", (e) => {
    if (Math.abs(e.clientX - sx) > 8 || Math.abs(e.clientY - sy) > 8) cancel();
  });
  el.addEventListener("pointerup", cancel);
  el.addEventListener("pointercancel", cancel);
  el.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    clearTimeout(timer); // 右クリックのあと、指を離したことが届かなくても二度出さない
    if (!fired) fn(e);
  });
  // 長押しのあとの click は捨てる
  el.addEventListener("click", (e) => {
    if (fired) {
      e.stopPropagation();
      e.preventDefault();
      fired = false;
    }
  }, true);
}

// ───────── 画面の切り替え ─────────

const VIEWS = ["perm", "shelf", "folders", "book", "edit", "read", "conflict", "search", "proof"];
let currentView = null;
/** 画面を離れる前の処理（対照編集の保存）。false なら移らない */
const leaveHooks = {};
/** 戻ったときに画面を描き直す処理（画面の名前 → 関数） */
const restoreHooks = {};
/** 本棚から先に進んだ画面の並び（Android の「戻る」で一つずつ戻る） */
const NAV = [];

async function showView(name) {
  if (currentView && currentView !== name && leaveHooks[currentView]) {
    if ((await leaveHooks[currentView]()) === false) return false;
  }
  currentView = name;
  for (const v of VIEWS) $("view-" + v).hidden = v !== name;
  $("back").hidden = name === "shelf" || name === "perm";
  $("bar-right").replaceChildren();
  document.body.dataset.view = name;
  return true;
}

/** 深い画面へ進む（Android の「戻る」で戻れるよう、NAV に積む） */
async function goDeeper(name) {
  if (!(await showView(name))) return false;
  NAV.push(name);
  return true;
}

/** いまの画面を別の画面に置き換える（戻ると、いまの画面の前へ） */
async function goReplace(name) {
  if (!(await showView(name))) return false;
  if (NAV.length) NAV[NAV.length - 1] = name;
  else NAV.push(name);
  return true;
}

/** 一つ前の画面へ（「戻る」ボタン・Android の戻る） */
async function goUp() {
  if (!NAV.length) return true;
  const prev = NAV.length >= 2 ? NAV[NAV.length - 2] : "shelf";
  if (!(await showView(prev))) return false;
  NAV.pop();
  if (prev === "shelf") loadShelf();
  else if (restoreHooks[prev]) await restoreHooks[prev]();
  return true;
}
restoreHooks.book = () => showBook(true);

/** Android の戻る：下から出るメニュー・印のメモの画面・エディタの注記の帯が出ていれば、先にそれを閉じる
 *  （2026-11-18。注記の帯を出しているときに戻ると、ページ一覧に戻ってしまっていた）。閉じたら true */
function closeTransient() {
  if (!$("sheet").hidden) {
    closeSheet();
    return true;
  }
  if (!$("flag-dlg").hidden) {
    $("flag-dlg").hidden = true;
    $("flag-bg").hidden = true;
    return true;
  }
  if (currentView === "edit" && !$("ed-annot").hidden && window.deselectLine) {
    deselectLine();
    return true;
  }
  return false;
}
/** 戻る（Android の戻るボタン・画面の上の「‹」）。WebView の履歴は使わず、NAV で戻る。
 *  （履歴を使うと、帯を閉じるために足した履歴を WebView が「飛ばしてよい履歴」とみなし、戻る先がずれて
 *   アプリが閉じてしまうことがあった。校正→エディタ→戻る、で起きた）
 *  byButton：画面の上の「‹」。注記の帯などは閉じずに戻る */
async function goBack(byButton = false) {
  if (!byButton && closeTransient()) return;
  closeSheet();
  if (!NAV.length) {
    await invoke("exit_app"); // 本棚で戻ると、アプリを閉じる（ふつうの Android の動き）
    return;
  }
  await goUp(); // 保存できなかったら留まる
}
// Tauri の「戻る」ボタンの知らせを受ける（受けている間は、WebView の履歴では戻らない）
if (window.__TAURI__.app && window.__TAURI__.app.onBackButtonPress) window.__TAURI__.app.onBackButtonPress(() => goBack());
$("back").onclick = () => goBack(true);

function setTitle(t) {
  $("title").textContent = t;
}

// ───────── 許可（すべてのファイルへのアクセス） ─────────

let HOME = "/";
async function hasAccess() {
  const st = await invoke("storage_status");
  HOME = st.home;
  // MainActivity.kt が用意する窓口（なければ Rust 側の目安）
  if (window.TBAndroid && typeof window.TBAndroid.hasAllFiles === "function") return !!window.TBAndroid.hasAllFiles();
  return st.ok || !st.android;
}

async function start() {
  if (await hasAccess()) {
    await showView("shelf");
    loadShelf();
  } else {
    await showView("perm");
    setTitle("tomBinder");
  }
}
$("perm-open").onclick = () => {
  if (window.TBAndroid && window.TBAndroid.openAllFilesSettings) window.TBAndroid.openAllFilesSettings();
  else toast("設定＞アプリ＞tomBinder＞権限 から許可してください");
};
$("perm-retry").onclick = start;
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible" && currentView === "perm") start();
});

// ───────── 本棚 ─────────

let SHELF = { books: [], roots: [] };

async function loadShelf() {
  setTitle("本棚");
  const r = document.createElement("button");
  r.className = "icon";
  r.textContent = "↻";
  r.title = "読み直す";
  r.onclick = loadShelf;
  $("bar-right").replaceChildren(r);
  try {
    SHELF = await invoke("list_books");
  } catch (e) {
    toast(String(e));
  }
  renderShelf();
}

function renderShelf() {
  const list = $("shelf-list");
  list.replaceChildren();
  $("shelf-empty").hidden = SHELF.books.length > 0;
  for (const b of SHELF.books) {
    const c = document.createElement("div");
    c.className = "bookcard";
    const pct = b.pages ? Math.round((b.checked / b.pages) * 100) : 0;
    c.innerHTML = `
      <div class="cover">${b.cover ? `<img loading="lazy" alt="">` : ""}</div>
      <div class="info">
        <div class="t">${esc(b.title)}</div>
        <div class="m">${b.pages}ページ・確認済み ${b.checked}${b.ocr_finished ? "" : '・<span class="warn">OCR途中</span>'}</div>
        <div class="bar"><i style="width:${pct}%"></i></div>
        <div class="p">${esc(b.source_dir)}</div>
      </div>`;
    if (b.cover) c.querySelector("img").src = imageUrl(b.cover, "thumb");
    c.onclick = () => openBook(b.dir);
    onLongPress(c, () =>
      sheet(
        [
          { label: "開く", act: () => openBook(b.dir) },
          b.root
            ? { label: "（本を探すフォルダから出ています。外すときは下の一覧から）", act: () => {} }
            : { label: "本棚から外す（ファイルは残す）", danger: true, act: () => removeFolder(b.dir) },
        ],
        b.title
      )
    );
    list.append(c);
  }
  const roots = $("shelf-roots");
  roots.replaceChildren();
  if (SHELF.roots.length) {
    const h = document.createElement("div");
    h.className = "sec";
    h.textContent = "本を探すフォルダ";
    roots.append(h);
    for (const r of SHELF.roots) {
      const d = document.createElement("div");
      d.className = "rootrow";
      d.innerHTML = `<div class="p">${esc(r.path)}</div><div class="m">${r.exists ? r.books + "冊" : '<span class="warn">見つかりません</span>'}</div>`;
      const x = document.createElement("button");
      x.className = "icon";
      x.textContent = "×";
      x.title = "外す";
      x.onclick = () => sheet([{ label: "このフォルダを本棚から外す（ファイルは残す）", danger: true, act: () => removeFolder(r.path) }], r.path);
      d.append(x);
      roots.append(d);
    }
  }
}

async function removeFolder(path) {
  try {
    await invoke("remove_folder", { path });
  } catch (e) {
    toast(String(e));
  }
  loadShelf();
}

$("shelf-add").onclick = () => openFolders(lastFolder || HOME);

// ───────── フォルダを選ぶ ─────────

let lastFolder = null;
try {
  lastFolder = localStorage.getItem("tbm-last-folder");
} catch (_) {}
let FD = null;

async function openFolders(path) {
  if (currentView !== "folders" && !(await goDeeper("folders"))) return;
  setTitle("フォルダを選ぶ");
  try {
    FD = await invoke("list_dir", { path });
  } catch (e) {
    toast(String(e));
    if (path !== HOME) return openFolders(HOME);
    return;
  }
  lastFolder = FD.path;
  try {
    localStorage.setItem("tbm-last-folder", FD.path);
  } catch (_) {}
  $("fd-path").textContent = FD.path;
  const list = $("fd-list");
  list.replaceChildren();
  if (FD.parent && FD.path !== "/") {
    const up = document.createElement("div");
    up.className = "fdrow up";
    up.textContent = "↑ 上のフォルダへ";
    up.onclick = () => openFolders(FD.parent);
    list.append(up);
  }
  for (const d of FD.dirs) {
    const r = document.createElement("div");
    r.className = "fdrow" + (d.book ? " book" : "");
    r.innerHTML = `<span class="ic">${d.book ? "📗" : "📁"}</span><span class="n">${esc(d.name)}</span>${d.book ? '<span class="tag">本</span>' : ""}`;
    r.onclick = () => openFolders(d.path);
    list.append(r);
  }
  if (!FD.dirs.length) {
    const e = document.createElement("div");
    e.className = "pad muted";
    e.textContent = "フォルダはありません。";
    list.append(e);
  }
  const btn = $("fd-choose");
  if (FD.book) {
    btn.textContent = "この本を本棚に載せる";
    btn.disabled = false;
    $("fd-hint").textContent = "";
  } else if (FD.books_inside > 0) {
    btn.textContent = `このフォルダの本（${FD.books_inside}冊）を本棚に出す`;
    btn.disabled = false;
    $("fd-hint").textContent = "あとで同期で増えた本も、本棚に出ます。";
  } else {
    btn.textContent = "このフォルダを選ぶ";
    btn.disabled = true;
    $("fd-hint").textContent = "本（📗）か、本の入ったフォルダまで進んでください。";
  }
}

$("fd-choose").onclick = async () => {
  if (!FD) return;
  try {
    const r = await invoke("add_folder", { path: FD.path });
    toast(r.kind === "book" ? `「${r.title}」を載せました` : `${r.books}冊を本棚に出しました`);
    goBack(true); // 本棚へ
  } catch (e) {
    toast(String(e), 4000);
  }
};

// ───────── ページ一覧 ─────────

let BOOK = null; // open_book の結果
/** 開いている本（common.js・frames_core.js から） */
function currentBook() {
  return BOOK;
}
let FILTER = "all";
try {
  FILTER = localStorage.getItem("tbm-filter") || "all";
} catch (_) {}

async function openBook(dir) {
  try {
    BOOK = await invoke("open_book", { dir });
  } catch (e) {
    toast(String(e), 4000);
    return;
  }
  if (!(await goDeeper("book"))) return;
  showBook(false);
}

/** keepScroll：対照編集から戻ったとき（開いていたページのあたりを見せる） */
function showBook(keepScroll) {
  setTitle(BOOK.title);
  const rd = document.createElement("button");
  rd.className = "barbtn";
  rd.textContent = "通し読み";
  rd.onclick = () => openReader(null);
  const sr = document.createElement("button");
  sr.className = "barbtn";
  sr.textContent = "検索";
  sr.onclick = () => openSearch();
  const pf = document.createElement("button");
  pf.className = "barbtn";
  pf.textContent = "校正";
  pf.onclick = () => openProof();
  $("bar-right").replaceChildren(pf, sr, rd);
  renderGrid();
  if (keepScroll && typeof ED !== "undefined" && ED.idx >= 0) {
    $("bk-grid").querySelector(`[data-i="${ED.idx}"]`)?.scrollIntoView({ block: "center" });
  } else {
    $("view-book").scrollTop = 0;
  }
}

function pageVisible(p) {
  if (FILTER === "todo") return p.ready && p.status !== "確認済み";
  if (FILTER === "done") return p.status === "確認済み";
  if (FILTER === "flag") return hasFlag(p);
  return true;
}

/** 読み直しの印（行の「読み直す」かページの「OCRし直す」）があるか（2026-11-14） */
function hasFlag(p) {
  return !!p.flags || p.reocr != null;
}

let thumbObserver = null;
function renderGrid() {
  const ps = BOOK.pages;
  const todo = ps.filter((p) => p.ready && p.status !== "確認済み").length;
  const done = ps.filter((p) => p.status === "確認済み").length;
  const flagged = ps.filter(hasFlag).length;
  for (const b of document.querySelectorAll("#bk-filter button")) {
    const f = b.dataset.f;
    b.classList.toggle("on", f === FILTER);
    b.textContent = f === "all" ? `すべて ${ps.length}` : f === "todo" ? `未確認 ${todo}` : f === "done" ? `確認済み ${done}` : `印 ${flagged}`;
  }
  // 食い違ったページ（段階8の③）があれば、上に知らせる
  const conf = ps.map((p, i) => (p.conflicts ? i : -1)).filter((i) => i >= 0);
  const cn = $("bk-conflicts");
  cn.hidden = !conf.length;
  if (conf.length) {
    cn.innerHTML = `<b>食い違い ${conf.length}ページ</b>（Mac と両方で直したページ）：` + conf.map((i) => `<button data-i="${i}">${i + 1}</button>`).join("");
    for (const b of cn.querySelectorAll("button")) b.onclick = () => openConflict(Number(b.dataset.i));
  }
  const grid = $("bk-grid");
  grid.replaceChildren();
  thumbObserver?.disconnect();
  // サムネイルは見える位置に来てから読む
  thumbObserver = new IntersectionObserver(
    (ents) => {
      for (const en of ents) {
        if (!en.isIntersecting) continue;
        const img = en.target;
        img.src = img.dataset.src;
        thumbObserver.unobserve(img);
      }
    },
    { root: $("view-book"), rootMargin: "400px" }
  );
  let n = 0;
  ps.forEach((p, i) => {
    if (!pageVisible(p)) return;
    n++;
    const c = document.createElement("div");
    const done = p.status === "確認済み";
    c.className = "pcard" + (done ? " done" : "") + (p.picture ? " pic" : "") + (p.ready ? "" : " noocr") + (p.conflicts ? " conflict" : "");
    c.dataset.i = i;
    c.innerHTML = `
      <div class="th"><img alt=""><span class="st">${p.picture ? "画像" : done ? "✓" : p.ready ? "未確認" : "未OCR"}</span>${p.conflicts ? '<span class="cf-badge">食い違い</span>' : ""}</div>
      <div class="cap">${i + 1}${p.low ? ` <span class="low">低${p.low}</span>` : ""}${p.flags ? ` <span class="flg">印${p.flags}</span>` : ""}</div>`;
    if (p.reocr != null) c.querySelector(".th").insertAdjacentHTML("beforeend", '<span class="ro-badge">OCRし直す</span>');
    const img = c.querySelector("img");
    img.dataset.src = imageUrl(p.image, "thumb");
    thumbObserver.observe(img);
    c.onclick = () => (p.conflicts ? openConflict(i) : openEditor(i));
    onLongPress(c, () => pageSheet(i));
    grid.append(c);
  });
  $("bk-empty").hidden = n > 0;
}

/** ページを長押ししたときのメニュー */
function pageSheet(i) {
  const p = BOOK.pages[i];
  sheet(
    [
      { label: "開く", act: () => (p.conflicts ? openConflict(i) : openEditor(i)) },
      { label: "このページは画像（文字を使わない）", on: p.picture, disabled: !p.ready || p.conflicts > 0, act: () => togglePicture(i) },
    ],
    `${i + 1}ページ`
  );
}
/** ページ一覧から、画像のページにする・やめる */
async function togglePicture(i) {
  const p = BOOK.pages[i];
  try {
    updatePageSummary(await invoke("set_picture", { dir: BOOK.dir, id: p.id, on: !p.picture }));
    renderGrid();
  } catch (e) {
    toast(String(e), 4000);
  }
}

for (const b of document.querySelectorAll("#bk-filter button")) {
  b.onclick = () => {
    FILTER = b.dataset.f;
    try {
      localStorage.setItem("tbm-filter", FILTER);
    } catch (_) {}
    renderGrid();
    $("view-book").scrollTop = 0;
  };
}

/** 保存の結果でページ一覧の情報を更新する */
function updatePageSummary(s) {
  const i = BOOK.pages.findIndex((p) => p.id === s.id);
  if (i >= 0) BOOK.pages[i] = s;
}

// ───────── 食い違ったページの選択（段階8の③。並べ方は conflict.js） ─────────

let CONF = null; // { idx, view }

/** i ページの食い違いを並べて、残すほうを選んでもらう */
async function openConflict(i) {
  const p = BOOK.pages[i];
  let v;
  try {
    v = await invoke("conflict_view", { dir: BOOK.dir, id: p.id });
  } catch (e) {
    // もう選ばれていた（Mac で選んで同期された）など
    toast(String(e), 4000);
    try {
      BOOK = await invoke("open_book", { dir: BOOK.dir });
    } catch (_) {}
    if (currentView === "book") renderGrid();
    return;
  }
  // 対照編集から来たときは、先に保存しておく（leaveHooks）
  if (!(await goDeeper("conflict"))) return;
  CONF = { idx: i, view: v };
  setTitle(`${i + 1}ページの食い違い`);
  const box = $("cf-box");
  box.replaceChildren(
    CF.render(v, {
      onKeep: (file, k) =>
        sheet(
          [
            {
              label: `${"ABCDEFGH"[k]}を残す（もう一方は discarded へ）`,
              act: async () => {
                try {
                  const s = await invoke("resolve_conflict", { dir: BOOK.dir, id: p.id, keep: file });
                  updatePageSummary(s);
                  toast(`${i + 1}ページは ${"ABCDEFGH"[k]} を残しました`);
                  goBack(true); // 来た画面（ページ一覧か対照編集）へ。対照編集は開き直す
                } catch (e) {
                  toast(String(e), 6000);
                }
              },
            },
          ],
          `${i + 1}ページ`
        ),
      onLater: async () => {
        // 対照編集から来たときは戻るだけ（開き直す）
        if (NAV.length >= 2 && NAV[NAV.length - 2] === "edit") goBack(true);
        else if (await goReplace("edit")) await loadPageAt(i);
      },
    })
  );
  $("view-conflict").scrollTop = 0;
}

start();
