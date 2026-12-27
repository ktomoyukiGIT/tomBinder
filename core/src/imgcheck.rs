//! 画像で調べた結果（校正の「読み直しの違い」「・の抜け」「パ行・バ行」「ページの順」。仕様書15章）。
//!
//! 読むのは Mac 版（scripts/check_image.py を NDLOCR-Lite の Python で動かす）。結果は本のフォルダの
//! image_check.json に残し、Mac と Android の校正（proof.rs）が一覧に出す。ページのファイルは変えない
//! （確認済みのページに触らず、Android で直している途中のページとも食い違わないように）。
//!
//! - ページの順：ノンブル（ページ番号）を読んだ数字と、ページの並びを比べる（order_jumps）
//! - 読み直しの違い：行を切り抜き方を変えて読み直し、今の行と違う所（differ.rs）
//! - 「・」の抜け：カタカナの続く語（人名など）のある行の、読み直しにだけある「・」（missing.rs）
//! - パ行・バ行：行の中のパ行・バ行の字を前後2字ずつの短い切り抜きで読み直し、反対の字が正しそうな所
//!   （行をまるごと読むと、字が縮んで濁点と半濁点が見分けられないことがある）

use crate::convert::{is_skipped_role, Page};
use crate::differ::Differ;
use crate::missing::Miss;
use crate::project::Book;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

pub const FILE: &str = "image_check.json";

/// 1ページの結果
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PageCheck {
    /// ノンブルの位置と、読めた数字（数字がなければ省く）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nombre: Option<Nombre>,
    /// パ行・バ行の、反対の字が正しそうな所
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pb: Vec<PbHit>,
    /// 校正の「括弧の対」の読み直しで見つけた、抜けた括弧（missing.rs）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brackets: Vec<Miss>,
    /// カタカナの続く行を読み直して見つけた、抜けた「・」（まだ調べていないときは None）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dots: Option<Vec<Miss>>,
    /// 読み直した行のうち、今の行と違ったもの（まだ読み直していないときは None）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differs: Option<Vec<Differ>>,
    /// ノンブルとパ行・バ行をまだ調べていない（括弧の読み直しの結果だけがある）
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pb_todo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nombre {
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    pub text: String,
}

/// 反対の字が正しそうな所。行の番号ではなく、枠と前後の字で覚える（あとで行や文を直しても外れないように）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PbHit {
    /// 行の枠
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 行の何文字目か（注記・ルビ・空白を除いて数える）
    pub at: usize,
    /// 調べたときの、前後2字ずつを含む文字と、その中の何文字目か
    pub near: String,
    pub pos: usize,
}

type Checks = BTreeMap<String, PageCheck>;

/// 読み書きが重ならないように
static LOCK: Mutex<()> = Mutex::new(());

/// 本の結果を読む（ないときは空）
pub fn load(book: &Book) -> Checks {
    std::fs::read_to_string(book.dir.join(FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn update(book: &Book, f: impl FnOnce(&mut Checks) -> bool) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = load(book);
    if !f(&mut c) {
        return Ok(());
    }
    let json = serde_json::to_string_pretty(&c).map_err(|e| e.to_string())?;
    crate::library::write_atomic(&book.dir.join(FILE), json).map_err(|e| format!("{FILE} を保存できません：{e}"))
}

/// 1ページの結果を書く（括弧の読み直しの結果は、前のものを残す）
pub fn store(book: &Book, id: &str, mut check: PageCheck) -> Result<(), String> {
    update(book, |c| {
        check.brackets = c.get(id).map(|o| o.brackets.clone()).unwrap_or_default();
        c.insert(id.to_string(), check.clone()) != Some(check)
    })
}

/// 括弧の読み直しの結果を書く：(ページの id, 読み直した行の枠, 見つけたもの)。同じ行の前の結果は置き換える
pub fn store_brackets(book: &Book, results: Vec<(String, Vec<[i32; 4]>, Vec<Miss>)>) -> Result<(), String> {
    update(book, |c| {
        for (id, boxes, found) in results {
            if found.is_empty() && !c.contains_key(&id) {
                continue;
            }
            let p = c.entry(id).or_insert_with(|| PageCheck { pb_todo: true, ..Default::default() });
            p.brackets.retain(|m| !boxes.contains(&m.bbox));
            p.brackets.extend(found);
        }
        true
    })
}

/// ページの結果を消す（OCR し直すとき。次の「画像で調べる」で調べ直す）
pub fn forget(book: &Book, id: &str) -> Result<(), String> {
    update(book, |c| c.remove(id).is_some())
}

/// 行を読み直した結果だけを書く（ノンブルとパ行・バ行は、前に調べた結果を残す）
pub fn store_reads(book: &Book, id: &str, dots: Vec<Miss>, differs: Vec<Differ>) -> Result<(), String> {
    update(book, |c| {
        let p = c.entry(id.to_string()).or_insert_with(|| PageCheck { pb_todo: true, ..Default::default() });
        (p.dots, p.differs) = (Some(dots), Some(differs));
        true
    })
}

/// まだ調べていないページ（OCR の済んだものだけ。画像のページは除く）。行の読み直しだけがまだのページも入る
pub fn todo(book: &Book) -> Vec<String> {
    let done = load(book);
    book.project
        .pages
        .iter()
        .filter(|p| done.get(&p.id).map_or(true, |c| c.pb_todo || c.dots.is_none() || c.differs.is_none()) && book.pages_dir().join(format!("{}.json", p.id)).is_file())
        .filter(|p| crate::library::read_page(book, &p.id).map_or(true, |pg| !pg.picture))
        .map(|p| p.id.clone())
        .collect()
}

// ───────── 行の読み直し ─────────

/// 読み直す行（枠と今の本文）。崩れたページは、行の形が合わないので読まない
pub fn read_asks(page: &Page) -> Vec<([i32; 4], String)> {
    if crate::proof::broken_page(page).is_some() {
        return vec![];
    }
    page.lines.iter().filter(|l| l.role == "本文").map(|l| (l.bbox, l.text.clone())).collect()
}

// ───────── 「・」の抜け ─────────

/// 「・」の抜けを見る行のめやす：カタカナが続く字数と、その語が本の中に出る回数（何度も出る語は、ふつうの語・もう合っている名前とみる）
const KATAKANA: usize = 4;
const RARE: usize = 3;

fn is_katakana(c: char) -> bool {
    matches!(c, 'ァ'..='ヴ' | 'ー')
}

/// 行の中の、カタカナが KATAKANA 字以上続く語
fn katakana_words(text: &str) -> Vec<String> {
    let cs: Vec<char> = text.chars().collect();
    let t: Vec<char> = plain_at(&cs).into_iter().map(|i| cs[i]).collect();
    t.split(|&c| !is_katakana(c)).filter(|w| w.len() >= KATAKANA).map(|w| w.iter().collect()).collect()
}

/// 本全体で、カタカナの続く語が何回出るか
pub fn katakana_counts<'a>(pages: impl Iterator<Item = &'a Page>) -> BTreeMap<String, usize> {
    let mut n = BTreeMap::new();
    for l in pages.flat_map(|p| &p.lines).filter(|l| l.role == "本文") {
        for w in katakana_words(&l.text) {
            *n.entry(w).or_insert(0) += 1;
        }
    }
    n
}

/// 「・」が抜けていないか見る行か（まれなカタカナの語があるか）
pub fn dot_line(text: &str, counts: &BTreeMap<String, usize>) -> bool {
    katakana_words(text).iter().any(|w| counts.get(w).map_or(true, |&n| n <= RARE))
}

/// 読み直した行 read から、抜けた「・」を探す。カタカナの隣に1字だけ足すもの
pub fn dot_hits(bbox: [i32; 4], text: &str, read: &str) -> Vec<Miss> {
    let near = |m: &Miss| {
        let cs: Vec<char> = m.near.chars().collect();
        m.pos > 0 && m.pos < cs.len() && (is_katakana(cs[m.pos - 1]) || is_katakana(cs[m.pos]))
    };
    crate::missing::find(bbox, text, read, "・").into_iter().filter(|m| m.to == "・" && near(m)).collect()
}

// ───────── パ行・バ行 ─────────

const BA: &str = "バビブベボばびぶべぼ";
const PA: &str = "パピプペポぱぴぷぺぽ";

/// パ行 ↔ バ行の反対の字
pub fn swap_pb(c: char) -> Option<char> {
    let to = |a: &str, b: &str| a.chars().position(|x| x == c).and_then(|i| b.chars().nth(i));
    to(BA, PA).or_else(|| to(PA, BA))
}

/// 行の文字のうち、画像にある字（注記・ルビ・｜・空白を除く）の、行の中の位置
pub(crate) fn plain_at(cs: &[char]) -> Vec<usize> {
    let mk = crate::proof::masked(cs);
    (0..cs.len()).filter(|&i| !mk[i] && cs[i] != '｜' && !cs[i].is_whitespace()).collect()
}

/// 調べる行
#[derive(Debug, Clone, Serialize)]
pub struct Ask {
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 画像にある字だけにした行
    pub text: String,
    /// 読み直す字の位置（text の何文字目か）と、反対の字
    pub at: Vec<(usize, char)>,
}

/// ページの中の、パ行・バ行の字がある行（柱・ノンブルは除く）
pub fn pb_asks(page: &Page) -> Vec<Ask> {
    page.lines
        .iter()
        .filter(|l| !is_skipped_role(&l.role))
        .filter_map(|l| {
            let cs: Vec<char> = l.text.chars().collect();
            let t: Vec<char> = plain_at(&cs).into_iter().map(|i| cs[i]).collect();
            let at: Vec<(usize, char)> = t.iter().enumerate().filter_map(|(i, &c)| Some((i, swap_pb(c)?))).collect();
            (!at.is_empty()).then(|| Ask { bbox: l.bbox, text: t.into_iter().collect(), at })
        })
        .collect()
}

/// ノンブルの枠（自動で見つけた領域か、役割がノンブルの行）
pub fn nombre_box(page: &Page) -> Option<[i32; 4]> {
    page.marks
        .iter()
        .filter(|m| m.role == "ノンブル")
        .map(|m| m.bbox)
        .chain(page.lines.iter().filter(|l| l.role == "ノンブル").map(|l| l.bbox))
        .next()
}

/// 反対の字が正しそうだった所（Ask の text の at 番目）を、残す形にする
pub fn pb_hit(bbox: [i32; 4], text: &str, at: usize) -> Option<PbHit> {
    let cs: Vec<char> = text.chars().collect();
    swap_pb(*cs.get(at)?)?;
    let a = at.saturating_sub(2);
    Some(PbHit { bbox, at, near: cs[a..(at + 3).min(cs.len())].iter().collect(), pos: at - a })
}

/// 残した所が今の本文のどこか：(行, 行の中の字の位置, 反対の字)。もう直っている・前後が変わっているときは None。
/// 前後の字のパ行・バ行の違いは見ない（続けて直したとき、隣の所が外れないように）
pub fn find_pb(page: &Page, h: &PbHit) -> Option<(usize, usize, char)> {
    let near: Vec<char> = h.near.chars().collect();
    let c = *near.get(h.pos)?;
    let same = |a: char, b: char| a == b || swap_pb(a) == Some(b);
    page.lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.bbox == h.bbox && !is_skipped_role(&l.role))
        .find_map(|(line, l)| {
            let cs: Vec<char> = l.text.chars().collect();
            let at = plain_at(&cs);
            (0..(at.len() + 1).saturating_sub(near.len()))
                .filter(|&s| near.iter().enumerate().all(|(k, &n)| same(cs[at[s + k]], n)) && cs[at[s + h.pos]] == c)
                .min_by_key(|&s| (s + h.pos).abs_diff(h.at))
                .and_then(|s| Some((line, at[s + h.pos], swap_pb(c)?)))
        })
}

// ───────── ページの順 ─────────

/// ノンブルの続きが合わない所
#[derive(Debug, PartialEq)]
pub struct Jump {
    /// ページの番号（0から）
    pub index: usize,
    /// 前のノンブルと、このページのノンブル
    pub prev: i64,
    pub now: i64,
    pub reason: String,
}

/// 読んだ数字 s が、ノンブル e とどれだけ合わないか（0〜1）。モデルは数字を繰り返したり（50 → 5050）、
/// 1字足したり落としたり（98 → 198、147 → 47）しやすいので、それは少しだけ合わないとみる
fn misfit(s: &str, e: i64) -> f64 {
    if e <= 0 {
        return 1.0;
    }
    let t = e.to_string();
    if s == t || s == t.repeat(2) {
        0.0
    } else if s.contains(&t) || (s.len() >= 2 && t.len() == s.len() + 1 && t.contains(s)) {
        0.3
    } else {
        1.0
    }
}

/// 並びを変えるときの重さ。1ページだけの読み違いでは変えず、2ページ続けば変える
const SWITCH: f64 = 0.9;

/// ノンブルの並びが合わない所。nombres はページの順に (ページの番号, 読んだ数字)。
/// 「ノンブル − ページの番号」（ずれ）は、ページが順に並んでいれば変わらない。全体で読み違いと変わり目が
/// いちばん少なくなるように、ページごとのずれを決めて、変わり目を見る
pub fn order_jumps(nombres: &[(usize, String)]) -> Vec<Jump> {
    let v: Vec<(i64, &str)> =
        nombres.iter().filter(|(_, s)| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).map(|(i, s)| (*i as i64, s.as_str())).collect();
    let mut offs: Vec<i64> = Vec::new();
    for &(i, s) in &v {
        let (a, b) = s.split_at(s.len() / 2);
        for t in [Some(s), (a == b).then_some(a)].into_iter().flatten().filter(|t| t.len() < 5) {
            offs.extend(t.parse::<i64>().ok().map(|n| n - i));
        }
    }
    offs.sort();
    offs.dedup();
    if offs.is_empty() {
        return vec![];
    }
    let least = |c: &[f64]| (0..c.len()).min_by(|&a, &b| c[a].total_cmp(&c[b])).unwrap_or(0);
    let mut cost = vec![0.0; offs.len()];
    let mut back: Vec<Vec<usize>> = Vec::new();
    for &(i, s) in &v {
        let m = least(&cost);
        let (from, next): (Vec<usize>, Vec<f64>) = (0..offs.len())
            .map(|k| {
                let (f, c) = if back.is_empty() || cost[k] <= cost[m] + SWITCH { (k, cost[k]) } else { (m, cost[m] + SWITCH) };
                (f, c + misfit(s, i + offs[k]))
            })
            .unzip();
        cost = next;
        back.push(from);
    }
    let mut k = least(&cost);
    let mut path = vec![0; v.len()];
    for (n, from) in back.iter().enumerate().rev() {
        path[n] = offs[k];
        k = from[k];
    }
    // ずれが同じページのまとまり。合わない読みは数えない
    struct Seg {
        off: i64,
        first: i64,
        last: i64,
        pages: usize,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (&(i, s), &off) in v.iter().zip(&path) {
        if misfit(s, i + off) >= 1.0 {
            continue;
        }
        match segs.last_mut().filter(|g| g.off == off) {
            Some(g) => (g.last, g.pages) = (i, g.pages + 1),
            None => segs.push(Seg { off, first: i, last: i, pages: 1 }),
        }
    }
    // 1ページだけのまとまりは、ほかのページに欠けている番号のときだけ残す（ほかは読み違い）
    let long: Vec<(i64, i64)> = segs.iter().filter(|g| g.pages >= 2).map(|g| (g.first + g.off, g.last + g.off)).collect();
    let (lo, hi) = (long.iter().map(|r| r.0).min().unwrap_or(0), long.iter().map(|r| r.1).max().unwrap_or(0));
    segs.retain(|g| {
        let n = g.first + g.off;
        g.pages >= 2 || (lo < n && n < hi && !long.iter().any(|r| r.0 <= n && n <= r.1))
    });
    let mut out = Vec::new();
    let mut top = i64::MIN; // これまでのいちばん大きいノンブル
    for k in 0..segs.len() {
        let g = &segs[k];
        if k > 0 && segs[k - 1].off != g.off {
            let p = &segs[k - 1];
            let (a, b) = (p.last + p.off, g.first + g.off);
            let between = g.first - p.last - 1; // 間の、ノンブルのない（読めない）ページ
            let reason = if b <= a {
                Some(format!("ノンブルが{a}のあと{b}に戻っている（ページの順番違い・重なり？　番号の振り直しなら「正しい」に）"))
            } else if g.off < p.off || (top > a && b <= top + 1 + between) {
                // 間にノンブルのないページ（口絵など）がはさまっただけ／順番違いの所から、もとの並びに戻った
                None
            } else {
                // 飛んだ番号が、ほかの所にあるか
                let (from, to) = (a + 1, b - 1);
                let there = segs.iter().find(|s| s.first + s.off <= to && from <= s.last + s.off).map(|s| {
                    let (x, y) = (from.max(s.first + s.off), to.min(s.last + s.off));
                    format!("{}は、この本の{}ページ目にある", range(x, y), range(x - s.off + 1, y - s.off + 1))
                });
                Some(format!("ノンブルが{a}のあと{b}に飛んでいる（{}）", there.unwrap_or("ページの抜け？".into())))
            };
            if let Some(reason) = reason {
                out.push(Jump { index: g.first as usize, prev: a, now: b, reason });
            }
        }
        top = top.max(g.last + g.off);
    }
    out
}

fn range(a: i64, b: i64) -> String {
    if a == b { a.to_string() } else { format!("{a}〜{b}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jumps(v: &[&str]) -> Vec<(usize, i64, i64)> {
        let v: Vec<(usize, String)> = v.iter().enumerate().filter(|(_, s)| !s.is_empty()).map(|(i, s)| (i, s.to_string())).collect();
        order_jumps(&v).into_iter().map(|j| (j.index, j.prev, j.now)).collect()
    }

    #[test]
    fn order() {
        // 正しい並び。数字の繰り返し・1字の読み違い・ノンブルのないページがあってもよい
        assert!(jumps(&["", "", "3", "44", "5", "", "7", "91", "9", "1010", "11", "12"]).is_empty());
        // 2ページ続けて「1」が足された（98・99 → 198・199）
        assert!(jumps(&["95", "96", "97", "198", "199", "100", "101"]).is_empty());
        // 口絵（ノンブルなし）が2枚はさまった
        assert!(jumps(&["5", "6", "7", "", "", "8", "9", "10"]).is_empty());
        // 最後の広告の数字
        assert!(jumps(&["5", "6", "7", "8", "", "604"]).is_empty());
        // 2ページ抜けている
        assert_eq!(jumps(&["5", "6", "7", "10", "11", "12"]), [(3, 7, 10)]);
        // 11・12 が 16 のあとに入っている：飛ぶ所と戻る所の2つ（もとの並びに戻る所は出さない）
        let v = ["9", "10", "13", "14", "15", "16", "11", "12", "17", "18", "19"];
        assert_eq!(jumps(&v), [(2, 10, 13), (6, 16, 11)]);
        let v: Vec<(usize, String)> = v.iter().enumerate().map(|(i, s)| (i, s.to_string())).collect();
        assert!(order_jumps(&v)[0].reason.contains("11〜12は、この本の7〜8ページ目にある"));
        // 13 が 11・12 より前にある（1ページだけ）
        assert_eq!(jumps(&["8", "9", "10", "13", "11", "12", "14", "15", "16"]), [(3, 10, 13), (4, 13, 11)]);
        assert!(jumps(&[]).is_empty() && jumps(&["5"]).is_empty());
    }

    #[test]
    fn pb() {
        let page = |text: &str| -> Page {
            serde_json::from_value(serde_json::json!({
                "image": "x", "size": [600, 1000], "status": "確認済み", "continues": false, "marks": [],
                "lines": [{"box": [1, 2, 3, 4], "ocr": "", "text": text, "conf": 0.9, "role": "本文", "indent": false, "ruby": false}]
            }))
            .unwrap()
        };
        let p = page("　｜郡《バ》［＃注パ］のロポットとパーパー");
        let a = pb_asks(&p);
        assert_eq!((a[0].text.as_str(), a[0].at.clone()), ("郡のロポットとパーパー", vec![(3, 'ボ'), (7, 'バ'), (9, 'バ')]));
        let h = pb_hit(a[0].bbox, &a[0].text, 3).unwrap();
        assert_eq!((h.near.as_str(), h.pos), ("のロポット", 2));
        let cs: Vec<char> = p.lines[0].text.chars().collect();
        assert_eq!(find_pb(&p, &h).map(|(l, i, c)| (l, cs[i], c)), Some((0, 'ポ', 'ボ')));
        // ほかの所を直しても見つかり、直したあとは出ない
        assert_eq!(find_pb(&page("あのロポットと"), &h), Some((0, 3, 'ボ')));
        assert_eq!(find_pb(&page("あのロボットと"), &h), None);
        // 隣のパを直しても外れない。同じ並びが2つあれば近いほう
        let h = pb_hit(a[0].bbox, &a[0].text, 9).unwrap();
        assert_eq!(find_pb(&page("郡のロポットとバーパー"), &h), Some((0, 9, 'バ')));
        let h = pb_hit([1, 2, 3, 4], "パンとパンとパン", 3).unwrap();
        assert_eq!(find_pb(&page("パンとパンとパン"), &h), Some((0, 3, 'バ')));
    }
}
