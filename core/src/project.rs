//! 1冊＝1フォルダ（project.json / ocr / pages）の作成と読み込み
//!
//! 段階7（2026-11-13）から、処理データは対象フォルダ（自炊画像のフォルダ）の中の作業用フォルダ
//! `_tomBinder/` に置き、画像はコピーせず対象フォルダのものを元の名前のまま使う（project.json の images が ".."）。
//! そのフォルダを Android とやり取りするだけで続きができるように。
//! それまでの本（本の保存先に作り、画像を images/ に連番でコピーしたもの。images が "images"）もそのまま開ける

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "tif", "tiff", "jp2", "bmp", "webp"];

/// 対象フォルダの中に作る作業用フォルダの名前。Android のファイル選択や同期アプリで
/// 隠しフォルダが無視されないよう、ドットで始めない
pub const WORK_DIR: &str = "_tomBinder";

fn default_images() -> String {
    "images".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageEntry {
    /// ページ番号（"0001"）。ocr/・pages/ のファイル名に使う
    pub id: String,
    /// 画像のフォルダ（Book::images_dir）の中のファイル名。
    /// 対象フォルダの中の本では元のファイル名、それまでの本では images/ に連番でコピーした名前（"0001.jpg"）
    pub image: String,
    /// 元のファイル名
    pub original: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub format: u32,
    pub title: String,
    pub author: String,
    /// 読み込んだ画像フォルダ
    pub source_dir: String,
    /// 画像のフォルダ（本のフォルダからの相対）。".." は対象フォルダの中の本（段階7）、"images" はそれまでの本
    #[serde(default = "default_images")]
    pub images: String,
    pub created: String,
    pub pages: Vec<PageEntry>,
    #[serde(default)]
    pub ocr: OcrInfo,
    /// この本の規則（段階10③。検索・置換の「この本の規則として覚える」）。ないときは省く
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// 校正で「この本ではどちらでもよい」とした語のまとまり（proof::Issue の group。全角半角の不ぞろいなど）。ないときは省く
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proof_ok: Vec<String>,
}

/// 本の規則（段階10③）：kind が "text" なら文字列を、"pair" なら括弧の対（from・to は「開き…閉じ」）を置き換える
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub kind: String,
    pub from: String,
    pub to: String,
}

impl Rule {
    /// ページに「当てた」と覚えておくときの名前
    pub fn key(&self) -> String {
        format!("{}:{}→{}", self.kind, self.from, self.to)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OcrInfo {
    pub engine: String,
    pub finished: Option<String>,
}

/// 数字の部分を数として比べる並べ替え（"p2.jpg" < "p10.jpg"）
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then(ta.cmp(tb)).then(na.len().cmp(&nb.len()));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

pub fn list_images(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("フォルダを開けません：{e}"))?;
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            !name.starts_with('.')
                && p.extension()
                    .map(|e| IMAGE_EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
                    .unwrap_or(false)
        })
        .collect();
    v.sort_by(|a, b| {
        natural_cmp(
            &a.file_name().unwrap().to_string_lossy(),
            &b.file_name().unwrap().to_string_lossy(),
        )
    });
    Ok(v)
}

pub fn now_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    time_string(secs)
}

/// UNIX 時刻（秒）を UTC の日時の文字列にする（外部クレートを使わない）
pub fn time_string(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil_from_days（Howard Hinnant のアルゴリズム）
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

pub struct Book {
    pub dir: PathBuf,
    pub project: Project,
}

impl Book {
    pub fn images_dir(&self) -> PathBuf {
        if self.is_inplace() {
            self.dir.parent().map(Path::to_path_buf).unwrap_or_else(|| self.dir.clone())
        } else {
            self.dir.join(&self.project.images)
        }
    }
    /// 対象フォルダの中の作業用フォルダにある本か（段階7）
    pub fn is_inplace(&self) -> bool {
        self.project.images == ".."
    }
    pub fn ocr_dir(&self) -> PathBuf {
        self.dir.join("ocr")
    }
    pub fn pages_dir(&self) -> PathBuf {
        self.dir.join("pages")
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.project).map_err(|e| e.to_string())?;
        crate::library::write_atomic(&self.dir.join("project.json"), json).map_err(|e| e.to_string())
    }

    pub fn open(dir: &Path) -> Result<Book, String> {
        let s = std::fs::read_to_string(dir.join("project.json"))
            .map_err(|e| format!("project.json を読めません：{e}"))?;
        let project: Project = serde_json::from_str(&s).map_err(|e| format!("project.json が壊れています：{e}"))?;
        Ok(Book { dir: dir.to_path_buf(), project })
    }

    /// OCR がまだのページ
    pub fn pending(&self) -> Vec<PageEntry> {
        self.project
            .pages
            .iter()
            .filter(|p| !self.ocr_dir().join(format!("{}.json", p.id)).is_file())
            .cloned()
            .collect()
    }
}

/// 対象フォルダの中の作業用フォルダに本があれば、その場所
pub fn inplace_book(source: &Path) -> Option<PathBuf> {
    let d = source.join(WORK_DIR);
    d.join("project.json").is_file().then_some(d)
}

/// 画像フォルダから本のフォルダを用意する。次の順に探し、あれば開いて続きから処理する。
/// 1. 対象フォルダの中の作業用フォルダ（_tomBinder）
/// 2. 本の保存先にある、同じ画像フォルダから作った本（段階6までの形）
///
/// どれもなければ、対象フォルダの中に作業用フォルダを作る（画像はコピーしない）。
/// フォルダの名前から、書名と著者の初期値を分ける。「(一般小説) [著者] 書名」「[著者] 書名」の形なら
/// 著者を取り出し、先頭の分類（(…)・（…）・【…】）は外す。合わなければ名前全体を書名にする
pub fn split_folder_name(name: &str) -> (String, String) {
    let name = name.trim();
    let mut s = name;
    // 先頭の分類を外す（後ろに何か続くときだけ）
    loop {
        let t = s.trim_start();
        let close = match t.chars().next() {
            Some('(') => ')',
            Some('（') => '）',
            Some('【') => '】',
            _ => break,
        };
        match t.find(close) {
            Some(i) if !t[i + close.len_utf8()..].trim().is_empty() => s = &t[i + close.len_utf8()..],
            _ => break,
        }
    }
    let t = s.trim_start();
    let (author, rest) = match t.chars().next() {
        Some(open @ ('[' | '［')) => {
            let close = if open == '[' { ']' } else { '］' };
            let r = &t[open.len_utf8()..];
            match r.find(close) {
                Some(i) => (r[..i].trim().to_string(), r[i + close.len_utf8()..].trim()),
                None => (String::new(), t),
            }
        }
        _ => (String::new(), t),
    };
    let title = rest.trim();
    if title.is_empty() {
        return (name.to_string(), String::new());
    }
    (title.to_string(), author)
}

/// 書名と著者を直す（書き出しの1行目・2行目になる）。書名は空にできない。著者は空なら書き出しで行ごと省く
pub fn set_meta(dir: &Path, title: &str, author: &str) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("書名を入れてください".into());
    }
    let mut book = Book::open(dir)?;
    book.project.title = title.into();
    book.project.author = author.trim().into();
    book.save()
}

/// 対象フォルダに書き込めないときだけ、本の保存先に書名で作り、画像をコピーする（段階6までの形）。
/// `on_copy(済み枚数, 全枚数)` で進み具合を知らせる。
pub fn prepare_book(
    source: &Path,
    library: &Path,
    mut on_copy: impl FnMut(usize, usize),
) -> Result<Book, String> {
    if let Some(d) = inplace_book(source) {
        return Book::open(&d);
    }
    let title = source
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "無題".into());

    let images = list_images(source)?;

    if library.is_dir() {
        // 同名フォルダがあれば、同じ画像フォルダ由来か確かめる（段階6までの本の続き）
        let mut dir = library.join(&title);
        let mut n = 2;
        while dir.join("project.json").is_file() {
            if let Ok(b) = Book::open(&dir) {
                if Path::new(&b.project.source_dir) == source {
                    return Ok(b);
                }
            }
            dir = library.join(format!("{title} ({n})"));
            n += 1;
        }
    }
    if images.is_empty() {
        return Err("画像が見つかりません（jpg / png / tif など）".into());
    }

    // 書名と著者の初期値は、フォルダの名前から分ける（「(一般小説) [著者] 書名」など。あとで画面から直せる）
    let (book_title, book_author) = split_folder_name(&title);
    let make_project = |images_rel: &str, pages: Vec<PageEntry>| Project {
        format: 1,
        title: book_title.clone(),
        author: book_author.clone(),
        source_dir: source.to_string_lossy().into(),
        images: images_rel.into(),
        created: now_string(),
        pages,
        ocr: OcrInfo { engine: "NDLOCR-Lite".into(), finished: None },
        rules: Vec::new(),
        proof_ok: Vec::new(),
    };

    // 対象フォルダの中に作る
    {
        let dir = source.join(WORK_DIR);
        let made = ["ocr", "pages"].iter().all(|sub| std::fs::create_dir_all(dir.join(sub)).is_ok());
        if made {
            let pages = images
                .iter()
                .enumerate()
                .map(|(i, src)| {
                    let name: String = src.file_name().unwrap().to_string_lossy().into();
                    PageEntry { id: format!("{:04}", i + 1), image: name.clone(), original: name }
                })
                .collect();
            let book = Book { dir, project: make_project("..", pages) };
            if book.save().is_ok() {
                on_copy(images.len(), images.len());
                return Ok(book);
            }
        }
        let _ = std::fs::remove_dir_all(source.join(WORK_DIR));
    }

    // 書き込めないとき：本の保存先に作り、画像をコピーする（段階6までの形）
    std::fs::create_dir_all(library).map_err(|e| format!("保存先を作れません：{e}"))?;
    let mut dir = library.join(&title);
    let mut n = 2;
    while dir.exists() {
        dir = library.join(format!("{title} ({n})"));
        n += 1;
    }
    for sub in ["images", "ocr", "pages"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(|e| format!("保存先を作れません：{e}"))?;
    }
    let total = images.len();
    let mut pages = Vec::with_capacity(total);
    for (i, src) in images.iter().enumerate() {
        let id = format!("{:04}", i + 1);
        let ext = src
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_else(|| "jpg".into());
        let image = format!("{id}.{ext}");
        std::fs::copy(src, dir.join("images").join(&image))
            .map_err(|e| format!("画像をコピーできません（{}）：{e}", src.display()))?;
        pages.push(PageEntry { id, image, original: src.file_name().unwrap().to_string_lossy().into() });
        on_copy(i + 1, total);
    }
    let book = Book { dir, project: make_project("images", pages) };
    book.save()?;
    Ok(book)
}

/// 段階6までの本（本の保存先・画像は images/ にコピー）を、対象フォルダの中の作業用フォルダへ移す。
/// project.json・ocr/・pages/ を写し、画像は対象フォルダの元の画像を使うように書き換える。
/// 元の本のフォルダは消さない（呼ぶ側で確かめてからゴミ箱に入れる）。新しい本のフォルダを返す
pub fn move_into_source(dir: &Path) -> Result<PathBuf, String> {
    let book = Book::open(dir)?;
    if book.is_inplace() {
        return Err("この本はすでに対象フォルダの中にあります".into());
    }
    let src = PathBuf::from(&book.project.source_dir);
    if !src.is_dir() {
        return Err(format!("対象フォルダが見つかりません：{}", src.display()));
    }
    let target = src.join(WORK_DIR);
    if target.exists() {
        return Err(format!("対象フォルダの中にすでに {WORK_DIR} があります：{}", target.display()));
    }
    // 対象フォルダの画像が、コピーしたものと同じか（大きさで）確かめる
    let mut missing = Vec::new();
    for p in &book.project.pages {
        let orig = src.join(&p.original);
        let copy = book.images_dir().join(&p.image);
        let size = |q: &Path| std::fs::metadata(q).map(|m| m.len()).ok();
        match (size(&orig), size(&copy)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(_), None) => {}
            _ => missing.push(p.original.clone()),
        }
    }
    if !missing.is_empty() {
        let n = missing.len();
        missing.truncate(5);
        return Err(format!(
            "対象フォルダの画像が、本の画像と合いません（{n}枚。{} など）。対象フォルダを動かしたり画像を差し替えたりしていませんか",
            missing.join("、")
        ));
    }
    let tmp = src.join(format!(".{WORK_DIR}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    let result = (|| -> Result<(), String> {
        for sub in ["ocr", "pages"] {
            std::fs::create_dir_all(tmp.join(sub)).map_err(|e| format!("対象フォルダに書き込めません：{e}"))?;
        }
        if let Ok(rd) = std::fs::read_dir(book.ocr_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() {
                    std::fs::copy(&p, tmp.join("ocr").join(e.file_name())).map_err(|e| e.to_string())?;
                }
            }
        }
        for p in &book.project.pages {
            let f = book.pages_dir().join(format!("{}.json", p.id));
            let Ok(s) = std::fs::read_to_string(&f) else { continue };
            let mut v: serde_json::Value = serde_json::from_str(&s).map_err(|e| format!("{}.json：{e}", p.id))?;
            v["image"] = serde_json::Value::String(p.original.clone());
            let json = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            std::fs::write(tmp.join("pages").join(format!("{}.json", p.id)), json).map_err(|e| e.to_string())?;
        }
        // 画像で調べた結果（imgcheck.rs）
        let check = book.dir.join(crate::imgcheck::FILE);
        if check.is_file() {
            std::fs::copy(&check, tmp.join(crate::imgcheck::FILE)).map_err(|e| e.to_string())?;
        }
        let mut project = book.project.clone();
        project.images = "..".into();
        for p in &mut project.pages {
            p.image = p.original.clone();
        }
        Book { dir: tmp.clone(), project }.save()
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, &target).map_err(|e| format!("作業用フォルダを置けません：{e}"))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural() {
        let mut v = vec!["p10.jpg", "p2.jpg", "P1.jpg", "p02.jpg", "a.jpg"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["a.jpg", "P1.jpg", "p2.jpg", "p02.jpg", "p10.jpg"]);
    }

    /// 対象フォルダの中に作業用フォルダを作り、画像はコピーしない。段階6までの本を移せる
    #[test]
    fn inplace_and_move() {
        let base = std::env::temp_dir().join(format!("tb-inplace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("(一般小説) [著者] 本");
        std::fs::create_dir_all(&src).unwrap();
        for n in ["p10.jpg", "p2.jpg", "p1.png"] {
            std::fs::write(src.join(n), n).unwrap();
        }
        let lib = base.join("lib");
        let b = prepare_book(&src, &lib, |_, _| {}).unwrap();
        assert_eq!(b.dir, src.join(WORK_DIR));
        assert!(b.is_inplace());
        assert_eq!(b.images_dir(), src);
        let names: Vec<&str> = b.project.pages.iter().map(|p| p.image.as_str()).collect();
        assert_eq!(names, vec!["p1.png", "p2.jpg", "p10.jpg"]);
        assert!(!lib.exists() && !src.join(WORK_DIR).join("images").exists());
        // もう一度選ぶと同じ本
        assert_eq!(prepare_book(&src, &lib, |_, _| {}).unwrap().dir, b.dir);
        std::fs::remove_dir_all(src.join(WORK_DIR)).unwrap();

        // 段階6までの形の本（本の保存先・画像は images/ に連番でコピー）を作って、対象フォルダへ移す
        let old = lib.join("本");
        for sub in ["images", "ocr", "pages"] {
            std::fs::create_dir_all(old.join(sub)).unwrap();
        }
        let mut entries = Vec::new();
        for (i, n) in ["p1.png", "p2.jpg", "p10.jpg"].iter().enumerate() {
            let id = format!("{:04}", i + 1);
            let image = format!("{id}.{}", n.rsplit('.').next().unwrap());
            std::fs::copy(src.join(n), old.join("images").join(&image)).unwrap();
            entries.push(PageEntry { id, image, original: n.to_string() });
        }
        let ob = Book {
            dir: old.clone(),
            project: Project {
                format: 1,
                title: "本".into(),
                author: String::new(),
                source_dir: src.to_string_lossy().into(),
                images: "images".into(),
                created: String::new(),
                pages: entries,
                ocr: OcrInfo::default(),
                rules: Vec::new(),
                proof_ok: Vec::new(),
            },
        };
        ob.save().unwrap();
        assert!(!ob.is_inplace() && old.join("images/0001.png").is_file());
        std::fs::write(old.join("ocr/0001.xml"), "<x/>").unwrap();
        std::fs::write(
            old.join("pages/0001.json"),
            r#"{"image":"0001.png","size":[1,1],"status":"確認済み","lines":[],"marks":[],"continues":false}"#,
        )
        .unwrap();
        let nd = move_into_source(&old).unwrap();
        assert_eq!(nd, src.join(WORK_DIR));
        let nb = Book::open(&nd).unwrap();
        assert!(nb.is_inplace());
        assert_eq!(nb.project.pages[0].image, "p1.png");
        assert!(nd.join("ocr/0001.xml").is_file());
        let pg = crate::library::read_page(&nb, "0001").unwrap();
        assert_eq!((pg.image.as_str(), pg.status.as_str()), ("p1.png", "確認済み"));
        assert!(old.join("project.json").is_file()); // 元の本は残す（呼ぶ側でゴミ箱へ）
        assert!(move_into_source(&old).is_err()); // もうある
        let _ = std::fs::remove_dir_all(&base);
    }

    /// フォルダの名前から書名と著者の初期値を分ける
    #[test]
    fn folder_name_split() {
        let f = |n: &str| split_folder_name(n);
        assert_eq!(f("(一般小説) [山田太郎] 星の旅"), ("星の旅".into(), "山田太郎".into()));
        assert_eq!(f("[山田太郎] 星の旅"), ("星の旅".into(), "山田太郎".into()));
        assert_eq!(f("（文庫）【SF】［山田 太郎］ 星の旅 上"), ("星の旅 上".into(), "山田 太郎".into()));
        assert_eq!(f("星の旅"), ("星の旅".into(), String::new()));
        assert_eq!(f("(一般小説) 星の旅"), ("星の旅".into(), String::new()));
        // 分類だけ・著者だけのときは名前全体を書名に
        assert_eq!(f("(上)"), ("(上)".into(), String::new()));
        assert_eq!(f("[山田太郎]"), ("[山田太郎]".into(), String::new()));
    }

    /// 書名と著者を直す（project.json に書く。書名は空にできない）
    #[test]
    fn meta_edit() {
        let base = std::env::temp_dir().join(format!("tombinder-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("(一般小説) [著者名] 書名");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("001.jpg"), "x").unwrap();
        let b = prepare_book(&src, &base.join("lib"), |_, _| {}).unwrap();
        assert_eq!((b.project.title.as_str(), b.project.author.as_str()), ("書名", "著者名"));
        set_meta(&b.dir, " 新しい書名 ", " 新しい著者 ").unwrap();
        let b2 = Book::open(&b.dir).unwrap();
        assert_eq!((b2.project.title.as_str(), b2.project.author.as_str()), ("新しい書名", "新しい著者"));
        assert!(set_meta(&b.dir, "  ", "x").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
