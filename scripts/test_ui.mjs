// 画面で共有する JavaScript（ui/aozora.js・annot_core.js・lines.js・common.js・frames_core.js）の動きを確かめる。Node だけで動く。
//   node scripts/test_ui.mjs
// 見ること：注記が選んだ位置だけに入るか、プレビューで本文・読みが消えたり重なったりしないか、
// 保存と枠の操作で、行の対応（src・base）が正しく送られるか。
// 文法や名前の重なりは check_ui.mjs、見た目（位置・大きさ）はここでは見ない。文はどれも作り物。

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const src = ["aozora.js", "annot_core.js", "lines.js"].map((f) => readFileSync(new URL(`../ui/${f}`, import.meta.url), "utf8")).join("\n;\n");
const { AZ, RANGES, WRAPS, annotEdit, rangeEdit, rangeCaretEdit, insertRubyInto, isSkipped } = runInNewContext(
  `${src}\n;({ AZ, RANGES, WRAPS, annotEdit, rangeEdit, rangeCaretEdit, insertRubyInto, isSkipped })`
);

const IVS = "\u{E0100}";
/** 段落（行の並び）を描いた HTML */
const html = (...lines) => new AZ.Renderer().paragraph(lines).join("");
/** HTML の見えている本文（読み・灰色の注記を除く） */
const base = (h) => h.replace(/<rt>.*?<\/rt>/g, "").replace(/<span class="an">.*?<\/span>/g, "").replace(/<[^>]*>/g, "");
/** HTML の読みの並び */
const readings = (h) => [...h.matchAll(/<rt>(.*?)<\/rt>/g)].map((m) => m[1]);
/** 注記を入れたあとの文字列 */
const put = (v, r) => v.slice(0, r.from) + r.text + v.slice(r.to);

/** 描いた結果が、本文 text・読み rs で、印の文字・割れた字・閉じ忘れがないこと */
function keeps(lines, text, rs = []) {
  const h = html(...[lines].flat());
  assert.equal(base(h), text, h);
  assert.deepEqual(readings(h), rs, h);
  assert.ok(h.isWellFormed(), "字が半分に割れている");
  assert.doesNotMatch(h, /[\u0001-\u0008]/, "内部の印が残っている");
  for (const t of ["span", "ruby"]) assert.equal(h.split(`<${t}`).length, h.split(`</${t}>`).length, `${t} の閉じ忘れ`);
  return h;
}

// ───────── 注記を入れる位置 ─────────

test("同じ語が並んでいても、選んだ所だけに入る", () => {
  const v = "山と山と山";
  for (const [kind, [open, close]] of Object.entries(WRAPS)) {
    const r = annotEdit(kind, 1, v, 2, 3);
    assert.equal(put(v, r), `山と${open}山${close}と山`, kind);
  }
  assert.equal(put(v, annotEdit("ruby", 1, v, 2, 3)), "山と｜山《》と山");
});

test("補助面の漢字・IVS・結合文字・絵文字の前後でも、位置がずれない", () => {
  for (const c of ["𠮷", "葛" + IVS, "か\u3099", "👨‍👩‍👧"]) {
    const v = `前${c}中${c}後`;
    const s = v.lastIndexOf(c);
    const got = put(v, annotEdit("bouten", 1, v, s, s + c.length));
    assert.equal(got, `前${c}中［＃傍点］${c}［＃傍点終わり］後`);
    assert.equal(base(html(got)), v);
  }
});

test("どの注記を入れても、元の文字は並びのまま残る", () => {
  const v = "［＃謎の注記］𠮷野《よしの》の《《括弧》》";
  for (const kind of [...Object.keys(WRAPS), "ruby", "indent", "chitsuki", "chisoroe", "center", "raise", "tailchi", "tailraise", "chap", "pagebreak", "hr", "pagecenter", "warinl"]) {
    for (const [s, e] of [[v.length, v.length], [7, 10]]) {
      const r = annotEdit(kind, 2, v, s, e);
      const sel = v.slice(r.from, r.to);
      assert.ok(r.text.includes(sel), `${kind}：選んだ文字が消えた`);
      assert.ok(r.caret >= 0 && r.caret <= put(v, r).length, `${kind}：カーソルが外に出た`);
    }
  }
  assert.equal(annotEdit("知らない種類", 1, v, 0, 0), null);
});

test("行頭の注記は、同じ所に入れ直すと置き換わる（重ならない）", () => {
  const v = "［＃２字下げ］本文";
  assert.equal(put(v, annotEdit("indent", 3, v, 7, 7)), "［＃３字下げ］本文");
});

test("範囲の注記は、端の柱・ノンブルを避け、ほかの行を変えない", () => {
  const mk = () => [["柱", "柱"], ["一", "本文"], ["二", "本文"], ["三", "本文"], ["12", "ノンブル"]].map(([text, role]) => ({ text, role }));
  for (const kind of Object.keys(RANGES)) {
    const [open, close] = RANGES[kind];
    const ls = mk();
    assert.deepEqual([...rangeEdit(ls, 0, 4, kind, 2, null, isSkipped)], [1, 3]);
    assert.deepEqual(ls.map((l) => l.text), ["柱", open(2) + "一", "二", "三" + close, "12"]);
    // ページをまたぐ範囲：始まりだけ・終わりだけ
    const a = mk(), b = mk();
    rangeEdit(a, 1, 3, kind, 2, "open", isSkipped);
    rangeEdit(b, 1, 3, kind, 2, "close", isSkipped);
    assert.deepEqual(a.map((l) => l.text), ["柱", open(2) + "一", "二", "三", "12"]);
    assert.deepEqual(b.map((l) => l.text), ["柱", "一", "二", "三" + close, "12"]);
    const v = "山と山";
    assert.equal(put(v, rangeCaretEdit(kind, 2, null, v, 2, 3)), "山と" + open(2) + "山" + close);
  }
});

test("読み取ったルビは、位置の近いほうの語に入る", () => {
  const l = { text: "山と山と𠮷" };
  insertRubyInto(l, { base: "山", text: "やま", at: 2 });
  assert.equal(l.text, "山と山《やま》と𠮷");
  insertRubyInto(l, { base: "𠮷", text: "よし", at: 4 });
  assert.equal(l.text, "山と山《やま》と𠮷《よし》");
  // 前の字が漢字（異体字つきも）なら、親文字が広がらないよう ｜ で区切る
  const k = { text: `葛${IVS}城` };
  insertRubyInto(k, { base: "城", text: "じょう", at: 2 });
  assert.equal(k.text, `葛${IVS}｜城《じょう》`);
});

// ───────── プレビュー：本文と読みが残る ─────────

test("ルビ：省略形・｜つき・行またぎ", () => {
  keeps("本漢字《かんじ》の", "本漢字の", ["かんじ"]);
  keeps("お｜母さん《かあさん》", "お母さん", ["かあさん"]);
  keeps(["話は｜遠い昔", "日々《とおいむかしのひび》だ"], "話は遠い昔日々だ", ["とおいむかしのひび"]);
  keeps("𠮷野《よしの》", "𠮷野", ["よしの"]);
});

test("ルビ：IVS つきの漢字も親文字に入る（SoraEPUB と同じ）", () => {
  const h = keeps(`葛${IVS}城《かつらぎ》`, `葛${IVS}城`, ["かつらぎ"]);
  assert.match(h, new RegExp(`<ruby>葛${IVS}城<rt>`));
  keeps(`城葛${IVS}《くず》`, `城葛${IVS}`, ["くず"]);
});

test("ルビ：左右の両方・「ママ」の注記", () => {
  keeps("漢字［＃「漢字」の左に「よみ」のルビ］", "漢字", ["よみ"]);
  keeps("漢字《かんじ》［＃「漢字」の左に「よみ」のルビ］だ", "漢字だ", ["かんじ", "よみ"]);
  keeps("｜お母さん《かあさん》［＃「お母さん」の左に「ハハ」のルビ］", "お母さん", ["かあさん", "ハハ"]);
  keeps("漢字《かんじ》［＃「漢字」に「ママ」の注記］", "漢字", ["かんじ", "ママ"]);
  keeps("漢字《かんじ》［＃「漢字」の左に「よみ」のルビ］［＃「漢字」に傍点］", "漢字", ["かんじ", "よみ"]);
  keeps(["漢字《かんじ》", "［＃「漢字」の左に「よみ」のルビ］だ"], "漢字だ", ["かんじ", "よみ"]);
  keeps(["｜お母", "さん《かあさん》［＃「お母さん」の左に「ハハ」のルビ］だ"], "お母さんだ", ["かあさん", "ハハ"]);
});

test("左のルビの対象が親文字と合わないときは、注記を残す（本文は変えない）", () => {
  for (const t of ["大漢字《だいかんじ》［＃「漢字」の左に「よみ」のルビ］", "山《やま》川［＃「山川」の左に「よみ」のルビ］"]) {
    const h = html(t);
    assert.match(h, /<span class="an">［＃「.+?」の左に「よみ」のルビ］<\/span>/);
    assert.equal(base(h), t.replace(/《.*?》|［＃.*?］/g, ""));
  }
});

test("ルビと飾りが重なっても、注記の文字が漏れない", () => {
  const clean = (t, text, rs) => assert.doesNotMatch(keeps(t, text, rs), /［＃/);
  clean("［＃太字］［＃傍点］漢字《かんじ》［＃傍点終わり］［＃太字終わり］", "漢字", ["かんじ"]);
  clean("漢字《かんじ》［＃「漢字」に傍点］", "漢字", ["かんじ"]);
  clean("｜12《じゅうに》［＃「12」は縦中横］月", "12月", ["じゅうに"]);
  clean("｜お母さん《かあさん》［＃「お母さん」に傍線］", "お母さん", ["かあさん"]);
  clean("｜お母さん《かあさん》［＃「母さん」に傍点］", "お母さん", ["かあさん"]);
  clean("｜お［＃傍点］母さん［＃傍点終わり］《かあさん》", "お母さん", ["かあさん"]);
  clean("｜12《じゅうに》［＃「12」の左に傍線］", "12", ["じゅうに"]);
  clean("｜※［＃「てへん＋劣」、U+6318］《れつ》", "挘", ["れつ"]);
});

test("「X」に傍点 は、すぐ前の X だけにかかる", () => {
  assert.equal(html("山と山［＃「山」に傍点］と山"), '山と<span class="em-sesame">山</span>と山');
  assert.equal(html(`葛${IVS}《﹅》`), `<span class="em-sesame">葛${IVS}</span>`);
});

test("割り注：［＃改行］なしで半分に折っても、字・ルビが割れない", () => {
  const w = (t) => `前［＃割り注］${t}［＃割り注終わり］後`;
  keeps(w("a𠮷b"), "前a𠮷b後");
  keeps(w(`葛${IVS}城`), `前葛${IVS}城後`);
  keeps(w("かか\u3099き"), "前かか\u3099き後");
  keeps(w("ab｜cdef《し》"), "前abcdef後", ["し"]);
  keeps(w("あ𠮷野家《よしのや》"), "前あ𠮷野家後", ["よしのや"]);
  assert.match(html(w("右の行左の行")), /<span class="wr">右の行<\/span><span class="wr">左の行<\/span>/);
  assert.match(html(w("右［＃改行］左の行")), /<span class="wr">右<\/span><span class="wr">左の行<\/span>/);
});

test("知らない注記・閉じていない記号・《《括弧》》・外字を捨てない", () => {
  assert.match(html("A［＃謎の注記］B"), /A<span class="an">［＃謎の注記］<\/span>B/);
  assert.equal(html("《《括弧》》"), "《括弧》");
  for (const t of ["閉じない［＃注記", "閉じない《よみ", "｜だけ", "よみ》だけ"]) assert.equal(html(t), t);
  assert.match(html("※［＃「説明だけ」］"), /〓/);
  assert.match(html("※［＃「説明だけ」］"), /説明だけ/);
  keeps("<b>&amp;", "&lt;b&gt;&amp;amp;");
});

test("入力欄の色分けは、文字の並びを変えない", () => {
  const t = `｜葛${IVS}城《かつらぎ》※［＃「てへん＋劣」、U+6318］［＃傍点］𠮷［＃傍点終わり］《《括弧》》［＃閉じない`;
  assert.equal(AZ.highlight(t).replace(/<[^>]*>/g, ""), t);
});

// ───────── 保存と枠の操作（common.js・frames_core.js） ─────────

/** 画面の代わり：3行のページを開いた状態。save_page に送られたものを saved に残す */
function editor({ failSave = false } = {}) {
  const line = (n, x) => ({ box: [x, 0, 20, 100], ocr: n, text: n, conf: 0.99, role: "本文", indent: false, joins: true, _o: 0, _was: [x, 0, 20, 100] });
  const lines = [line("一", 80), line("二", 50), line("三", 20)];
  lines.forEach((l, k) => (l._o = k));
  const saved = [];
  const said = [];
  const state = { failSave };
  const code = ["lines.js", "common.js", "frames_core.js"].map((f) => readFileSync(new URL(`../ui/${f}`, import.meta.url), "utf8")).join("\n;\n");
  const invoke = async (cmd, a) => {
    a = JSON.parse(JSON.stringify(a));
    if (cmd === "save_page") {
      if (state.failSave) throw "書けない";
      saved.push(a.edit);
      return { id: a.id };
    }
    // frame_op：core/src/frames.rs の代わり（形だけ）
    const nl = (t) => ({ ...line(t, 0), box: a.op.box || [0, 0, 9, 9], joins: null, _o: undefined, _was: undefined });
    return a.op.op === "add" ? { at: 1, lines: [nl("")] } : a.op.op === "split" ? { lines: [nl("前"), nl("後")] } : { lines: [nl("まとめ")] };
  };
  const ED = { idx: 0, sel: 0, anchor: null, dirty: false, saving: null, size: [100, 100], page: { status: "未確認", continues: false, lines, marks: [{ box: [1, 1, 9, 9], role: "柱" }, { box: [1, 1, 9, 9], role: "ノンブル" }] } };
  const env = {
    ED, invoke, clearTimeout, setTimeout,
    FR: { undo: [], busy: false },
    currentBook: () => ({ dir: "/本", pages: [{ id: "0001" }] }),
    updatePageSummary() {}, setSaveState() {}, renderPicture: () => said.push("画像の表示"), markDirty: () => (ED.dirty = true), saveFailed: (e) => said.push("保存" + e),
    frameBusy() {}, frameReady() {}, frameUndone: () => said.push("取り消し"), frameFailed: (e) => said.push(String(e)),
    frameReload: async (sel) => void (ED.sel = sel),
    frameMark: (l) => ((l._base = true), l),
    frameTextAt: () => null,
    frameDone: (r, read) => said.push([r.msg, [...read]]),
  };
  const f = runInNewContext(`${code}\n;({ flushSave, frameAdd, frameSplit, frameMerge, frameDelete, frameFromMark, frameSetBox, frameUndo, frameDragBox, frameClip, frameCaretAt, frameIgnore, ignoreLine, linesInBox, setPicture, isLow, roleClass })`, env);
  return { ...f, ED, FR: env.FR, saved, said, state, srcs: () => saved.at(-1).lines.map((l) => l.src) };
}

test("枠を足す・分ける・まとめる・消す：ファイルの行との対応を保って保存する", async () => {
  let e = editor();
  await e.frameAdd([40.4, 0, 9.6, 50]);
  assert.deepEqual(e.srcs(), [0, null, 1, 2]);
  assert.deepEqual(e.saved.at(-1).lines[1].base.box, [40, 0, 10, 50]);
  assert.equal(e.saved.at(-1).lines[0].joins, null, "前の行のつながりは判定し直す");
  assert.deepEqual(e.said, [["2行目に足しました。", [1]]]);

  e = editor();
  await e.frameSplit(1, "x", 60);
  assert.deepEqual(e.srcs(), [0, 1, null, 2]);
  assert.deepEqual(e.said.at(-1)[1], [1, 2]);

  e = editor();
  Object.assign(e.ED, { sel: 1, anchor: 0 });
  await e.frameMerge();
  assert.deepEqual(e.srcs(), [0, 2]);

  e = editor();
  e.ED.sel = 2;
  await e.frameDelete();
  assert.deepEqual(e.srcs(), [0, 1]);
  assert.equal(e.ED.sel, 1);
});

test("読まない領域を行にすると、同じ位置の領域もまとめて除く", async () => {
  const e = editor();
  await e.frameFromMark(0);
  assert.equal(e.saved.at(-1).marks.length, 0);
  assert.deepEqual(e.srcs(), [0, null, 1, 2]);
});

test("枠の操作の取り消しで、行と領域が元に戻る", async () => {
  const e = editor();
  await e.frameDelete();
  await e.frameUndo();
  assert.deepEqual(e.saved.at(-1).lines.map((l) => l.text), ["一", "二", "三"]);
  assert.equal(e.saved.at(-1).marks.length, 2);
  assert.equal(e.FR.undo.length, 0);
  assert.equal(e.FR.busy, false);
});

test("ここは無視：囲んだ行をまとめて。前の行のつながりを判定し直し、もう一度で本文に戻る", async () => {
  const e = editor();
  const roles = () => e.saved.at(-1).lines.map((l) => l.role);
  // 枠の真ん中が入っている行だけ（x=50 と x=20 の2行）
  assert.deepEqual([...e.linesInBox([15, 30, 60, 40])], [1, 2]);
  assert.deepEqual([...e.linesInBox([0, 0, 10, 10])], []);
  await e.frameIgnore([1]);
  assert.deepEqual(roles(), ["本文", "無視", "本文"]);
  assert.deepEqual(e.srcs(), [0, 1, 2], "行はそのまま残る");
  assert.equal(e.saved.at(-1).lines[0].joins, null, "前の行のつながりは判定し直す");
  assert.equal(e.roleClass("無視"), "skip");
  assert.equal(e.isLow({ role: "無視", conf: 0.1, text: "あ" }), false);
  // 一部だけ無視のときは、全部を無視に。全部が無視なら、本文に戻す
  await e.frameIgnore([1, 2]);
  assert.deepEqual(roles(), ["本文", "無視", "無視"]);
  await e.frameIgnore([1, 2]);
  assert.deepEqual(roles(), ["本文", "本文", "本文"]);
  await e.frameUndo();
  assert.deepEqual(roles(), ["本文", "無視", "無視"]);
});

test("ここは無視：選んだ範囲の中の行なら範囲ごと、外の行ならその行だけ", async () => {
  const e = editor();
  Object.assign(e.ED, { sel: 1, anchor: 0 });
  await e.ignoreLine(1);
  assert.deepEqual(e.saved.at(-1).lines.map((l) => l.role), ["無視", "無視", "本文"]);
  Object.assign(e.ED, { sel: 1, anchor: 0 });
  await e.ignoreLine(2);
  assert.deepEqual(e.saved.at(-1).lines.map((l) => l.role), ["無視", "無視", "無視"]);
});

test("このページは画像：確認済みになり、やめると行も状態も元に戻る", async () => {
  const e = editor();
  e.ED.picBefore = null;
  e.setPicture(true);
  assert.equal(e.ED.page.status, "確認済み");
  assert.equal(await e.flushSave(), true);
  assert.deepEqual([e.saved.at(-1).picture, e.saved.at(-1).lines.length], [true, 3]);
  e.setPicture(true); // 同じなら何もしない
  assert.equal(e.said.length, 1);
  e.setPicture(false);
  await e.flushSave();
  assert.deepEqual([e.saved.at(-1).picture, e.saved.at(-1).status], [false, "未確認"]);
  // もとから確認済みなら、確認済みのまま
  e.ED.page.status = "確認済み";
  e.setPicture(true);
  e.setPicture(false);
  assert.equal(e.ED.page.status, "確認済み");
  await e.flushSave();
});

test("保存できないときは、直した内容を「未保存」のまま持ち、枠の操作もしない", async () => {
  const e = editor({ failSave: true });
  e.ED.page.lines[0].text = "直した";
  e.ED.dirty = true;
  assert.equal(await e.flushSave(), false);
  assert.equal(e.ED.dirty, true);
  await e.frameDelete();
  assert.equal(e.ED.page.lines.length, 3);
  e.state.failSave = false;
  assert.equal(await e.flushSave(), true);
  assert.equal(e.saved.at(-1).lines[0].text, "直した");
  assert.equal(e.ED.dirty, false);
});

test("枠の座標：ドラッグ・画像の外・小さすぎる枠・分ける文字の位置", () => {
  const e = editor();
  const d = (kind, h) => ({ kind, h, p0: [10, 10], orig: [10, 10, 20, 40] });
  assert.deepEqual([...e.frameDragBox(d("draw"), [4, 30])], [4, 10, 6, 20]);
  assert.deepEqual([...e.frameDragBox(d("move"), [15, 7])], [15, 7, 20, 40]);
  assert.deepEqual([...e.frameDragBox(d("resize", "se"), [15, 20])], [10, 10, 25, 50]);
  assert.deepEqual([...e.frameDragBox(d("resize", "w"), [90, 10])], [24, 10, 6, 40]);
  assert.deepEqual([...e.frameClip([-5, 90, 20, 40], [100, 100])], [0, 90, 15, 10]);
  assert.equal(e.frameClip([97, 0, 50, 50], [100, 100]), null);
  assert.equal(e.frameCaretAt("𠮷野家", 2), 1);
  assert.equal(e.frameCaretAt("𠮷野家", 4), null);
});

test("パ行・バ行の拡大：注記・ルビを数えずに、その字のまわりを切り抜く", () => {
  const { pbPlace } = runInNewContext(`${readFileSync(new URL("../ui/common.js", import.meta.url), "utf8")}\n;({ pbPlace })`);
  const at = (text, box) => {
    const p = pbPlace({ text, box, start: Array.from(text).indexOf("ポ") });
    return [...p.box, p.em].map((n) => Math.round(n));
  };
  // 縦書き：1字20px、4字目の中心は y=170
  assert.deepEqual(at("あのロポットと", [900, 100, 20, 140]), [896, 150, 28, 40, 20]);
  assert.deepEqual(at("｜𠮷《よし》［＃傍点］のロポットと", [900, 100, 20, 140]), [896, 150, 28, 40, 20]);
  // 横書き
  assert.deepEqual(at("あのロポットと", [100, 900, 140, 20]), [150, 896, 40, 28, 20]);
  // 位置を中心部で決めたもの（読み直しの違い）は、それを使う
  const p = pbPlace({ text: "あ", box: [0, 0, 1, 1], start: 0, area: [896, 150, 28, 40] });
  assert.deepEqual([[...p.box], Math.round(p.em)], [[896, 150, 28, 40], 20]);
});

test("校正の「読み直しの違い」：印の字と、候補のボタンの文字", () => {
  const { pfMark, pfLabel } = runInNewContext(`${readFileSync(new URL("../ui/common.js", import.meta.url), "utf8")}\n;({ pfMark, pfLabel })`);
  const mark = (kind, matched, ...fixes) => pfMark({ kind, matched, fixes });
  assert.equal(mark("differ", "", "と先生が答えた。"), "と先生が答えた。"); // 抜けは、足す字を見せる
  assert.equal(mark("differ", "　", "」"), "」"); // 空白も抜けとみる
  assert.equal(mark("differ", "ポ", "ボ"), "ポ");
  assert.equal(mark("differ", "＃"), "＃"); // 候補のない所は、今の字
  assert.equal(mark("dot", "", "・"), "・");
  assert.equal(pfLabel({ kind: "differ" }, "ボ"), "ボ");
  assert.equal(pfLabel({ kind: "differ" }, ""), "（消す）");
  assert.equal(pfLabel({ kind: "differ" }, "一二三四五六七八九十一"), "「一二三四五六七八」から11字");
});
