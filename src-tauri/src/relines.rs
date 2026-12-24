//! 行を読み直す（段階6）。対照編集で選んだ行の枠を scripts/read_lines.py で読み、候補を返す。
//! ファイルは変えない（候補を本文に入れるかは画面で決め、ふつうの保存で書く）
//!
//! まとめて読み直す（2026-11-14）：「読み直す」の印（Android で付ける）があって、まだ読み直していない
//! 行を、モデルを一度だけ読み込んで読み、候補をページのファイル（行の cands）に書く。候補は Mac でも
//! Android でも、行の下の札から選べる

use crate::project::Book;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Read, Write};
use tauri::{AppHandle, Emitter};
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub text: String,
    #[serde(default)]
    pub how: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineResult {
    /// 行の番号（pages/NNNN.json の lines の何番目か）
    pub key: usize,
    pub candidates: Vec<Candidate>,
}

#[derive(Deserialize)]
struct Output {
    results: Vec<LineResult>,
}

/// read_lines.py（アプリに埋め込んだものを書き出す）
fn script_path() -> Result<PathBuf, String> {
    crate::settings::write_ndl_script("read_lines.py", include_str!("../../scripts/read_lines.py"))
}

/// 入力の JSON（画像のパスと行の枠）
pub fn request(book: &Book, id: &str, lines: &[usize]) -> Result<serde_json::Value, String> {
    let page = crate::library::read_page_full(book, id)?;
    let mut ls = Vec::new();
    for &i in lines {
        let l = page.lines.get(i).ok_or_else(|| format!("{}行目がありません", i + 1))?;
        ls.push(serde_json::json!({ "key": i, "box": l.bbox }));
    }
    let image = book.images_dir().join(&page.image);
    Ok(serde_json::json!({ "image": image, "lines": ls }))
}

/// 読み直す行のうち、ルビがあるのにまだ読んでいない行（手で足した枠・分けた枠など）があるページは、
/// 先にそのページのルビを読み直す（2026-11-18。候補にルビを入れるため）。本文は変えない
fn ensure_rubies(settings: &Settings, dir: &Path, book: &Book, todo: &[(String, Vec<usize>)]) {
    let ids: Vec<String> = todo
        .iter()
        .filter(|(id, lines)| {
            crate::library::read_page(book, id)
                .map(|p| lines.iter().any(|&i| p.lines.get(i).map_or(false, |l| l.ruby && l.rubies.is_empty())))
                .unwrap_or(false)
        })
        .map(|(id, _)| id.clone())
        .collect();
    if !ids.is_empty() {
        // 読めなくても、行の読み直しは続ける（ルビが入らないだけ）
        let _ = crate::ruby_read::read_book(settings, dir, &ids, false, |_, _| {});
    }
}

pub fn read_lines(settings: &Settings, dir: &Path, id: &str, lines: &[usize]) -> Result<Vec<LineResult>, String> {
    let book = Book::open(dir)?;
    ensure_rubies(settings, dir, &book, &[(id.to_string(), lines.to_vec())]);
    let req = request(&book, id, lines)?;
    let script = script_path()?;
    let mut child = crate::settings::python_command(settings)
        .arg(&script)
        .arg("--src")
        .arg(&settings.ndlocr_src)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("NDLOCR-Lite を起動できません：{e}"))?;
    child
        .stdin
        .take()
        .ok_or("入力を渡せません")?
        .write_all(req.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "行を読み直せませんでした：{}",
            err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("")
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('{')).ok_or("結果がありません")?;
    let o: Output = serde_json::from_str(line).map_err(|e| format!("結果を読めません：{e}"))?;
    // 取り込みと同じ整え（全角の括弧・数字・〝〟など）をする（2026-11-14）
    let page = crate::library::read_page_full(&book, id)?;
    Ok(o
        .results
        .into_iter()
        .map(|r| {
            let cs = r.candidates.into_iter().map(|c| tombinder_core::convert::Cand { text: c.text, how: c.how }).collect();
            let candidates = tombinder_core::library::clean_cands(&page, r.key, cs, &book.project.rules)
                .into_iter()
                .map(|c| Candidate { text: c.text, how: c.how })
                .collect();
            LineResult { key: r.key, candidates }
        })
        .collect())
}

// ───────── まとめて読み直す（2026-11-14） ─────────

/// ページごとの読み直し（jobs）を、モデルを一度だけ読み込んで読む。1ページ読むごとに progress(done, total)
fn run_jobs(settings: &Settings, jobs: Vec<serde_json::Value>, progress: impl Fn(usize, usize)) -> Result<JobsOut, String> {
    let total = jobs.len();
    let script = script_path()?;
    let mut child = crate::settings::python_command(settings)
        .arg(&script)
        .arg("--src")
        .arg(&settings.ndlocr_src)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("NDLOCR-Lite を起動できません：{e}"))?;
    child
        .stdin
        .take()
        .ok_or("入力を渡せません")?
        .write_all(serde_json::json!({ "jobs": jobs }).to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    // エラー出力は別のスレッドで読む（たまると子が止まるため）
    let mut err_pipe = child.stderr.take().ok_or("エラー出力を読めません")?;
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });
    progress(0, total);
    let mut out: Option<JobsOut> = None;
    let stdout = child.stdout.take().ok_or("出力を読めません")?;
    for line in std::io::BufReader::new(stdout).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let t = line.trim_start();
        if !t.starts_with('{') {
            continue;
        }
        if t.starts_with("{\"done\"") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
                progress(v["done"].as_u64().unwrap_or(0) as usize, total);
            }
        } else if let Ok(o) = serde_json::from_str::<JobsOut>(t) {
            out = Some(o);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    let out = match out {
        Some(o) if status.success() => o,
        _ => {
            return Err(format!(
                "行を読み直せませんでした：{}",
                err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("")
            ))
        }
    };
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct FlagReport {
    /// 読み直したページ・行の数
    pub pages: usize,
    pub lines: usize,
    /// 読めなかったページ（画像がないなど）
    pub errors: Vec<String>,
}

#[derive(Deserialize)]
struct JobOut {
    id: String,
    #[serde(default)]
    results: Vec<LineResult>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
struct JobsOut {
    jobs: Vec<JobOut>,
}

/// 印の行をまとめて読み直す。1ページ読むごとに "reread-progress"（{done, total}）を送る
pub fn read_flagged(app: &AppHandle, settings: &Settings, dir: &Path) -> Result<FlagReport, String> {
    let book = Book::open(dir)?;
    let todo = tombinder_core::library::flagged_lines(dir)?;
    if todo.is_empty() {
        return Ok(FlagReport { pages: 0, lines: 0, errors: vec![] });
    }
    ensure_rubies(settings, dir, &book, &todo);
    let mut jobs = Vec::new();
    for (id, lines) in &todo {
        let mut j = request(&book, id, lines)?;
        j["id"] = serde_json::json!(id);
        jobs.push(j);
    }
    let out = run_jobs(settings, jobs, |done, total| {
        let _ = app.emit("reread-progress", serde_json::json!({ "done": done, "total": total }));
    })?;
    let mut rep = FlagReport { pages: 0, lines: 0, errors: vec![] };
    for j in out.jobs {
        let no = book.project.pages.iter().position(|p| p.id == j.id).map_or(j.id.clone(), |i| (i + 1).to_string());
        if let Some(e) = j.error {
            rep.errors.push(format!("{no}ページ：{e}"));
            continue;
        }
        let results = j
            .results
            .into_iter()
            .map(|r| {
                let cs = r.candidates.into_iter().map(|c| tombinder_core::convert::Cand { text: c.text, how: c.how }).collect();
                (r.key, cs)
            })
            .collect();
        match tombinder_core::library::store_cands(dir, &j.id, results) {
            Ok(n) => {
                rep.pages += 1;
                rep.lines += n;
            }
            Err(e) => rep.errors.push(format!("{no}ページ：{e}")),
        }
    }
    Ok(rep)
}

// ───────── 校正の「字が少ない行」を読み直す ─────────

/// 校正で読み直した行の候補（よさそうな順。今の読みと同じものは除く）
#[derive(Debug, Clone, Serialize)]
pub struct ProofRead {
    pub id: String,
    pub line: usize,
    pub fixes: Vec<String>,
    /// 先頭から何個が、よさそうな候補か（元の読みを含み、今より長い）
    pub good: usize,
}

/// 校正の箇所（ページ・行）を読み直し、候補を取り込みと同じに整えて、元の読みを含み字数が枠に合うものを先に並べる
/// （tombinder_core::proof::rank_rereads）。ファイルは変えない（直すのは校正の「直す」で）。
/// 1ページ読むごとに "proof-reread-progress"（{done, total}）を送る
pub fn read_for_proof(app: &AppHandle, settings: &Settings, dir: &Path, items: &[(String, usize)]) -> Result<Vec<ProofRead>, String> {
    let book = Book::open(dir)?;
    let mut todo: Vec<(String, Vec<usize>)> = Vec::new();
    for (id, line) in items {
        match todo.iter_mut().find(|(i, _)| i == id) {
            Some((_, ls)) => ls.push(*line),
            None => todo.push((id.clone(), vec![*line])),
        }
    }
    if todo.is_empty() {
        return Ok(vec![]);
    }
    ensure_rubies(settings, dir, &book, &todo);
    let mut jobs = Vec::new();
    for (id, lines) in &todo {
        let mut j = request(&book, id, lines)?;
        j["id"] = serde_json::json!(id);
        jobs.push(j);
    }
    let out = run_jobs(settings, jobs, |done, total| {
        let _ = app.emit("proof-reread-progress", serde_json::json!({ "done": done, "total": total }));
    })?;
    let mut res = Vec::new();
    for j in out.jobs {
        if j.error.is_some() {
            continue;
        }
        let page = crate::library::read_page_full(&book, &j.id)?;
        for r in j.results {
            let Some(l) = page.lines.get(r.key) else { continue };
            let cs = r.candidates.into_iter().map(|c| tombinder_core::convert::Cand { text: c.text, how: c.how }).collect();
            let texts: Vec<String> = tombinder_core::library::clean_cands(&page, r.key, cs, &book.project.rules)
                .into_iter()
                .map(|c| c.text)
                .filter(|t| *t != l.text)
                .collect();
            let exp = tombinder_core::proof::expected_chars(&page, r.key).unwrap_or(0);
            let (fixes, good) = tombinder_core::proof::rank_rereads(&l.text, texts, exp);
            res.push(ProofRead { id: j.id.clone(), line: r.key, fixes, good });
        }
    }
    Ok(res)
}

/// 校正の「括弧の対」の読み直し：相手のない括弧の行と、その先（前）の行を読み、抜けた括弧を image_check.json に書く
/// （tombinder_core::missing・imgcheck::store_brackets。校正の一覧が候補に出す）。ページのファイルは変えない。
/// 読むのは「広めに切り抜き」の1通りだけ（ほかを足しても、見つかる数はほとんど変わらない）。見つけた数を返す。
/// 1ページ読むごとに progress(done, total)
pub fn read_brackets(settings: &Settings, dir: &Path, items: &[(String, usize)], progress: impl Fn(usize, usize)) -> Result<usize, String> {
    use tombinder_core::missing;
    let book = Book::open(dir)?;
    let mut todo: std::collections::BTreeMap<&str, std::collections::BTreeSet<usize>> = Default::default();
    for (id, line) in items {
        todo.entry(id).or_default().insert(*line);
    }
    if todo.is_empty() {
        return Ok(0);
    }
    let mut jobs = Vec::new();
    for (id, lines) in &todo {
        let mut j = request(&book, id, &lines.iter().copied().collect::<Vec<_>>())?;
        j["id"] = serde_json::json!(id);
        j["only"] = serde_json::json!("広めに切り抜き");
        jobs.push(j);
    }
    let out = run_jobs(settings, jobs, progress)?;
    let (mut res, mut n) = (Vec::new(), 0);
    for j in out.jobs {
        if j.error.is_some() {
            continue;
        }
        let page = crate::library::read_page_full(&book, &j.id)?;
        let (mut boxes, mut found) = (Vec::new(), Vec::new());
        for r in j.results {
            let Some(l) = page.lines.get(r.key) else { continue };
            boxes.push(l.bbox);
            let cs = r.candidates.into_iter().map(|c| tombinder_core::convert::Cand { text: c.text, how: c.how }).collect();
            for c in tombinder_core::library::clean_cands(&page, r.key, cs, &book.project.rules) {
                found.extend(missing::find(l.bbox, &l.text, &c.text, missing::BRACKETS));
            }
        }
        n += found.len();
        res.push((j.id, boxes, found));
    }
    tombinder_core::imgcheck::store_brackets(&book, res)?;
    Ok(n)
}

// ───────── OCR のあとに、字が少ない行を自動で読み直す ─────────

/// ids のページ（OCR したばかりのページ）の字が少ない行（tombinder_core::proof::short_lines）を読み直し、
/// 読み落としのない読み（proof::pick_reread）が見つかった行は、その読みにする（library::store_rereads）。
/// 1ページ読むごとに progress(done, total)。(読み直した行の数, 直した行の数) を返す
pub fn reread_short(settings: &Settings, dir: &Path, ids: &[String], progress: impl Fn(usize, usize)) -> Result<(usize, usize), String> {
    let book = Book::open(dir)?;
    let mut todo: Vec<(String, Vec<usize>)> = Vec::new();
    for id in ids {
        let Ok(page) = crate::library::read_page_full(&book, id) else { continue };
        if page.status == "確認済み" {
            continue;
        }
        let ls = tombinder_core::proof::short_lines(&page);
        if !ls.is_empty() {
            todo.push((id.clone(), ls));
        }
    }
    let n: usize = todo.iter().map(|(_, ls)| ls.len()).sum();
    if n == 0 {
        return Ok((0, 0));
    }
    let mut jobs = Vec::new();
    for (id, lines) in &todo {
        let mut j = request(&book, id, lines)?;
        j["id"] = serde_json::json!(id);
        jobs.push(j);
    }
    let out = run_jobs(settings, jobs, progress)?;
    let mut fixed = 0;
    for j in out.jobs {
        if j.error.is_some() {
            continue;
        }
        let page = crate::library::read_page_full(&book, &j.id)?;
        let mut picks = Vec::new();
        for r in j.results {
            let Some(l) = page.lines.get(r.key) else { continue };
            let cs = r.candidates.into_iter().map(|c| tombinder_core::convert::Cand { text: c.text, how: c.how }).collect();
            let texts: Vec<String> =
                tombinder_core::library::clean_cands(&page, r.key, cs, &book.project.rules).into_iter().map(|c| c.text).collect();
            let exp = tombinder_core::proof::expected_chars(&page, r.key).unwrap_or(0);
            if let Some(t) = tombinder_core::proof::pick_reread(&l.text, texts, exp) {
                picks.push((r.key, l.text.clone(), t));
            }
        }
        if !picks.is_empty() {
            fixed += tombinder_core::library::store_rereads(dir, &j.id, picks)?;
        }
    }
    Ok((n, fixed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実際に read_lines.py を動かし、相手のない括弧の行を読み直す（TB_PY・TB_SRC・TB_BOOK を指定したときだけ。
    /// TB_BOOK は本の写しにする。TB_MAX は読み直す箇所の数）。cargo test e2e_brackets -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e_brackets() {
        let env = |k: &str| std::env::var(k).unwrap();
        let settings = Settings { python: env("TB_PY"), ndlocr_src: env("TB_SRC"), ..Default::default() };
        let dir = PathBuf::from(env("TB_BOOK"));
        let list = || tombinder_core::proof::check(&dir, &Default::default()).unwrap().into_iter().filter(|i| !i.reads.is_empty());
        let max = std::env::var("TB_MAX").ok().and_then(|n| n.parse().ok()).unwrap_or(usize::MAX);
        let items: Vec<(String, usize)> = list().take(max).flat_map(|i| i.reads).collect();
        let t = std::time::Instant::now();
        let n = read_brackets(&settings, &dir, &items, |_, _| {}).unwrap();
        println!("{}行を読み、{n}個 {:.0}秒", items.len(), t.elapsed().as_secs_f64());
        for i in list().take(max) {
            println!("{}", serde_json::to_string(&i).unwrap());
        }
    }
}
