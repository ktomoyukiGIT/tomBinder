//! 読み直しの違い（仕様書15章）：画像を読み直した行と今の行を比べ、違う所を校正の候補にする。
//!
//! 同じ画像でも、切り抜き方を変えて読むと、違う所を間違えることが多い。2つの読みが違う行には、どちらかに間違いがある。
//! 行をまるごと入れ替えず、違う所だけを置き換えるので、注記・ルビや手で直した字はそのまま残る。
//!
//! 読んだときの行 text と読み直した行 read を覚えておき、一覧に出すたびに今の行と合わせる（places）。
//! 読んだあとで直した所は出さない（ほかの所は、行が変わっても出し続ける）

use serde::{Deserialize, Serialize};

/// 読み直して違った行。行の番号ではなく、枠で覚える
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Differ {
    /// 行の枠
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 読んだときの行（注記・ルビ・空白を除く）
    pub text: String,
    /// 読み直した行（取り込みと同じに整えたもの。注記・ルビを除く）
    pub read: String,
}

/// 今の行の中の、違う所
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// 今の行の、置き換える範囲 [start, end)（字を足すだけなら start == end）
    pub start: usize,
    pub end: usize,
    pub to: String,
    /// 範囲の中に注記・ルビがある（置き換えると消えるので、手で直す）
    pub noted: bool,
    /// 画像の中の見当：行の全体を1としたときの、違う所の始まりと終わり・1字の長さ
    pub from: f64,
    pub until: f64,
    pub unit: f64,
}

/// 違う所がこれより多いか、合う字がこの割合（10分の）に足りない行は、1か所にまとめて出す
const MANY: usize = 3;
const FEW: usize = 7;

/// 比べる単位。続くダーシは1つにまとめる
#[derive(Clone, Copy)]
struct Unit {
    /// 書き方の差をならした字
    c: char,
    /// 字の位置 [start, end)
    start: usize,
    end: usize,
}

/// 書き方だけの差（全角と半角・ダーシの字・引用符の向き・山括弧の字）は同じとみる
fn flat(c: char) -> char {
    let c = if matches!(c, '！'..='～') { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c };
    match c {
        '―' | '—' | '─' | '–' | '‐' | '-' => '―',
        '〝' | '〟' | '“' | '”' | '"' => '"',
        '‘' | '’' => '\'',
        '〈' => '<',
        '〉' => '>',
        '･' | '·' => '・',
        '⋯' => '…',
        _ => c,
    }
}

/// 画像にある字だけを、比べる単位にする
fn units(cs: &[char]) -> Vec<Unit> {
    let mut v: Vec<Unit> = Vec::new();
    for i in crate::imgcheck::plain_at(cs) {
        let c = flat(cs[i]);
        match v.last_mut().filter(|u| c == '―' && u.c == c && u.end == i) {
            Some(u) => u.end = i + 1,
            None => v.push(Unit { c, start: i, end: i + 1 }),
        }
    }
    v
}

/// 一番長い共通の並び：(a の番号, b の番号)
fn common(a: &[Unit], b: &[Unit]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i].c == b[j].c { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i].c == b[j].c {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// 違う所：(a の範囲, b の範囲)
type Hunk = (std::ops::Range<usize>, std::ops::Range<usize>);

/// 違う所。間に合う字が join 個までの所は、つなげて1か所にする
fn gaps(a: &[Unit], b: &[Unit], same: &[(usize, usize)], join: usize) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for &(x, y) in same.iter().chain([&(a.len(), b.len())]) {
        if x > i || y > j {
            match out.last_mut().filter(|h| i - h.0.end <= join) {
                Some(h) => (h.0.end, h.1.end) = (x, y),
                None => out.push((i..x, j..y)),
            }
        }
        (i, j) = (x + 1, y + 1);
    }
    out
}

/// 一覧に出す単位にまとめた、違う所
fn hunks(a: &[Unit], b: &[Unit]) -> Vec<Hunk> {
    let same = common(a, b);
    let mut out = gaps(a, b, &same, 1);
    if out.len() > MANY || same.len() * 10 < a.len() * FEW {
        let (f, l) = (&out[0], &out[out.len() - 1]);
        out = vec![(f.0.start..l.0.end, f.1.start..l.1.end)];
    }
    // つなげた範囲の端に、同じ字が残っていれば外す
    for (f, t) in &mut out {
        while f.start < f.end && t.start < t.end && a[f.end - 1].c == b[t.end - 1].c {
            (f.end, t.end) = (f.end - 1, t.end - 1);
        }
        while f.start < f.end && t.start < t.end && a[f.start].c == b[t.start].c {
            (f.start, t.start) = (f.start + 1, t.start + 1);
        }
    }
    out
}

/// 注記・ルビ・空白を除いた行（画像にある字だけ）
pub fn plain_text(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    crate::imgcheck::plain_at(&cs).into_iter().map(|i| cs[i]).collect()
}

/// 今の行 text と、読み直した行 read（取り込みと同じに整えたもの）を比べる。違う所がなければ None。
/// keep は、短い切り抜きで見ると今の字が正しかった所（plain_text の何文字目か）。読み直しのほうの読み違いとみて、出さない
pub fn compare(bbox: [i32; 4], text: &str, read: &str, keep: &[usize]) -> Option<Differ> {
    // 読み直した行は、「！？」のあとの空白を残す
    let cs: Vec<char> = read.chars().collect();
    let mk = crate::proof::masked(&cs);
    let read: String = cs.iter().zip(mk).filter(|&(&c, m)| !m && c != '｜').map(|(c, _)| *c).collect();
    let text = plain_text(text);
    let (a, mut b): (Vec<char>, Vec<char>) = (text.chars().collect(), read.trim().chars().collect());
    let (ua, ub) = (units(&a), units(&b));
    for (f, t) in gaps(&ua, &ub, &common(&ua, &ub), 0).into_iter().filter(|(f, t)| f.len() == t.len()) {
        for (x, y) in f.zip(t).filter(|&(x, _)| keep.contains(&ua[x].start)) {
            b[ub[y].start] = a[ua[x].start];
        }
    }
    (!b.is_empty() && !hunks(&ua, &units(&b)).is_empty()).then(|| Differ { bbox, text, read: b.into_iter().collect() })
}

/// 違う所が、今の行 now のどこか。読んだあとで直した所（まわりの字が変わった所）は除く
pub fn places(d: &Differ, now: &str) -> Vec<Place> {
    let (a, b, cs): (Vec<char>, Vec<char>, Vec<char>) = (d.text.chars().collect(), d.read.chars().collect(), now.chars().collect());
    let (ua, ub, un) = (units(&a), units(&b), units(&cs));
    // 読んだときの字が、今の行の何番目か
    let mut at = vec![None; ua.len()];
    for (i, k) in common(&ua, &un) {
        at[i] = Some(k);
    }
    let mk = crate::proof::masked(&cs);
    hunks(&ua, &ub)
        .into_iter()
        .filter_map(|(f, t)| {
            // 前後の1字ずつと範囲の字が、今も続いて並んでいるか。行の頭・終わりは、今も頭・終わりか
            let (s, e) = (f.start.saturating_sub(1), (f.end + 1).min(ua.len()));
            let first = if s < e { at[s]? } else { 0 };
            if !(s..e).all(|i| at[i] == Some(first + i - s)) || (f.start == 0 && first != 0) || (f.end == ua.len() && first + e - s != un.len()) {
                return None;
            }
            let k = first + f.start - s; // 今の行の、範囲の始まり（単位の番号）
            let last = k + f.len();
            let mut to: String = if t.is_empty() { String::new() } else { b[ub[t.start].start..ub[t.end - 1].end].iter().collect() };
            // 足す字の終わりが「！？」なら、読み直した行のあとの空白も入れる
            if t.end < ub.len() && to.ends_with(|c| crate::convert::BANGS.contains(c)) && b[ub[t.end - 1].end] == '　' {
                to.push('　');
            }
            let (start, mut end) = if f.is_empty() {
                insert_at(&cs, &un, k, to.chars().next()?)
            } else {
                (un[k].start, un[last - 1].end)
            };
            // 「！？」のあとの空白は、入れるものと合わせて1つにする。閉じ括弧の前なら消す
            if end > 0 && cs.get(end) == Some(&'　') {
                let bang = crate::convert::BANGS.contains(cs[end - 1]);
                if to.ends_with('　') || (bang && !to.ends_with(|c| crate::convert::BANGS.contains(c)) && !to.is_empty()) {
                    end += 1;
                }
            }
            // 画像の中の見当は、字の抜けの少ない（長い）ほうの読みで見る
            let (r, n) = if ub.len() >= ua.len() { (&t, &ub) } else { (&f, &ua) };
            let len = n.last().map_or(1, |u| u.end).max(1) as f64;
            let pos = |i: usize| n.get(i).map_or(len, |u| u.start as f64) / len;
            let until = if r.is_empty() { pos(r.start) } else { n[r.end - 1].end as f64 / len };
            let noted = (start..end).any(|i| mk[i] || cs[i] == '｜');
            Some(Place { start, end, to, noted, from: pos(r.start), until, unit: 1.0 / len })
        })
        .collect()
}

/// 今の行の k 番目の字の前に足すときの範囲。開き括弧は次の字のすぐ前（ルビの「｜」があればその前）、
/// ほかは前の字のすぐ後ろ（ルビがあればその後ろ）
fn insert_at(cs: &[char], un: &[Unit], k: usize, first: char) -> (usize, usize) {
    let p = if "「『（〝".contains(first) || k == 0 {
        let p = un.get(k).map_or(cs.len(), |u| u.start);
        if p > 0 && cs[p - 1] == '｜' { p - 1 } else { p }
    } else {
        let p = un[k - 1].end;
        if cs.get(p) == Some(&'《') { cs[p..].iter().position(|&c| c == '》').map_or(p, |n| p + n + 1) } else { p }
    };
    (p, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: [i32; 4] = [1, 2, 3, 400];

    /// 今の行 now で、違う所を全部置き換えた行
    fn fixed(text: &str, read: &str, now: &str) -> String {
        let mut cs: Vec<char> = now.chars().collect();
        for p in compare(B, text, read, &[]).iter().flat_map(|d| places(d, now)).collect::<Vec<_>>().iter().rev() {
            if !p.noted {
                cs.splice(p.start..p.end, p.to.chars());
            }
        }
        cs.into_iter().collect()
    }

    fn both(text: &str, read: &str) -> String {
        fixed(text, read, text)
    }

    #[test]
    fn only_differences() {
        // 読み違い・濁点・抜けた文・記号・余分な字
        assert_eq!(both("去情を変えてバックした", "表情を変えてパックした"), "表情を変えてパックした");
        assert_eq!(both("た。それとも手紙の", "た。灯台の日誌か、それとも手紙の"), "た。灯台の日誌か、それとも手紙の");
        assert_eq!(both("いい天気ですねあしたは", "いい天気ですね……あしたは"), "いい天気ですね……あしたは");
        assert_eq!(both("平平らな所", "平らな所"), "平らな所");
        // 足す文の中に、あとの字と同じ字があっても、足すだけの1か所になる
        let t = "待った。やはり船は来なかった";
        let v = places(&compare(B, t, "待った。昼まで窓のそばにすわっていたが、やはり船は来なかった", &[]).unwrap(), t);
        assert_eq!(v.iter().map(|p| (p.start, p.end, p.to.as_str())).collect::<Vec<_>>(), [(4, 4, "昼まで窓のそばにすわっていたが、")]);
        // 書き方だけの差は出さない
        for (a, b) in [("だ――と", "だ―と"), ("＜星＞の１２", "〈星〉の12"), ("〝星〟", "〟星〝"), ("え？　そう", "え？そう")] {
            assert_eq!(compare(B, a, b, &[]), None, "{a}");
        }
        assert_eq!(compare(B, "読めない行", "", &[]), None);
        assert_eq!(both("", "読めた行"), "読めた行");
    }

    #[test]
    fn keeps_notes_and_ruby() {
        let t = "これが｜灯台《ライトハウス》と［＃傍点］父［＃傍点終わり］は言う";
        assert_eq!(both(t, "これが「灯台」と父は言った"), "これが「｜灯台《ライトハウス》」と［＃傍点］父［＃傍点終わり］は言った");
        // 注記・ルビをまたぐ所は、置き換えずに知らせるだけ
        let d = compare(B, "いつも潔《いさぎよ》く引く", "いつも深く引く", &[]).unwrap();
        assert_eq!(places(&d, "いつも潔《いさぎよ》く引く").iter().map(|p| (p.start, p.end, p.noted)).collect::<Vec<_>>(), [(3, 4, false)]);
        let t = "いつも潔《いさぎよ》く引く";
        let d = compare(B, t, "いつも深い引く", &[]).unwrap();
        assert!(places(&d, t)[0].noted);
    }

    #[test]
    fn spaces_after_bangs() {
        assert_eq!(both("なぜだそうか", "なぜだ？　そうか"), "なぜだ？　そうか");
        assert_eq!(both("なぜ？　と彼は", "なぜ？」と彼は"), "なぜ？」と彼は");
    }

    /// 短い切り抜きで今の字が正しかった所は出さない。ほかの違いは出る
    #[test]
    fn keeps_sure_letters() {
        let (t, r) = ("パイプの｜煙《けむり》と未米の人たち", "バイブの煙と未来の人たち");
        assert_eq!(fixed(t, r, t), "バイブの｜煙《けむり》と未来の人たち");
        let d = compare(B, t, r, &[0, 2]).unwrap();
        assert_eq!(places(&d, t).iter().map(|p| p.to.as_str()).collect::<Vec<_>>(), ["来"]);
        assert_eq!(compare(B, t, r, &[0, 2, 7]), None);
    }

    #[test]
    fn follows_edits() {
        let (t, r) = ("去情を変えたのは未米の人だった", "表情を変えたのは未来の人だった。");
        // ほかの所を直しても、残りは出る。直した所は出ない（読み直しと違う字に直しても）
        assert_eq!(fixed(t, r, "表情を変えたのは未米の人だった"), r);
        assert_eq!(fixed(t, r, "苦情を、変えたのは未米の人だった"), "苦情を、変えたのは未来の人だった。");
        assert_eq!(fixed(t, r, "去情を変えたのは未開の人だった！"), "表情を変えたのは未開の人だった！");
        assert!(places(&compare(B, t, r, &[]).unwrap(), r).is_empty());
    }

    #[test]
    fn many_differences_are_one() {
        let d = compare(B, "その晩、グリーソ・ハーハ・ハーハ・ハーバーへ", "その晩、灯台の見える丘をこえて、グリーン・ハーバーへ", &[]).unwrap();
        assert_eq!(places(&d, &d.text).len(), 1);
        let d = compare(B, "一あい二うえ三おか四きく五", "壱あい弐うえ参おか肆きく伍", &[]).unwrap();
        let v = places(&d, &d.text);
        assert_eq!((v.len(), v[0].to.as_str()), (1, "壱あい弐うえ参おか肆きく伍"));
    }

    #[test]
    fn where_in_image() {
        let d = compare(B, "あいうおか", "あいうええおか", &[]).unwrap();
        let p = &places(&d, "あいうおか")[0];
        assert_eq!((p.start, p.end, p.to.as_str()), (3, 3, "ええ"));
        assert!((p.from - 3.0 / 7.0).abs() < 1e-9 && (p.until - 5.0 / 7.0).abs() < 1e-9);
    }
}
