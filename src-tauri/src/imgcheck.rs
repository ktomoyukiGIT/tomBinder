//! 画像で調べる（校正の「読み直しの違い」「・の抜け」「パ行・バ行」「ページの順」。Mac 専用）：scripts/check_image.py を NDLOCR-Lite の
//! Python で動かし、結果を本のフォルダの image_check.json に書く（tombinder_core::imgcheck）。
//! ページのファイルは変えない。1ページ読むごとに書くので、途中でやめても続きから調べられる

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use tombinder_core::imgcheck::{self, Nombre, PageCheck};
use tombinder_core::project::Book;

#[derive(Default)]
pub struct CheckState {
    pub running: AtomicBool,
    pub cancel: AtomicBool,
}

#[derive(Deserialize)]
struct PageOut {
    id: String,
    #[serde(default)]
    nombre: String,
    /// [行（Ask の番号）, 何文字目か, 点]
    #[serde(default)]
    pb: Vec<(usize, usize, f64)>,
    /// 本文の行の読みと、短い切り抜きで見ると今の字が正しかった所（頼んだ順）
    #[serde(default)]
    reads: Vec<(String, Vec<usize>)>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    /// 調べたページの数
    pub pages: usize,
    /// まだ調べていないページの数（途中でやめたときなど）
    pub left: usize,
    /// 画像を読めなかったページの数
    pub errors: usize,
}

/// check_image.py（アプリに埋め込んだものを書き出す）
fn script_path() -> Result<PathBuf, String> {
    crate::settings::write_ndl_script("check_image.py", include_str!("../../scripts/check_image.py"))
}

/// まだ調べていないページを調べる。1ページ読むごとに progress(済み, 全体)。cancel が立ったらやめる
pub fn run(settings: &Settings, dir: &Path, cancel: &AtomicBool, progress: impl Fn(usize, usize)) -> Result<Summary, String> {
    let book = Book::open(dir)?;
    let mut asks = std::collections::HashMap::new();
    let mut jobs = Vec::new();
    let checks = imgcheck::load(&book);
    // カタカナの語が何回出るかは、本全体で数える
    let all: Vec<_> = book.project.pages.iter().filter_map(|e| crate::library::read_page_full(&book, &e.id).ok()).collect();
    let counts = imgcheck::katakana_counts(all.iter());
    drop(all);
    for id in imgcheck::todo(&book) {
        // 壊れているページは飛ばす（残りの数には入る）
        let Ok(page) = crate::library::read_page_full(&book, &id) else { continue };
        // 前の版で調べたページは、行の読み直しだけを足す
        let only_reads = checks.get(&id).map_or(false, |c| !c.pb_todo);
        let nombre = imgcheck::nombre_box(&page).filter(|_| !only_reads);
        let lines = if only_reads { vec![] } else { imgcheck::pb_asks(&page) };
        let reads = imgcheck::read_asks(&page);
        jobs.push(serde_json::json!({ "id": id, "image": book.images_dir().join(&page.image), "nombre": nombre, "lines": lines,
            "reads": reads.iter().map(|(b, t)| serde_json::json!({ "box": b, "text": tombinder_core::differ::plain_text(t) })).collect::<Vec<_>>() }));
        asks.insert(id, (nombre, lines, page, reads, only_reads));
    }
    let mut sum = Summary::default();
    let total = jobs.len();
    if total == 0 {
        sum.left = imgcheck::todo(&book).len();
        return Ok(sum);
    }
    progress(0, total);
    let mut child = crate::settings::python_command(settings)
        .arg(script_path()?)
        .arg("--src")
        .arg(&settings.ndlocr_src)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("NDLOCR-Lite を起動できません：{e}"))?;
    // エラー出力は別のスレッドで読む（たまると子が止まるため）
    let mut err_pipe = child.stderr.take().ok_or("エラー出力を読めません")?;
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });
    // 渡せなかったとき（すぐに終わったなど）は、下の終わり方で知らせる
    let _ = child.stdin.take().ok_or("入力を渡せません")?.write_all(serde_json::json!({ "jobs": jobs }).to_string().as_bytes());
    let stdout = child.stdout.take().ok_or("出力を読めません")?;
    let mut stopped = false;
    let mut failed = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(r) = serde_json::from_str::<PageOut>(&line) else { continue };
        let Some((nombre, lines, page, reads, only_reads)) = asks.get(&r.id) else { continue };
        if r.error.is_some() {
            sum.errors += 1;
        } else {
            let pb = r
                .pb
                .iter()
                .filter(|(_, _, d)| *d > 0.0)
                .filter_map(|&(k, at, _)| lines.get(k).and_then(|a| imgcheck::pb_hit(a.bbox, &a.text, at)))
                .collect();
            let (mut dots, mut differs) = (Vec::new(), Vec::new());
            for ((bbox, text), (read, keep)) in reads.iter().zip(&r.reads) {
                let Some(i) = page.lines.iter().position(|l| l.bbox == *bbox && l.text == *text) else { continue };
                // 取り込みと同じに整えてから比べる
                let read = tombinder_core::library::clean_read(page, i, read, &book.project.rules);
                if imgcheck::dot_line(text, &counts) {
                    dots.extend(imgcheck::dot_hits(*bbox, text, &read));
                }
                differs.extend(tombinder_core::differ::compare(*bbox, text, &read, keep));
            }
            let nombre = nombre.filter(|_| !r.nombre.is_empty()).map(|bbox| Nombre { bbox, text: r.nombre.clone() });
            let saved = if *only_reads {
                imgcheck::store_reads(&book, &r.id, dots, differs)
            } else {
                imgcheck::store(&book, &r.id, PageCheck { nombre, pb, dots: Some(dots), differs: Some(differs), ..Default::default() })
            };
            if let Err(e) = saved {
                failed = Some(e);
                break;
            }
            sum.pages += 1;
        }
        progress(sum.pages + sum.errors, total);
        if cancel.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
    }
    if stopped || failed.is_some() {
        let _ = child.kill();
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    if let Some(e) = failed {
        return Err(e);
    }
    if !stopped && !st.success() {
        return Err(format!("画像を調べられませんでした：{}", err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("")));
    }
    sum.left = imgcheck::todo(&book).len();
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実際に check_image.py を動かす（TB_PY・TB_SRC・TB_BOOK を指定したときだけ。TB_BOOK は本の写しにする）
    /// cargo test e2e_check -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e_check() {
        let env = |k: &str| std::env::var(k).unwrap();
        let settings = Settings { python: env("TB_PY"), ndlocr_src: env("TB_SRC"), ..Default::default() };
        let dir = PathBuf::from(env("TB_BOOK"));
        let t = std::time::Instant::now();
        let s = run(&settings, &dir, &AtomicBool::new(false), |_, _| {}).unwrap();
        println!("{s:?} {:.0}秒", t.elapsed().as_secs_f64());
        for i in tombinder_core::proof::check(&dir, &Default::default()).unwrap() {
            if ["pb", "order", "dot", "differ"].contains(&i.kind.as_str()) {
                println!("{} {} {}【{}】{} {:?} {}", i.kind, i.id, i.before, i.matched, i.after, i.fixes, i.reason);
            }
        }
    }
}
