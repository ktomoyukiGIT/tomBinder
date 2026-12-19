// 青空文庫形式の注記（段階5、仕様書9章）
// ・入力欄の色分け（AZ.highlight）
// ・縦書きの表示（AZ.Renderer：ルビ・傍点・傍線・太字・縦中横・文字の大小・外字・字下げ・地付き・割注など）
// 注記の書き方は SoraEPUB（05_SoraEPUB注記連携仕様.md）が対応しているものに合わせる（もとは egword2epub に合わせていた）。

const AZ = (() => {
  // 漢字1字。すぐ後ろの異体字セレクタ（IVS など）も含める（SoraEPUB のルビの親文字と同じ）
  const KANJI_SRC =
    "(?:[\\u4E00-\\u9FFF\\u3400-\\u4DBF\\uF900-\\uFAFF々〆〇ヶ]|[\\uD840-\\uD87F][\\uDC00-\\uDFFF])(?:[\\uFE00-\\uFE0F]|\\uDB40[\\uDD00-\\uDDEF])?";
  /** 見た目の1字ずつに分ける（補助面の漢字・異体字セレクタ・結合文字を割らない） */
  const clusters = (s) => s.match(/\P{M}\p{M}*|\p{M}+/gu) ?? [];
  const SEP = "\u0001"; // 一片（行）の区切り

  function esc(s) {
    return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  }

  // ───────── 入力欄の色分け ─────────
  // 文字の並びは変えず（入力欄の下に重ねるため）、注記・ルビ・外字の部分だけ span で囲む
  const HL_RE = /(※［＃[^］]*］)|(［＃[^］]*］)|(《《[^》]*》》)|(｜)|(《[^》]*》)/g;
  function highlight(t) {
    let out = "";
    let last = 0;
    t.replace(HL_RE, (m, gaiji, note, title, bar, ruby, off) => {
      out += esc(t.slice(last, off));
      const cls = gaiji ? "hl-gaiji" : note ? "hl-note" : title ? "" : "hl-ruby";
      out += cls ? `<span class="${cls}">${esc(m)}</span>` : esc(m);
      last = off + m.length;
      return m;
    });
    return out + esc(t.slice(last));
  }

  // ───────── 文字飾り ─────────
  const DECOR = {
    傍点: "em-sesame", 白ゴマ傍点: "em-wsesame", 丸傍点: "em-dot", 白丸傍点: "em-wdot",
    黒三角傍点: "em-tri", 白三角傍点: "em-wtri", 二重丸傍点: "em-dcircle", 蛇の目傍点: "em-bull", ばつ傍点: "em-x",
    傍線: "ul", 二重傍線: "ul2", 鎖線: "ul-dot", 破線: "ul-dash", 波線: "ul-wave",
    太字: "b", 斜体: "i", 縦中横: "tcy",
    大見出し: "hd", 中見出し: "hd", 小見出し: "hd",
    // 2026-11-17に追加：上付き・下付き・行右小書き・行左小書き・罫囲み・横組み（行の中）
    上付き小文字: "sup", 下付き小文字: "sub", 行右小書き: "sup", 行左小書き: "sub",
    罫囲み: "kakomi", 横組み: "yoko",
  };
  const ZEN = (s) => s.replace(/[０-９]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0));
  const SIZE_RE = /^([１２３123])段階(小さな|大きな)文字$/;
  /** 注記の中身（「傍点」「１段階小さな文字」など）→ 飾りのクラス。飾りでなければ null */
  function decorClass(key) {
    if (DECOR[key]) return DECOR[key];
    // 左に傍点・左に傍線など（縦書きの左側。2026-11-17）
    if (key.startsWith("左に") && /傍点|傍線|鎖線|破線|波線/.test(key) && DECOR[key.slice(2)]) return DECOR[key.slice(2)] + " left";
    const m = SIZE_RE.exec(key);
    if (m) return (m[2] === "小さな" ? "sz-s" : "sz-l") + ZEN(m[1]);
    return null;
  }
  /** 範囲の終わりの注記（「傍点終わり」「小さな文字終わり」）→ 閉じる飾りを見分ける関数 */
  function closeMatcher(body) {
    if (!body.endsWith("終わり")) return null;
    const key = body.slice(0, -3);
    if (key === "小さな文字") return (c) => c.startsWith("sz-s");
    if (key === "大きな文字") return (c) => c.startsWith("sz-l");
    const c = decorClass(key);
    return c ? (x) => x === c : null;
  }
  function closeKey(key) {
    const m = SIZE_RE.exec(key);
    return m ? m[2] + "文字終わり" : key + "終わり";
  }

  // 傍点などの「点」だけのルビ（たしか《﹅﹅﹅》）は傍点として扱う
  const DOT_RUBY = /^[﹅﹆・●○◎◉▲△×]+$/;
  const DOT_CLASS = { "﹅": "em-sesame", "﹆": "em-wsesame", "・": "em-dot", "●": "em-dot", "○": "em-wdot", "▲": "em-tri", "△": "em-wtri", "◎": "em-dcircle", "◉": "em-bull", "×": "em-x" };

  /** 見えている文字（ルビの読み・｜・注記を除く）と、その元の位置。「X」に傍点 の X を探すため */
  function visibleMap(s) {
    const vis = [];
    const pos = [];
    let i = 0;
    while (i < s.length) {
      if (s.startsWith("［＃", i)) {
        const j = s.indexOf("］", i);
        if (j < 0) break;
        i = j + 1;
      } else if (s[i] === "《") {
        const j = s.indexOf("》", i);
        if (j < 0) break;
        i = j + 1;
        while (s[i] === "》") i++;
      } else if (s[i] === "｜" || s[i] === SEP || (s[i] === "※" && s.startsWith("［＃", i + 1))) {
        i++;
      } else {
        vis.push(s[i]);
        pos.push(i);
        i++;
      }
    }
    return { vis: vis.join(""), pos };
  }

  /** たしか《﹅﹅﹅》（点の数だけ前の文字に傍点）を ｜たしか《﹅﹅﹅》 にする */
  function dotsToBar(s) {
    const re = /《([﹅﹆・●○◎◉▲△×]+)》/g;
    let m;
    while ((m = re.exec(s))) {
      const n = [...m[1]].length;
      const head = clusters(s.slice(0, m.index));
      if (head.length < n) continue;
      const base = head.slice(-n).join("");
      if (/[｜《》［］＃\u0001]/.test(base) || head[head.length - n - 1] === "｜") continue;
      const p = m.index - base.length;
      s = s.slice(0, p) + "｜" + s.slice(p);
      re.lastIndex = m.index + 1 + m[0].length;
    }
    return s;
  }

  /** s の p〜end を open と close で囲む。p が「｜親文字《読み》」の頭なら ｜ の前から囲み、
   *  親文字の途中からなら、終わりを《読み》の前に置く（どちらも、ルビの中に片方だけ入らないように） */
  function wrapRange(s, p, end, open, close) {
    if (s[p - 1] === "｜") p--;
    else if (/｜[^｜《》]*$/.test(s.slice(0, p))) {
      const r = /《[^》]*》[《》\u0001\u0005\u0006]*/.exec(s.slice(p, end));
      if (r && !s.slice(p + r.index + r[0].length, end).includes("《")) end = p + r.index;
    }
    return s.slice(0, p) + open + s.slice(p, end) + close + s.slice(end);
  }

  /** X［＃「X」に傍点］ の形を ［＃傍点］X［＃傍点終わり］ に直す（範囲の形にそろえて描くため） */
  function refsToRanges(s) {
    const re = /［＃「([^」]+)」[にはで]([^］]+)］/g;
    let m;
    while ((m = re.exec(s))) {
      const key = m[2];
      if (!decorClass(key)) continue;
      const { vis, pos } = visibleMap(s.slice(0, m.index));
      if (!vis.endsWith(m[1])) continue;
      const p = pos[vis.length - m[1].length];
      if (p == null) continue;
      const open = `［＃${key}］`;
      const close = `［＃${closeKey(key)}］`;
      s = wrapRange(s.slice(0, m.index), p, m.index, open, close) + s.slice(m.index + m[0].length);
      re.lastIndex = m.index + open.length + close.length;
    }
    return s;
  }

  // 左のルビ・「ママ」などの注記（2026-11-17）。｜X《…》 の読みの頭に印を付けて、ルビとして描く。
  // X にもうルビがあれば、その読みの後ろに並べる（｜X《右》《印＋左》）
  const RUBY_LEFT = "\u0005", RUBY_NOTE = "\u0006";
  const SIDE = `(?:《[${RUBY_LEFT}${RUBY_NOTE}][^》]*》)*`; // 1つ目の読みの後ろに並べたもの
  /** X［＃「X」の左に「よみ」のルビ］・X［＃「X」に「ママ」の注記］・X［＃「X」の左に傍点］ を、描ける形に直す */
  function sideRefs(s) {
    const re = /［＃「([^」]+)」(の左に|に)(?:「([^」]*)」の(ルビ|注記)|([^「］]+))］/g;
    let m;
    while ((m = re.exec(s))) {
      const [all, target, where, reading, what, deco] = m;
      let open, close;
      if (reading != null) {
        if (what === "ルビ" && where !== "の左に") continue; // 右のルビはふつうの《》で書く
        open = "｜";
        close = "《" + (what === "ルビ" ? RUBY_LEFT : RUBY_NOTE + (where === "の左に" ? RUBY_LEFT : "")) + reading + "》";
      } else if (where === "の左に" && decorClass("左に" + deco)) {
        open = `［＃左に${deco}］`;
        close = `［＃左に${deco}終わり］`;
      } else continue;
      const { vis, pos } = visibleMap(s.slice(0, m.index));
      if (!vis.endsWith(target)) continue;
      const p = pos[vis.length - target.length];
      if (p == null) continue;
      const head = s.slice(0, m.index);
      const tail = s.slice(m.index + all.length);
      if (reading == null) s = wrapRange(head, p, m.index, open, close) + tail;
      else {
        const q = pos[vis.length - 1] + 1; // X の終わり
        const ruby = /^\u0001*(?:《[^》]*》)+/.exec(head.slice(q));
        if (head.slice(p, q).includes("《")) continue; // X の途中にルビがある：注記のまま出す
        if (ruby) {
          // 親文字と X がちょうど同じときだけ並べる。違えば注記のまま出す
          const whole = head[p - 1] === "｜" || (!/｜[^｜《》]*$/.test(head.slice(0, p)) && !new RegExp(`(?:${KANJI_SRC})$`).test(head.slice(0, p)));
          if (!whole) continue;
          const r = q + ruby[0].length;
          open = "";
          s = head.slice(0, r) + close + head.slice(r) + tail;
        } else s = head.slice(0, p) + open + head.slice(p, q) + close + head.slice(q) + tail;
      }
      re.lastIndex = m.index + open.length + close.length;
    }
    return s;
  }

  // 返り点（［＃二］［＃レ］など）と訓点送り仮名（［＃（ア）］）
  const KAERI_RE = /^(?:[一二三四上中下甲乙丙丁天地人]?レ?|[一二三四上中下甲乙丙丁天地人])$/;

  /** 外字 ※［＃「説明」、U+6318］ → その文字。符号位置がなければ〓 */
  function gaiji(body) {
    const m = /U\+([0-9A-Fa-f]{4,6})/.exec(body);
    if (m) {
      const cp = parseInt(m[1], 16);
      if (cp > 0 && cp <= 0x10ffff) return `<span class="gj" title="外字：${esc(body)}">${esc(String.fromCodePoint(cp))}</span>`;
    }
    return `<span class="gj none" title="外字（符号位置なし）：${esc(body)}">〓</span>`;
  }

  // ───────── 割注（段階7） ─────────
  // ［＃割り注］右の行［＃改行］左の行［＃割り注終わり］。行（片）をまたいでもよい。
  // 段落の段階で1つの印（\u0002番号\u0003）に置き換え、最初の片で2行の小さな字にして描く
  const WARI_RE = /［＃割り注］([\s\S]*?)［＃割り注終わり］/g;
  const WARI_BREAK = "［＃改行］";

  /** 割注の中身を右の行と左の行に分ける。［＃改行］がなければ、見えている字数の半分で折る */
  function splitWari(inner) {
    const k = inner.indexOf(WARI_BREAK);
    if (k >= 0) return [inner.slice(0, k), inner.slice(k + WARI_BREAK.length).replaceAll(WARI_BREAK, "")];
    const { vis, pos } = visibleMap(inner);
    const cs = clusters(vis);
    if (cs.length < 2) return [inner, ""];
    let cut = pos[cs.slice(0, Math.ceil(cs.length / 2)).join("").length];
    // ルビの親文字の途中で折らない（親文字の漢字の始まりまで戻す）
    const bar = /｜[^｜《》]*$/.exec(inner.slice(0, cut));
    if (bar && /^[^｜《》]*《/.test(inner.slice(cut))) cut = bar.index;
    else if (new RegExp(`^(?:${KANJI_SRC})*《`).test(inner.slice(cut))) {
      cut = new RegExp(`(?:${KANJI_SRC})*$`).exec(inner.slice(0, cut)).index;
    }
    return [inner.slice(0, cut), inner.slice(cut)];
  }

  function wariHtml(inner) {
    const [a, b] = splitWari(inner);
    const r = new Renderer();
    return `<span class="wari" title="割注"><span class="wr">${r.piece(a)}</span><span class="wr">${new Renderer().piece(b)}</span></span>`;
  }

  const TOKEN_RE = new RegExp(
    `\u0002(\\d+)\u0003|(※［＃([^］]*)］)|(［＃([^］]*)］)|《《([^》]*)》》|(?:｜([^｜《》]+)|((?:${KANJI_SRC})+))《([^》]*)》((?:《[\u0005\u0006][^》]*》)*)`,
    "g"
  );

  // ───────── 段落の注記 ─────────
  /** 段落の頭の注記（字下げ・地付き・字上げ・中央揃え）を読み取り、段落の書式にする */
  function paraHead(text) {
    const m = /^［＃([^］]*)］/.exec(text);
    if (!m) return null;
    const b = ZEN(m[1]);
    let r = null;
    let x;
    if ((x = /^(?:天から)?(\d+)字下げ$/.exec(b))) r = { style: `padding-inline-start:${x[1]}em` };
    else if (b === "地付き") r = { cls: "al-end" };
    else if ((x = /^地から(\d+)字上げ$/.exec(b))) r = { cls: "al-end", style: `padding-inline-end:${x[1]}em` };
    else if (b === "中央揃え") r = { cls: "al-center" };
    else if (b === "地付き揃え") r = { cls: "chisoroe" }; // 1行の地付き揃え（2026-11-17）
    else if ((x = /^地付き揃え、(\d+)字詰め$/.exec(b))) r = { cls: "chisoroe", style: `max-inline-size:min(${x[1]}em, calc(100% - 2em))` };
    if (!r) return null;
    r.rest = text.slice(m[0].length);
    r.note = m[0];
    return r;
  }

  /** 範囲の注記（ここから…）の状態。段落ごとに書式を返す */
  class Blocks {
    constructor() {
      this.stack = [];
    }
    /** 一行で置く注記を受け取る。範囲の始まり・終わりなら true */
    take(note) {
      const b = ZEN(note.replace(/^［＃|］$/g, ""));
      if (b.startsWith("ここから")) {
        const parts = b.slice(4).split("、");
        const st = { css: [], cls: "", text: "" };
        for (const p of parts) {
          let x;
          if ((x = /^(?:改行天付き)$/.exec(p))) st.first = 0;
          else if ((x = /^(?:天から)?(\d+)字下げ$/.exec(p))) st.indent = +x[1];
          else if ((x = /^折り返して(\d+)字下げ$/.exec(p))) st.wrap = +x[1];
          else if ((x = /^地から(\d+)字上げ$/.exec(p))) st.css.push(`padding-inline-end:${x[1]}em`), (st.raise = true);
          else if (p === "地付き揃え") st.chisoroe = true; // 段落をまとめる枠で描く（renderParas）
          else if (p === "地付き") st.cls += " al-end";
          else if (p === "中央揃え") st.cls += " al-center";
          else if ((x = /^(\d)段階(小さな|大きな)文字$/.exec(p))) st.cls += ` sz-${x[2] === "小さな" ? "s" : "l"}${x[1]}`;
          // 2026-11-17に追加：字詰め・罫囲み・横組み・太字・斜体（範囲）
          else if ((x = /^(\d+)字詰め$/.exec(p))) st.css.push(`max-inline-size:${x[1]}em`);
          else if (p === "罫囲み") (st.cls += " blk-kakomi"), (st.kakomi = true);
          else if (p === "横組み") st.cls += " blk-yoko";
          else if (p === "太字") st.cls += " b";
          else if (p === "斜体") st.cls += " i";
        }
        // 字上げだけの指定（ここから地から２字上げ）は各行を地から字上げ（青空文庫の「字上げ」）。字下げと組み合わせたものは行末側のあき（SoraEPUB の読点連結と同じ）
        if (st.raise && st.indent == null && st.wrap == null && st.first == null && !st.cls.includes("al-")) st.cls += " al-end";
        this.stack.push(st);
        return true;
      }
      if (b.startsWith("ここで") && b.endsWith("終わり")) {
        this.closed = this.stack.pop();
        return true;
      }
      return false;
    }
    /** 今の範囲の書式（{cls, style}） */
    current() {
      let cls = "";
      const css = [];
      let ind = null, wrap = null, first = null;
      for (const s of this.stack) {
        cls += s.cls;
        // 罫囲みの最初の段落（右の罫）
        if (s.kakomi && !s.used) cls += " blk-first";
        s.used = true;
        css.push(...s.css);
        if (s.indent != null) ind = (ind || 0) + s.indent;
        if (s.wrap != null) wrap = s.wrap;
        if (s.first != null) first = s.first;
      }
      if (wrap != null) {
        // 折り返しの字下げ：段落全体を wrap 字下げ、一行目だけ ind（改行天付きなら0）に
        const f = first != null ? first : ind || 0;
        css.push(`padding-inline-start:${wrap}em`, `text-indent:${f - wrap}em`);
      } else if (ind != null) {
        css.push(`padding-inline-start:${ind}em`);
      }
      return { cls: cls.trim(), style: css.join(";") };
    }
  }

  /** 地付き・字上げの注記（行の途中に置くと「文字列の末尾」の形）→ { up: 上げる字数 }。違えば null */
  function endNote(body) {
    const b = ZEN(body);
    if (b === "地付き") return { up: 0 };
    const x = /^地から(\d+)字上げ$/.exec(b);
    return x ? { up: +x[1] } : null;
  }

  // ───────── 縦書きの表示 ─────────
  /** 1段落を、片（行）ごとに描く。範囲の飾りが行をまたいでも、片の境目で閉じて次の片で開き直す */
  class Renderer {
    constructor() {
      this.stack = []; // 開いている飾りのクラス
    }
    opens() {
      return this.stack.map((c) => `<span class="${c}">`).join("");
    }
    closes() {
      return "</span>".repeat(this.stack.length);
    }
    /** 段落の片の配列 → 片ごとの HTML。「X」に傍点 は段落全体で範囲の形に直してから描く。
     *  割注は、片をまたいでいても最初の片にまとめて描く（後の片は空になる） */
    paragraph(texts) {
      let joined = refsToRanges(sideRefs(dotsToBar(texts.join(SEP))));
      this.waris = [];
      joined = joined.replace(WARI_RE, (m, inner) => {
        const seps = inner.split(SEP).length - 1;
        this.waris.push(inner.replaceAll(SEP, ""));
        return `\u0002${this.waris.length - 1}\u0003` + SEP.repeat(seps);
      });
      // ルビが片（行）をまたいでいるとき（｜親文字 と《読み》が別の行など。2026-11-18）は、ルビを前の片にまとめ、
      // 区切りはルビのあとへ移す（片ごとに描くので、またいだままだとルビにならない）
      joined = joined.replace(new RegExp(`｜([^｜《》]*${SEP}[^｜《》]*)《([^》]*)》(${SIDE})`, "g"), (m, b, r, side) => {
        const n = (b + r).split(SEP).length - 1;
        return `｜${b.replaceAll(SEP, "")}《${r.replaceAll(SEP, "")}》${side}` + SEP.repeat(n);
      });
      joined = joined.replace(new RegExp(`((?:${KANJI_SRC})+)${SEP}《([^》]*)》(${SIDE})`, "g"), (m, b, r, side) => `${b}《${r}》${side}${SEP}`);
      const parts = joined.split(SEP);
      this.stack = [];
      return parts.map((t) => this.piece(t));
    }
    piece(t) {
      let out = this.opens();
      let last = 0;
      // 割注の中を描くときに入れ子で呼ばれるので、正規表現は片ごとに作る
      const re = new RegExp(TOKEN_RE.source, "g");
      let m;
      while ((m = re.exec(t))) {
        out += esc(t.slice(last, m.index));
        last = m.index + m[0].length;
        const [, wi, g, gBody, note, body, title, b1, b2, ruby, side] = m;
        if (wi != null) {
          out += wariHtml(this.waris?.[Number(wi)] ?? "");
        } else if (g) {
          out += gaiji(gBody);
        } else if (note) {
          const cm = closeMatcher(body);
          const oc = decorClass(body);
          const en = endNote(body);
          if (en) {
            // 文字列の末尾の地付き・字上げ（段階7）：後ろの部分を地に寄せる（段落の終わりまで）。
            // 片の境目で閉じて次の片で開き直すため、飾りと同じく stack に積む（class の後ろに style を足した形）
            const c = "chi-end" + (en.up ? `" style="margin-inline-end:${en.up}em` : "");
            this.stack.push(c);
            out += `<span class="${c}" title="${esc(note)}">`;
          } else if (cm) {
            const k = this.stack.findLastIndex(cm);
            if (k >= 0) {
              const above = this.stack.slice(k + 1);
              out += "</span>".repeat(this.stack.length - k);
              this.stack.splice(k);
              for (const c of above) {
                this.stack.push(c);
                out += `<span class="${c}">`;
              }
            } else {
              out += `<span class="an">${esc(note)}</span>`;
            }
          } else if (oc) {
            this.stack.push(oc);
            out += `<span class="${oc}">`;
          } else if (body && KAERI_RE.test(body)) {
            out += `<sub class="kaeri" title="${esc(note)}">${esc(body)}</sub>`; // 返り点
          } else if (/^（[^）]+）$/.test(body)) {
            out += `<sup class="okuri" title="${esc(note)}">${esc(body.slice(1, -1))}</sup>`; // 訓点送り仮名
          } else {
            out += `<span class="an">${esc(note)}</span>`;
          }
        } else if (title != null) {
          out += esc("《" + title + "》");
        } else {
          const base = b1 ?? b2;
          // 親文字の中の注記・外字も描く（｜［＃傍点］漢字［＃傍点終わり］《かんじ》・｜※［＃…］《れつ》）
          let h = esc(base);
          if (base.includes("［＃")) {
            const inner = new Renderer();
            inner.waris = this.waris;
            h = inner.piece(base);
          }
          // 読みが2つ以上（右と左など）なら、外側へ重ねる
          for (const [, reading] of ("《" + ruby + "》" + side).matchAll(/《([^》]*)》/g)) {
            if (DOT_RUBY.test(reading)) {
              h = `<span class="${DOT_CLASS[reading[0]] || "em-sesame"}">${h}</span>`;
              continue;
            }
            // 印：RUBY_NOTE＝「ママ」などの注記（小さく灰色）、RUBY_LEFT＝左のルビ
            let r = reading, cls = "";
            if (r.startsWith(RUBY_NOTE)) (cls += " rnote"), (r = r.slice(1));
            if (r.startsWith(RUBY_LEFT)) (cls += " rleft"), (r = r.slice(1));
            h = `<ruby${cls ? ` class="${cls.trim()}"` : ""}>${h}<rt>${esc(r)}</rt></ruby>`;
          }
          out += h;
        }
      }
      out += esc(t.slice(last));
      return out + this.closes();
    }
  }

  /** 一行で置く注記の表示（改ページは区切り線、ほかは小さな灰色の文字） */
  function noteHtml(note) {
    const b = note.replace(/^［＃|］$/g, "");
    if (/^改(ページ|丁|段|見開き)$/.test(b)) return `<span class="pgbreak" title="${esc(note)}">${esc(b)}</span>`;
    if (b === "ページの左右中央") return `<span class="nchap" title="${esc(note)}">ページの左右中央</span>`;
    if (b.startsWith("区切り線")) return `<span class="hrule" title="${esc(note)}"></span>`;
    // 図・挿絵・章扉・章（2026-11-17）：画像は出さず、枠に名前とキャプション。
    // 画像の名前が決まり（英数字と _ - . 、フォルダは /。..・空・絶対パスは不可。連携仕様1章）に合わなければ赤く
    let x;
    const badImg = (f) => !/^[A-Za-z0-9_.\-]+(\/[A-Za-z0-9_.\-]+)*$/.test(f) || f.split("/").includes("..");
    const imgNote = (f) => (badImg(f) ? ` bad" title="${esc(note)}\n画像の名前は英数字と _ - . だけ（フォルダは /）` : `" title="${esc(note)}`);
    if ((x = /^(?:図|挿絵)（([^）]*)）(?:入る)?(?:：(.*))?$/.exec(b)))
      return `<span class="nfig${imgNote(x[1])}">図　${esc(x[2] ? x[2].replaceAll("／", "　") : x[1] || "（画像の名前がありません）")}</span>`;
    if ((x = /^章扉（([^）]*)）(?:：(.*))?$/.exec(b))) return `<span class="nchap${imgNote(x[1])}">章扉　${esc(x[2] || x[1])}</span>`;
    if ((x = /^章：(.*)$/.exec(b))) return `<span class="nchap" title="${esc(note)}">章　${esc(x[1].replaceAll("／", " › "))}</span>`;
    return `<span class="an">${esc(note)}</span>`;
  }

  const KIND_CLASS = { 本文: "body", 見出し: "head", その他: "other", なし: "none", 注記: "note" };

  /**
   * book_text / page_preview の段落を縦書きの要素にする。
   * hooks.mark(piece) → ページの境目の印（要素）、hooks.piece(piece, span) → 片の span に印や操作を付ける
   */
  function renderParas(paras, hooks = {}) {
    const frag = document.createDocumentFragment();
    const blocks = new Blocks();
    const r = new Renderer();
    let lastInBlock = null;
    // 地付き揃え（2026-11-17）：範囲の段落を1つの枠（.chisoroe-blk）に入れ、枠ごと地に寄せる
    const boxes = [frag];
    const cur = () => boxes[boxes.length - 1];
    for (let para of paras) {
      // 前のページから続いている範囲の注記（page_preview の「続き」。2026-11-18）は、一行で置く注記と同じに扱う
      if (para.kind === "続き") para = { ...para, kind: "注記", carried: true };
      const p = document.createElement("p");
      p.className = "rp " + (KIND_CLASS[para.kind] || "other");
      const texts = para.pieces.map((x) => x.text);
      let depth = Infinity; // 一行で置く注記の前の、範囲の深さ（地付き揃えの枠を開くか見るため）
      if (para.kind === "注記") {
        const note = texts.join("");
        blocks.closed = null;
        depth = blocks.stack.length;
        blocks.take(note);
        if (blocks.closed?.chisoroe && boxes.length > 1) boxes.pop();
        p.className += " block";
        // 罫囲みが閉じたら、その中の最後の段落に左の罫
        if (blocks.closed?.kakomi && lastInBlock) lastInBlock.classList.add("blk-last");
      }
      // 範囲の書式（ここから…ここで…終わり）と、段落の頭の注記（字下げ・地付きなど）
      const bs = blocks.current();
      if (bs.cls) p.className += " " + bs.cls;
      if (para.kind !== "注記" && bs.cls.includes("blk-kakomi")) lastInBlock = p;
      let style = bs.style;
      const firstIdx = texts.findIndex((t) => t);
      let headNote = null;
      if (firstIdx >= 0 && para.kind !== "注記") {
        const h = paraHead(texts[firstIdx]);
        if (h) {
          texts[firstIdx] = h.rest;
          headNote = h.note;
          if (h.cls) p.className += " " + h.cls;
          if (h.style) style = (style ? style + ";" : "") + h.style;
        }
      }
      // 行末の ［＃地付き］ は段落全体を地付きに（段階7で egword2epub に合わせて決めた）
      let lastIdx = -1;
      texts.forEach((t, k) => {
        if (t) lastIdx = k;
      });
      if (lastIdx >= 0 && para.kind !== "注記" && texts[lastIdx].endsWith("［＃地付き］")) {
        texts[lastIdx] = texts[lastIdx].slice(0, -"［＃地付き］".length);
        p.className += " al-end";
        headNote = (headNote || "") + "［＃地付き］";
      }
      if (style) p.style.cssText = style;
      if (headNote) p.title = headNote;
      const htmls =
        para.kind !== "注記"
          ? r.paragraph(texts)
          : para.carried
            ? texts.map((t) => `<span class="an carried" title="前のページから続いている範囲">続き：${esc(t)}</span>`)
            : texts.map((t) => (t ? noteHtml(t) : ""));
      if (htmls.some((h) => h.includes('class="chi-end'))) p.className += " chi-line"; // 文字列の末尾の地付き・字上げ
      para.pieces.forEach((piece, k) => {
        if (piece.page_start && hooks.mark) p.append(hooks.mark(piece));
        if (!piece.text) return;
        const span = document.createElement("span");
        span.className = "rs";
        span.innerHTML = htmls[k];
        if (hooks.piece) hooks.piece(piece, span);
        p.append(span);
      });
      cur().append(p);
      if (para.kind === "注記" && blocks.stack.length > depth && blocks.stack[blocks.stack.length - 1].chisoroe) {
        const box = document.createElement("div");
        box.className = "chisoroe-blk";
        box.title = "地付き揃え";
        cur().append(box);
        boxes.push(box);
      }
      // この段落のあとの空行（段階10②）
      for (let k = 0; k < (para.blank || 0); k++) {
        const e = document.createElement("p");
        e.className = "rp blankline";
        e.title = "空行";
        e.textContent = "　";
        cur().append(e);
      }
    }
    return frag;
  }

  return { esc, highlight, renderParas, Renderer, Blocks, paraHead, noteHtml, refsToRanges, decorClass };
})();
