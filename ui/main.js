const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
// メニューの状態を画面に合わせる（menu.js が読み込まれると本物に置き換わる）
var menuSync = function () {};

// ───────── OS ごとの言葉（Mac はそのまま。Windows・Linux はキーの書き方とフォルダを見るアプリの名前を変える） ─────────
const IS_MAC = /Macintosh|Mac OS X/.test(navigator.userAgent);
const IS_WINDOWS = navigator.userAgent.includes("Windows");
/** フォルダを見るアプリで表示する、の言葉 */
const REVEAL_LABEL = IS_MAC ? "Finderで表示" : IS_WINDOWS ? "エクスプローラーで表示" : "ファイルマネージャーで表示";
/** ゴミ箱の名前（Windows は「ごみ箱」） */
const TRASH_NAME = IS_WINDOWS ? "ごみ箱" : "ゴミ箱";
/** パソコン版の名前（食い違いの説明など） */
const DESKTOP_NAME = IS_MAC ? "Mac" : "パソコン";
/** キーの書き方を OS に合わせる：Mac は「⇧⌘K」のまま、Windows・Linux は「Ctrl+Shift+K」 */
function keyLabel(s) {
  if (IS_MAC) return s;
  const keyName = { "↵": "Enter", "⌫": "Backspace", "⌦": "Delete" };
  return s
    .replace(/([⌃⌥⇧⌘]+)([↵⌫⌦]|[^\s（）、・：，。])?/g, (m, mods, k) => {
      const parts = [];
      if (/[⌃⌘]/.test(mods)) parts.push("Ctrl");
      if (mods.includes("⌥")) parts.push("Alt");
      if (mods.includes("⇧")) parts.push("Shift");
      if (k) parts.push(keyName[k] || k);
      // 「⌥クリック」のように後ろが言葉なら「Alt＋クリック」
      return k && k.length === 1 && /[ぁ-んァ-ヶ一-龠]/.test(k) ? parts.slice(0, -1).join("+") + "+" + k : parts.join("+");
    })
    .replace(/[↵⌫⌦]/g, (k) => keyName[k]);
}
/** 画面の中の title と文字の ⌘ などを、OS に合わせて書き直す（起動のとき一度） */
function localizeKeys(root) {
  if (IS_MAC) return;
  const re = /[⌃⌥⇧⌘↵⌫⌦]/;
  for (const e of root.querySelectorAll("[title]")) if (re.test(e.title)) e.title = keyLabel(e.title);
  const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = w.nextNode(); n; n = w.nextNode()) if (re.test(n.nodeValue)) n.nodeValue = keyLabel(n.nodeValue);
}
localizeKeys(document.body);

// ───────── 画面の切り替え（本棚・ページ一覧・対照編集・通し読み・一括OCR） ─────────
const VIEWS = ["shelf", "book", "edit", "read", "ocr"];
let currentView = null;
// 画面を離れる前に呼ばれる処理（対照編集の保存など）。false を返すと移らない
const viewLeaveHooks = {};
async function showView(name) {
  if (currentView && currentView !== name && viewLeaveHooks[currentView]) {
    if ((await viewLeaveHooks[currentView]()) === false) return false;
  }
  currentView = name;
  for (const v of VIEWS) $("view-" + v).hidden = v !== name;
  $("nav-shelf").classList.toggle("on", name !== "ocr");
  $("nav-ocr").classList.toggle("on", name === "ocr");
  document.body.classList.toggle("editing", name === "edit" || name === "read");
  menuSync();
  return true;
}
$("nav-ocr").onclick = () => showView("ocr");
// 本棚ボタン（shelf.js が上書きして、本棚を読み直す）
$("nav-shelf").onclick = () => showView("shelf");

/** 本の画像のURL（kind は "full" か "thumb"） */
function imageUrl(path, kind = "full") {
  const base = navigator.userAgent.includes("Windows") ? "http://tbimg.localhost/" : "tbimg://localhost/";
  return base + kind + "/" + encodeURIComponent(path);
}
// ───────── 本棚・ページ一覧・一括OCRの拡大縮小（⌘＋／⌘−／⌘0。対照編集と通し読みはそれぞれの大きさ） ─────────
let UIZ = 1;
try {
  const z = Number(localStorage.getItem("tb-ui-zoom"));
  if (z >= 0.6 && z <= 2.5) UIZ = z;
} catch (_) {}
function applyUiZoom() {
  for (const id of ["view-shelf", "view-book", "view-ocr"]) $(id).style.zoom = UIZ;
}
/** f=0 で標準に戻す */
function uiZoom(f) {
  UIZ = f === 0 ? 1 : Math.min(2.5, Math.max(0.6, Math.round(UIZ * f * 100) / 100));
  try {
    localStorage.setItem("tb-ui-zoom", String(UIZ));
  } catch (_) {}
  applyUiZoom();
}
applyUiZoom();

let source = null;
let engineOk = false;
let running = false;
let pdfRunning = false; // PDF のページを画像にしている間

function fmtTime(sec) {
  sec = Math.max(0, Math.round(sec));
  const m = Math.floor(sec / 60), s = sec % 60;
  return m > 0 ? `${m}分${s}秒` : `${s}秒`;
}

function updateButtons() {
  if (typeof renderGrid === "function" && currentView === "book") {
    $("btn-book-ocr").hidden = running || !(currentBook()?.pages || []).some((p) => !p.ready);
    $("btn-book-cancel").hidden = !(running && bookOcr);
  }
  $("btn-start").disabled = !(source && engineOk) || running || pdfRunning;
  $("btn-pick").disabled = running || pdfRunning;
  $("btn-pick-pdf").disabled = running || pdfRunning;
  $("btn-cancel").hidden = !running;
  $("btn-engine").disabled = running || engineInstalling;
  // エンジンがないときは「OCRエンジンを入れる…」を目立たせる
  $("btn-engine").classList.toggle("ghost", engineOk);
  menuSync();
}

async function checkEngine() {
  const el = $("engine-status");
  el.className = "";
  el.textContent = "OCRエンジンを確認中…";
  const st = await invoke("check_engine");
  engineOk = st.ok;
  el.className = st.ok ? "ok" : "ng";
  el.textContent = st.message;
  updateButtons();
  checkUpdate(); // 通信を待たせない
}

/** NDLOCR-Lite の新しい公開版が出ていれば知らせ、今の版が最新なら「最新です」と出す（src-tauri の update.rs） */
let engineUpdate = null;
async function checkUpdate() {
  engineUpdate = await invoke("check_update").catch(() => null);
  const newer = !!engineUpdate && engineUpdate.newer;
  $("engine-latest").hidden = !engineOk || !engineUpdate || newer;
  $("engine-update").hidden = !newer;
  if (newer) $("eu-text").textContent = `NDLOCR-Lite ${engineUpdate.latest} が出ています（今は ${engineUpdate.current}）`;
}
$("eu-open").onclick = () => invoke("open_update_page");
$("eu-hide").onclick = async () => {
  await invoke("hide_update", { version: engineUpdate.latest });
  $("engine-update").hidden = true;
};

$("btn-pick").onclick = async () => {
  const p = await invoke("pick_folder", { title: "自炊画像のフォルダを選ぶ" });
  if (!p) return;
  await setSource(p);
};

// PDF から本を作る：ページを画像にして PDF と同じ場所の「PDF の名前」のフォルダに書き出し、そのフォルダを選ぶ
$("btn-pick-pdf").onclick = async () => {
  const p = await invoke("pick_pdf");
  if (!p) return;
  pdfRunning = true;
  updateButtons();
  $("source-path").textContent = p;
  $("source-info").textContent = "PDF のページを画像にしています…";
  const un = await listen("pdf-progress", (ev) => {
    $("source-info").textContent = `PDF のページを画像にしています… ${ev.payload.done}／${ev.payload.total}`;
  });
  try {
    const dir = await invoke("pdf_to_images", { path: p });
    await setSource(dir);
    $("source-info").textContent = "PDF のページの画像を、次のフォルダに置きました：" + dir + "\n" + $("source-info").textContent;
  } catch (e) {
    $("source-info").textContent = String(e);
    source = null;
  } finally {
    un();
    pdfRunning = false;
    updateButtons();
  }
};

/** 対象フォルダ（画像フォルダ）を選んだ状態にする */
async function setSource(p) {
  source = p;
  $("source-path").textContent = p;
  try {
    const info = await invoke("inspect_folder", { path: p });
    $("source-info").textContent = info.images
      ? `画像 ${info.images} 枚（${info.first} 〜 ${info.last}）`
      : "画像が見つかりません";
    if (!info.images) source = null;
    if (info.images) {
      $("source-info").textContent += info.book
        ? "\nこのフォルダの中に処理データ（_tomBinder）があります。OCRすると続きから処理します"
        : "\n処理データは、このフォルダの中の _tomBinder に作ります";
    }
  } catch (e) {
    $("source-info").textContent = String(e);
    source = null;
  }
  $("result").hidden = true;
  updateButtons();
}

$("btn-start").onclick = async () => {
  $("log").textContent = "";
  $("result").hidden = true;
  $("bar").style.width = "0";
  $("progress-text").textContent = "準備中…";
  try {
    await invoke("start_ocr", { source });
    running = true;
  } catch (e) {
    $("progress-text").textContent = "";
    showResult(false, String(e));
  }
  updateButtons();
};

$("btn-cancel").onclick = () => {
  invoke("cancel_ocr");
  $("progress-text").textContent = "中断しています…";
};

let firstOcrAt = null; // 速度計算用：OCRで最初の1枚が終わった時点
listen("ocr-progress", (ev) => {
  const p = ev.payload;
  const pct = p.total ? (p.done / p.total) * 100 : 0;
  $("bar").style.width = pct + "%";
  if (p.phase === "copy") {
    $("progress-text").textContent = `画像をコピー中 ${p.done}／${p.total}`;
    return;
  }
  if (p.phase === "reread") {
    $("progress-text").textContent = `字が少ない行を読み直し中 ${p.done}／${p.total} ページ　経過 ${fmtTime(p.elapsed)}`;
    return;
  }
  if (p.phase === "ruby") {
    $("progress-text").textContent = `ルビを読み取り中 ${p.done}／${p.total} ページ　経過 ${fmtTime(p.elapsed)}`;
    return;
  }
  let text = `OCR ${p.done}／${p.total} ページ`;
  if (p.page) {
    if (!firstOcrAt) firstOcrAt = { t: p.elapsed, done: p.done };
    const n = p.done - firstOcrAt.done;
    if (n > 0) {
      const per = (p.elapsed - firstOcrAt.t) / n;
      text += `　1枚 約${per.toFixed(1)}秒・残り約${fmtTime(per * (p.total - p.done))}`;
    }
  } else {
    firstOcrAt = null;
    text += "　（モデル読み込み中）";
  }
  $("progress-text").textContent = text + `　経過 ${fmtTime(p.elapsed)}`;
});

listen("ocr-log", (ev) => {
  const log = $("log");
  log.textContent += ev.payload + "\n";
  if (log.textContent.length > 20000) log.textContent = log.textContent.slice(-15000);
  log.scrollTop = log.scrollHeight;
});

listen("ocr-done", (ev) => {
  const d = ev.payload;
  running = false;
  firstOcrAt = null;
  updateButtons();
  $("progress-text").textContent = "";
  let msg = d.message;
  if (d.failed && d.failed.length) msg += `\n変換できなかったページ：\n` + d.failed.join("\n");
  showResult(d.ok, msg, d.book_dir);
});

function showResult(ok, msg, dir) {
  const el = $("result");
  el.hidden = false;
  el.className = "result" + (ok ? "" : " ng");
  el.textContent = msg;
  if (dir) {
    el.append("\n保存先：");
    const a = document.createElement("a");
    a.textContent = dir;
    a.onclick = () => invoke("reveal", { path: dir });
    el.append(a);
    el.append("\n");
    const b = document.createElement("button");
    b.textContent = "この本を開く";
    b.className = "small";
    b.onclick = () => window.openBook(dir);
    el.append(b);
  }
}

// ───────── OCRエンジンの導入（段階6） ─────────
let engineInstalling = false;
async function installEngine() {
  if (running || engineInstalling) return;
  engineInstalling = true;
  updateButtons();
  const pr = $("engine-progress");
  pr.className = "note inline";
  pr.textContent = "エンジンパック（zip）を選んでください…";
  try {
    const r = await invoke("install_engine", { zip: null });
    pr.textContent = r ? r.message : "";
  } catch (e) {
    pr.textContent = String(e);
    pr.classList.add("ng");
  }
  engineInstalling = false;
  await checkEngine();
}
$("btn-engine").onclick = installEngine;
listen("engine-progress", (ev) => {
  if (engineInstalling) $("engine-progress").textContent = ev.payload;
});

// ───────── 開く（段階7） ─────────

/** フォルダを開く（段階7。path がなければ選ぶ画面）。自炊画像のフォルダなら、中に処理データ（_tomBinder）が
 *  あればその本を、なければ一括OCRの画面で選んだ状態にする。本のフォルダならその本を開く */
async function openFolder(path) {
  let v;
  try {
    v = await invoke("open_folder", { path });
  } catch (e) {
    await showView("shelf");
    shelfMessage(String(e));
    return;
  }
  if (!v) return;
  await openTarget(v);
}

/** 開いたフォルダ（FolderView）に応じて、ページ一覧か一括OCRの画面へ */
async function openTarget(v) {
  if (v.book_exists) {
    if (v.source_exists && !running) {
      source = v.source_dir; // 一括OCRの続きもできるように
      $("source-path").textContent = v.source_dir;
    }
    await window.openBook(v.book_dir);
  } else if (v.source_exists) {
    if (!(await showView("ocr"))) return;
    if (!running) await setSource(v.source_dir);
  } else {
    await showView("shelf");
    shelfMessage(`「${v.title}」のフォルダが見つかりません。\n対象フォルダ：${v.source_dir}\n処理データフォルダ：${v.book_dir}`);
  }
}

function showMsg(msgEl, text, path) {
  msgEl.hidden = false;
  const line = document.createElement("div");
  line.append(text);
  if (path) {
    const a = document.createElement("a");
    a.className = "link";
    a.textContent = path;
    a.title = REVEAL_LABEL;
    a.onclick = () => invoke("reveal", { path });
    line.append(a);
  }
  if (msgEl.id === "result") msgEl.append(line);
  else msgEl.replaceChildren(line);
}

function shelfMessage(msg) {
  showMsg($("shelf-msg"), msg);
}

// 設定
async function openSettings() {
  const s = await invoke("get_settings");
  $("set-python").value = s.python;
  $("set-src").value = s.ndlocr_src;
  $("set-library").value = s.library_dir;
  $("set-update").checked = s.update_check;
  $("dlg-settings").showModal();
}
$("btn-settings").onclick = openSettings;
$("btn-pick-library").onclick = async () => {
  const p = await invoke("pick_folder", { title: "本の保存先を選ぶ" });
  if (p) $("set-library").value = p;
};
$("dlg-settings").addEventListener("close", async () => {
  if ($("dlg-settings").returnValue !== "save") return;
  await invoke("save_settings", {
    value: {
      python: $("set-python").value.trim(),
      ndlocr_src: $("set-src").value.trim(),
      library_dir: $("set-library").value.trim(),
      update_check: $("set-update").checked,
    },
  });
  checkEngine();
  if (currentView === "shelf") window.loadShelf();
});

checkEngine();

// ⌘＋（JISキーボードの ⌘; も）。⌘= はメニューの「拡大」
document.addEventListener("keydown", (e) => {
  if (!(e.metaKey || e.ctrlKey) || e.isComposing) return;
  if ((e.key === "+" || e.key === ";") && (currentView === "shelf" || currentView === "book" || currentView === "ocr")) {
    e.preventDefault();
    uiZoom(1.1);
  } else if ((e.key === "+" || e.key === ";") && currentView === "read") {
    e.preventDefault();
    setReadSize(RD.size + 2);
  }
});
