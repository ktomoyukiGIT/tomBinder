//! 本の保存先にある本の一覧、ページの読み込み・保存（段階3）。画像の配信は各アプリの側（Mac は images.rs）

use crate::convert::Page;
use crate::project::Book;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// これ未満の自信度の行を「要確認」として目立たせる
pub const LOW_CONF: f32 = 0.9;
/// 行の役割。割注は段階7で追加（⌥⌘6。それまでのキーを変えないよう最後に置く）
pub const ROLES: &[&str] = &["本文", "見出し", "柱", "ノンブル", "その他", "割注", crate::convert::IGNORED];
pub const STATUSES: &[&str] = &["未確認", "確認済み"];

// ───────── 本の一覧 ─────────

#[derive(Debug, Serialize)]
pub struct BookSummary {
    pub dir: String,
    pub title: String,
    /// 著者（空なら書き出しで行ごと省く）
    pub author: String,
    pub pages: usize,
    /// 確認済みのページ数
    pub checked: usize,
    pub ocr_finished: bool,
    pub created: String,
    /// 表紙（1ページ目）の画像の絶対パス
    pub cover: Option<String>,
    /// 対象フォルダ（自炊画像のフォルダ）
    pub source_dir: String,
    /// 対象フォルダの中の作業用フォルダにある本か（段階7）
    pub inplace: bool,
    /// 対象フォルダがあるか（段階6までの本を対象フォルダへ移せるか）
    pub source_exists: bool,
    /// 食い違い（両方で直したページ）の数（段階8の③）
    pub conflicts: usize,
}

#[derive(Debug, Serialize)]
pub struct Library {
    pub dir: String,
    pub books: Vec<BookSummary>,
}

/// 本のフォルダの要約（本棚の1冊分）
pub fn summary_of(dir: &Path) -> Option<BookSummary> {
    let book = Book::open(dir).ok()?;
    let checked = book
        .project
        .pages
        .iter()
        .filter(|p| read_page(&book, &p.id).map_or(false, |pg| pg.status == "確認済み"))
        .count();
    Some(BookSummary {
        dir: dir.to_string_lossy().into(),
        title: book.project.title.clone(),
        author: book.project.author.clone(),
        pages: book.project.pages.len(),
        checked,
        ocr_finished: book.project.ocr.finished.is_some(),
        created: book.project.created.clone(),
        cover: book
            .project
            .pages
            .first()
            .map(|p| book.images_dir().join(&p.image).to_string_lossy().into()),
        source_dir: book.project.source_dir.clone(),
        inplace: book.is_inplace(),
        source_exists: Path::new(&book.project.source_dir).is_dir(),
        conflicts: crate::conflict::count(&book),
    })
}

/// 本の保存先にある本（project.json のあるフォルダ）
pub fn list_books(library: &Path) -> Library {
    let mut books = Vec::new();
    if let Ok(rd) = std::fs::read_dir(library) {
        for e in rd.flatten() {
            let dir = e.path();
            if !dir.join("project.json").is_file() {
                continue;
            }
            if let Some(b) = summary_of(&dir) {
                books.push(b);
            }
        }
    }
    books.sort_by(|a, b| crate::project::natural_cmp(&a.title, &b.title));
    Library { dir: library.to_string_lossy().into(), books }
}

// ───────── 1冊の中身 ─────────

#[derive(Debug, Serialize)]
pub struct PageSummary {
    pub id: String,
    /// 画像の絶対パス
    pub image: String,
    pub original: String,
    /// pages/NNNN.json があるか（OCRが済んでいるか）
    pub ready: bool,
    pub status: String,
    pub lines: usize,
    /// 自信度の低い行の数
    pub low: usize,
    /// ルビのある行の数
    pub ruby: usize,
    pub continues: bool,
    /// ルビの読み取りが済んでいるか
    pub ruby_read: bool,
    /// 食い違いのファイル（Syncthing の NNNN.sync-conflict-….json）の数（段階8の③）
    pub conflicts: usize,
    /// 「読み直す」の印のある行の数と、そのうちまだ読み直していない行の数（2026-11-14）
    pub flags: usize,
    pub flags_todo: usize,
    /// 「OCRし直す」の印（メモ）
    pub reocr: Option<String>,
    /// 画像のページ（文字を使わない）。行・自信度・ルビ・読み直しの印は数えない
    pub picture: bool,
}

#[derive(Debug, Serialize)]
pub struct BookView {
    pub dir: String,
    pub title: String,
    pub author: String,
    pub low_conf: f32,
    pub pages: Vec<PageSummary>,
}

fn check_id(id: &str) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(format!("ページ番号が不正です：{id}"));
    }
    Ok(())
}

fn page_path(book: &Book, id: &str) -> PathBuf {
    book.pages_dir().join(format!("{id}.json"))
}

pub fn read_page(book: &Book, id: &str) -> Result<Page, String> {
    check_id(id)?;
    let s = std::fs::read_to_string(page_path(book, id)).map_err(|e| format!("{id}.json を読めません：{e}"))?;
    serde_json::from_str(&s).map_err(|e| format!("{id}.json が壊れています：{e}"))
}

/// ページを読み、段階6までのページなら割注の行を補う（段階7、convert::fill_warichu）。
/// 割注の行の位置を一度だけ直し（convert::fix_warichu_order）、
/// 未確認のページは半角の括弧・ダッシュを全角にそろえる（convert::fill_width）。
/// 対照編集・保存・結合で使う（ファイルには、次に保存したときに書かれる）
pub fn read_page_full(book: &Book, id: &str) -> Result<Page, String> {
    let mut page = read_page(book, id)?;
    if !page.wari_read {
        let xml = std::fs::read_to_string(book.ocr_dir().join(format!("{id}.xml"))).ok();
        crate::convert::fill_warichu(&mut page, xml.as_deref());
    }
    crate::convert::fix_warichu_order(&mut page);
    crate::convert::fill_width(&mut page);
    crate::convert::fill_blanks(&mut page);
    crate::search::fill_rules(&mut page, &book.project.rules);
    Ok(page)
}

/// 本文として読む（書き出し・校正・検索・画像で調べる）。画像のページは、文字のないページにする。
/// 読むだけのとき用で、ファイルに書き戻すときは read_page_full を使う
pub fn read_page_text(book: &Book, id: &str) -> Result<Page, String> {
    let mut page = read_page_full(book, id)?;
    page.drop_picture_text();
    Ok(page)
}

fn summarize(book: &Book, entry: &crate::project::PageEntry, conflicts: usize) -> PageSummary {
    let image = book.images_dir().join(&entry.image).to_string_lossy().into();
    match read_page(book, &entry.id) {
        Ok(p) => PageSummary {
            id: entry.id.clone(),
            image,
            original: entry.original.clone(),
            ready: true,
            status: p.status.clone(),
            lines: p.used_lines().len(),
            low: p.used_lines().iter().filter(|l| !l.hand && l.role != crate::convert::IGNORED && l.conf < LOW_CONF).count(),
            ruby: p.used_lines().iter().filter(|l| l.ruby).count(),
            continues: p.continues && !p.picture,
            ruby_read: p.ruby_read || p.picture, // 画像のページのルビは読まない
            conflicts,
            flags: p.used_lines().iter().filter(|l| l.flag.is_some()).count(),
            flags_todo: p.used_lines().iter().filter(|l| l.flag.is_some() && l.cands.is_none()).count(),
            reocr: p.reocr.clone(),
            picture: p.picture,
        },
        Err(_) => PageSummary {
            id: entry.id.clone(),
            image,
            original: entry.original.clone(),
            ready: false,
            status: "未OCR".into(),
            lines: 0,
            low: 0,
            ruby: 0,
            continues: false,
            ruby_read: false,
            conflicts,
            flags: 0,
            flags_todo: 0,
            reocr: None,
            picture: false,
        },
    }
}

pub fn open_book(dir: &Path) -> Result<BookView, String> {
    let book = Book::open(dir)?;
    let cf = crate::conflict::scan(&book.pages_dir());
    let pages = book
        .project
        .pages
        .iter()
        .map(|e| summarize(&book, e, cf.get(&e.id).map_or(0, Vec::len)))
        .collect();
    Ok(BookView {
        dir: dir.to_string_lossy().into(),
        title: book.project.title.clone(),
        author: book.project.author.clone(),
        low_conf: LOW_CONF,
        pages,
    })
}

/// 対照編集で開くページ。joins のない行（段階3までのページ）は自動判定で補う（ファイルは次の保存で更新）
pub fn load_page(dir: &Path, id: &str) -> Result<Page, String> {
    let mut page = read_page_full(&Book::open(dir)?, id)?;
    crate::convert::fill_joins(&mut page);
    Ok(page)
}

// ───────── 保存 ─────────

/// 画面から受け取る変更。ocr・box・conf・ruby は受け取らない（元のファイルの値を守る）
#[derive(Debug, Deserialize)]
pub struct LineEdit {
    pub text: String,
    pub role: String,
    pub indent: bool,
    /// 次の行につながるか（段階4）。送られてこなければ自動判定で補う
    #[serde(default)]
    pub joins: Option<bool>,
    /// 「読み直す」の印（2026-11-14）。送られてこなければ変えない、null なら外す、文字列（メモ）なら付ける
    #[serde(default, deserialize_with = "some_option")]
    pub flag: Option<Option<String>>,
    /// ファイル（read_page_full）の何行目から来た行か（段階9）。null なら新しい行（base が要る）。
    /// どの行にもなければ、今までどおり order と行の数で当てはめる。どの src にも出てこないファイルの行は消える
    #[serde(default, deserialize_with = "some_option")]
    pub src: Option<Option<usize>>,
    /// 枠を手で直した行の、text など以外の中身（box・ocr・ルビなど。frames.rs で作ったもの）。
    /// あればファイルの行の代わりにこれを使う。joins もこれと画面の値に従う（なければ自動判定）
    #[serde(default)]
    pub base: Option<crate::convert::Line>,
    /// 画面がページを開いたときの、src の行の box（2026-11-15）。ファイルの行の box と違えば、
    /// ページがOCRし直されたか、ほかで変わったので保存しない（古い画面の文字が新しい行に混ざらないように）
    #[serde(default, rename = "was")]
    pub was: Option<[i32; 4]>,
    /// この行の後ろの空行の数（段階10②）。送られてこなければ変えない。1以上なら段落の終わりにする
    #[serde(default)]
    pub blank: Option<u8>,
}

/// 「送られてこない」と「null」を分けて受ける（Option<Option<T>>）
fn some_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct PageEdit {
    pub status: String,
    pub continues: bool,
    pub lines: Vec<LineEdit>,
    /// 行の並び（画面で行を入れ替えたとき。2026-11-13）：画面の各行が、ファイル（read_page_full）の
    /// 何行目か。なければ並びは変えない
    #[serde(default)]
    pub order: Option<Vec<usize>>,
    /// 「OCRし直す」の印（2026-11-14）。flag と同じく、送られてこなければ変えない、null なら外す
    #[serde(default, deserialize_with = "some_option")]
    pub reocr: Option<Option<String>>,
    /// 読まない領域（段階9、2026-11-15）。「この領域を行にする」で除いたときだけ送る。送られてこなければ変えない
    #[serde(default)]
    pub marks: Option<Vec<crate::convert::Mark>>,
    /// 画像のページか。送られてこなければ変えない
    #[serde(default)]
    pub picture: Option<bool>,
}

/// 画面からの変更をページに当てはめる（保存とプレビューで共通）
pub fn apply_edit(page: &mut Page, edit: PageEdit) -> Result<(), String> {
    if let Some(p) = edit.picture {
        page.picture = p;
    }
    if edit.lines.iter().any(|e| e.src.is_some()) {
        return apply_frames(page, edit);
    }
    if edit.lines.len() != page.lines.len() {
        return Err(format!(
            "行の数が合いません（ファイル {}行、画面 {}行）。ページを開き直してください",
            page.lines.len(),
            edit.lines.len()
        ));
    }
    check_edit(&edit.status, &edit.lines)?;
    if let Some(ord) = &edit.order {
        let n = page.lines.len();
        let mut seen = vec![false; n];
        if ord.len() != n || ord.iter().any(|&k| k >= n || std::mem::replace(&mut seen[k], true)) {
            return Err("行の並びが不正です。ページを開き直してください".into());
        }
        let mut old: Vec<Option<crate::convert::Line>> = std::mem::take(&mut page.lines).into_iter().map(Some).collect();
        page.lines = ord.iter().map(|&k| old[k].take().unwrap()).collect();
    }
    for (line, e) in page.lines.iter_mut().zip(edit.lines) {
        overlay(line, e);
    }
    set_marks(page, edit.marks);
    finish_edit(page, edit.status, edit.continues, edit.reocr);
    Ok(())
}

/// 読まない領域を、送られてきたものに（枠の画像の中に収める）
fn set_marks(page: &mut Page, marks: Option<Vec<crate::convert::Mark>>) {
    if let Some(mut ms) = marks {
        for m in ms.iter_mut() {
            m.bbox = crate::frames::clamp_box(m.bbox, page.size);
        }
        page.marks = ms;
    }
}

fn check_edit(status: &str, lines: &[LineEdit]) -> Result<(), String> {
    if !STATUSES.contains(&status) {
        return Err(format!("status が不正です：{status}"));
    }
    for e in lines {
        if !ROLES.contains(&e.role.as_str()) {
            return Err(format!("role が不正です：{}", e.role));
        }
    }
    Ok(())
}

/// 画面の値（text・role・indent・joins・flag）を行に当てはめる
fn overlay(line: &mut crate::convert::Line, e: LineEdit) {
    line.text = e.text.replace(['\r', '\n'], "");
    line.role = e.role;
    line.indent = e.indent;
    if let Some(b) = e.blank {
        line.blank = b.min(9);
    }
    if e.joins.is_some() {
        line.joins = e.joins;
    }
    if let Some(f) = e.flag {
        // 印を外したら候補も消す。新しく付けたら、前の候補は使わない
        if f.is_none() || line.flag.is_none() {
            line.cands = None;
        }
        line.flag = f;
    }
}

fn finish_edit(page: &mut Page, status: String, continues: bool, reocr: Option<Option<String>>) {
    if let Some(r) = reocr {
        page.reocr = r;
    }
    page.status = status;
    page.continues = continues;
    crate::convert::sync_blanks(page);
    crate::convert::fill_joins(page);
    // 最後の行の joins は continues と同じ意味なので、そろえる
    crate::convert::sync_last_join(page);
}

const STALE: &str = "このページはOCRし直したか、ほかで変わっています。ページを開き直してください（この画面の変更は保存されていません）";

/// 枠を手で直したページの保存（段階9）：行ごとの src（ファイルの何行目か）と base（手で直した行の中身）で組み直す
fn apply_frames(page: &mut Page, edit: PageEdit) -> Result<(), String> {
    check_edit(&edit.status, &edit.lines)?;
    let n = page.lines.len();
    let mut old: Vec<Option<crate::convert::Line>> = std::mem::take(&mut page.lines).into_iter().map(Some).collect();
    let mut lines = Vec::with_capacity(edit.lines.len());
    for mut e in edit.lines {
        let src = e.src.flatten();
        let from_file = match src {
            Some(k) if k >= n => return Err("行の並びが不正です。ページを開き直してください".into()),
            Some(k) => {
                let l = old[k].take().ok_or("行の並びが不正です。ページを開き直してください")?;
                if e.was.is_some_and(|w| w != l.bbox) {
                    return Err(STALE.into());
                }
                Some(l)
            }
            None => None,
        };
        let mut line = match (e.base.take(), from_file) {
            (Some(mut b), _) => {
                // 手で直した行：joins は画面の値（なければ自動判定）
                // hand は画面が付ける（取り消しで元の行に戻すときは付かない）
                b.bbox = crate::frames::clamp_box(b.bbox, page.size);
                b.joins = e.joins;
                b
            }
            (None, Some(l)) => l,
            (None, None) => return Err("新しい行の中身がありません。ページを開き直してください".into()),
        };
        overlay(&mut line, e);
        lines.push(line);
    }
    page.lines = lines;
    set_marks(page, edit.marks);
    finish_edit(page, edit.status, edit.continues, edit.reocr);
    Ok(())
}

/// 枠の操作（足す・分ける・まとめる。frames.rs）。ページの marks と大きさはファイルから読む
pub fn frame_op(dir: &Path, id: &str, op: crate::frames::FrameOp, lines: Vec<crate::convert::Line>) -> Result<crate::frames::FrameOut, String> {
    let page = read_page(&Book::open(dir)?, id)?;
    crate::frames::apply(op, lines, &page.marks, page.size)
}

/// by は pages/*.json の edited_by に書く名前（"Mac" ／ "Android"）
pub fn save_page(dir: &Path, id: &str, edit: PageEdit, by: &str) -> Result<PageSummary, String> {
    let book = Book::open(dir)?;
    let mut page = read_page_full(&book, id)?;
    apply_edit(&mut page, edit)?;
    // いつ・どこで直したか（Android 版とのやり取りで、両方で直したページを見分けるため）
    page.edited_at = Some(crate::project::now_string());
    page.edited_by = Some(by.into());
    write_page(&book, id, &page)?;
    page_summary_of(&book, id)
}

/// ページ一覧から、画像のページにする・やめる。確かめる文字がないので確認済みにし、やめたら未確認に戻す
pub fn set_picture(dir: &Path, id: &str, on: bool, by: &str) -> Result<PageSummary, String> {
    let book = Book::open(dir)?;
    let mut page = read_page_full(&book, id)?;
    if page.picture != on {
        page.picture = on;
        page.status = if on { "確認済み" } else { "未確認" }.into();
        page.edited_at = Some(crate::project::now_string());
        page.edited_by = Some(by.into());
        write_page(&book, id, &page)?;
    }
    page_summary(dir, id)
}

// ───────── 読み直しの印（2026-11-14） ─────────

/// 「読み直す」の印があって、まだ読み直していない行（ページの id → 行の番号）。画像のページは除く
pub fn flagged_lines(dir: &Path) -> Result<Vec<(String, Vec<usize>)>, String> {
    let book = Book::open(dir)?;
    let mut out = Vec::new();
    for e in &book.project.pages {
        let Ok(p) = read_page(&book, &e.id) else { continue };
        let ls: Vec<usize> =
            p.used_lines().iter().enumerate().filter(|(_, l)| l.flag.is_some() && l.cands.is_none()).map(|(i, _)| i).collect();
        if !ls.is_empty() {
            out.push((e.id.clone(), ls));
        }
    }
    Ok(out)
}

/// 「OCRし直す」の印のあるページ
pub fn reocr_pages(dir: &Path) -> Result<Vec<String>, String> {
    let book = Book::open(dir)?;
    Ok(book
        .project
        .pages
        .iter()
        .filter(|e| read_page(&book, &e.id).map_or(false, |p| p.reocr.is_some()))
        .map(|e| e.id.clone())
        .collect())
}

/// 読み直した行を、取り込みと同じに整える（convert::clean_cand）。rules は本の規則（整えたあとに当てる）
pub fn clean_read(page: &Page, i: usize, read: &str, rules: &[crate::project::Rule]) -> String {
    crate::search::apply_rules(&crate::convert::clean_cand(page, i, read), rules)
}

/// 読み直しの候補を整え（clean_read）、空のものと重なるものを除く（右クリックの読み直しとまとめての読み直しで共通）
pub fn clean_cands(page: &Page, i: usize, cs: Vec<crate::convert::Cand>, rules: &[crate::project::Rule]) -> Vec<crate::convert::Cand> {
    let mut v: Vec<crate::convert::Cand> = Vec::new();
    for c in cs {
        let text = clean_read(page, i, &c.text, rules);
        // その行の読み取ったルビを入れ直す（2026-11-18。候補を選んでもルビが消えないように）
        let text = match page.lines.get(i) {
            Some(l) => crate::ruby::with_rubies(l, &text),
            None => text,
        };
        if !text.is_empty() && !v.iter().any(|x| x.text == text) {
            v.push(crate::convert::Cand { text, how: c.how });
        }
    }
    v
}

/// OCR のあとに自動で読み直した字が少ない行を、ページに書く（行の番号, 読み直す前の読み, 新しい読み）。
/// 確認済みのページと、読み直している間に変わった行には書かない。edited_at は変えない（人が直したのではないため）。
/// 行の ocr は OCR の読みのまま残すので、対照編集で「OCR：…」として前の読みが見える
pub fn store_rereads(dir: &Path, id: &str, results: Vec<(usize, String, String)>) -> Result<usize, String> {
    let book = Book::open(dir)?;
    let mut page = read_page_full(&book, id)?;
    if page.status == "確認済み" {
        return Ok(0);
    }
    let mut n = 0;
    for (i, before, after) in results {
        if let Some(l) = page.lines.get_mut(i).filter(|l| l.text == before) {
            l.text = after;
            n += 1;
        }
    }
    if n > 0 {
        write_page(&book, id, &page)?;
    }
    Ok(n)
}

/// まとめて読み直した候補をページに書く（行の番号 → 候補）。今の読みと同じ候補は除く。
/// 印のない行（読み直している間に外された行）には書かない。edited_at は変えない（人が直したのではないため）
pub fn store_cands(dir: &Path, id: &str, results: Vec<(usize, Vec<crate::convert::Cand>)>) -> Result<usize, String> {
    let book = Book::open(dir)?;
    let mut page = read_page_full(&book, id)?;
    let mut n = 0;
    for (i, cs) in results {
        if page.lines.get(i).map_or(true, |l| l.flag.is_none()) {
            continue;
        }
        // 取り込みと同じ整え（全角の括弧・数字・〝〟など）をしてから比べる
        let v = clean_cands(&page, i, cs, &book.project.rules);
        let l = &mut page.lines[i];
        // 手で足した枠は、最初の読みを OCR の原文にする（段階9）
        if l.hand && l.ocr.is_empty() {
            if let Some(c) = v.first() {
                l.ocr = crate::ruby::strip_ruby(&c.text);
            }
        }
        l.cands = Some(v.into_iter().filter(|c| c.text != l.text).collect());
        n += 1;
    }
    write_page(&book, id, &page)?;
    Ok(n)
}

/// 1ページ分の要約（保存や食い違いの選択のあとで、ページ一覧を新しくするため）
pub fn page_summary(dir: &Path, id: &str) -> Result<PageSummary, String> {
    page_summary_of(&Book::open(dir)?, id)
}

fn page_summary_of(book: &Book, id: &str) -> Result<PageSummary, String> {
    let entry = book
        .project
        .pages
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("project.json にページ {id} がありません"))?;
    let n = crate::conflict::scan(&book.pages_dir()).get(id).map_or(0, Vec::len);
    Ok(summarize(book, entry, n))
}

/// 書きかけで壊れないよう、同じフォルダの一時ファイル（.名前.tmp）に書いてから置き換える。
/// 途中で止まっても、元のファイルはそのまま残る
pub fn write_atomic(path: &Path, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    let name = path.file_name().ok_or_else(|| std::io::Error::other("ファイル名がありません"))?;
    let tmp = path.with_file_name(format!(".{}.tmp", name.to_string_lossy()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// ページを保存する（一時ファイルに書いてから置き換える）
pub fn write_page(book: &Book, id: &str, page: &Page) -> Result<(), String> {
    check_id(id)?;
    let json = serde_json::to_string_pretty(page).map_err(|e| e.to_string())?;
    write_atomic(&page_path(book, id), json).map_err(|e| format!("保存できません：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 読み直しの印：送られてこなければ変えない・null で外す（候補も消える）・候補の書き込み
    /// 空行（段階10②）：送られてきた blank を書き、段落の終わりにする。送られてこなければ変えない
    #[test]
    fn blank_edit() {
        let mut page: Page = serde_json::from_str(
            r#"{"image":"x","size":[600,1000],"status":"未確認","continues":true,"marks":[],"blank_read":true,"lines":[
              {"box":[500,100,20,800],"ocr":"あ","text":"あ","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":true},
              {"box":[470,100,20,800],"ocr":"い","text":"い","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":true,"blank":1}]}"#,
        )
        .unwrap();
        let le = |t: &str, joins: bool, blank: Option<u8>| LineEdit {
            text: t.into(), role: "本文".into(), indent: false, joins: Some(joins), flag: None, src: None, base: None, was: None, blank,
        };
        let edit = PageEdit { status: "未確認".into(), continues: true, lines: vec![le("あ", true, Some(2)), le("い", true, None)], order: None, reocr: None, marks: None, picture: None };
        apply_edit(&mut page, edit).unwrap();
        assert_eq!((page.lines[0].blank, page.lines[0].joins), (2, Some(false)));
        // 最後の行の空行は送られてこなかったので残り、次のページには続かない
        assert_eq!(page.lines[1].blank, 1);
        assert!(!page.continues && page.lines[1].joins == Some(false));
    }

    #[test]
    fn flags() {
        let dir = std::env::temp_dir().join(format!("tombinder-flag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"t","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("pages/0001.json"),
            r#"{"image":"a.jpg","size":[100,200],"status":"確認済み",
               "lines":[{"box":[1,2,3,4],"ocr":"原文","text":"原文","conf":0.9,"role":"本文","indent":false,"ruby":false},
                        {"box":[5,2,3,4],"ocr":"次","text":"次","conf":0.9,"role":"本文","indent":false,"ruby":false}],
               "marks":[],"continues":false}"#,
        )
        .unwrap();
        let edit = |j: &str| -> PageEdit { serde_json::from_str(j).unwrap() };
        // 印を付ける（2行目はメモなし）・ページにも印
        save_page(
            &dir,
            "0001",
            edit(r#"{"status":"確認済み","continues":false,"reocr":"行が抜けている",
                     "lines":[{"text":"原文","role":"本文","indent":false,"flag":"ルビが混ざった"},
                              {"text":"次","role":"本文","indent":false,"flag":""}]}"#),
            "Android",
        )
        .unwrap();
        let s = page_summary(&dir, "0001").unwrap();
        assert_eq!((s.flags, s.flags_todo), (2, 2));
        assert_eq!(s.reocr.as_deref(), Some("行が抜けている"));
        assert_eq!(flagged_lines(&dir).unwrap(), vec![("0001".to_string(), vec![0, 1])]);
        assert_eq!(reocr_pages(&dir).unwrap(), vec!["0001".to_string()]);

        // 候補を書く（今の読みと同じもの・半角の括弧は整えてから比べる）
        let c = |t: &str| crate::convert::Cand { text: t.into(), how: "広めに切り抜き".into() };
        store_cands(&dir, "0001", vec![(0, vec![c("原文"), c("原(文)"), c("原文")]), (1, vec![c("次")])]).unwrap();
        let p = load_page(&dir, "0001").unwrap();
        assert_eq!(p.lines[0].cands.as_ref().unwrap(), &vec![c("原（文）")]);
        assert_eq!(p.lines[1].cands.as_ref().unwrap().len(), 0); // 読み直したが違う読みはない
        assert!(flagged_lines(&dir).unwrap().is_empty());
        assert_eq!(page_summary(&dir, "0001").unwrap().flags_todo, 0);

        // flag を送らない画面（古い版）では変わらない
        save_page(
            &dir,
            "0001",
            edit(r#"{"status":"確認済み","continues":false,
                     "lines":[{"text":"原文","role":"本文","indent":false},{"text":"次","role":"本文","indent":false}]}"#),
            "Mac",
        )
        .unwrap();
        let p = load_page(&dir, "0001").unwrap();
        assert!(p.lines[0].flag.is_some() && p.lines[0].cands.is_some() && p.reocr.is_some());
        // null で外すと候補も消える
        save_page(
            &dir,
            "0001",
            edit(r#"{"status":"確認済み","continues":false,"reocr":null,
                     "lines":[{"text":"原（文）","role":"本文","indent":false,"flag":null},
                              {"text":"次","role":"本文","indent":false,"flag":""}]}"#),
            "Android",
        )
        .unwrap();
        let p = load_page(&dir, "0001").unwrap();
        assert!(p.lines[0].flag.is_none() && p.lines[0].cands.is_none() && p.reocr.is_none());
        assert!(p.lines[1].flag.is_some() && p.lines[1].cands.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 枠を手で直した保存（段階9）：src と base で組み直す・消す・足す・不正な並びを拒む。
    /// 手で足した枠の候補は最初の読みが ocr になる。候補の〝〟はページの前後の行を見て決める
    #[test]
    fn frames_save() {
        let dir = std::env::temp_dir().join(format!("tombinder-frames-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"t","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("pages/0001.json"),
            r#"{"image":"a.jpg","size":[400,600],"status":"未確認",
               "lines":[{"box":[300,50,30,500],"ocr":"一","text":"一","conf":0.95,"role":"本文","indent":false,"ruby":false,"joins":true},
                        {"box":[260,50,30,500],"ocr":"ごみ","text":"ごみ","conf":0.3,"role":"本文","indent":false,"ruby":false,"joins":true},
                        {"box":[180,50,30,500],"ocr":"彼は\"","text":"彼は〝","conf":0.95,"role":"本文","indent":false,"ruby":false,"joins":false}],
               "marks":[],"continues":false}"#,
        )
        .unwrap();
        // 足す：2行目（ごみ）を消し、2行目と3行目の間に枠を足す
        let page = read_page(&Book::open(&dir).unwrap(), "0001").unwrap();
        let out = frame_op(
            &dir,
            "0001",
            serde_json::from_str(r#"{"op":"add","box":[220,50,30,500]}"#).unwrap(),
            page.lines.clone(),
        )
        .unwrap();
        assert_eq!(out.at, 2);
        let base = serde_json::to_string(&out.lines[0]).unwrap();
        let edit: PageEdit = serde_json::from_str(&format!(
            r#"{{"status":"未確認","continues":false,"flag":null,
                "lines":[{{"src":0,"text":"一","role":"本文","indent":false,"joins":true}},
                         {{"src":null,"base":{base},"text":"","role":"本文","indent":false,"joins":null,"flag":"枠を直した"}},
                         {{"src":2,"text":"彼は〝","role":"本文","indent":false,"joins":false}}]}}"#
        ))
        .unwrap();
        save_page(&dir, "0001", edit, "Android").unwrap();
        let p = load_page(&dir, "0001").unwrap();
        assert_eq!(p.lines.len(), 3);
        assert_eq!(p.lines[1].bbox, [220, 50, 30, 500]);
        assert!(p.lines[1].hand && p.lines[1].joins.is_some());
        assert_eq!(p.lines[2].text, "彼は〝");
        let s = page_summary(&dir, "0001").unwrap();
        assert_eq!((s.low, s.flags_todo), (0, 1)); // 手の行は自信度の数に入れない

        // 読み直しの候補：手の行は最初の読みを ocr に。引用符は前の行の〝を受けて閉じ
        let c = |t: &str| crate::convert::Cand { text: t.into(), how: "".into() };
        let p0 = read_page_full(&Book::open(&dir).unwrap(), "0001").unwrap();
        assert_eq!(clean_cands(&p0, 2, vec![c("彼は\"")], &[])[0].text, "彼は〝");
        assert_eq!(crate::convert::clean_cand(&p0, 1, "抜けた行 (1) と\"引用\""), "抜けた行（１）と〝引用〟");
        store_cands(&dir, "0001", vec![(1, vec![c("抜けた行"), c("抜けた 行")])]).unwrap();
        let p = load_page(&dir, "0001").unwrap();
        assert_eq!(p.lines[1].ocr, "抜けた行");
        assert_eq!(p.lines[1].cands.as_ref().unwrap(), &vec![c("抜けた行")]);

        // 不正：同じ src を二度・範囲外・新しい行の中身がない
        let bad = |j: &str| {
            let e: PageEdit = serde_json::from_str(j).unwrap();
            let mut pg = read_page(&Book::open(&dir).unwrap(), "0001").unwrap();
            apply_edit(&mut pg, e).is_err()
        };
        assert!(bad(r#"{"status":"未確認","continues":false,"lines":[{"src":0,"text":"","role":"本文","indent":false},{"src":0,"text":"","role":"本文","indent":false}]}"#));
        assert!(bad(r#"{"status":"未確認","continues":false,"lines":[{"src":9,"text":"","role":"本文","indent":false}]}"#));
        assert!(bad(r#"{"status":"未確認","continues":false,"lines":[{"src":null,"text":"","role":"本文","indent":false}]}"#));
        // 読まない領域を行にする：領域を除いて送る（送らなければ変えない）
        let mut pg = read_page(&Book::open(&dir).unwrap(), "0001").unwrap();
        let e: PageEdit = serde_json::from_str(r#"{"status":"未確認","continues":false,"marks":[{"box":[10,10,5,5000],"role":"柱"}],
            "lines":[{"src":0,"text":"","role":"本文","indent":false}]}"#).unwrap();
        apply_edit(&mut pg, e).unwrap();
        assert_eq!(pg.marks.len(), 1);
        assert_eq!(pg.marks[0].bbox, [10, 10, 5, 590]);
        // 開いたときの枠と違う（OCRし直した）ページには保存しない
        assert!(bad(r#"{"status":"未確認","continues":false,"lines":[{"src":0,"was":[1,2,3,4],"text":"","role":"本文","indent":false}]}"#));
        assert!(!bad(r#"{"status":"未確認","continues":false,"lines":[{"src":0,"was":[300,50,30,500],"text":"","role":"本文","indent":false}]}"#));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids() {
        assert!(check_id("0001").is_ok());
        assert!(check_id("../x").is_err());
        assert!(check_id("").is_err());
    }

    /// 一時フォルダに小さな本を作り、保存で ocr・box・conf が変わらないことを確かめる
    #[test]
    fn save_keeps_ocr() {
        let dir = std::env::temp_dir().join(format!("tombinder-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for s in ["images", "ocr", "pages"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"t","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"0001.jpg","original":"a.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("pages/0001.json"),
            r#"{"image":"0001.jpg","size":[100,200],"status":"未確認",
               "lines":[{"box":[1,2,3,4],"ocr":"原文","text":"原文","conf":0.5,"role":"本文","indent":false,"ruby":true}],
               "marks":[],"continues":false}"#,
        )
        .unwrap();

        let v = open_book(&dir).unwrap();
        assert_eq!(v.pages[0].low, 1);
        assert_eq!(v.pages[0].ruby, 1);

        let edit = PageEdit {
            status: "確認済み".into(),
            continues: true,
            lines: vec![LineEdit { text: "直した\n文".into(), role: "柱".into(), indent: true, joins: Some(true), flag: None, src: None, base: None, was: None, blank: None }],
            order: None,
            reocr: None,
            marks: None,
            picture: None,
        };
        let s = save_page(&dir, "0001", edit, "Mac").unwrap();
        assert_eq!(s.status, "確認済み");
        let p = load_page(&dir, "0001").unwrap();
        assert_eq!(p.lines[0].ocr, "原文");
        assert_eq!(p.lines[0].text, "直した文");
        assert_eq!(p.lines[0].bbox, [1, 2, 3, 4]);
        assert_eq!(p.lines[0].role, "柱");
        assert!(p.lines[0].indent && p.lines[0].ruby && p.continues);

        // 行数が違う・不正な値は拒否
        let bad = PageEdit { status: "確認済み".into(), continues: false, lines: vec![], order: None, reocr: None, marks: None, picture: None };
        assert!(save_page(&dir, "0001", bad, "Mac").is_err());
        let bad = PageEdit {
            status: "途中".into(),
            continues: false,
            lines: vec![LineEdit { text: "x".into(), role: "本文".into(), indent: false, joins: None, flag: None, src: None, base: None, was: None, blank: None }],
            order: None,
            reocr: None,
            marks: None,
            picture: None,
        };
        assert!(save_page(&dir, "0001", bad, "Mac").is_err());
        // 並びが不正なら拒否
        let bad = PageEdit {
            status: "未確認".into(),
            continues: false,
            lines: vec![LineEdit { text: "x".into(), role: "本文".into(), indent: false, joins: None, flag: None, src: None, base: None, was: None, blank: None }],
            order: Some(vec![1]),
            reocr: None,
            marks: None,
            picture: None,
        };
        assert!(save_page(&dir, "0001", bad, "Mac").is_err());

        let lib = list_books(dir.parent().unwrap());
        assert!(lib.books.iter().any(|b| b.dir == dir.to_string_lossy() && b.checked == 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 一時ファイルに書いてから置き換える：中身が入れ替わり、一時ファイルは残らない
    #[test]
    fn atomic_write() {
        let dir = std::env::temp_dir().join(format!("tombinder-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("project.json");
        write_atomic(&p, "一").unwrap();
        write_atomic(&p, "二").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "二");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("project.json")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
