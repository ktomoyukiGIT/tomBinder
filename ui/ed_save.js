// 対照編集：保存・行の読み直しとページのOCRし直し・読み直しの印（editor.js から分けた。2026-11-27）

// ───────── 保存 ─────────

function setSaveState(text, cls = "") {
  const s = $("ed-save");
  s.textContent = text;
  s.className = "save-state " + cls;
  s.title = text;
}

function markDirty() {
  ED.dirty = true;
  setSaveState("未保存", "dirty");
  renderHeader();
  schedulePreview();
  menuSync();
  clearTimeout(ED.timer);
  ED.timer = setTimeout(flushSave, AUTOSAVE_MS);
}

/** 未保存の変更があれば保存する。成功（または変更なし）なら true */
async function flushSave() {
  clearTimeout(ED.timer);
  if (ED.saving) await ED.saving;
  if (!ED.page || !ED.dirty) return true;
  if (ED.locked) {
    // OCRし直している間は保存しない（ファイルは作り直される）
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
      setSaveState("保存できません：" + e, "ng");
    }
  })();
  await ED.saving;
  ED.saving = null;
  if (ok && ED.dirty) return flushSave();
  return ok;
}

viewLeaveHooks.edit = flushSave;
window.addEventListener("blur", () => flushSave());

// ───────── 行の読み直し・ページのOCRし直し（段階6） ─────────

/** 選んだ行を読み直し、候補を行の下に出す（本文が空なら最初の候補を入れる） */
async function reocrLine(i = ED.sel) {
  if (i >= 0) await reocrLines([i]);
}
/** 何行かをまとめて読み直す（段階9：枠を足した・分けたあと）。候補は取り込みと同じ整え（全角など）をしてある。
 *  手で足した枠で OCR の原文が空なら、最初の読みを原文にする */
async function reocrLines(idxs) {
  if (!ED.page || !idxs.length) return;
  const b = currentBook();
  const id = b.pages[ED.idx].id;
  const idx = ED.idx;
  if (ED.page.lines.some((l, k) => idxs.includes(k) && l._o == null) && !(await flushSave())) return;
  const ls = idxs.map((i) => ED.page.lines[i]).filter(Boolean);
  const keys = ls.map((l) => l._o);
  setSaveState(ls.length > 1 ? `${ls.length}行を読み直しています…` : `${idxs[0] + 1}行目を読み直しています…`);
  let r;
  try {
    r = await invoke("reocr_lines", { dir: b.dir, id, lines: keys });
  } catch (e) {
    setSaveState(String(e), "ng");
    return;
  }
  if (ED.idx !== idx || !ED.page) return; // 待っている間にページを移った
  // ルビをまだ読んでいなかった行（手で足した枠など）は、読み直しの前にルビも読んだので、ルビの札を新しくする（2026-11-18）
  if (ls.some((l) => l.ruby && !(l.rubies || []).length)) {
    try {
      const fresh = await invoke("load_page", { dir: b.dir, id });
      if (ED.idx !== idx || !ED.page) return;
      ls.forEach((l, k) => {
        const f = fresh.lines[keys[k]];
        if (f) l.rubies = f.rubies || [];
      });
    } catch (_) {}
  }
  let found = 0;
  let dirty = false;
  ls.forEach((l, k) => {
    const i = ED.page.lines.indexOf(l);
    if (i < 0) return;
    const res = r.find((x) => x.key === keys[k]);
    l._cands = (res && res.candidates) || [];
    found += l._cands.length;
    if (l.hand && !l.ocr && l._cands.length) {
      l.ocr = l._cands[0].text.replace(/《[^》]*》/g, "").replaceAll("｜", ""); // 候補に入れたルビは OCR の原文に入れない
      l._base = true;
      dirty = true;
    }
    if (!l.text.trim() && l._cands.length) {
      l.text = l._cands[0].text;
      updateLineText(i);
    } else {
      const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
      if (row) fillMeta(row.querySelector(".ln-meta"), l);
    }
  });
  if (dirty) markDirty();
  setSaveState(found ? `候補 ${found} 件（行の下）` : "読めませんでした", found ? "ok" : "ng");
}

// ───────── 読み直しの印（2026-11-14。Android で付けることが多い） ─────────

/** i 行目の「読み直す」の印。note が null なら外す（候補も消える） */
function setFlag(i, note) {
  const l = ED.page?.lines[i];
  if (!l) return;
  if (note == null || l.flag == null) l.cands = null;
  l.flag = note;
  const row = $("ed-lines").querySelector(`.ln[data-i="${i}"]`);
  if (row) {
    row.className = rowClass(l, i);
    fillMeta(row.querySelector(".ln-meta"), l);
  }
  refreshLineSvg(i);
  markDirty();
}

/** 上の帯の「OCRし直す」の印（押すと外す） */
function renderReocrFlag() {
  const b = $("ed-reocr-flag");
  const r = ED.page?.reocr;
  b.hidden = r == null;
  if (r != null) b.textContent = "OCRし直す" + (r ? "：" + r : "") + "　✕";
}
$("ed-reocr-flag").onclick = () => {
  if (!ED.page) return;
  ED.page.reocr = null;
  renderReocrFlag();
  markDirty();
};

/** このページを OCR し直す（確かめてから。終わったらページを読み直す） */
async function reocrPage() {
  const b = currentBook();
  if (!b || ED.idx < 0) return;
  if (!(await flushSave())) return;
  ED.reocr = true;
  await ocrPages([b.pages[ED.idx].id]);
  if (!running) {
    ED.reocr = false;
    return;
  }
  // OCRし直している間（そのページのファイルはいったん消える）は、このページを直せないようにする
  editLock(true);
}
/** OCRし直している間の対照編集の鍵（2026-11-15） */
function editLock(on) {
  ED.locked = on;
  document.querySelector("#view-edit .ed-body").inert = on;
  document.querySelector("#view-edit .ed-body").classList.toggle("locked", on);
  if (on) {
    clearTimeout(ED.timer);
    ED.dirty = false;
    setSaveState("OCRし直しています…（終わると開き直します）");
  }
}
listen("ocr-progress", (ev) => {
  if (ED.reocr && currentView === "edit") setSaveState(ev.payload.phase === "ruby" ? "ルビを読んでいます…" : ev.payload.phase === "reread" ? "字が少ない行を読み直しています…" : "OCRし直しています…");
});
function reloadCurrentPage() {
  if (!ED.reocr) return;
  ED.reocr = false;
  editLock(false);
  loadPageAt(ED.idx);
}
