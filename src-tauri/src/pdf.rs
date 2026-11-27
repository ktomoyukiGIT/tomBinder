//! PDF から本を作る：scripts/pdf_pages.py で PDF のページを画像にして、PDF と同じ場所の
//! 「PDF の名前」のフォルダに書き出す。そのあとは、画像のフォルダを選んだときと同じ（一括OCR）。
//! スクリプトは OCR エンジン（エンジンパック）の Python で動かす（pypdf・pypdfium2 を使う）

use crate::settings::Settings;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// pdf_pages.py を置く場所（アプリに埋め込んだものを書き出す）
fn script_path() -> Result<PathBuf, String> {
    let dir = crate::settings::app_support();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join("pdf_pages.py");
    let body = include_str!("../../scripts/pdf_pages.py");
    if std::fs::read_to_string(&p).ok().as_deref() != Some(body) {
        std::fs::write(&p, body).map_err(|e| format!("pdf_pages.py を書き出せません：{e}"))?;
    }
    Ok(p)
}

/// 画像を書き出すフォルダ：PDF と同じ場所の「PDF の名前」（拡張子を除く）
pub fn out_dir(pdf: &Path) -> Result<PathBuf, String> {
    let stem = pdf.file_stem().ok_or("PDF の名前が読めません")?;
    let parent = pdf.parent().ok_or("PDF の場所が読めません")?;
    Ok(parent.join(stem))
}

/// PDF のページを画像にする。書き出したフォルダを返す。
/// すでにそのフォルダに画像があれば、書き出し直さずにそのフォルダを返す（続きから OCR できるように）。
/// `on_progress(済みのページ数, 全ページ数)` で進み具合を知らせる
pub fn to_images(settings: &Settings, pdf: &Path, mut on_progress: impl FnMut(usize, usize)) -> Result<PathBuf, String> {
    if !pdf.is_file() {
        return Err(format!("PDF が見つかりません：{}", pdf.display()));
    }
    let out = out_dir(pdf)?;
    if crate::project::list_images(&out).map_or(false, |v| !v.is_empty()) {
        return Ok(out);
    }
    if !Path::new(&settings.python).is_file() {
        return Err("PDF を読むには OCRエンジンが要ります。先に ファイル＞OCRエンジンを入れる… で入れてください".into());
    }
    let script = script_path()?;
    let mut child = crate::settings::python_command(settings)
        .arg(&script)
        .arg("--pdf")
        .arg(pdf)
        .arg("--out")
        .arg(&out)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("PDF を読むプログラムを起動できません：{e}"))?;
    let mut error = None;
    if let Some(stdout) = child.stdout.take() {
        for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            if let (Some(d), Some(t)) = (v["done"].as_u64(), v["total"].as_u64()) {
                on_progress(d as usize, t as usize);
            } else if let Some(e) = v["error"].as_str() {
                error = Some(e.to_string());
            }
        }
    }
    let mut stderr = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut e, &mut stderr);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        let why = error.unwrap_or_else(|| stderr.lines().last().unwrap_or("").to_string());
        return Err(format!("PDF をページの画像にできませんでした：{why}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実際のエンジンで PDF を画像にする：TB_PDF=<PDF のパス> cargo test pdf_e2e -- --ignored --nocapture
    /// （PDF と同じ場所に「PDF の名前」のフォルダができる）
    #[test]
    #[ignore]
    fn pdf_e2e() {
        let pdf = std::env::var("TB_PDF").expect("TB_PDF に PDF のパスを入れる");
        let mut last = (0, 0);
        let out = to_images(&Settings::default(), Path::new(&pdf), |d, t| last = (d, t)).unwrap();
        let n = crate::project::list_images(&out).unwrap().len();
        println!("{} に {n} 枚（進み具合 {:?}）", out.display(), last);
        assert!(n > 0 && last.0 == last.1);
    }

    #[test]
    fn out_dir_next_to_pdf() {
        assert_eq!(out_dir(Path::new("/x/自炊/本の名前.pdf")).unwrap(), PathBuf::from("/x/自炊/本の名前"));
    }
}
