// 本全体の検索・置換と本の規則（段階10③、仕様書10章）
// 編集＞検索と置換…（⌘F）で出す。ページ一覧・対照編集・通し読みから。
// main.js の $ / invoke / imageUrl / showView、shelf.js の book・currentBook・renderGrid、
// editor.js の ED・flushSave・loadPageAt・selectLine、reader.js の renderReader を使う

const SR = {
  kind: "text",
  hits: [], // search_book の結果
  query: null, // 検索したときの条件（置き換えはこの条件で）
  checked: new Set(), // チェックの付いた箇所（hits の番号）
  busy: false,
  obs: null, // 切り抜きの画像は見えてから読み込む
  focus: null, // 対照編集から戻ったときに出す箇所
};

function srEsc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

function srSetKind(k) {
  SR.kind = k;
  for (const b of $("sr-kind").children) b.classList.toggle("on", b.dataset.k === k);
  $("sr-text-fields").hidden = k !== "text";
  $("sr-pair-fields").hidden = k !== "pair";
}
for (const b of $("sr-kind").children) b.onclick = () => srSetKind(b.dataset.k);

/** 画面の入力から検索の条件を作る（括弧の対は「開き…閉じ」） */
function srQuery() {
  const v = (id) => $(id).value;
  const q =
    SR.kind === "pair"
      ? { kind: "pair", from: v("sr-po") + "…" + v("sr-pc"), to: v("sr-to-o") + "…" + v("sr-to-c") }
      : { kind: "text", from: v("sr-from"), to: v("sr-to") };
  q.loose = $("sr-loose").checked;
  q.todo_only = $("sr-todo").checked;
  return q;
}

function srMsg(text, cls = "") {
  const m = $("sr-summary");
  m.textContent = text;
  m.className = "note " + cls;
}

window.openSearch = async () => {
  const b = currentBook();
  if (!b) return;
  // 対照編集などで文字を選んでいれば、それを探す文字列に（ダイアログを出す前に読む）
  const ae = document.activeElement;
  let sel = "";
  if (ae && (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA") && ae.selectionEnd > ae.selectionStart) {
    sel = ae.value.slice(ae.selectionStart, ae.selectionEnd);
  } else if (window.getSelection) {
    sel = String(window.getSelection());
  }
  const dlg = $("dlg-search");
  if (!dlg.open) dlg.showModal();
  srRules();
  if (SR.kind === "text" && sel && sel.length < 40 && !sel.includes("\n")) $("sr-from").value = sel;
  (SR.kind === "pair" ? $("sr-po") : $("sr-from")).focus();
};

async function srFind() {
  const b = currentBook();
  if (!b || SR.busy) return;
  const q = srQuery();
  SR.busy = true;
  srMsg("探しています…");
  try {
    // 対照編集で直している途中なら、先に保存する（ファイルを探すため）
    if (currentView === "edit" && !(await flushSave())) {
      srMsg("今のページを保存できなかったので、探せません", "err");
      return;
    }
    SR.hits = await invoke("search_book", { dir: b.dir, query: q });
    SR.query = q;
    SR.checked = new Set(SR.hits.map((_, k) => k));
    srRender();
  } catch (e) {
    SR.hits = [];
    SR.query = null;
    srRender();
    srMsg(String(e), "err");
  } finally {
    SR.busy = false;
    srButtons();
  }
}

function srRender() {
  const list = $("sr-list");
  list.replaceChildren();
  if (SR.obs) SR.obs.disconnect();
  SR.obs = new IntersectionObserver(
    (es) => {
      for (const e of es) {
        if (!e.isIntersecting) continue;
        const d = e.target;
        d.style.backgroundImage = `url("${d.dataset.src}")`;
        SR.obs.unobserve(d);
      }
    },
    { root: list }
  );
  const pages = new Set(SR.hits.map((h) => h.id));
  srMsg(SR.query ? (SR.hits.length ? `${SR.hits.length}か所（${pages.size}ページ）` : "見つかりませんでした") : "");
  SR.hits.forEach((h, k) => list.append(srRow(h, k)));
  if (SR.focus) {
    // 対照編集から戻ったとき：さっきの箇所（置き換えて消えたら、その次の箇所）を出す
    const f = SR.focus;
    SR.focus = null;
    const at = (h) => h.index * 1e6 + h.line * 1e3 + (h.start || 0);
    srHere(list, SR.hits.findIndex((h) => at(h) >= at(f)));
  }
  srButtons();
}

/** 一覧の k 番目の行を真ん中に出して印を付ける（校正の一覧でも使う） */
function srHere(list, k) {
  const row = k == null || k < 0 ? null : list.querySelector(`.sr-row[data-k="${k}"]`);
  if (!row) return;
  row.scrollIntoView({ block: "center" });
  row.classList.add("here");
}

/** 1か所の行：チェック・画像の切り抜き・ページと行・前後の文 */
function srRow(h, k) {
  const row = document.createElement("div");
  row.className = "sr-row";
  const ck = document.createElement("input");
  ck.type = "checkbox";
  ck.checked = SR.checked.has(k);
  ck.onclick = (e) => {
    e.stopPropagation();
    if (ck.checked) SR.checked.add(k);
    else SR.checked.delete(k);
    srButtons();
  };
  row.append(ck, srCrop(h));
  const info = document.createElement("div");
  info.className = "sr-info";
  info.innerHTML =
    `<div class="sr-where">${h.index + 1}ページ・${h.line + 1}行目` +
    (h.status === "確認済み" ? ' <span class="sr-done">✓ 確認済み</span>' : "") +
    `</div><div class="sr-ctx">${srEsc(h.before)}<mark>${srEsc(h.matched)}</mark>${srEsc(h.after)}</div>` +
    `<div class="sr-to">→ ${srEsc(h.replaced)}</div>`;
  row.append(info);
  row.title = "押すと、そのページの対照編集へ";
  row.dataset.k = k;
  row.onclick = () => srOpen(k);
  return row;
}

/** 画像の、当てはまった字のあたりの切り抜き（字の位置は、行の長さを字数で割った見当）。
 *  obs：見えてから画像を読み込む IntersectionObserver（校正の一覧 proof.js からも使う） */
function srCrop(h, obs = SR.obs) {
  const d = document.createElement("div");
  d.className = "sr-crop";
  const [bx, by, bw, bh] = h.box;
  const vertical = bh >= bw;
  const n = Math.max(1, h.chars);
  const s0 = Math.max(0, (h.start - 2) / n), s1 = Math.min(1, (h.end + 2) / n);
  let x, y, w, ht;
  if (vertical) {
    x = bx - bw * 0.4;
    w = bw * 1.8;
    y = by + bh * s0;
    ht = Math.max(bw, bh * (s1 - s0));
  } else {
    y = by - bh * 0.4;
    ht = bh * 1.8;
    x = bx + bw * s0;
    w = Math.max(bh, bw * (s1 - s0));
  }
  const MAX = 96;
  const sc = Math.min(MAX / Math.max(w, ht), 2);
  d.style.width = `${Math.round(w * sc)}px`;
  d.style.height = `${Math.round(ht * sc)}px`;
  d.style.backgroundSize = `${h.size[0] * sc}px ${h.size[1] * sc}px`;
  d.style.backgroundPosition = `${-x * sc}px ${-y * sc}px`;
  d.dataset.src = imageUrl(h.image, "full");
  obs.observe(d);
  return d;
}

function srButtons() {
  const n = SR.checked.size;
  $("sr-replace").disabled = !n || SR.busy;
  $("sr-replace").textContent = n ? `置き換える（${n}か所）` : "置き換える";
  $("sr-all").hidden = !SR.hits.length;
  $("sr-all").textContent = n === SR.hits.length ? "すべて外す" : "すべて選ぶ";
}
$("sr-all").onclick = () => {
  SR.checked = SR.checked.size === SR.hits.length ? new Set() : new Set(SR.hits.map((_, k) => k));
  srRender();
};

/** その箇所のページを対照編集で開き、行を選ぶ */
/** 箇所を押した：対照編集へ。帯の「検索に戻る」でこの一覧へ（探し直す）、‹ › で一覧を開かずに前後の箇所へ */
async function srOpen(k) {
  $("dlg-search").close();
  await window.trailStart("検索", SR.hits, k, async (h) => {
    const dlg = $("dlg-search");
    if (!dlg.open) dlg.showModal();
    SR.focus = h;
    if (SR.query) await srFind();
    else srRender();
  });
}

async function srReplace() {
  const b = currentBook();
  if (!b || !SR.query || SR.busy || !SR.checked.size) return;
  const q = SR.query;
  const picks = [...SR.checked].map((k) => SR.hits[k]).map((h) => ({ id: h.id, line: h.line, start: h.start, end: h.end, text: h.text }));
  // チェックを外した箇所のあるページ（規則として覚えるとき、そこが規則で置き換わらないように）
  const others = [...new Set(SR.hits.filter((_, k) => !SR.checked.has(k)).map((h) => h.id))].map((id) => ({ id }));
  const remember = $("sr-remember").checked;
  SR.busy = true;
  srButtons();
  try {
    if (currentView === "edit" && !(await flushSave())) {
      srMsg("今のページを保存できなかったので、置き換えませんでした", "err");
      return;
    }
    const r = await invoke("replace_book", { dir: b.dir, query: q, picks, others, remember });
    let msg = `${r.replaced}か所を置き換えました（${r.pages.length}ページ）。`;
    if (r.remembered) msg += "この本の規則として覚えました。";
    if (r.stale.length) {
      const ps = r.stale.map((id) => b.pages.findIndex((p) => p.id === id) + 1).join("・");
      msg += `\n検索のあとで変わったページ（${ps}ページ）は置き換えていません。検索し直してください。`;
    }
    await srRefreshViews(r.pages);
    SR.busy = false;
    await srFind(); // 残った箇所を出し直す
    srMsg(msg, r.stale.length ? "err" : "");
    if (remember) {
      $("sr-remember").checked = false;
      srRules();
    }
  } catch (e) {
    srMsg(String(e), "err");
  } finally {
    SR.busy = false;
    srButtons();
  }
}

/** 置き換えたあと：ページ一覧の数・開いているページ・通し読みを新しくする */
async function srRefreshViews(ids) {
  const b = currentBook();
  try {
    book = await invoke("open_book", { dir: b.dir });
  } catch (_) {}
  if (currentView === "book") renderGrid();
  else if (currentView === "edit" && ED.idx >= 0 && ids.includes(book.pages[ED.idx]?.id)) await loadPageAt(ED.idx);
  else if (currentView === "read") renderReader(null);
}

// ───────── この本の規則 ─────────

/** 規則を確認済みのページにもあとから当てる（2026-11-18）：規則の中身で全ページを検索し、一覧で確かめて置き換える */
async function srApplyRule(r) {
  if ($("dlg-rules").open) $("dlg-rules").close();
  await window.openSearch();
  srSetKind(r.kind);
  if (r.kind === "pair") {
    const [a, b] = r.from.split("…");
    const [c, d] = r.to.split("…");
    $("sr-po").value = a;
    $("sr-pc").value = b;
    $("sr-to-o").value = c;
    $("sr-to-c").value = d;
  } else {
    $("sr-from").value = r.from;
    $("sr-to").value = r.to;
  }
  $("sr-loose").checked = true;
  $("sr-todo").checked = false;
  $("sr-remember").checked = false;
  await srFind();
}

function ruleApplyButton(r) {
  const b = document.createElement("button");
  b.className = "ghost small";
  b.textContent = "全ページに当てる…";
  b.title = "確認済みのページも含めて、この規則で検索します。一覧で確かめてから置き換えてください";
  b.onclick = () => srApplyRule(r);
  return b;
}

function ruleLabel(r) {
  if (r.kind === "pair") {
    const [a, b] = r.from.split("…");
    const [c, d] = r.to.split("…");
    return `括弧の対：${a}…${b} → ${c}…${d}`;
  }
  return `文字列：${r.from} → ${r.to || "（消す）"}`;
}

async function srRules(rules) {
  const b = currentBook();
  if (!b) return;
  try {
    rules = rules || (await invoke("book_rules", { dir: b.dir }));
  } catch (e) {
    rules = [];
  }
  $("sr-rules-sum").textContent = `この本の規則（${rules.length}）`;
  const box = $("sr-rules-list");
  box.replaceChildren();
  if (!rules.length) {
    box.innerHTML = '<p class="note">まだありません。「この本の規則として覚える」で足すと、未確認のページと読み直しの候補に効きます。</p>';
    return;
  }
  rules.forEach((r, k) => {
    const row = document.createElement("div");
    row.className = "sr-rule";
    const t = document.createElement("span");
    t.textContent = ruleLabel(r);
    const del = document.createElement("button");
    del.className = "ghost small";
    del.textContent = "削除";
    del.title = "規則を消します（すでに置き換えた文字は戻りません）";
    del.onclick = async () => {
      try {
        srRules(await invoke("delete_rule", { dir: b.dir, index: k }));
      } catch (e) {
        srMsg(String(e), "err");
      }
    };
    const btns = document.createElement("span");
    btns.append(ruleApplyButton(r), del);
    row.append(t, btns);
    box.append(row);
  });
}

$("sr-find").onclick = srFind;
$("sr-replace").onclick = srReplace;
$("sr-close").onclick = () => $("dlg-search").close();
for (const id of ["sr-from", "sr-to", "sr-po", "sr-pc", "sr-to-o", "sr-to-c"]) {
  $(id).addEventListener("keydown", (e) => {
    // 日本語入力の確定の Enter は、WKWebView では isComposing が false で来るので keyCode 229 でも見分ける（editor.js と同じ）
    if (e.key === "Enter" && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      srFind();
    }
  });
}

// ───────── この本の規則の画面（ページ一覧の「本の規則」、編集＞この本の規則…。2026-11-18） ─────────

const RL = { kind: "text" };
function rlKind(k) {
  RL.kind = k;
  for (const b of $("rl-kind").children) b.classList.toggle("on", b.dataset.k === k);
  $("rl-text").hidden = k !== "text";
  $("rl-pair").hidden = k !== "pair";
}
for (const b of $("rl-kind").children) b.onclick = () => rlKind(b.dataset.k);

async function rlRender(rules) {
  const b = currentBook();
  if (!b) return;
  try {
    rules = rules || (await invoke("book_rules", { dir: b.dir }));
  } catch (e) {
    rules = [];
  }
  const box = $("rl-list");
  box.replaceChildren();
  if (!rules.length) box.innerHTML = '<p class="note">まだありません。</p>';
  rules.forEach((r, k) => {
    const row = document.createElement("div");
    row.className = "sr-rule";
    const t = document.createElement("span");
    t.textContent = ruleLabel(r);
    const del = document.createElement("button");
    del.className = "ghost small";
    del.textContent = "削除";
    del.onclick = async () => {
      try {
        rlRender(await invoke("delete_rule", { dir: b.dir, index: k }));
      } catch (e) {
        $("rl-msg").textContent = String(e);
      }
    };
    const btns = document.createElement("span");
    btns.append(ruleApplyButton(r), del);
    row.append(t, btns);
    box.append(row);
  });
}

window.openRules = () => {
  if (!currentBook()) return;
  $("rl-msg").textContent = "";
  $("dlg-rules").showModal();
  rlRender();
};

$("rl-add").onclick = async () => {
  const b = currentBook();
  if (!b) return;
  const v = (id) => $(id).value;
  const rule =
    RL.kind === "pair"
      ? { kind: "pair", from: v("rl-po") + "…" + v("rl-pc"), to: v("rl-to-o") + "…" + v("rl-to-c") }
      : { kind: "text", from: v("rl-from"), to: v("rl-to") };
  try {
    // 開いているページは先に保存する（規則は、開き直したときに効く）
    if (currentView === "edit" && !(await flushSave())) throw "今のページを保存できませんでした";
    rlRender(await invoke("add_rule", { dir: b.dir, rule }));
    $("rl-msg").textContent = "足しました。未確認のページを開いたときに効きます。";
    for (const id of ["rl-from", "rl-to", "rl-po", "rl-pc", "rl-to-o", "rl-to-c"]) $(id).value = "";
    if (currentView === "edit" && ED.idx >= 0) await loadPageAt(ED.idx);
    else if (currentView === "read") renderReader(null);
  } catch (e) {
    $("rl-msg").textContent = String(e);
  }
};
$("rl-close").onclick = () => $("dlg-rules").close();
$("rl-search").onclick = () => {
  $("dlg-rules").close();
  window.openSearch();
};
$("btn-book-rules").onclick = () => window.openRules();
