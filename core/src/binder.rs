//! 結合と書き出し（段階4、仕様書5.3・6章）
//! 柱・ノンブル・無視の行と画像のページを除き、行の joins とページの continues で行・ページをつなぎ、
//! 段落の頭（indent）に全角スペースを入れて、青空文庫形式のテキストにする。

use crate::convert::{fill_joins, is_skipped_role, last_text_line, Page};
use crate::library::{read_page_full, read_page_text};
use crate::project::{Book, PageEntry};
use crate::ruby::{is_kanji, is_variation};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// 段落の頭に全角スペースを入れない文字（会話文などの開き括弧）
const NO_SPACE_OPENERS: &str = "「『（【〔〈《［｛“‘";

/// 字下げの段落でも、頭に全角スペースを入れないか。頭の注記（［＃傍点］など）の後ろの、最初の文字で決める
/// （開き括弧か、もう全角スペースがあるとき。注記だけの行にも入れない）
fn no_space_head(text: &str) -> bool {
    let mut rest = text;
    while let Some((_, r)) = rest.strip_prefix("［＃").and_then(|r| r.split_once('］')) {
        rest = r;
    }
    rest.chars().next().map_or(true, |c| c == '　' || NO_SPACE_OPENERS.contains(c))
}

/// 段落の一片（どのページの文か）
#[derive(Debug, Clone, Serialize)]
pub struct Piece {
    /// ページ一覧での番号（0から）
    pub page: usize,
    /// そのページの何行目か（文字のないページの印では None）
    pub line: Option<usize>,
    pub text: String,
    /// ここからそのページが始まる（通し読みの境目の印）
    pub page_start: bool,
}

/// 段落（書き出しでは1行になる）
#[derive(Debug, Clone, Serialize)]
pub struct Para {
    /// 最初の行の役割：本文 ／ 見出し ／ その他。ページの印だけの段落は "なし"、
    /// 一行で置く注記（改ページなど）だけの段落は "注記"
    pub kind: String,
    pub pieces: Vec<Piece>,
    /// この段落のあとの空行の数（段階10②。行の blank）
    #[serde(skip_serializing_if = "is_zero")]
    pub blank: u8,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

impl Para {
    pub fn text(&self) -> String {
        self.pieces.iter().map(|p| p.text.as_str()).collect()
    }
}

#[derive(Debug, Serialize)]
pub struct BookText {
    pub title: String,
    pub author: String,
    pub paras: Vec<Para>,
    pub pages: usize,
    /// 未確認のページ数（OCRの済んだページのうち）
    pub unchecked: usize,
    /// OCRがまだのページ数
    pub not_ready: usize,
}

/// 次の片が「漢字《》」で始まり、前の文が漢字で終わるときは、つないだときにルビの範囲が
/// 前の行の漢字まで広がらないよう「｜」を付ける（例：「郡」＋「洞戸《ほらど》」）
#[cfg(test)]
fn guard_ruby(prev_last: Option<char>, text: &str) -> String {
    guard_ruby_open(prev_last, false, text)
}

/// 段落のここまでに、まだ《読み》で閉じていない「｜」があるか（｜親文字 が行をまたいでいるとき。2026-11-18）
fn bar_open(pieces: &[Piece]) -> bool {
    let t: String = pieces.iter().map(|p| p.text.as_str()).collect();
    match (t.rfind('｜'), t.rfind('《')) {
        (Some(b), Some(r)) => b > r,
        (Some(_), None) => true,
        _ => false,
    }
}

/// open_bar：前の行から「｜親文字」が続いているなら、ルビの範囲を区切る「｜」は足さない
fn guard_ruby_open(prev_last: Option<char>, open_bar: bool, text: &str) -> String {
    let Some(p) = prev_last else { return text.to_string() };
    // 行をまたいで「！」「？」のあとに文が続くときは全角の空白を入れる（2026-11-13）
    if text.chars().next().map_or(false, |n| crate::convert::space_after_bang(p, n)) {
        return format!("　{text}");
    }
    if !(is_kanji(p) || is_variation(p)) || open_bar {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let run = chars.iter().take_while(|&&c| is_kanji(c) || is_variation(c)).count();
    if run > 0 && is_kanji(chars[0]) && chars.get(run) == Some(&'《') {
        format!("｜{text}")
    } else {
        text.to_string()
    }
}

// ───────── 注記（段階5） ─────────

/// 全角・半角の数字だけか
fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || ('０'..='９').contains(&c))
}

/// 一行で置く注記（改ページ・区切り線・図・章扉・範囲の始まりと終わりなど）。
/// 行の途中にあっても、書き出しでは前後で改行して1行にする（SoraEPUB でも単独行で指定する。05_SoraEPUB注記連携仕様.md）
pub fn is_standalone_note(body: &str) -> bool {
    matches!(body, "改ページ" | "改丁" | "改段" | "改見開き" | "目次" | "ページの左右中央")
        || body.starts_with("区切り線")
        || body.starts_with("ここから")
        || (body.starts_with("ここで") && body.ends_with("終わり"))
        || body.starts_with("章扉（")
        || body.starts_with("章：")
        || ((body.starts_with("図（") || body.starts_with("挿絵（")) && (body.contains("入る") || body.ends_with('）')))
}

/// 行頭に置く段落の注記（字下げ・地付き・字上げ・中央揃え）。
/// この行から新しい段落にし、字下げの全角空白は入れない
pub fn is_para_head_note(body: &str) -> bool {
    if body == "地付き" || body == "中央揃え" || body == "地付き揃え" {
        return true;
    }
    // 地付き揃え、○字詰め（2026-11-17）
    if let Some(n) = body.strip_prefix("地付き揃え、").and_then(|b| b.strip_suffix("字詰め")) {
        return is_digits(n);
    }
    let b = body.strip_prefix("天から").unwrap_or(body);
    if let Some(n) = b.strip_suffix("字下げ") {
        return is_digits(n);
    }
    if let Some(n) = body.strip_prefix("地から").and_then(|b| b.strip_suffix("字上げ")) {
        return is_digits(n);
    }
    false
}

/// テキストが段落の注記で始まるか
pub(crate) fn starts_with_para_head(text: &str) -> bool {
    head_note(text).map_or(false, is_para_head_note)
}

/// テキストの頭の注記の中身（［＃…］の …）
fn head_note(text: &str) -> Option<&str> {
    text.strip_prefix("［＃").and_then(|r| r.split_once('］')).map(|(body, _)| body)
}

/// 地付き・字上げ（地寄せ）の注記か。行の途中に置くと「文字列の末尾」の形になる（段階7、15章）
pub fn is_end_note(body: &str) -> bool {
    body == "地付き" || body.strip_prefix("地から").and_then(|b| b.strip_suffix("字上げ")).map_or(false, is_digits)
}

/// 種類と長さのない［＃区切り線］（前の版で入れたもの）は、SoraEPUB が読める形にして書き出す
const HR_NOTE: &str = "［＃区切り線、実線、１０字］";

/// 1行のテキストを、本文と一行で置く注記に分ける（(注記か, 文字列)）。外字の ※［＃…］ は本文のまま
fn split_notes(text: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut buf = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("［＃") {
        let after = &rest[i + "［＃".len()..];
        let Some(j) = after.find('］') else { break };
        let body = &after[..j];
        let gaiji = rest[..i].ends_with('※');
        let end = i + "［＃".len() + j + '］'.len_utf8();
        if !gaiji && is_standalone_note(body) {
            buf.push_str(&rest[..i]);
            if !buf.trim().is_empty() {
                out.push((false, std::mem::take(&mut buf)));
            }
            buf.clear();
            let note = if body == "区切り線" { HR_NOTE } else { &rest[i..end] };
            out.push((true, note.to_string()));
        } else {
            buf.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    buf.push_str(rest);
    if !buf.trim().is_empty() {
        out.push((false, buf));
    }
    out
}

/// 見出しの段落が、すでに見出しの注記を持っているか（二重に囲まないため）
fn has_heading_note(t: &str) -> bool {
    t.contains("見出し］") || t.contains("見出し終わり］")
}

// ───────── 結合 ─────────

// ───────── 割注（段階7） ─────────

pub const WARI_OPEN: &str = "［＃割り注］";
pub const WARI_CLOSE: &str = "［＃割り注終わり］";
/// 割注の中の改行（右の行と左の行の境目）
pub const WARI_BREAK: &str = "［＃改行］";

/// 組み立て中の割注（役割「割注」の行の続き）
struct Wari {
    /// 最初の行のページと枠
    page: usize,
    first: [i32; 4],
    /// どの行も最初の行と同じ列にあるか（列やページをまたいでいないか）
    single: bool,
    /// 最初の行の左（横書きなら下）に並ぶ最初の行の片の番号。ここに［＃改行］を入れる
    split: Option<usize>,
}

impl Wari {
    /// 行の枠 b は、最初の行と同じ列か（縦書きなら上下が重なる）、その左（下）の行か
    fn place(&self, b: &[i32; 4]) -> (bool, bool) {
        let f = &self.first;
        if f[3] >= f[2] {
            let same = f[1].max(b[1]) < (f[1] + f[3]).min(b[1] + b[3]);
            let left = b[0] + b[2] / 2 < f[0]; // 中心が最初の行の左端より左
            (same, left)
        } else {
            let same = f[0].max(b[0]) < (f[0] + f[2]).min(b[0] + b[2]);
            let below = b[1] + b[3] / 2 > f[1] + f[3];
            (same, below)
        }
    }
}

/// 結合の途中経過
struct Builder {
    paras: Vec<Para>,
    cur: Option<Para>,
    wari: Option<Wari>,
    /// 段落の途中にはさまった画像のページの印。文を切らないように、その段落を閉じたあとに置く
    held: Vec<Para>,
    unchecked: usize,
    not_ready: usize,
}

impl Builder {
    fn new() -> Self {
        Builder { paras: Vec::new(), cur: None, wari: None, held: Vec::new(), unchecked: 0, not_ready: 0 }
    }

    fn close(&mut self) {
        self.close_blank(0);
    }

    /// 段落を閉じ、そのあとに空行を blank の数だけ置く（段階10②）。閉じる段落がなければ
    /// （行が一行で置く注記だけだったときなど）、直前の段落のあとに置く
    fn close_blank(&mut self, blank: u8) {
        self.end_wari();
        match self.cur.take() {
            Some(mut p) => {
                p.blank = blank;
                self.paras.push(p);
                self.paras.append(&mut self.held);
            }
            None if blank > 0 => {
                if let Some(p) = self.paras.iter_mut().rev().find(|p| !p.text().is_empty()) {
                    p.blank = p.blank.max(blank);
                }
            }
            None => {}
        }
    }

    /// 役割「割注」の行を、いまの段落に足す。続く割注の行はまとめて1つの割注
    /// （［＃割り注］右の行［＃改行］左の行［＃割り注終わり］）にする。
    /// 割注が1つの列に収まっていれば、最初の行の左に並ぶ最初の行の前に［＃改行］を入れる
    /// （左の行が2つに分かれて検出されても正しく入る）。列やページをまたいだ割注には入れない
    /// （表示する側が半分で折る）
    fn add_wari(&mut self, pi: usize, k: usize, bbox: [i32; 4], text: &str, page_start: bool) {
        let para = self.cur.get_or_insert_with(|| Para { kind: "本文".into(), pieces: Vec::new(), blank: 0 });
        match self.wari.as_mut() {
            None => {
                para.pieces.push(Piece { page: pi, line: Some(k), text: format!("{WARI_OPEN}{text}"), page_start });
                self.wari = Some(Wari { page: pi, first: bbox, single: true, split: None });
            }
            Some(w) => {
                let prev_last = para.pieces.iter().rev().find_map(|p| p.text.chars().last());
                let open = bar_open(&para.pieces);
                para.pieces.push(Piece { page: pi, line: Some(k), text: guard_ruby_open(prev_last, open, text), page_start });
                let (same, left) = w.place(&bbox);
                if w.page != pi || !same {
                    w.single = false;
                } else if left && w.split.is_none() {
                    w.split = Some(para.pieces.len() - 1);
                }
            }
        }
    }

    /// 組み立て中の割注を閉じる
    fn end_wari(&mut self) {
        let Some(w) = self.wari.take() else { return };
        let Some(para) = self.cur.as_mut() else { return };
        if let (true, Some(i)) = (w.single, w.split) {
            para.pieces[i].text.insert_str(0, WARI_BREAK);
        }
        if let Some(p) = para.pieces.iter_mut().rev().find(|p| !p.text.is_empty()) {
            p.text.push_str(WARI_CLOSE);
        }
    }

    /// 画像のページ：文字の代わりに、［＃図（元のファイル名）入る］の印を1行置く（SoraEPUB の図の注記と同じ形）
    fn add_picture(&mut self, pi: usize, name: &str) {
        let open = self.cur.is_some();
        let note = Para {
            kind: "注記".into(),
            pieces: vec![Piece { page: pi, line: None, text: format!("［＃図（{name}）入る］"), page_start: !open }],
            blank: 0,
        };
        match self.cur.as_mut() {
            // 前のページの文が次のページへ続いている：ここには境目の印だけ
            Some(p) => {
                p.pieces.push(Piece { page: pi, line: None, text: String::new(), page_start: true });
                self.held.push(note);
            }
            None => self.paras.push(note),
        }
    }

    /// 本の1ページを足す
    fn add_entry(&mut self, pi: usize, entry: &PageEntry, page: Option<&Page>) {
        match page {
            Some(p) if p.picture => {
                self.unchecked += usize::from(p.status != "確認済み");
                self.add_picture(pi, &entry.original);
            }
            _ => self.add_page(pi, page),
        }
    }

    /// 1ページ分の文字を足す（page が None なら未OCR）
    fn add_page(&mut self, pi: usize, page: Option<&Page>) {
        let mut page_start = true;
        match page {
            None => self.not_ready += 1,
            Some(page) => {
                if page.status != "確認済み" {
                    self.unchecked += 1;
                }
                let last = last_text_line(&page.lines);
                for (k, l) in page.lines.iter().enumerate() {
                    if is_skipped_role(&l.role) {
                        continue;
                    }
                    // 割注は行の中に入るもの。割注の前の行と割注の行どうしは、joins に関わらずつなぐ
                    let next_wari = page.lines[k + 1..]
                        .iter()
                        .find(|x| !is_skipped_role(&x.role))
                        .map_or(false, |x| x.role == "割注");
                    let joined = if next_wari {
                        true
                    } else if Some(k) == last {
                        page.continues
                    } else {
                        l.joins.unwrap_or(false)
                    };
                    let text = l.text.trim();
                    if l.role == "割注" {
                        if !text.is_empty() {
                            self.add_wari(pi, k, l.bbox, text, page_start);
                            page_start = false;
                        }
                        if (!text.is_empty() || Some(k) == last) && !joined {
                            self.close_blank(l.blank);
                        }
                        continue;
                    }
                    if !text.is_empty() {
                        self.end_wari();
                    }
                    let mut line_head = true; // この行の本文の最初の部分か（字下げは行頭にだけ効く）
                    for (is_note, seg) in split_notes(text) {
                        if is_note {
                            // 一行で置く注記：前後で段落を切る
                            self.close();
                            self.paras.push(Para {
                                kind: "注記".into(),
                                pieces: vec![Piece { page: pi, line: Some(k), text: seg, page_start }],
                                blank: 0,
                            });
                            page_start = false;
                            continue;
                        }
                        let seg = if line_head { seg } else { seg.trim_start().to_string() };
                        let mut para_head = starts_with_para_head(&seg);
                        // 地付き・字上げで始まる行に、前の行が「つなぐ」でつながっているときは、新しい段落にせず
                        // 前の行の末尾に続ける（「文字列の末尾」の地付き・字上げ。署名・日付など。段階7）
                        if para_head
                            && head_note(&seg).map_or(false, is_end_note)
                            && self.cur.as_ref().map_or(false, |p| p.kind == l.role && p.pieces.iter().any(|x| !x.text.is_empty()))
                        {
                            para_head = false;
                        }
                        // 役割の違う行とはつながない（前のページの続きが次のページの見出しに入り込まないように）。
                        // 字下げ・地付きなどの注記で始まる行も新しい段落にする
                        if para_head || self.cur.as_ref().map_or(false, |p| p.kind != l.role) {
                            self.close();
                        }
                        let para = self.cur.get_or_insert_with(|| Para { kind: l.role.clone(), pieces: Vec::new(), blank: 0 });
                        let t = if para.pieces.iter().all(|p| p.text.is_empty()) {
                            // 段落の頭
                            if l.role == "本文" && l.indent && line_head && !para_head && !no_space_head(&seg) {
                                format!("　{seg}")
                            } else {
                                seg
                            }
                        } else {
                            let prev_last = para.pieces.iter().rev().find_map(|p| p.text.chars().last());
                            guard_ruby_open(prev_last, bar_open(&para.pieces), &seg)
                        };
                        para.pieces.push(Piece { page: pi, line: Some(k), text: t, page_start });
                        page_start = false;
                        line_head = false;
                    }
                    // 文字を消した行（誤検出など）は、つながりにも影響させない。ただし最後の行は continues に従う
                    if (!text.is_empty() || Some(k) == last) && !joined {
                        self.close_blank(l.blank);
                    }
                }
            }
        }
        if page_start {
            // 文字のないページ（図版・白ページ・未OCR）も、境目の印は出す
            let piece = Piece { page: pi, line: None, text: String::new(), page_start: true };
            match self.cur.as_mut() {
                Some(p) => p.pieces.push(piece),
                None => self.paras.push(Para { kind: "なし".into(), pieces: vec![piece], blank: 0 }),
            }
        }
    }

    fn finish(mut self) -> (Vec<Para>, usize, usize) {
        self.end_wari();
        self.close();
        (self.paras, self.unchecked, self.not_ready)
    }
}

/// ページを読む（joins のない古いページは補う）
fn read_filled(book: &Book, id: &str) -> Option<Page> {
    read_page_text(book, id).ok().map(|mut p| {
        fill_joins(&mut p);
        p
    })
}

/// 1冊分を段落に組み立てる
pub fn build_book(book: &Book) -> BookText {
    let mut b = Builder::new();
    for (pi, entry) in book.project.pages.iter().enumerate() {
        b.add_entry(pi, entry, read_filled(book, &entry.id).as_ref());
    }
    let (paras, unchecked, not_ready) = b.finish();
    BookText {
        title: book.project.title.clone(),
        author: book.project.author.clone(),
        paras,
        pages: book.project.pages.len(),
        unchecked,
        not_ready,
    }
}

// ───────── ページのプレビュー（段階5） ─────────

#[derive(Debug, Serialize)]
pub struct PagePreview {
    /// このページを含む段落と、その前後の1段落ずつ（前後のページとのつながりを見るため）
    pub paras: Vec<Para>,
}

fn has_text(p: &Page) -> bool {
    p.lines.iter().any(|l| !is_skipped_role(&l.role) && !l.text.trim().is_empty())
}

/// 対照編集で直している途中のページ（edit）を、前後のページとつないで段落にする。
/// 前後は文字のあるページまで（最大3ページ）さかのぼる・先へ進む
pub fn page_preview(dir: &Path, index: usize, edit: crate::library::PageEdit) -> Result<PagePreview, String> {
    let book = Book::open(dir)?;
    let entries = &book.project.pages;
    let entry = entries.get(index).ok_or_else(|| format!("ページ {} がありません", index + 1))?;
    let mut page = read_page_full(&book, &entry.id)?;
    crate::library::apply_edit(&mut page, edit)?;
    page.drop_picture_text();

    let mut pages: Vec<(usize, Option<Page>)> = Vec::new();
    for k in (index.saturating_sub(3)..index).rev() {
        let p = read_filled(&book, &entries[k].id);
        let stop = p.as_ref().map_or(false, has_text);
        pages.insert(0, (k, p));
        if stop {
            break;
        }
    }
    pages.push((index, Some(page)));
    for k in index + 1..(index + 4).min(entries.len()) {
        let p = read_filled(&book, &entries[k].id);
        let stop = p.as_ref().map_or(false, has_text);
        pages.push((k, p));
        if stop {
            break;
        }
    }
    let mut b = Builder::new();
    for (k, p) in &pages {
        b.add_entry(*k, &entries[*k], p.as_ref());
    }
    let (paras, _, _) = b.finish();
    let (from, to) = trim_range(&paras, index);
    if from > to {
        return Ok(PagePreview { paras: Vec::new() });
    }
    // 前のページから続いている範囲の注記（［＃ここから２字下げ］など）を、先頭に「続き」の段落として置く
    // （2026-11-18。表示するページより前で開いて、まだ閉じていない範囲も、プレビューに効かせるため）
    let mut stack: Vec<String> = Vec::new();
    let start_page = pages.first().map_or(index, |p| p.0);
    for e in &entries[..start_page] {
        // 範囲の注記のないページは、中身を組み立てずに飛ばす（本の後ろのページほど、読むページが多いため）
        let raw = std::fs::read_to_string(book.pages_dir().join(format!("{}.json", e.id))).unwrap_or_default();
        if !raw.contains("［＃ここ") {
            continue;
        }
        if let Ok(p) = serde_json::from_str::<Page>(&raw) {
            for l in p.used_lines().iter().filter(|l| !crate::convert::is_skipped_role(&l.role)) {
                carry_ranges(&l.text, &mut stack);
            }
        }
    }
    for p in &paras[..from] {
        carry_ranges(&p.text(), &mut stack);
    }
    let mut out: Vec<Para> = stack
        .into_iter()
        .map(|note| Para {
            kind: "続き".into(),
            pieces: vec![Piece { page: start_page, line: None, text: note, page_start: false }],
            blank: 0,
        })
        .collect();
    out.extend(paras.into_iter().skip(from).take(to - from + 1));
    Ok(PagePreview { paras: out })
}

/// 文字列の中の範囲の注記で、開いている範囲（［＃ここから…］）の積み重ねを進める。［＃ここで…終わり］で1つ閉じる
fn carry_ranges(text: &str, stack: &mut Vec<String>) {
    let mut rest = text;
    while let Some(i) = rest.find("［＃") {
        let after = &rest[i..];
        let Some(j) = after.find('］') else { break };
        let note = &after[..j + '］'.len_utf8()];
        let body = &note["［＃".len()..note.len() - '］'.len_utf8()];
        if body.starts_with("ここから") {
            stack.push(note.to_string());
        } else if body.starts_with("ここで") && body.ends_with("終わり") {
            stack.pop();
        }
        rest = &after[j + '］'.len_utf8()..];
    }
}

/// このページを含む段落と、前後1段落ずつの範囲（[from, to]。なければ from > to）
fn trim_range(paras: &[Para], index: usize) -> (usize, usize) {
    let has = |p: &Para| p.pieces.iter().any(|x| x.page == index);
    let (Some(first), Some(last)) = (paras.iter().position(has), paras.iter().rposition(has)) else {
        return (1, 0);
    };
    // 前後の段落は、文字のあるものを1つずつ
    let before = paras[..first].iter().rposition(|p| !p.text().is_empty());
    let after = paras[last + 1..].iter().position(|p| !p.text().is_empty()).map(|i| i + last + 1);
    (before.unwrap_or(first), after.unwrap_or(last))
}

/// 青空文庫形式（SoraEPUB で開く形）のテキストにする。
/// 1行目に書名、2行目に著者（あれば）、空行のあとに本文。見出しは［＃中見出し］…［＃中見出し終わり］
pub fn to_aozora(bt: &BookText) -> String {
    let mut out = String::new();
    out.push_str(bt.title.trim());
    out.push('\n');
    if !bt.author.trim().is_empty() {
        out.push_str(bt.author.trim());
        out.push('\n');
    }
    out.push('\n');
    let blank_before = |out: &mut String| {
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
    };
    for p in &bt.paras {
        let t = p.text();
        if t.is_empty() {
            continue;
        }
        if p.kind == "見出し" {
            blank_before(&mut out);
            if has_heading_note(&t) {
                out.push_str(&format!("{t}\n\n"));
            } else {
                out.push_str(&format!("［＃中見出し］{t}［＃中見出し終わり］\n\n"));
            }
            // 見出しのあとの空行（1行）と重なるときは、多いほうだけ（段階10②）
            for _ in 1..p.blank {
                out.push('\n');
            }
        } else {
            out.push_str(&t);
            out.push('\n');
            // 段落のあとの空行（段階10②）。次の見出しの前の空行と重なっても、blank_before は足さない
            for _ in 0..p.blank {
                out.push('\n');
            }
        }
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

#[derive(Debug, Serialize)]
pub struct ExportResult {
    pub path: String,
    pub paras: usize,
    pub chars: usize,
    pub unchecked: usize,
    pub not_ready: usize,
}

pub fn book_text(dir: &Path) -> Result<BookText, String> {
    Ok(build_book(&Book::open(dir)?))
}

/// 書き出しの既定のファイル名。画像のフォルダの名前の決まりに合わせて「[著者] 書名.txt」
/// （著者がなければ「書名.txt」）。ファイル名に使えない文字は置き換える
pub fn default_file_name(title: &str, author: &str) -> String {
    let safe = |s: &str| -> String {
        s.trim().chars().map(|c| if matches!(c, '/' | ':' | '\\') || c.is_control() { '_' } else { c }).collect()
    };
    let (t, a) = (safe(title), safe(author));
    let t = if t.is_empty() { "book".to_string() } else { t };
    if a.is_empty() {
        format!("{t}.txt")
    } else {
        format!("[{a}] {t}.txt")
    }
}

pub fn export_to(dir: &Path, out: &PathBuf) -> Result<ExportResult, String> {
    let bt = book_text(dir)?;
    let text = to_aozora(&bt);
    let tmp = out.with_extension("txt.tmp");
    std::fs::write(&tmp, &text).map_err(|e| format!("書き出せません：{e}"))?;
    std::fs::rename(&tmp, out).map_err(|e| format!("書き出せません：{e}"))?;
    Ok(ExportResult {
        path: out.to_string_lossy().into(),
        paras: bt.paras.iter().filter(|p| !p.text().is_empty()).count(),
        chars: text.chars().filter(|c| *c != '\n').count(),
        unchecked: bt.unchecked,
        not_ready: bt.not_ready,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruby_guard() {
        assert_eq!(guard_ruby(Some('郡'), "洞戸《ほらど》村"), "｜洞戸《ほらど》村");
        assert_eq!(guard_ruby(Some('の'), "洞戸《ほらど》村"), "洞戸《ほらど》村");
        assert_eq!(guard_ruby(Some('郡'), "｜洞戸《ほらど》"), "｜洞戸《ほらど》");
        assert_eq!(guard_ruby(Some('郡'), "洞戸村"), "洞戸村");
        assert_eq!(guard_ruby(None, "洞戸《ほらど》"), "洞戸《ほらど》");
        // 異体字セレクタ（IVS）つきの漢字も漢字とみなす
        assert_eq!(guard_ruby(Some('郡'), "葛\u{E0100}城《かつらぎ》"), "｜葛\u{E0100}城《かつらぎ》");
        assert_eq!(guard_ruby(Some('\u{E0100}'), "城《じょう》"), "｜城《じょう》");
        // ｜親文字 が前の行から続いているときは足さない（2026-11-18）
        assert_eq!(guard_ruby_open(Some('去'), true, "事《こと》"), "事《こと》");
        let pc = |t: &str| Piece { page: 0, line: Some(0), text: t.into(), page_start: false };
        assert!(bar_open(&[pc("話は「｜遠い昔")]));
        assert!(!bar_open(&[pc("｜郡《ぐん》の")]));
        // 行をまたぐ感嘆符のあと
        assert_eq!(guard_ruby(Some('！'), "そして"), "　そして");
        assert_eq!(guard_ruby(Some('？'), "」と"), "」と");
        assert_eq!(guard_ruby(Some('！'), "　そして"), "　そして");
    }

    fn line(b: [i32; 4], text: &str, role: &str, indent: bool, joins: Option<bool>) -> String {
        let j = joins.map(|v| format!(r#","joins":{v}"#)).unwrap_or_default();
        format!(
            r#"{{"box":[{},{},{},{}],"ocr":"{text}","text":"{text}","conf":0.95,"role":"{role}","indent":{indent},"ruby":false{j}}}"#,
            b[0], b[1], b[2], b[3]
        )
    }

    /// 一時フォルダに3ページの本を作り、結合と書き出しを確かめる
    #[test]
    fn build_and_export() {
        let dir = std::env::temp_dir().join(format!("tombinder-binder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for s in ["images", "ocr", "pages"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"著者","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"0001.jpg","original":"a.jpg"},
                        {"id":"0002","image":"0002.jpg","original":"b.jpg"},
                        {"id":"0003","image":"0003.jpg","original":"c.jpg"},
                        {"id":"0004","image":"0004.jpg","original":"d.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        // 1ページ目：見出し、本文3行（1行目は字下げ・つながる、2行目で改行、3行目は会話文で次ページへ続く）、柱
        let p1 = format!(
            r#"{{"image":"0001.jpg","size":[600,1000],"status":"確認済み","lines":[{},{},{},{},{}],"marks":[],"continues":true}}"#,
            line([500, 100, 30, 300], "第一章", "見出し", false, Some(false)),
            line([400, 130, 20, 770], "吾輩は猫で", "本文", true, Some(true)),
            line([370, 100, 20, 800], "ある。名前はまだ無い。", "本文", false, Some(false)),
            line([340, 130, 20, 770], "「岐阜県武儀郡", "本文", true, Some(false)),
            line([300, 20, 20, 100], "柱の文字", "柱", false, None),
        );
        // 2ページ目：joins のない古い形式（自動判定で補う）。前ページから続き、ルビの｜補正が要る
        let p2 = format!(
            r#"{{"image":"0002.jpg","size":[600,1000],"status":"未確認","lines":[{},{},{}],"marks":[],"continues":false}}"#,
            line([400, 100, 20, 800], "洞戸《ほらど》村の", "本文", false, None),
            line([370, 100, 20, 300], "話だ」", "本文", false, None),
            line([340, 130, 20, 400], "次の段落。", "本文", true, None),
        );
        std::fs::write(dir.join("pages/0001.json"), p1).unwrap();
        std::fs::write(dir.join("pages/0002.json"), p2).unwrap();
        // 3ページ目：文字のないページ。4ページ目：未OCR
        std::fs::write(
            dir.join("pages/0003.json"),
            r#"{"image":"0003.jpg","size":[600,1000],"status":"未確認","lines":[],"marks":[],"continues":false}"#,
        )
        .unwrap();

        let book = Book::open(&dir).unwrap();
        let bt = build_book(&book);
        let texts: Vec<String> = bt.paras.iter().map(|p| p.text()).collect();
        assert_eq!(
            texts,
            vec!["第一章", "　吾輩は猫である。名前はまだ無い。", "「岐阜県武儀郡｜洞戸《ほらど》村の話だ」", "　次の段落。", "", ""]
        );
        // ページの境目の印
        let starts: Vec<(usize, usize)> = bt
            .paras
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.pieces.iter().filter(|x| x.page_start).map(move |x| (i, x.page)))
            .collect();
        assert_eq!(starts, vec![(0, 0), (2, 1), (4, 2), (5, 3)]);
        assert_eq!((bt.unchecked, bt.not_ready), (2, 1));

        let s = to_aozora(&bt);
        assert_eq!(
            s,
            "試し\n著者\n\n［＃中見出し］第一章［＃中見出し終わり］\n\n　吾輩は猫である。名前はまだ無い。\n「岐阜県武儀郡｜洞戸《ほらど》村の話だ」\n　次の段落。\n"
        );

        let out = dir.join(default_file_name(&bt.title, &bt.author));
        let r = export_to(&dir, &out).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), s);
        assert_eq!(r.paras, 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 画像のページの印：前の文が続いているときは、文を切らずにその段落のあとへ。見出しや範囲の注記の前では、その前に
    #[test]
    fn picture_marks() {
        let page = |lines: &[String], continues: bool| -> Page {
            serde_json::from_str(&format!(r#"{{"image":"x","size":[600,1000],"status":"確認済み","continues":{continues},"marks":[],"lines":[{}]}}"#, lines.join(","))).unwrap()
        };
        let body = |t: &str, joins: bool| line([400, 100, 20, 800], t, "本文", false, Some(joins));
        let mut picture = page(&[], false);
        picture.picture = true;
        let entry = |n: &str| PageEntry { id: "0001".into(), image: "0001.jpg".into(), original: n.into() };
        let build = |pages: &[(&str, &Page)]| -> BookText {
            let mut b = Builder::new();
            for (i, (n, p)) in pages.iter().enumerate() {
                b.add_entry(i, &entry(n), Some(p));
            }
            let (paras, unchecked, not_ready) = b.finish();
            BookText { title: "題".into(), author: "".into(), paras, pages: pages.len(), unchecked, not_ready }
        };
        let (p1, p2) = (page(&[body("朝から雨が降って", true)], true), page(&[body("いた。", false), body("［＃ここから２字下げ］次の段落。", false)], false));
        let bt = build(&[("cover.jpg", &picture), ("1.jpg", &p1), ("e1.jpg", &picture), ("e2.jpg", &picture), ("2.jpg", &p2), ("back.jpg", &picture)]);
        assert_eq!(
            to_aozora(&bt),
            "題\n\n［＃図（cover.jpg）入る］\n朝から雨が降っていた。\n［＃図（e1.jpg）入る］\n［＃図（e2.jpg）入る］\n［＃ここから２字下げ］\n次の段落。\n［＃図（back.jpg）入る］\n"
        );
        // ページの境目の印は、どのページにも1つずつ、ページの順に
        let starts: Vec<usize> = bt.paras.iter().flat_map(|p| &p.pieces).filter(|x| x.page_start).map(|x| x.page).collect();
        assert_eq!(starts, [0, 1, 2, 3, 4, 5]);
        // 文が続いたまま本が終わっても、印は残る
        assert!(to_aozora(&build(&[("1.jpg", &p1), ("e1.jpg", &picture)])).ends_with("降って\n［＃図（e1.jpg）入る］\n"));
    }

    #[test]
    fn carry() {
        let mut st = Vec::new();
        carry_ranges("［＃ここから２字下げ］本文［＃ここから地付き揃え］", &mut st);
        carry_ranges("文［＃ここで地付き揃え終わり］［＃傍点］点［＃傍点終わり］", &mut st);
        assert_eq!(st, vec!["［＃ここから２字下げ］".to_string()]);
        carry_ranges("［＃ここで字下げ終わり］", &mut st);
        assert!(st.is_empty());
    }

    /// 段落の頭の空白：行の中の注記（傍点・太字など）で始まる段落にも入れる。会話文などには入れない
    #[test]
    fn opener() {
        for t in ["［＃傍点］大事［＃傍点終わり］な", "［＃太字］［＃傍点］大事", "［＃謎の注記］は残す", "※［＃「てへん＋劣」、U+6318］", "本文"] {
            assert!(!no_space_head(t), "{t}");
        }
        for t in ["「会話", "［＃傍点］「会話［＃傍点終わり］」", "［＃太字］［＃傍点］『題", "［＃傍点］　空白", "　空白", "［注］", "［＃謎の注記］", "［＃閉じない"] {
            assert!(no_space_head(t), "{t}");
        }
    }

    /// 空行（段階10②）：段落のあとに数だけ入れる。見出しの前後の空行とは多いほうだけ
    #[test]
    fn blanks_export() {
        let para = |kind: &str, t: &str, blank: u8| Para {
            kind: kind.into(),
            pieces: vec![Piece { page: 0, line: Some(0), text: t.into(), page_start: false }],
            blank,
        };
        let bt = BookText {
            title: "T".into(),
            author: String::new(),
            paras: vec![
                para("本文", "一", 1),
                para("本文", "二", 2),
                para("見出し", "章", 0),
                para("本文", "三", 3),
                para("見出し", "次", 2),
                para("本文", "四", 0),
                para("本文", "五", 2),
            ],
            pages: 1,
            unchecked: 0,
            not_ready: 0,
        };
        assert_eq!(
            to_aozora(&bt),
            "T\n\n一\n\n二\n\n\n［＃中見出し］章［＃中見出し終わり］\n\n三\n\n\n\n［＃中見出し］次［＃中見出し終わり］\n\n\n四\n五\n"
        );
    }

    /// 行の blank が段落の空行になる（最後の行・つなぐの行・一行で置く注記の行）
    #[test]
    fn blanks_build() {
        let mk = |t: &str, joins: bool, blank: u8, x: i32| crate::convert::Line {
            bbox: [x, 100, 20, 800],
            ocr: t.into(),
            text: t.into(),
            conf: 0.9,
            role: "本文".into(),
            indent: false,
            ruby: false,
            rubies: Vec::new(),
            joins: Some(joins),
            flag: None,
            cands: None,
            hand: false,
            blank,
        };
        let page = |lines: Vec<crate::convert::Line>, continues: bool| Page {
            image: "x".into(),
            size: [600, 1000],
            status: "未確認".into(),
            lines,
            marks: vec![],
            continues,
            ruby_read: true,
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
        // ｜親文字 がページをまたぐルビ（2026-11-18）：つないだ行に「｜」を足さない
        let r1 = page(vec![mk("話は「｜遠い昔", true, 0, 500)], true);
        let r2 = page(vec![mk("日々《とおいむかしのひび》」ではじまる", false, 0, 500)], false);
        let mut b = Builder::new();
        b.add_page(0, Some(&r1));
        b.add_page(1, Some(&r2));
        let (paras, _, _) = b.finish();
        assert_eq!(paras.iter().map(|p| p.text()).collect::<Vec<_>>(), vec!["話は「｜遠い昔日々《とおいむかしのひび》」ではじまる".to_string()]);
        let p1 = page(vec![mk("あ", false, 1, 500), mk("［＃改ページ］", false, 2, 470), mk("い", false, 1, 440)], false);
        let p2 = page(vec![mk("う", false, 0, 500)], false);
        let mut b = Builder::new();
        b.add_page(0, Some(&p1));
        b.add_page(1, Some(&p2));
        let (paras, _, _) = b.finish();
        let got: Vec<(String, u8)> = paras.iter().map(|p| (p.text(), p.blank)).collect();
        assert_eq!(
            got,
            vec![("あ".into(), 1), ("［＃改ページ］".into(), 2), ("い".into(), 1), ("う".into(), 0)]
        );
    }

    #[test]
    fn notes() {
        assert!(is_standalone_note("改ページ"));
        assert!(is_standalone_note("ここから２字下げ"));
        assert!(is_standalone_note("ここで字下げ終わり"));
        assert!(is_standalone_note("図（fig.jpg）入る"));
        assert!(is_standalone_note("図（fig_01.jpg）")); // SoraEPUB の形（2026-11-17）
        assert!(is_standalone_note("図（fig_01.jpg）入る：キャプション／二行目"));
        assert!(!is_standalone_note("傍点"));
        assert!(is_para_head_note("２字下げ"));
        assert!(is_para_head_note("地付き揃え")); // SoraEPUB の拡張注記（2026-11-17）
        assert!(is_para_head_note("地付き揃え、２０字詰め"));
        assert!(is_para_head_note("天から3字下げ"));
        assert!(is_para_head_note("地から１字上げ"));
        assert!(is_para_head_note("地付き"));
        assert!(!is_para_head_note("字下げ"));
        assert_eq!(
            split_notes("終わり。［＃改ページ］　第二章"),
            vec![(false, "終わり。".into()), (true, "［＃改ページ］".into()), (false, "　第二章".into())]
        );
        assert_eq!(split_notes("［＃傍点］あ［＃傍点終わり］"), vec![(false, "［＃傍点］あ［＃傍点終わり］".into())]);
        assert_eq!(split_notes("［＃改ページ］"), vec![(true, "［＃改ページ］".into())]);
        // 区切り線：前の版の形は、種類と長さを補う。書いてあるものはそのまま
        assert_eq!(
            split_notes("あ［＃区切り線］い"),
            vec![(false, "あ".into()), (true, "［＃区切り線、実線、１０字］".into()), (false, "い".into())]
        );
        assert_eq!(split_notes("［＃区切り線、破線、５字］"), vec![(true, "［＃区切り線、破線、５字］".into())]);
        assert_eq!(split_notes("※［＃「てへん＋劣」、U+6318］"), vec![(false, "※［＃「てへん＋劣」、U+6318］".into())]);
    }

    /// 注記を含むページの結合：一行で置く注記は独立した行に、段落の注記で始まる行は新しい段落に
    #[test]
    fn build_with_notes() {
        let dir = std::env::temp_dir().join(format!("tombinder-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for s in ["images", "ocr", "pages"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"0001.jpg","original":"a.jpg"},
                        {"id":"0002","image":"0002.jpg","original":"b.jpg"},
                        {"id":"0003","image":"0003.jpg","original":"c.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        let p1 = format!(
            r#"{{"image":"0001.jpg","size":[600,1000],"status":"確認済み","lines":[{},{},{}],"marks":[],"continues":true}}"#,
            line([400, 130, 20, 770], "これは［＃傍点］大事［＃傍点終わり］な", "本文", true, Some(true)),
            line([370, 100, 20, 800], "話だ。［＃改ページ］", "本文", false, Some(true)),
            line([340, 100, 20, 800], "［＃地付き］某より", "本文", false, Some(true)),
        );
        let p2 = format!(
            r#"{{"image":"0002.jpg","size":[600,1000],"status":"確認済み","lines":[{},{}],"marks":[],"continues":false}}"#,
            line([500, 100, 30, 300], "［＃大見出し］第二章［＃大見出し終わり］", "見出し", false, Some(false)),
            line([400, 130, 20, 770], "本文。", "本文", true, Some(false)),
        );
        let p3 = format!(
            r#"{{"image":"0003.jpg","size":[600,1000],"status":"確認済み","lines":[{}],"marks":[],"continues":false}}"#,
            line([400, 130, 20, 770], "次の頁。", "本文", true, Some(false)),
        );
        std::fs::write(dir.join("pages/0001.json"), p1).unwrap();
        std::fs::write(dir.join("pages/0002.json"), p2).unwrap();
        std::fs::write(dir.join("pages/0003.json"), p3).unwrap();
        let book = Book::open(&dir).unwrap();
        let bt = build_book(&book);
        let texts: Vec<String> = bt.paras.iter().map(|p| p.text()).collect();
        assert_eq!(
            texts,
            vec![
                "　これは［＃傍点］大事［＃傍点終わり］な話だ。",
                "［＃改ページ］",
                "［＃地付き］某より",
                "［＃大見出し］第二章［＃大見出し終わり］",
                "　本文。",
                "　次の頁。"
            ]
        );
        assert_eq!(bt.paras[1].kind, "注記");
        assert_eq!(
            to_aozora(&bt),
            "試し\n\n　これは［＃傍点］大事［＃傍点終わり］な話だ。\n［＃改ページ］\n［＃地付き］某より\n\n［＃大見出し］第二章［＃大見出し終わり］\n\n　本文。\n　次の頁。\n"
        );

        // プレビュー：2ページ目を、直している途中の内容で（字下げを外し、つなぐ）
        let edit: crate::library::PageEdit = serde_json::from_str(
            r#"{"status":"未確認","continues":true,"lines":[
                {"text":"第二章","role":"見出し","indent":false,"joins":false},
                {"text":"本文、","role":"本文","indent":false,"joins":true}]}"#,
        )
        .unwrap();
        let pv = page_preview(&dir, 1, edit).unwrap();
        let texts: Vec<String> = pv.paras.iter().map(|p| p.text()).collect();
        // 前の段落（前ページの最後）・このページの段落・次のページとつながった段落
        assert_eq!(texts, vec!["［＃地付き］某より", "第二章", "本文、次の頁。"]);
        assert_eq!(pv.paras[2].pieces.iter().map(|p| (p.page, p.line)).collect::<Vec<_>>(), vec![(1, Some(1)), (2, Some(0))]);
        // ファイルは変わらない
        assert!(std::fs::read_to_string(dir.join("pages/0002.json")).unwrap().contains("大見出し"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 文字列の末尾の地付き・字上げ（段階7）：地付き・字上げで始まる行は、前の行が「つなぐ」なら
    /// その末尾に続け、「改行」なら新しい段落にする。範囲の注記は独立した行になる
    #[test]
    fn build_with_end_notes() {
        let dir = std::env::temp_dir().join(format!("tombinder-endnote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for s in ["images", "ocr", "pages"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"試し","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"0001.jpg","original":"a.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        let p1 = format!(
            r#"{{"image":"0001.jpg","size":[600,1000],"status":"確認済み","lines":[{},{},{},{},{},{},{}],"marks":[],"continues":false}}"#,
            line([500, 100, 20, 800], "［＃ここから４字下げ］前面に猛虎の檻ありて", "本文", false, Some(false)),
            line([470, 100, 20, 600], "北村透谷「我牢獄」［＃ここで字下げ終わり］", "本文", false, Some(false)),
            line([400, 130, 20, 400], "右のとおり。", "本文", true, Some(true)),
            line([400, 700, 20, 200], "［＃地付き］山田太郎", "本文", false, Some(false)),
            line([370, 130, 20, 400], "日付は", "本文", true, Some(true)),
            line([370, 600, 20, 200], "［＃地から２字上げ］五月一日", "本文", false, Some(false)),
            line([340, 700, 20, 200], "［＃地付き］別の段落", "本文", false, Some(false)),
        );
        std::fs::write(dir.join("pages/0001.json"), p1).unwrap();
        let bt = build_book(&Book::open(&dir).unwrap());
        assert_eq!(
            to_aozora(&bt),
            "試し\n\n［＃ここから４字下げ］\n前面に猛虎の檻ありて\n北村透谷「我牢獄」\n［＃ここで字下げ終わり］\n　右のとおり。［＃地付き］山田太郎\n　日付は［＃地から２字上げ］五月一日\n［＃地付き］別の段落\n"
        );
        assert!(is_end_note("地付き") && is_end_note("地から３字上げ") && !is_end_note("２字下げ"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 割注（段階7）：前の行と割注の行は joins に関わらずつなぎ、1列に収まれば［＃改行］を入れる。
    /// 列をまたぐ割注には入れない
    #[test]
    fn build_with_warichu() {
        let dir = std::env::temp_dir().join(format!("tombinder-wari-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for s in ["images", "ocr", "pages"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        std::fs::write(
            dir.join("project.json"),
            r#"{"format":1,"title":"割注","author":"","source_dir":"/x","created":"",
               "pages":[{"id":"0001","image":"0001.jpg","original":"a.jpg"}],
               "ocr":{"engine":"NDLOCR-Lite","finished":null}}"#,
        )
        .unwrap();
        let p1 = format!(
            r#"{{"image":"0001.jpg","size":[900,1450],"status":"未確認","wari_read":true,"lines":[{},{},{},{},{},{},{},{},{}],"marks":[],"continues":false}}"#,
            // 1列の割注（左の行が2つに分かれて検出された）
            line([400, 100, 30, 900], "書名(", "本文", true, Some(false)),
            line([414, 1000, 14, 300], "原題Long Road", "割注", false, Some(false)),
            line([400, 1000, 14, 150], "Short,", "割注", false, Some(false)),
            line([400, 1160, 14, 140], "Night Fall", "割注", false, Some(true)),
            line([400, 1310, 30, 40], ")だ。", "本文", false, Some(false)),
            // 列をまたぐ割注（列の終わりで2行、次の列の頭で2行）
            line([350, 100, 30, 1000], "というのは", "本文", true, Some(true)),
            line([364, 1110, 14, 230], "右の行一", "割注", false, Some(true)),
            line([350, 1110, 14, 230], "左の行一", "割注", false, Some(true)),
            line([314, 100, 14, 200], "次の列", "割注", false, Some(true)),
        );
        std::fs::write(dir.join("pages/0001.json"), p1).unwrap();
        let bt = build_book(&Book::open(&dir).unwrap());
        let texts: Vec<String> = bt.paras.iter().map(|p| p.text()).collect();
        assert_eq!(
            texts,
            vec![
                "　書名（［＃割り注］原題Long Road［＃改行］Short,Night Fall［＃割り注終わり］）だ。",
                "　というのは［＃割り注］右の行一左の行一次の列［＃割り注終わり］",
            ]
        );
        // 割注の片も、どの行の文かを持つ（通し読み・プレビューで行を選べるように）
        let lines: Vec<Option<usize>> = bt.paras[0].pieces.iter().map(|p| p.line).collect();
        assert_eq!(lines, vec![Some(0), Some(1), Some(2), Some(3), Some(4)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_name() {
        assert_eq!(default_file_name("星の旅", "山田太郎"), "[山田太郎] 星の旅.txt");
        assert_eq!(default_file_name("星/継ぐ:もの", " "), "星_継ぐ_もの.txt");
        assert_eq!(default_file_name("  ", ""), "book.txt");
    }
}

#[cfg(test)]
mod e2e {
    /// 実際の本で結合結果を表示する：TB_BOOK=<本のフォルダ> cargo test binder_e2e -- --ignored --nocapture
    #[test]
    #[ignore]
    fn binder_e2e() {
        let dir = std::path::PathBuf::from(std::env::var("TB_BOOK").expect("TB_BOOK"));
        let bt = super::book_text(&dir).unwrap();
        println!("{}", super::to_aozora(&bt));
        println!("---- 段落 {}・未確認 {}・未OCR {}", bt.paras.len(), bt.unchecked, bt.not_ready);
        // 画面の模擬テスト用：TB_DUMP=<フォルダ> で、結合結果と joins を補ったページを JSON で書く
        if let Ok(out) = std::env::var("TB_DUMP") {
            let out = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("book_text.json"), serde_json::to_string(&bt).unwrap()).unwrap();
            let view = crate::library::open_book(&dir).unwrap();
            std::fs::write(out.join("open_book.json"), serde_json::to_string(&view).unwrap()).unwrap();
            for p in &view.pages {
                let page = crate::library::load_page(&dir, &p.id).unwrap();
                std::fs::write(out.join(format!("{}.json", p.id)), serde_json::to_string(&page).unwrap()).unwrap();
            }
        }
    }

    /// 画面の模擬テスト用：TB_BOOK・TB_INDEX・TB_EDIT（画面からの変更の JSON ファイル）で page_preview の結果を表示する
    #[test]
    #[ignore]
    fn preview_e2e() {
        let dir = std::path::PathBuf::from(std::env::var("TB_BOOK").expect("TB_BOOK"));
        let index: usize = std::env::var("TB_INDEX").expect("TB_INDEX").parse().unwrap();
        let edit = std::fs::read_to_string(std::env::var("TB_EDIT").expect("TB_EDIT")).unwrap();
        let pv = super::page_preview(&dir, index, serde_json::from_str(&edit).unwrap()).unwrap();
        println!("@@{}@@", serde_json::to_string(&pv).unwrap());
    }
}
