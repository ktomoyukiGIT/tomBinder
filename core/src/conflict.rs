//! 両方で直したページ（食い違い）の選択（段階8の③、仕様書12章）
//!
//! Syncthing は、同じファイルが両方の機器で変わると、片方を
//! `NNNN.sync-conflict-20261113-210501-ABCDEF7.json` の名前で pages/ に残す。
//! ここでは、それを見つけ（scan）、いまのファイルと行ごとに並べ（view）、残すほうを選ぶ（resolve）。
//! 残さなかったほうは消さずに、本のフォルダの discarded/ に移す（間違えて選んでも取り戻せるように）。

use crate::convert::{Line, Page};
use crate::project::{time_string, Book};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MARK: &str = ".sync-conflict-";
/// 残さなかったほうを移すフォルダ（本のフォルダの中）
pub const DISCARDED: &str = "discarded";

/// 食い違いのファイル名なら、そのページの id
pub fn conflict_id(name: &str) -> Option<&str> {
    if name.starts_with('.') || !name.ends_with(".json") {
        return None;
    }
    let k = name.find(MARK)?;
    let id = &name[..k];
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    ok.then_some(id)
}

/// pages/ の中の食い違いのファイル（id → ファイル名。名前の順）
pub fn scan(pages_dir: &Path) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(pages_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(id) = conflict_id(&name) {
                map.entry(id.to_string()).or_default().push(name);
            }
        }
    }
    for v in map.values_mut() {
        v.sort();
    }
    map
}

/// 1冊の食い違いの数（ページの数）
pub fn count(book: &Book) -> usize {
    scan(&book.pages_dir()).len()
}

// ───────── 並べて見せる ─────────

/// 版（いまのファイルか、食い違いのファイル）
#[derive(Debug, Serialize)]
pub struct Version {
    /// ファイル名。いまのファイルは "NNNN.json"
    pub file: String,
    pub current: bool,
    pub edited_at: Option<String>,
    pub edited_by: Option<String>,
    /// ファイルの更新日時（UTC。edited_at がない古いページの手がかり）
    pub modified: Option<String>,
    pub status: String,
    pub continues: bool,
    pub lines: usize,
    /// 画像のページ（文字を使わない）か
    pub picture: bool,
    /// 読めなかったとき（壊れたファイル）
    pub error: Option<String>,
}

/// 1行分の、ある版での中身
#[derive(Debug, Serialize, PartialEq)]
pub struct Cell {
    /// その版での何行目か（1から）
    pub no: usize,
    pub text: String,
    pub role: String,
    pub indent: bool,
    pub joins: Option<bool>,
    /// 画像上の位置（段階9。枠を手で直した版では違うことがある）
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
}

/// 行ごとの並び。cells は versions と同じ順（その版にない行は None）
#[derive(Debug, Serialize)]
pub struct Row {
    pub cells: Vec<Option<Cell>>,
    /// すべての版で同じか（文字・役割・字下げ・つなぐ・枠）
    pub same: bool,
    /// 版によって枠（box）が違うか（段階9）
    pub frame: bool,
}

#[derive(Debug, Serialize)]
pub struct ConflictView {
    pub id: String,
    pub versions: Vec<Version>,
    pub rows: Vec<Row>,
    /// 違う行の数
    pub differ: usize,
}

fn mtime_string(p: &Path) -> Option<String> {
    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(time_string(secs))
}

fn read_version(path: &Path, current: bool) -> (Version, Option<Page>) {
    let file = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let modified = mtime_string(path);
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| format!("読めません：{e}"))
        .and_then(|s| serde_json::from_str::<Page>(&s).map_err(|e| format!("壊れています：{e}")));
    match parsed {
        Ok(p) => (
            Version {
                file,
                current,
                edited_at: p.edited_at.clone(),
                edited_by: p.edited_by.clone(),
                modified,
                status: p.status.clone(),
                continues: p.continues,
                lines: p.lines.len(),
                picture: p.picture,
                error: None,
            },
            Some(p),
        ),
        Err(e) => (
            Version {
                file,
                current,
                edited_at: None,
                edited_by: None,
                modified,
                status: String::new(),
                continues: false,
                lines: 0,
                picture: false,
                error: Some(e),
            },
            None,
        ),
    }
}

fn cell(no: usize, l: &Line) -> Cell {
    Cell { no: no + 1, text: l.text.clone(), role: l.role.clone(), indent: l.indent, joins: l.joins, bbox: l.bbox }
}

/// 2つの枠の重なりが、小さいほうの面積の何割か
fn overlap_ratio(a: &[i32; 4], b: &[i32; 4]) -> f32 {
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    if w <= 0 || h <= 0 {
        return 0.0;
    }
    let small = (a[2] * a[3]).min(b[2] * b[3]).max(1);
    (w as f32 * h as f32) / small as f32
}

/// 版どうしの行を、画像上の位置（box）で対応させて並べる。
/// 行を入れ替えた版でも、同じ行どうしが並ぶ（ocr・box は行と一緒に移るため）。
/// 枠を手で直した版（段階9）のために、box が同じ行がなければ、重なりが一番大きい行（小さいほうの半分以上）と並べる。
/// ただし、基準の版のどれかの行と box が同じ行は、その行のために残しておく
pub fn align(pages: &[Option<&Page>]) -> Vec<Row> {
    let mut used: Vec<Vec<bool>> = pages.iter().map(|p| vec![false; p.map_or(0, |p| p.lines.len())]).collect();
    let mut rows = Vec::new();
    // 前の版から順に、まだ並べていない行を基準にして、ほかの版の同じ位置の行を探す
    for base in 0..pages.len() {
        let Some(bp) = pages[base] else { continue };
        for (i, l) in bp.lines.iter().enumerate() {
            if used[base][i] {
                continue;
            }
            used[base][i] = true;
            let mut cells: Vec<Option<Cell>> = (0..pages.len()).map(|_| None).collect();
            cells[base] = Some(cell(i, l));
            for (v, p) in pages.iter().enumerate().skip(base + 1) {
                let Some(p) = p else { continue };
                let exact = p.lines.iter().enumerate().position(|(k, x)| !used[v][k] && x.bbox == l.bbox);
                let found = exact.or_else(|| {
                    p.lines
                        .iter()
                        .enumerate()
                        .filter(|(k, x)| !used[v][*k] && !bp.lines.iter().any(|y| y.bbox == x.bbox))
                        .map(|(k, x)| (k, overlap_ratio(&x.bbox, &l.bbox)))
                        .filter(|&(_, r)| r >= 0.5)
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(k, _)| k)
                });
                if let Some(k) = found {
                    used[v][k] = true;
                    cells[v] = Some(cell(k, &p.lines[k]));
                }
            }
            let first = cells.iter().flatten().next();
            let all_present = cells.iter().enumerate().all(|(v, c)| c.is_some() || pages[v].is_none());
            let same = all_present
                && cells.iter().flatten().all(|c| {
                    let f = first.unwrap();
                    c.text == f.text && c.role == f.role && c.indent == f.indent && c.joins == f.joins && c.bbox == f.bbox
                });
            let frame = cells.iter().flatten().any(|c| c.bbox != first.unwrap().bbox);
            rows.push(Row { cells, same, frame });
        }
    }
    rows
}

/// いまのファイルと食い違いのファイルを並べる
pub fn view(dir: &Path, id: &str) -> Result<ConflictView, String> {
    let book = Book::open(dir)?;
    let pd = book.pages_dir();
    let files = scan(&pd).remove(id).unwrap_or_default();
    if files.is_empty() {
        return Err(format!("{}ページには食い違いがありません", page_no(&book, id)));
    }
    let mut versions = Vec::new();
    let mut pages = Vec::new();
    let cur = pd.join(format!("{id}.json"));
    if cur.is_file() {
        let (v, p) = read_version(&cur, true);
        versions.push(v);
        pages.push(p);
    }
    for f in &files {
        let (v, p) = read_version(&pd.join(f), false);
        versions.push(v);
        pages.push(p);
    }
    let refs: Vec<Option<&Page>> = pages.iter().map(|p| p.as_ref()).collect();
    let rows = align(&refs);
    let differ = rows.iter().filter(|r| !r.same).count();
    Ok(ConflictView { id: id.to_string(), versions, rows, differ })
}

fn page_no(book: &Book, id: &str) -> String {
    book.project.pages.iter().position(|p| p.id == id).map_or(id.to_string(), |i| (i + 1).to_string())
}

// ───────── 残すほうを選ぶ ─────────

/// 移す先の名前（NNNN.日時.どこで.json。同じ名前があれば番号を付ける）
fn discard_name(dir: &Path, id: &str, page: Option<&Page>, src: &Path) -> PathBuf {
    let when = page
        .and_then(|p| p.edited_at.clone())
        .or_else(|| mtime_string(src))
        .unwrap_or_default()
        .replace([':', '-'], "");
    let by = page.and_then(|p| p.edited_by.clone()).unwrap_or_else(|| "不明".into());
    let base = format!("{id}.{when}.{by}");
    let mut p = dir.join(format!("{base}.json"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base}-{n}.json"));
        n += 1;
    }
    p
}

fn discard(book: &Book, id: &str, src: &Path) -> Result<(), String> {
    let dd = book.dir.join(DISCARDED);
    std::fs::create_dir_all(&dd).map_err(|e| format!("{DISCARDED} を作れません：{e}"))?;
    let page = std::fs::read_to_string(src).ok().and_then(|s| serde_json::from_str::<Page>(&s).ok());
    let to = discard_name(&dd, id, page.as_ref(), src);
    std::fs::rename(src, &to).map_err(|e| format!("移せません：{e}"))
}

/// 残すほうを選ぶ。keep は残すファイルの名前（いまのファイルなら "NNNN.json"）。
/// 残さなかったほうは discarded/ に移す。残す食い違いのファイルは NNNN.json になる
pub fn resolve(dir: &Path, id: &str, keep: &str) -> Result<(), String> {
    let book = Book::open(dir)?;
    let pd = book.pages_dir();
    let files = scan(&pd).remove(id).unwrap_or_default();
    if files.is_empty() {
        return Err("食い違いはもうありません（ほかの場所で選ばれたかもしれません）".into());
    }
    let cur_name = format!("{id}.json");
    let cur = pd.join(&cur_name);
    if keep == cur_name {
        for f in &files {
            discard(&book, id, &pd.join(f))?;
        }
        return Ok(());
    }
    if !files.iter().any(|f| f == keep) {
        return Err(format!("{keep} が見つかりません"));
    }
    // 残すファイルが読めることを確かめてから入れ替える
    let src = pd.join(keep);
    let s = std::fs::read_to_string(&src).map_err(|e| format!("{keep} を読めません：{e}"))?;
    serde_json::from_str::<Page>(&s).map_err(|e| format!("{keep} が壊れているので残せません：{e}"))?;
    if cur.is_file() {
        discard(&book, id, &cur)?;
    }
    std::fs::rename(&src, &cur).map_err(|e| format!("入れ替えられません：{e}"))?;
    for f in files.iter().filter(|f| *f != keep) {
        discard(&book, id, &pd.join(f))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(conflict_id("0001.sync-conflict-20261113-210501-ABCDEF7.json"), Some("0001"));
        assert_eq!(conflict_id("0001.json"), None);
        assert_eq!(conflict_id(".0001.json.tmp"), None);
        assert_eq!(conflict_id("../x.sync-conflict-1.json"), None);
        assert_eq!(conflict_id("0001.sync-conflict-1.txt"), None);
    }

    fn line(b: i32, text: &str) -> String {
        format!(
            r#"{{"box":[{b},0,10,100],"ocr":"{text}","text":"{text}","conf":0.99,"role":"本文","indent":false,"ruby":false,"joins":true}}"#
        )
    }
    fn page(lines: &[String], status: &str, by: &str) -> String {
        format!(
            r#"{{"image":"a.jpg","size":[100,200],"status":"{status}","lines":[{}],"marks":[],"continues":true,"edited_at":"2026-11-13T12:00:00Z","edited_by":"{by}"}}"#,
            lines.join(",")
        )
    }

    /// 枠を手で直した版（段階9）：box が違っても重なる行どうしを並べ、「枠」の印を付ける。足した行は片方だけ
    #[test]
    fn align_frames() {
        let cur: Page = serde_json::from_str(&page(&[line(90, "あ"), line(70, "い"), line(50, "う")], "未確認", "Mac")).unwrap();
        let mut other = cur.clone();
        other.lines[1].bbox = [66, 0, 12, 100]; // 枠を広げた
        let mut added = other.lines[2].clone();
        added.bbox = [30, 0, 10, 100]; // 足した
        added.text = "え".into();
        other.lines.push(added);
        let rows = align(&[Some(&cur), Some(&other)]);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].same && !rows[0].frame);
        assert!(!rows[1].same && rows[1].frame);
        assert_eq!(rows[1].cells[1].as_ref().unwrap().text, "い");
        assert!(rows[2].same);
        assert!(rows[3].cells[0].is_none() && rows[3].cells[1].as_ref().unwrap().text == "え");
    }

    #[test]
    fn view_and_resolve() {
        let dir = std::env::temp_dir().join(format!("tombinder-conflict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"t","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        // いま：A・B・C。食い違い：B を直し、A と C を入れ替えた
        let cur = page(&[line(90, "あ"), line(70, "い"), line(50, "う")], "確認済み", "Mac");
        let other = page(&[line(50, "う"), line(70, "いい"), line(90, "あ")], "未確認", "Android");
        std::fs::write(dir.join("pages/0001.json"), &cur).unwrap();
        let cf = "0001.sync-conflict-20261113-210501-ABCDEF7.json";
        std::fs::write(dir.join("pages").join(cf), &other).unwrap();

        let book = Book::open(&dir).unwrap();
        assert_eq!(count(&book), 1);
        let v = view(&dir, "0001").unwrap();
        assert_eq!(v.versions.len(), 2);
        assert!(v.versions[0].current);
        assert_eq!(v.versions[1].edited_by.as_deref(), Some("Android"));
        assert_eq!(v.rows.len(), 3);
        assert_eq!(v.differ, 1);
        let r = v.rows.iter().find(|r| !r.same).unwrap();
        assert_eq!(r.cells[0].as_ref().unwrap().text, "い");
        assert_eq!(r.cells[1].as_ref().unwrap().text, "いい");
        // 位置で対応させるので、入れ替えた行も同じ行どうしが並ぶ
        assert_eq!(v.rows[0].cells[1].as_ref().unwrap().no, 3);

        // 食い違いのほうを残す
        assert!(resolve(&dir, "0001", "nai.json").is_err());
        resolve(&dir, "0001", cf).unwrap();
        let p: Page = serde_json::from_str(&std::fs::read_to_string(dir.join("pages/0001.json")).unwrap()).unwrap();
        assert_eq!(p.lines[1].text, "いい");
        assert!(scan(&dir.join("pages")).is_empty());
        let moved: Vec<_> = std::fs::read_dir(dir.join(DISCARDED)).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(moved.len(), 1);
        assert!(moved[0].to_string_lossy().starts_with("0001.20261113T120000Z.Mac"));
        assert!(resolve(&dir, "0001", "0001.json").is_err());

        // いまのほうを残す
        std::fs::write(dir.join("pages").join(cf), &cur).unwrap();
        resolve(&dir, "0001", "0001.json").unwrap();
        assert_eq!(std::fs::read_dir(dir.join(DISCARDED)).unwrap().count(), 2);
        let p: Page = serde_json::from_str(&std::fs::read_to_string(dir.join("pages/0001.json")).unwrap()).unwrap();
        assert_eq!(p.lines[1].text, "いい");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
