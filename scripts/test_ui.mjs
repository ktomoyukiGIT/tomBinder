// 画面で共有する JavaScript（ui/aozora.js・annot_core.js・lines.js）の動きを確かめる。Node だけで動く。
//   node scripts/test_ui.mjs
// 見ること：注記が選んだ位置だけに入るか、プレビューで本文・読みが消えたり重なったりしないか。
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
