// Mac 版と Android 版で同じ、小さな道具とページの保存（ui/ が元で、ビルドの前に mobile/ui/ へ写す）。
// 版ごとの側で決めておくもの：$・invoke・currentBook（開いている本）・updatePageSummary・loadPageAt・lineGroup、
// 対照編集の状態 ED、画像のページの表示 renderPicture、保存の様子の表示 setSaveState、保存できなかったときの知らせ saveFailed。
// どれも関数の中でだけ使うので、このファイルは先に読み込んでよい

const AUTOSAVE_MS = 1500;
const SVGNS = "http://www.w3.org/2000/svg";

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function svgEl(tag, attrs) {
  const e = document.createElementNS(SVGNS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}

/** innerHTML に入れる文字 */
function srEsc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

/** 本の画像のURL（kind は "full" か "thumb"）。独自の形のURLは、Android と Windows では http://tbimg.localhost/… になる */
function imageUrl(path, kind = "full") {
  const base = /Android|Windows/.test(navigator.userAgent) ? "http://tbimg.localhost/" : "tbimg://localhost/";
  return base + kind + "/" + encodeURIComponent(path);
}

/** 校正で1字を大きく並べるとき：画像の、その字のまわり（縦横とも字の1.4〜2倍）の枠 [x, y, 幅, 高さ] と、1字の大きさ。
 *  位置は、行の枠を画像にある字（注記・ルビ・｜・空白を除く）の数で割った見当（scripts/check_image.py と同じ） */
function pbPlace(h) {
  if (h.area) return { box: h.area, em: Math.min(h.area[2], h.area[3]) / 1.4 }; // 位置を core で決めたもの（読み直しの違い）
  const count = (cs) => Array.from(cs.join("").replace(/［＃[^］]*］|《[^》]*》|[｜\s]/g, "")).length;
  const cs = Array.from(h.text);
  const [x, y, w, ht] = h.box;
  const vertical = ht >= w;
  const unit = (vertical ? ht : w) / Math.max(1, count(cs));
  const mid = unit * (count(cs.slice(0, h.start)) + 0.5);
  const em = Math.max(vertical ? w : ht, unit);
  return vertical ? { box: [x + w / 2 - em * 0.7, y + mid - em, em * 1.4, em * 2], em } : { box: [x + mid - em, y + ht / 2 - em * 0.7, em * 2, em * 1.4], em };
}

/** 校正の箇所を、選んだ候補で直す所：抜けた括弧は、読み直して見つけた所（別の行のこともある）。ほかはその箇所 */
function pfTarget(h, choice) {
  const p = (h.places || [])[choice || 0];
  return p ? { ...p, to: p.fixes[0], place: true } : { ...h, to: h.fixes[choice || 0] };
}

/** 候補のボタンに出す文字。字下げの注記は、字数だけを短く（［＃ここから２字下げ］ → ２字下げ）。長い文は頭だけ */
function pfLabel(h, f) {
  if (h.kind === "indent") return f.replace(/^［＃(?:ここから)?|］$/g, "");
  if (h.kind === "differ" && f.length > 10) return `「${f.slice(0, 8)}」から${f.length}字`;
  return f === "" ? "（消す）" : f;
}

/** 前後の文の、色を付ける所：つなぐ所は「⏎」、字を足すだけの所は足す字、ほかは今の字 */
function pfMark(h) {
  if (h.join) return "⏎";
  if (!h.fixes.length) return h.matched;
  return h.kind === "dot" || (h.kind === "differ" && !h.matched.trim()) ? h.fixes[0] : h.matched;
}

/** 幅がいる切り抜き（ないときは null）：1字どうしの違いは大きく並べ、字下げ・読み直しの違いは h.area を1枚で。max：字下げの長い辺（px） */
function pfPicture(h, obs, max) {
  if (h.kind === "pb" || (h.kind === "differ" && h.fixes.length && [...h.matched.trim()].length === 1 && [...h.fixes[0]].length === 1)) return pbCompare(h, obs);
  if (!h.area) return null;
  // 読み直しの違いは、字が読める大きさ（1字22pxほど）で。長い抜けは420pxまで
  const [w, ht] = [h.area[2], h.area[3]];
  return pfArea(h, obs, h.kind === "differ" ? Math.min((Math.max(w, ht) / Math.min(w, ht)) * 40, 420) : max);
}

/** h.area を1枚で出す（字下げのまとまりは、隣の行と見比べられるように、行の頭のまわり）。max：長い辺（px） */
function pfArea(h, obs, max) {
  const [x, y, w, ht] = h.area;
  const sc = Math.min(max / Math.max(w, ht), 2);
  const d = el("div", "sr-crop");
  d.style.width = `${Math.round(w * sc)}px`;
  d.style.height = `${Math.round(ht * sc)}px`;
  d.style.backgroundSize = `${h.size[0] * sc}px ${h.size[1] * sc}px`;
  d.style.backgroundPosition = `${-x * sc}px ${-y * sc}px`;
  d.dataset.src = imageUrl(h.image, "full");
  obs.observe(d);
  return d;
}

/** 抜けた記号を足す所の、前後の文（足す記号に色を付ける） */
function pfPlaceText(p) {
  const d = el("div", "sr-ctx");
  d.append(`${p.line + 1}行目：${p.before}`, el("mark", "", p.fixes[0]), p.after);
  return d;
}

/** 濁点と半濁点を見分けられるように、画像の字・今の字・候補の字を大きく並べる（obs：見えてから画像を読み込む） */
function pbCompare(h, obs) {
  const EM = 80; // 1字の大きさ（px）
  const { box, em } = pbPlace(h);
  const sc = EM / em;
  const img = el("div", "pb-img");
  img.style.width = `${Math.round(box[2] * sc)}px`;
  img.style.height = `${Math.round(box[3] * sc)}px`;
  img.style.backgroundSize = `${h.size[0] * sc}px ${h.size[1] * sc}px`;
  img.style.backgroundPosition = `${-box[0] * sc}px ${-box[1] * sc}px`;
  img.dataset.src = imageUrl(h.image, "full");
  obs.observe(img);
  const item = (label, body) => {
    const d = el("div", "pb-item");
    d.append(el("div", "pb-label", label), body);
    return d;
  };
  const wrap = el("div", "pb-cmp");
  wrap.append(item("画像", img), item("今の字", el("div", "pb-char", h.matched)), item("候補", el("div", "pb-char", h.fixes[0])));
  return wrap;
}

/** 自信度の低い行か（手で足した枠と、無視の行は数えない） */
function isLow(l) {
  return !l.hand && l.role !== IGNORED && l.conf < (currentBook()?.low_conf ?? 0.9);
}

/** 画像の上の、i 行目の枠を描き直す */
function refreshLineSvg(i) {
  const old = $("ed-svg").querySelector(`g[data-i="${i}"]`);
  if (old) old.replaceWith(lineGroup(i));
}

/** 直している途中のページを保存してから、i 番目のページへ */
async function gotoPage(i) {
  const b = currentBook();
  if (!b || i < 0 || i >= b.pages.length) return;
  if (!(await flushSave())) return;
  await loadPageAt(i);
}

/** このページを「画像のページ」（文字を書き出し・校正・検索に使わない）にする・やめる。行はそのまま残る。
 *  確かめる文字がないので確認済みにし、やめたら元の状態に戻す（開き直したあとなら未確認に） */
function setPicture(on) {
  const p = ED.page;
  if (!p || !!p.picture === on) return;
  p.picture = on;
  const before = ED.picBefore;
  ED.picBefore = on ? p.status : null;
  p.status = on ? "確認済み" : before || "未確認";
  renderPicture();
  markDirty();
}

// ───────── ページの保存 ─────────

/** 画面で直している内容（保存とプレビューで共通） */
function currentEdit() {
  const p = ED.page;
  return {
    status: p.status,
    continues: !!p.continues,
    // src：画面の各行がファイルの何行目か（行の入れ替え・枠の編集。新しい行は null）。
    // base：枠を手で直した行の中身（段階9。frames.js）。joins が null なら Rust 側で自動判定
    lines: p.lines.map((l) => ({
      src: l._o ?? null,
      ...(l._was && l._o != null ? { was: l._was } : {}),
      ...(l._base ? { base: plainLine(l) } : {}),
      text: l.text,
      role: l.role,
      indent: !!l.indent,
      joins: l.joins == null ? null : !!l.joins,
      flag: l.flag ?? null,
      blank: l.blank || 0, // この後の空行（段階10②）
    })),
    reocr: p.reocr ?? null, // 「OCRし直す」の印（2026-11-14）
    picture: !!p.picture, // 画像のページ
    ...(p._marks ? { marks: p.marks } : {}), // 読まない領域を行にしたとき（段階9）
  };
}

/** 未保存の変更があれば保存する。成功（または変更なし）なら true */
async function flushSave() {
  clearTimeout(ED.timer);
  if (ED.saving) await ED.saving;
  if (!ED.page || !ED.dirty) return true;
  if (ED.locked) {
    // OCRし直している間（Mac）は保存しない（ファイルは作り直される）
    ED.dirty = false;
    return true;
  }
  const b = currentBook();
  const id = b.pages[ED.idx].id;
  const edit = currentEdit();
  const sent = ED.page.lines.slice();
  const sentMarks = ED.page._marks;
  ED.dirty = false; // 保存中の入力は、あとでもう一度保存する
  setSaveState("保存中…");
  let ok = true;
  ED.saving = (async () => {
    try {
      const summary = await invoke("save_page", { dir: b.dir, id, edit });
      // ファイルは送った並びになったので、各行の「ファイルの何行目か」を付け直す
      if (ED.page && b.pages[ED.idx]?.id === id) {
        sent.forEach((l, k) => {
          l._o = k;
          l._was = l.box.slice();
          delete l._base;
        });
        if (sentMarks) delete ED.page._marks;
      }
      updatePageSummary(summary);
      if (!ED.dirty) setSaveState("保存済み", "ok");
    } catch (e) {
      ok = false;
      ED.dirty = true;
      saveFailed(e);
    }
  })();
  await ED.saving;
  ED.saving = null;
  if (ok && ED.dirty) return flushSave();
  return ok;
}
