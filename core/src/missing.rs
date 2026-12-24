//! 抜けた記号の候補（仕様書15章）：画像を読み直した行と今の行を比べ、読み直しにだけある記号（括弧・中黒）を、
//! 今の行のどこに足すかで持つ。行をまるごと入れ替えないので、注記・ルビや手で直した字はそのまま残る。

use crate::convert::Page;
use serde::{Deserialize, Serialize};

/// 括弧（校正の「括弧の対」で足すもの）
pub const BRACKETS: &str = "「」『』（）〝〟";
/// 続けて抜けやすい記号（「？」」のように、括弧と一緒に足してよいもの）
const SYMBOLS: &str = "「」『』（）〝〟・？！";
/// 前後何字ずつで場所を覚えるか
const NEAR: usize = 3;

/// 抜けた記号と、足す場所。行の番号ではなく、枠と前後の字で覚える（ほかの所を直しても外れず、足したあとは合わなくなる）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Miss {
    /// 行の枠
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 行の何文字目の前か（注記・ルビ・空白を除いて数える）
    pub at: usize,
    /// 前後3字ずつと、その中の何文字目の前か
    pub near: String,
    pub pos: usize,
    /// 足す記号
    pub to: String,
}

fn plain(text: &str) -> Vec<char> {
    let cs: Vec<char> = text.chars().collect();
    crate::imgcheck::plain_at(&cs).into_iter().map(|i| cs[i]).collect()
}

/// 〝〟は、読み直した行だけでは向きが決まらないので、同じに見る
fn same(a: char, b: char) -> bool {
    let q = |c: char| if c == '〟' { '〝' } else { c };
    q(a) == q(b)
}

/// 今の行 text と、読み直した行 read（取り込みと同じに整えたもの）を比べ、read にだけある記号を返す。
/// want のどれかを含み、前後の字が両方で合っている所だけ。行どうしが8割合わなければ、別の行を読んだとみて何も返さない
pub fn find(bbox: [i32; 4], text: &str, read: &str, want: &str) -> Vec<Miss> {
    let (a, b) = (plain(text), plain(read));
    let (n, m) = (a.len(), b.len());
    if n == 0 {
        return vec![];
    }
    // 後ろからの、一番長い共通の並び
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if same(a[i], b[j]) { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    if dp[0][0] * 10 < n * 8 {
        return vec![];
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let (mut i0, mut j0) = (0, 0); // 前に合った字の次
    loop {
        let end = i == n || j == m;
        if end || same(a[i], b[j]) {
            let (i1, j1) = if end { (n, m) } else { (i, j) };
            let run = &b[j0..j1];
            if i1 == i0 && !run.is_empty() && run.iter().all(|&c| SYMBOLS.contains(c)) && run.iter().any(|&c| want.contains(c)) {
                let s = i1.saturating_sub(NEAR);
                out.push(Miss { bbox, at: i1, near: a[s..(i1 + NEAR).min(n)].iter().collect(), pos: i1 - s, to: run.iter().collect() });
            }
            if end {
                return out;
            }
            (i, j) = (i + 1, j + 1);
            (i0, j0) = (i, j);
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// 今の本文のどこに足すか：(行, 置き換える範囲 [start, end))。もう直っている・前後が変わっているときは None。
/// 「！　」のあとに閉じ括弧を足すときは、間の空白も消す（範囲に入れる）
pub fn place(page: &Page, h: &Miss) -> Option<(usize, usize, usize)> {
    let near: Vec<char> = h.near.chars().collect();
    let first = h.to.chars().next()?;
    page.lines.iter().enumerate().filter(|(_, l)| l.bbox == h.bbox && !crate::convert::is_skipped_role(&l.role)).find_map(|(line, l)| {
        let cs: Vec<char> = l.text.chars().collect();
        let at = crate::imgcheck::plain_at(&cs);
        let k = (0..(at.len() + 1).saturating_sub(near.len()))
            // 行の頭・終わりの近くで覚えたものは、今も頭・終わりにあるときだけ
            .filter(|&s| (h.pos == NEAR || s == 0) && (near.len() - h.pos == NEAR || s + near.len() == at.len()))
            .filter(|&s| near.iter().enumerate().all(|(k, &c)| cs[at[s + k]] == c))
            .map(|s| s + h.pos)
            .min_by_key(|&k| k.abs_diff(h.at))?;
        if "「『（〝".contains(first) {
            // 開きは次の字のすぐ前（ルビの「｜」があればその前）
            let mut p = at.get(k).copied().unwrap_or(cs.len());
            if p > 0 && cs[p - 1] == '｜' {
                p -= 1;
            }
            return Some((line, p, p));
        }
        // ほかは前の字のすぐ後ろ（ルビがあればその後ろ）
        let mut p = if k == 0 { 0 } else { at[k - 1] + 1 };
        if k > 0 && cs.get(p) == Some(&'《') {
            p = cs[p..].iter().position(|&c| c == '》').map_or(p, |n| p + n + 1);
        }
        let gap = "」』）〟".contains(first) && p > 0 && crate::convert::BANGS.contains(cs[p - 1]) && cs.get(p) == Some(&'　');
        Some((line, p, p + gap as usize))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: [i32; 4] = [1, 2, 3, 400];

    fn page(text: &str) -> Page {
        serde_json::from_value(serde_json::json!({
            "image": "x", "size": [600, 1000], "status": "未確認", "continues": false, "marks": [],
            "lines": [{"box": B, "ocr": text, "text": text, "conf": 0.9, "role": "本文", "indent": false, "ruby": false, "joins": false}]
        }))
        .unwrap()
    }

    /// 読み直しで見つけた記号を、全部足した行
    fn fixed(text: &str, read: &str, want: &str) -> String {
        let p = page(text);
        let mut cs: Vec<char> = text.chars().collect();
        for m in find(B, text, read, want).iter().rev() {
            let (_, s, e) = place(&p, m).unwrap();
            cs.splice(s..e, m.to.chars());
        }
        cs.into_iter().collect()
    }

    #[test]
    fn adds_only_symbols() {
        assert_eq!(fixed("映画の予定があるのにデイヴィッドは言った", "映画の予定があるのに？」デイヴィッドは言った", BRACKETS), "映画の予定があるのに？」デイヴィッドは言った");
        // ！？のあとの空白は、閉じ括弧を足すときに消す
        assert_eq!(fixed("問題かわかる？　わたしは両手を", "問題かわかる？」わたしは両手を", BRACKETS), "問題かわかる？」わたしは両手を");
        // 行の頭・終わり
        assert_eq!(fixed("そうですか、と彼は言う", "「そうですか、と彼は言う」", BRACKETS), "「そうですか、と彼は言う」");
        // 注記・ルビ・手で直した字はそのまま。ルビの後ろ・｜の前に入れる
        assert_eq!(fixed("これが｜受動《パッション》と［＃傍点］彼［＃傍点終わり］は言う", "これが「受動」と披は言う", BRACKETS), "これが「｜受動《パッション》」と［＃傍点］彼［＃傍点終わり］は言う");
        // ほかの字の違い・求めていない記号・別の行は足さない
        assert_eq!(fixed("そのとき彼は言った", "そのとき・彼が言った", BRACKETS), "そのとき彼は言った");
        assert!(find(B, "まるで違う文の行", "「ほかの所を読んだ」", BRACKETS).is_empty());
        assert!(find(B, "", "「", BRACKETS).is_empty());
    }

    #[test]
    fn gone_after_fix() {
        let m = find(B, "そうだと彼は言った", "そうだ」と彼は言った", BRACKETS).remove(0);
        assert_eq!(place(&page("そうだと彼は言った"), &m), Some((0, 3, 3)));
        assert_eq!(place(&page("ええ、そうだと彼は言った"), &m), Some((0, 6, 6)));
        assert_eq!(place(&page("そうだ」と彼は言った"), &m), None);
    }
}
