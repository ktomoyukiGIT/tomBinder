// 校正の一覧（仕様書15章）。判定は core の proof.rs で、Mac と同じ。
// 画像の切り抜きと見比べて、候補で直す・つなぐ・「正しい」（Mac と同じ。字が少ない行の読み直しと、
// 画像で調べる（ページの順・パ行とバ行・「・」の抜け）、
// 全角半角の「この本ではどちらでもよい」は Mac で。字が少ない行には「読み直す」の印を付けておける）。行を押すとそのページのエディタのタブでその行を選ぶ

const PF = { issues: [], busy: false, choice: new Map(), obs: null, rows: new Map(), queue: Promise.resolve(), run: null };

/** 種類と、画面での呼び名（Mac の ui/proof.js と同じ） */
const PF_KINDS = [
  ["rule", "取り込みの規則"],
  ["dash", "ダーシ"],
  ["punct", "句読点"],
  ["space", "空白"],
  ["bar", "｜とルビ"],
  ["range", "範囲の注記"],
  ["indent", "字下げ"],
  ["broken", "崩れたページ"],
  ["bracket", "括弧の対"],
  ["width", "全角半角"],
  ["similar", "似た字"],
  ["ruby", "ルビの小さいかな"],
  ["number", "章番号の並び"],
  ["short", "字が少ない"],
  ["dot", "・の抜け"],
  ["pb", "パ行・バ行"],
  ["order", "ページの順"],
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

function pfRun() {
  if (PF.busy || !BOOK) return PF.run;
  PF.run = pfRunNow();
  return PF.run;
}

async function pfRunNow() {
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
  const vis = pfCount();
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
  PF.rows = new Map();
  for (const h of vis) list.append(pfRow(h));
  srHere(list, vis);
}

/** 種類の選択と「nか所（mページ）」を今の一覧に合わせる。見えている箇所を返す */
function pfCount() {
  pfKinds();
  const kind = $("pf-kind").value;
  const vis = PF.issues.filter((h) => !kind || h.kind === kind);
  const pages = new Set(vis.map((h) => h.id)).size;
  if (PF.issues.length) $("pf-msg").textContent = `${vis.length}か所（${pages}ページ）`;
  else $("pf-msg").textContent = "怪しい所は見つかりませんでした";
  return vis;
}

/** 1か所の行：切り抜き・ページと行・理由・前後の文・候補・直す・正しい */
function pfRow(h) {
  const row = document.createElement("div");
  row.className = "sr-row" + (h.ok ? " ok" : "");
  PF.rows.set(h, row);
  const where = h.kind === "broken" || h.kind === "order" ? `${h.index + 1}ページ` : `${h.index + 1}ページ・${h.line + 1}行目`;
  const head = document.createElement("div");
  head.className = "pf-head";
  const info = document.createElement("div");
  info.className = "pf-info";
  info.innerHTML =
    `<div class="sr-where">${where}${h.status === "確認済み" ? ' <span class="sr-done">✓ 確認済み</span>' : ""}${h.group_ok ? " ・この本ではどちらでもよい語" : h.ok ? " ・「正しい」にした所" : ""}</div>` +
    `<div class="pf-reason">${srEsc(h.reason)}</div>` +
    `<div class="sr-ctx">${srEsc(h.before)}<mark>${h.join ? "⏎" : h.kind === "dot" ? "・" : srEsc(h.matched)}</mark>${srEsc(h.after)}</div>`;
  // パ行・バ行は字を大きく並べて、字下げは行の頭のまわりをまとめて見せる（幅がいるので、文の下に）
  const cur = pfTarget(h, PF.choice.get(h));
  if (cur.place) info.append(pfPlaceText(cur));
  if (h.kind === "pb" || h.area) head.append(info);
  else head.append(pfCrop(cur.place ? cur : h), info);
  row.append(head);
  if (h.kind === "pb") row.append(pbCompare(h, PF.obs));
  if (h.area) row.append(pfArea(h, PF.obs, 300));
  if (h.kind === "short" && !h.fixes.length) {
    const n = document.createElement("div");
    n.className = "pf-fix";
    n.textContent = h.flag
      ? "「読み直す」の印が付いています。Mac のページ一覧の「印の行を読み直す」で読むと、ここに候補が出ます"
      : "読み直しは Mac で。「読み直す」の印を付けておくと、Mac の「印の行を読み直す」でまとめて読めます";
    row.append(n);
  }
  if (h.reads.length && !h.places.length) {
    const n = document.createElement("div");
    n.className = "pf-fix";
    n.textContent = "抜けた括弧の候補は、Mac の校正で「読み直す」と、ここにも出ます";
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
    btn("つなぐ", "primary", (b) => pfFix(h, b));
  } else if (h.places.length) {
    // 抜けた括弧を足す所が2つ以上なら、押して選ぶ（切り抜きと文も、その所に変わる）
    if (h.places.length > 1) {
      h.places.forEach((p, c) => {
        const b = btn(`${p.before.slice(-4)}${p.fixes[0]}${p.after.slice(0, 4)}`, "pf-cand", () => {
          PF.choice.set(h, c);
          pfRedraw(h);
        });
        b.classList.toggle("on", (PF.choice.get(h) || 0) === c);
      });
    }
    btn(`足す → ${cur.to}`, "primary", (b) => pfFix(h, b));
  } else if (h.fixes.length) {
    // 候補が2つ以上なら、押して選んでから「直す」
    if (h.fixes.length > 1) {
      h.fixes.forEach((f, c) => {
        const b = btn(pfLabel(h, f), "pf-cand", () => {
          PF.choice.set(h, c);
          for (const x of acts.querySelectorAll(".pf-cand")) x.classList.toggle("on", x === b);
        });
        b.classList.toggle("on", (PF.choice.get(h) || 0) === c);
      });
    }
    const to = h.fixes[0];
    btn(h.fixes.length > 1 ? "直す" : `直す → ${pfLabel(h, to)}`, "primary", (b) => pfFix(h, b));
  }
  if (h.kind === "short" && !h.fixes.length) {
    btn(h.flag ? "印を外す" : "読み直すの印", h.flag ? "" : "primary", (b) => pfFlag(h, !h.flag, b));
  }
  if (!h.group_ok) btn(h.ok ? "「正しい」を外す" : "正しい", "", (b) => pfAccept(h, !h.ok, b)); // どちらでもよい語は Mac で
  row.append(acts);
  row.onclick = () => {
    if (!row.classList.contains("busy")) srOpen(h);
  };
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

/** 押したらすぐ、その行を「…しています」にして、押した順に1つずつ書く（同じページを同時に書かないように）。
 * 書いたら本全体は調べ直さず、その行と同じ行の箇所だけを直す（調べ直しは、エディタから戻ったときと「調べ直す」で） */
function pfDo(h, b, label, work) {
  const row = PF.rows.get(h);
  if (!row || row.classList.contains("busy")) return;
  row.classList.add("busy");
  for (const x of row.querySelectorAll("button")) x.disabled = true;
  if (b) b.textContent = label;
  PF.queue = PF.queue.then(async () => {
    if (PF.run) await PF.run;
    try {
      await work();
    } catch (e) {
      $("pf-msg").textContent = String(e);
      pfRedraw(h);
    }
  });
}

/** 件数を直す。選んでいた種類が0件になったら「すべて」で出し直す */
function pfAfter() {
  const kind = $("pf-kind").value;
  pfCount();
  if ($("pf-kind").value !== kind) pfRender();
}

/** 1か所を一覧から外す */
function pfDrop(h) {
  PF.issues = PF.issues.filter((x) => x !== h);
  const row = PF.rows.get(h);
  if (row) row.remove();
  PF.rows.delete(h);
}

/** 1か所の行を作り直す（同じ位置に） */
function pfRedraw(h) {
  const row = PF.rows.get(h);
  if (!row || !row.isConnected) return;
  row.replaceWith(pfRow(h));
}

/** 候補で直す・つなぐ（調べたあとで変わったページは直さずに知らせる） */
function pfFix(h, b) {
  pfDo(h, b, "直しています…", async () => {
    const t = pfTarget(h, PF.choice.get(h));
    const fix = { id: t.id, line: t.line, start: t.start, end: t.end, text: t.text, split: t.split, rows: h.rows };
    const to = h.join ? "" : t.to;
    const r = await invoke("proof_apply", { dir: BOOK.dir, fixes: [{ ...fix, to, join: h.join }] });
    if (r.stale.length) {
      SR.last = h;
      await pfRunNow();
      $("pf-msg").textContent = "調べたあとでこのページが変わっていたので、直していません。調べ直しました";
      return;
    }
    // 次の行の頭も一緒に直した・別の行に括弧を足した・字下げのまとまりを直したので、ほかの行の箇所も変わる。調べ直す
    if (h.split || t.place || h.rows.length) {
      SR.last = h;
      await pfRunNow();
      return;
    }
    pfDrop(h);
    if (!h.join) pfShift(h, to);
    pfAfter();
  });
}

/** 直した行のほかの箇所を、新しい行に合わせる（重なる箇所は外し、後ろの箇所は字の位置をずらす） */
function pfShift(h, to) {
  const cs = Array.from(h.text);
  const ns = [...cs.slice(0, h.start), ...Array.from(to), ...cs.slice(h.end)];
  const d = ns.length - cs.length;
  const CONTEXT = 12; // 前後の文の字数（core の proof.rs と同じ）
  for (const x of PF.issues.filter((x) => x.id === h.id && x.line === h.line && x.text === h.text)) {
    if (!x.join && x.start >= h.end) {
      x.start += d;
      x.end += d;
    } else if (!x.join && x.end > h.start) {
      pfDrop(x); // 直した所と重なる
      continue;
    }
    x.text = ns.join("");
    x.chars = ns.length;
    if (!x.join) {
      x.before = ns.slice(Math.max(0, x.start - CONTEXT), x.start).join("");
      x.after = ns.slice(x.end, x.end + CONTEXT).join("");
    }
    pfRedraw(x);
  }
}

/** 字が少ない行に「読み直す」の印を付ける（on が false なら外す） */
function pfFlag(h, on, b) {
  pfDo(h, b, on ? "付けています…" : "外しています…", async () => {
    await invoke("proof_flag", { dir: BOOK.dir, items: [{ id: h.id, line: h.line, text: h.text }], on });
    h.flag = on;
    pfRedraw(h);
  });
}

/** 「これは正しい」にする（ok が false なら外す）。ページのファイルに印を残す */
function pfAccept(h, ok, b) {
  pfDo(h, b, ok ? "印を付けています…" : "外しています…", async () => {
    await invoke("proof_accept", { dir: BOOK.dir, items: [{ id: h.id, key: h.key }], ok });
    // 同じページの同じ箇所（同じ key）もまとめて
    for (const x of PF.issues.filter((x) => x.id === h.id && x.key === h.key)) {
      x.ok = ok;
      if (ok && !$("pf-withok").checked) pfDrop(x);
      else pfRedraw(x);
    }
    pfAfter();
  });
}

$("pf-kind").onchange = () => pfRender();
$("pf-todo").onchange = () => pfRun();
$("pf-withok").onchange = () => pfRun();
