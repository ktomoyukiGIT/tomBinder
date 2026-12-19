//! SoraEPUB への受け渡しの見本：tests/handoff/ の本（作り物）を、アプリと同じ書き出しで1冊のテキストにし、
//! expected.txt と比べる。確かめるのは tomBinder の書き出しだけで、SoraEPUB で読めることは確かめていない。
//!
//! 書き出しの決まりを変えて expected.txt を直すときは、違いを1つずつ見てから手で直す（作り直す仕組みは置かない）。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tombinder_core::{binder, library};

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/handoff")
}

/// 見本を一時フォルダに写す（元の見本には書かない）
fn copy(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tombinder-handoff-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::copy(src().join("project.json"), dir.join("project.json")).unwrap();
    for f in fs::read_dir(src().join("pages")).unwrap().flatten() {
        fs::copy(f.path(), dir.join("pages").join(f.file_name())).unwrap();
    }
    dir
}

/// フォルダの中の全ファイルの中身
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for f in fs::read_dir(dir).unwrap().flatten() {
        if f.path().is_dir() {
            out.extend(files(&f.path()));
        } else {
            out.insert(f.path(), fs::read(f.path()).unwrap());
        }
    }
    out
}

#[test]
fn export_same_as_expected() {
    let dir = copy("export");
    let before = files(&dir);
    let out = dir.join("out.txt");
    let r = binder::export_to(&dir, &out).unwrap();
    let got = fs::read(&out).unwrap();
    assert_eq!(String::from_utf8(got.clone()).unwrap(), fs::read_to_string(src().join("expected.txt")).unwrap());
    assert!(!got.contains(&b'\r'), "改行は LF だけ");
    assert!(!got.starts_with(&[0xEF, 0xBB, 0xBF]), "BOM は付けない");
    assert_eq!((r.unchecked, r.not_ready), (1, 0));
    // 書き出しても、ページのファイルは変わらない
    fs::remove_file(&out).unwrap();
    assert_eq!(files(&dir), before);
    let _ = fs::remove_dir_all(&dir);
}

/// プレビュー（直している途中の内容でも）を開いただけでは、ファイルも書き出しも変わらない
#[test]
fn preview_changes_nothing() {
    let dir = copy("preview");
    let before = files(&dir);
    let text = binder::to_aozora(&binder::book_text(&dir).unwrap());
    for i in 0..3 {
        let edit: library::PageEdit = serde_json::from_str(
            r#"{"status":"未確認","continues":false,"lines":[{"text":"書きかけ","role":"本文","indent":false,"joins":false}]}"#,
        )
        .unwrap();
        // 行数の違う内容は受け取らないこともある。どちらでもファイルは変わらない
        let _ = binder::page_preview(&dir, i, edit);
        let page: serde_json::Value = serde_json::from_slice(&before[&dir.join(format!("pages/000{}.json", i + 1))]).unwrap();
        let pv = binder::page_preview(&dir, i, serde_json::from_value(page).unwrap()).unwrap();
        assert!(!pv.paras.is_empty());
    }
    assert_eq!(files(&dir), before);
    assert_eq!(binder::to_aozora(&binder::book_text(&dir).unwrap()), text);
    let _ = fs::remove_dir_all(&dir);
}
