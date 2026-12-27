//! NDLOCR-Lite（ocr.py）をサイドカーとして呼び出し、一括OCRする。
//!
//! - 未処理ページの画像だけを作業用のフォルダ（Application Support/tomBinder/ocr-queue）にリンクし、
//!   `ocr.py --sourcedir ocr-queue --output ocr` を1回だけ起動する（モデル読み込みは1回で済む）
//!   ※ ocr.py は sourcedir を glob で調べるので、書名に [ ] などがあると画像が見つからない。
//!     そのため作業用のフォルダは本のフォルダの外の、記号のない場所に置く
//! - ocr.py は1枚ごとに XML → JSON → TXT の順で書き出すので、ocr/NNNN.json の出現で
//!   1枚終わったと判断し、その XML を pages/NNNN.json に変換する
//! - 中断しても、次回は ocr/NNNN.json がないページだけを処理する

use crate::convert;
use crate::project::{self, Book};
use crate::settings::Settings;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
pub struct OcrState {
    pub running: AtomicBool,
    pub cancel: AtomicBool,
}

#[derive(Clone, Serialize)]
pub struct Progress {
    /// "copy"（画像のコピー）／"ocr"（OCR中）
    pub phase: String,
    pub done: usize,
    pub total: usize,
    pub page: Option<String>,
    pub elapsed: f64,
    pub book_dir: String,
}

#[derive(Clone, Serialize)]
pub struct Done {
    pub ok: bool,
    pub cancelled: bool,
    pub message: String,
    pub book_dir: String,
    pub pages: usize,
    pub converted: usize,
    pub failed: Vec<String>,
}

/// ocr/NNNN.xml を pages/NNNN.json にする（既にあれば上書きしない＝手で直した内容を守る）
pub fn convert_page(book: &Book, id: &str, image: &str) -> Result<bool, String> {
    let out = book.pages_dir().join(format!("{id}.json"));
    if out.is_file() {
        return Ok(false);
    }
    let xml_path = book.ocr_dir().join(format!("{id}.xml"));
    let xml = std::fs::read_to_string(&xml_path).map_err(|e| format!("{id}: XMLを読めません：{e}"))?;
    let page = convert::convert_xml(&xml, image).map_err(|e| format!("{id}: {e}"))?;
    let json = serde_json::to_string_pretty(&page).map_err(|e| e.to_string())?;
    // 途中で止まって壊れたファイルが残ると、「もうある」として作り直されなくなるので、一時ファイルを通す
    crate::library::write_atomic(&out, json).map_err(|e| format!("{id}: 書き込めません：{e}"))?;
    Ok(true)
}

/// XML はあるのに pages/*.json がないページをまとめて変換する
fn convert_all(book: &Book, failed: &mut Vec<String>) -> usize {
    let mut n = 0;
    for p in &book.project.pages {
        if book.ocr_dir().join(format!("{}.xml", p.id)).is_file() {
            match convert_page(book, &p.id, &p.image) {
                Ok(true) => n += 1,
                Ok(false) => {}
                Err(e) => failed.push(e),
            }
        }
    }
    n
}

/// ocr.py に渡す作業用フォルダ。glob の記号（* ? [ ]）を含まない場所にする
pub fn queue_dir() -> PathBuf {
    let q = crate::settings::app_support().join("ocr-queue");
    if has_glob_chars(&q) {
        std::env::temp_dir().join("tombinder-ocr-queue")
    } else {
        q
    }
}

fn has_glob_chars(p: &Path) -> bool {
    p.to_string_lossy().chars().any(|c| matches!(c, '*' | '?' | '[' | ']'))
}

fn make_queue(book: &Book, pending: &[project::PageEntry]) -> Result<PathBuf, String> {
    // 段階5までは本のフォルダの中に作っていた。残っていれば消す
    let _ = std::fs::remove_dir_all(book.dir.join(".queue"));
    let q = queue_dir();
    if q.exists() {
        std::fs::remove_dir_all(&q).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&q).map_err(|e| e.to_string())?;
    for p in pending {
        // ocr.py は「拡張子を除いたファイル名」で結果を書くので、ページ番号の名前でリンクする
        // （対象フォルダの中の本では、画像は元の名前のまま）
        let src = book.images_dir().join(&p.image);
        let ext = Path::new(&p.image).extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "jpg".into());
        let dst = q.join(format!("{}.{ext}", p.id));
        #[cfg(unix)]
        std::os::unix::fs::symlink(&src, &dst).map_err(|e| e.to_string())?;
        // Windows のシンボリックリンクは管理者の許可が要るので、ハードリンク（同じドライブなら一瞬）。
        // ドライブが違うなどで作れなければコピーする
        #[cfg(not(unix))]
        if std::fs::hard_link(&src, &dst).is_err() {
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
    }
    Ok(q)
}

fn pipe_lines<R: std::io::Read + Send + 'static>(
    r: R,
    app: AppHandle,
    tail: Arc<Mutex<VecDeque<String>>>,
) {
    std::thread::spawn(move || {
        for line in BufReader::new(r).lines().map_while(Result::ok) {
            let _ = app.emit("ocr-log", &line);
            let mut t = tail.lock().unwrap();
            t.push_back(line);
            if t.len() > 30 {
                t.pop_front();
            }
        }
    });
}

fn fail(msg: String, dir: &Path) -> Done {
    Done {
        ok: false,
        cancelled: false,
        message: msg,
        book_dir: dir.to_string_lossy().into(),
        pages: 0,
        converted: 0,
        failed: vec![],
    }
}

pub fn run(app: AppHandle, state: Arc<OcrState>, settings: Settings, source: PathBuf, registry: PathBuf) {
    let started = Instant::now();
    let finish = |d: Done| {
        let _ = app.emit("ocr-done", d);
        state.running.store(false, Ordering::SeqCst);
    };

    // 1. 本のフォルダを用意（画像をコピー）
    let library = PathBuf::from(&settings.library_dir);
    let book = match project::prepare_book(&source, &library, |done, total| {
        let _ = app.emit(
            "ocr-progress",
            Progress {
                phase: "copy".into(),
                done,
                total,
                page: None,
                elapsed: started.elapsed().as_secs_f64(),
                book_dir: String::new(),
            },
        );
    }) {
        Ok(b) => b,
        Err(e) => return finish(fail(e, &library)),
    };
    // 本棚に載せる
    crate::shelf::register(&registry, &book.dir.to_string_lossy());
    run_book(&app, &state, &settings, book, started, finish);
}

/// 本のフォルダの ids のページを OCR し直す（OCRの結果と、そのページの修正を消してから一括OCRと同じ処理をする）。
/// ほかに未処理のページがあれば、それも一緒に処理する
pub fn rerun(app: AppHandle, state: Arc<OcrState>, settings: Settings, dir: PathBuf, ids: Vec<String>) {
    let started = Instant::now();
    let finish = |d: Done| {
        let _ = app.emit("ocr-done", d);
        state.running.store(false, Ordering::SeqCst);
    };
    let book = match Book::open(&dir) {
        Ok(b) => b,
        Err(e) => return finish(fail(e, &dir)),
    };
    for id in &ids {
        forget_page(&book, id);
    }
    run_book(&app, &state, &settings, book, started, finish);
}

/// ページの OCR の結果（ocr/NNNN.*）と pages/NNNN.json を消す（次の OCR で作り直される）
pub fn forget_page(book: &Book, id: &str) {
    if let Ok(rd) = std::fs::read_dir(book.ocr_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.file_stem().map_or(false, |s| s == id) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    let _ = std::fs::remove_file(book.pages_dir().join(format!("{id}.json")));
    let _ = tombinder_core::imgcheck::forget(book, id);
}

fn run_book(app: &AppHandle, state: &OcrState, settings: &Settings, book: Book, started: Instant, finish: impl Fn(Done)) {
    let book_dir = book.dir.to_string_lossy().to_string();
    let total = book.project.pages.len();
    let mut failed = Vec::new();
    // この OCR で作るページ（あとで字が少ない行を読み直す。手で直したページには触らない）
    let fresh: Vec<String> =
        book.project.pages.iter().filter(|p| !book.pages_dir().join(format!("{}.json", p.id)).is_file()).map(|p| p.id.clone()).collect();

    // 2. 前回 XML まで出来ていたページを変換
    let mut converted = convert_all(&book, &mut failed);

    let pending = book.pending();
    let emit_progress = |done: usize, page: Option<String>| {
        let _ = app.emit(
            "ocr-progress",
            Progress {
                phase: "ocr".into(),
                done,
                total,
                page,
                elapsed: started.elapsed().as_secs_f64(),
                book_dir: book_dir.clone(),
            },
        );
    };
    let mut done = total - pending.len();
    emit_progress(done, None);

    let mut cancelled = false;
    let mut exit_msg = String::new();

    if !pending.is_empty() {
        // 3. ocr.py を起動
        let queue = match make_queue(&book, &pending) {
            Ok(q) => q,
            Err(e) => return finish(fail(format!("作業フォルダを作れません：{e}"), &book.dir)),
        };
        let child = crate::settings::python_command(settings)
            .arg(Path::new(&settings.ndlocr_src).join("ocr.py"))
            .arg("--sourcedir")
            .arg(&queue)
            .arg("--output")
            .arg(book.ocr_dir())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return finish(fail(format!("NDLOCR-Lite を起動できません：{e}"), &book.dir)),
        };
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        if let Some(o) = child.stdout.take() {
            pipe_lines(o, app.clone(), tail.clone());
        }
        if let Some(e) = child.stderr.take() {
            pipe_lines(e, app.clone(), tail.clone());
        }

        // 4. 1枚終わるごとに変換して進み具合を知らせる
        let mut waiting: Vec<project::PageEntry> = pending.clone();
        let status = loop {
            let exited = child.try_wait();
            waiting.retain(|p| {
                if book.ocr_dir().join(format!("{}.json", p.id)).is_file() {
                    match convert_page(&book, &p.id, &p.image) {
                        Ok(true) => converted += 1,
                        Ok(false) => {}
                        Err(e) => failed.push(e),
                    }
                    done += 1;
                    emit_progress(done, Some(p.id.clone()));
                    false
                } else {
                    true
                }
            });
            match exited {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {}
                Err(e) => {
                    exit_msg = format!("プロセスの状態を取得できません：{e}");
                    break None;
                }
            }
            if state.cancel.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                cancelled = true;
                break None;
            }
            std::thread::sleep(Duration::from_millis(300));
        };
        std::thread::sleep(Duration::from_millis(200)); // ログの読み残しを待つ
        if let Some(st) = status {
            if !st.success() {
                let t = tail.lock().unwrap();
                exit_msg = format!(
                    "NDLOCR-Lite が異常終了しました（{st}）\n{}",
                    t.iter().rev().take(8).rev().cloned().collect::<Vec<_>>().join("\n")
                );
            }
        }
        let _ = std::fs::remove_dir_all(&queue);
    }

    // 5. 仕上げ
    converted += convert_all(&book, &mut failed);

    // 6. ルビを読む（まだ読んでいないページだけ。失敗してもOCRの結果は残す）
    let mut ruby_msg = String::new();
    if !cancelled {
        let ids: Vec<String> = book
            .project
            .pages
            .iter()
            .filter(|p| crate::library::read_page(&book, &p.id).map_or(false, |pg| !pg.ruby_read && !pg.picture))
            .map(|p| p.id.clone())
            .collect();
        if !ids.is_empty() {
            let n = ids.len();
            let _ = app.emit(
                "ocr-progress",
                Progress { phase: "ruby".into(), done: 0, total: n, page: None, elapsed: started.elapsed().as_secs_f64(), book_dir: book.dir.to_string_lossy().into() },
            );
            let r = crate::ruby_read::read_book(settings, &book.dir, &ids, true, |done, total| {
                let _ = app.emit(
                    "ocr-progress",
                    Progress { phase: "ruby".into(), done, total, page: None, elapsed: started.elapsed().as_secs_f64(), book_dir: book.dir.to_string_lossy().into() },
                );
            });
            ruby_msg = match r {
                Ok(s) => format!("\n{}", s.message),
                Err(e) => format!("\nルビの読み取りに失敗しました：{e}"),
            };
        }
    }
    // 7. 字が少ない行（NDLOCR-Lite が行の途中を読み落としたもの）を、切り抜き方を変えて読み直す
    //    （仕様書15章の「字が少ない」。読み落としのない読みが見つかった行だけ、その読みにする）
    if !cancelled {
        let ids: Vec<String> = fresh.into_iter().filter(|id| book.pages_dir().join(format!("{id}.json")).is_file()).collect();
        let r = crate::relines::reread_short(settings, &book.dir, &ids, |done, n| {
            let _ = app.emit(
                "ocr-progress",
                Progress { phase: "reread".into(), done, total: n, page: None, elapsed: started.elapsed().as_secs_f64(), book_dir: book.dir.to_string_lossy().into() },
            );
        });
        match r {
            Ok((0, _)) => {}
            Ok((n, fixed)) => ruby_msg += &format!("\n字が少ない行を{n}行読み直し、{fixed}行を読み落としのない読みにしました（残りは校正の「字が少ない」で）"),
            Err(e) => ruby_msg += &format!("\n字が少ない行の読み直しに失敗しました：{e}"),
        }
    }
    let remaining = book.pending().len();
    let mut book = book;
    if remaining == 0 && !cancelled {
        book.project.ocr.finished = Some(project::now_string());
        let _ = book.save();
    }
    let ok = !cancelled && remaining == 0 && failed.is_empty() && exit_msg.is_empty();
    let message = if cancelled {
        format!("中断しました（{}／{} ページ済み）。ページ一覧の「未OCRのページをOCR」か、同じ画像フォルダをもう一度選ぶと続きから処理します。", total - remaining, total)
    } else if ok {
        format!("{} ページのOCRが終わりました（{:.0}秒）{}", total, started.elapsed().as_secs_f64(), ruby_msg)
    } else if !exit_msg.is_empty() {
        exit_msg
    } else {
        format!("{} ページが未処理です。ページ一覧の「未OCRのページをOCR」でやり直せます", remaining)
    };
    finish(Done {
        ok,
        cancelled,
        message,
        book_dir: book.dir.to_string_lossy().into(),
        pages: total,
        converted,
        failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_is_glob_safe() {
        assert!(has_glob_chars(Path::new("/x/(一般小説) [著者] 書名")));
        assert!(!has_glob_chars(&queue_dir()));
    }
}
