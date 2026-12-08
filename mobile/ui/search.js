// 本全体の検索（2026-11-17、仕様書10章）。Android は検索だけで、置き換えは Mac で。
// 結果を押すと、そのページのエディタのタブでその行を選ぶ

const SR = { kind: "text", hits: [], query: null, busy: false, last: null };

function srKind(k) {
  SR.kind = k;
  for (const b of $("sr-kind").children) b.classList.toggle("on", b.dataset.k === k);
  $("sr-from").hidden = k !== "text";
  $("sr-pair").hidden = k !== "pair";
}
for (const b of $("sr-kind").children) b.onclick = () => srKind(b.dataset.k);

async function openSearch() {
  SR.last = null;
  if (!(await goDeeper("search"))) return;
  setTitle("検索：" + BOOK.title);
  (SR.kind === "text" ? $("sr-from") : $("sr-po")).focus();
}
// 対照編集から戻ったら、直した内容で探し直す
restoreHooks.search = () => {
  setTitle("検索：" + BOOK.title);
  if (SR.query) srFind(SR.query);
};

function srEsc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

async function srFind(q) {
  if (SR.busy || !BOOK) return;
  q =
    q ||
    (SR.kind === "pair"
      ? { kind: "pair", from: $("sr-po").value + "…" + $("sr-pc").value, to: "〈…〉" }
      : { kind: "text", from: $("sr-from").value, to: "" });
  q.loose = $("sr-loose").checked;
  q.todo_only = $("sr-todo").checked;
  SR.busy = true;
  $("sr-msg").textContent = "探しています…";
  try {
    SR.hits = await invoke("search_book", { dir: BOOK.dir, query: q });
    SR.query = q;
    const pages = new Set(SR.hits.map((h) => h.id)).size;
    $("sr-msg").textContent = SR.hits.length ? `${SR.hits.length}か所（${pages}ページ）。置き換えは Mac で` : "見つかりませんでした";
  } catch (e) {
    SR.hits = [];
    $("sr-msg").textContent = String(e);
  } finally {
    SR.busy = false;
  }
  srRender();
}

function srRender() {
  const list = $("sr-list");
  list.replaceChildren();
  for (const h of SR.hits) {
    const row = document.createElement("button");
    row.className = "sr-row";
    row.innerHTML =
      `<div class="sr-where">${h.index + 1}ページ・${h.line + 1}行目${h.status === "確認済み" ? ' <span class="sr-done">✓ 確認済み</span>' : ""}</div>` +
      `<div class="sr-ctx">${srEsc(h.before)}<mark>${srEsc(h.matched)}</mark>${srEsc(h.after)}</div>`;
    row.onclick = () => srOpen(h);
    list.append(row);
  }
  srHere(list, SR.hits);
}

/** エディタから戻ったとき：さっきの箇所（直して消えたら、その次の箇所）を真ん中に出して印を付ける（校正の一覧でも使う） */
function srHere(list, items) {
  const f = SR.last;
  SR.last = null;
  if (!f) return;
  const at = (h) => h.index * 1e6 + h.line * 1e3 + (h.start || 0);
  const k = items.findIndex((h) => at(h) >= at(f));
  const row = k < 0 ? null : list.children[k];
  if (!row) return;
  row.scrollIntoView({ block: "center" });
  row.classList.add("here");
}

async function srOpen(h) {
  SR.last = h; // 戻ったとき、一覧のこの箇所の所を出す（srHere）
  if (!(await goDeeper("edit"))) return;
  ED.tab = "text";
  await loadPageAt(h.index);
  if (ED.page && h.line < ED.page.lines.length) {
    selectLine(h.line);
    rowOf(h.line)?.scrollIntoView({ block: "center" });
  }
}

$("sr-go").onclick = () => srFind();
for (const id of ["sr-from", "sr-po", "sr-pc"]) {
  $(id).addEventListener("keydown", (e) => {
    // 日本語入力の確定の Enter（keyCode 229）では探さない
    if (e.key === "Enter" && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      e.target.blur();
      srFind();
    }
  });
}
