// 校正（仕様書15章）：本全体から怪しい所を一覧にして、画像と見比べて直す。
// 編集＞校正…（⇧⌘F）・ページ一覧の「校正」で出す。判定は core の proof.rs。
// main.js の $ / invoke / imageUrl、shelf.js の currentBook、editor.js の ED・flushSave・selectLine、
// search.js の srEsc・srCrop・srRefreshViews・srHere、trail.js の trailStart を使う

const PF = {
  issues: [], // proof_book の結果
  off: new Set(), // 一覧に出さない種類
  checked: new Set(), // チェックの付いた箇所（issues の番号）
  choice: new Map(), // 箇所ごとに選んだ候補の番号（ないときは最初の候補）
  busy: false,
  obs: null, // 切り抜きの画像は見えてから読み込む
  focus: null, // 対照編集から戻ったときに出す箇所
  img: null, // 「画像で調べる」の途中（{ dir, done, total }）
  // 読み直した行（「ページ|行|今の読み」→ { fixes, good }）。調べ直しても残す。
  // 括弧の対の候補は image_check.json にあり（proof_book の places）、ここには読み直したことだけを残す
  reread: new Map(),
};

/** 種類と、画面での呼び名 */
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

function pfMsg(text, cls = "") {
  const m = $("pf-summary");
  m.textContent = text;
  m.className = "note " + cls;
}

/** 一覧に出している箇所の番号 */
function pfVisible() {
  return PF.issues.map((_, k) => k).filter((k) => !PF.off.has(PF.issues[k].kind));
}

window.openProof = async () => {
  if (!currentBook()) return;
  const dlg = $("dlg-proof");
  if (!dlg.open) dlg.showModal();
  await pfRun();
};

async function pfRun() {
  const b = currentBook();
  if (!b || PF.busy) return;
  PF.busy = true;
  pfButtons();
  pfMsg("調べています…");
  try {
    // 対照編集で直している途中なら、先に保存する（ファイルを調べるため）
    if (currentView === "edit" && !(await flushSave())) {
      pfMsg("今のページを保存できなかったので、調べられません", "err");
      return;
    }
    const options = { todo_only: $("pf-todo").checked, with_ok: $("pf-withok").checked };
    PF.issues = await invoke("proof_book", { dir: b.dir, options });
    PF.checked = new Set();
    PF.choice = new Map();
    // 読み直した候補を戻す（行が変わっていなければ）。よさそうな候補のあるものにはチェックを付ける
    PF.issues.forEach((h, k) => {
      const r = PF.reread.get(pfRereadKey(h));
      if (!r || !pfRereadable(h)) return;
      if (h.kind === "short") h.fixes = r.fixes;
      h.good = h.kind === "short" ? r.good : h.places.length;
      r.good = h.good;
      if (r.good) PF.checked.add(k);
    });
    pfRender();
    pfImgButton();
  } catch (e) {
    PF.issues = [];
    pfRender();
    pfMsg(String(e), "err");
  } finally {
    PF.busy = false;
    pfButtons();
  }
}

/** 種類ごとのチェック（件数つき）。外した種類は一覧に出さない */
function pfKinds() {
  const box = $("pf-kinds");
  box.replaceChildren();
  for (const [k, name] of PF_KINDS) {
    const n = PF.issues.filter((i) => i.kind === k).length;
    const l = document.createElement("label");
    l.className = "sr-ck";
    l.dataset.n = n;
    const ck = document.createElement("input");
    ck.type = "checkbox";
    ck.checked = !PF.off.has(k);
    ck.onchange = () => {
      if (ck.checked) PF.off.delete(k);
      else PF.off.add(k);
      pfRender();
    };
    l.append(ck, ` ${name}（${n}）`);
    box.append(l);
  }
}

function pfRender() {
  const list = $("pf-list");
  const top = list.scrollTop;
  list.replaceChildren();
  if (PF.obs) PF.obs.disconnect();
  PF.obs = new IntersectionObserver(
    (es) => {
      for (const e of es) {
        if (!e.isIntersecting) continue;
        const d = e.target;
        d.style.backgroundImage = `url("${d.dataset.src}")`;
        PF.obs.unobserve(d);
      }
    },
    { root: list }
  );
  pfKinds();
  const vis = pfVisible();
  const pages = new Set(vis.map((k) => PF.issues[k].id));
  pfMsg(PF.issues.length ? `${vis.length}か所（${pages.size}ページ）` : "怪しい所は見つかりませんでした");
  for (const k of vis) list.append(pfRow(PF.issues[k], k));
  list.scrollTop = top;
  if (PF.focus) {
    // 対照編集から戻ったとき：さっきの箇所（直して消えたら、その次の箇所）を出す
    const f = PF.focus;
    PF.focus = null;
    const at = (h) => h.index * 1e6 + h.line * 1e3 + (h.start || 0);
    const k = vis.find((k) => at(PF.issues[k]) >= at(f));
    srHere(list, k);
  }
  pfButtons();
}

/** 1か所の行：チェック・画像の切り抜き・ページと行・理由・前後の文・候補・正しい */
function pfRow(h, k) {
  const row = document.createElement("div");
  row.className = "sr-row" + (h.ok ? " ok" : "");
  const ck = document.createElement("input");
  ck.type = "checkbox";
  ck.checked = PF.checked.has(k);
  ck.onclick = (e) => {
    e.stopPropagation();
    if (ck.checked) PF.checked.add(k);
    else PF.checked.delete(k);
    pfButtons();
  };
  const cur = pfTarget(h, PF.choice.get(k));
  row.append(ck, pfCrop(cur.place ? cur : h));
  const info = document.createElement("div");
  info.className = "sr-info";
  const where = h.kind === "broken" || h.kind === "order" ? `${h.index + 1}ページ` : `${h.index + 1}ページ・${h.line + 1}行目`;
  info.innerHTML =
    `<div class="sr-where">${where}` +
    (h.status === "確認済み" ? ' <span class="sr-done">✓ 確認済み</span>' : "") +
    (h.group_ok ? " ・この本ではどちらでもよい語" : h.ok ? " ・「正しい」にした所" : "") +
    `</div><div class="pf-reason">${srEsc(h.reason)}</div>` +
    `<div class="sr-ctx">${srEsc(h.before)}<mark>${h.join ? "⏎" : h.kind === "dot" ? "・" : srEsc(h.matched)}</mark>${srEsc(h.after)}</div>`;
  if (cur.place) info.append(pfPlaceText(cur));
  const acts = document.createElement("div");
  acts.className = "pf-acts";
  const btn = (label, title, fn) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "ghost small";
    b.textContent = label;
    if (title) b.title = title;
    b.onclick = (e) => {
      e.stopPropagation();
      fn(b);
    };
    acts.append(b);
    return b;
  };
  if (h.join) {
    btn("つなぐ", "この行を次の行につなぐ（ここで段落を切らない）", () => pfFix([k]));
  } else if (h.places.length) {
    // 抜けた括弧を足す所が2つ以上なら、押して選ぶ（切り抜きと文も、その所に変わる）
    if (h.places.length > 1) {
      h.places.forEach((p, c) => {
        const b = btn(`${p.before.slice(-4)}${p.fixes[0]}${p.after.slice(0, 4)}`, "ここに足す", () => {
          PF.choice.set(k, c);
          row.replaceWith(pfRow(h, k));
        });
        b.classList.add("cand");
        b.classList.toggle("on", (PF.choice.get(k) || 0) === c);
      });
    }
    btn(`足す → ${cur.to}`, "画像を読み直して見つけた括弧を足す", () => pfFix([k]));
  } else if (h.fixes.length) {
    // 候補が2つ以上なら、押して選ぶ（選んだものを「直す」で入れる）
    if (h.fixes.length > 1) {
      h.fixes.forEach((f, c) => {
        const b = btn(pfLabel(h, f), "この候補にする", () => {
          PF.choice.set(k, c);
          for (const x of acts.querySelectorAll(".cand")) x.classList.toggle("on", x === b);
        });
        b.classList.add("cand");
        b.classList.toggle("on", (PF.choice.get(k) || 0) === c);
      });
    }
    const to = h.fixes[0];
    const tip = h.kind === "indent" ? "選んだ字数で字下げの注記を入れ、「段落の頭」と行のつながりも付け直す" : "選んだ候補で直す";
    btn(h.fixes.length > 1 ? "直す" : `直す → ${pfLabel(h, to)}`, tip, () => pfFix([k]));
  } else if (pfRereadable(h) && h.good == null) {
    btn("読み直す", h.kind === "short" ? "切り抜き方を変えて読み直し、読み落としのない読みを候補に出す（NDLOCR-Lite）" : "この行と、続きの行を画像で読み直し、抜けた括弧を探す（NDLOCR-Lite）", () => pfReread([k]));
  } else {
    const n = document.createElement("span");
    n.className = "pf-reason";
    n.textContent = h.kind === "order" ? "画像のファイルの並びを確かめてください" : pfRereadable(h) ? "読み直しても候補がありませんでした。対照編集で直してください" : "対照編集で直してください";
    acts.append(n);
  }
  if (h.kind === "short" && h.good === 0 && h.fixes.length) {
    const n = document.createElement("span");
    n.className = "pf-reason";
    n.textContent = "（今の読みを含む候補はありませんでした）";
    acts.prepend(n);
  }
  if (h.group_ok) {
    btn("「どちらでもよい」を外す", "この語の不ぞろいを、また一覧に出す", () => pfAcceptGroup(h.group, false));
  } else {
    btn(h.ok ? "「正しい」を外す" : "正しい", h.ok ? "また一覧に出るようにする" : "直さなくてよい所。次から一覧に出さない", () => pfAccept([k], !h.ok));
  }
  if (h.group) {
    // 同じ語（全角半角の不ぞろい）をまとめて選ぶ・この本ではどちらでもよい
    const same = PF.issues.map((_, j) => j).filter((j) => PF.issues[j].group === h.group);
    if (same.length > 1) {
      btn(`同じ語をすべて選ぶ（${same.length}）`, "同じ語の箇所にまとめてチェックを付ける", () => {
        for (const j of same) PF.checked.add(j);
        pfRender();
      });
    }
    if (!h.group_ok) btn("この本ではどちらでもよい", "この語は全角でも半角でもよい。この本では一覧に出さない（project.json に覚える）", () => pfAcceptGroup(h.group, true));
  }
  info.append(acts);
  row.append(info);
  row.title = "押すと、そのページの対照編集へ";
  row.dataset.k = k;
  row.onclick = () => pfOpen(k);
  return row;
}

/** 切り抜き。崩れたページはページ全体を小さく、字下げは行の頭のまわりをまとめて、パ行・バ行は字を大きく並べる */
function pfCrop(h) {
  if (h.kind === "pb") return pbCompare(h, PF.obs);
  if (h.area) return pfArea(h, PF.obs, 240);
  if (h.kind !== "broken") return srCrop(h, PF.obs);
  const d = document.createElement("div");
  d.className = "pf-page";
  d.dataset.src = imageUrl(h.image, "full");
  PF.obs.observe(d);
  return d;
}

function pfButtons() {
  const sel = [...PF.checked].filter((k) => !PF.off.has(PF.issues[k]?.kind));
  const nfix = sel.filter((k) => pfFixable(PF.issues[k])).length;
  const nok = sel.filter((k) => !PF.issues[k].ok).length; // group_ok は ok も true
  $("pf-fix-sel").disabled = !nfix || PF.busy;
  $("pf-fix-sel").textContent = nfix ? `選んだ所を直す（${nfix}か所）` : "選んだ所を直す";
  const nre = sel.filter((k) => pfRereadable(PF.issues[k])).length;
  $("pf-reread-sel").disabled = !nre || PF.busy;
  $("pf-reread-sel").textContent = nre ? `選んだ所を読み直す（${nre}行）` : "選んだ所を読み直す";
  $("pf-ok-sel").disabled = !nok || PF.busy;
  $("pf-ok-sel").textContent = nok ? `選んだ所を正しいにする（${nok}か所）` : "選んだ所を正しいにする";
  $("pf-run").disabled = PF.busy;
  const vis = pfVisible();
  $("pf-all").hidden = !vis.length;
  $("pf-all").textContent = vis.length && vis.every((k) => PF.checked.has(k)) ? "すべて外す" : "すべて選ぶ";
}

/** 候補で直せる（または、つなげる）箇所か */
function pfFixable(h) {
  return h.join || h.fixes.length > 0 || h.places.length > 0;
}

/** 画像を読み直して候補を探せる箇所か（字が少ない行と、相手のない括弧） */
function pfRereadable(h) {
  return h.kind === "short" || h.reads.length > 0;
}

/** 選んだ候補で直す・つなぐ（調べたあとで変わったページは直さずに知らせる） */
async function pfFix(ks) {
  const b = currentBook();
  if (!b || PF.busy) return;
  const items = ks
    .filter((k) => pfFixable(PF.issues[k]))
    .map((k) => {
      const h = pfTarget(PF.issues[k], PF.choice.get(k));
      const fix = { id: h.id, line: h.line, start: h.start, end: h.end, text: h.text, split: h.split, rows: h.rows };
      return h.join ? { ...fix, to: "", join: true } : { ...fix, to: h.to };
    });
  if (!items.length) return;
  await pfDo(async () => {
    const r = await invoke("proof_apply", { dir: b.dir, fixes: items });
    let msg = `${r.fixed}か所を直しました（${r.pages.length}ページ）。`;
    if (r.stale.length) {
      const ps = r.stale.map((id) => b.pages.findIndex((p) => p.id === id) + 1).join("・");
      msg += `\n調べたあとで変わったページ（${ps}ページ）は直していません。調べ直してください。`;
    }
    return [r.pages, msg, r.stale.length ? "err" : ""];
  });
}

function pfRereadKey(h) {
  return `${h.kind}|${h.id}|${h.line}|${h.text}${h.kind === "short" ? "" : `|${h.start}`}`;
}

/** 字が少ない行と、相手のない括弧のある行を読み直し、候補を出す（ファイルは変えない。直すのは「直す」で） */
async function pfReread(ks) {
  const b = currentBook();
  if (!b || PF.busy) return;
  const hs = ks.map((k) => PF.issues[k]).filter(pfRereadable);
  if (!hs.length) return;
  PF.busy = true;
  pfButtons();
  pfMsg(`読み直しています…（${hs.length}行）`);
  try {
    if (currentView === "edit" && !(await flushSave())) {
      pfMsg("今のページを保存できなかったので、読み直しませんでした", "err");
      return;
    }
    const short = hs.filter((h) => h.kind === "short");
    const reads = hs.filter((h) => h.kind !== "short").flatMap((h) => h.reads);
    const res = short.length ? await invoke("proof_reread", { dir: b.dir, items: short.map((h) => [h.id, h.line]) }) : [];
    if (reads.length) await invoke("proof_reread_brackets", { dir: b.dir, items: reads });
    const keys = hs.map(pfRereadKey);
    for (const h of hs) {
      const r = res.find((r) => r.id === h.id && r.line === h.line) || { fixes: [], good: 0 };
      PF.reread.set(pfRereadKey(h), { fixes: r.fixes, good: r.good });
    }
    PF.busy = false;
    await pfRun();
    // 括弧の候補の有無は、調べ直したときに分かる
    const good = keys.filter((x) => PF.reread.get(x).good).length;
    pfMsg(`${hs.length}か所を読み直しました。${good}か所に候補（読み落としのない読み・抜けた括弧）が見つかりました。画像と見比べて直してください（チェックの付いた所は「選んだ所を直す」）`);
  } catch (e) {
    pfMsg(String(e), "err");
  } finally {
    PF.busy = false;
    pfButtons();
  }
}

// 読み直しの進み具合（1ページ読むごと）
listen("proof-reread-progress", (ev) => {
  const { done, total } = ev.payload || {};
  if (PF.busy && total) pfMsg(`読み直しています…（${done}／${total}ページ）`);
});

// ───────── 画像で調べる（ページの順・パ行とバ行・「・」の抜け） ─────────

/** ボタンの表示：まだ調べていないページの数・途中なら進み具合（押すとやめる） */
async function pfImgButton() {
  const b = currentBook();
  const btn = $("pf-img");
  if (!b) return;
  if (PF.img) {
    const here = PF.img.dir === b.dir;
    btn.disabled = !here;
    btn.textContent = here ? `やめる（${PF.img.done}／${PF.img.total}ページ）` : "ほかの本を調べています";
    return;
  }
  const n = await invoke("proof_image_todo", { dir: b.dir }).catch(() => 0);
  if (PF.img || currentBook()?.dir !== b.dir) return;
  btn.disabled = !n;
  btn.textContent = n ? `画像で調べる（${n}ページ）` : "画像で調べ済み";
}

/** まだ調べていないページの画像を調べる。時間がかかるので、その間も校正や編集を続けられる */
async function pfImgCheck() {
  const b = currentBook();
  if (!b) return;
  if (PF.img) {
    $("pf-img").disabled = true;
    await invoke("proof_image_stop");
    return;
  }
  PF.img = { dir: b.dir, done: 0, total: 0 };
  $("pf-img").textContent = "画像で調べています…";
  let msg,
    cls = "";
  try {
    if (currentView === "edit" && !(await flushSave())) throw "今のページを保存できなかったので、調べられません";
    const r = await invoke("proof_image_check", { dir: b.dir });
    msg =
      `${r.pages}ページを画像で調べました。` +
      (r.errors ? `${r.errors}ページは画像を読めませんでした。` : "") +
      (r.left > r.errors ? `あと${r.left}ページ残っています。` : "");
  } catch (e) {
    msg = String(e);
    cls = "err";
  }
  PF.img = null;
  if (currentBook()?.dir !== b.dir || !$("dlg-proof").open) return;
  if (!PF.busy) await pfRun();
  else pfImgButton();
  const n = PF.issues.filter((h) => ["pb", "order", "dot"].includes(h.kind)).length;
  pfMsg(cls ? msg : `${msg}「・の抜け」「パ行・バ行」「ページの順」は${n}か所です`, cls);
}

listen("proof-image-progress", (ev) => {
  if (!PF.img || ev.payload?.dir !== PF.img.dir) return;
  Object.assign(PF.img, ev.payload);
  if (!$("pf-img").disabled) pfImgButton();
});

/** 「これは正しい」にする（ok が false なら外す） */
async function pfAccept(ks, ok) {
  const b = currentBook();
  if (!b || PF.busy) return;
  const items = ks
    .map((k) => PF.issues[k])
    .filter((h) => h.ok !== ok && !h.group_ok)
    .map((h) => ({ id: h.id, key: h.key }));
  if (!items.length) return;
  await pfDo(async () => {
    const pages = await invoke("proof_accept", { dir: b.dir, items, ok });
    return [pages, ok ? `${items.length}か所を「正しい」にしました。次から出ません。` : `${items.length}か所の「正しい」を外しました。`, ""];
  });
}

/** 語のまとまりを「この本ではどちらでもよい」にする（ok が false なら外す）。project.json に覚える */
async function pfAcceptGroup(group, ok) {
  const b = currentBook();
  if (!b || PF.busy) return;
  await pfDo(async () => {
    await invoke("proof_accept_group", { dir: b.dir, group, ok });
    const word = group.replace(/^[^|]*\|/, "");
    return [[], ok ? `「${word}」は、この本ではどちらでもよいことにしました。` : `「${word}」の「どちらでもよい」を外しました。`, ""];
  });
}

/** 直す・正しいの共通：開いているページを保存してから行い、画面を新しくして調べ直す */
async function pfDo(fn) {
  PF.busy = true;
  pfButtons();
  try {
    if (currentView === "edit" && !(await flushSave())) {
      pfMsg("今のページを保存できなかったので、変えませんでした", "err");
      return;
    }
    const [pages, msg, cls] = await fn();
    await srRefreshViews(pages);
    PF.busy = false;
    await pfRun();
    pfMsg(msg, cls);
  } catch (e) {
    pfMsg(String(e), "err");
  } finally {
    PF.busy = false;
    pfButtons();
  }
}

/** その箇所のページを対照編集で開き、行を選ぶ */
/** 箇所を押した：対照編集へ。帯の「校正に戻る」でこの一覧へ、‹ › で一覧を開かずに前後の箇所へ */
async function pfOpen(k) {
  const vis = pfVisible();
  $("dlg-proof").close();
  await window.trailStart("校正", vis.map((j) => PF.issues[j]), vis.indexOf(k), (h) => {
    PF.focus = h;
    window.openProof();
  });
}

$("pf-all").onclick = () => {
  const vis = pfVisible();
  const all = vis.every((k) => PF.checked.has(k));
  for (const k of vis) {
    if (all) PF.checked.delete(k);
    else PF.checked.add(k);
  }
  pfRender();
};
$("pf-reread-sel").onclick = () => pfReread([...PF.checked].filter((k) => !PF.off.has(PF.issues[k].kind)));
$("pf-fix-sel").onclick = () => pfFix([...PF.checked].filter((k) => !PF.off.has(PF.issues[k].kind)));
$("pf-ok-sel").onclick = () => pfAccept([...PF.checked].filter((k) => !PF.off.has(PF.issues[k].kind)), true);
$("pf-run").onclick = () => pfRun();
$("pf-img").onclick = () => pfImgCheck();
$("pf-todo").onchange = () => pfRun();
$("pf-withok").onchange = () => pfRun();
$("pf-close").onclick = () => $("dlg-proof").close();
$("btn-book-proof").onclick = () => window.openProof();
