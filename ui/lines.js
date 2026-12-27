// 行の決まり（Mac 版と Android 版で共有。2026-11-27）：行のつながり（joins）・ルビの入れ方・数行の選択など。
// どちらの版の editor.js にもある ED（ED.page・ED.sel・ED.anchor・ED.lastIdx・ED.lastSaved）を使う。画面には触らない。
// ui/ が元で、Android 版へはビルドの前に mobile/ui/ へ写す（aozora.js と同じ。mobile の tauri.conf.json）。

/** 本文に入れない行の役割（図の中の字・扉の飾りなど）。書き出し・校正・検索に出ない */
const IGNORED = "無視";

/** 役割 → 画面の色分けの名前 */
function roleClass(r) {
  return r === "本文" ? "body" : r === "見出し" ? "head" : r === "割注" ? "wari" : r === IGNORED ? "skip" : "other";
}

// ───────── 行のつながり（joins） ─────────

/** 柱・ノンブル・無視の行（つながり・範囲の注記の対象にしない） */
function isSkipped(l) {
  return l.role === "柱" || l.role === "ノンブル" || l.role === IGNORED;
}
/** ページの最後の行（柱・ノンブルを除く）。この行の joins は continues と同じ */
function lastTextIdx() {
  const ls = ED.page.lines;
  for (let i = ls.length - 1; i >= 0; i--) if (!isSkipped(ls[i])) return i;
  return -1;
}
/** 割注（段階7）の前の行と割注の行どうしは、joins に関わらず必ずつなぐ（書き出しも同じ） */
function forcedJoin(i) {
  const ls = ED.page.lines;
  for (let k = i + 1; k < ls.length; k++) if (!isSkipped(ls[k])) return ls[k].role === "割注";
  return false;
}
/** この行のあとで改行するか（柱・ノンブルは対象外） */
function breaksAfter(i) {
  const l = ED.page.lines[i];
  return !isSkipped(l) && !l.joins && !forcedJoin(i);
}
/** 最後の行の joins を continues にそろえる。役割の変更で最後の行が入れ替わったら、
 *  前に最後だった行は元の値に戻す（一時的に最後になった行の値を上書きしたままにしない） */
function syncLastJoin() {
  const ls = ED.page.lines;
  const k = lastTextIdx();
  if (k !== ED.lastIdx) {
    if (ED.lastIdx >= 0 && ls[ED.lastIdx] && ED.lastSaved !== undefined) ls[ED.lastIdx].joins = ED.lastSaved;
    ED.lastSaved = k >= 0 ? ls[k].joins : undefined;
    ED.lastIdx = k;
  }
  if (k >= 0) ls[k].joins = !!ED.page.continues;
}
/** 次の行（柱・ノンブルを除く）が地付き・字上げの注記で始まるか。つなぐと「文字列の末尾」の形になる（段階7） */
const END_HEAD_RE = /^［＃(?:地付き|地から[０-９0-9]+字上げ)］/;
function endTailNext(i) {
  const ls = ED.page.lines;
  for (let k = i + 1; k < ls.length; k++) if (!isSkipped(ls[k])) return ls[k].role === ls[i].role && END_HEAD_RE.test(ls[k].text);
  return false;
}

// ───────── ルビ ─────────

function isKanji(c) {
  return /[一-鿿㐀-䶿豈-﫿々〆〇ヶ]|[\uD840-\uD87F][\uDC00-\uDFFF]/.test(c);
}
/** 青空文庫形式の注記（前の文字が漢字なら ｜ を付ける。ruby.rs の notation と同じ） */
function rubyNotation(prev, base, text) {
  // 前の文字が異体字セレクタ（IVS）なら、その前は漢字とみなす
  const bar = (prev && (isKanji(prev) || /^[\uFE00-\uFE0F\u{E0100}-\u{E01EF}]$/u.test(prev))) || ![...base].every(isKanji);
  return (bar ? "｜" : "") + base + "《" + text + "》";
}
/** 読み取ったルビが、もう本文に入っているか */
function rubyInText(l, r) {
  return l.text.includes(r.base + "《" + r.text + "》");
}
/** 読み取ったルビを本文に入れる。親文字の出現のうち、注記が付いておらず推定位置に近いものを選ぶ */
function insertRubyInto(l, r) {
  if (rubyInText(l, r)) return false;
  const chars = [...l.text];
  const base = [...r.base];
  let best = -1;
  for (let i = 0; i + base.length <= chars.length; i++) {
    if (chars.slice(i, i + base.length).join("") !== r.base) continue;
    if (chars[i + base.length] === "《") continue;
    if (best < 0 || Math.abs(i - r.at) < Math.abs(best - r.at)) best = i;
  }
  if (best < 0) return false;
  chars.splice(best, base.length, ...rubyNotation(chars[best - 1], r.base, r.text));
  l.text = chars.join("");
  return true;
}

// ───────── 数行の選択（段階7。範囲の注記を入れるため） ─────────

/** 選んでいる行の範囲 [a, b]（1行だけなら a＝b）。行を選んでいなければ null */
function selRange() {
  if (!ED.page || ED.sel < 0) return null;
  if (ED.anchor == null) return [ED.sel, ED.sel];
  return [Math.min(ED.anchor, ED.sel), Math.max(ED.anchor, ED.sel)];
}
/** 行 i が、数行の選択の中にあるか（1行だけ選んでいるときは false） */
function inRange(i) {
  const r = ED.anchor != null && ED.anchor !== ED.sel ? selRange() : null;
  return !!r && i >= r[0] && i <= r[1];
}

// ───────── 保存 ─────────

/** 画面だけで使う項目（_o・_cands・_base など、_ で始まるもの）を除いた行 */
function plainLine(l) {
  const o = {};
  for (const [k, v] of Object.entries(l)) if (!k.startsWith("_")) o[k] = v;
  return o;
}
