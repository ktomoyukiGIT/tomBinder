//! ルビの読み取り（段階3。Mac 専用）：scripts/read_ruby.py を NDLOCR-Lite の Python で動かし、
//! 結果を tombinder_core::ruby::apply で行に割り当てる

use crate::settings::Settings;
use serde::Deserialize;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tombinder_core::project::Book;
use tombinder_core::ruby::{apply, Segment};

#[derive(Debug, Deserialize)]
struct PageResult {
    id: String,
    segments: Vec<Segment>,
}

/// read_ruby.py を置く場所（アプリに埋め込んだものを書き出す）
fn script_path() -> Result<PathBuf, String> {
    let dir = crate::settings::app_support();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join("read_ruby.py");
    let body = include_str!("../../scripts/read_ruby.py");
    if std::fs::read_to_string(&p).ok().as_deref() != Some(body) {
        std::fs::write(&p, body).map_err(|e| format!("read_ruby.py を書き出せません：{e}"))?;
    }
    Ok(p)
}

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Summary {
    pub pages: usize,
    pub rubies: usize,
    pub inserted: usize,
    pub message: String,
}

/// 本のルビを読む。ids が空なら全ページ。on_page(済み, 全体) で進み具合を知らせる。
/// insert なら、未確認のページの手を入れていない行の本文にルビを入れる（行の読み直しの前に読むときは false）
pub fn read_book(
    settings: &Settings,
    dir: &Path,
    ids: &[String],
    insert: bool,
    mut on_page: impl FnMut(usize, usize),
) -> Result<Summary, String> {
    let book = Book::open(dir)?;
    let total = if ids.is_empty() { book.project.pages.len() } else { ids.len() };
    let script = script_path()?;
    let mut child = crate::settings::python_command(settings)
        .arg(&script)
        .arg("--src")
        .arg(&settings.ndlocr_src)
        .arg("--book")
        .arg(dir)
        .arg("--ids")
        .arg(ids.join(","))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ルビの読み取りを起動できません：{e}"))?;
    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let mut sum = Summary::default();
    let mut done = 0;
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        let Ok(r) = serde_json::from_str::<PageResult>(&line) else { continue };
        done += 1;
        on_page(done, total);
        let Ok(mut page) = crate::library::read_page(&book, &r.id) else { continue };
        let auto = insert && page.status == "未確認";
        let (a, ins) = apply(&mut page, &r.segments, auto);
        crate::library::write_page(&book, &r.id, &page)?;
        sum.pages += 1;
        sum.rubies += a;
        sum.inserted += ins;
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    if !st.success() {
        let tail: Vec<&str> = err.lines().rev().take(6).collect();
        return Err(format!(
            "ルビの読み取りが異常終了しました（{st}）\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        ));
    }
    sum.message = format!("ルビを {} 個読み、{} 個を本文に入れました（{}ページ）", sum.rubies, sum.inserted, sum.pages);
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実際に read_ruby.py を動かす（TB_PY・TB_SRC・TB_BOOK を指定したときだけ）
    /// cargo test e2e -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e() {
        let (Ok(py), Ok(src), Ok(book)) = (std::env::var("TB_PY"), std::env::var("TB_SRC"), std::env::var("TB_BOOK")) else { return };
        let s = Settings { python: py, ndlocr_src: src, library_dir: String::new(), update_check: false };
        let r = read_book(&s, Path::new(&book), &[], true, |_, _| {}).unwrap();
        println!("{}", r.message);
        let b = Book::open(Path::new(&book)).unwrap();
        for p in &b.project.pages {
            if let Ok(pg) = crate::library::read_page(&b, &p.id) {
                for l in pg.lines.iter().filter(|l| !l.rubies.is_empty()) {
                    let rs: Vec<String> = l.rubies.iter().map(|r| format!("{}《{}》", r.base, r.text)).collect();
                    println!("{} {}  [{}]", p.id, l.text, rs.join(" "));
                }
            }
        }
    }
}
