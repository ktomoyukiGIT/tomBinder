// 一覧から行った先の帯（仕様書15章・10章）：校正・検索の一覧で箇所を押すと、対照編集の上の帯に
// 「◀ 校正に戻る ‹ 3／45 ›」を出す。戻るで一覧へ（調べ直して、さっきの箇所の所を出す）、‹ › で一覧を
// 開かずに前後の箇所へ。編集＞次の箇所（⌘G）・前の箇所（⇧⌘G）、Esc（入力欄の外で）でも。
// main.js の $ / currentView / viewLeaveHooks、editor.js の ED・openEditor・selectLine、menu.js の menuSync を使う

const TR = {
  name: "", // 「校正」「検索」
  items: [], // 一覧の箇所（index・line・start・end・text を持つ）
  k: -1, // 今の箇所
  back: null, // 一覧へ戻る（今の箇所を渡す）
};

/** 帯を出しているか */
window.trailActive = () => TR.items.length > 0 && currentView === "edit";

/** 一覧の k 番目の箇所へ行き、帯を出す */
window.trailStart = (name, items, k, back) => {
  Object.assign(TR, { name, items, k, back });
  return trailGo(k);
};

async function trailGo(k) {
  const h = TR.items[k];
  if (!h) return;
  TR.k = k;
  const from = currentView === "edit" ? ED.from : currentView === "read" ? "read" : "book";
  await window.openEditor(h.index, from);
  if (currentView !== "edit") return;
  trailShow();
  if (ED.page && ED.page.lines[h.line]) {
    selectLine(h.line, "text");
    trailSelect(h);
  }
}

/** 当たった字を入力欄で選ぶ（調べたあとで行が変わっていたら選ばない） */
function trailSelect(h) {
  const input = $("ed-lines").querySelector(`.ln[data-i="${h.line}"] input`);
  if (!input || h.start == null || input.value !== h.text) return;
  // 字の位置（1字ずつ）を、入力欄の位置（UTF-16）に直す
  const cs = Array.from(input.value);
  const u = (n) => cs.slice(0, n).join("").length;
  input.focus({ preventScroll: true });
  input.setSelectionRange(u(h.start), u(Math.max(h.end ?? h.start, h.start)));
}

function trailShow() {
  const n = TR.items.length;
  $("ed-trail").hidden = !n;
  if (!n) return;
  $("tr-back").textContent = `◀ ${TR.name}に戻る`;
  $("tr-pos").textContent = `${TR.k + 1}／${n}`;
  $("tr-prev").disabled = TR.k <= 0;
  $("tr-next").disabled = TR.k >= n - 1;
  menuSync();
}

/** 帯を消す（ページ一覧・通し読みへ戻ったとき、× を押したとき） */
window.trailEnd = () => {
  TR.items = [];
  TR.k = -1;
  $("ed-trail").hidden = true;
  menuSync();
};

/** 一覧へ戻る */
window.trailBack = () => {
  const back = TR.back;
  const h = TR.items[TR.k];
  window.trailEnd();
  if (back) back(h);
};

window.trailStep = (d) => {
  if (window.trailActive()) trailGo(TR.k + d);
};
window.trailCan = (d) => window.trailActive() && TR.k + d >= 0 && TR.k + d < TR.items.length;

// 対照編集を離れたら（ページ一覧・通し読み・本棚へ）帯を消す
const trLeave = viewLeaveHooks.edit;
viewLeaveHooks.edit = async () => {
  const ok = trLeave ? await trLeave() : true;
  if (ok !== false) window.trailEnd();
  return ok;
};

$("tr-back").onclick = () => window.trailBack();
$("tr-prev").onclick = () => window.trailStep(-1);
$("tr-next").onclick = () => window.trailStep(1);
$("tr-end").onclick = () => window.trailEnd();
