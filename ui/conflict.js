// 食い違ったページの選択（段階8の③、仕様書12章）。Mac 版と Android 版で共有する
// （Android 版へはビルドの前に mobile/ui/ へ写す。aozora.js と同じ）。
// conflict_view の結果を並べて見せ、残すほうを選んでもらう。見た目（CSS）はそれぞれの画面で。

const CF = (() => {
  const LETTERS = "ABCDEFGH";

  function esc(s) {
    return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  }
  function mk(tag, cls, html) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (html != null) e.innerHTML = html;
    return e;
  }

  /** UTC の日時（2026-11-13T12:00:00Z）を、この機器の時刻で短く */
  function fmtTime(s) {
    if (!s) return "";
    const d = new Date(s);
    if (isNaN(d)) return s;
    const p = (n) => String(n).padStart(2, "0");
    return `${d.getFullYear()}/${p(d.getMonth() + 1)}/${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  /** a を基準に、b の違う部分（前後の同じ部分を除いた真ん中）に印を付ける */
  function diffHtml(a, b) {
    if (a == null || a === b) return esc(b);
    const x = [...a], y = [...b];
    let i = 0;
    while (i < x.length && i < y.length && x[i] === y[i]) i++;
    let j = 0;
    while (j < x.length - i && j < y.length - i && x[x.length - 1 - j] === y[y.length - 1 - j]) j++;
    const mid = y.slice(i, y.length - j).join("");
    const gone = x.length - i - j > 0 && !mid; // b で消えた
    return (
      esc(y.slice(0, i).join("")) +
      (mid ? `<mark>${esc(mid)}</mark>` : gone ? '<mark class="gone">▽</mark>' : "") +
      esc(y.slice(y.length - j).join(""))
    );
  }

  function versionLabel(v, k) {
    return `${LETTERS[k]}：${v.current ? "いまのファイル" : "食い違いのファイル"}`;
  }

  /**
   * view：conflict_view の結果。opts.onKeep(file) で残すほうを選ぶ、opts.onLater() で「あとで」（省ける）。
   * 戻り値は要素（.cf）
   */
  function render(view, opts = {}) {
    const root = mk("div", "cf");
    root.append(
      mk(
        "p",
        "cf-lead",
        "このページは2か所で直されていて、同期で食い違いになりました。残すほうを選んでください。" +
          '<span class="cf-sub">残さなかったほうは消さずに、本のフォルダ（_tomBinder）の discarded に移します。</span>'
      )
    );

    // 版ごとのカード
    const cards = mk("div", "cf-versions");
    view.versions.forEach((v, k) => {
      const c = mk("div", "cf-ver" + (v.current ? " cur" : ""));
      const when = v.edited_at ? fmtTime(v.edited_at) : v.modified ? fmtTime(v.modified) + "（ファイルの日時）" : "不明";
      const info = v.error
        ? `<div class="cf-err">${esc(v.error)}</div>`
        : `<div class="cf-meta">直した日時：<b>${esc(when)}</b></div>
           <div class="cf-meta">直した場所：<b>${esc(v.edited_by || "不明")}</b>・${esc(v.status)}・${v.lines}行${v.picture ? "・画像のページ" : ""}${v.continues ? "・次頁へ続く" : ""}</div>`;
      c.innerHTML = `<div class="cf-vh"><span class="cf-letter">${LETTERS[k]}</span>${esc(versionLabel(v, k).slice(2))}</div>${info}
        <div class="cf-file">${esc(v.file)}</div>`;
      const b = mk("button", "cf-keep", `${LETTERS[k]}を残す`);
      b.disabled = !!v.error;
      b.onclick = () => opts.onKeep && opts.onKeep(v.file, k);
      c.append(b);
      cards.append(c);
    });
    root.append(cards);

    // 行ごとの違い
    const head = mk("div", "cf-rows-head");
    const n = view.differ;
    head.append(mk("span", "cf-count", n ? `違う行：${n}` : "行の中身は同じです（違うのは確認済みの印などだけ）"));
    const all = mk("label", "cf-all", '<input type="checkbox"> 同じ行も見る');
    head.append(all);
    root.append(head);
    const list = mk("div", "cf-rows");
    const draw = (showAll) => {
      list.replaceChildren();
      for (const r of view.rows) {
        if (r.same && !showAll) continue;
        const row = mk("div", "cf-row" + (r.same ? " same" : ""));
        const base = r.cells.find((c) => c);
        r.cells.forEach((c, k) => {
          const line = mk("div", "cf-cell");
          if (!c) {
            line.innerHTML = `<span class="cf-letter">${LETTERS[k]}</span><span class="cf-none">（この行はありません）</span>`;
          } else {
            const tags = [];
            if (c.role !== "本文") tags.push(c.role);
            if (c.indent) tags.push("字下げ");
            if (c.joins === false) tags.push("改行");
            const diffTag = (f) => base && c !== base && c[f] !== base[f];
            const attrDiff = diffTag("role") || diffTag("indent") || diffTag("joins");
            line.innerHTML =
              `<span class="cf-letter">${LETTERS[k]}</span><span class="cf-no">${c.no}行目</span>` +
              (tags.length ? `<span class="cf-tags${attrDiff ? " diff" : ""}">${esc(tags.join("・"))}</span>` : attrDiff ? '<span class="cf-tags diff">本文・つなぐ</span>' : "") +
              (r.frame && base && c !== base && String(c.box) !== String(base.box) ? '<span class="cf-tags diff" title="枠（画像上の位置・大きさ）が違う">枠</span>' : "") +
              `<span class="cf-text">${k === 0 || !base || c === base ? esc(c.text) || "（空）" : diffHtml(base.text, c.text) || "（空）"}</span>`;
          }
          row.append(line);
        });
        list.append(row);
      }
      if (!list.childElementCount) list.append(mk("div", "cf-none", "違う行はありません。"));
    };
    all.querySelector("input").onchange = (e) => draw(e.target.checked);
    draw(false);
    root.append(list);

    if (opts.onLater) {
      const later = mk("button", "cf-later", "あとで選ぶ（このままページを開く）");
      later.onclick = () => opts.onLater();
      root.append(later);
    }
    return root;
  }

  return { render, fmtTime, diffHtml };
})();
