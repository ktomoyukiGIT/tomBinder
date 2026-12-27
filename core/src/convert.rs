//! NDLOCR-Lite の XML 出力を、仕様書4章の pages/*.json 形式に変換する。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub image: String,
    /// 画像の大きさ [幅, 高さ]
    pub size: [i32; 2],
    pub status: String,
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
    pub continues: bool,
    /// ルビの読み取り（ruby.rs）が済んでいるか
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ruby_read: bool,
    /// 割注の行（OCRの LINE TYPE="割注"）を役割「割注」にしたか（段階7）。
    /// 段階6までに作ったページは false で、開いたときに fill_warichu で補う
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wari_read: bool,
    /// 割注の行の位置を直したか（fix_warichu_order。2026-11-13）。一度直したページは、
    /// 手で行を入れ替えても戻さないよう、二度は直さない
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wari_order: bool,
    /// 最後に画面から保存した日時と場所（"Mac" ／ "Android"）。Android 版とのやり取りで、
    /// 両方で直したページを見分けるため（2026-11-13）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_by: Option<String>,
    /// 「OCRし直す」の印（行が抜けている・枠がおかしいなど。中身はメモで、空でもよい）。
    /// Android で付けて、Mac でまとめてOCRし直す（2026-11-14）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reocr: Option<String>,
    /// 行の空行（blank）の自動の初期値を付けたか（段階10②、2026-11-17）。それより前に取り込んだページは false で、
    /// 未確認のページを開いたときに一度だけ fill_blanks で付ける
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blank_read: bool,
    /// 当てた本の規則（段階10③。Rule::key）。同じ規則は二度当てない。ないときは省く
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules_seen: Vec<String>,
    /// 校正（proof.rs）で「これは正しい」とした箇所の印（proof::Issue の key）。次から一覧に出さない。ないときは省く
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proof_ok: Vec<String>,
    /// 画像のページ（表紙・口絵など）。行はそのまま残し、書き出し・通し読み・校正・検索では文字のないページとして扱う。
    /// ないときは省く
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picture: bool,
}

impl Page {
    /// 本文として使う行（画像のページなら、なし）
    pub fn used_lines(&self) -> &[Line] {
        if self.picture {
            &[]
        } else {
            &self.lines
        }
    }

    /// 画像のページなら、行と領域を空にする。本文として読むだけのとき用（このあとファイルに書かないこと）
    pub fn drop_picture_text(&mut self) {
        if self.picture {
            self.lines.clear();
            self.marks.clear();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Line {
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    pub ocr: String,
    pub text: String,
    pub conf: f32,
    pub role: String,
    pub indent: bool,
    pub ruby: bool,
    /// 読み取ったルビ（ruby.rs）。text に入れたかどうかに関わらず残す
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rubies: Vec<Ruby>,
    /// 次の行に改行せずつながるか（段階4）。ないファイル（段階3まで）は fill_joins で補う。
    /// ページの最後の行は continues と同じ値にそろえる。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joins: Option<bool>,
    /// 「読み直す」の印（中身はメモで、空でもよい）。Android で付けて、Mac でまとめて読み直す（2026-11-14）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
    /// まとめて読み直した候補（read_lines.py の結果。今の読みと違うものだけ）。
    /// 読み直したが違う読みがなければ空。印を外すと消える
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cands: Option<Vec<Cand>>,
    /// 枠を手で作った・直した行（段階9、2026-11-14）。自信度の数に入れない。ないときは省く
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hand: bool,
    /// この行の後ろの空行の数（段階10②）。段落の終わり（joins が false、最後の行なら continues が false）でだけ意味を持つ。
    /// 0 なら省く
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blank: u8,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// 読み直しの候補
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cand {
    pub text: String,
    /// 読み方（「広めに切り抜き」など）
    #[serde(default)]
    pub how: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ruby {
    /// ルビの位置
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    /// 読み取ったルビ
    pub text: String,
    /// 推定した親文字
    pub base: String,
    /// 親文字の位置（OCRの原文を整えたものの何文字目か）
    pub at: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mark {
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    pub role: String,
}

/// 変換途中の行（並べ替え・判定用の情報つき）
struct RawLine {
    line: Line,
    order: i64,
    seq: usize,
    /// 属する TEXTBLOCK の番号（外にあれば None）
    block: Option<usize>,
}

fn attr_i(node: &roxmltree::Node, name: &str) -> i32 {
    node.attribute(name)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|v| v.round() as i32)
        .unwrap_or(0)
}

fn attr_f(node: &roxmltree::Node, name: &str) -> f32 {
    node.attribute(name)
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(0.0)
}

fn bbox_of(node: &roxmltree::Node) -> [i32; 4] {
    [
        attr_i(node, "X"),
        attr_i(node, "Y"),
        attr_i(node, "WIDTH"),
        attr_i(node, "HEIGHT"),
    ]
}

fn line_role(t: &str) -> &'static str {
    match t {
        "本文" => "本文",
        "タイトル本文" => "見出し",
        "柱" => "柱",
        "ノンブル" => "ノンブル",
        "割注" => "割注",
        _ => "その他",
    }
}

/// ダッシュとして読まれる文字（日本語の文では「―」にそろえる）。長音の「ー」は含めない
const DASHES: &str = "-‐‑‒–—―−─━－";

/// 日本語の行で、半角の括弧とダッシュを全角にそろえる（2026-11-13）。
/// - 行に日本語の文字がなければ何もしない（英文の行）
/// - 「(」「)」→「（」「）」、ダッシュの文字（DASHES）→「―」（字数はそのまま）
/// - ただし英文の中は半角のまま（「Middleton (1882-1911)」「T-shirt」など）：
///   対になる括弧は、中身がすべて ASCII で「(」の前も ASCII なら。対のない括弧とダッシュは、
///   前後の一番近い文字（空白と、ほかの括弧・ダッシュを除く）が両方とも ASCII なら
pub fn fix_width(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let is_dash = |c: char| DASHES.contains(c);
    let is_paren = |c: char| c == '(' || c == ')';
    let japanese = chars.iter().any(|&c| !c.is_ascii() && !c.is_whitespace() && !is_dash(c));
    if !japanese {
        return s.to_string();
    }
    let ascii_side = |i: usize, skip: &dyn Fn(char) -> bool, back: bool| -> bool {
        let found = if back {
            chars[..i].iter().rev().find(|&&c| !c.is_whitespace() && !skip(c))
        } else {
            chars[i + 1..].iter().find(|&&c| !c.is_whitespace() && !skip(c))
        };
        found.map_or(false, |c| c.is_ascii())
    };
    // 行の中で対になる括弧は一緒に決める：中身がすべて ASCII で、「(」の前も ASCII なら半角のまま
    let mut keep: Vec<Option<bool>> = vec![None; chars.len()];
    let mut stack = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '(' {
            stack.push(i);
        } else if c == ')' {
            if let Some(o) = stack.pop() {
                let k = chars[o + 1..i].iter().all(|c| c.is_ascii()) && ascii_side(o, &is_paren, true);
                keep[o] = Some(k);
                keep[i] = Some(k);
            }
        }
    }
    let mut out = String::with_capacity(s.len() + 4);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_paren(c) {
            // 対のない括弧（行をまたぐもの）は前後の文字で決める
            let k = keep[i].unwrap_or_else(|| ascii_side(i, &is_paren, true) && ascii_side(i, &is_paren, false));
            out.push(if k { c } else if c == '(' { '（' } else { '）' });
            i += 1;
        } else if is_dash(c) {
            // ダッシュの続き。1字なら二倍ダーシ「――」（OCRは「――」を1字に読む）、2字以上は字数のまま
            let j = (i..chars.len()).find(|&k| !is_dash(chars[k])).unwrap_or(chars.len());
            if ascii_side(i, &is_dash, true) && ascii_side(j - 1, &is_dash, false) {
                out.extend(&chars[i..j]);
            } else {
                let n = if j - i == 1 { 2 } else { j - i };
                out.extend(std::iter::repeat('―').take(n));
            }
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// 日本語の行で、大文字だけの英字の語（ＳＦ、Ｊ・Ｇ・バラード、ＦＢＩ）を全角にする（2026-11-13）。
/// 前後が日本語の文字（・を含む）か行の端のときだけ。小文字を含む語（Have、Mouseketeer）や、
/// 空白・英数字と続くもの（英文の中）は半角のまま
pub fn fix_alpha(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if !chars.iter().any(|&c| !c.is_ascii() && !c.is_whitespace()) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() {
            let j = (i..chars.len()).find(|&k| !chars[k].is_ascii_alphabetic()).unwrap_or(chars.len());
            let word = &chars[i..j];
            let ja_side = |c: Option<&char>| c.map_or(true, |c| !c.is_ascii());
            if word.iter().all(|c| c.is_ascii_uppercase()) && ja_side(if i > 0 { chars.get(i - 1) } else { None }) && ja_side(chars.get(j)) {
                out.extend(word.iter().map(|&c| char::from_u32(c as u32 - 0x41 + 0xFF21).unwrap()));
            } else {
                out.extend(word);
            }
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// 感嘆符・疑問符（この後ろに全角の空白を入れる）
pub const BANGS: &str = "！？‼⁉⁈⁇";

/// 感嘆符・疑問符の後ろに全角の空白を入れるか（2026-11-13）。後ろが閉じ括弧・句読点・空白・
/// 同じ感嘆符・疑問符・注記（［＃…］）・ルビ（《》）・ダッシュ・三点リーダーなら入れない。
/// 引用符（" ”）も閉じ括弧と同じに見る（「！"」の " はほとんど閉じ。空白を入れると開きに見えてしまう）
pub fn space_after_bang(prev: char, next: char) -> bool {
    BANGS.contains(prev)
        && !(BANGS.contains(next)
            || CLOSERS.contains(next)
            || next.is_whitespace()
            || "、。，．・…‥―［《》｝〟\"”".contains(next))
}

/// 日本語の行の文字の全角化（2026-11-13。fix_width・fix_alpha のあとに当てる）：
/// - 半角の ! ? を全角に、感嘆符・疑問符の後ろ（文が続くとき）に全角の空白（space_after_bang）
/// - 前後が日本語の文字か行の端の、半角の数字（３人、第２章）と記号（％ ＆ 〜 ／ ： ； ＋ ＝ ＊ ＃ ＠）を全角に
///   （英文の中・英数字に続くものは半角のまま。「,」「.」は本によって意味が違うので残す）
/// - 三点リーダー：1字だけの「…」と、半角の「...」は「……」に（二倍ダーシと同じく、OCRは1字に読む）
pub fn fix_marks(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if !chars.iter().any(|&c| !c.is_ascii() && !c.is_whitespace()) {
        return s.to_string();
    }
    let ja = |c: Option<&char>| c.map_or(true, |c| !c.is_ascii());
    let conv = |c: char| c.is_ascii_digit() || "%&~/:;+=*#@".contains(c);
    let mut out: Vec<char> = Vec::with_capacity(chars.len() + 4);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev = if i > 0 { chars.get(i - 1) } else { None };
        if c == '!' || c == '?' {
            out.push(if c == '!' { '！' } else { '？' });
            i += 1;
        } else if conv(c) {
            // 数字と記号の続き（５０％、１２：３０）。前後が日本語の文字か行の端なら全角
            let j = (i..chars.len()).find(|&k| !conv(chars[k])).unwrap_or(chars.len());
            let ok = ja(prev) && ja(chars.get(j));
            for &d in &chars[i..j] {
                out.push(if !ok { d } else if d == '~' { '〜' } else { char::from_u32(d as u32 - 0x21 + 0xFF01).unwrap() });
            }
            i = j;
        } else if c == '.' && chars.get(i + 1) == Some(&'.') && chars.get(i + 2) == Some(&'.') {
            let j = (i..chars.len()).find(|&k| chars[k] != '.').unwrap_or(chars.len());
            out.extend(['…', '…']);
            i = j;
        } else if c == '…' {
            let j = (i..chars.len()).find(|&k| chars[k] != '…').unwrap_or(chars.len());
            let n = if j - i == 1 { 2 } else { j - i };
            out.extend(std::iter::repeat('…').take(n));
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    // 感嘆符・疑問符の後ろの空白
    let mut res = String::with_capacity(s.len() + 8);
    for (k, &c) in out.iter().enumerate() {
        if c == ' ' && k > 0 && BANGS.contains(out[k - 1]) && out.get(k + 1).map_or(false, |&n| !n.is_ascii()) {
            res.push('　'); // 「！ そして」の半角の空白
            continue;
        }
        res.push(c);
        if let Some(&n) = out.get(k + 1) {
            if space_after_bang(c, n) {
                res.push('　');
            }
        }
    }
    res
}

/// 日本語の行の引用符（" “ ”）を〝〟にする（2026-11-13）。開きか閉じかは、前が空白・開き括弧なら開き、
/// 後ろが空白・閉じ括弧・句読点・注の括弧なら閉じ、前が助詞なら開き、後ろが助詞なら閉じ、
/// どれとも言えなければ交互に（開き→閉じ）。OCRがすでに〝〟と読んだものも数に入れる。
/// 行をまたぐ引用があるので、ページの行を続けて見る（柱・ノンブルは除く）。“ ” はそのまま開き・閉じ
pub fn fix_quotes(lines: &mut [&mut String]) {
    let mut open = false;
    for t in lines.iter_mut() {
        let chars: Vec<char> = t.chars().collect();
        if !chars.iter().any(|&c| c == '"' || c == '“' || c == '”') {
            // 〝〟だけの行も、開き・閉じの状態は引き継ぐ
            for &c in &chars {
                if c == '〝' {
                    open = true;
                } else if c == '〟' {
                    open = false;
                }
            }
            continue;
        }
        if !chars.iter().any(|&c| !c.is_ascii() && !c.is_whitespace() && c != '“' && c != '”') {
            continue; // 英文の行
        }
        let mut out = String::with_capacity(t.len());
        for (i, &c) in chars.iter().enumerate() {
            let q = match c {
                '“' | '〝' => Some(true),
                '”' | '〟' => Some(false),
                '"' => {
                    let prev = if i > 0 { Some(chars[i - 1]) } else { None };
                    let next = chars.get(i + 1).copied();
                    const PARTICLES: &str = "をにがはのともっ"; // 「でも」「かも」などの語頭と紛れる字は入れない
                    let p_part = prev.map_or(false, |p| PARTICLES.contains(p) || "、。".contains(p));
                    let n_part = next.map_or(false, |n| PARTICLES.contains(n));
                    // 引用の中で、前が感嘆符・疑問符（間に空白があっても）なら閉じ（「〝ない！"」）
                    let after_bang = i > 0
                        && (BANGS.contains(chars[i - 1])
                            || (chars[i - 1].is_whitespace() && i > 1 && BANGS.contains(chars[i - 2])));
                    if open && after_bang {
                        Some(false)
                    } else if prev.map_or(false, |p| p.is_whitespace() || OPEN_BRACKETS.contains(p)) {
                        Some(true)
                    } else if next.map_or(false, |n| n.is_whitespace() || CLOSERS.contains(n) || "、，,.（(".contains(n))
                        || prev.map_or(false, |p| p == ')' || p == '）')
                    {
                        // 後ろが閉じ括弧・句読点・（注の括弧）、または前が閉じた括弧
                        Some(false)
                    } else if p_part && !n_part && !open {
                        // 前が助詞・句読点（「と"かくも」「の"意味"」）。引用の中なら閉じのこともあるので交互に
                        Some(true)
                    } else if n_part && !p_part && (open || prev.is_none()) {
                        // 後ろが助詞（「抵抗"を」。行頭なら前のページから続く引用の閉じ）
                        Some(false)
                    } else {
                        Some(!open)
                    }
                }
                _ => None,
            };
            match q {
                Some(o) => {
                    out.push(if o { '〝' } else { '〟' });
                    open = o;
                }
                None => out.push(c),
            }
        }
        **t = out;
    }
}

/// 行の読み直しの候補を、取り込みと同じ規則で整える（2026-11-14）。clean_text のあと、
/// 引用符はページの前後の行を続けて見て〝〟にする（fix_quotes。候補を i 行目に入れた形で判定する）
pub fn clean_cand(page: &Page, i: usize, raw: &str) -> String {
    let t = clean_text(raw);
    if !t.contains(['"', '“', '”']) || i >= page.lines.len() {
        return t;
    }
    let mut texts: Vec<String> = page.lines.iter().map(|l| l.text.clone()).collect();
    texts[i] = t;
    {
        let mut refs: Vec<&mut String> = texts
            .iter_mut()
            .enumerate()
            .filter(|(k, _)| *k == i || !is_skipped_role(&page.lines[*k].role))
            .map(|(_, s)| s)
            .collect();
        fix_quotes(&mut refs);
    }
    texts.swap_remove(i)
}

/// 〝〟と引用符を同じに見る（ルビの自動挿入で「まだ手を入れていない行」かを見るため）。
/// 引用符を〝〟にしたあとの英字・数字のそろえ直し（fix_page_quotes）も同じに見る
pub fn same_as_ocr(text: &str, ocr: &str) -> bool {
    let n = |s: &str| s.replace(['"', '“', '”', '〟'], "〝");
    let (text, ocr) = (n(text), fix_line(&n(&clean_text(ocr))));
    // 行をまたいで割れた二倍ダーシ（fix_split_dashes）で、行の端の「――」を「―」にした行も同じに見る
    text == ocr || (edge_dashes(&text) != edge_dashes(&ocr) && fix_line(&text) == ocr)
}

/// 行の頭と終わりの「―」の字数
fn edge_dashes(s: &str) -> (usize, usize) {
    let n = |it: &mut dyn Iterator<Item = char>| it.take_while(|&c| c == '―').count();
    (n(&mut s.chars()), n(&mut s.chars().rev()))
}

/// 行をまたいで割れた二倍ダーシ：行の終わりと、つながる次の行の頭
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitDash {
    pub line: usize,
    pub next: usize,
    /// 今の字数（line の終わり・next の頭）。1字ずつが正しい形
    pub tail: usize,
    pub head: usize,
}

/// 印刷の「――」が行末で割れ、前の行の終わりと次の行の頭に1字ずつある所を探す。
/// OCR はどちらも1字に読むので、fix_width で両方が「――」になり、つなぐと4字になってしまう。
/// つながる行（joins）で、OCR の原文がどちらも1字、今の字数がどちらも1〜2字のものだけ。
/// 段落の切れ目をはさむもの（「…だった――」⏎「――そうか」）は、それぞれ二倍ダーシなので見ない
pub fn split_dashes(page: &Page) -> Vec<SplitDash> {
    let one = |it: &mut dyn Iterator<Item = char>| it.take_while(|&c| DASHES.contains(c)).count() == 1;
    let idx: Vec<usize> = (0..page.lines.len())
        .filter(|&i| !is_skipped_role(&page.lines[i].role) && !page.lines[i].text.trim().is_empty())
        .collect();
    let mut out = Vec::new();
    for w in idx.windows(2) {
        let (a, b) = (&page.lines[w[0]], &page.lines[w[1]]);
        if a.joins != Some(true) || a.role != b.role || a.role == "割注" {
            continue;
        }
        let (tail, head) = (edge_dashes(&a.text).1, edge_dashes(&b.text).0);
        if (1..=2).contains(&tail)
            && (1..=2).contains(&head)
            && one(&mut a.ocr.trim().chars().rev())
            && one(&mut b.ocr.trim().chars())
        {
            out.push(SplitDash { line: w[0], next: w[1], tail, head });
        }
    }
    out
}

/// 割れた二倍ダーシの1か所を、1字ずつ（「―」⏎「―」）にする
pub fn fix_split_dash(page: &mut Page, d: SplitDash) {
    if d.tail == 2 {
        page.lines[d.line].text.pop();
    }
    if d.head == 2 {
        page.lines[d.next].text.remove(0);
    }
}

/// 割れた二倍ダーシを全部直す（取り込みのときと、未確認のページを開いたとき）
fn fix_split_dashes(page: &mut Page) {
    for d in split_dashes(page) {
        fix_split_dash(page, d);
    }
}

/// 縦中横（［＃縦中横］…［＃縦中横終わり］）の外だけに f を当てる。中の字（21、!? など）は半角のまま
pub fn outside_tcy(s: &str, f: impl Fn(&str) -> String) -> String {
    const OPEN: &str = "［＃縦中横］";
    const CLOSE: &str = "［＃縦中横終わり］";
    if !s.contains(OPEN) {
        return f(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut rest = s;
    while let Some(i) = rest.find(OPEN) {
        out.push_str(&f(&rest[..i]));
        let after = &rest[i..];
        let j = after.find(CLOSE).map_or(after.len(), |j| j + CLOSE.len());
        out.push_str(&after[..j]);
        rest = &after[j..];
    }
    out.push_str(&f(rest));
    out
}

/// 日本語の行の文字の全角化（fix_width・fix_alpha・fix_marks）を、縦中横の外に当てる。
/// 未確認のページを開いたとき（fill_width）と、校正の「取り込みの規則」（proof.rs）で使う
pub fn fix_line(s: &str) -> String {
    outside_tcy(s, |x| fix_marks(&fix_alpha(&fix_width(x))))
}

/// 括弧だけの行（割注のあとの「)」など）は、行の中に日本語がなくて fix_width で全角にならないので、
/// 前の行の終わりか次の行の頭が日本語の文字なら全角にする
pub fn fix_lone_parens(texts: &mut [&mut String]) {
    for i in 0..texts.len() {
        let t = texts[i].trim();
        if t.is_empty() || !t.chars().all(|c| c == '(' || c == ')' || c.is_whitespace()) {
            continue;
        }
        let ja = |c: Option<char>| c.map_or(false, |c| !c.is_ascii() && !c.is_whitespace());
        let prev = i.checked_sub(1).and_then(|k| texts[k].trim_end().chars().last());
        let next = texts.get(i + 1).and_then(|n| n.trim_start().chars().next());
        if ja(prev) || ja(next) {
            *texts[i] = texts[i].replace('(', "（").replace(')', "）");
        }
    }
}

/// ページの行の引用符を〝〟にし（fix_quotes）、変わった行の英字・数字をそろえ直す
/// （「"ON"」の ON は、引用符が半角のうちは英文の中に見えて全角にならないため）
fn fix_page_quotes(texts: &mut [&mut String]) {
    let before: Vec<String> = texts.iter().map(|t| t.to_string()).collect();
    fix_lone_parens(texts);
    fix_quotes(texts);
    for (t, b) in texts.iter_mut().zip(before) {
        if **t != b {
            **t = fix_line(t);
        }
    }
}

/// 未確認のページの行に fix_line・fix_quotes を当てる（2026-11-13。それより前に取り込んだページ用）。
/// 確認済みのページは触らない。何か変えたら true（ファイルには次に保存したときに書かれる）
pub fn fill_width(page: &mut Page) -> bool {
    if page.status == "確認済み" {
        return false;
    }
    let before: Vec<String> = page.lines.iter().map(|l| l.text.clone()).collect();
    for l in page.lines.iter_mut() {
        l.text = fix_line(&l.text);
    }
    let mut texts: Vec<&mut String> =
        page.lines.iter_mut().filter(|l| !is_skipped_role(&l.role)).map(|l| &mut l.text).collect();
    fix_page_quotes(&mut texts);
    // fix_line は1字の「―」を「――」にするので、割れた二倍ダーシは最後に1字ずつへ戻す
    fix_split_dashes(page);
    page.lines.iter().zip(before).any(|(l, b)| l.text != b)
}

/// 取り込み時の文字の整え：
/// - 日本語の行の半角の括弧・ダッシュを全角にする（fix_width）。大文字の英字の語も全角に（fix_alpha。最後に）
/// - 日本語の文字（非ASCII）に隣接する半角スペースを除く（「、 」「 「」など）
/// - 半角の ? ! を全角にする（「,」は本によって意味が違うので残す）
/// - 数字・記号の全角、感嘆符・疑問符の後ろの全角の空白、三点リーダー（fix_marks。最後に）
pub fn clean_text(s: &str) -> String {
    let chars: Vec<char> = fix_width(s)
        .chars()
        .map(|c| match c {
            '?' => '？',
            '!' => '！',
            _ => c,
        })
        .collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' ' {
            let prev = out.chars().last();
            let next = chars[i + 1..].iter().find(|&&n| n != ' ').copied();
            let near_ja = prev.map_or(true, |p| !p.is_ascii()) || next.map_or(true, |n| !n.is_ascii());
            if near_ja || prev == Some(' ') {
                continue;
            }
        }
        out.push(c);
    }
    fix_marks(&fix_alpha(out.trim()))
}

pub(crate) const OPEN_BRACKETS: &str = "「『（【〔〈《［｛“‘";
pub(crate) const CLOSERS: &str = "。」』）】〕〉》］｝！？”’";

fn is_vertical(b: &[i32; 4]) -> bool {
    b[3] >= b[2]
}

fn median(mut v: Vec<i32>) -> i32 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[v.len() / 2]
}

/// 縦書きの行を「段」ごとに分ける。同じ TEXTBLOCK 内で、上下の範囲が重なる行を同じ段とする。
fn group_columns(lines: &[RawLine]) -> Vec<Vec<usize>> {
    let mut groups: Vec<(Option<usize>, i32, i32, Vec<usize>)> = Vec::new();
    for (i, rl) in lines.iter().enumerate() {
        let b = rl.line.bbox;
        // 割注の行は細く短いので、段の範囲・字の大きさの計算に入れない
        if !is_vertical(&b) || rl.line.role == "割注" {
            continue;
        }
        let (top, bottom) = (b[1], b[1] + b[3]);
        let mut found = None;
        for (gi, g) in groups.iter().enumerate() {
            if g.0 != rl.block {
                continue;
            }
            let overlap = bottom.min(g.2) - top.max(g.1);
            let shorter = (bottom - top).min(g.2 - g.1).max(1);
            if overlap as f32 > shorter as f32 * 0.3 {
                found = Some(gi);
                break;
            }
        }
        match found {
            Some(gi) => {
                let g = &mut groups[gi];
                g.1 = g.1.min(top);
                g.2 = g.2.max(bottom);
                g.3.push(i);
            }
            None => groups.push((rl.block, top, bottom, vec![i])),
        }
    }
    groups.into_iter().map(|g| g.3).collect()
}

pub fn convert_xml(xml: &str, image_name: &str) -> Result<Page, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("XMLの読み込みに失敗: {e}"))?;
    let page = doc
        .descendants()
        .find(|n| n.has_tag_name("PAGE"))
        .ok_or("PAGE要素がありません")?;
    let size = [attr_i(&page, "WIDTH"), attr_i(&page, "HEIGHT")];

    // TEXTBLOCK に番号を振る
    let blocks: Vec<roxmltree::NodeId> = page
        .descendants()
        .filter(|n| n.has_tag_name("TEXTBLOCK"))
        .map(|n| n.id())
        .collect();

    let mut raw: Vec<RawLine> = Vec::new();
    let mut marks: Vec<Mark> = Vec::new();

    for (seq, n) in page.descendants().filter(|n| n.has_tag_name("LINE")).enumerate() {
        let s = n.attribute("STRING").unwrap_or("").to_string();
        let text = clean_text(&s);
        let block = n
            .ancestors()
            .find(|a| a.has_tag_name("TEXTBLOCK"))
            .and_then(|a| blocks.iter().position(|id| *id == a.id()));
        raw.push(RawLine {
            line: Line {
                bbox: bbox_of(&n),
                ocr: s,
                text,
                conf: attr_f(&n, "CONF"),
                role: line_role(n.attribute("TYPE").unwrap_or("")).to_string(),
                indent: false,
                ruby: false,
                rubies: Vec::new(),
                joins: None,
                flag: None,
                cands: None,
                hand: false,
                blank: 0,
            },
            order: n
                .attribute("ORDER")
                .and_then(|v| v.trim().parse::<i64>().ok())
                .unwrap_or(i64::MAX),
            seq,
            block,
        });
    }

    for n in page.descendants().filter(|n| n.has_tag_name("BLOCK")) {
        let t = n.attribute("TYPE").unwrap_or("その他").to_string();
        marks.push(Mark { bbox: bbox_of(&n), role: t });
    }

    // 読み順（ORDER は飛び番なので並べ替えにだけ使う）
    raw.sort_by_key(|r| (r.order, r.seq));
    // 割注の行が、その上の本文の行より前に読まれていれば後ろへ移す
    let items: Vec<([i32; 4], &str)> = raw.iter().map(|r| (r.line.bbox, r.line.role.as_str())).collect();
    if let Some(ord) = warichu_order(&items) {
        let mut old: Vec<Option<RawLine>> = raw.into_iter().map(Some).collect();
        raw = ord.iter().map(|&k| old[k].take().unwrap()).collect();
    }

    let columns = group_columns(&raw);
    // 行番号 → (段の上端, 段の下端, 字の大きさ)
    let mut col_info: Vec<Option<(i32, i32, i32)>> = vec![None; raw.len()];
    for col in &columns {
        let top = col.iter().map(|&i| raw[i].line.bbox[1]).min().unwrap_or(0);
        let bottom = col
            .iter()
            .map(|&i| raw[i].line.bbox[1] + raw[i].line.bbox[3])
            .max()
            .unwrap_or(0);
        let ch = median(col.iter().map(|&i| raw[i].line.bbox[2]).collect()).max(1);
        for &i in col {
            col_info[i] = Some((top, bottom, ch));
        }
    }

    // indent（段落の頭）
    for col in &columns {
        for (k, &i) in col.iter().enumerate() {
            let (top, bottom, ch) = col_info[i].unwrap();
            let b = raw[i].line.bbox;
            let off = (b[1] - top) as f32 / ch as f32;
            let starts_open = raw[i].line.text.chars().next().map_or(false, |c| OPEN_BRACKETS.contains(c));
            // 前の行（同じ段で読み順が一つ前）が途中で終わっているか
            let prev_short = if k > 0 {
                let p = raw[col[k - 1]].line.bbox;
                ((bottom - (p[1] + p[3])) as f32 / ch as f32) > 1.5
            } else {
                false
            };
            raw[i].line.indent = off >= 0.7 || (starts_open && (off >= 0.25 || prev_short));
        }
    }

    // ruby：縦書きのルビは親文字の右側にある。ルビの左端が行の右端のすぐそばで、上下が重なれば true
    for m in marks.iter().filter(|m| m.role == "ルビ") {
        let rb = m.bbox;
        let mut best: Option<(usize, i32)> = None;
        for (i, rl) in raw.iter().enumerate() {
            let b = rl.line.bbox;
            if !is_vertical(&b) || rl.line.role == "割注" || rb[2] as f32 > b[2] as f32 * 0.8 {
                continue;
            }
            let right = b[0] + b[2];
            let gap = (rb[0] - right).abs();
            if gap as f32 > b[2] as f32 * 0.4 {
                continue;
            }
            let overlap = (b[1] + b[3]).min(rb[1] + rb[3]) - b[1].max(rb[1]);
            if overlap <= 0 {
                continue;
            }
            if best.map_or(true, |(_, g)| gap < g) {
                best = Some((i, gap));
            }
        }
        if let Some((i, _)) = best {
            raw[i].line.ruby = true;
        }
    }

    // continues：最後の本文行が段の下端まで届いていて、句点や閉じ括弧で終わっていなければ true。
    // 最後が割注の行なら、その前の本文行の段で判定する（割注の行は段に入れていないため）
    let continues = raw
        .iter()
        .enumerate()
        .rev()
        .find(|(_, r)| (r.line.role == "本文" || r.line.role == "割注") && is_vertical(&r.line.bbox))
        .map_or(false, |(i, r)| {
            let info = col_info[i].or_else(|| (0..i).rev().find_map(|k| col_info[k]));
            let Some((_, bottom, ch)) = info else { return false };
            let b = r.line.bbox;
            let ends_closed = r.line.text.chars().last().map_or(true, |c| CLOSERS.contains(c));
            !ends_closed && ((bottom - (b[1] + b[3])) as f32) <= ch as f32 * 1.2
        });

    let blocks: Vec<Option<usize>> = raw.iter().map(|r| r.block).collect();
    let mut lines: Vec<Line> = raw.into_iter().map(|r| r.line).collect();
    {
        let mut texts: Vec<&mut String> =
            lines.iter_mut().filter(|l| !is_skipped_role(&l.role)).map(|l| &mut l.text).collect();
        fix_page_quotes(&mut texts);
    }
    // 割注のすぐ後の本文（同じ列の下の部分）は、段の途中から始まるが段落の頭ではない
    for i in 0..lines.len() {
        if after_warichu(&lines, i) {
            lines[i].indent = false;
        }
    }
    let joins = auto_joins(&lines, &blocks);
    for (l, j) in lines.iter_mut().zip(joins) {
        l.joins = Some(j);
    }
    // 空行（段階10②）：行の間がふつうよりはっきり空いていれば、その後ろに空行を付ける（段落の終わりになる）
    let blanks = auto_blanks(&lines, &blocks, &marks);
    for (l, b) in lines.iter_mut().zip(blanks) {
        if b > 0 {
            l.blank = b;
            l.joins = Some(false);
        }
    }
    let mut page = Page {
        image: image_name.to_string(),
        size,
        status: "未確認".to_string(),
        lines,
        marks,
        continues,
        ruby_read: false,
        wari_read: true,
        wari_order: true,
        edited_at: None,
        edited_by: None,
        reocr: None,
        blank_read: true,
        rules_seen: Vec::new(),
        proof_ok: Vec::new(),
        picture: false,
    };
    sync_last_join(&mut page);
    fix_split_dashes(&mut page);
    Ok(page)
}

// ───────── 行の「つながる」スイッチ（joins、段階4） ─────────

/// 役割「無視」（図の中の字・扉の飾りなど、本文に入れない行）
pub const IGNORED: &str = "無視";

/// 書き出しで除く行（柱・ノンブル・無視）
pub fn is_skipped_role(role: &str) -> bool {
    role == "柱" || role == "ノンブル" || role == IGNORED
}

/// ページの最後の行（柱・ノンブルを除く）。この行の joins は continues と同じ意味
pub fn last_text_line(lines: &[Line]) -> Option<usize> {
    lines.iter().rposition(|l| !is_skipped_role(&l.role))
}

/// 最後の行の joins を continues にそろえる
pub fn sync_last_join(page: &mut Page) {
    if let Some(i) = last_text_line(&page.lines) {
        page.lines[i].joins = Some(page.continues);
    }
}

/// 行を段ごとに分ける（縦書きと横書きを別々に）。縦書きは上下、横書きは左右の範囲が重なる行を同じ段とする。
/// blocks は行ごとの TEXTBLOCK の番号（取り込み時だけ分かる。既存のページでは全部 None）
fn columns_by_box(lines: &[Line], blocks: &[Option<usize>]) -> Vec<Option<(usize, i32, i32, i32)>> {
    // 行番号 → (段の番号, 段の始まり, 段の終わり, 字の大きさ)。縦書きなら上端・下端・行幅の中央値
    let mut info = vec![None; lines.len()];
    let mut gid = 0;
    for vertical in [true, false] {
        let span = |b: &[i32; 4]| if vertical { (b[1], b[1] + b[3]) } else { (b[0], b[0] + b[2]) };
        let mut groups: Vec<(Option<usize>, i32, i32, Vec<usize>)> = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if is_vertical(&l.bbox) != vertical || is_skipped_role(&l.role) || l.role == "割注" {
                continue;
            }
            let block = blocks.get(i).copied().flatten();
            let (s, e) = span(&l.bbox);
            let found = groups.iter().position(|g| {
                let overlap = e.min(g.2) - s.max(g.1);
                let shorter = (e - s).min(g.2 - g.1).max(1);
                g.0 == block && overlap as f32 > shorter as f32 * 0.3
            });
            match found {
                Some(gi) => {
                    let g = &mut groups[gi];
                    g.1 = g.1.min(s);
                    g.2 = g.2.max(e);
                    g.3.push(i);
                }
                None => groups.push((block, s, e, vec![i])),
            }
        }
        for g in groups {
            let ch = median(
                g.3.iter()
                    .map(|&i| if vertical { lines[i].bbox[2] } else { lines[i].bbox[3] })
                    .collect(),
            )
            .max(1);
            for &i in &g.3 {
                info[i] = Some((gid, g.1, g.2, ch));
            }
            gid += 1;
        }
    }
    info
}

/// 割注の行の前の行（柱・ノンブルを除く）の番号
fn prev_text_line(lines: &[Line], i: usize) -> Option<usize> {
    (0..i).rev().find(|&k| !is_skipped_role(&lines[k].role))
}

/// 2つの枠が、行に直角の方向（縦書きなら左右）で重なるか
fn cross_overlap(a: &[i32; 4], b: &[i32; 4]) -> bool {
    if is_vertical(a) {
        a[0].max(b[0]) < (a[0] + a[2]).min(b[0] + b[2])
    } else {
        a[1].max(b[1]) < (a[1] + a[3]).min(b[1] + b[3])
    }
}

/// 割注のすぐ後に、同じ列の下（横書きなら右）に続く本文の行か（段階7）。
/// 例：「…ABCD(」［割注2行］「)主催」の「)主催」
pub fn after_warichu(lines: &[Line], i: usize) -> bool {
    let l = &lines[i];
    if l.role != "本文" {
        return false;
    }
    let Some(p) = prev_text_line(lines, i) else { return false };
    let w = &lines[p];
    if w.role != "割注" || !cross_overlap(&l.bbox, &w.bbox) {
        return false;
    }
    if is_vertical(&l.bbox) {
        l.bbox[1] >= w.bbox[1]
    } else {
        l.bbox[0] >= w.bbox[0]
    }
}

/// joins の自動判定（仕様書6章）。次の本文行が字下げでなく、この行が段の頭（2字以内）から
/// 段の下端近く（1.2字以内）まで届いていれば true。見出しなど本文以外の行、短く終わる行は false。
/// 次の行が開き括弧で始まり、この行が句点・閉じ括弧で終わるときも false（会話文の始まり）。
/// 同じ段で次の行との間が2.5字より空いているときも false（1行空きの場面転換・扉など）。
/// 割注（段階7）：割注の前の行と割注の行どうしは true。割注の最後の行は、同じ列の下に本文が続けば true、
/// 割注が段の下端近くまで届いていれば（次の列へ続く）true。
/// 最後の行は continues で決まるので、ここでは false にしておく（sync_last_join でそろえる）。
pub fn auto_joins(lines: &[Line], blocks: &[Option<usize>]) -> Vec<bool> {
    let cols = columns_by_box(lines, blocks);
    let mut out = vec![false; lines.len()];
    for i in 0..lines.len() {
        let l = &lines[i];
        if l.role != "本文" && l.role != "割注" {
            continue;
        }
        let Some(n) = (i + 1..lines.len()).find(|&k| !is_skipped_role(&lines[k].role)) else { continue };
        let next = &lines[n];
        if next.role == "割注" {
            // 割注は行の中に入るもの。前の行とも、割注の行どうしもつなぐ
            out[i] = true;
            continue;
        }
        if next.role != "本文" {
            continue;
        }
        let ends_closed = l.text.chars().last().map_or(true, |c| CLOSERS.contains(c));
        let next_open = next.text.chars().next().map_or(false, |c| OPEN_BRACKETS.contains(c));
        if l.role == "割注" {
            if after_warichu(lines, n) {
                out[i] = true;
                continue;
            }
            // 割注で列が終わる：前の本文行の段の下端まで届いていれば、次の列へ続く
            let info = (0..i).rev().find_map(|k| if lines[k].role == "本文" { cols[k] } else { None });
            if let Some((_, _, end, ch)) = info {
                let b = l.bbox;
                let e = if is_vertical(&b) { b[1] + b[3] } else { b[0] + b[2] };
                if (end - e) as f32 <= ch as f32 * 1.2 && !next.indent && !(ends_closed && next_open) {
                    out[i] = true;
                }
            }
            continue;
        }
        if next.indent {
            continue;
        }
        let Some((gid, start, end, ch)) = cols[i] else { continue };
        let b = l.bbox;
        let vertical = is_vertical(&b);
        let (s, e) = if vertical { (b[1], b[1] + b[3]) } else { (b[0], b[0] + b[2]) };
        let ch = ch as f32;
        // 割注の後の部分は段の途中から始まるので、頭の位置は見ない
        if ((s - start) as f32 > ch * 2.0 && !after_warichu(lines, i)) || (end - e) as f32 > ch * 1.2 {
            continue;
        }
        // 同じ段で、次の行との間が空いている（行間の1行分以上）ときは場面の区切りなどとみなす
        if cols[n].map_or(false, |c| c.0 == gid) {
            let nb = next.bbox;
            let gap = if vertical { (b[0] - nb[0]).abs() } else { (nb[1] - b[1]).abs() };
            if gap as f32 > ch * 2.5 {
                continue;
            }
        }
        if ends_closed && next_open {
            continue;
        }
        out[i] = true;
    }
    out
}

// ───────── 空行（blank、段階10②） ─────────

/// 行の中心（行の並ぶ向き。縦書きは x、横書きは y）
fn cross_center(b: &[i32; 4]) -> f32 {
    if is_vertical(b) {
        b[0] as f32 + b[2] as f32 / 2.0
    } else {
        b[1] as f32 + b[3] as f32 / 2.0
    }
}

/// 空行の自動の初期値（段階10②）。同じ段の本文の行どうしで、次の行との間（行の中心どうしの距離）が、
/// ページのふつうの行の間隔（距離の中央値）の1.7倍以上なら、空いた行数を推定する
/// （距離÷間隔を四捨五入して1を引く。1〜3）。間に図版などの読まない領域（ルビを除く）があれば付けない。
/// 行の間隔が3つ以上取れないページでは付けない。ページの境目の空行は分からないので付けない
pub fn auto_blanks(lines: &[Line], blocks: &[Option<usize>], marks: &[Mark]) -> Vec<u8> {
    let cols = columns_by_box(lines, blocks);
    let mut out = vec![0u8; lines.len()];
    // (この行, 次の行, 距離)
    let mut pairs: Vec<(usize, usize, f32)> = Vec::new();
    for i in 0..lines.len() {
        let l = &lines[i];
        if l.role != "本文" {
            continue;
        }
        let Some(n) = (i + 1..lines.len()).find(|&k| !is_skipped_role(&lines[k].role)) else { continue };
        let next = &lines[n];
        if next.role != "本文" || is_vertical(&l.bbox) != is_vertical(&next.bbox) {
            continue;
        }
        let (Some(a), Some(b)) = (cols[i], cols[n]) else { continue };
        if a.0 != b.0 {
            continue;
        }
        let d = if is_vertical(&l.bbox) {
            cross_center(&l.bbox) - cross_center(&next.bbox)
        } else {
            cross_center(&next.bbox) - cross_center(&l.bbox)
        };
        if d > 0.0 {
            pairs.push((i, n, d));
        }
    }
    if pairs.len() < 3 {
        return out;
    }
    let mut ds: Vec<f32> = pairs.iter().map(|p| p.2).collect();
    ds.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pitch = ds[ds.len() / 2];
    if pitch <= 0.0 {
        return out;
    }
    for &(i, n, d) in &pairs {
        if d < pitch * 1.7 {
            continue;
        }
        // 間に読まない領域（図版など。ルビは行の横にあるので除く）があれば、空行ではない
        let (a, b) = (&lines[i].bbox, &lines[n].bbox);
        let (lo, hi) = {
            let (x, y) = (cross_center(a), cross_center(b));
            (x.min(y), x.max(y))
        };
        let blocked = marks.iter().any(|m| {
            if m.role == "ルビ" {
                return false;
            }
            let c = cross_center(&m.bbox);
            let along = if is_vertical(a) {
                m.bbox[1] < a[1].max(b[1]) + a[3].max(b[3]) && m.bbox[1] + m.bbox[3] > a[1].min(b[1])
            } else {
                m.bbox[0] < a[0].max(b[0]) + a[2].max(b[2]) && m.bbox[0] + m.bbox[2] > a[0].min(b[0])
            };
            c > lo && c < hi && along
        });
        if blocked {
            continue;
        }
        let k = ((d / pitch).round() as i32 - 1).clamp(1, 3);
        out[i] = k as u8;
    }
    out
}

/// それより前に取り込んだページに、空行の自動の初期値を一度だけ付ける（段階10②。印 blank_read）。
/// 未確認のページだけ。すでに改行になっている行（joins が false）にだけ付け、つなぐにした行は変えない。
/// 付けたら true（ファイルには次に保存したときに書かれる）
pub fn fill_blanks(page: &mut Page) -> bool {
    if page.blank_read {
        return false;
    }
    page.blank_read = true;
    if page.status == "確認済み" {
        return false;
    }
    let auto = auto_blanks(&page.lines, &vec![None; page.lines.len()], &page.marks);
    let last = last_text_line(&page.lines);
    let mut changed = false;
    for (k, (l, b)) in page.lines.iter_mut().zip(auto).enumerate() {
        if b > 0 && l.blank == 0 && l.joins == Some(false) && Some(k) != last {
            l.blank = b;
            changed = true;
        }
    }
    changed
}

/// 空行を付けた行は段落の終わりにする（joins を false に。最後の行なら continues も false に）
pub fn sync_blanks(page: &mut Page) {
    let last = last_text_line(&page.lines);
    for (k, l) in page.lines.iter_mut().enumerate() {
        if l.blank > 0 && !is_skipped_role(&l.role) {
            if Some(k) == last {
                page.continues = false;
            }
            l.joins = Some(false);
        }
    }
}

/// joins のない行（段階3までに作ったページ）を自動判定で補う。text・indent は変えない。
/// 補ったら true（ファイルには、次に保存したときに書かれる）
pub fn fill_joins(page: &mut Page) -> bool {
    if page.lines.iter().all(|l| l.joins.is_some()) {
        return false;
    }
    let auto = auto_joins(&page.lines, &vec![None; page.lines.len()]);
    for (l, j) in page.lines.iter_mut().zip(auto) {
        if l.joins.is_none() {
            l.joins = Some(j);
        }
    }
    sync_last_join(page);
    true
}

/// 段階6までに作ったページで、OCRが割注と判定した行（取り込み時は「その他」にしていた）を
/// 役割「割注」にする（段階7）。xml は ocr/NNNN.xml の中身。
/// 枠が一致し、役割が「その他」のままの行だけを変える（手で役割を変えた行は触らない）。
/// 変えた行の前後の joins と、割注の後の本文の indent を自動判定で直す。何か変えたら true
pub fn fill_warichu(page: &mut Page, xml: Option<&str>) -> bool {
    if page.wari_read {
        return false;
    }
    page.wari_read = true;
    let Some(xml) = xml else { return false };
    if !page.lines.iter().any(|l| l.role == "その他") {
        return false;
    }
    let Ok(doc) = roxmltree::Document::parse(xml) else { return false };
    let boxes: Vec<[i32; 4]> = doc
        .descendants()
        .filter(|n| n.has_tag_name("LINE") && n.attribute("TYPE") == Some("割注"))
        .map(|n| bbox_of(&n))
        .collect();
    let mut changed = Vec::new();
    for (i, l) in page.lines.iter_mut().enumerate() {
        if l.role == "その他" && boxes.contains(&l.bbox) {
            l.role = "割注".into();
            changed.push(i);
        }
    }
    if changed.is_empty() {
        return false;
    }
    let auto = auto_joins(&page.lines, &vec![None; page.lines.len()]);
    let n = page.lines.len();
    for &i in &changed {
        // 割注の行・その前の行・後の本文の行
        let prev = prev_text_line(&page.lines, i);
        let next = (i + 1..n).find(|&k| !is_skipped_role(&page.lines[k].role));
        for k in [Some(i), prev, next].into_iter().flatten() {
            page.lines[k].joins = Some(auto[k]);
        }
        if let Some(k) = next {
            if after_warichu(&page.lines, k) {
                page.lines[k].indent = false;
            }
        }
    }
    sync_last_join(page);
    true
}

/// 割注の行の読み順を直す並び（2026-11-13）。OCR は、割注の右の行を、その上にある本文の行
/// （同じ列で、下端が割注の上端のすぐ上）より前に並べることがある（実際の本で見つかった）。
/// そういう割注の行を、その本文の行のすぐ後ろ（すでにある割注のうち右の行の後ろ）へ移す。
/// items は行ごとの（枠, 役割）。移すものがなければ None、あれば新しい並び（元の番号の列）
pub fn warichu_order(items: &[([i32; 4], &str)]) -> Option<Vec<usize>> {
    let is_main = |r: &str| r == "本文" || r == "見出し";
    let mut ord: Vec<usize> = (0..items.len()).collect();
    let mut moved = false;
    for w in 0..items.len() {
        let (wb, wr) = items[w];
        if wr != "割注" {
            continue;
        }
        // 同じ列（割注が本文の行の左右の範囲に収まる）で、下端が割注の上端のすぐ上にある本文の行
        let host = (0..items.len())
            .filter(|&k| is_main(items[k].1) && is_vertical(&items[k].0))
            .filter_map(|k| {
                let b = items[k].0;
                let tol = b[2] / 2;
                let inside = wb[0] >= b[0] - tol && wb[0] + wb[2] <= b[0] + b[2] + tol;
                let gap = (wb[1] - (b[1] + b[3])).abs();
                (inside && wb[1] > b[1] && gap <= b[2]).then_some((k, gap))
            })
            .min_by_key(|&(_, g)| g)
            .map(|(k, _)| k);
        let Some(m) = host else { continue };
        let pw = ord.iter().position(|&k| k == w).unwrap();
        let pm = ord.iter().position(|&k| k == m).unwrap();
        if pm < pw {
            continue;
        }
        ord.remove(pw);
        // w を抜いたので m は pm - 1 にずれていて、そのすぐ後ろは pm
        let mut p = pm;
        while p < ord.len() && items[ord[p]].1 == "割注" && items[ord[p]].0[0] > wb[0] {
            p += 1;
        }
        ord.insert(p, w);
        moved = true;
    }
    moved.then_some(ord)
}

/// 取り込み済みのページの割注の行の位置を直す（warichu_order。一度だけ）。
/// 移した行と、その前後（移す前と後）の行の joins を自動判定で直す。何か移したら true
pub fn fix_warichu_order(page: &mut Page) -> bool {
    if page.wari_order {
        return false;
    }
    page.wari_order = true;
    let items: Vec<([i32; 4], &str)> = page.lines.iter().map(|l| (l.bbox, l.role.as_str())).collect();
    let Some(ord) = warichu_order(&items) else { return false };
    let n = page.lines.len();
    // 直す行（元の番号）：移した行・その前後
    let mut touch = Vec::new();
    for (newi, &k) in ord.iter().enumerate() {
        if newi != k {
            touch.push(k);
            if k > 0 {
                touch.push(k - 1);
            }
            if newi > 0 {
                touch.push(ord[newi - 1]);
            }
            if newi + 1 < n {
                touch.push(ord[newi + 1]);
            }
        }
    }
    let mut old: Vec<Option<Line>> = std::mem::take(&mut page.lines).into_iter().map(Some).collect();
    page.lines = ord.iter().map(|&k| old[k].take().unwrap()).collect();
    let auto = auto_joins(&page.lines, &vec![None; n]);
    for k in touch {
        let i = ord.iter().position(|&o| o == k).unwrap();
        page.lines[i].joins = Some(auto[i]);
    }
    for i in 0..n {
        if after_warichu(&page.lines, i) {
            page.lines[i].indent = false;
        }
    }
    sync_last_join(page);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample(name: &str) -> Option<String> {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../検証").join(name);
        std::fs::read_to_string(p).ok()
    }

    fn vline(x: i32, t: &str) -> Line {
        Line {
            bbox: [x, 100, 30, 800],
            ocr: t.into(),
            text: t.into(),
            conf: 0.9,
            role: "本文".into(),
            indent: false,
            ruby: false,
            rubies: Vec::new(),
            joins: Some(false),
            flag: None,
            cands: None,
            hand: false,
            blank: 0,
        }
    }

    /// 空行の推定（段階10②）：行の間隔 50px のページで、100px 空けば1行、150px なら2行。上限3。
    /// 間に図版があれば付けない
    #[test]
    fn blanks_auto() {
        let xs = [900, 850, 800, 700, 650, 500, 450, 400, 50];
        let lines: Vec<Line> = xs.iter().map(|&x| vline(x, "文")).collect();
        let none = vec![None; lines.len()];
        assert_eq!(auto_blanks(&lines, &none, &[]), vec![0, 0, 1, 0, 2, 0, 0, 3, 0]);
        // 700 と 650 の間ではなく、650 と 500 の間に図版
        let fig = Mark { bbox: [540, 300, 60, 200], role: "図版".into() };
        let ruby = Mark { bbox: [535, 300, 10, 100], role: "ルビ".into() };
        assert_eq!(auto_blanks(&lines, &none, &[fig])[4], 0);
        assert_eq!(auto_blanks(&lines, &none, &[ruby])[4], 2);
        // 行の間隔が足りないページでは付けない
        assert_eq!(auto_blanks(&lines[..3], &none[..3], &[]), vec![0, 0, 0]);
        // 見出しの前は付けない
        let mut l2 = lines.clone();
        l2[3].role = "見出し".into();
        assert_eq!(auto_blanks(&l2, &none, &[])[2], 0);
    }

    /// それより前に取り込んだページ：未確認で、改行の行にだけ一度付ける
    #[test]
    fn blanks_fill() {
        let mut lines: Vec<Line> = [900, 850, 800, 700, 650, 600].iter().map(|&x| vline(x, "文")).collect();
        lines[2].joins = Some(true); // つなぐにした行は変えない
        let mut page = Page {
            image: "x".into(),
            size: [1000, 1000],
            status: "確認済み".into(),
            lines: lines.clone(),
            marks: vec![],
            continues: false,
            ruby_read: true,
            wari_read: true,
            wari_order: true,
            edited_at: None,
            edited_by: None,
            reocr: None,
            blank_read: false,
            rules_seen: Vec::new(),
            proof_ok: Vec::new(),
            picture: false,
        };
        assert!(!fill_blanks(&mut page) && page.blank_read && page.lines.iter().all(|l| l.blank == 0));
        page.status = "未確認".into();
        page.blank_read = false;
        assert!(!fill_blanks(&mut page)); // 700 の前の行は「つなぐ」
        page.lines[2].joins = Some(false);
        page.blank_read = false;
        assert!(fill_blanks(&mut page) && page.lines[2].blank == 1);
        page.lines[2].blank = 0;
        assert!(!fill_blanks(&mut page)); // 二度は付けない
        // 空行を付けた行は段落の終わり。最後の行なら次のページに続かない
        page.lines[1].joins = Some(true);
        page.lines[1].blank = 2;
        page.continues = true;
        page.lines[5].blank = 1;
        sync_blanks(&mut page);
        assert_eq!(page.lines[1].joins, Some(false));
        assert!(!page.continues);
    }

    #[test]
    fn clean() {
        assert_eq!(clean_text("言って、 死体は。 これ"), "言って、死体は。これ");
        assert_eq!(clean_text("「暮枝村?」"), "「暮枝村？」");
        assert_eq!(clean_text("ABC DEF"), "ABC DEF");
        assert_eq!(clean_text("みんなが 「最強」 と"), "みんなが「最強」と");
        assert_eq!(clean_text("なく, 世界"), "なく,世界");
    }

    /// 割注の右の行「原題…」が、上の本文の行より前に読まれていた（実際の本で見つかった並びを、作った文で再現）
    #[test]
    fn warichu_order_before_body() {
        let ln = |b: [i32; 4], t: &str, r: &str| Line {
            bbox: b,
            ocr: t.into(),
            text: t.into(),
            conf: 0.9,
            role: r.into(),
            indent: false,
            ruby: false,
            rubies: Vec::new(),
            joins: Some(false),
            flag: None,
            cands: None,
            hand: false,
            blank: 0,
        };
        let mut page = Page {
            image: "x.jpg".into(),
            size: [900, 1450],
            status: "未確認".into(),
            lines: vec![
                ln([638, 128, 31, 1206], "と、旅の話を読むと", "本文"),
                ln([606, 1041, 21, 294], "原題Long Road, Short Night", "割注"),
                ln([585, 127, 42, 916], "が、ある日わたしは『星の旅人』（", "本文"),
                ln([583, 1040, 21, 296], "邦題『遠い道のり』東西", "割注"),
                ln([561, 127, 16, 40], "SF", "割注"),
                ln([535, 127, 20, 41], "文庫", "割注"),
                ln([540, 176, 37, 1150], "）という本を見つけ", "本文"),
                ln([488, 134, 45, 446], "っておくと、その頃、『夜の列車（", "本文"),
                ln([511, 580, 21, 143], "原題Night Train,", "割注"),
                ln([488, 581, 20, 93], "Will Run", "割注"),
                ln([489, 723, 43, 612], "）』という古い映画", "本文"),
            ],
            marks: vec![],
            continues: false,
            ruby_read: false,
            wari_read: true,
            wari_order: false,
            edited_at: None,
            edited_by: None,
            reocr: None,
            blank_read: false,
            rules_seen: Vec::new(),
            proof_ok: Vec::new(),
            picture: false,
        };
        assert!(fix_warichu_order(&mut page));
        let order: Vec<String> = page.lines.iter().map(|l| l.text.chars().take(2).collect()).collect();
        assert_eq!(order, ["と、", "が、", "原題", "邦題", "SF", "文庫", "）と", "って", "原題", "Wi", "）』"]);
        // 移す前に割注の前にあった行は、次の本文の行につながる
        assert_eq!(page.lines[0].joins, Some(true));
        // 二度目は何もしない（手で入れ替えた並びを戻さない）
        page.lines.swap(2, 3);
        assert!(!fix_warichu_order(&mut page));
        assert_eq!(page.lines[2].text, "邦題『遠い道のり』東西");
    }

    #[test]
    fn quotes() {
        let mut a = String::from("少女\"おちびさん\"(パトリシア)と\"ママさん");
        let mut b = String::from("\"にも恋をした。“本当”だ");
        let mut c = String::from("He said \"hi\"");
        fix_quotes(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(a, "少女〝おちびさん〟(パトリシア)と〝ママさん");
        assert_eq!(b, "〟にも恋をした。〝本当〟だ");
        assert_eq!(c, "He said \"hi\"");
        let mut d = String::from("「\"あ\"」 \"い\"、");
        fix_quotes(&mut [&mut d]);
        assert_eq!(d, "「〝あ〟」 〝い〟、");
        assert!(same_as_ocr("〝あ〟", "\"あ\""));
        // OCRが開きだけ〝に読んだもの、行頭の閉じ
        let mut e = String::from("例の〝偶然\"話");
        let mut f = String::from("\"に参加しそびれ");
        fix_quotes(&mut [&mut e]);
        fix_quotes(&mut [&mut f]);
        assert_eq!(e, "例の〝偶然〟話");
        assert_eq!(f, "〟に参加しそびれ");
        let mut g = String::from("十一月末、\"妻と過ごすために\"委員会を");
        let mut h = String::from("\"でも、説明するわ\"という");
        fix_quotes(&mut [&mut g]);
        fix_quotes(&mut [&mut h]);
        assert_eq!(g, "十一月末、〝妻と過ごすために〟委員会を");
        assert_eq!(h, "〝でも、説明するわ〟という");
    }

    #[test]
    fn width() {
        assert_eq!(clean_text("彼は(たぶん)そう言った"), "彼は（たぶん）そう言った");
        assert_eq!(clean_text("作家 (SF) だ"), "作家（ＳＦ）だ");
        assert_eq!(clean_text("(一九二二年"), "（一九二二年");
        assert_eq!(clean_text("Middleton (1882-1911) の伝記"), "Middleton (1882-1911)の伝記");
        assert_eq!(clean_text("そして--彼は"), "そして――彼は");
        assert_eq!(clean_text("そして——彼は"), "そして――彼は");
        assert_eq!(clean_text("――ああ"), "――ああ");
        assert_eq!(clean_text("「待て—」"), "「待て――」");
        assert_eq!(clean_text("んです-そ"), "んです――そ");
        assert_eq!(clean_text("―H・Lメンケン"), "――Ｈ・Ｌメンケン");
        assert_eq!(clean_text("J・G・バラードのSF"), "Ｊ・Ｇ・バラードのＳＦ");
        assert_eq!(clean_text("原題Long Road, Short Night"), "原題Long Road, Short Night");
        assert_eq!(clean_text("Mouseketeer (ネズミ銃士)と"), "Mouseketeer（ネズミ銃士）と");
        assert_eq!(clean_text("米ABCで放送"), "米ＡＢＣで放送");
        assert_eq!(clean_text("THE END"), "THE END");
        assert_eq!(clean_text("T-shirt を着た"), "T-shirtを着た");
        assert_eq!(clean_text("コーヒー"), "コーヒー");
        assert_eq!(clean_text("ABC (DEF) - GHI"), "ABC (DEF) - GHI");    }

    #[test]
    fn marks() {
        // 感嘆符・疑問符の後ろの全角の空白
        assert_eq!(clean_text("何だって!そんな"), "何だって！　そんな");
        assert_eq!(clean_text("本当か? いや"), "本当か？　いや");
        assert_eq!(clean_text("「待て!」と"), "「待て！」と");
        assert_eq!(clean_text("まさか!?嘘だ"), "まさか！？　嘘だ");
        assert_eq!(clean_text("ああ!"), "ああ！");
        assert_eq!(clean_text("おい!――"), "おい！――");
        assert_eq!(fix_marks("ええ！　そう"), "ええ！　そう");
        assert_eq!(fix_marks("何？［＃「何」に傍点］"), "何？［＃「何」に傍点］");
        // 数字・記号
        assert_eq!(clean_text("第3章の12人"), "第３章の１２人");
        assert_eq!(clean_text("Middleton (1882-1911) の伝記"), "Middleton (1882-1911)の伝記");
        assert_eq!(clean_text("50%の確率"), "５０％の確率");
        assert_eq!(clean_text("東京~大阪"), "東京〜大阪");
        assert_eq!(clean_text("version 3.1 で"), "version 3.1で");
        // 三点リーダー
        assert_eq!(clean_text("それは…"), "それは……");
        assert_eq!(clean_text("それは……だ"), "それは……だ");
        assert_eq!(clean_text("それは...だ"), "それは……だ");
        assert_eq!(clean_text("Wait..."), "Wait...");
    }

    #[test]
    fn page_056() {
        let Some(x) = sample("056.xml") else { return };
        let p = convert_xml(&x, "0001.jpg").unwrap();
        assert_eq!(p.lines.len(), 18);
        let ind: Vec<usize> = p.lines.iter().enumerate().filter(|(_, l)| l.indent).map(|(i, _)| i).collect();
        assert_eq!(ind, vec![1, 11, 17]);
        assert!(p.lines[3].ruby && p.lines[10].ruby && p.lines[11].ruby);
        assert!(p.continues);
        assert_eq!(p.marks.iter().filter(|m| m.role == "ノンブル").count(), 1);
    }

    #[test]
    fn page_minogyu016() {
        let Some(x) = sample("minogyu016.xml") else { return };
        let p = convert_xml(&x, "0002.jpg").unwrap();
        let t = |s: &str| p.lines.iter().find(|l| l.text.starts_with(s)).unwrap();
        assert!(t("「岐阜県だよ").indent);
        assert!(t("編集長は、でっぷり").indent);
        assert!(!t("て、デスクの").indent);
        assert!(t("天瀬啓介は").ruby);
        assert!(p.continues);
    }

    fn joins_of(p: &Page) -> Vec<usize> {
        p.lines.iter().enumerate().filter(|(_, l)| l.joins == Some(true)).map(|(i, _)| i).collect()
    }

    #[test]
    fn joins_056() {
        let Some(x) = sample("056.xml") else { return };
        let p = convert_xml(&x, "0001.jpg").unwrap();
        // 字下げの行（1・11・17）の前の行と、途中で終わる行（0・10・16）はつながらない。最後の行は continues
        let expect: Vec<usize> = (0..18).filter(|i| ![0, 10, 16].contains(i)).collect();
        assert_eq!(joins_of(&p), expect);
        assert_eq!(p.lines[17].joins, Some(p.continues));
    }

    #[test]
    fn joins_minogyu016() {
        let Some(x) = sample("minogyu016.xml") else { return };
        let p = convert_xml(&x, "0002.jpg").unwrap();
        let j = |s: &str| p.lines.iter().find(|l| l.text.starts_with(s)).unwrap().joins;
        // 二段組の上段の最後から下段の最初へつながる
        assert_eq!(j("編集長は、でっぷり"), Some(true));
        assert_eq!(j("て、デスクの"), Some(false));
        assert_eq!(j("「正確には"), Some(true));
        assert_eq!(j("郡"), Some(false));
        assert_eq!(j("胸元に組み"), Some(true));
    }

    #[test]
    fn fill_old_page() {
        let Some(x) = sample("056.xml") else { return };
        let mut p = convert_xml(&x, "0001.jpg").unwrap();
        let want: Vec<Option<bool>> = p.lines.iter().map(|l| l.joins).collect();
        // 段階3までの形（joins なし）を読み直して補う
        let mut v = serde_json::to_value(&p).unwrap();
        for l in v["lines"].as_array_mut().unwrap() {
            l.as_object_mut().unwrap().remove("joins");
        }
        p = serde_json::from_value(v).unwrap();
        assert!(p.lines.iter().all(|l| l.joins.is_none()));
        assert!(fill_joins(&mut p));
        let got: Vec<Option<bool>> = p.lines.iter().map(|l| l.joins).collect();
        assert_eq!(got, want);
        assert!(!fill_joins(&mut p));
    }

    /// 割注（段階7）：「…ABCD(」＋割注2行＋「)主催」の形（実際の本のOCR結果の並びと位置を、作った文で再現）
    const WARI_XML: &str = r#"<OCRDATASET><PAGE IMAGENAME="x.jpg" WIDTH="900" HEIGHT="1450"><TEXTBLOCK>
<LINE TYPE="本文" X="413" Y="196" WIDTH="29" HEIGHT="1115" CONF="0.9" ORDER="6" STRING="この話を書いたのは、 ある年の作家の集まりに出かけたすぐあとだった。" />
<LINE TYPE="割注" X="389" Y="1125" WIDTH="14" HEIGHT="120" CONF="0.86" ORDER="8" STRING="日本ふしぎ物語" />
<LINE TYPE="本文" X="368" Y="181" WIDTH="34" HEIGHT="943" CONF="0.91" ORDER="7" STRING="そこで見聞きしたことが、小説のあちこちに生かされている。 ABCD(" />
<LINE TYPE="本文" X="368" Y="1249" WIDTH="35" HEIGHT="79" CONF="0.92" ORDER="10" STRING=")主催" />
<LINE TYPE="割注" X="368" Y="1126" WIDTH="16" HEIGHT="121" CONF="0.9" ORDER="9" STRING="作家の会" />
<LINE TYPE="本文" X="330" Y="183" WIDTH="27" HEIGHT="1142" CONF="0.92" ORDER="11" STRING="の集まりが開かれた大きなホテルは、古い劇場と大通りをはさんで向かい合うビルディン" />
<LINE TYPE="本文" X="287" Y="181" WIDTH="28" HEIGHT="1147" CONF="0.94" ORDER="12" STRING="グの中にあった。" />
</TEXTBLOCK></PAGE></OCRDATASET>"#;

    #[test]
    fn warichu_import() {
        let p = convert_xml(WARI_XML, "0001.jpg").unwrap();
        let roles: Vec<&str> = p.lines.iter().map(|l| l.role.as_str()).collect();
        assert_eq!(roles, vec!["本文", "本文", "割注", "割注", "本文", "本文", "本文"]);
        assert_eq!(p.lines[2].text, "日本ふしぎ物語");
        // 割注の後の「)主催」は段落の頭ではなく、前後ともつながる
        assert!(!p.lines[4].indent);
        let joins: Vec<Option<bool>> = p.lines.iter().map(|l| l.joins).collect();
        assert_eq!(joins[1..6], [Some(true), Some(true), Some(true), Some(true), Some(true)]);
        assert!(p.wari_read);
    }

    #[test]
    fn warichu_fill_old_page() {
        let mut p = convert_xml(WARI_XML, "0001.jpg").unwrap();
        let want: Vec<(String, Option<bool>, bool)> = p.lines.iter().map(|l| (l.role.clone(), l.joins, l.indent)).collect();
        // 段階6までの形：割注は「その他」、つながりも自動判定のまま（割注の前後で改行）
        for (i, l) in p.lines.iter_mut().enumerate() {
            if l.role == "割注" {
                l.role = "その他".into();
            }
            if (1..=4).contains(&i) {
                l.joins = Some(false);
            }
        }
        p.lines[4].indent = true;
        p.wari_read = false;
        // XMLがなければ印だけ付けて何もしない
        let mut q = p.clone();
        assert!(!fill_warichu(&mut q, None));
        assert!(q.wari_read && q.lines[2].role == "その他");
        assert!(fill_warichu(&mut p, Some(WARI_XML)));
        let got: Vec<(String, Option<bool>, bool)> = p.lines.iter().map(|l| (l.role.clone(), l.joins, l.indent)).collect();
        assert_eq!(got, want);
        assert!(!fill_warichu(&mut p, Some(WARI_XML)));
    }

    /// TB_BOOK の ocr/*.xml を変換し直して pages/*.json に書く（取り込みの確かめ用。手で直したページも上書きする）
    /// `TB_BOOK=<本のフォルダのコピー> cargo test convert_e2e -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn convert_e2e() {
        let dir = PathBuf::from(std::env::var("TB_BOOK").expect("TB_BOOK"));
        for e in std::fs::read_dir(dir.join("ocr")).unwrap().flatten() {
            let path = e.path();
            if path.extension().map_or(true, |x| x != "xml") {
                continue;
            }
            let id = path.file_stem().unwrap().to_string_lossy().to_string();
            let p = convert_xml(&std::fs::read_to_string(&path).unwrap(), &format!("{id}.jpg")).unwrap();
            std::fs::write(dir.join("pages").join(format!("{id}.json")), serde_json::to_string_pretty(&p).unwrap()).unwrap();
            println!("{id}: {}行", p.lines.len());
        }
    }

    #[test]
    fn tcy_and_quotes() {
        // 縦中横の中は半角のまま（外は全角にする）
        assert_eq!(fix_line("第3章［＃縦中横］21［＃縦中横終わり］日"), "第３章［＃縦中横］21［＃縦中横終わり］日");
        assert_eq!(fix_line("あ［＃縦中横］!?［＃縦中横終わり］い"), "あ［＃縦中横］!?［＃縦中横終わり］い");
        // 引用符を〝〟にしたら、中の大文字の英字も全角に
        let mut a = "スイッチが\"ON\"になった".to_string();
        fix_page_quotes(&mut [&mut a]);
        assert_eq!(a, "スイッチが〝ＯＮ〟になった");
        assert!(same_as_ocr(&a, "スイッチが\"ON\"になった"));
        // ！？のあとの引用符は閉じ。空白を入れず、後ろの引用符の向きもずれない
        let mut a = fix_line("\"でしょうか?\"聞かれた人が\"チャーチル\"と答えた");
        fix_page_quotes(&mut [&mut a]);
        assert_eq!(a, "〝でしょうか？〟聞かれた人が〝チャーチル〟と答えた");
        let mut a = "〝ない！　\"と言った".to_string();
        fix_page_quotes(&mut [&mut a]);
        assert_eq!(a, "〝ない！　〟と言った");
        // 割注のあとの括弧だけの行も全角に
        let (mut a, mut b, mut c) = ("すること（".to_string(), "歌詞より".to_string(), ")".to_string());
        fix_page_quotes(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(c, "）");
        let mut d = ")".to_string();
        fix_page_quotes(&mut [&mut d]);
        assert_eq!(d, ")");
    }

    /// 行をまたいで割れた二倍ダーシを1字ずつにした行も「まだ手を入れていない行」に見る（ルビの自動挿入のため）
    #[test]
    fn split_dash_same_as_ocr() {
        assert!(same_as_ocr("話をして―", "話をして-"));
        assert!(same_as_ocr("―そう", "-そう"));
        assert!(same_as_ocr("話をして――", "話をして-"));
        assert!(!same_as_ocr("話をした―", "話をして-"));
    }
}
