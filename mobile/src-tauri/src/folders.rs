//! フォルダを選ぶ画面と本棚（Android 版）
//!
//! 本棚に載せるもの（アプリのデータフォルダの folders.json）：
//! - works：本のフォルダ（対象フォルダの中の _tomBinder）
//! - roots：本を探すフォルダ（Syncthing の同期先など、対象フォルダをいくつも入れたフォルダ）。
//!   すぐ下のフォルダに _tomBinder があれば本棚に出す（同期で本が増えれば、そのまま出る）
//!
//! 本棚のカードの「確認済み n ページ」はページのファイルをすべて読むので、pages/ と project.json の
//! 更新日時が変わっていなければ前の結果（summaries.json）を使う。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tombinder_core::project::{inplace_book, natural_cmp, WORK_DIR};
use tombinder_core::{library, shelf};

/// フォルダを選ぶ画面の最初の場所
pub fn home_dir() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from("/storage/emulated/0")
    } else {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
    }
}

/// フォルダの中を読めるか（「すべてのファイルへのアクセス」の許可の目安）
pub fn can_read(dir: &Path) -> bool {
    std::fs::read_dir(dir).map(|mut rd| rd.next().is_some()).unwrap_or(false)
}

// ───────── フォルダを選ぶ画面 ─────────

#[derive(Serialize)]
pub struct DirEntryView {
    pub name: String,
    pub path: String,
    /// 中に本（_tomBinder）がある
    pub book: bool,
}

#[derive(Serialize)]
pub struct DirView {
    pub path: String,
    pub parent: Option<String>,
    pub dirs: Vec<DirEntryView>,
    /// このフォルダそのものが本（中に _tomBinder がある、または本のフォルダ）
    pub book: bool,
    /// すぐ下のフォルダにある本の数
    pub books_inside: usize,
}

pub fn list_dir(dir: &Path) -> Result<DirView, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("フォルダを読めません：{}（{e}）", dir.display()))?;
    let mut dirs: Vec<DirEntryView> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            // 隠しフォルダと作業用フォルダは出さない（作業用フォルダは親を選べば開ける）
            if name.starts_with('.') || name == WORK_DIR {
                return None;
            }
            let path = e.path();
            Some(DirEntryView { book: inplace_book(&path).is_some(), path: path.to_string_lossy().into(), name })
        })
        .collect();
    dirs.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(DirView {
        path: dir.to_string_lossy().into(),
        parent: dir.parent().map(|p| p.to_string_lossy().into()),
        book: inplace_book(dir).is_some() || dir.join("project.json").is_file(),
        books_inside: dirs.iter().filter(|d| d.book).count(),
        dirs,
    })
}

// ───────── 本棚 ─────────

#[derive(Debug, Default, Serialize, Deserialize)]
struct Folders {
    #[serde(default)]
    works: Vec<String>,
    #[serde(default)]
    roots: Vec<String>,
}

/// 本棚の1冊分
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookCard {
    pub dir: String,
    pub title: String,
    pub pages: usize,
    pub checked: usize,
    pub ocr_finished: bool,
    pub cover: Option<String>,
    pub source_dir: String,
    /// どこから載ったか（本を探すフォルダから載ったものは、そのフォルダ）
    #[serde(default)]
    pub root: Option<String>,
    /// 前の結果を使うかどうかの目安（pages/ と project.json の更新日時）
    #[serde(default)]
    stamp: (u64, u64),
}

#[derive(Serialize)]
pub struct ShelfView {
    pub books: Vec<BookCard>,
    pub roots: Vec<RootView>,
}

#[derive(Serialize)]
pub struct RootView {
    pub path: String,
    pub exists: bool,
    pub books: usize,
}

#[derive(Serialize)]
pub struct Added {
    /// "book"（本を載せた）／ "root"（本を探すフォルダにした）
    pub kind: String,
    pub title: String,
    pub books: usize,
}

pub struct Store {
    folders_path: PathBuf,
    cache_path: PathBuf,
    lock: Mutex<()>,
}

fn secs(t: std::io::Result<SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn stamp_of(book_dir: &Path) -> (u64, u64) {
    (
        secs(std::fs::metadata(book_dir.join("pages")).and_then(|m| m.modified())),
        secs(std::fs::metadata(book_dir.join("project.json")).and_then(|m| m.modified())),
    )
}

impl Store {
    pub fn new(data_dir: &Path) -> Store {
        let _ = std::fs::create_dir_all(data_dir);
        Store {
            folders_path: data_dir.join("folders.json"),
            cache_path: data_dir.join("summaries.json"),
            lock: Mutex::new(()),
        }
    }

    fn load(&self) -> Folders {
        std::fs::read_to_string(&self.folders_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save(&self, f: &Folders) -> Result<(), String> {
        let json = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
        library::write_atomic(&self.folders_path, json).map_err(|e| format!("本棚を保存できません：{e}"))
    }

    /// 選んだフォルダを本棚に載せる。本なら本を、本の入ったフォルダなら探す場所として
    pub fn add(&self, dir: &Path) -> Result<Added, String> {
        let _g = self.lock.lock().unwrap();
        let mut f = self.load();
        if let Ok(v) = shelf::resolve_folder(dir) {
            if v.book_exists {
                f.works.retain(|w| w != &v.book_dir);
                f.works.insert(0, v.book_dir.clone());
                self.save(&f)?;
                return Ok(Added { kind: "book".into(), title: v.title, books: 1 });
            }
        }
        let n = list_dir(dir)?.books_inside;
        if n == 0 {
            return Err("このフォルダには本（Mac で OCR した _tomBinder）がありません。本の対象フォルダか、それをいくつも入れたフォルダを選んでください".into());
        }
        let p = dir.to_string_lossy().to_string();
        f.roots.retain(|r| r != &p);
        f.roots.push(p);
        self.save(&f)?;
        Ok(Added {
            kind: "root".into(),
            title: dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
            books: n,
        })
    }

    /// 本棚から外す（本のフォルダでも探す場所でも。ファイルは消さない）
    pub fn remove(&self, path: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap();
        let mut f = self.load();
        f.works.retain(|w| w != path);
        f.roots.retain(|r| r != path);
        self.save(&f)
    }

    pub fn shelf(&self) -> ShelfView {
        let _g = self.lock.lock().unwrap();
        let mut f = self.load();
        let mut cache: HashMap<String, BookCard> = std::fs::read_to_string(&self.cache_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut used: HashMap<String, BookCard> = HashMap::new();
        let mut books: Vec<BookCard> = Vec::new();
        let mut card = |dir: &Path, root: Option<&str>, books: &mut Vec<BookCard>| -> bool {
            let key = dir.to_string_lossy().to_string();
            if books.iter().any(|b| b.dir == key) {
                return true;
            }
            let stamp = stamp_of(dir);
            let c = match cache.remove(&key) {
                Some(c) if c.stamp == stamp && stamp != (0, 0) => Some(c),
                _ => library::summary_of(dir).map(|s| BookCard {
                    dir: s.dir,
                    title: s.title,
                    pages: s.pages,
                    checked: s.checked,
                    ocr_finished: s.ocr_finished,
                    cover: s.cover,
                    source_dir: s.source_dir,
                    root: None,
                    stamp,
                }),
            };
            match c {
                Some(mut c) => {
                    c.root = root.map(str::to_string);
                    used.insert(key, c.clone());
                    books.push(c);
                    true
                }
                None => false,
            }
        };
        // 載せた本。なくなったものは外す
        let before = f.works.len();
        let works = std::mem::take(&mut f.works);
        f.works = works.into_iter().filter(|w| card(Path::new(w), None, &mut books)).collect();
        // 探す場所のすぐ下の本
        let mut roots = Vec::new();
        for r in &f.roots {
            let rp = Path::new(r);
            let mut n = 0;
            if let Ok(v) = list_dir(rp) {
                for d in v.dirs.iter().filter(|d| d.book) {
                    if card(&Path::new(&d.path).join(WORK_DIR), Some(r), &mut books) {
                        n += 1;
                    }
                }
            }
            roots.push(RootView { path: r.clone(), exists: rp.is_dir(), books: n });
        }
        if f.works.len() != before {
            let _ = self.save(&f);
        }
        if let Ok(json) = serde_json::to_string(&used) {
            let _ = library::write_atomic(&self.cache_path, json);
        }
        books.sort_by(|a, b| natural_cmp(&a.title, &b.title));
        ShelfView { books, roots }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_book_and_root() {
        let base = std::env::temp_dir().join(format!("tbm-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sync = base.join("Sync");
        let src = sync.join("本A");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("001.jpg"), "x").unwrap();
        std::fs::create_dir_all(sync.join("ほか")).unwrap();
        let store = Store::new(&base.join("data"));
        // まだ本のないフォルダは断る
        assert!(store.add(&sync).is_err());
        assert!(store.add(&src).is_err());
        tombinder_core::project::prepare_book(&src, &base.join("lib"), |_, _| {}).unwrap();
        // 本の入ったフォルダ → 探す場所
        let a = store.add(&sync).unwrap();
        assert_eq!((a.kind.as_str(), a.books), ("root", 1));
        let s = store.shelf();
        assert_eq!(s.books.len(), 1);
        assert_eq!(s.books[0].root.as_deref(), Some(sync.to_string_lossy().as_ref()));
        // 本そのものも載せられる（同じ本は一度だけ出る）
        let b = store.add(&src).unwrap();
        assert_eq!(b.kind, "book");
        let s = store.shelf();
        assert_eq!(s.books.len(), 1);
        assert_eq!(s.roots[0].books, 1);
        // フォルダを選ぶ画面
        let v = list_dir(&sync).unwrap();
        assert_eq!(v.books_inside, 1);
        assert!(v.dirs.iter().any(|d| d.name == "本A" && d.book));
        assert!(list_dir(&src).unwrap().book);
        // 外す
        store.remove(&sync.to_string_lossy()).unwrap();
        store.remove(&src.join(WORK_DIR).to_string_lossy()).unwrap();
        assert!(store.shelf().books.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
