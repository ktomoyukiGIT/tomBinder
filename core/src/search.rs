//! 本全体の検索・置換と本の規則（段階10③、仕様書10章）
//!
//! - 検索の形：文字列（text）と括弧の対（pair。開き・閉じの組を、中身はそのままで別の組に）
//! - 半角・全角を区別しない（初期値）：全角の英数字・記号（！〜～）と全角の空白を半角に見て比べる
//! - 対象は行の text（ocr は変えない）。柱・ノンブル・無視の行と、画像のページは除く
//! - 本の規則（project.json の rules）：未確認のページを開いたとき（取り込んだばかりのページも）と、
//!   読み直しの候補に当てる。ページごとに当てた規則を覚え（rules_seen）、同じ規則は二度当てない

use crate::convert::{is_skipped_role, Page};
use crate::project::{Book, Rule};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 括弧の対の from・to の書き方（"<…>" → 開き "<"、閉じ ">"）
pub const PAIR_SEP: char = '…';

/// 半角・全角を区別しないで比べるための字
fn fold(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '\u{3000}' => ' ',
        _ => c,
    }
}

fn chars_of(s: &str, loose: bool) -> Vec<char> {
    s.chars().map(|c| if loose { fold(c) } else { c }).collect()
}

/// hay の from 文字目から needle を探す（文字の位置）
fn find_at(hay: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// 括弧の対の from を開き・閉じに分ける
pub fn split_pair(s: &str) -> Option<(String, String)> {
    let (a, b) = s.split_once(PAIR_SEP)?;
    (!a.is_empty() && !b.is_empty()).then(|| (a.to_string(), b.to_string()))
}

/// 1行の中の当てはまる箇所（文字の位置の [始め, 終わり)）と、置き換えたあとの文字列
pub fn matches(text: &str, kind: &str, from: &str, to: &str, loose: bool) -> Vec<(usize, usize, String)> {
    let hay = chars_of(text, loose);
    let orig: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    match kind {
        "pair" => {
            let (Some((o, c)), Some((to_o, to_c))) = (split_pair(from), split_pair(to)) else { return out };
            let (o, c) = (chars_of(&o, loose), chars_of(&c, loose));
            let mut i = 0;
            while let Some(s) = find_at(&hay, &o, i) {
                let inner = s + o.len();
                // 同じ行の中で、次の開きより前にある閉じとだけ対にする
                let next_open = find_at(&hay, &o, inner);
                match find_at(&hay, &c, inner) {
                    Some(e) if next_open.map_or(true, |n| e < n) => {
                        let mid: String = orig[inner..e].iter().collect();
                        out.push((s, e + c.len(), format!("{to_o}{mid}{to_c}")));
                        i = e + c.len();
                    }
                    _ => i = inner,
                }
            }
        }
        _ => {
            let n = chars_of(from, loose);
            let mut i = 0;
            while let Some(s) = find_at(&hay, &n, i) {
                out.push((s, s + n.len(), to.to_string()));
                i = s + n.len();
            }
        }
    }
    out
}

/// 当てはまる箇所を置き換えた文字列
fn replace_all(text: &str, kind: &str, from: &str, to: &str, loose: bool) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for (s, e, r) in matches(text, kind, from, to, loose).into_iter().rev() {
        chars.splice(s..e, r.chars());
    }
    chars.into_iter().collect()
}

/// 規則を1つの文字列に当てる（規則は半角・全角を区別しない）
pub fn apply_rule(text: &str, r: &Rule) -> String {
    replace_all(text, &r.kind, &r.from, &r.to, true)
}

pub fn apply_rules(text: &str, rules: &[Rule]) -> String {
    rules.iter().fold(text.to_string(), |t, r| apply_rule(&t, r))
}

/// 未確認のページに、まだ当てていない規則を当てる（read_page_full から。ファイルには次の保存で書かれる）。
/// 何か変えたら true
pub fn fill_rules(page: &mut Page, rules: &[Rule]) -> bool {
    if page.status == "確認済み" {
        return false;
    }
    let mut changed = false;
    for r in rules {
        let key = r.key();
        if page.rules_seen.contains(&key) {
            continue;
        }
        for l in page.lines.iter_mut().filter(|l| !is_skipped_role(&l.role)) {
            let t = apply_rule(&l.text, r);
            if t != l.text {
                l.text = t;
                changed = true;
            }
        }
        page.rules_seen.push(key);
    }
    changed
}

// ───────── 検索・置換（Mac の画面から） ─────────

#[derive(Debug, Clone, Deserialize)]
pub struct Query {
    /// "text" ／ "pair"
    pub kind: String,
    pub from: String,
    pub to: String,
    /// 半角・全角を区別しない
    #[serde(default = "yes")]
    pub loose: bool,
    /// 未確認のページだけ
    #[serde(default)]
    pub todo_only: bool,
}

fn yes() -> bool {
    true
}

impl Query {
    fn check(&self) -> Result<(), String> {
        match self.kind.as_str() {
            "text" if self.from.is_empty() => Err("探す文字列が空です".into()),
            "text" => Ok(()),
            "pair" if split_pair(&self.from).is_none() || split_pair(&self.to).is_none() => {
                Err("括弧の対は、開きと閉じの両方を入れてください".into())
            }
            "pair" => Ok(()),
            k => Err(format!("検索の形が不正です：{k}")),
        }
    }
}

/// 当てはまった箇所
#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    /// ページ一覧での番号（0から）
    pub index: usize,
    pub id: String,
    /// 行の番号（0から）
    pub line: usize,
    /// 文字の位置 [start, end)
    pub start: usize,
    pub end: usize,
    /// 行の text（置き換えのとき、変わっていないかを確かめる）
    pub text: String,
    pub before: String,
    pub matched: String,
    pub after: String,
    /// 置き換えたあとの文字列（当てはまった部分だけ）
    pub replaced: String,
    pub status: String,
    /// 画像（切り抜きの表示用）
    pub image: String,
    pub size: [i32; 2],
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 行の字数（切り抜く位置の見当）
    pub chars: usize,
}

/// 前後の文に出す字数
const CONTEXT: usize = 12;

pub fn find(dir: &Path, q: &Query) -> Result<Vec<Hit>, String> {
    q.check()?;
    let book = Book::open(dir)?;
    let mut out = Vec::new();
    for (index, e) in book.project.pages.iter().enumerate() {
        let Ok(page) = crate::library::read_page_text(&book, &e.id) else { continue };
        if q.todo_only && page.status == "確認済み" {
            continue;
        }
        for (k, l) in page.lines.iter().enumerate() {
            if is_skipped_role(&l.role) {
                continue;
            }
            let cs: Vec<char> = l.text.chars().collect();
            for (s, en, r) in matches(&l.text, &q.kind, &q.from, &q.to, q.loose) {
                out.push(Hit {
                    index,
                    id: e.id.clone(),
                    line: k,
                    start: s,
                    end: en,
                    text: l.text.clone(),
                    before: cs[s.saturating_sub(CONTEXT)..s].iter().collect(),
                    matched: cs[s..en].iter().collect(),
                    after: cs[en..(en + CONTEXT).min(cs.len())].iter().collect(),
                    replaced: r,
                    status: page.status.clone(),
                    image: book.images_dir().join(&e.image).to_string_lossy().into(),
                    size: page.size,
                    bbox: l.bbox,
                    chars: cs.len(),
                });
            }
        }
    }
    Ok(out)
}

/// 置き換える箇所（検索の結果から選んだもの）
#[derive(Debug, Clone, Deserialize)]
pub struct Pick {
    pub id: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// 検索したときの行の text
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Unpicked {
    pub id: String,
}

#[derive(Debug, Default, Serialize)]
pub struct ReplaceOut {
    /// 置き換えた箇所とページの数
    pub replaced: usize,
    pub pages: Vec<String>,
    /// 検索のあとでファイルが変わったので、置き換えなかったページ
    pub stale: Vec<String>,
    /// 規則として覚えたか（同じ規則がすでにあれば false）
    pub remembered: bool,
}

/// 選んだ箇所を置き換えて保存する（edited_at・edited_by を書く。status は変えない）。
/// remember なら規則として project.json の rules に足し、検索で当てはまったページ（others を含む。
/// チェックを外した箇所のあるページ）には「当てた」印を付ける（外した箇所が、開いたときに規則で置き換わらないように）
pub fn replace(dir: &Path, q: &Query, picks: Vec<Pick>, others: Vec<Unpicked>, remember: bool, by: &str) -> Result<ReplaceOut, String> {
    q.check()?;
    let mut book = Book::open(dir)?;
    let rule = Rule { kind: q.kind.clone(), from: q.from.clone(), to: q.to.clone() };
    let mut out = ReplaceOut::default();
    let mut ids: Vec<String> = picks.iter().map(|p| p.id.clone()).collect();
    ids.extend(others.into_iter().map(|o| o.id));
    ids.sort();
    ids.dedup();
    for id in ids {
        let mut page = crate::library::read_page_full(&book, &id)?;
        let mut ps: Vec<&Pick> = picks.iter().filter(|p| p.id == id).collect();
        // 検索のあとで変わった行があれば、そのページは置き換えない
        if ps.iter().any(|p| page.lines.get(p.line).map_or(true, |l| l.text != p.text)) {
            out.stale.push(id);
            continue;
        }
        ps.sort_by(|a, b| (b.line, b.start).cmp(&(a.line, a.start)));
        let mut n = 0;
        for p in ps {
            let l = &mut page.lines[p.line];
            // 置き換えたあとの文字列は、その箇所だけを検索し直して作る（括弧の中身はそのまま）
            let found = matches(&l.text, &q.kind, &q.from, &q.to, q.loose).into_iter().find(|m| m.0 == p.start && m.1 == p.end);
            let Some((s, e, r)) = found else { continue };
            let mut cs: Vec<char> = l.text.chars().collect();
            cs.splice(s..e, r.chars());
            l.text = cs.into_iter().collect();
            n += 1;
        }
        if remember && !page.rules_seen.contains(&rule.key()) {
            page.rules_seen.push(rule.key());
        }
        if n > 0 {
            page.edited_at = Some(crate::project::now_string());
            page.edited_by = Some(by.into());
            out.replaced += n;
            out.pages.push(id.clone());
        } else if !remember {
            continue;
        }
        crate::library::write_page(&book, &id, &page)?;
    }
    if remember && !book.project.rules.iter().any(|r| r.key() == rule.key()) {
        book.project.rules.push(rule);
        book.save()?;
        out.remembered = true;
    }
    Ok(out)
}

/// 本の規則の一覧
pub fn rules(dir: &Path) -> Result<Vec<Rule>, String> {
    Ok(Book::open(dir)?.project.rules)
}

/// 規則を足す（検索・置換を通さずに。2026-11-18）。同じ規則がすでにあれば何もしない。
/// 足した規則は、まだ当てていない未確認のページを開いたときと、読み直しの候補に効く
pub fn add_rule(dir: &Path, rule: Rule) -> Result<Vec<Rule>, String> {
    Query { kind: rule.kind.clone(), from: rule.from.clone(), to: rule.to.clone(), loose: true, todo_only: false }.check()?;
    let mut book = Book::open(dir)?;
    if !book.project.rules.iter().any(|r| r.key() == rule.key()) {
        book.project.rules.push(rule);
        book.save()?;
    }
    Ok(book.project.rules)
}

/// 規則を消す（index は一覧の番号）。すでに当てたページの文字は戻さない
pub fn delete_rule(dir: &Path, index: usize) -> Result<Vec<Rule>, String> {
    let mut book = Book::open(dir)?;
    if index >= book.project.rules.len() {
        return Err("その規則はありません".into());
    }
    book.project.rules.remove(index);
    book.save()?;
    Ok(book.project.rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: &str, from: &str, to: &str) -> Rule {
        Rule { kind: kind.into(), from: from.into(), to: to.into() }
    }

    #[test]
    fn match_text_and_width() {
        // 半角・全角を区別しない
        let m = matches("ａｂｃとabc", "text", "abc", "x", true);
        assert_eq!(m.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), vec![(0, 3), (4, 7)]);
        assert_eq!(matches("ａｂｃとabc", "text", "abc", "x", false).len(), 1);
        assert_eq!(replace_all("いい、いい", "text", "いい", "良い", true), "良い、良い");
    }

    #[test]
    fn match_pair() {
        let to = "〈…〉";
        assert_eq!(replace_all("<火星>と＜金星＞", "pair", "<…>", to, true), "〈火星〉と〈金星〉");
        // 半角・全角を区別するなら、全角の＜＞は当てはまらない
        assert_eq!(replace_all("<火星>と＜金星＞", "pair", "<…>", to, false), "〈火星〉と＜金星＞");
        // 対になっていないものは変えない（閉じのない開き、次の開きのあとの閉じ）
        assert_eq!(replace_all("a<b と <c>d", "pair", "<…>", to, true), "a<b と 〈c〉d");
        assert_eq!(replace_all("x>y<", "pair", "<…>", to, true), "x>y<");
        // 2字の括弧
        assert_eq!(replace_all("<<題>>", "pair", "<<…>>", "《《…》》", true), "《《題》》");
        assert!(split_pair("<>").is_none());
    }

    #[test]
    fn rules_once() {
        let mut page: Page = serde_json::from_str(
            r#"{"image":"x","size":[600,1000],"status":"未確認","continues":false,"marks":[],"lines":[
              {"box":[500,100,20,800],"ocr":"","text":"<星>を見た","conf":0.9,"role":"本文","indent":false,"ruby":false},
              {"box":[20,10,20,80],"ocr":"","text":"<柱>","conf":0.9,"role":"柱","indent":false,"ruby":false}]}"#,
        )
        .unwrap();
        // 文字列を増やす規則でも、二度は当てない
        let rs = vec![rule("pair", "<…>", "〈…〉"), rule("text", "見た", "見たよ")];
        assert!(fill_rules(&mut page, &rs));
        assert_eq!(page.lines[0].text, "〈星〉を見たよ");
        assert_eq!(page.lines[1].text, "<柱>"); // 柱は変えない
        assert!(!fill_rules(&mut page, &rs));
        assert_eq!(page.lines[0].text, "〈星〉を見たよ");
        // 確認済みのページには当てない
        page.status = "確認済み".into();
        page.rules_seen.clear();
        page.lines[0].text = "<月>".into();
        assert!(!fill_rules(&mut page, &rs));
        assert_eq!(apply_rules("＜月＞", &rs), "〈月〉");
        // 読み直しの候補にも効く
        let c = crate::convert::Cand { text: "<月>".into(), how: String::new() };
        assert_eq!(crate::library::clean_cands(&page, 0, vec![c], &rs)[0].text, "〈月〉");
    }

    /// 一時フォルダの本で、検索・置換・規則として覚える・規則が未確認のページに効く
    #[test]
    fn find_replace_remember() {
        let dir = std::env::temp_dir().join(format!("tombinder-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"},{"id":"0002","image":"b.jpg","original":"b.jpg"},
                        {"id":"0003","image":"c.jpg","original":"c.jpg"}],"ocr":{"engine":"","finished":null}}"#,
        )
        .unwrap();
        let page = |status: &str, texts: &[&str]| {
            let ls: Vec<String> = texts
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    format!(
                        r#"{{"box":[{},100,20,800],"ocr":"{t}","text":"{t}","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":false}}"#,
                        500 - i * 30
                    )
                })
                .collect();
            format!(
                r#"{{"image":"x","size":[600,1000],"status":"{status}","continues":false,"marks":[],"blank_read":true,"lines":[{}]}}"#,
                ls.join(",")
            )
        };
        std::fs::write(dir.join("pages/0001.json"), page("未確認", &["<火星>と<金星>", "なし"])).unwrap();
        std::fs::write(dir.join("pages/0002.json"), page("確認済み", &["＜土星＞"])).unwrap();
        let q = Query { kind: "pair".into(), from: "<…>".into(), to: "〈…〉".into(), loose: true, todo_only: false };
        let hits = find(&dir, &q).unwrap();
        assert_eq!(hits.len(), 3);
        assert_eq!((hits[0].before.as_str(), hits[0].matched.as_str(), hits[0].after.as_str()), ("", "<火星>", "と<金星>"));
        assert_eq!(hits[1].replaced, "〈金星〉");
        assert_eq!(hits[2].status, "確認済み");
        let todo = Query { todo_only: true, ..q.clone() };
        assert_eq!(find(&dir, &todo).unwrap().len(), 2);

        // 1ページ目の2つ目（金星）はチェックを外し、2ページ目は置き換える。規則として覚える
        let pick = |h: &Hit| Pick { id: h.id.clone(), line: h.line, start: h.start, end: h.end, text: h.text.clone() };
        let picks = vec![pick(&hits[0]), pick(&hits[2])];
        let out = replace(&dir, &q, picks, vec![Unpicked { id: "0001".into() }], true, "Mac").unwrap();
        assert_eq!((out.replaced, out.remembered), (2, true));
        assert!(out.stale.is_empty());
        let book = Book::open(&dir).unwrap();
        assert_eq!(book.project.rules, vec![rule("pair", "<…>", "〈…〉")]);
        let p1 = crate::library::read_page_full(&book, "0001").unwrap();
        // チェックを外した箇所は、開いても規則で置き換わらない
        assert_eq!(p1.lines[0].text, "〈火星〉と<金星>");
        assert_eq!(p1.edited_by.as_deref(), Some("Mac"));
        let p2 = crate::library::read_page_full(&book, "0002").unwrap();
        assert_eq!((p2.lines[0].text.as_str(), p2.status.as_str()), ("〈土星〉", "確認済み"));

        // あとから取り込んだ（規則をまだ当てていない）未確認のページには、開いたときに効く
        std::fs::write(dir.join("pages/0003.json"), page("未確認", &["<木星>"])).unwrap();
        assert_eq!(crate::library::read_page_full(&book, "0003").unwrap().lines[0].text, "〈木星〉");

        // 検索のあとでファイルが変わったページは置き換えない
        let hits = find(&dir, &q).unwrap();
        assert_eq!(hits.len(), 1);
        std::fs::write(dir.join("pages/0001.json"), page("未確認", &["<火星>と<金星>だ", "なし"])).unwrap();
        let out = replace(&dir, &q, vec![pick(&hits[0])], vec![], false, "Mac").unwrap();
        assert_eq!((out.replaced, out.stale.clone()), (0, vec!["0001".to_string()]));

        // 規則を消す・足す
        assert!(delete_rule(&dir, 0).unwrap().is_empty());
        assert!(add_rule(&dir, rule("pair", "<…", "〈…〉")).is_err());
        assert_eq!(add_rule(&dir, rule("text", "ヴ", "ゔ")).unwrap().len(), 1);
        assert_eq!(add_rule(&dir, rule("text", "ヴ", "ゔ")).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
