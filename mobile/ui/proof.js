// 校正の一覧（仕様書15章）。判定は core の proof.rs で、Mac と同じ。
// 画像の切り抜きと見比べて、候補で直す・つなぐ・「正しい」（Mac と同じ。字が少ない行の読み直しと、
// 全角半角の「この本ではどちらでもよい」は Mac で。字が少ない行には「読み直す」の印を付けておける）。行を押すとそのページのエディタのタブでその行を選ぶ

const PF = { issues: [], busy: false, choice: new Map(), obs: null };

/** 種類と、画面での呼び名（Mac の ui/proof.js と同じ） */
const PF_KINDS = [
  ["rule", "取り込みの規則"],
  ["dash", "ダーシ"],
  ["punct", "句読点"],
  ["space", "空白"],
  ["bar", "｜とルビ"],
  ["range", "範囲の注記"],
  ["broken", "崩れたページ"],
  ["bracket", "括弧の対"],
  ["width", "全角半角"],
  ["similar", "似た字"],
  ["short", "字が少ない"],
];

async function openProof() {
  SR.last = null;
  if (!(await goDeeper("proof"))) return;
  setTitle("校正：" + BOOK.title);
  await pfRun();
}
// エディタから戻ったら、直した内容で調べ直す
restoreHooks.proof = () => {
  setTitle("校正：" + BOOK.title);
  return pfRun();
};

async function pfRun() {
  if (PF.busy || !BOOK) return;
  PF.choice = new Map();
  PF.busy = true;
  $("pf-msg").textContent = "調べています…";
  try {
    const options = { todo_only: $("pf-todo").checked, with_ok: $("pf-withok").checked };
    PF.issues = await invoke("proof_book", { dir: BOOK.dir, options });
  } catch (e) {
    PF.issues = [];
    $("pf-msg").textContent = String(e);
    PF.busy = false;
    pfRender();
    return;
  }
  PF.busy = false;
  pfRender();
}

/** 種類の選択（件数つき）。「すべて」か1つの種類 */
function pfKinds() {
  const sel = $("pf-kind");
  const cur = sel.value || "";
  sel.replaceChildren();
  const add = (v, label) => {
    const o = document.createElement("option");
    o.value = v;
    o.textContent = label;
    sel.append(o);
  };
  add("", `すべて（${PF.issues.length}）`);
  for (const [k, name] of PF_KINDS) {
    const n = PF.issues.filter((i) => i.kind === k).length;
    if (n) add(k, `${name}（${n}）`);
  }
  sel.value = [...sel.options].some((o) => o.value === cur) ? cur : "";
}

function pfRender() {
  pfKinds();
  const kind = $("pf-kind").value;
  const vis = PF.issues.filter((h) => !kind || h.kind === kind);
  const pages = new Set(vis.map((h) => h.id)).size;
  if (PF.issues.length) $("pf-msg").textContent = `${vis.length}か所（${pages}ページ）`;
  else $("pf-msg").textContent = "怪しい所は見つかりませんでした";
  const list = $("pf-list");
  list.replaceChildren();
  // 切り抜きの画像は見えてから読み込む
  if (PF.obs) PF.obs.disconnect();
  PF.obs = new IntersectionObserver((es) => {
    for (const e of es) {
      if (!e.isIntersecting) continue;
      e.target.style.backgroundImage = `url("${e.target.dataset.src}")`;
      PF.obs.unobserve(e.target);
    }
  });
  for (const h of vis) list.append(pfRow(h));
  srHere(list, vis);
}

/** 1か所の行：切り抜き・ページと行・理由・前後の文・候補・直す・正しい */
function pfRow(h) {
  const row = document.createElement("div");
  row.className = "sr-row" + (h.ok ? " ok" : "");
  const where = h.kind === "broken" ? `${h.index + 1}ページ` : `${h.index + 1}ページ・${h.line + 1}行目`;
  const head = document.createElement("div");
  head.className = "pf-head";
  const info = document.createElement("div");
  info.className = "pf-info";
  info.innerHTML =
    `<div class="sr-where">${where}${h.status === "確認済み" ? ' <span class="sr-done">✓ 確認済み</span>' : ""}${h.group_ok ? " ・この本ではどちらでもよい語" : h.ok ? " ・「正しい」にした所" : ""}</div>` +
    `<div class="pf-reason">${srEsc(h.reason)}</div>` +
    `<div class="sr-ctx">${srEsc(h.before)}<mark>${h.join ? "⏎" : srEsc(h.matched)}</mark>${srEsc(h.after)}</div>`;
  head.append(pfCrop(h), info);
  row.append(head);
  if (h.kind === "short" && !h.fixes.length) {
    const n = document.createElement("div");
    n.className = "pf-fix";
    n.textContent = h.flag
      ? "「読み直す」の印が付いています。Mac のページ一覧の「印の行を読み直す」で読むと、ここに候補が出ます"
      : "読み直しは Mac で。「読み直す」の印を付けておくと、Mac の「印の行を読み直す」でまとめて読めます";
    row.append(n);
  }
  const acts = document.createElement("div");
  acts.className = "pf-acts";
  const btn = (label, cls, fn) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    if (cls) b.className = cls;
    b.onclick = (e) => {
      e.stopPropagation();
      fn(b);
    };
    acts.append(b);
    return b;
  };
  if (h.join) {
    btn("つなぐ", "primary", () => pfFix(h));
  } else if (h.fixes.length) {
    // 候補が2つ以上なら、押して選んでから「直す」
    if (h.fixes.length > 1) {
      h.fixes.forEach((f, c) => {
        const b = btn(f === "" ? "（消す）" : f, "pf-cand", () => {
          PF.choice.set(h, c);
          for (const x of acts.querySelectorAll(".pf-cand")) x.classList.toggle("on", x === b);
        });
        b.classList.toggle("on", (PF.choice.get(h) || 0) === c);
      });
    }
    const to = h.fixes[0];
    btn(h.fixes.length > 1 ? "直す" : `直す → ${to === "" ? "（消す）" : to}`, "primary", () => pfFix(h));
  }
  if (h.kind === "short" && !h.fixes.length) {
    btn(h.flag ? "印を外す" : "読み直すの印", h.flag ? "" : "primary", () => pfFlag(h, !h.flag));
  }
  if (!h.group_ok) btn(h.ok ? "「正しい」を外す" : "正しい", "", () => pfAccept(h, !h.ok)); // どちらでもよい語は Mac で
  row.append(acts);
  row.onclick = () => srOpen(h);
  return row;
}

/** 画像の切り抜き（Mac の srCrop と同じ見当）。崩れたページはページ全体を小さく */
function pfCrop(h) {
  const d = document.createElement("div");
  d.className = "sr-crop";
  const [bx, by, bw, bh] = h.box;
  const vertical = bh >= bw;
  const n = Math.max(1, h.chars);
  const s0 = Math.max(0, (h.start - 2) / n),
    s1 = Math.min(1, (h.end + 2) / n);
  let x, y, w, ht;
  if (h.kind === "broken") {
    [x, y, w, ht] = [0, 0, h.size[0], h.size[1]];
  } else if (vertical) {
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
  const MAX = 120;
  const sc = Math.min(MAX / Math.max(w, ht), 2.5);
  d.style.width = `${Math.round(w * sc)}px`;
  d.style.height = `${Math.round(ht * sc)}px`;
  d.style.backgroundSize = `${h.size[0] * sc}px ${h.size[1] * sc}px`;
  d.style.backgroundPosition = `${-x * sc}px ${-y * sc}px`;
  d.dataset.src = imageUrl(h.image, "full");
  PF.obs.observe(d);
  return d;
}

/** 候補で直す・つなぐ（調べたあとで変わったページは直さずに知らせる）。直したら調べ直し、その次の箇所を出す */
async function pfFix(h) {
  if (PF.busy) return;
  const fix = { id: h.id, line: h.line, start: h.start, end: h.end, text: h.text };
  const item = h.join ? { ...fix, to: "", join: true } : { ...fix, to: h.fixes[PF.choice.get(h) || 0], join: false };
  let msg = "";
  try {
    const r = await invoke("proof_apply", { dir: BOOK.dir, fixes: [item] });
    if (r.stale.length) msg = "調べたあとでこのページが変わっていたので、直していません。調べ直しました";
  } catch (e) {
    $("pf-msg").textContent = String(e);
    return;
  }
  SR.last = h;
  await pfRun();
  if (msg) $("pf-msg").textContent = msg;
}

/** 字が少ない行に「読み直す」の印を付ける（on が false なら外す） */
async function pfFlag(h, on) {
  if (PF.busy) return;
  try {
    await invoke("proof_flag", { dir: BOOK.dir, items: [{ id: h.id, line: h.line, text: h.text }], on });
  } catch (e) {
    $("pf-msg").textContent = String(e);
    return;
  }
  SR.last = h;
  await pfRun();
}

/** 「これは正しい」にする（ok が false なら外す）。ページのファイルに印を残す */
async function pfAccept(h, ok) {
  if (PF.busy) return;
  try {
    await invoke("proof_accept", { dir: BOOK.dir, items: [{ id: h.id, key: h.key }], ok });
  } catch (e) {
    $("pf-msg").textContent = String(e);
    return;
  }
  SR.last = h;
  await pfRun();
}

$("pf-kind").onchange = () => pfRender();
$("pf-todo").onchange = () => pfRun();
$("pf-withok").onchange = () => pfRun();
