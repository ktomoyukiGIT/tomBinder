// リリースビルドで余計なコンソールを出さない（Windows向け。Macでは影響なし）
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod images;
mod imgcheck;
mod menu;
mod ocr;
mod pdf;
mod relines;
mod ruby_read;
mod settings;
mod update;

// 中心部（段階8で core/ に切り出し。Android 版と共有）。crate::convert などの名前で使えるようにする
use tombinder_core::{binder, conflict, convert, library, project, shelf};

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

struct AppState {
    ocr: Arc<ocr::OcrState>,
    /// 校正の「画像で調べる」
    imgcheck: Arc<imgcheck::CheckState>,
    /// 本の保存先の外にあって、画像を出してよい本のフォルダ（段階6までの形の本で、開いたもの）
    book_dirs: Mutex<Vec<PathBuf>>,
}

impl AppState {
    fn allow_book(&self, dir: &std::path::Path) {
        let mut v = self.book_dirs.lock().unwrap();
        if !v.iter().any(|d| d == dir) {
            v.push(dir.to_path_buf());
        }
    }
}

#[tauri::command]
fn get_settings(app: AppHandle) -> settings::Settings {
    settings::load(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, value: settings::Settings) -> Result<(), String> {
    settings::save(&app, &value)
}

#[tauri::command]
async fn check_engine(app: AppHandle) -> settings::EngineStatus {
    settings::check_engine(&settings::load(&app))
}

/// NDLOCR-Lite の新しい公開版が出ているか、今の版が最新か（1日1回まで見に行く）
#[tauri::command]
async fn check_update(app: AppHandle) -> Option<update::Update> {
    update::check(&app, &settings::load(&app))
}

/// この版はもう知らせない
#[tauri::command]
fn hide_update(app: AppHandle, version: String) -> Result<(), String> {
    update::hide(&app, version)
}

/// NDLOCR-Lite の最新の公開版のページをブラウザで開く
#[tauri::command]
fn open_update_page() -> Result<(), String> {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(cmd).arg(update::RELEASE_PAGE).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// OCRエンジン（エンジンパックの zip）を入れる。zip を渡さなければファイルを選ぶ画面を出す。
/// 進み具合は "engine-progress" で知らせる。取り消したら None
#[tauri::command]
async fn install_engine(
    app: AppHandle,
    state: State<'_, AppState>,
    zip: Option<String>,
) -> Result<Option<engine::InstallResult>, String> {
    if state.ocr.running.load(Ordering::SeqCst) {
        return Err("OCRの実行中はエンジンを入れ替えられません".into());
    }
    let zip = match zip {
        Some(z) => PathBuf::from(z),
        None => {
            let picked = app
                .dialog()
                .file()
                .set_title("エンジンパック（zip）を選ぶ")
                .add_filter("エンジンパック", &["zip"])
                .blocking_pick_file();
            match picked.and_then(|p| p.into_path().ok()) {
                Some(p) => p,
                None => return Ok(None),
            }
        }
    };
    let app2 = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        engine::install(&zip, |msg| {
            let _ = app2.emit("engine-progress", msg.to_string());
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    // 設定の Python と src をパックのものにする（本の保存先はそのまま）
    let mut s = settings::load(&app);
    s.python = r.python.clone();
    s.ndlocr_src = r.src.clone();
    settings::save(&app, &s)?;
    Ok(Some(r))
}

/// PDF を選ぶ（自炊した PDF から本を作る）
#[tauri::command]
async fn pick_pdf(app: AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .set_title("自炊した PDF を選ぶ")
        .add_filter("PDF", &["pdf", "PDF"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().to_string())
}

/// PDF のページを画像にして、PDF と同じ場所の「PDF の名前」のフォルダに書き出す。
/// そのフォルダを返す（画面はそれを画像のフォルダとして選んだ状態にする）。進み具合は "pdf-progress"
#[tauri::command]
async fn pdf_to_images(app: AppHandle, path: String) -> Result<String, String> {
    let s = settings::load(&app);
    tauri::async_runtime::spawn_blocking(move || {
        pdf::to_images(&s, &PathBuf::from(path), |done, total| {
            let _ = app.emit("pdf-progress", serde_json::json!({ "done": done, "total": total }));
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map(|p| p.to_string_lossy().to_string())
}

/// フォルダ選択ダイアログ
#[tauri::command]
async fn pick_folder(app: AppHandle, title: String) -> Option<String> {
    app.dialog()
        .file()
        .set_title(title)
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().to_string())
}

#[derive(serde::Serialize)]
struct FolderInfo {
    images: usize,
    first: Option<String>,
    last: Option<String>,
    /// 中に作業用フォルダ（_tomBinder）の本がある（段階7）
    book: Option<String>,
}

#[tauri::command]
fn inspect_folder(path: String) -> Result<FolderInfo, String> {
    let dir = PathBuf::from(path);
    let v = project::list_images(&dir)?;
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_string());
    Ok(FolderInfo {
        images: v.len(),
        first: v.first().and_then(name),
        last: v.last().and_then(name),
        book: project::inplace_book(&dir).map(|d| d.to_string_lossy().into()),
    })
}

/// 一括OCRを始める（本は対象フォルダの中の _tomBinder に作る。あれば続きから）
/// 本棚の一覧（works.json。アプリの設定フォルダに置く）
fn registry_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| settings::app_support())
        .join("works.json")
}

fn register_book(app: &AppHandle, dir: &str) {
    shelf::register(&registry_path(app), dir);
}

#[tauri::command]
fn start_ocr(app: AppHandle, state: State<AppState>, source: String) -> Result<(), String> {
    let st = state.ocr.clone();
    if st.running.swap(true, Ordering::SeqCst) {
        return Err("OCRを実行中です".into());
    }
    st.cancel.store(false, Ordering::SeqCst);
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        st.running.store(false, Ordering::SeqCst);
        return Err(engine.message);
    }
    let reg = registry_path(&app);
    std::thread::spawn(move || ocr::run(app, st, s, PathBuf::from(source), reg));
    Ok(())
}

/// 本のページを OCR し直す（そのページの OCR の結果と修正は消える）。ids が空なら未処理のページだけ
#[tauri::command]
fn ocr_pages(app: AppHandle, state: State<AppState>, dir: String, ids: Vec<String>) -> Result<(), String> {
    if state.imgcheck.running.load(Ordering::SeqCst) {
        return Err("校正の「画像で調べる」が動いています。終わるのを待つか、校正の画面でやめてください".into());
    }
    let st = state.ocr.clone();
    if st.running.swap(true, Ordering::SeqCst) {
        return Err("OCRを実行中です".into());
    }
    st.cancel.store(false, Ordering::SeqCst);
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        st.running.store(false, Ordering::SeqCst);
        return Err(engine.message);
    }
    std::thread::spawn(move || ocr::rerun(app, st, s, PathBuf::from(dir), ids));
    Ok(())
}

/// 行を読み直す（候補を返すだけで、ファイルは変えない）
#[tauri::command]
async fn reocr_lines(app: AppHandle, dir: String, id: String, lines: Vec<usize>) -> Result<Vec<relines::LineResult>, String> {
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        return Err(engine.message);
    }
    tauri::async_runtime::spawn_blocking(move || relines::read_lines(&s, &PathBuf::from(dir), &id, &lines))
        .await
        .map_err(|e| e.to_string())?
}

/// 校正の箇所（字が少ない行など）を読み直し、候補をよさそうな順に返す（ファイルは変えない）
#[tauri::command]
async fn proof_reread(app: AppHandle, dir: String, items: Vec<(String, usize)>) -> Result<Vec<relines::ProofRead>, String> {
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        return Err(engine.message);
    }
    tauri::async_runtime::spawn_blocking(move || relines::read_for_proof(&app, &s, &PathBuf::from(dir), &items))
        .await
        .map_err(|e| e.to_string())?
}

/// 校正の「括弧の対」の行を読み直し、抜けた括弧の候補を image_check.json に書く（ページのファイルは変えない）
#[tauri::command]
async fn proof_reread_brackets(app: AppHandle, dir: String, items: Vec<(String, usize)>) -> Result<usize, String> {
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        return Err(engine.message);
    }
    tauri::async_runtime::spawn_blocking(move || {
        relines::read_brackets(&s, &PathBuf::from(dir), &items, |done, total| {
            let _ = app.emit("proof-reread-progress", serde_json::json!({ "done": done, "total": total }));
        })
    })
    .await
        .map_err(|e| e.to_string())?
}

/// 「読み直す」の印の行をまとめて読み直し、候補をページのファイルに書く（2026-11-14）
#[tauri::command]
async fn reread_flagged(app: AppHandle, dir: String) -> Result<relines::FlagReport, String> {
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        return Err(engine.message);
    }
    tauri::async_runtime::spawn_blocking(move || relines::read_flagged(&app, &s, &PathBuf::from(dir)))
        .await
        .map_err(|e| e.to_string())?
}

/// 本を削除する：確認してから、処理データフォルダをゴミ箱に入れ、本棚から外す。やめたら false
#[tauri::command]
async fn delete_book(app: AppHandle, state: State<'_, AppState>, dir: String) -> Result<bool, String> {
    if state.ocr.running.load(Ordering::SeqCst) {
        return Err("OCRの実行中は削除できません".into());
    }
    let dirp = PathBuf::from(&dir);
    let title = project::Book::open(&dirp).map(|b| b.project.title).unwrap_or_else(|_| dir.clone());
    let mut msg = format!("「{title}」を削除しますか？\n\n次のものを{TRASH}に入れます。\n・処理データフォルダ：{dir}");
    if dirp.file_name().map_or(false, |n| n == project::WORK_DIR) {
        msg += "\n　（対象フォルダの中の作業用フォルダ。OCRの結果と修正がすべて消えます）";
    }
    msg += "\n\n対象フォルダの画像はそのまま残ります。";
    let ok = app
        .dialog()
        .message(msg)
        .title("本を削除")
        .kind(tauri_plugin_dialog::MessageDialogKind::Warning)
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(format!("{TRASH}に入れる"), "やめる".into()))
        .blocking_show();
    if !ok {
        return Ok(false);
    }
    if dirp.exists() {
        move_to_trash(&[dirp])?;
    }
    let p = registry_path(&app);
    let mut r = shelf::Registry::load(&p);
    r.remove(&dir);
    r.save(&p)?;
    Ok(true)
}

/// 段階6までの本（本の保存先・画像のコピー）を、対象フォルダの中の作業用フォルダへ移す（段階7）。
/// 確かめてから移し、元の本のフォルダはゴミ箱に入れる。移した先を返す（やめたら None）
#[tauri::command]
async fn move_into_source(app: AppHandle, state: State<'_, AppState>, dir: String) -> Result<Option<String>, String> {
    if state.ocr.running.load(Ordering::SeqCst) {
        return Err("OCRの実行中は移せません".into());
    }
    let dirp = PathBuf::from(&dir);
    let book = project::Book::open(&dirp)?;
    let msg = format!(
        "「{}」の処理データを、対象フォルダの中の {} に移しますか？\n\n対象フォルダ：{}\n\n画像はコピーせず、対象フォルダの元の画像を使います。移したあと、元の処理データフォルダ（{dir}）を{TRASH}に入れます。",
        book.project.title,
        project::WORK_DIR,
        book.project.source_dir
    );
    let ok = app
        .dialog()
        .message(msg)
        .title("対象フォルダへ移す")
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom("移す".into(), "やめる".into()))
        .blocking_show();
    if !ok {
        return Ok(None);
    }
    let target = project::move_into_source(&dirp)?;
    let trashed = move_to_trash(&[dirp]);
    let p = registry_path(&app);
    let mut r = shelf::Registry::load(&p);
    r.remove(&dir);
    r.add(&target.to_string_lossy());
    r.save(&p)?;
    state.allow_book(&target);
    if let Err(e) = trashed {
        return Err(format!("移しましたが、元の処理データを{TRASH}に入れられませんでした（{e}）。{dir} は手で消してください"));
    }
    Ok(Some(target.to_string_lossy().into()))
}

/// フォルダを開く（ファイル＞開く…、段階7）。path がなければ選ぶ画面を出す（取り消したら None）。
/// 本があればその本を、なければ対象フォルダとして返す（shelf::resolve_folder）
#[tauri::command]
async fn open_folder(app: AppHandle, state: State<'_, AppState>, path: Option<String>) -> Result<Option<shelf::FolderView>, String> {
    let dir = match path {
        Some(p) => PathBuf::from(p),
        None => {
            let picked = app
                .dialog()
                .file()
                .set_title("開く（自炊画像のフォルダか、本のフォルダ）")
                .blocking_pick_folder()
                .and_then(|p| p.into_path().ok());
            match picked {
                Some(p) => p,
                None => return Ok(None),
            }
        }
    };
    let v = shelf::resolve_folder(&dir)?;
    if v.book_exists {
        state.allow_book(&PathBuf::from(&v.book_dir));
        register_book(&app, &v.book_dir);
    }
    Ok(Some(v))
}

/// ゴミ箱の名前（Windows は「ごみ箱」。ui/main.js の TRASH_NAME と同じ）
const TRASH: &str = if cfg!(windows) { "ごみ箱" } else { "ゴミ箱" };

fn move_to_trash(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    #[allow(unused_mut)]
    let mut ctx = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        // Finder を使う方法は「自動操作」の許可を求められるので、OS の機能で入れる
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        ctx.set_delete_method(DeleteMethod::NsFileManager);
    }
    ctx.delete_all(paths).map_err(|e| format!("{TRASH}に入れられません：{e}"))
}

/// 確認のダイアログ（OK なら true）
#[tauri::command]
async fn confirm(app: AppHandle, title: String, message: String, ok: String) -> bool {
    app.dialog()
        .message(message)
        .title(title)
        .kind(tauri_plugin_dialog::MessageDialogKind::Warning)
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(ok, "やめる".into()))
        .blocking_show()
}

/// 本棚から外す（処理データは消さない）
#[tauri::command]
fn unlist_book(app: AppHandle, dir: String) -> Result<(), String> {
    let p = registry_path(&app);
    let mut r = shelf::Registry::load(&p);
    r.remove(&dir);
    r.save(&p)
}

#[tauri::command]
fn cancel_ocr(state: State<AppState>) {
    state.ocr.cancel.store(true, Ordering::SeqCst);
}

// ───────── 段階3：本の一覧・対照編集 ─────────

#[tauri::command]
async fn list_books(app: AppHandle) -> library::Library {
    shelf::shelf(&registry_path(&app), &PathBuf::from(settings::load(&app).library_dir))
}

#[tauri::command]
async fn open_book(state: State<'_, AppState>, dir: String) -> Result<library::BookView, String> {
    let dir = PathBuf::from(dir);
    let v = library::open_book(&dir)?;
    state.allow_book(&dir);
    Ok(v)
}

#[tauri::command]
async fn load_page(dir: String, id: String) -> Result<convert::Page, String> {
    library::load_page(&PathBuf::from(dir), &id)
}

#[tauri::command]
async fn save_page(dir: String, id: String, edit: library::PageEdit) -> Result<library::PageSummary, String> {
    library::save_page(&PathBuf::from(dir), &id, edit, "Mac")
}

/// ページ一覧から、画像のページ（文字を使わない）にする・やめる
#[tauri::command]
async fn set_picture(dir: String, id: String, on: bool) -> Result<library::PageSummary, String> {
    library::set_picture(&PathBuf::from(dir), &id, on, "Mac")
}

/// 枠の操作（足す・分ける・まとめる。段階9）。結果を返すだけで、ファイルは変えない（保存はふつうの save_page で）
#[tauri::command]
async fn frame_op(dir: String, id: String, op: tombinder_core::frames::FrameOp, lines: Vec<convert::Line>) -> Result<tombinder_core::frames::FrameOut, String> {
    library::frame_op(&PathBuf::from(dir), &id, op, lines)
}

/// 食い違ったページ（Syncthing の NNNN.sync-conflict-….json）を並べる（段階8の③）
#[tauri::command]
async fn conflict_view(dir: String, id: String) -> Result<conflict::ConflictView, String> {
    conflict::view(&PathBuf::from(dir), &id)
}

/// 残すほうを選ぶ（keep はファイル名）。残さなかったほうは本のフォルダの discarded/ へ
#[tauri::command]
async fn resolve_conflict(dir: String, id: String, keep: String) -> Result<library::PageSummary, String> {
    let d = PathBuf::from(dir);
    conflict::resolve(&d, &id, &keep)?;
    library::page_summary(&d, &id)
}

/// ルビを読む（ids が空なら全ページ）。進み具合は "ruby-progress" で知らせる
#[tauri::command]
async fn read_ruby(app: AppHandle, dir: String, ids: Vec<String>) -> Result<ruby_read::Summary, String> {
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        return Err(engine.message);
    }
    tauri::async_runtime::spawn_blocking(move || {
        ruby_read::read_book(&s, &PathBuf::from(dir), &ids, true, |done, total| {
            let _ = app.emit("ruby-progress", (done, total));
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

// ───────── 段階10③：本全体の検索・置換と本の規則 ─────────

#[tauri::command]
async fn search_book(dir: String, query: tombinder_core::search::Query) -> Result<Vec<tombinder_core::search::Hit>, String> {
    tombinder_core::search::find(&PathBuf::from(dir), &query)
}

#[tauri::command]
async fn replace_book(
    dir: String,
    query: tombinder_core::search::Query,
    picks: Vec<tombinder_core::search::Pick>,
    others: Vec<tombinder_core::search::Unpicked>,
    remember: bool,
) -> Result<tombinder_core::search::ReplaceOut, String> {
    tombinder_core::search::replace(&PathBuf::from(dir), &query, picks, others, remember, "Mac")
}

#[tauri::command]
async fn book_rules(dir: String) -> Result<Vec<project::Rule>, String> {
    tombinder_core::search::rules(&PathBuf::from(dir))
}

// ───────── 校正（仕様書15章） ─────────

#[tauri::command]
async fn proof_accept_group(dir: String, group: String, ok: bool) -> Result<(), String> {
    tombinder_core::proof::accept_group(&PathBuf::from(dir), &group, ok)
}

#[tauri::command]
async fn proof_book(dir: String, options: tombinder_core::proof::Options) -> Result<Vec<tombinder_core::proof::Issue>, String> {
    tombinder_core::proof::check(&PathBuf::from(dir), &options)
}

#[tauri::command]
async fn proof_apply(dir: String, fixes: Vec<tombinder_core::proof::Fix>) -> Result<tombinder_core::proof::FixOut, String> {
    tombinder_core::proof::apply(&PathBuf::from(dir), fixes, "Mac")
}

#[tauri::command]
async fn proof_accept(dir: String, items: Vec<tombinder_core::proof::Accept>, ok: bool) -> Result<Vec<String>, String> {
    tombinder_core::proof::accept(&PathBuf::from(dir), items, ok, "Mac")
}

/// 「画像で調べる」をまだしていないページの数
#[tauri::command]
async fn proof_image_todo(dir: String) -> Result<usize, String> {
    Ok(tombinder_core::imgcheck::todo(&project::Book::open(&PathBuf::from(dir))?).len())
}

/// 画像で調べる（本文の行の読み直し・ノンブル・パ行とバ行の字）。結果は本の image_check.json に書く（ページのファイルは変えない）。
/// 1ページ読むごとに "proof-image-progress"（{dir, done, total}）を送る
#[tauri::command]
async fn proof_image_check(app: AppHandle, state: State<'_, AppState>, dir: String) -> Result<imgcheck::Summary, String> {
    if state.ocr.running.load(Ordering::SeqCst) {
        return Err("OCRを実行中です。終わってから調べてください".into());
    }
    let s = settings::load(&app);
    let engine = settings::check_engine(&s);
    if !engine.ok {
        return Err(engine.message);
    }
    let st = state.imgcheck.clone();
    if st.running.swap(true, Ordering::SeqCst) {
        return Err("画像で調べているところです".into());
    }
    st.cancel.store(false, Ordering::SeqCst);
    let st2 = st.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        imgcheck::run(&s, &PathBuf::from(&dir), &st2.cancel, |done, total| {
            let _ = app.emit("proof-image-progress", serde_json::json!({ "dir": dir, "done": done, "total": total }));
        })
    })
    .await;
    st.running.store(false, Ordering::SeqCst);
    r.map_err(|e| e.to_string())?
}

/// 「画像で調べる」を途中でやめる（調べたページの結果は残る）
#[tauri::command]
fn proof_image_stop(state: State<AppState>) {
    state.imgcheck.cancel.store(true, Ordering::SeqCst);
}

/// 書名と著者を直す（書き出しの1行目・2行目）
#[tauri::command]
async fn set_book_meta(dir: String, title: String, author: String) -> Result<(), String> {
    project::set_meta(&PathBuf::from(dir), &title, &author)
}

#[tauri::command]
async fn add_rule(dir: String, rule: project::Rule) -> Result<Vec<project::Rule>, String> {
    tombinder_core::search::add_rule(&PathBuf::from(dir), rule)
}

#[tauri::command]
async fn delete_rule(dir: String, index: usize) -> Result<Vec<project::Rule>, String> {
    tombinder_core::search::delete_rule(&PathBuf::from(dir), index)
}

// ───────── 段階4：結合と書き出し ─────────

/// 1冊分を結合した段落（通し読み用）
#[tauri::command]
async fn book_text(dir: String) -> Result<binder::BookText, String> {
    binder::book_text(&PathBuf::from(dir))
}

/// 対照編集で直している途中のページを、前後のページとつないだ段落（段階5：ページのプレビュー）
#[tauri::command]
async fn page_preview(dir: String, index: usize, edit: library::PageEdit) -> Result<binder::PagePreview, String> {
    binder::page_preview(&PathBuf::from(dir), index, edit)
}

/// 青空文庫形式（UTF-8）で書き出す。保存先はダイアログで選ぶ（取り消したら None）
#[tauri::command]
async fn export_aozora(app: AppHandle, dir: String) -> Result<Option<binder::ExportResult>, String> {
    let dir = PathBuf::from(dir);
    let book = project::Book::open(&dir)?;
    let picked = app
        .dialog()
        .file()
        .set_title("青空文庫形式で書き出す")
        .set_directory(&dir)
        .set_file_name(binder::default_file_name(&book.project.title, &book.project.author))
        .add_filter("テキスト", &["txt"])
        .blocking_save_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    binder::export_to(&dir, &path).map(Some)
}

/// フォルダを見るアプリで開く（ファイルなら、そのファイルを選んだ状態でフォルダを開く）。
/// Mac は Finder（open -R）、Windows はエクスプローラー（explorer /select,）、
/// Linux はファイルマネージャー（ファイルを選ぶのはできないので、それが入っているフォルダを xdg-open で開く）
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    let is_file = p.is_file();
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = std::process::Command::new("open");
        if is_file {
            cmd.arg("-R");
        }
        cmd.arg(&path);
    } else if cfg!(windows) {
        cmd = std::process::Command::new("explorer");
        if is_file {
            // explorer は「/select,"パス"」の形でないと、空白のあるパスで選べない（ふつうの arg だと全体が "" で囲まれる）
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg(format!("/select,\"{}\"", p.display()));
            }
        } else {
            cmd.arg(p);
        }
    } else {
        cmd = std::process::Command::new("xdg-open");
        cmd.arg(if is_file { p.parent().unwrap_or(p) } else { p });
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(AppState {
            ocr: Arc::new(ocr::OcrState::default()),
            imgcheck: Arc::default(),
            book_dirs: Mutex::new(Vec::new()),
        })
        .manage(menu::MenuItems::default())
        .plugin(tauri_plugin_dialog::init())
        // ウィンドウの大きさと位置を覚える
        .plugin(tauri_plugin_window_state::Builder::default().build())
        // 本の画像を画面に出す：tbimg://localhost/full/<パス> ・ /thumb/<パス>
        .register_asynchronous_uri_scheme_protocol("tbimg", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let mut roots = vec![PathBuf::from(settings::load(&app).library_dir)];
                roots.extend(app.state::<AppState>().book_dirs.lock().unwrap().iter().cloned());
                let resp = match images::serve_image(&roots, &path) {
                    Ok((bytes, mime)) => tauri::http::Response::builder()
                        .header("Content-Type", mime)
                        .header("Cache-Control", "max-age=60")
                        .body(bytes),
                    Err((code, msg)) => tauri::http::Response::builder().status(code).body(msg.into_bytes()),
                };
                responder.respond(resp.unwrap());
            });
        })
        .setup(|app| {
            // メニューバー（段階6）
            let m = menu::build(app.handle())?;
            app.set_menu(m)?;
            Ok(())
        })
        .on_menu_event(|app, event| menu::on_event(app, &event.id().0))
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_book_meta,
            pick_pdf,
            pdf_to_images,
            save_settings,
            check_engine,
            check_update,
            hide_update,
            open_update_page,
            install_engine,
            open_folder,
            move_into_source,
            ocr_pages,
            reocr_lines,
            delete_book,
            unlist_book,
            confirm,
            menu::menu_state,
            menu::popup_menu,
            pick_folder,
            inspect_folder,
            start_ocr,
            cancel_ocr,
            reveal,
            list_books,
            open_book,
            load_page,
            save_page,
            set_picture,
            frame_op,
            conflict_view,
            resolve_conflict,
            reread_flagged,
            read_ruby,
            book_text,
            page_preview,
            export_aozora,
            search_book,
            replace_book,
            book_rules,
            add_rule,
            delete_rule,
            proof_book,
            proof_apply,
            proof_accept,
            proof_accept_group,
            proof_reread,
            proof_reread_brackets,
            proof_image_todo,
            proof_image_check,
            proof_image_stop
        ])
        .build(tauri::generate_context!())
        .expect("tomBinder の起動に失敗しました")
        .run(|_app, _event| {});
}
