//! tomBinder の Android 版（確認・修正用。仕様書11章）
//!
//! 中心部（ページの形・読み込み・保存・結合）は core/（tombinder-core）を Mac 版と共有する。
//! ここにあるのは Android 版だけの部分：フォルダを選ぶ・本棚（探す場所）・画像の縮小と配信・
//! 保存の前の「外から変わっていないか」の確認。
//!
//! フォルダの読み書きは「すべてのファイルへのアクセス」（MANAGE_EXTERNAL_STORAGE）を許可してもらい、
//! std::fs をそのまま使う（許可を求めるのは gen/android の MainActivity.kt。mobile/scripts/android_init.sh が書く）。

mod folders;
mod images;

use folders::Store;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use tauri::{AppHandle, Manager, State};
use tombinder_core::{binder, conflict, convert, library, project::Book};

/// pages/*.json の edited_by に書く名前
const EDITED_BY: &str = "Android";

struct AppState {
    store: Store,
    /// 開いたページのファイルの更新日時（保存の前に、同期などで外から変わっていないかを見る）
    opened: Mutex<HashMap<PathBuf, Option<SystemTime>>>,
}

fn page_file(dir: &str, id: &str) -> Result<PathBuf, String> {
    let book = Book::open(Path::new(dir))?;
    Ok(book.pages_dir().join(format!("{id}.json")))
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

// ───────── フォルダ・本棚 ─────────

#[derive(Serialize)]
struct StorageStatus {
    /// 共有ストレージ（/storage/emulated/0）の中を読めるか
    ok: bool,
    /// フォルダを選ぶ画面の最初の場所
    home: String,
    android: bool,
}

#[tauri::command]
fn storage_status() -> StorageStatus {
    let home = folders::home_dir();
    StorageStatus { ok: folders::can_read(&home), home: home.to_string_lossy().into(), android: cfg!(target_os = "android") }
}

#[tauri::command]
async fn list_dir(path: String) -> Result<folders::DirView, String> {
    folders::list_dir(Path::new(&path))
}

#[tauri::command]
async fn add_folder(state: State<'_, AppState>, path: String) -> Result<folders::Added, String> {
    state.store.add(Path::new(&path))
}

#[tauri::command]
async fn list_books(state: State<'_, AppState>) -> Result<folders::ShelfView, String> {
    Ok(state.store.shelf())
}

#[tauri::command]
async fn remove_folder(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state.store.remove(&path)
}

// ───────── 1冊の中身・ページ ─────────

#[tauri::command]
async fn open_book(dir: String) -> Result<library::BookView, String> {
    library::open_book(Path::new(&dir))
}

#[tauri::command]
async fn load_page(state: State<'_, AppState>, dir: String, id: String) -> Result<convert::Page, String> {
    let page = library::load_page(Path::new(&dir), &id)?;
    let f = page_file(&dir, &id)?;
    state.opened.lock().unwrap().insert(f.clone(), mtime(&f));
    Ok(page)
}

/// 枠の操作（足す・分ける・まとめる。段階9）。結果を返すだけで、ファイルは変えない（保存はふつうの save_page で）
#[tauri::command]
async fn frame_op(dir: String, id: String, op: tombinder_core::frames::FrameOp, lines: Vec<convert::Line>) -> Result<tombinder_core::frames::FrameOut, String> {
    library::frame_op(Path::new(&dir), &id, op, lines)
}

/// 保存。開いたあとでファイルが外から（同期などで）変わっていたら、上書きせずに断る
#[tauri::command]
async fn save_page(
    state: State<'_, AppState>,
    dir: String,
    id: String,
    edit: library::PageEdit,
) -> Result<library::PageSummary, String> {
    let f = page_file(&dir, &id)?;
    if let Some(before) = state.opened.lock().unwrap().get(&f) {
        if *before != mtime(&f) {
            return Err("このページはほかの場所（Mac・同期）で変わりました。ページを開き直してください（この画面の変更は保存されていません）".into());
        }
    }
    let summary = library::save_page(Path::new(&dir), &id, edit, EDITED_BY)?;
    state.opened.lock().unwrap().insert(f.clone(), mtime(&f));
    Ok(summary)
}

/// ページ一覧から、画像のページ（文字を使わない）にする・やめる
#[tauri::command]
async fn set_picture(dir: String, id: String, on: bool) -> Result<library::PageSummary, String> {
    library::set_picture(Path::new(&dir), &id, on, EDITED_BY)
}

/// 縦書きのタブ：このページ（段階8の③）
#[tauri::command]
async fn page_preview(dir: String, index: usize, edit: library::PageEdit) -> Result<binder::PagePreview, String> {
    binder::page_preview(Path::new(&dir), index, edit)
}

/// 縦書きのタブ：通し読み（1冊分を結合した段落）
#[tauri::command]
async fn book_text(dir: String) -> Result<binder::BookText, String> {
    binder::book_text(Path::new(&dir))
}

/// 本全体の検索（2026-11-17。Android は検索だけで、置き換えは Mac で）
#[tauri::command]
async fn search_book(dir: String, query: tombinder_core::search::Query) -> Result<Vec<tombinder_core::search::Hit>, String> {
    tombinder_core::search::find(Path::new(&dir), &query)
}

/// 校正の一覧（仕様書15章。字が少ない行の読み直しと、全角半角の「この本ではどちらでもよい」は Mac で）
#[tauri::command]
async fn proof_book(dir: String, options: tombinder_core::proof::Options) -> Result<Vec<tombinder_core::proof::Issue>, String> {
    tombinder_core::proof::check(Path::new(&dir), &options)
}

/// アプリを閉じる（本棚で Android の「戻る」を押したとき）
#[tauri::command]
fn exit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// 候補で直す・つなぐ（Mac と同じ。edited_by は Android）
#[tauri::command]
async fn proof_apply(dir: String, fixes: Vec<tombinder_core::proof::Fix>) -> Result<tombinder_core::proof::FixOut, String> {
    tombinder_core::proof::apply(Path::new(&dir), fixes, "Android")
}

/// 字が少ない行に「読み直す」の印を付ける・外す（読み直しは Mac で）
#[tauri::command]
async fn proof_flag(dir: String, items: Vec<tombinder_core::proof::FlagItem>, on: bool) -> Result<usize, String> {
    tombinder_core::proof::flag(Path::new(&dir), items, on, "Android")
}

#[tauri::command]
async fn proof_accept(dir: String, items: Vec<tombinder_core::proof::Accept>, ok: bool) -> Result<Vec<String>, String> {
    tombinder_core::proof::accept(Path::new(&dir), items, ok, "Android")
}

// ───────── 食い違ったページ（段階8の③） ─────────

#[tauri::command]
async fn conflict_view(dir: String, id: String) -> Result<conflict::ConflictView, String> {
    conflict::view(Path::new(&dir), &id)
}

/// 残すほうを選ぶ（keep はファイル名）。選んだあとはページを開き直してもらう
#[tauri::command]
async fn resolve_conflict(
    state: State<'_, AppState>,
    dir: String,
    id: String,
    keep: String,
) -> Result<library::PageSummary, String> {
    conflict::resolve(Path::new(&dir), &id, &keep)?;
    let f = page_file(&dir, &id)?;
    state.opened.lock().unwrap().remove(&f);
    library::page_summary(Path::new(&dir), &id)
}

fn data_dir(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("tomBinder"))
}

fn cache_dir(app: &AppHandle) -> PathBuf {
    app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir().join("tomBinder-cache")).join("img")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 本の画像を画面に出す：Android は http://tbimg.localhost/full/<パス>、Mac は tbimg://localhost/…
        // 大きな画像はここで縮めて、アプリの一時領域に置く（同期するフォルダは膨らませない）
        .register_asynchronous_uri_scheme_protocol("tbimg", |ctx, request, responder| {
            let cache = cache_dir(ctx.app_handle());
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let resp = match images::serve(&cache, &path) {
                    Ok((bytes, mime)) => tauri::http::Response::builder()
                        .header("Content-Type", mime)
                        .header("Cache-Control", "max-age=300")
                        .body(bytes),
                    Err((code, msg)) => tauri::http::Response::builder().status(code).body(msg.into_bytes()),
                };
                responder.respond(resp.unwrap());
            });
        })
        .setup(|app| {
            let data = data_dir(app.handle());
            let cache = cache_dir(app.handle());
            app.manage(AppState { store: Store::new(&data), opened: Mutex::new(HashMap::new()) });
            // 縮めた画像がたまりすぎないよう、起動のたびに古いものから消す
            std::thread::spawn(move || images::prune(&cache, images::CACHE_MAX_BYTES));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            storage_status,
            list_dir,
            add_folder,
            list_books,
            remove_folder,
            open_book,
            load_page,
            save_page,
            set_picture,
            frame_op,
            page_preview,
            book_text,
            search_book,
            exit_app,
            proof_book,
            proof_apply,
            proof_flag,
            proof_accept,
            conflict_view,
            resolve_conflict
        ])
        .run(tauri::generate_context!())
        .expect("tomBinder の起動に失敗しました");
}
