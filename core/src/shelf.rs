//! 本棚（works.json）と、フォルダを開くときの判定（段階7）
//!
//! 本のフォルダは対象フォルダ（自炊画像のフォルダ）の中の作業用フォルダ（_tomBinder）。
//! 本棚に載せるのはその本のフォルダの場所で、アプリの設定フォルダの works.json に覚える。
//! 段階6までの作業ファイル（*.tbwork）は、2026-11-13 に取り扱いをやめた（works.json に残っていれば外す）。

use crate::project::Book;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 開いたフォルダの様子（画面に返す）
#[derive(Debug, Clone, Serialize)]
pub struct FolderView {
    pub title: String,
    pub source_dir: String,
    pub book_dir: String,
    /// 本（project.json）がある
    pub book_exists: bool,
    /// 対象フォルダがある
    pub source_exists: bool,
}

/// 本棚に載せる本のフォルダの一覧（アプリの設定フォルダの works.json）
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Registry {
    #[serde(default)]
    pub works: Vec<String>,
}

impl Registry {
    pub fn load(path: &Path) -> Registry {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::library::write_atomic(path, json).map_err(|e| e.to_string())
    }
    /// 本のフォルダを載せる（同じものがあれば先頭へ）
    pub fn add(&mut self, dir: &str) {
        self.works.retain(|w| w != dir);
        self.works.insert(0, dir.to_string());
    }
    pub fn remove(&mut self, dir: &str) {
        self.works.retain(|w| w != dir);
    }
}

/// 本棚に載せる（同じものがあれば先頭へ）
pub fn register(reg_path: &Path, entry: &str) {
    let mut r = Registry::load(reg_path);
    r.add(entry);
    let _ = r.save(reg_path);
}

/// 選んだフォルダから開くものを決める（ファイル＞開く…、段階7）。
/// - 中に作業用フォルダ（_tomBinder）があれば、その本
/// - フォルダそのものが本のフォルダ（project.json がある。_tomBinder や段階6までの本）なら、その本
/// - 画像があれば、まだ本のない対象フォルダ（一括OCRへ）
pub fn resolve_folder(dir: &Path) -> Result<FolderView, String> {
    let view = |book_dir: &Path| -> Result<FolderView, String> {
        let b = Book::open(book_dir)?;
        let src = if b.is_inplace() { b.images_dir() } else { PathBuf::from(&b.project.source_dir) };
        Ok(FolderView {
            title: b.project.title.clone(),
            source_exists: src.is_dir(),
            source_dir: src.to_string_lossy().into(),
            book_dir: book_dir.to_string_lossy().into(),
            book_exists: true,
        })
    };
    if let Some(d) = crate::project::inplace_book(dir) {
        return view(&d);
    }
    if dir.join("project.json").is_file() {
        return view(dir);
    }
    let n = crate::project::list_images(dir)?.len();
    if n == 0 {
        return Err(format!("このフォルダには本も画像もありません：{}", dir.display()));
    }
    Ok(FolderView {
        title: dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        source_dir: dir.to_string_lossy().into(),
        book_dir: String::new(),
        book_exists: false,
        source_exists: true,
    })
}

/// 本棚：載せた本のフォルダと、本の保存先にある本（段階6までの形）。なくなったものは一覧から外す
pub fn shelf(reg_path: &Path, library: &Path) -> crate::library::Library {
    let mut reg = Registry::load(reg_path);
    let mut books = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    let before = reg.works.len();
    reg.works.retain(|w| {
        let dir = PathBuf::from(w);
        let Some(b) = crate::library::summary_of(&dir) else { return false };
        if !seen.contains(&dir) {
            seen.push(dir);
            books.push(b);
        }
        true
    });
    if reg.works.len() != before {
        let _ = reg.save(reg_path);
    }
    let lib = crate::library::list_books(library);
    for b in lib.books {
        if !seen.iter().any(|d| d == Path::new(&b.dir)) {
            books.push(b);
        }
    }
    crate::library::Library { dir: lib.dir, books }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_and_resolve() {
        let base = std::env::temp_dir().join(format!("tb-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("(一般小説) [著者] 本");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("001.jpg"), "x").unwrap();
        // 本のないフォルダ：対象フォルダとして返す
        let v = resolve_folder(&src).unwrap();
        assert!(!v.book_exists && v.source_exists && v.book_dir.is_empty());
        let lib = base.join("lib");
        let b = crate::project::prepare_book(&src, &lib, |_, _| {}).unwrap();
        // 対象フォルダを選んでも、_tomBinder を選んでも、その本
        for d in [&src, &b.dir] {
            let v = resolve_folder(d).unwrap();
            assert!(v.book_exists);
            assert_eq!(PathBuf::from(&v.book_dir), b.dir);
            assert_eq!(PathBuf::from(&v.source_dir), src);
        }
        assert!(resolve_folder(&base).is_err()); // 本も画像もない
        // 本棚：載せた本と、なくなったもの・作業ファイル（段階6）は外す
        let reg = base.join("works.json");
        register(&reg, &b.dir.to_string_lossy());
        register(&reg, "/nonexistent/x.tbwork");
        let s = shelf(&reg, &lib);
        assert_eq!(s.books.len(), 1);
        assert!(s.books[0].inplace);
        assert_eq!(Registry::load(&reg).works, vec![b.dir.to_string_lossy().to_string()]);
        let _ = std::fs::remove_dir_all(&base);
    }
}
