//! 校正（仕様書15章）：本全体から怪しい所を一覧にする。画像と見比べて、候補で直すか「これは正しい」とする。
//!
//! 見るもの（第1段階）：
//! - rule：取り込みの規則（convert.rs の fix_width・fix_alpha・fix_marks）を当てると変わる所。
//!   未確認のページは開いたときにもう直っているので、ふつうは確認済みのページ（規則ができる前に確かめたもの）で出る
//! - dash：ダーシ「―」の字数が奇数（3字以上。1字は取り込みの規則で「――」になる）と、
//!   行をまたいで割れた二倍ダーシ（「――」⏎「――」。印刷は1字ずつ。convert::split_dashes）
//! - punct：句読点の重なり（。。、、、。。、）
//! - space：日本語の間に残った空白
//! - bar：「｜」のあとにルビ（《》）がない
//! - range：範囲の注記（［＃ここから…］［＃ここで…終わり］）の閉じ忘れ・種類の食い違い（本の頭から順に見る）
//! - broken：読み取りが崩れているかもしれないページ（1〜2字だけの行が多い）
//! - bracket：括弧（「」『』（）〝〟）の対。行・ページをまたぐので、binder の段落で見る。
//!   段落をまたぐ会話（「…⏎「…」）は正しいものとして除く。次の段落で閉じているものは、段落の切れ目の間違いとして「つなぐ」を候補にする
//! - similar：よく似た字の読み違い。漢字のそばに1字だけあるカタカナ（第ー章・人ロ・協カ）、カタカナの間の漢字（コ一ヒ一・エ八ン）、
//!   カタカナの間のひらがなの「へべぺ」（ピットへッド）
//! - width：全角半角の不ぞろい。日本語の行の英数字の語で、本の中に全角と半角の両方があるもの（少ないほうを出す）と、
//!   1つの語の中で混ざっているもの（ＯＦF、１２3）。同じ語は group でまとめる。「この本ではどちらでもよい」は project.json の proof_ok
//!
//! - ruby：ルビの小さいかなの読み違い（しゆよう・シヤフト）。音の並びから、小さいかなに直した形を候補に出す
//! - number：番号だけの章の見出しが、前後の番号の並びに合わない（1・22・3）
//! - order：ノンブルの並びが合わないページ（順番違い・抜け）。知らせるだけ
//! - dot：「・」の抜け（メイロブソン → メイ・ロブソン）
//! - indent：字下げのまとまり（本文より下がった行の続き）に、字下げの注記がない。直すと注記を入れ、「段落の頭」とつながりも付け直す（indents.rs）
//! - pb：パ行・バ行の読み違い（ロポット）
//! - differ：画像を読み直すと違う所（differ.rs）。order・dot・pb・differ は、Mac で画像を調べた結果（imgcheck.rs）から出す
//!
//! 注記（［＃…］）とルビ（《…》）の中は見ない（ruby だけはルビの中を見る）。柱・ノンブル・無視の行と、画像のページは見ない。
//! 「これは正しい」とした箇所は、ページの proof_ok に印（Issue の key）を残して、次から出さない。

use crate::convert::{fix_line, is_skipped_role, Page};
use crate::indents::Row;
use crate::library::{read_page_full, read_page_text, write_page};
use crate::project::Book;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 前後の文に出す字数
const CONTEXT: usize = 12;
/// 「これは正しい」の印に入れる前後の字数（ほかの所を直しても外れないよう、位置ではなく前後の文字で覚える）
const KEY_CONTEXT: usize = 3;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Options {
    /// 未確認のページだけ
    #[serde(default)]
    pub todo_only: bool,
    /// 「これは正しい」とした箇所も出す（印を外せるように）
    #[serde(default)]
    pub with_ok: bool,
}

/// 怪しい所
#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    /// 種類（先頭の「見るもの」の名前）
    pub kind: String,
    /// なぜ怪しいか（画面に出す）
    pub reason: String,
    /// ページ一覧での番号（0から）
    pub index: usize,
    pub id: String,
    /// 行の番号（0から）
    pub line: usize,
    /// 文字の位置 [start, end)
    pub start: usize,
    pub end: usize,
    /// 行の text（直すとき、変わっていないかを確かめる）
    pub text: String,
    pub before: String,
    pub matched: String,
    pub after: String,
    /// 直し方の候補（matched と置き換える文字列）。空なら、対照編集で手で直す
    pub fixes: Vec<String>,
    /// 直し方が「この行を次の行につなぐ」（段落の切れ目の間違い。fixes は空）
    pub join: bool,
    /// 行をまたいで割れた二倍ダーシ。直すと、次の行の頭の「――」も一緒に「―」にする
    pub split: bool,
    /// 同じ語のまとまり（全角半角の不ぞろいの「width|SF」など。ほかの種類は空）。まとめて選ぶ・この本ではどちらでもよい、に使う
    pub group: String,
    /// group を「この本ではどちらでもよい」にした（project.json の proof_ok。with_ok のときだけ出る）
    pub group_ok: bool,
    /// 「これは正しい」の印（ページの proof_ok に入れる）
    pub key: String,
    /// 「これは正しい」とした箇所（with_ok のときだけ出る）
    pub ok: bool,
    pub status: String,
    /// 画像（切り抜きの表示用）
    pub image: String,
    pub size: [i32; 2],
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 行の字数（切り抜く位置の見当）
    pub chars: usize,
    /// その行に「読み直す」の印があるか（Android で付けて、Mac の「印の行を読み直す」で読む）
    pub flag: bool,
    /// 相手のない括弧で、抜けた相手がありそうな行（ページの id, 行）。「読み直す」で読む
    pub reads: Vec<(String, usize)>,
    /// 読み直して見つけた、抜けた括弧を足す所（reads のどれかの行。fixes に足す記号）
    pub places: Vec<Issue>,
    /// 字下げのまとまりの行（直すとき、まとめて直す）
    pub rows: Vec<Row>,
    /// 切り抜きに見せる範囲（ないときは、行の枠と字の位置から決める）
    pub area: Option<[i32; 4]>,
}

/// 1行の中で見つけたもの
struct Found {
    kind: &'static str,
    reason: String,
    start: usize,
    end: usize,
    fixes: Vec<String>,
}

fn found(kind: &'static str, reason: &str, start: usize, end: usize, fixes: Vec<String>) -> Found {
    Found { kind, reason: reason.into(), start, end, fixes }
}

/// 注記（［＃…］）とルビ（《…》）の中の字（括弧も含む）に true
pub(crate) fn masked(cs: &[char]) -> Vec<bool> {
    let mut m = vec![false; cs.len()];
    let mut i = 0;
    while i < cs.len() {
        let close = if cs[i] == '［' && cs.get(i + 1) == Some(&'＃') {
            Some('］')
        } else if cs[i] == '《' {
            Some('》')
        } else {
            None
        };
        if let Some(c) = close {
            let j = (i + 1..cs.len()).find(|&k| cs[k] == c).unwrap_or(cs.len() - 1);
            m[i..=j].iter_mut().for_each(|x| *x = true);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    m
}

fn is_kana_kanji(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | 'ー' | '々' | '〆') || crate::ruby::is_kanji(c)
}

/// a を b にする最小の置き換え（字の単位）。[(a の開始, a の終わり, 置き換える文字列)]
fn diff(a: &[char], b: &[char]) -> Vec<(usize, usize, String)> {
    let (n, m) = (a.len(), b.len());
    // 共通の部分列の長さ（後ろから）
    let mut dp = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut cur: Option<(usize, usize, String)> = None;
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            if let Some(h) = cur.take() {
                out.push(h);
            }
            i += 1;
            j += 1;
            continue;
        }
        let h = cur.get_or_insert((i, i, String::new()));
        if j < m && (i == n || dp[i][j + 1] >= dp[i + 1][j]) {
            h.2.push(b[j]);
            j += 1;
        } else {
            i += 1;
            h.1 = i;
        }
    }
    if let Some(h) = cur {
        out.push(h);
    }
    out
}

/// 取り込みの規則の、直す所の理由
fn rule_reason(from: &str, to: &str) -> &'static str {
    let has = |s: &str, f: &dyn Fn(char) -> bool| s.chars().any(f);
    if has(to, &|c| c == '―') {
        "ダッシュは「―」に。1字だけなら「――」（OCRは「――」を1字に読む）"
    } else if has(to, &|c| c == '…') {
        "三点リーダーは「……」に"
    } else if has(to, &|c| c == '　') && has(from, &|c| "！？!?".contains(c)) {
        "！？のあとに文が続くときは全角の空白"
    } else if has(to, &|c| c == '（' || c == '）') {
        "日本語の中の半角の括弧は全角に"
    } else if has(to, &|c| matches!(c, 'Ａ'..='Ｚ')) {
        "日本語の中の、大文字だけの英字の語は全角に"
    } else if has(to, &|c| "！？".contains(c)) {
        "半角の！？は全角に"
    } else {
        "日本語の中の半角の数字・記号は全角に"
    }
}

fn is_kata(c: char) -> bool {
    matches!(c, '\u{30a1}'..='\u{30fa}' | 'ー')
}

/// 漢字と読み違えやすいカタカナ → その漢字
const KATA_KANJI: [(char, char); 8] =
    [('ー', '一'), ('ロ', '口'), ('カ', '力'), ('エ', '工'), ('ニ', '二'), ('ト', '卜'), ('タ', '夕'), ('ハ', '八')];

/// 漢字に付く「カ」で正しいもの（数カ月・何カ国・三カ所・一カ年・二カ条）
const KA_COUNTERS: &str = "月国所年条";

/// 「一」のあとに続いて、数える語になるカタカナ（ポップコーン一カップ）
const KATA_COUNTERS: [&str; 12] = ["カップ", "ページ", "ダース", "セット", "グラム", "キロ", "メートル", "トン", "パック", "ケース", "ドル", "ポンド"];

/// よく似た字の読み違い（1行の中）
fn similar(cs: &[char], mk: &[bool], out: &mut Vec<Found>) {
    let n = cs.len();
    let at = |i: isize| -> Option<char> { (i >= 0 && (i as usize) < n && !mk[i as usize]).then(|| cs[i as usize]) };
    for i in 0..n {
        if mk[i] {
            continue;
        }
        let c = cs[i];
        let (p, x) = (at(i as isize - 1), at(i as isize + 1));
        let kanji = |o: Option<char>| o.map_or(false, crate::ruby::is_kanji);
        let kata = |o: Option<char>| o.map_or(false, is_kata);
        // 漢字のすぐ後ろに1字だけあるカタカナ（後ろにカタカナが続かない）：第ー章・人ロ・協カ。
        // 行の終わりは見ない（「核融合エ⏎ネルギー」のように、次の行に語が続くことが多い）
        if let Some(&(_, k)) = KATA_KANJI.iter().find(|p| p.0 == c) {
            let counter = c == 'カ' && x.map_or(false, |x| KA_COUNTERS.contains(x));
            if kanji(p) && i + 1 < n && !kata(x) && !counter {
                out.push(found("similar", &format!("漢字のそばにカタカナの「{c}」が1字だけ（漢字の「{k}」？）"), i, i + 1, vec![k.to_string()]));
                continue;
            }
        }
        // カタカナの間の漢字：コ一ヒ一・エ八ン。「一」は語の終わり（コーヒ一。）も。行の終わりは見ない。
        // 「一」のあとに数える語が続くもの（一カップ）は正しい
        if let Some(&(k, _)) = KATA_KANJI.iter().find(|p| p.1 == c) {
            let after_kata = p.map_or(false, |p| is_kata(p) && p != 'ー');
            // 語の終わり：あとが漢字・カタカナ・英数字でなく、数え方のひらがな（一つ・一ぱい）でもない
            let end = i + 1 < n
                && x.map_or(false, |x| !crate::ruby::is_kanji(x) && !is_kata(x) && !x.is_ascii_alphanumeric() && !"つぱぴぷぺぽ".contains(x));
            let rest: String = cs[i + 1..].iter().take(4).collect();
            let counted = c == '一' && KATA_COUNTERS.iter().any(|w| rest.starts_with(w));
            if after_kata && !counted && (kata(x) || (c == '一' && end)) {
                out.push(found("similar", &format!("カタカナの間に漢字の「{c}」（カタカナの「{k}」？）"), i, i + 1, vec![k.to_string()]));
                continue;
            }
        }
        // カタカナの間のひらがな：ピットへッド
        if let Some(k) = match c {
            'へ' => Some('ヘ'),
            'べ' => Some('ベ'),
            'ぺ' => Some('ペ'),
            _ => None,
        } {
            if p.map_or(false, |p| is_kata(p) && p != 'ー') && kata(x) {
                out.push(found("similar", &format!("カタカナの間にひらがなの「{c}」（カタカナの「{k}」？）"), i, i + 1, vec![k.to_string()]));
            }
        }
    }
}

/// 1行の中で怪しい所を探す（範囲の注記と崩れたページは、本・ページの単位で別に見る）
fn check_line(text: &str) -> Vec<Found> {
    let cs: Vec<char> = text.chars().collect();
    let mk = masked(&cs);
    let n = cs.len();
    let mut out = Vec::new();

    // 取り込みの規則（fill_width と同じ fix_line）で変わる所。注記・ルビにかかる所は除く
    let fixed: Vec<char> = fix_line(text).chars().collect();
    if fixed != cs {
        for (mut s, e, mut to) in diff(&cs, &fixed) {
            if s == e {
                // 字を足すだけのとき（！のあとの空白など）は、前の字と一緒に出す
                if s == 0 {
                    continue;
                }
                s -= 1;
                to.insert(0, cs[s]);
            }
            if mk[s..e].iter().any(|&x| x) {
                continue;
            }
            let from: String = cs[s..e].iter().collect();
            out.push(found("rule", rule_reason(&from, &to), s, e, vec![to]));
        }
    }

    similar(&cs, &mk, &mut out);
    ruby_small(&cs, &mut out);

    let mut i = 0;
    while i < n {
        let c = cs[i];
        if mk[i] {
            i += 1;
            continue;
        }
        let run = |f: &dyn Fn(char) -> bool| (i..n).find(|&k| mk[k] || !f(cs[k])).unwrap_or(n);
        match c {
            '―' => {
                let j = run(&|x| x == '―');
                let len = j - i;
                if len >= 3 && len % 2 == 1 {
                    let d = |k: usize| "―".repeat(k);
                    out.push(found("dash", "ダーシの字数が奇数（ふつうは２字・４字）", i, j, vec![d(len - 1), d(len + 1)]));
                }
                i = j;
            }
            '。' | '、' => {
                let j = run(&|x| x == '。' || x == '、');
                if j - i >= 2 {
                    let mut fixes: Vec<String> = Vec::new();
                    for &x in &cs[i..j] {
                        if !fixes.contains(&x.to_string()) {
                            fixes.push(x.to_string());
                        }
                    }
                    out.push(found("punct", "句読点が重なっている", i, j, fixes));
                }
                i = j;
            }
            ' ' => {
                let j = run(&|x| x == ' ');
                let near = |k: Option<&char>| k.map_or(false, |&x| !x.is_ascii() && !x.is_whitespace());
                if i > 0 && near(cs.get(i - 1)) && near(cs.get(j)) {
                    out.push(found("space", "日本語の間に半角の空白", i, j, vec![String::new()]));
                }
                i = j;
            }
            '　' if i > 0 => {
                // 文の途中の全角の空白（かな・漢字の間だけ。！？のあとや行の頭は正しい）
                let j = run(&|x| x == '　');
                if j < n && !mk[j] && is_kana_kanji(cs[i - 1]) && is_kana_kanji(cs[j]) {
                    out.push(found("space", "文の途中に全角の空白", i, j, vec![String::new()]));
                }
                i = j;
            }
            '｜' => {
                // ｜親文字《読み》の形になっているか（親文字は1〜20字）
                let ok = (i + 2..=(i + 21).min(n.saturating_sub(1))).find(|&k| cs[k] == '《').map_or(false, |k| {
                    !cs[i + 1..k].iter().any(|&x| "｜《》［］".contains(x))
                });
                if !ok {
                    out.push(found("bar", "「｜」のあとにルビ（《》）がない", i, i + 1, vec![String::new()]));
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

// ───────── ルビの小さいかな ─────────
// OCR は、ルビの小さいかな（ゃゅょっァィゥェォ）を並の大きさに読みやすい。日本語の読みでほぼ出てこない
// 並び（い段のあとの「や」「ゆ」「よ」など）を小さいかなに直した形を候補にする。
// 正しいもの（自由《じゆう》など）もあるので、自動では直さない

/// 小さいかなに直した読み（変わらなければ None）
fn small_kana(s: &str) -> Option<String> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = cs.clone();
    for i in 1..cs.len() {
        let (p, c, x) = (cs[i - 1], cs[i], cs.get(i + 1).copied());
        let small = match c {
            'や' | 'ゆ' | 'よ' if "きぎしじちぢにひびぴみり".contains(p) => c as u32 - 1,
            'ヤ' | 'ユ' | 'ヨ' if "キギシジチヂニヒビピミリ".contains(p) => c as u32 - 1,
            'ユ' if "テデ".contains(p) => c as u32 - 1,
            // 促音：あとがカ・サ・タ・ハ・パ行の字のとき（「ツツ」は前の1字だけ）
            'ツ' if out[i - 1] != 'ッ' && is_kata(p) && x.map_or(false, |x| "カキクケコサシスセソタチツテトハヒフヘホパピプペポグドバビブベボ".contains(x)) => {
                c as u32 - 1
            }
            // デイズ・デイリー・テイクなど、「イ」が並の大きさの語は除く
            'イ' if "テデ".contains(p) && x.map_or(false, |x| !"ズリクル・".contains(x)) => c as u32 - 1,
            'ア' | 'イ' | 'エ' | 'オ' if "フヴ".contains(p) => c as u32 - 1,
            'エ' if "シジチ".contains(p) => c as u32 - 1,
            _ => continue,
        };
        out[i] = char::from_u32(small).unwrap_or(c);
    }
    (out != cs).then(|| out.into_iter().collect())
}

/// 1行の中のルビの読みを見る
fn ruby_small(cs: &[char], out: &mut Vec<Found>) {
    let mut i = 0;
    while let Some(a) = (i..cs.len()).find(|&k| cs[k] == '《').map(|k| k + 1) {
        let Some(b) = (a..cs.len()).find(|&k| cs[k] == '》') else { break };
        i = b + 1;
        let t: String = cs[a..b].iter().collect();
        let Some(to) = small_kana(&t) else { continue };
        // 送りがなに続く「潔《いさぎよ》く」「速《すみや》か」：変わるのが最後の1字だけなら正しいとみる
        let head = |s: &str| { let n = s.chars().count(); s.chars().take(n - 1).collect::<String>() };
        if head(&t) == head(&to) && cs.get(b + 1).map_or(false, |&c| matches!(c, '\u{3041}'..='\u{3096}')) {
            continue;
        }
        out.push(found("ruby", "ルビの小さいかなが、並の大きさに読まれている？", a, b, vec![to]));
    }
}

// ───────── 章番号の並び ─────────

/// 番号だけの見出し
struct Num {
    page: usize,
    line: usize,
    start: usize,
    end: usize,
    /// 読めた番号（「〇〇」「イ十」「07」などは None）
    val: Option<i64>,
}

/// 行が番号だけなら、その位置と値。注記は除いて見る。「1.」「1/」も番号
fn number_of(text: &str) -> Option<(usize, usize, Option<i64>)> {
    let cs: Vec<char> = text.chars().collect();
    let mk = masked(&cs);
    let ks: Vec<usize> = (0..cs.len()).filter(|&k| !mk[k] && !cs[k].is_whitespace()).collect();
    let n = ks.iter().rposition(|&k| !"./．／".contains(cs[k]))? + 1;
    let ks = &ks[..n];
    let (a, b) = (ks[0], ks[n - 1] + 1);
    if n > 3 || b - a != n {
        return None;
    }
    let t: String = cs[a..b].iter().map(|&c| half(c)).collect();
    if !t.chars().all(|c| c.is_ascii_digit() || "〇○OoIl|イ十".contains(c)) {
        return None;
    }
    Some((a, b, (!t.starts_with('0')).then(|| t.parse().ok()).flatten()))
}

/// 番号だけの章の見出しのうち、前後の番号の並びに合わないもの。(ページの番号, 行, 見つけたもの)
/// 一番長く続く並び（1つ飛ぶごとに1ずつ増える。見出しと読まれなかった章の分は3つまで飛んでよい）を正しいとみて、
/// その間にはさまれた見出しに、入るはずの番号を候補に出す。番号が振り直される本の、間の番号が空いていない所は見ない
fn number_issues(pages: &[Option<Page>]) -> Vec<(usize, usize, Found)> {
    let mut v: Vec<Num> = Vec::new();
    for (page, p) in pages.iter().enumerate() {
        for (line, l) in p.iter().flat_map(|p| p.lines.iter().enumerate()) {
            if l.role == "見出し" {
                if let Some((start, end, val)) = number_of(&l.text) {
                    v.push(Num { page, line, start, end, val });
                }
            }
        }
    }
    // best[i]：i で終わる並びの (長さ, 飛びの少なさ, 前)
    let mut best: Vec<(i64, i64, Option<usize>)> = Vec::new();
    for (i, n) in v.iter().enumerate() {
        let Some(x) = n.val.filter(|&x| x >= 1) else {
            best.push((0, 0, None));
            continue;
        };
        let mut b = if x <= i as i64 + 4 { (1, -(x - 1), None) } else { (0, 0, None) };
        for j in 0..i {
            let (Some(y), d) = (v[j].val, (i - j) as i64) else { continue };
            if best[j].0 > 0 && x > y && x - y <= d + 3 {
                let c = (best[j].0 + 1, best[j].1 - (x - y - d).abs(), Some(j));
                if (c.0, c.1) > (b.0, b.1) {
                    b = c;
                }
            }
        }
        best.push(b);
    }
    let Some(last) = (0..v.len()).max_by_key(|&i| (best[i].0, best[i].1)) else { return vec![] };
    // 並びが短い・半分に満たないときは、章の番号とはみない
    if best[last].0 < 4 || best[last].0 * 2 < v.len() as i64 {
        return vec![];
    }
    let mut chain = vec![last];
    while let Some(j) = best[chain[chain.len() - 1]].2 {
        chain.push(j);
    }
    chain.reverse();
    let mut out = Vec::new();
    for w in chain.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (va, vb) = (v[a].val.unwrap(), v[b].val.unwrap());
        for k in a + 1..b {
            // 入りうる番号：前後にはさまれた見出しの数だけ詰めたもの
            let (lo, hi) = (va + (k - a) as i64, vb - (b - k) as i64);
            if lo > hi {
                continue; // 空きがない（章の番号でない見出し・振り直された番号）
            }
            let n = &v[k];
            let text: Vec<char> = pages[n.page].as_ref().unwrap().lines[n.line].text.chars().collect();
            let now: String = text[n.start..n.end].iter().collect();
            let same = |x: i64| x.to_string().chars().filter(|&c| now.chars().any(|d| half(d) == c)).count();
            let mut c: Vec<i64> = (lo..=hi).collect();
            c.sort_by_key(|&x| std::cmp::Reverse(same(x))); // 今の字を含むものを先に（並びはそのまま）
            c.truncate(3);
            let zen = text[n.start..n.end].iter().any(|c| matches!(c, '０'..='９'));
            let fixes = c.iter().map(|x| x.to_string().chars().map(|c| if zen { full(c) } else { c }).collect()).collect();
            out.push((n.page, n.line, found("number", &format!("章の番号の並びに合わない（前は{va}、次は{vb}）"), n.start, n.end, fixes)));
        }
    }
    out
}

/// 読み取りが崩れているかもしれないページか（1〜2字だけの行が半分以上。20行以上のページだけ）
pub(crate) fn broken_page(page: &Page) -> Option<(usize, usize)> {
    let lines: Vec<&crate::convert::Line> =
        page.lines.iter().filter(|l| !is_skipped_role(&l.role) && !l.text.trim().is_empty()).collect();
    let short = lines.iter().filter(|l| l.text.trim().chars().count() <= 2).count();
    (lines.len() >= 20 && short * 2 >= lines.len()).then_some((short, lines.len()))
}

// ───────── 字が少ない行（OCRの読み落とし） ─────────
// NDLOCR-Lite は、長い行の途中（読点・句点のあとが多い）をまとめて読み落とすことがある。
// 枠は行の長さのままなので、枠の長さに比べて字が少ない行を出す。読み直す（切り抜きを変える）と戻ることが多い

/// 字数に数える字（注記・ルビ・｜は数えない）
fn plain_chars(text: &str) -> usize {
    let cs: Vec<char> = text.chars().collect();
    let mk = masked(&cs);
    cs.iter().zip(mk).filter(|&(&c, m)| !m && c != '｜' && !c.is_whitespace()).count()
}

/// ページの1字の長さ：本文の長い行（15字以上）の「枠の長さ÷字数」の中央値。長い行が3行ないときは None
fn char_pitch(page: &Page) -> Option<f64> {
    let mut v: Vec<f64> = page
        .lines
        .iter()
        .filter(|l| l.role == "本文")
        .filter_map(|l| {
            let n = plain_chars(&l.text);
            let len = l.bbox[2].max(l.bbox[3]) as f64;
            (n >= 15).then(|| len / n as f64)
        })
        .collect();
    if v.len() < 3 {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(v[v.len() / 2])
}

/// 枠の長さから見積もった、行の字数（本文の行だけ）
pub fn expected_chars(page: &Page, i: usize) -> Option<usize> {
    expected_by(page, char_pitch(page), i)
}

/// pitch は char_pitch(page)。ページの全部の行を数えるので、行ごとに回すときは呼ぶ側で1回だけ求めて渡す
fn expected_by(page: &Page, pitch: Option<f64>, i: usize) -> Option<usize> {
    let l = page.lines.get(i).filter(|l| l.role == "本文")?;
    Some((l.bbox[2].max(l.bbox[3]) as f64 / pitch?).round() as usize)
}

/// 字が少ない行か：見積もりが8字以上で、読みがその6割に足りない
fn short_line(page: &Page, pitch: Option<f64>, i: usize) -> Option<(usize, usize)> {
    let exp = expected_by(page, pitch, i)?;
    let n = plain_chars(&page.lines[i].text);
    (exp >= 8 && (n as f64) < exp as f64 * 0.6).then_some((exp, n))
}

/// ページの字が少ない行（崩れたページは見ない）。OCR のあとの自動の読み直しで使う
pub fn short_lines(page: &Page) -> Vec<usize> {
    if broken_page(page).is_some() {
        return vec![];
    }
    let pitch = char_pitch(page);
    (0..page.lines.len()).filter(|&i| short_line(page, pitch, i).is_some()).collect()
}

/// 自動で入れてよい読み直し：よさそうな候補（今の読みのほとんどを含み、今より長い）の先頭で、
/// 3字以上増え（「１日本版…」のように1字足すだけのものは入れない）、字数が見積もりの1.3倍を超えないもの
/// （隣の行まで読んだものは入れない）
pub fn pick_reread(orig: &str, cands: Vec<String>, expected: usize) -> Option<String> {
    let (r, good) = rank_rereads(orig, cands, expected);
    let n0 = plain_chars(orig);
    r.into_iter().take(good).next().filter(|c| {
        let n = plain_chars(c);
        n >= n0 + 3 && n as f64 <= expected as f64 * 1.3
    })
}

/// 読み直しの候補を、よさそうな順に並べる：今の読みのほとんど（9割）を順に含み、今より長いものを、
/// 字数が見積もりに近い順に。ほかの候補はその後ろ（並びはそのまま）。(並べた候補, よさそうなものの数)
pub fn rank_rereads(orig: &str, cands: Vec<String>, expected: usize) -> (Vec<String>, usize) {
    let o: Vec<char> = orig.chars().filter(|c| !c.is_whitespace()).collect();
    let lcs = |a: &[char], b: &[char]| -> usize {
        let mut dp = vec![0usize; b.len() + 1];
        for &x in a {
            let mut prev = 0;
            for j in 0..b.len() {
                let cur = dp[j + 1];
                dp[j + 1] = if x == b[j] { prev + 1 } else { dp[j + 1].max(dp[j]) };
                prev = cur;
            }
        }
        dp[b.len()]
    };
    let mut good: Vec<(usize, String)> = Vec::new();
    let mut rest = Vec::new();
    for c in cands {
        let cs: Vec<char> = c.chars().filter(|c| !c.is_whitespace()).collect();
        let n = plain_chars(&c);
        if cs.len() > o.len() && lcs(&o, &cs) * 10 >= o.len() * 9 {
            good.push((n.abs_diff(expected), c));
        } else {
            rest.push(c);
        }
    }
    good.sort_by_key(|(d, _)| *d);
    let n = good.len();
    (good.into_iter().map(|(_, c)| c).chain(rest).collect(), n)
}

/// 本の中の位置と、その行の情報
struct Ctx<'a> {
    book: &'a Book,
    index: usize,
    id: &'a str,
    page: &'a Page,
}

impl Ctx<'_> {
    /// ノンブルの並びが合わないページ（行のないページもあるので、行は見ない）
    fn order_issue(&self, j: &crate::imgcheck::Jump, bbox: [i32; 4]) -> Issue {
        let (prev, now) = (j.prev.to_string(), j.now.to_string());
        let key = format!("order|{prev}|{now}");
        Issue {
            kind: "order".into(),
            reason: j.reason.clone(),
            index: self.index,
            id: self.id.into(),
            line: 0,
            // 切り抜きは枠の全体
            start: 0,
            end: 1,
            text: String::new(),
            before: format!("{prev} → "),
            matched: now,
            after: String::new(),
            fixes: vec![],
            join: false,
            split: false,
            group: String::new(),
            group_ok: false,
            ok: self.page.proof_ok.contains(&key),
            key,
            status: self.page.status.clone(),
            image: self.book.images_dir().join(&self.page.image).to_string_lossy().into(),
            size: self.page.size,
            bbox,
            chars: 1,
            flag: false,
            reads: vec![],
            places: vec![],
            rows: vec![],
            area: None,
        }
    }

    /// 画像を読み直すと違う所
    fn differ_issue(&self, line: usize, p: &crate::differ::Place) -> Issue {
        let reason = if p.noted {
            format!("画像を読み直すと「{}」（注記・ルビがかかるので、対照編集で直す）", p.to)
        } else if self.page.lines[line].text.chars().skip(p.start).take(p.end - p.start).all(char::is_whitespace) {
            "画像を読み直すと、ここに字がある（抜け？）".into()
        } else if p.to.is_empty() {
            "画像を読み直すと、この字がない（余分？）".into()
        } else {
            format!("画像を読み直すと「{}」（読み違い？）", p.to)
        };
        let fixes = if p.noted { vec![] } else { vec![p.to.clone()] };
        let mut is = self.issue(line, found("differ", &reason, p.start, p.end, fixes));
        // 切り抜き。字が抜けた行では今の字の位置と画像が合わないので、読み直した行での見当を使う
        let [x, y, w, h] = is.bbox.map(f64::from);
        let vertical = h >= w;
        let (pos, len, size) = if vertical { (y, h, w) } else { (x, w, h) };
        // 1字どうしの違いは大きく並べて見せるので、その字のまわりだけ（ui/common.js の pbPlace と同じ形）
        let one = p.end - p.start == 1 && p.to.chars().count() == 1;
        let (a, b, side) = if one {
            let (mid, em) = ((p.from + p.until) / 2.0 * len, (p.unit * len).max(size));
            (mid - em, mid + em, em * 0.7)
        } else {
            let (a, b) = ((p.from - p.unit * 2.0).max(-p.unit / 2.0) * len, (p.until + p.unit * 2.0).min(1.0 + p.unit / 2.0) * len);
            (a, b.max(a + size), size * 0.9)
        };
        let mid = if vertical { x + w / 2.0 } else { y + h / 2.0 };
        let (along, across) = ([pos + a, b - a], [mid - side, side * 2.0]);
        let r = if vertical { [across[0], along[0], across[1], along[1]] } else { [along[0], across[0], along[1], across[1]] };
        is.area = Some(r.map(|v| v.round() as i32));
        is
    }

    fn issue(&self, line: usize, f: Found) -> Issue {
        let l = &self.page.lines[line];
        let cs: Vec<char> = l.text.chars().collect();
        let (s, e) = (f.start.min(cs.len()), f.end.min(cs.len()));
        let span = |a: usize, b: usize| cs[a..b].iter().collect::<String>();
        let matched = span(s, e);
        let key = format!(
            "{}|{}|{}|{}",
            f.kind,
            span(s.saturating_sub(KEY_CONTEXT), s),
            matched,
            span(e, (e + KEY_CONTEXT).min(cs.len()))
        );
        Issue {
            kind: f.kind.into(),
            reason: f.reason,
            index: self.index,
            id: self.id.into(),
            line,
            start: s,
            end: e,
            text: l.text.clone(),
            before: span(s.saturating_sub(CONTEXT), s),
            matched,
            after: span(e, (e + CONTEXT).min(cs.len())),
            fixes: f.fixes,
            join: false,
            split: false,
            group: String::new(),
            group_ok: false,
            ok: self.page.proof_ok.contains(&key),
            key,
            status: self.page.status.clone(),
            image: self.book.images_dir().join(&self.page.image).to_string_lossy().into(),
            size: self.page.size,
            bbox: l.bbox,
            chars: cs.len(),
            flag: l.flag.is_some(),
            reads: vec![],
            places: vec![],
            rows: vec![],
            area: None,
        }
    }
}

/// 範囲の注記の開き（［＃ここから…］）
struct Open {
    index: usize,
    line: usize,
    start: usize,
    end: usize,
    body: String,
}

/// 文字列の中の注記 [(開始, 終わり, 中身)]（字の位置）
fn notes(cs: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < cs.len() {
        if cs[i] == '［' && cs[i + 1] == '＃' {
            if let Some(j) = (i + 2..cs.len()).find(|&k| cs[k] == '］') {
                out.push((i, j + 1, cs[i + 2..j].iter().collect()));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// 対になる括弧（開き → 閉じ）
const PAIRS: [(char, char); 4] = [('「', '」'), ('『', '』'), ('（', '）'), ('〝', '〟')];

fn closer_of(c: char) -> Option<char> {
    PAIRS.iter().find(|p| p.0 == c).map(|p| p.1)
}

fn opener_of(c: char) -> Option<char> {
    PAIRS.iter().find(|p| p.1 == c).map(|p| p.0)
}

/// 括弧の字か（半角の ( ) も含む。割注のあとの「)」だけの行は全角にならずに残ることがある。
/// 〔 〕 は対を見ないが、（ ）の読み違いを探すので位置を数える）
fn is_bracket(c: char) -> bool {
    closer_of(c).is_some() || opener_of(c).is_some() || "()〔〕".contains(c)
}

/// OCR が読み違えやすい括弧（読み違えた字, もとの字）。「〔…）」「（…〕」のように対が合わないもの
const LOOKALIKE: [(char, char); 2] = [('〔', '（'), ('〕', '）')];

/// 半角の括弧は全角と同じに見る
fn wide_paren(c: char) -> char {
    match c {
        '(' => '（',
        ')' => '）',
        _ => c,
    }
}

/// 段落の中の括弧の対を見る：(閉じていない開き, 開いていない閉じ, 対になった (開き, 閉じ))。位置は段落の文字の番号
fn balance(cs: &[char]) -> (Vec<usize>, Vec<usize>, Vec<(usize, usize)>) {
    let mk = masked(cs);
    let mut stack: Vec<usize> = Vec::new();
    let mut extra = Vec::new();
    let mut pairs = Vec::new();
    for (i, &c) in cs.iter().enumerate() {
        if mk[i] {
            continue;
        }
        let c = wide_paren(c);
        if closer_of(c).is_some() {
            stack.push(i);
        } else if let Some(o) = opener_of(c) {
            if stack.last().map_or(false, |&j| wide_paren(cs[j]) == o) {
                pairs.push((stack.pop().unwrap(), i));
            } else {
                extra.push(i);
            }
        }
    }
    (stack, extra, pairs)
}

/// 段落の i 番目の括弧（閉じていない開き／開いていない閉じ）の、読み違えたらしい相手の位置。
/// forward：開きの後ろの 〕 を探す（間に 〔 があれば、その 〔 の閉じなので探さない）。そうでなければ閉じの前の 〔
fn lookalike(cs: &[char], i: usize, forward: bool) -> Option<usize> {
    let target = wide_paren(cs[i]);
    let mk = masked(cs);
    let (want, stop) = if forward {
        let r = closer_of(target)?;
        (LOOKALIKE.iter().find(|x| x.1 == r)?.0, LOOKALIKE.iter().find(|x| x.1 == target)?.0)
    } else {
        let o = opener_of(target)?;
        (LOOKALIKE.iter().find(|x| x.1 == o)?.0, LOOKALIKE.iter().find(|x| x.1 == target)?.0)
    };
    let range: Box<dyn Iterator<Item = usize>> = if forward { Box::new(i + 1..cs.len()) } else { Box::new((0..i).rev()) };
    for j in range {
        if mk[j] {
            continue;
        }
        if cs[j] == want {
            return Some(j);
        }
        if cs[j] == stop {
            return None;
        }
    }
    None
}

/// 括弧の対で見つけたもの：(ページの番号, 行, 見つけたもの, つなぐ, 抜けた相手がありそうな行（ページの番号, 行）)
type Bracket = (usize, usize, Found, bool, Vec<(usize, usize)>);

/// 抜けた相手を探す行の数（指摘の行と、そこから段落の中で先（閉じなら前）の行）
const READS: usize = 8;

/// 括弧の対（段落で見る）。
/// つなぐ（段落の切れ目の間違い）は、Found の fixes[0] に次の段落の頭の文を入れる（前後の文に出す）
fn bracket_issues(paras: &[crate::binder::Para], pages: &[Option<Page>]) -> Vec<Bracket> {
    use std::collections::HashMap;
    // 段落の字ごとに、どのページ・行の何個目のその字か（括弧の字だけ）。binder は括弧の字を足しも消しもしないので、
    // 行の中で同じ字を数えれば、行の中の位置に戻せる
    let mut count: HashMap<(usize, usize, char), usize> = HashMap::new();
    struct P {
        cs: Vec<char>,
        /// 行の中の位置に戻すための、もとの字（cs は〝〟の向きを直したもの）
        orig: Vec<char>,
        at: Vec<Option<(usize, usize, usize)>>,
        /// 字ごとの (ページ, 行)
        rows: Vec<(usize, usize)>,
        last: Option<(usize, usize)>,
        kind: String,
    }
    let mut ps: Vec<P> = Vec::new();
    for para in paras {
        let mut cs = Vec::new();
        let mut orig = Vec::new();
        let mut at = Vec::new();
        let mut rows = Vec::new();
        let mut last = None;
        for pc in &para.pieces {
            let Some(line) = pc.line else { continue };
            // 半角の括弧は、括弧だけの行（割注のあとの「)」）のものだけを数に入れる（英文の中のものは見ない）
            let lone = pc.text.trim().chars().all(|c| c == '(' || c == ')' || c.is_whitespace());
            for c in pc.text.chars() {
                orig.push(c);
                rows.push((pc.page, line));
                if (c == '(' || c == ')') && !lone {
                    cs.push('\u{0}');
                    at.push(None);
                    continue;
                }
                let pos = if is_bracket(c) {
                    let n = count.entry((pc.page, line, c)).or_insert(0);
                    *n += 1;
                    Some((pc.page, line, *n))
                } else {
                    None
                };
                cs.push(c);
                at.push(pos);
            }
            if !pc.text.is_empty() {
                last = Some((pc.page, line));
            }
        }
        if !cs.is_empty() {
            ps.push(P { orig, cs, at, rows, last, kind: para.kind.clone() });
        }
    }
    // 段落の字の位置 → (ページ, 行, 行の中の字の位置)
    let locate = |p: &P, i: usize| -> Option<(usize, usize, usize)> {
        let (page, line, n) = p.at[i]?;
        let text = &pages.get(page)?.as_ref()?.lines.get(line)?.text;
        let k = text.chars().enumerate().filter(|&(_, c)| c == p.orig[i]).nth(n - 1)?.0;
        Some((page, line, k))
    };
    // 段落の i 文字目の行から、後ろ（閉じなら前）へ READS 行
    let reads = |p: &P, i: usize, back: bool| -> Vec<(usize, usize)> {
        let mut v: Vec<(usize, usize)> = Vec::new();
        let it: Box<dyn Iterator<Item = &(usize, usize)>> = if back { Box::new(p.rows[..=i].iter().rev()) } else { Box::new(p.rows[i..].iter()) };
        for r in it {
            if !v.contains(r) {
                if v.len() == READS {
                    break;
                }
                v.push(*r);
            }
        }
        v
    };
    let mut out: Vec<Bracket> = Vec::new();
    // 〝〟の向きの逆転：引用の中の「！　〝」の〝は閉じのはず（取り込みで空白が入って開きに読まれた）。
    // そこから段落の終わりまでの〝〟を、閉じ・開き・閉じ…と並べ直した形を候補に出し、括弧の対もその形で見る
    for p in ps.iter_mut() {
        let mk = masked(&p.orig);
        let quotes: Vec<usize> = (0..p.orig.len()).filter(|&i| !mk[i] && (p.orig[i] == '〝' || p.orig[i] == '〟')).collect();
        let mut open = false;
        let mut from = None;
        for (q, &i) in quotes.iter().enumerate() {
            let c = p.orig[i];
            let bang = |k: usize| k < p.orig.len() && crate::convert::BANGS.contains(p.orig[k]);
            let after_bang = i > 0 && (bang(i - 1) || (i > 1 && p.orig[i - 1] == '　' && bang(i - 2)));
            if c == '〝' && open && after_bang {
                from = Some(q);
                break;
            }
            open = c == '〝';
        }
        let Some(from) = from else { continue };
        let mut lines: Vec<((usize, usize), Vec<char>, Vec<char>)> = Vec::new(); // (ページ, 行), もと, 直したもの
        for (n, &i) in quotes[from..].iter().enumerate() {
            let want = if n % 2 == 0 { '〟' } else { '〝' };
            if p.orig[i] == want {
                continue;
            }
            let Some((page, line, k)) = locate(p, i) else { continue };
            let Some(text) = pages.get(page).and_then(|x| x.as_ref()).and_then(|x| x.lines.get(line)).map(|l| &l.text) else {
                continue;
            };
            if !lines.iter().any(|(at, _, _)| *at == (page, line)) {
                let cs: Vec<char> = text.chars().collect();
                lines.push(((page, line), cs.clone(), cs));
            }
            let e = lines.iter_mut().find(|(at, _, _)| *at == (page, line)).unwrap();
            e.2[k] = want;
            if n == 0 && k > 0 && e.2[k - 1] == '　' {
                e.2[k - 1] = '\u{0}'; // 「！　〟」の空白は消す（あとで除く）
            }
        }
        for ((page, line), a, b) in lines {
            let s0 = (0..a.len()).find(|&k| a[k] != b[k]).unwrap_or(0);
            let e0 = (0..a.len()).rev().find(|&k| a[k] != b[k]).map_or(s0, |k| k + 1);
            let to: String = b[s0..e0].iter().filter(|&&c| c != '\u{0}').collect();
            out.push((page, line, found("bracket", "〝〟の向きが逆になっている？（！？のあとの〝から）", s0, e0, vec![to]), false, vec![]));
        }
        for (n, &i) in quotes[from..].iter().enumerate() {
            p.cs[i] = if n % 2 == 0 { '〟' } else { '〝' };
        }
    }
    // 前の段落から持ち越した開き（段落をまたぐ会話・段落の切れ目の間違い）
    let mut carry: Option<char> = None;
    for (pi, p) in ps.iter().enumerate() {
        if p.kind == "注記" {
            carry = None;
            continue;
        }
        let (opens, mut extra, pairs) = balance(&p.cs);
        // 全角の括弧と対になった、括弧だけの行の半角の括弧（「すること（［＃割り注］…［＃割り注終わり］)の」）
        for (a, b) in pairs {
            for (i, j) in [(a, b), (b, a)] {
                if p.cs[i].is_ascii() && !p.cs[j].is_ascii() {
                    if let Some((page, line, ch)) = locate(p, i) {
                        {
                            let w = wide_paren(p.cs[i]);
                            out.push((page, line, found("bracket", &format!("半角の{}（全角の{}と対）", p.cs[i], p.cs[j]), ch, ch + 1, vec![w.to_string()]), false, vec![]));
                        }
                    }
                }
            }
        }
        // 持ち越した開きの閉じは、この段落の最初の開いていない閉じ
        if let Some(o) = carry.take() {
            let c = closer_of(o).unwrap();
            if extra.first().map_or(false, |&i| wide_paren(p.cs[i]) == c) {
                extra.remove(0);
            }
        }
        let next = ps.get(pi + 1).filter(|n| n.kind != "注記");
        for (k, &i) in opens.iter().enumerate() {
            let o = wide_paren(p.cs[i]);
            let last_open = k + 1 == opens.len();
            if last_open && "「『".contains(o) {
                if let Some(n) = next {
                    let (_, n_extra, _) = balance(&n.cs);
                    let c = closer_of(o).unwrap();
                    if n.cs.first() == Some(&o) {
                        // 段落をまたぐ会話（「…⏎「…」）。次の段落の閉じは、その段落の開きと対になるので持ち越さない
                        continue;
                    }
                    if n_extra.first().map_or(false, |&j| n.cs[j] == c) {
                        // 次の段落で閉じている：段落の切れ目の間違い
                        carry = Some(o);
                        if let Some((page, line)) = p.last {
                            let len = pages.get(page).and_then(|x| x.as_ref()).and_then(|x| x.lines.get(line)).map_or(0, |l| l.text.chars().count());
                            let head: String = n.orig.iter().take(CONTEXT).collect();
                            let reason = format!("{o}が次の段落で閉じている（段落の切れ目の間違い？）");
                            out.push((page, line, found("bracket", &reason, len, len, vec![head]), true, vec![]));
                        }
                        continue;
                    }
                }
            }
            // 閉じていない（ の後ろに、読み違えたらしい 〕 がある（間に 〔 がない）：〕 を ） に
            if let Some(j) = lookalike(&p.cs, i, true) {
                if let Some((page, line, ch)) = locate(p, j) {
                    let (w, r) = (p.cs[j], closer_of(o).unwrap());
                    out.push((page, line, found("bracket", &format!("{w}は{r}の読み違い？（前の{o}と対）"), ch, ch + 1, vec![r.to_string()]), false, vec![]));
                    continue;
                }
            }
            if let Some((page, line, ch)) = locate(p, i) {
                out.push((page, line, found("bracket", &format!("{o}が閉じていない"), ch, ch + 1, vec![]), false, reads(p, i, false)));
            }
        }
        for &i in &extra {
            let c = wide_paren(p.cs[i]);
            let o = opener_of(c).unwrap();
            // 開いていない ） の前に、読み違えたらしい 〔 がある（間に 〕 がない）：〔 を （ に
            if let Some(j) = lookalike(&p.cs, i, false) {
                if let Some((page, line, ch)) = locate(p, j) {
                    let w = p.cs[j];
                    out.push((page, line, found("bracket", &format!("{w}は{o}の読み違い？（後ろの{c}と対）"), ch, ch + 1, vec![o.to_string()]), false, vec![]));
                    continue;
                }
            }
            if let Some((page, line, ch)) = locate(p, i) {
                out.push((page, line, found("bracket", &format!("{c}の前に{o}がない"), ch, ch + 1, vec![]), false, reads(p, i, true)));
            }
        }
    }
    out
}

// ───────── 全角半角の不ぞろい ─────────

fn is_alnum(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, 'Ａ'..='Ｚ' | 'ａ'..='ｚ' | '０'..='９')
}

fn half(c: char) -> char {
    if matches!(c, 'Ａ'..='Ｚ' | 'ａ'..='ｚ' | '０'..='９') {
        char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)
    } else {
        c
    }
}

fn full(c: char) -> char {
    if c.is_ascii_alphanumeric() {
        char::from_u32(c as u32 + 0xFEE0).unwrap_or(c)
    } else {
        c
    }
}

/// 全角半角の不ぞろいで見ない字：注記・ルビの中と、縦中横の中（半角で書くもの）
fn width_masked(cs: &[char]) -> Vec<bool> {
    let mut m = masked(cs);
    let s: String = cs.iter().collect();
    let (open, close) = ("［＃縦中横］", "［＃縦中横終わり］");
    let mut from = 0;
    while let Some(i) = s[from..].find(open) {
        let a = from + i + open.len();
        let b = s[a..].find(close).map_or(s.len(), |j| a + j);
        let (ca, cb) = (s[..a].chars().count(), s[..b].chars().count());
        m[ca..cb].iter_mut().for_each(|x| *x = true);
        from = b;
    }
    m
}

/// 日本語の行の英数字の語 [(開始, 終わり)]。英文の中（前後の一番近い字が半角の英数字・記号）は除く
fn alnum_words(cs: &[char]) -> Vec<(usize, usize)> {
    if !cs.iter().any(|&c| is_kana_kanji(c)) {
        return vec![];
    }
    let mk = width_masked(cs);
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        if mk[i] || !is_alnum(cs[i]) {
            i += 1;
            continue;
        }
        let j = (i..cs.len()).find(|&k| mk[k] || !is_alnum(cs[k])).unwrap_or(cs.len());
        let english = |c: Option<&char>| c.map_or(false, |c| c.is_ascii_graphic());
        let before = cs[..i].iter().rev().find(|c| !c.is_whitespace());
        let after = cs[j..].iter().find(|c| !c.is_whitespace());
        if !english(before) && !english(after) {
            out.push((i, j));
        }
        i = j;
    }
    out
}

/// 全角半角の不ぞろい。(ページの番号, 行, 見つけたもの, まとまり)
fn width_issues(pages: &[Option<Page>], keep: &[String]) -> Vec<(usize, usize, Found, String)> {
    use std::collections::HashMap;
    struct Occ {
        index: usize,
        line: usize,
        start: usize,
        end: usize,
        word: String,
    }
    // 半角にそろえた形 → 出てきた所
    let mut by: HashMap<String, Vec<Occ>> = HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        let Some(page) = page else { continue };
        for (line, l) in page.lines.iter().enumerate() {
            if is_skipped_role(&l.role) {
                continue;
            }
            let cs: Vec<char> = l.text.chars().collect();
            for (start, end) in alnum_words(&cs) {
                let word: String = cs[start..end].iter().collect();
                let norm: String = word.chars().map(half).collect();
                by.entry(norm).or_default().push(Occ { index, line, start, end, word });
            }
        }
    }
    let mut out = Vec::new();
    for (norm, occs) in by {
        let group = format!("width|{norm}");
        if keep.contains(&group) {
            continue;
        }
        let fullw: String = norm.chars().map(full).collect();
        let nh = occs.iter().filter(|o| o.word == norm).count();
        let nf = occs.iter().filter(|o| o.word == fullw).count();
        // 多いほうにそろえる。同じ数なら、大文字・数字だけの語は全角（取り込みの規則と同じ）、小文字を含む語は半角
        let upper = norm.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        let to_full = nf > nh || (nf == nh && upper);
        let (major, minor) = if to_full { (&fullw, &norm) } else { (&norm, &fullw) };
        for o in &occs {
            let f = if o.word != norm && o.word != fullw {
                found("width", "1つの語の中に全角と半角が混ざっている", o.start, o.end, vec![major.clone(), minor.clone()])
            } else if nh > 0 && nf > 0 && &o.word == minor {
                let reason = format!("本の中で「{fullw}」（{nf}か所）と「{norm}」（{nh}か所）が混ざっている");
                found("width", &reason, o.start, o.end, vec![major.clone()])
            } else {
                continue;
            };
            out.push((o.index, o.line, f, group.clone()));
        }
    }
    out
}

/// 読み直して見つけた括弧（imgcheck の brackets）のうち、page の line 行目にあって、相手のない括弧 lone と対になるもの：
/// [start, end) と足す記号。lone と同じ行（same）なら、開きの後ろ・閉じの前だけ（at は lone の位置）
fn missing_partner(page: &Page, check: Option<&crate::imgcheck::PageCheck>, line: usize, lone: &str, same: bool, at: usize) -> Vec<(usize, usize, String)> {
    let Some(c) = lone.chars().next().map(wide_paren) else { return vec![] };
    let (Some(want), closes) = (closer_of(c).or(opener_of(c)), closer_of(c).is_some()) else { return vec![] };
    let quote = |c: char| c == '〝' || c == '〟';
    let mut out = Vec::new();
    for m in check.iter().flat_map(|c| &c.brackets) {
        // 〝〟は向きが決まらないまま覚えているので、対になる向きにする
        let to: String = m.to.chars().map(|x| if quote(x) && quote(want) { want } else { x }).collect();
        if !to.contains(want) {
            continue;
        }
        let m = crate::missing::Miss { to: to.clone(), ..m.clone() };
        let Some((l, s, e)) = crate::missing::place(page, &m) else { continue };
        if l == line && (!same || (if closes { s > at } else { s <= at })) && !out.iter().any(|(a, _, _)| *a == s) {
            out.push((s, e, to));
        }
    }
    out
}

/// 本全体の怪しい所
pub fn check(dir: &Path, opt: &Options) -> Result<Vec<Issue>, String> {
    let book = Book::open(dir)?;
    let pages: Vec<Option<Page>> = book.project.pages.iter().map(|e| read_page_text(&book, &e.id).ok()).collect();
    let mut out: Vec<Issue> = Vec::new();
    let mut opens: Vec<Open> = Vec::new();
    // 範囲の注記は、本の頭から順に見る（未確認のページだけのときも、数えるのは全ページ）
    let mut range_issues: Vec<(usize, usize, Found)> = Vec::new();
    // 字下げ・地付きなどの注記がもうある行と、崩れたページの行（字下げのまとまりとして出さない）
    let mut noted: std::collections::HashSet<(usize, usize)> = Default::default();
    let mut in_noted = false;
    let placed = |o: &Open| ["字下げ", "地付き", "字上げ", "中央揃え"].iter().any(|w| o.body.contains(w));
    for (index, page) in pages.iter().enumerate() {
        let Some(page) = page else { continue };
        let skip = opt.todo_only && page.status == "確認済み";
        let ctx = Ctx { book: &book, index, id: &book.project.pages[index].id, page };
        let broken = broken_page(page);
        let pitch = char_pitch(page);
        let last = crate::convert::last_text_line(&page.lines);
        if !skip {
            if let Some((short, all)) = broken {
                if let Some(k) = page.lines.iter().position(|l| !is_skipped_role(&l.role) && !l.text.trim().is_empty()) {
                    let mut is = ctx.issue(k, found("broken", &format!("読み取りが崩れているかもしれません（1〜2字だけの行が{all}行中{short}行）"), 0, 0, vec![]));
                    // 切り抜きはページ全体
                    is.bbox = [0, 0, page.size[0], page.size[1]];
                    is.start = 0;
                    is.end = 1;
                    is.chars = 1;
                    out.push(is);
                }
            }
        }
        let splits = crate::convert::split_dashes(page);
        if !skip {
            for d in splits.iter().filter(|d| (d.tail, d.head) != (1, 1)) {
                let len = page.lines[d.line].text.chars().count();
                let reason = "行をまたいで割れた二倍ダーシ（つなぐと4字になる。前の行の終わりと次の行の頭を1字ずつに）";
                let mut is = ctx.issue(d.line, found("dash", reason, len - d.tail, len, vec!["―".into()]));
                is.after = format!("⏎{}", page.lines[d.next].text.chars().take(CONTEXT).collect::<String>());
                is.split = true;
                out.push(is);
            }
        }
        for (k, l) in page.lines.iter().enumerate() {
            if is_skipped_role(&l.role) {
                continue;
            }
            if !skip {
                // 割れた二倍ダーシの「―」は1字で正しいので、取り込みの規則（1字なら「――」）では出さない
                let len = l.text.chars().count();
                let half_dash = |f: &Found| {
                    f.kind == "rule"
                        && splits.iter().any(|d| (d.line == k && f.start + 1 == len && d.tail == 1) || (d.next == k && f.end == 1 && d.head == 1))
                };
                out.extend(check_line(&l.text).into_iter().filter(|f| !half_dash(f)).map(|f| ctx.issue(k, f)));
                // 崩れたページ（広告など）の中は、崩れたページとして1つだけ出す
                if let Some((exp, n)) = short_line(page, pitch, k).filter(|_| broken.is_none()) {
                    let reason = format!("字が少ない：枠の長さでは約{exp}字、読みは{n}字（OCRの読み落とし？　読み直すと戻ることが多い）");
                    // 「印の行を読み直す」でもう読み直した行は、その候補をよさそうな順に出す
                    let cands: Vec<String> = l.cands.iter().flatten().map(|c| c.text.clone()).collect();
                    let (fixes, _) = rank_rereads(&l.text, cands, exp);
                    out.push(ctx.issue(k, found("short", &reason, 0, l.text.chars().count(), fixes)));
                }
            }
            // ［＃○字下げ］などで始まる段落は、つながっている続きの行も
            in_noted = crate::binder::starts_with_para_head(&l.text) || in_noted;
            if broken.is_some() || in_noted {
                noted.insert((index, k));
            }
            in_noted &= if Some(k) == last { page.continues } else { l.joins == Some(true) };
            let cs: Vec<char> = l.text.chars().collect();
            for (s, e, body) in notes(&cs) {
                if body.starts_with("ここから") {
                    opens.push(Open { index, line: k, start: s, end: e, body });
                    if opens.last().map_or(false, placed) {
                        noted.insert((index, k));
                    }
                } else if body.starts_with("ここで") && body.ends_with("終わり") {
                    let what = &body["ここで".len()..body.len() - "終わり".len()];
                    match opens.pop() {
                        None => range_issues.push((index, k, found("range", "始まり（［＃ここから…］）のない終わり", s, e, vec![]))),
                        Some(o) if !what.is_empty() && !o.body.contains(what) => range_issues.push((
                            index,
                            k,
                            found("range", &format!("始まり（［＃{}］）と種類が違う", o.body), s, e, vec![]),
                        )),
                        Some(o) if placed(&o) => {
                            // 範囲の中の行。終わりのない範囲は、始まりの行だけを数える（1つの閉じ忘れで、後ろが全部出なくならないように）
                            for p in o.index..=index {
                                let from = if p == o.index { o.line } else { 0 };
                                let to = if p == index { k + 1 } else { pages[p].as_ref().map_or(0, |x| x.lines.len()) };
                                noted.extend((from..to).map(|l| (p, l)));
                            }
                        }
                        Some(_) => {}
                    }
                }
            }
        }
    }
    for o in opens {
        range_issues.push((o.index, o.line, found("range", "終わり（［＃ここで…終わり］）がない", o.start, o.end, vec![])));
    }
    range_issues.extend(number_issues(&pages));
    // 画像で調べた結果：ページの順・パ行とバ行・「・」の抜け・読み直しの違い
    let checks = crate::imgcheck::load(&book);
    let mut differs: Vec<Issue> = Vec::new();
    // 画像のページのノンブルは、前に読んであっても使わない
    let words = |i: usize| pages[i].as_ref().map_or(true, |p| !p.picture);
    let nombres: Vec<(usize, &crate::imgcheck::Nombre)> =
        book.project.pages.iter().enumerate().filter(|&(i, _)| words(i)).filter_map(|(i, e)| Some((i, checks.get(&e.id)?.nombre.as_ref()?))).collect();
    let texts: Vec<(usize, String)> = nombres.iter().map(|(i, n)| (*i, n.text.clone())).collect();
    for j in crate::imgcheck::order_jumps(&texts) {
        let (Some(page), Some((_, n))) = (&pages[j.index], nombres.iter().find(|(i, _)| *i == j.index)) else { continue };
        if opt.todo_only && page.status == "確認済み" {
            continue;
        }
        let ctx = Ctx { book: &book, index: j.index, id: &book.project.pages[j.index].id, page };
        out.push(ctx.order_issue(&j, n.bbox));
    }
    for (index, e) in book.project.pages.iter().enumerate() {
        let (Some(page), Some(c)) = (&pages[index], checks.get(&e.id)) else { continue };
        for (line, at, to) in c.pb.iter().filter_map(|h| crate::imgcheck::find_pb(page, h)) {
            let reason = format!("画像を短く切って読み直すと「{to}」（パ行・バ行の読み違い？）");
            range_issues.push((index, line, found("pb", &reason, at, at + 1, vec![to.to_string()])));
        }
        for (line, s, e) in c.dots.iter().flatten().filter_map(|m| crate::missing::place(page, m)) {
            range_issues.push((index, line, found("dot", "画像を読み直すと、ここに「・」がある（「・」の抜け？）", s, e, vec!["・".into()])));
        }
        if opt.todo_only && page.status == "確認済み" {
            continue;
        }
        for d in c.differs.iter().flatten() {
            let Some(line) = page.lines.iter().position(|l| l.bbox == d.bbox && !is_skipped_role(&l.role)) else { continue };
            let ctx = Ctx { book: &book, index, id: &e.id, page };
            differs.extend(crate::differ::places(d, &page.lines[line].text).iter().map(|p| ctx.differ_issue(line, p)));
        }
    }
    let mut joins = Vec::new();
    for (index, line, f, join, reads) in bracket_issues(&crate::binder::build_book(&book).paras, &pages) {
        if join {
            joins.push((index, line, f));
        } else if !reads.is_empty() {
            let Some(page) = &pages[index] else { continue };
            if opt.todo_only && page.status == "確認済み" {
                continue;
            }
            let ctx = |i: usize, page| Ctx { book: &book, index: i, id: &book.project.pages[i].id, page };
            let mut is = ctx(index, page).issue(line, f);
            for &(pi, li) in &reads {
                let Some(p) = &pages[pi] else { continue };
                for (s, e, to) in missing_partner(p, checks.get(&book.project.pages[pi].id), li, &is.matched, (pi, li) == (index, line), is.start) {
                    is.places.push(ctx(pi, p).issue(li, found("bracket", "", s, e, vec![to])));
                }
            }
            is.reads = reads.iter().map(|&(pi, li)| (book.project.pages[pi].id.clone(), li)).collect();
            out.push(is);
        } else {
            range_issues.push((index, line, f));
        }
    }
    for (index, line, f) in range_issues {
        let Some(page) = &pages[index] else { continue };
        if opt.todo_only && page.status == "確認済み" {
            continue;
        }
        let ctx = Ctx { book: &book, index, id: &book.project.pages[index].id, page };
        out.push(ctx.issue(line, f));
    }
    for (index, line, f) in joins {
        let Some(page) = &pages[index] else { continue };
        if opt.todo_only && page.status == "確認済み" {
            continue;
        }
        let ctx = Ctx { book: &book, index, id: &book.project.pages[index].id, page };
        let after = f.fixes.first().cloned().unwrap_or_default();
        let mut is = ctx.issue(line, Found { fixes: vec![], ..f });
        // 前後の文：この行の終わりと、次の段落の頭
        is.after = after;
        is.join = true;
        out.push(is);
    }
    for b in crate::indents::find(&pages, &|p, l| noted.contains(&(p, l))) {
        let (index, line, _) = b.rows[0];
        let Some(page) = &pages[index] else { continue };
        if opt.todo_only && page.status == "確認済み" {
            continue;
        }
        let (n, (last, end, _)) = (b.count(), b.rows[b.rows.len() - 1]);
        let to = if last == index { format!("{}行目", end + 1) } else { format!("{}ページ・{}行目", last + 1, end + 1) };
        let reason = if n == 1 {
            format!("約{}字下がった行（字下げの注記がない）", b.sizes[0])
        } else {
            format!("約{}字下がった行が{n}行続く（{to}まで。字下げの注記がない）", b.sizes[0])
        };
        let fixes = b.sizes.iter().map(|&s| crate::indents::note(s, n)).collect();
        let ctx = Ctx { book: &book, index, id: &book.project.pages[index].id, page };
        let mut is = ctx.issue(line, found("indent", &reason, 0, 0, fixes));
        is.area = Some(b.area);
        is.rows = b
            .rows
            .iter()
            .filter_map(|&(p, l, off)| Some(Row { id: book.project.pages[p].id.clone(), line: l, text: pages[p].as_ref()?.lines[l].text.clone(), off }))
            .collect();
        out.push(is);
    }
    let keep: &[String] = if opt.with_ok { &[] } else { &book.project.proof_ok };
    for (index, line, f, group) in width_issues(&pages, keep) {
        let Some(page) = &pages[index] else { continue };
        if opt.todo_only && page.status == "確認済み" {
            continue;
        }
        // 取り込みの規則で直る所（確認済みのページの「第3章」など）と重なるものは、そちらで出す
        if out.iter().any(|i| i.kind == "rule" && i.index == index && i.line == line && i.start < f.end && f.start < i.end) {
            continue;
        }
        let ctx = Ctx { book: &book, index, id: &book.project.pages[index].id, page };
        let mut is = ctx.issue(line, f);
        is.group_ok = book.project.proof_ok.contains(&group);
        is.ok |= is.group_ok;
        is.group = group;
        out.push(is);
    }
    // 読み直しの違いのうち、ほかの種類（・の抜け、パ行・バ行、似た字など）が同じ直し方で出しているものは、そちらに任せる
    let same = |a: &Issue, d: &Issue| (a.index, a.line, a.start, a.end) == (d.index, d.line, d.start, d.end) && a.fixes.first() == d.fixes.first();
    differs.retain(|d| !out.iter().any(|a| a.kind != "short" && (same(a, d) || a.places.iter().any(|p| same(p, d)))));
    // 字が少ない行に、抜けた字を足す候補があれば、そちらだけを出す
    let fills = |i: &Issue| differs.iter().any(|d| !d.ok && (d.index, d.line) == (i.index, i.line) && d.fixes.iter().any(|f| f.chars().count() >= d.end - d.start + 3));
    out.retain(|i| i.kind != "short" || !fills(i));
    out.extend(differs);
    if !opt.with_ok {
        out.retain(|i| !i.ok);
    }
    out.sort_by(|a, b| (a.index, a.line, a.start).cmp(&(b.index, b.line, b.start)));
    Ok(out)
}

/// 直す箇所（一覧から選んだもの）
#[derive(Debug, Clone, Deserialize)]
pub struct Fix {
    pub id: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// 調べたときの行の text
    pub text: String,
    /// 置き換える文字列（候補のどれか）
    #[serde(default)]
    pub to: String,
    /// 置き換えずに、この行を次の行につなぐ（Issue の join）
    #[serde(default)]
    pub join: bool,
    /// 行をまたいで割れた二倍ダーシを、次の行の頭と一緒に直す（Issue の split）
    #[serde(default)]
    pub split: bool,
    /// 字下げのまとまりの行（Issue の rows）。to は始まりの注記
    #[serde(default)]
    pub rows: Vec<Row>,
}

#[derive(Debug, Default, Serialize)]
pub struct FixOut {
    /// 直した箇所の数と、直したページ
    pub fixed: usize,
    pub pages: Vec<String>,
    /// 調べたあとでファイルが変わったので、直さなかったページ
    pub stale: Vec<String>,
}

/// 選んだ箇所を候補で直して保存する（edited_at・edited_by を書く。status は変えない）
pub fn apply(dir: &Path, fixes: Vec<Fix>, by: &str) -> Result<FixOut, String> {
    let book = Book::open(dir)?;
    let mut out = FixOut::default();
    // 字下げのまとまりは、ページをまたいで1つ。どこかの行が変わっていたら、まとまりごと直さない
    let (blocks, fixes): (Vec<Fix>, Vec<Fix>) = fixes.into_iter().partition(|f| !f.rows.is_empty());
    let mut good: Vec<&Fix> = Vec::new();
    let mut seen: std::collections::HashMap<&str, Page> = Default::default();
    for f in &blocks {
        let mut same = true;
        for r in &f.rows {
            if !seen.contains_key(r.id.as_str()) {
                seen.insert(&r.id, read_page_full(&book, &r.id)?);
            }
            if seen[r.id.as_str()].lines.get(r.line).map_or(true, |l| l.text != r.text) {
                same = false;
                if !out.stale.contains(&r.id) {
                    out.stale.push(r.id.clone());
                }
            }
        }
        if same {
            good.push(f);
        }
    }
    let mut ids: Vec<String> = fixes.iter().map(|f| f.id.clone()).chain(good.iter().flat_map(|f| f.rows.iter().map(|r| r.id.clone()))).collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        let mut page = read_page_full(&book, &id)?;
        let mut fs: Vec<&Fix> = fixes.iter().filter(|f| f.id == id).collect();
        if fs.iter().any(|f| page.lines.get(f.line).map_or(true, |l| l.text != f.text)) {
            if !out.stale.contains(&id) {
                out.stale.push(id.clone());
            }
            fs.clear();
        }
        // 後ろから直す（前の位置が変わらないように）。重なる箇所は後ろのものだけ
        fs.sort_by(|a, b| (b.line, b.start).cmp(&(a.line, a.start)));
        let mut n = 0;
        let mut limit: Option<(usize, usize)> = None;
        for f in fs {
            if let Some((ln, s)) = limit {
                // 重なる箇所と、同じ所にもう一度足すもの
                if ln == f.line && (f.end > s || (f.start == f.end && f.end == s)) {
                    continue;
                }
            }
            if f.join {
                // 行を次の行につなぐ。ページの最後の行なら、次のページに続く（continues）
                if crate::convert::last_text_line(&page.lines) == Some(f.line) {
                    page.continues = true;
                    crate::convert::sync_last_join(&mut page);
                } else {
                    page.lines[f.line].joins = Some(true);
                }
                n += 1;
                continue;
            }
            if f.split {
                if let Some(d) = crate::convert::split_dashes(&page).into_iter().find(|d| d.line == f.line) {
                    crate::convert::fix_split_dash(&mut page, d);
                    limit = Some((f.line, f.start));
                    n += 1;
                }
                continue;
            }
            let l = &mut page.lines[f.line];
            let mut cs: Vec<char> = l.text.chars().collect();
            if f.start > f.end || f.end > cs.len() {
                continue;
            }
            cs.splice(f.start..f.end, f.to.chars());
            l.text = cs.into_iter().collect();
            // 「印の行を読み直す」の候補の1つにしたら、印と候補を外す（エディタで候補の札を押したときと同じ）
            if l.cands.as_ref().map_or(false, |c| c.iter().any(|c| c.text == l.text)) {
                l.flag = None;
                l.cands = None;
            }
            limit = Some((f.line, f.start));
            n += 1;
        }
        // 字下げのまとまり：ほかの直しのあとに、頭と終わりに注記を足す（行の中の位置を使わないので、ずれない）
        let mut touched = n > 0;
        for f in &good {
            let rows: Vec<&Row> = f.rows.iter().filter(|r| r.id == id).collect();
            if rows.is_empty() {
                continue;
            }
            let open = f.rows[0].id == id;
            crate::indents::apply(&mut page, &rows, &f.to, open, f.rows[f.rows.len() - 1].id == id);
            n += open as usize;
            touched = true;
        }
        if touched {
            page.edited_at = Some(crate::project::now_string());
            page.edited_by = Some(by.into());
            write_page(&book, &id, &page)?;
            out.fixed += n;
            out.pages.push(id);
        }
    }
    Ok(out)
}

/// 「これは正しい」とする（または、その印を外す）箇所
#[derive(Debug, Clone, Deserialize)]
pub struct Accept {
    pub id: String,
    pub key: String,
}

/// 「これは正しい」の印をページの proof_ok に足す（ok が false なら外す）。変えたページを返す
pub fn accept(dir: &Path, items: Vec<Accept>, ok: bool, by: &str) -> Result<Vec<String>, String> {
    let book = Book::open(dir)?;
    let mut ids: Vec<String> = items.iter().map(|a| a.id.clone()).collect();
    ids.sort();
    ids.dedup();
    let mut out = Vec::new();
    for id in ids {
        let mut page = read_page_full(&book, &id)?;
        let before = page.proof_ok.len();
        for a in items.iter().filter(|a| a.id == id) {
            if ok && !page.proof_ok.contains(&a.key) {
                page.proof_ok.push(a.key.clone());
            } else if !ok {
                page.proof_ok.retain(|k| k != &a.key);
            }
        }
        if page.proof_ok.len() != before {
            page.edited_at = Some(crate::project::now_string());
            page.edited_by = Some(by.into());
            write_page(&book, &id, &page)?;
            out.push(id);
        }
    }
    Ok(out)
}

/// 「読み直す」の印を付ける箇所（行がこの text のままのときだけ付ける）
#[derive(Debug, Clone, Deserialize)]
pub struct FlagItem {
    pub id: String,
    pub line: usize,
    pub text: String,
}

/// 字が少ない行などに「読み直す」の印（メモ「字が少ない」）を付ける（on が false なら外す。候補も消える）。
/// Android は読み直せないので、印を付けておいて Mac の「印の行を読み直す」で読む。付けた・外した行の数を返す
pub fn flag(dir: &Path, items: Vec<FlagItem>, on: bool, by: &str) -> Result<usize, String> {
    let book = Book::open(dir)?;
    let mut ids: Vec<String> = items.iter().map(|a| a.id.clone()).collect();
    ids.sort();
    ids.dedup();
    let mut n = 0;
    for id in ids {
        let mut page = read_page_full(&book, &id)?;
        let mut changed = false;
        for a in items.iter().filter(|a| a.id == id) {
            let Some(l) = page.lines.get_mut(a.line).filter(|l| l.text == a.text) else { continue };
            if on && l.flag.is_none() {
                l.flag = Some("字が少ない".into());
                l.cands = None;
            } else if !on && l.flag.is_some() {
                l.flag = None;
                l.cands = None;
            } else {
                continue;
            }
            changed = true;
            n += 1;
        }
        if changed {
            page.edited_at = Some(crate::project::now_string());
            page.edited_by = Some(by.into());
            write_page(&book, &id, &page)?;
        }
    }
    Ok(n)
}

/// 語のまとまり（Issue の group）を「この本ではどちらでもよい」にする（ok が false なら外す）。project.json の proof_ok に覚える（Mac だけ）
pub fn accept_group(dir: &Path, group: &str, ok: bool) -> Result<(), String> {
    let mut book = Book::open(dir)?;
    let has = book.project.proof_ok.iter().any(|g| g == group);
    if ok && !has {
        book.project.proof_ok.push(group.into());
    } else if !ok && has {
        book.project.proof_ok.retain(|g| g != group);
    } else {
        return Ok(());
    }
    book.save()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(t: &str) -> Vec<(&'static str, String, Vec<String>)> {
        let cs: Vec<char> = t.chars().collect();
        check_line(t).into_iter().map(|f| (f.kind, cs[f.start..f.end].iter().collect(), f.fixes)).collect()
    }

    #[test]
    fn diff_hunks() {
        let a: Vec<char> = "んです-そう".chars().collect();
        let b: Vec<char> = "んです――そう".chars().collect();
        assert_eq!(diff(&a, &b), vec![(3, 4, "――".to_string())]);
        let a: Vec<char> = "第3章と5人".chars().collect();
        let b: Vec<char> = "第３章と５人".chars().collect();
        assert_eq!(diff(&a, &b), vec![(1, 2, "３".to_string()), (4, 5, "５".to_string())]);
    }

    #[test]
    fn rule_on_checked_text() {
        // 取り込みの規則で直る所（1字のダーシ・半角の数字・！のあとの空白）
        assert_eq!(kinds("んです―そう"), vec![("rule", "―".into(), vec!["――".into()])]);
        assert_eq!(kinds("第3章"), vec![("rule", "3".into(), vec!["３".into()])]);
        assert_eq!(kinds("何だって！そんな"), vec![("rule", "！".into(), vec!["！　".into()])]);
        // 英文の中・注記の中は見ない
        assert!(kinds("Middleton (1882-1911) と").is_empty());
        assert!(kinds("［＃「ABC」に傍点］ABC").iter().all(|k| k.1 != "［"));
        // 縦中横の中は半角のまま
        assert!(kinds("第［＃縦中横］21［＃縦中横終わり］章").is_empty());
        // 直す所のない行
        assert!(kinds("「待て！」と言った――そう……").is_empty());
    }

    #[test]
    fn dash_punct_space_bar() {
        assert_eq!(kinds("あ―――い"), vec![("dash", "―――".into(), vec!["――".into(), "――――".into()])]);
        assert!(kinds("あ――――い").is_empty());
        assert_eq!(kinds("そうだ。。"), vec![("punct", "。。".into(), vec!["。".into()])]);
        assert_eq!(kinds("そうだ、。"), vec![("punct", "、。".into(), vec!["、".into(), "。".into()])]);
        assert_eq!(kinds("みんなが　そう"), vec![("space", "　".into(), vec!["".into()])]);
        // ！のあと・行の頭・記号のあとの全角の空白は正しい
        assert!(kinds("　何だって！　そんな").is_empty());
        assert!(kinds("＊３５　まあ").is_empty());
        assert_eq!(kinds("郡｜洞戸村"), vec![("bar", "｜".into(), vec!["".into()])]);
        assert!(kinds("郡｜洞戸《ほらど》村").is_empty());
        // ルビの中は見ない
        assert!(kinds("木乃伊《ミイ　ラ》").is_empty());
    }

    /// 一時フォルダの本で、範囲の注記・崩れたページ・直す・これは正しい
    #[test]
    fn check_apply_accept() {
        let dir = std::env::temp_dir().join(format!("tombinder-proof-{}", std::process::id()));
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
                        900 - i as i32 * 30
                    )
                })
                .collect();
            format!(
                r#"{{"image":"x","size":[600,1000],"status":"{status}","continues":false,"marks":[],"blank_read":true,"lines":[{}]}}"#,
                ls.join(",")
            )
        };
        std::fs::write(dir.join("pages/0001.json"), page("未確認", &["［＃ここから２字下げ］", "そうだ。。", "ああ"])).unwrap();
        std::fs::write(dir.join("pages/0002.json"), page("確認済み", &["んです―そう", "［＃ここで地付き終わり］", "［＃ここで字下げ終わり］"])).unwrap();
        let junk: Vec<&str> = (0..24).map(|i| if i % 3 == 0 { "日本語の行" } else { "1" }).collect();
        std::fs::write(dir.join("pages/0003.json"), page("未確認", &junk)).unwrap();

        let all = check(&dir, &Options::default()).unwrap();
        let ks: Vec<(usize, &str, &str)> = all.iter().map(|i| (i.index, i.kind.as_str(), i.matched.as_str())).collect();
        assert_eq!(
            ks,
            vec![
                (0, "punct", "。。"),
                (1, "rule", "―"),
                (1, "range", "［＃ここで地付き終わり］"),
                (1, "range", "［＃ここで字下げ終わり］"),
                (2, "broken", ""),
            ]
        );
        assert!(all[2].reason.contains("種類が違う"));
        assert!(all[3].reason.contains("始まり"));
        // 未確認のページだけ
        let todo = check(&dir, &Options { todo_only: true, ..Default::default() }).unwrap();
        assert_eq!(todo.iter().map(|i| i.kind.as_str()).collect::<Vec<_>>(), vec!["punct", "broken"]);

        // 候補で直す
        let fix = |i: &Issue, to: &str| Fix { id: i.id.clone(), line: i.line, start: i.start, end: i.end, text: i.text.clone(), to: to.into(), join: false, split: false, rows: vec![] };
        let out = apply(&dir, vec![fix(&all[0], "。"), fix(&all[1], "――")], "Mac").unwrap();
        assert_eq!((out.fixed, out.pages.len()), (2, 2));
        let book = Book::open(&dir).unwrap();
        let p2 = read_page_full(&book, "0002").unwrap();
        assert_eq!((p2.lines[0].text.as_str(), p2.status.as_str()), ("んです――そう", "確認済み"));
        assert_eq!(p2.edited_by.as_deref(), Some("Mac"));
        // 調べたあとで変わったページは直さない
        let out = apply(&dir, vec![fix(&all[0], "。")], "Mac").unwrap();
        assert_eq!(out.stale, vec!["0001".to_string()]);

        // これは正しい → 次から出ない。with_ok なら印つきで出て、外せる
        let broken = check(&dir, &Options::default()).unwrap().into_iter().find(|i| i.kind == "broken").unwrap();
        let acc = || vec![Accept { id: broken.id.clone(), key: broken.key.clone() }];
        assert_eq!(accept(&dir, acc(), true, "Android").unwrap(), vec!["0003".to_string()]);
        assert!(check(&dir, &Options::default()).unwrap().iter().all(|i| i.kind != "broken"));
        let with = check(&dir, &Options { with_ok: true, ..Default::default() }).unwrap();
        assert!(with.iter().any(|i| i.kind == "broken" && i.ok));
        accept(&dir, acc(), false, "Mac").unwrap();
        assert!(check(&dir, &Options::default()).unwrap().iter().any(|i| i.kind == "broken"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 括弧の対：段落をまたぐ会話は正しい、次の段落で閉じるなら「つなぐ」、ほかは閉じていない・開いていない
    #[test]
    fn brackets() {
        let dir = std::env::temp_dir().join(format!("tombinder-proof-br-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"},{"id":"0002","image":"b.jpg","original":"b.jpg"}],
               "ocr":{"engine":"","finished":null}}"#,
        )
        .unwrap();
        let page = |texts: &[&str], continues: bool| {
            let ls: Vec<String> = texts
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    format!(
                        r#"{{"box":[{},100,20,800],"ocr":"{t}","text":"{t}","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":false}}"#,
                        900 - i as i32 * 30
                    )
                })
                .collect();
            format!(
                r#"{{"image":"x","size":[600,1000],"status":"未確認","continues":{continues},"marks":[],"blank_read":true,"lines":[{}]}}"#,
                ls.join(",")
            )
        };
        std::fs::write(
            dir.join("pages/0001.json"),
            page(
                &[
                    "「段落をまたぐ会話。",
                    "「次の段落で閉じる」",
                    "地の文。［＃「傍点」に傍点］「閉じない。",
                    "ふつうの文。",
                    "閉じすぎ」と言った。",
                    "「ページの終わりで",
                ],
                false,
            ),
        )
        .unwrap();
        std::fs::write(dir.join("pages/0002.json"), page(&["切れている」と彼。"], false)).unwrap();
        let all = check(&dir, &Options::default()).unwrap();
        let br: Vec<(usize, usize, usize, bool, &str)> =
            all.iter().filter(|i| i.kind == "bracket").map(|i| (i.index, i.line, i.start, i.join, i.matched.as_str())).collect();
        // 「閉じない」の「は行の中の2つ目の「（注記の中の「は見ない）、「閉じすぎ」の」は開いていない
        assert_eq!(br, vec![(0, 2, 14, false, "「"), (0, 4, 4, false, "」"), (0, 5, 9, true, "")]);
        let join = all.iter().find(|i| i.join).unwrap();
        assert!(join.reason.contains("次の段落で閉じている"));
        assert_eq!(join.after, "切れている」と彼。");

        // つなぐ：ページの最後の行なので、次のページに続く
        let fix = Fix { id: join.id.clone(), line: join.line, start: join.start, end: join.end, text: join.text.clone(), to: String::new(), join: true, split: false, rows: vec![] };
        assert_eq!(apply(&dir, vec![fix], "Mac").unwrap().fixed, 1);
        let book = Book::open(&dir).unwrap();
        let p1 = read_page_full(&book, "0001").unwrap();
        assert!(p1.continues && p1.lines[5].joins == Some(true));
        assert!(check(&dir, &Options::default()).unwrap().iter().all(|i| !i.join));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_lines_and_reread() {
        // 長い行（20字・枠800）から1字は40。枠800で5字の行は字が少ない、枠200で5字の行は少なくない
        let dir = std::env::temp_dir().join(format!("tombinder-proof-sh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"}],"ocr":{"engine":"","finished":null}}"#,
        )
        .unwrap();
        let line = |i: i32, t: &str, h: i32| {
            format!(r#"{{"box":[{},100,40,{h}],"ocr":"{t}","text":"{t}","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":false}}"#, 900 - i * 50)
        };
        let long = "あいうえおかきくけこさしすせそたちつてと";
        let ls = [line(0, long, 800), line(1, long, 800), line(2, long, 800), line(3, "問題は、と", 800), line(4, "と言った。", 200)];
        std::fs::write(
            dir.join("pages/0001.json"),
            format!(r#"{{"image":"x","size":[1000,1000],"status":"未確認","continues":false,"marks":[],"blank_read":true,"lines":[{}]}}"#, ls.join(",")),
        )
        .unwrap();
        let sh: Vec<(usize, String)> =
            check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "short").map(|i| (i.line, i.reason)).collect();
        assert_eq!(sh.len(), 1);
        assert_eq!(sh[0].0, 3);
        assert!(sh[0].1.contains("約20字、読みは5字"));
        // 読み直しの候補：今の読みを含むもの（字数が見積もりに近い順）が先、ほかは後ろ
        let (r, good) = rank_rereads(
            "問題は、という点にあった。",
            vec!["問題は、という点にあった。".into(), "まるで違う読み".into(), "問題は、そもそも倉庫にたどりつく予定などなかった、という点にあった。".into(), "問題は、そもそも、という点にあった。".into()],
            34,
        );
        assert_eq!(good, 2);
        assert_eq!(r[0], "問題は、そもそも倉庫にたどりつく予定などなかった、という点にあった。");
        assert_eq!(r[1], "問題は、そもそも、という点にあった。");
        // 自動で入れるのは、字数が見積もりの1.3倍までのもの
        let long = "問題は、そもそも倉庫にたどりつく予定などなかった、という点にあった。".to_string();
        assert_eq!(pick_reread("問題は、という点にあった。", vec![long.clone()], 34), Some(long.clone()));
        assert_eq!(pick_reread("問題は、という点にあった。", vec![long], 20), None);
        assert_eq!(pick_reread("問題は、という点にあった。", vec!["まるで違う読みの長い文です。".into()], 14), None);
        assert_eq!(pick_reread("日本版翻訳権所有", vec!["１日本版翻訳権所有".into()], 16), None);
        let p = read_page_full(&Book::open(&dir).unwrap(), "0001").unwrap();
        assert_eq!(super::short_lines(&p), vec![3]);
        // 書くのは、読み直す前の読みのままの行だけ（edited_at は変えない）
        assert_eq!(crate::library::store_rereads(&dir, "0001", vec![(3, "違う読み".into(), "x".into())]).unwrap(), 0);
        assert_eq!(crate::library::store_rereads(&dir, "0001", vec![(3, "問題は、と".into(), "問題は、という点".into())]).unwrap(), 1);
        let p = read_page_full(&Book::open(&dir).unwrap(), "0001").unwrap();
        assert_eq!((p.lines[3].text.as_str(), p.lines[3].ocr.as_str()), ("問題は、という点", "問題は、と"));
        // 「読み直す」の印（行が変わっていたら付けない）
        let item = |t: &str| FlagItem { id: "0001".into(), line: 3, text: t.into() };
        assert_eq!(flag(&dir, vec![item("違う")], true, "Android").unwrap(), 0);
        assert_eq!(flag(&dir, vec![item("問題は、という点")], true, "Android").unwrap(), 1);
        let p = read_page_full(&Book::open(&dir).unwrap(), "0001").unwrap();
        assert_eq!(p.lines[3].flag.as_deref(), Some("字が少ない"));
        assert_eq!(flag(&dir, vec![item("問題は、という点")], false, "Android").unwrap(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lookalike_brackets() {
        let cs: Vec<char> = "歌った〔『目覚めよ』より）」".chars().collect();
        assert_eq!(lookalike(&cs, 12, false), Some(3)); // ） の前の 〔
        let cs: Vec<char> = "（注〕のあと".chars().collect();
        assert_eq!(lookalike(&cs, 0, true), Some(2)); // （ の後ろの 〕
        let cs: Vec<char> = "〔亀甲〕と）".chars().collect();
        assert_eq!(lookalike(&cs, 5, false), None); // 間に 〕 があれば、その 〔 の閉じ
    }

    #[test]
    fn quote_turned() {
        // 「！　〝」から後ろの〝〟が逆（取り込みで空白が入り、閉じが開きに読まれた）
        let dir = std::env::temp_dir().join(format!("tombinder-proof-qt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"}],"ocr":{"engine":"","finished":null}}"#,
        )
        .unwrap();
        let line = |i: i32, t: &str| {
            format!(r#"{{"box":[{},100,20,800],"ocr":"{t}","text":"{t}","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":true}}"#, 900 - i * 30)
        };
        std::fs::write(
            dir.join("pages/0001.json"),
            format!(
                r#"{{"image":"x","size":[600,1000],"status":"確認済み","continues":false,"marks":[],"blank_read":true,"lines":[{},{}]}}"#,
                line(0, "〝誰でしょうか？　〝聞"),
                line(1, "かれた人が〟チャーチル〝と答えた。")
            ),
        )
        .unwrap();
        let all: Vec<Issue> = check(&dir, &Options::default()).unwrap();
        let all: Vec<Issue> = all.into_iter().filter(|i| i.kind == "bracket").collect();
        let got: Vec<(usize, &str, &str)> = all.iter().map(|i| (i.line, i.matched.as_str(), i.fixes[0].as_str())).collect();
        assert_eq!(got, vec![(0, "　〝", "〟"), (1, "〟チャーチル〝", "〝チャーチル〟")]);
        let fixes = all.iter().map(|i| Fix { id: i.id.clone(), line: i.line, start: i.start, end: i.end, text: i.text.clone(), to: i.fixes[0].clone(), join: false, split: false, rows: vec![] }).collect();
        assert_eq!(apply(&dir, fixes, "Mac").unwrap().fixed, 2);
        let p = read_page_full(&Book::open(&dir).unwrap(), "0001").unwrap();
        assert_eq!(p.lines[0].text, "〝誰でしょうか？〟聞");
        assert!(check(&dir, &Options::default()).unwrap().iter().all(|i| i.kind != "bracket"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn width_words() {
        let w = |t: &str| {
            let cs: Vec<char> = t.chars().collect();
            alnum_words(&cs).into_iter().map(|(a, b)| cs[a..b].iter().collect::<String>()).collect::<Vec<_>>()
        };
        assert_eq!(w("創元SF文庫とＳＦ１２3の"), vec!["SF", "ＳＦ１２3"]);
        // 英文の中・縦中横の中・注記の中・英字だけの行は見ない
        assert!(w("Middleton (1882) と").is_empty());
        assert!(w("第［＃縦中横］21［＃縦中横終わり］章").is_empty());
        assert!(w("［＃「ＳＦ」に傍点］のこと").is_empty());
        assert!(w("THE END").is_empty());
    }

    /// 全角半角の不ぞろい：少ないほうを出す・混ざった語・この本ではどちらでもよい
    #[test]
    fn width_book() {
        let dir = std::env::temp_dir().join(format!("tombinder-proof-w-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"}],"ocr":{"engine":"","finished":null}}"#,
        )
        .unwrap();
        let line = |i: usize, t: &str| {
            format!(r#"{{"box":[{},100,20,800],"ocr":"{t}","text":"{t}","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":false}}"#, 900 - i * 30)
        };
        let texts = ["ｉＰｏｄの本。", "ｉＰｏｄが好き。", "あのiPodは。", "Kindleで読む。", "Ｋｉｎｄｌｅは。", "それはｉＰodだ。", "ＳＦとSFの本。"];
        let ls: Vec<String> = texts.iter().enumerate().map(|(i, t)| line(i, t)).collect();
        // 確認済みのページ（開いても取り込みの規則は当たらない）
        std::fs::write(
            dir.join("pages/0001.json"),
            format!(r#"{{"image":"x","size":[600,1000],"status":"確認済み","continues":false,"marks":[],"blank_read":true,"lines":[{}]}}"#, ls.join(",")),
        )
        .unwrap();
        let ws = |o: &Options| -> Vec<(usize, String, Vec<String>, bool)> {
            let mut v: Vec<_> = check(&dir, o).unwrap().into_iter().filter(|i| i.kind == "width").map(|i| (i.line, i.matched, i.fixes, i.ok)).collect();
            v.sort();
            v
        };
        let s = |x: &str| x.to_string();
        assert_eq!(
            ws(&Options::default()),
            vec![
                (2, s("iPod"), vec![s("ｉＰｏｄ")], false),
                // 小文字を含む語は、同じ数なら半角に
                (4, s("Ｋｉｎｄｌｅ"), vec![s("Kindle")], false),
                (5, s("ｉＰod"), vec![s("ｉＰｏｄ"), s("iPod")], false),
            ]
        );
        let all = check(&dir, &Options::default()).unwrap();
        // 大文字だけの語（SF）は取り込みの規則で出るので、全角半角の不ぞろいには出さない
        assert!(all.iter().any(|i| i.kind == "rule" && i.matched == "SF"));
        let ip = all.iter().find(|i| i.matched == "iPod").unwrap();
        assert_eq!(ip.group, "width|iPod");
        assert!(ip.reason.contains("「ｉＰｏｄ」（2か所）と「iPod」（1か所）"));
        // この本ではどちらでもよい → 出ない。with_ok なら印つきで出る
        accept_group(&dir, "width|iPod", true).unwrap();
        assert!(ws(&Options::default()).iter().all(|w| w.1 != "iPod" && w.1 != "ｉＰod"));
        assert!(check(&dir, &Options { with_ok: true, ..Default::default() }).unwrap().iter().any(|i| i.matched == "iPod" && i.ok && i.group_ok));
        accept_group(&dir, "width|iPod", false).unwrap();
        assert!(ws(&Options::default()).iter().any(|w| w.1 == "iPod"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn similar_chars() {
        assert_eq!(kinds("第ー章のこと"), vec![("similar", "ー".into(), vec!["一".into()])]);
        assert_eq!(kinds("人ロが減る"), vec![("similar", "ロ".into(), vec!["口".into()])]);
        assert_eq!(kinds("協カした"), vec![("similar", "カ".into(), vec!["力".into()])]);
        assert_eq!(kinds("コ一ヒ一を飲む"), vec![("similar", "一".into(), vec!["ー".into()]), ("similar", "一".into(), vec!["ー".into()])]);
        assert_eq!(kinds("エ八ンが"), vec![("similar", "八".into(), vec!["ハ".into()])]);
        assert_eq!(kinds("ピットへッド基地"), vec![("similar", "へ".into(), vec!["ヘ".into()])]);
        // 正しいもの：数カ月・何カ国、カタカナの語、一カップ、行の終わり（次の行に続く）
        assert!(kinds("数カ月と何カ国").is_empty());
        assert!(kinds("新型エンジンとカタログ").is_empty());
        assert!(kinds("ポップコーン一カップ").is_empty());
        assert!(kinds("カップ一つ").is_empty());
        assert!(kinds("今では核融合エ").is_empty());
        assert!(kinds("ルビの中は見ない：漢字《かんじロ》").is_empty());
    }

    /// 一時フォルダに、行を並べたページ（確認済み）だけの本を作る。行は (ocr, text, role, joins)
    fn book_of(name: &str, pages: &[(&str, &[(&str, &str, &str, bool)])]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tombinder-proof-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        let ids: Vec<String> = (1..=pages.len()).map(|i| format!(r#"{{"id":"{i:04}","image":"a.jpg","original":"a.jpg"}}"#)).collect();
        let project = format!(r#"{{"format":1,"title":"試し","author":"","source_dir":"/x","created":"","pages":[{}],"ocr":{{"engine":"","finished":null}}}}"#, ids.join(","));
        std::fs::write(dir.join("project.json"), project).unwrap();
        for (p, (status, lines)) in pages.iter().enumerate() {
            let ls: Vec<String> = lines
                .iter()
                .enumerate()
                .map(|(i, (o, t, r, j))| {
                    format!(r#"{{"box":[{},100,20,800],"ocr":"{o}","text":"{t}","conf":0.9,"role":"{r}","indent":false,"ruby":false,"joins":{j}}}"#, 900 - i * 30)
                })
                .collect();
            let page = format!(r#"{{"image":"x","size":[600,1000],"status":"{status}","continues":false,"marks":[],"blank_read":true,"lines":[{}]}}"#, ls.join(","));
            std::fs::write(dir.join(format!("pages/{:04}.json", p + 1)), page).unwrap();
        }
        dir
    }

    /// 行をまたいで割れた二倍ダーシ：未確認は開くと直る、確認済みは候補に出て、2行を一度に直す
    #[test]
    fn split_dash_book() {
        let lines: &[(&str, &str, &str, bool)] = &[
            ("話をして-", "話をして――", "本文", true),
            ("-そう。。", "――そう。。", "本文", false),
            // 段落の切れ目をはさむものは、それぞれ二倍ダーシ
            ("だった-", "だった――", "本文", false),
            ("-そうか", "――そうか", "本文", false),
        ];
        let dir = book_of("split", &[("確認済み", lines), ("未確認", lines)]);
        let texts = |id: &str| -> Vec<String> { read_page_full(&Book::open(&dir).unwrap(), id).unwrap().lines.into_iter().map(|l| l.text).collect() };
        assert_eq!(texts("0001")[..2], ["話をして――", "――そう。。"]);
        assert_eq!(texts("0002"), ["話をして―", "―そう。。", "だった――", "――そうか"]);
        let ds = || -> Vec<Issue> { check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "dash" || i.kind == "rule").collect() };
        let d = ds();
        assert_eq!(d.len(), 1);
        assert!(d[0].split && d[0].index == 0 && d[0].matched == "――" && d[0].after == "⏎――そう。。");
        // 次の行のほかの箇所と一緒に直せる
        let all = check(&dir, &Options::default()).unwrap();
        let fixes: Vec<Fix> = all
            .iter()
            .filter(|i| i.index == 0)
            .map(|i| Fix { id: i.id.clone(), line: i.line, start: i.start, end: i.end, text: i.text.clone(), to: i.fixes[0].clone(), join: false, split: i.split, rows: vec![] })
            .collect();
        assert_eq!(apply(&dir, fixes, "Mac").unwrap().fixed, 2);
        assert_eq!(texts("0001"), ["話をして―", "―そう。", "だった――", "――そうか"]);
        // 直したあとの1字の「―」は、取り込みの規則でも出ない
        assert!(ds().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ruby_small_kana() {
        let ks = |t: &str| -> Vec<String> { kinds(t).into_iter().filter(|k| k.0 == "ruby").map(|k| format!("{}→{}", k.1, k.2[0])).collect() };
        assert_eq!(ks("腫瘍《しゆよう》と受動《パツシヨン》"), vec!["しゆよう→しゅよう", "パツシヨン→パッション"]);
        assert_eq!(ks("電撃戦《ブリツツクリーク》"), vec!["ブリツツクリーク→ブリッツクリーク"]);
        assert_eq!(ks("華奢《きやしや》な"), vec!["きやしや→きゃしゃ"]);
        assert_eq!(ks("空軍《ルフトヴアツフエ》"), vec!["ルフトヴアツフエ→ルフトヴァッフェ"]);
        // 送りがなに続くもの・もう小さいもの・並の大きさの語・ルビの外
        for t in ["潔《いさぎよ》く", "速《すみや》か", "腫瘍《しゅよう》", "管《ワット》", "百日《ハンドレッド・デイズ》", "しようと"] {
            assert!(ks(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn chapter_numbers() {
        assert_eq!(number_of("［＃縦中横］10［＃縦中横終わり］").map(|n| n.2), Some(Some(10)));
        assert_eq!(number_of("7.").map(|n| (n.0, n.1, n.2)), Some((0, 1, Some(7))));
        assert_eq!(number_of("イ十").map(|n| n.2), Some(None));
        assert!(number_of("第1章").is_none() && number_of("プロローグ").is_none() && number_of("..").is_none());
        let run = |name: &str, nums: &[&str]| -> Vec<(String, Vec<String>)> {
            let rows: Vec<[(&str, &str, &str, bool); 1]> = nums.iter().map(|&n| [(n, n, "見出し", false)]).collect();
            let pages: Vec<(&str, &[(&str, &str, &str, bool)])> = rows.iter().map(|r| ("未確認", &r[..])).collect();
            let dir = book_of(name, &pages);
            let v = check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "number").map(|i| (i.matched, i.fixes)).collect();
            let _ = std::fs::remove_dir_all(&dir);
            v
        };
        let s = |m: &str, f: &[&str]| (m.to_string(), f.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        // 前付けの「60」は見ない。22→2、イ十→4
        assert_eq!(run("n1", &["60", "1", "22", "3", "イ十", "5", "6"]), vec![s("22", &["2"]), s("イ十", &["4"])]);
        // 見出しと読まれなかった章があると、候補が2つ以上になる（今の字を含むものを先に）
        assert_eq!(run("n2", &["1", "2", "3", "15", "7", "8", "9"]), vec![s("15", &["5", "4", "6"])]);
        // 正しい並び・途中で振り直す本・短いもの
        assert!(run("n3", &["1", "2", "3", "4", "5"]).is_empty());
        assert!(run("n4", &["1", "2", "3", "4", "5", "1", "2", "3", "4"]).is_empty());
        assert!(run("n5", &["1", "22", "3"]).is_empty());
    }

    /// 「・」の抜け：まれなカタカナの語のある行だけを読み、足す所を出す。前に調べた本は「・」だけを調べ足す
    #[test]
    fn missing_dots() {
        use crate::imgcheck::{dot_hits, dot_line, katakana_counts, pb_hit, read_asks, store, store_reads, todo, PageCheck};
        let l = |t| (t, t, "本文", false);
        let lines = [l("これはメイロブソンとロポットだ"), l("ハリウッドの人"), l("ハリウッドの夜"), l("ハリウッドの朝"), l("ハリウッドの町"), l("コナンは走る")];
        let dir = book_of("dot", &[("確認済み", &lines)]);
        let book = Book::open(&dir).unwrap();
        let page = read_page_full(&book, "0001").unwrap();
        let counts = katakana_counts(std::iter::once(&page));
        let asks: Vec<_> = read_asks(&page).into_iter().filter(|a| dot_line(&a.1, &counts)).collect();
        assert_eq!(asks.iter().map(|a| a.1.as_str()).collect::<Vec<_>>(), ["これはメイロブソンとロポットだ"]);
        // 前の版で調べた結果（dots がない）は残し、「・」だけを足す
        let pb = pb_hit(asks[0].0, "これはメイロブソンとロポットだ", 11).into_iter().collect();
        store(&book, "0001", PageCheck { pb, ..Default::default() }).unwrap();
        assert_eq!(todo(&book), ["0001"]);
        store_reads(&book, "0001", dot_hits(asks[0].0, &asks[0].1, "これはメイ・ロブソンと・ロボットだ"), vec![]).unwrap();
        assert!(todo(&book).is_empty());
        let get = || -> Vec<Issue> { check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "dot" || i.kind == "pb").collect() };
        let v = get();
        assert_eq!(v.iter().map(|i| (i.kind.as_str(), i.start, i.end)).collect::<Vec<_>>(), [("dot", 5, 5), ("dot", 10, 10), ("pb", 11, 12)]);
        // 正しい・まとめて直す
        accept(&dir, vec![Accept { id: v[1].id.clone(), key: v[1].key.clone() }], true, "Mac").unwrap();
        let v = get();
        let fixes = v.iter().map(|i| Fix { id: i.id.clone(), line: i.line, start: i.start, end: i.end, text: i.text.clone(), to: i.fixes[0].clone(), join: false, split: false, rows: vec![] }).collect();
        assert_eq!(apply(&dir, fixes, "Mac").unwrap().fixed, 2);
        assert_eq!(read_page_full(&book, "0001").unwrap().lines[0].text, "これはメイ・ロブソンとロボットだ");
        assert!(get().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 画像を読み直すと違う所：1か所ずつ出して直す。ほかの種類と同じ直し方の所・確かめた所は出さない
    #[test]
    fn differs() {
        use crate::imgcheck::{dot_hits, store_reads, todo};
        let l = |t| (t, t, "本文", false);
        let lines = [
            l("去情を変えてメイロブソンは言うのだった"),
            l("問題は、という点にあった"),
            l("ごくふつうの長さの行がここに三つ並んでいる"),
            l("ごくふつうの長さの行がここに三つ並んでいる"),
            l("ごくふつうの長さの行がここに三つ並んでいる"),
        ];
        let dir = book_of("differ", &[("確認済み", &lines), ("未確認", &[l("第二章")])]);
        let book = Book::open(&dir).unwrap();
        let page = read_page_full(&book, "0001").unwrap();
        let reads = ["表情を変えてメイ・ロブソンは言うのだった。", "問題は、だれがいつそこに行くのか、という点にあった", "ごくふつうの長さの行がここに二つ並んでいる"];
        let both: Vec<_> = page.lines.iter().zip(reads).map(|(l, r)| (l.bbox, l.text.as_str(), r)).collect();
        let get = |todo_only: bool| -> Vec<Issue> {
            let v = check(&dir, &Options { todo_only, with_ok: false }).unwrap();
            v.into_iter().filter(|i| ["differ", "dot", "short"].contains(&i.kind.as_str())).collect()
        };
        assert_eq!(get(false).iter().map(|i| (i.kind.as_str(), i.line)).collect::<Vec<_>>(), [("short", 1)]);
        let file = std::fs::read_to_string(dir.join("pages/0001.json")).unwrap();
        store_reads(
            &book,
            "0001",
            both.iter().flat_map(|(b, t, r)| dot_hits(*b, t, r)).collect(),
            both.iter().filter_map(|(b, t, r)| crate::differ::compare(*b, t, r, &[])).collect(),
        )
        .unwrap();
        // ノンブルとパ行・バ行はまだなので、調べるページのまま。ページのファイルは変わらない
        assert_eq!(todo(&book), ["0001", "0002"]);
        assert_eq!(std::fs::read_to_string(dir.join("pages/0001.json")).unwrap(), file);
        let v = get(false);
        let short: Vec<_> = v.iter().map(|i| (i.kind.as_str(), i.line, i.start, i.end, i.fixes[0].as_str())).collect();
        assert_eq!(
            short,
            [("differ", 0, 0, 1, "表"), ("dot", 0, 8, 8, "・"), ("differ", 0, 19, 19, "。"), ("differ", 1, 4, 4, "だれがいつそこに行くのか、"), ("differ", 2, 14, 15, "二")]
        );
        // 1字の違いは、その字のまわり（縦は2字分）を切り抜く
        let [_, y, w, h] = v[0].area.unwrap();
        assert_eq!((y, w, h), (81, 53, 76));
        assert!(get(true).is_empty());
        // 直す・正しい
        accept(&dir, vec![Accept { id: v[4].id.clone(), key: v[4].key.clone() }], true, "Mac").unwrap();
        let fix = |i: &Issue| Fix { id: i.id.clone(), line: i.line, start: i.start, end: i.end, text: i.text.clone(), to: i.fixes[0].clone(), join: false, split: false, rows: vec![] };
        assert_eq!(apply(&dir, v[..1].iter().chain(&v[2..4]).map(fix).collect(), "Mac").unwrap().fixed, 3);
        assert_eq!(get(false).iter().map(|i| i.kind.as_str()).collect::<Vec<_>>(), ["dot"]);
        let page = read_page_full(&book, "0001").unwrap();
        assert_eq!((page.lines[0].text.as_str(), page.lines[1].text.as_str()), ("表情を変えてメイロブソンは言うのだった。", reads[1]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 画像のページと「無視」の行は、校正・検索・書き出し・画像で調べるに出ない。行はファイルに残り、やめれば元に戻る
    #[test]
    fn picture_and_ignored() {
        use crate::imgcheck::{store, todo, Nombre, PageCheck};
        use crate::library::{page_summary, save_page, set_picture};
        let cover: &[(&str, &str, &str, bool)] = &[("表紙の字。。", "表紙の字。。", "本文", false)];
        let body: &[(&str, &str, &str, bool)] = &[
            ("朝から雨が降って", "朝から雨が降って", "本文", true),
            ("図の字。。", "図の字。。", "本文", true),
            ("いた。", "いた。", "本文", false),
        ];
        let dir = book_of("picture", &[("未確認", cover), ("未確認", body)]);
        let book = Book::open(&dir).unwrap();
        let kinds = || -> Vec<(usize, String)> { check(&dir, &Options::default()).unwrap().into_iter().map(|i| (i.index, i.kind)).collect() };
        let query = || crate::search::Query { kind: "text".into(), from: "字".into(), to: "".into(), loose: true, todo_only: false };
        let found = || crate::search::find(&dir, &query()).unwrap().len();
        let texts = || -> Vec<String> { crate::binder::build_book(&book).paras.iter().map(|p| p.text()).filter(|t| !t.is_empty()).collect() };
        assert_eq!(kinds(), [(0, "punct".to_string()), (1, "punct".to_string())]);
        assert_eq!((found(), todo(&book).len()), (2, 2));

        // ページ一覧から：画像のページにすると、確認済みになる
        let s = set_picture(&dir, "0001", true, "Mac").unwrap();
        assert_eq!((s.picture, s.status.as_str(), s.lines, s.low, s.ruby_read), (true, "確認済み", 0, 0, true));
        assert_eq!(kinds(), [(1, "punct".to_string())]);
        assert_eq!((found(), todo(&book)), (1, vec!["0002".to_string()]));
        // 書き出しには、文字の代わりに図の印だけ（元のファイル名）
        assert_eq!(texts(), ["［＃図（a.jpg）入る］", "朝から雨が降って図の字。。いた。"]);
        // 前に読んであったノンブルも使わない
        let nombre = |id: &str, n: &str| store(&book, id, PageCheck { nombre: Some(Nombre { bbox: [1, 2, 3, 4], text: n.into() }), ..Default::default() }).unwrap();
        nombre("0001", "90");
        nombre("0002", "2");
        assert_eq!(kinds(), [(1, "punct".to_string())]);

        // 行を「無視」に：前後の行がつながる
        let edit = r#"{"status":"未確認","continues":false,"lines":[
            {"text":"朝から雨が降って","role":"本文","indent":false,"joins":true},
            {"text":"図の字。。","role":"無視","indent":false,"joins":true},
            {"text":"いた。","role":"本文","indent":false,"joins":false}]}"#;
        save_page(&dir, "0002", serde_json::from_str(edit).unwrap(), "Mac").unwrap();
        assert!(kinds().is_empty());
        assert_eq!((found(), texts()), (0, vec!["［＃図（a.jpg）入る］".to_string(), "朝から雨が降っていた。".to_string()]));

        // 画像のページのまま保存しても（picture を送らない古い画面でも）印と行は残る。プレビューにも字は出ない
        let edit = |picture: &str| format!(r#"{{"status":"確認済み","continues":false,{picture}"lines":[{{"text":"表紙の字。。","role":"本文","indent":false}}]}}"#);
        let old = || serde_json::from_str(&edit("")).unwrap();
        assert!(save_page(&dir, "0001", old(), "Mac").unwrap().picture);
        let shown = |e| crate::binder::page_preview(&dir, 0, e).unwrap().paras.iter().map(|p| p.text()).collect::<String>();
        assert!(shown(old()).starts_with("［＃図（a.jpg）入る］") && !shown(old()).contains("表紙"));
        assert!(shown(serde_json::from_str(&edit(r#""picture":false,"#)).unwrap()).contains("表紙"));
        // やめると、元の文字が戻って未確認に
        let s = set_picture(&dir, "0001", false, "Android").unwrap();
        assert_eq!((s.picture, s.status.as_str(), s.lines), (false, "未確認", 1));
        assert_eq!(kinds(), [(0, "punct".to_string())]);
        assert!(!std::fs::read_to_string(dir.join("pages/0001.json")).unwrap().contains("picture"));
        assert!(!page_summary(&dir, "0002").unwrap().picture);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 相手のない括弧：指摘の行の先（前）の行を読み直して、抜けた括弧を足す候補を出す
    #[test]
    fn bracket_places() {
        use crate::imgcheck::{store_brackets, todo};
        let lines: &[(&str, &str, &str, bool)] = &[
            ("「映画があるのに、と", "「映画があるのに、と", "本文", true),
            ("わかる？　わたしは言った。", "わかる？　わたしは言った。", "本文", false),
            ("何も起きなかった。", "何も起きなかった。", "本文", false),
            ("そうですよ」彼は言った。", "そうですよ」彼は言った。", "本文", false),
        ];
        let dir = book_of("brplace", &[("確認済み", lines)]);
        let book = Book::open(&dir).unwrap();
        let get = || -> Vec<Issue> { check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "bracket").collect() };
        let v = get();
        assert_eq!(v.iter().map(|i| (i.line, i.reads.iter().map(|r| r.1).collect::<Vec<_>>(), i.places.len())).collect::<Vec<_>>(), [(0, vec![0, 1], 0), (3, vec![3], 0)]);
        let page = read_page_full(&book, "0001").unwrap();
        let read = |i: usize, t: &str| crate::missing::find(page.lines[i].bbox, &page.lines[i].text, t, crate::missing::BRACKETS);
        let found: Vec<_> = [read(1, "わかる？」わたしは言った。"), read(3, "「そうですよ」彼は言った。")].concat();
        store_brackets(&book, vec![("0001".into(), page.lines.iter().map(|l| l.bbox).collect(), found)]).unwrap();
        // 「画像で調べる」は、まだしていないまま
        assert_eq!(todo(&book), ["0001"]);
        let v = get();
        let ps: Vec<(usize, usize, usize, &str)> = v.iter().flat_map(|i| &i.places).map(|p| (p.line, p.start, p.end, p.fixes[0].as_str())).collect();
        assert_eq!(ps, [(1, 4, 5, "」"), (3, 0, 0, "「")]);
        // 同じ所を2度選んでも、足すのは1回
        let fix = |p: &Issue| Fix { id: p.id.clone(), line: p.line, start: p.start, end: p.end, text: p.text.clone(), to: p.fixes[0].clone(), join: false, split: false, rows: vec![] };
        assert_eq!(apply(&dir, vec![fix(&v[0].places[0]), fix(&v[1].places[0]), fix(&v[1].places[0])], "Mac").unwrap().fixed, 2);
        assert!(get().is_empty());
        let page = read_page_full(&book, "0001").unwrap();
        assert_eq!((page.lines[1].text.as_str(), page.lines[3].text.as_str()), ("わかる？」わたしは言った。", "「そうですよ」彼は言った。"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 画像で調べた結果（imgcheck.rs）から出す：ページの順・パ行とバ行
    #[test]
    fn image_checks() {
        use crate::imgcheck::{pb_hit, store, todo, Nombre, PageCheck};
        let l = [("あのロポットと", "あのロポットと", "本文", false)];
        let pages: Vec<(&str, &[(&str, &str, &str, bool)])> = (0..6).map(|i| ("確認済み", if i == 4 { &[][..] } else { &l[..] })).collect();
        let dir = book_of("img", &pages);
        let book = Book::open(&dir).unwrap();
        let file = std::fs::read_to_string(dir.join("pages/0001.json")).unwrap();
        assert_eq!(todo(&book).len(), 6);
        // 5ページ目（行がない）から 5・6 に戻っている
        for (i, n) in ["5", "6", "7", "8", "5", "6"].iter().enumerate() {
            let pb = if i == 0 { pb_hit([900, 100, 20, 800], "あのロポットと", 3).into_iter().collect() } else { vec![] };
            store(&book, &format!("{:04}", i + 1), PageCheck { nombre: Some(Nombre { bbox: [1, 2, 3, 4], text: n.to_string() }), pb, dots: Some(vec![]), differs: Some(vec![]), ..Default::default() }).unwrap();
        }
        assert!(todo(&book).is_empty());
        let get = || -> Vec<Issue> { check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "pb" || i.kind == "order").collect() };
        let v = get();
        assert_eq!(v.iter().map(|i| (i.kind.as_str(), i.index, i.matched.as_str())).collect::<Vec<_>>(), [("pb", 0, "ポ"), ("order", 4, "5")]);
        assert_eq!((v[0].fixes.clone(), v[1].fixes.len(), v[1].bbox), (vec!["ボ".to_string()], 0, [1, 2, 3, 4]));
        assert!(check(&dir, &Options { todo_only: true, with_ok: false }).unwrap().iter().all(|i| i.kind != "pb" && i.kind != "order"));
        // 調べただけではページのファイルは変わらない
        assert_eq!(std::fs::read_to_string(dir.join("pages/0001.json")).unwrap(), file);
        // 直す・正しい
        let fix = Fix { id: v[0].id.clone(), line: v[0].line, start: v[0].start, end: v[0].end, text: v[0].text.clone(), to: "ボ".into(), join: false, split: false, rows: vec![] };
        assert_eq!(apply(&dir, vec![fix], "Mac").unwrap().fixed, 1);
        accept(&dir, vec![Accept { id: v[1].id.clone(), key: v[1].key.clone() }], true, "Mac").unwrap();
        assert!(get().is_empty());
        // OCR し直すページは、また調べる
        crate::imgcheck::forget(&book, "0002").unwrap();
        assert_eq!(todo(&book), ["0002"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 字下げのまとまり：ページをまたいで1つに。直すと注記・段落の頭・つながりが付く。注記のある所と、変わったページは触らない
    #[test]
    fn indents() {
        let dir = std::env::temp_dir().join(format!("tombinder-proof-indents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"a.jpg","original":"a.jpg"},{"id":"0002","image":"b.jpg","original":"b.jpg"},
                        {"id":"0003","image":"c.jpg","original":"c.jpg"}],"ocr":{"engine":"","finished":null}}"#,
        )
        .unwrap();
        // 1字20px・下端は900。(下がった字数, 字数, 頭に付ける文字)
        let page = |ls: &[(f32, usize, &str)]| {
            let ls: Vec<String> = ls
                .iter()
                .enumerate()
                .map(|(i, (off, n, head))| {
                    let t = format!("{head}{}", "あ".repeat(*n));
                    let y = 100 + (off * 20.0) as i32;
                    format!(
                        r#"{{"box":[{},{y},20,{}],"ocr":"{t}","text":"{t}","conf":0.9,"role":"本文","indent":{},"ruby":false,"joins":false}}"#,
                        900 - i as i32 * 35,
                        n * 20,
                        *off > 0.7
                    )
                })
                .collect();
            format!(
                r#"{{"image":"x","size":[1000,1000],"status":"未確認","continues":false,"marks":[],"blank_read":true,"lines":[{}]}}"#,
                ls.join(",")
            )
        };
        let body = (0.0, 40, "");
        // 1ページ目の終わりの3行と、2ページ目の頭の2行が、2字下げのまとまり（1行目と5行目は段落の頭）
        std::fs::write(dir.join("pages/0001.json"), page(&[body, body, body, (1.0, 39, ""), (3.0, 37, ""), (2.0, 38, ""), (2.0, 38, "")])).unwrap();
        std::fs::write(dir.join("pages/0002.json"), page(&[(2.0, 10, ""), (3.0, 20, ""), body, body, body])).unwrap();
        // もう注記のある所は出さない
        std::fs::write(dir.join("pages/0003.json"), page(&[body, body, body, (2.0, 38, "［＃２字下げ］"), (2.0, 10, ""), body])).unwrap();
        let mut p3 = read_page_full(&Book::open(&dir).unwrap(), "0003").unwrap();
        p3.lines[3].joins = Some(true); // 注記のある段落の、続きの行
        write_page(&Book::open(&dir).unwrap(), "0003", &p3).unwrap();
        let find = || check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "indent").collect::<Vec<_>>();
        let v = find();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].index, v[0].line, v[0].rows.len(), v[0].fixes[0].as_str()), (0, 4, 5, "［＃ここから２字下げ］"));
        assert!(v[0].reason.contains("2ページ・2行目まで"));
        let fix = Fix { id: v[0].id.clone(), line: v[0].line, start: 0, end: 0, text: v[0].text.clone(), to: v[0].fixes[0].clone(), join: false, split: false, rows: v[0].rows.clone() };

        // 途中のページが変わっていたら、どのページも直さない
        let keep = std::fs::read(dir.join("pages/0002.json")).unwrap();
        std::fs::write(dir.join("pages/0002.json"), page(&[(2.0, 11, ""), (3.0, 20, ""), body, body, body])).unwrap();
        let out = apply(&dir, vec![fix.clone()], "Mac").unwrap();
        assert_eq!((out.fixed, out.stale), (0, vec!["0002".to_string()]));
        std::fs::write(dir.join("pages/0002.json"), keep).unwrap();

        let out = apply(&dir, vec![fix], "Mac").unwrap();
        assert_eq!((out.fixed, out.pages.len()), (1, 2));
        let book = Book::open(&dir).unwrap();
        let (a, b) = (read_page_full(&book, "0001").unwrap(), read_page_full(&book, "0002").unwrap());
        assert!(a.lines[4].text.starts_with("［＃ここから２字下げ］あ"));
        assert!(b.lines[1].text.ends_with("あ［＃ここで字下げ終わり］"));
        let of = |p: &Page, r: std::ops::Range<usize>| p.lines[r].iter().map(|l| (l.indent, l.joins == Some(true))).collect::<Vec<_>>();
        assert_eq!(of(&a, 4..7), vec![(true, true), (false, true), (false, true)]);
        assert!(a.continues);
        assert_eq!(of(&b, 0..2), vec![(false, false), (true, false)]);
        // まとまりの外は変えない
        assert_eq!((a.lines[3].indent, a.lines[3].text.chars().count()), (true, 39));
        assert!(find().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 本の写しで、字下げのまとまりを出し、いちばん上の候補で全部直す：
    /// TB_BOOK=<本のフォルダの写し> cargo test e2e_indents -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e_indents() {
        let dir = std::path::PathBuf::from(std::env::var("TB_BOOK").unwrap());
        let v: Vec<Issue> = check(&dir, &Options::default()).unwrap().into_iter().filter(|i| i.kind == "indent").collect();
        for i in &v {
            let offs: Vec<f32> = i.rows.iter().filter_map(|r| r.off).collect();
            println!("{}\t{}\t{}\t{}\t{:?}\t{}", i.id, i.line, i.fixes[0], i.rows.len(), &offs[..offs.len().min(8)], i.after);
        }
        if std::env::var("TB_APPLY").is_err() {
            return;
        }
        let fixes = v
            .iter()
            .map(|i| Fix { id: i.id.clone(), line: i.line, start: 0, end: 0, text: i.text.clone(), to: i.fixes[0].clone(), join: false, split: false, rows: i.rows.clone() })
            .collect();
        let out = apply(&dir, fixes, "Mac").unwrap();
        println!("直した {} 変わっていた {:?}", out.fixed, out.stale);
    }
}
