//! ルビの割り当てと本文への挿入（段階3）。読み取り（read_ruby.py を動かす）は Mac 側の ruby_read.rs
//!
//! NDLOCR-Lite の ocr.py はルビの位置だけを出して文字は読まない。そこで scripts/read_ruby.py が
//! ルビの領域を切り抜いて同じ認識モデルに通し、読んだ文字を返す。ここではそれを
//! - どの行のルビか（縦書きのルビは行の右側）
//! - どの文字に付くか（ルビの上下の範囲に中心がある漢字）
//! に割り当て、行の rubies に記録する。かなだけのルビで親文字が漢字なら、text に
//! 青空文庫形式（親文字《ルビ》）で入れる（まだ手を入れていない行だけ）。

use crate::convert::{clean_text, Page, Ruby};
use serde::Deserialize;

/// read_ruby.py の1区切り
#[derive(Debug, Clone, Deserialize)]
pub struct Segment {
    #[serde(rename = "box")]
    pub bbox: [i32; 4],
    pub text: String,
}

pub fn is_kanji(c: char) -> bool {
    matches!(c,
        '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{2FFFF}' | '々' | '〆' | '〇' | 'ヶ')
}

/// 異体字セレクタ（IVS など）。漢字のすぐ後ろに付いて、その漢字の一部になる
pub fn is_variation(c: char) -> bool {
    matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}') // ー・ も含む
}

/// 縦書きの行の、ルビが付く行の番号（ルビの左端が行の右端のすぐそばで、上下が重なる）
fn owner_line(page: &Page, rb: &[i32; 4]) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (i, l) in page.lines.iter().enumerate() {
        let b = l.bbox;
        if b[3] < b[2] || rb[2] as f32 > b[2] as f32 * 0.8 {
            continue;
        }
        let gap = (rb[0] - (b[0] + b[2])).abs();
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
    best.map(|(i, _)| i)
}

/// 行のテキストのうち、ルビ（上下 y0..y1）が付く文字の範囲 (開始, 文字数) を推定する
fn base_range(text: &[char], line_box: &[i32; 4], y0: i32, y1: i32) -> Option<(usize, usize)> {
    let n = text.len();
    if n == 0 {
        return None;
    }
    let pitch = line_box[3] as f32 / n as f32;
    let center = |i: usize| line_box[1] as f32 + (i as f32 + 0.5) * pitch;
    let mut cand: Vec<usize> = (0..n).filter(|&i| (y0 as f32..=y1 as f32).contains(&center(i))).collect();
    let mid = (y0 + y1) as f32 / 2.0;
    let nearest = (0..n).min_by(|&a, &b| (center(a) - mid).abs().total_cmp(&(center(b) - mid).abs()))?;
    if cand.is_empty() {
        cand.push(nearest);
    }
    // 候補の中で漢字が続く部分を親文字とする（一番長いもの。同じなら中心に近いもの）
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &i in &cand {
        if !is_kanji(text[i]) {
            continue;
        }
        match runs.last_mut() {
            Some((s, len)) if *s + *len == i => *len += 1,
            _ => runs.push((i, 1)),
        }
    }
    if runs.is_empty() {
        // 少しずれていることがあるので、すぐ外側の漢字も見る
        let lo = cand[0].saturating_sub(1);
        let hi = (cand[cand.len() - 1] + 1).min(n - 1);
        for i in [lo, hi] {
            if is_kanji(text[i]) {
                return Some((i, 1));
            }
        }
        return Some((cand[0], cand.len()));
    }
    let dist = |(s, len): (usize, usize)| (center(s) + (len as f32 - 1.0) * pitch / 2.0 - mid).abs();
    runs.into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(dist(*b).total_cmp(&dist(*a))))
}

/// 青空文庫形式の注記。前の文字が漢字なら区切りの ｜ を付ける
pub fn notation(prev: Option<char>, base: &str, ruby: &str) -> String {
    let need_bar = prev.map_or(false, |c| is_kanji(c) || is_variation(c)) || !base.chars().all(is_kanji);
    format!("{}{}《{}》", if need_bar { "｜" } else { "" }, base, ruby)
}

/// 読んだルビを行に割り当てる。auto_insert なら、手を入れていない行の text に注記を入れる。
/// 戻り値：(割り当てたルビの数, text に入れた数)
pub fn apply(page: &mut Page, segs: &[Segment], auto_insert: bool) -> (usize, usize) {
    for l in page.lines.iter_mut() {
        l.rubies.clear();
    }
    let mut assigned = 0;
    for s in segs {
        // かなを含まない読み（数字や記号の誤検出）は捨てる
        if !s.text.chars().any(is_kana) {
            continue;
        }
        let Some(li) = owner_line(page, &s.bbox) else { continue };
        let line = &mut page.lines[li];
        // 位置は OCR の原文を整えたもので数える（text は手で直されていることがある）
        let chars: Vec<char> = clean_text(&line.ocr).chars().collect();
        let Some((at, len)) = base_range(&chars, &line.bbox, s.bbox[1], s.bbox[1] + s.bbox[3]) else { continue };
        line.rubies.push(Ruby {
            bbox: s.bbox,
            text: s.text.clone(),
            base: chars[at..at + len].iter().collect(),
            at,
        });
        line.ruby = true;
        assigned += 1;
    }
    let mut inserted = 0;
    for line in page.lines.iter_mut() {
        line.rubies.sort_by_key(|r| r.at);
        if !auto_insert || !crate::convert::same_as_ocr(&line.text, &line.ocr) || line.text.contains('《') {
            continue;
        }
        let mut chars: Vec<char> = line.text.chars().collect();
        // at は OCR の原文を整えたもので数えている。行の頭が割れた二倍ダーシの「―」
        // （convert::fix_split_dashes）なら、原文の「――」より1字短い
        let shift = usize::from(clean_text(&line.ocr).starts_with("――") && !line.text.starts_with("――"));
        // 後ろから入れると、前の位置がずれない
        let mut last_start = usize::MAX;
        for r in line.rubies.iter().rev() {
            let Some(at) = r.at.checked_sub(shift) else { continue };
            let blen = r.base.chars().count();
            let ok = r.text.chars().all(is_kana)
                && r.base.chars().all(is_kanji)
                && at + blen <= chars.len()
                && at + blen <= last_start
                && chars[at..at + blen].iter().collect::<String>() == r.base;
            if !ok {
                continue;
            }
            let prev = if at > 0 { Some(chars[at - 1]) } else { None };
            let note: Vec<char> = notation(prev, &r.base, &r.text).chars().collect();
            chars.splice(at..at + blen, note);
            last_start = at;
            inserted += 1;
        }
        line.text = chars.into_iter().collect();
    }
    page.ruby_read = true;
    (assigned, inserted)
}

/// 読み直しの候補などの文字列に、その行の読み取ったルビ（rubies）を入れる（2026-11-18）。
/// 親文字の位置は、候補の字数で行の長さを割って、ルビの上下の位置から推定し直す（apply と同じ）。
/// かなだけのルビで親文字が漢字のものだけ。すでに《》があれば何もしない
pub fn with_rubies(line: &crate::convert::Line, text: &str) -> String {
    if line.rubies.is_empty() || text.contains('《') {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    let mut spots: Vec<(usize, usize, String)> = Vec::new();
    for r in &line.rubies {
        if !r.text.chars().all(is_kana) {
            continue;
        }
        let Some((at, len)) = base_range(&chars, &line.bbox, r.bbox[1], r.bbox[1] + r.bbox[3]) else { continue };
        if !chars[at..at + len].iter().all(|&c| is_kanji(c)) {
            continue;
        }
        spots.push((at, len, r.text.clone()));
    }
    // 後ろから入れると、前の位置がずれない（重なるものは後ろを優先して前を捨てる）
    spots.sort_by_key(|s| s.0);
    let mut last_start = usize::MAX;
    for (at, len, reading) in spots.into_iter().rev() {
        if at + len > last_start {
            continue;
        }
        let prev = if at > 0 { Some(chars[at - 1]) } else { None };
        let base: String = chars[at..at + len].iter().collect();
        let note: Vec<char> = notation(prev, &base, &reading).chars().collect();
        chars.splice(at..at + len, note);
        last_start = at;
    }
    chars.into_iter().collect()
}

/// ルビの注記（｜と《読み》）を除く（手で足した枠の OCR の原文に、ルビを入れた候補を書かないため）
pub fn strip_ruby(text: &str) -> String {
    let mut out = String::new();
    let mut in_ruby = false;
    for c in text.chars() {
        match c {
            '《' => in_ruby = true,
            '》' => in_ruby = false,
            '｜' => {}
            _ if !in_ruby => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::convert_xml;

    fn seg(x: i32, y: i32, w: i32, h: i32, t: &str) -> Segment {
        Segment { bbox: [x, y, w, h], text: t.into() }
    }

    /// 読み直しの候補にルビを入れ直す（2026-11-18）
    #[test]
    fn rubies_into_candidate() {
        let mut line: crate::convert::Line = serde_json::from_str(
            r#"{"box":[100,100,30,600],"ocr":"","text":"","conf":0.9,"role":"本文","indent":false,"ruby":true}"#,
        )
        .unwrap();
        // 10字の行の3〜4字目（y 220〜340）に「がんか」
        line.rubies = vec![Ruby { bbox: [131, 220, 14, 120], text: "がんか".into(), base: "眼窩".into(), at: 2 }];
        assert_eq!(with_rubies(&line, "その眼窩は暗く深かった"), "その眼窩《がんか》は暗く深かった");
        assert_eq!(with_rubies(&line, "その眼窩《がんか》は暗く深かった"), "その眼窩《がんか》は暗く深かった");
        assert_eq!(with_rubies(&line, "そのがんかは暗く深かった"), "そのがんかは暗く深かった"); // 親文字が漢字でない
        assert_eq!(strip_ruby("その｜眼窩《がんか》は"), "その眼窩は");
    }

    #[test]
    fn notation_bar() {
        assert_eq!(notation(Some('\u{E0100}'), "城", "じょう"), "｜城《じょう》"); // 前の漢字が異体字つき
        assert_eq!(notation(Some('る'), "夥", "おびただ"), "夥《おびただ》");
        assert_eq!(notation(Some('死'), "体", "からだ"), "｜体《からだ》");
        assert_eq!(notation(None, "ABC", "えーびーしー"), "｜ABC《えーびーしー》");
    }

    /// 056.jpg（検証/056.xml）で read_ruby.py が返した値を使う
    #[test]
    fn page_056() {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../検証/056.xml");
        let Ok(x) = std::fs::read_to_string(p) else { return };
        let mut page = convert_xml(&x, "0004.jpg").unwrap();
        let segs = vec![
            seg(870, 442, 17, 64, "おびただ"),
            seg(870, 675, 17, 48, "さえぎ"),
            seg(497, 438, 15, 48, "がんか"),
            seg(497, 739, 15, 47, "ざんし"),
            seg(443, 939, 14, 31, "もろ"),
            seg(604, 1409, 12, 80, "ミイラ"),
            seg(123, 1429, 14, 15, "十一"),
        ];
        let (a, ins) = apply(&mut page, &segs, true);
        assert_eq!(a, 6);
        let all: String = page.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        for want in ["夥《おびただ》しい", "遮《さえぎ》られ", "眼窩《がんか》", "残滓《ざんし》", "脆《もろ》い", "木乃伊《ミイラ》"] {
            assert!(all.contains(want), "{want} がない\n{all}");
        }
        assert_eq!(ins, 6);
        // ocr は変わらない
        assert!(page.lines.iter().all(|l| !l.ocr.contains('《')));
        // 2回目は既に入っているので入れない
        let (_, ins2) = apply(&mut page, &segs, true);
        assert_eq!(ins2, 0);
    }

    /// 行の頭が割れた二倍ダーシの「―」でも、ルビは親文字の所に入る
    #[test]
    fn ruby_after_split_dash() {
        let mut page: Page = serde_json::from_str(
            r#"{"image":"x","size":[600,1000],"status":"未確認","continues":false,"marks":[],"lines":[
               {"box":[130,100,30,600],"ocr":"話をして-","text":"話をして-","conf":0.9,"role":"本文","indent":false,"ruby":false,"joins":true},
               {"box":[100,100,30,600],"ocr":"-眼窩は暗い","text":"-眼窩は暗い","conf":0.9,"role":"本文","indent":false,"ruby":true,"joins":false}]}"#,
        )
        .unwrap();
        crate::convert::fill_width(&mut page);
        assert_eq!(page.lines[1].text, "―眼窩は暗い");
        // 「――眼窩は暗い」の7字で割ると、眼窩は3〜4字目（y 271〜443）
        assert_eq!(apply(&mut page, &[seg(131, 280, 14, 150, "がんか")], true), (1, 1));
        assert_eq!(page.lines[1].text, "―眼窩《がんか》は暗い");
    }
}
