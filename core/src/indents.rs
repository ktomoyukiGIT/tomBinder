//! 字下げのまとまり（仕様書15章）：行の枠の頭の位置から、本文より下がって組まれた所（手紙・引用・注など）を見つけ、
//! 範囲の字下げの注記を入れて、「段落の頭」と行のつながりも、下がった頭を基準に付け直す。
//! 画像は読まない（取り込みで入った枠だけを見る）ので、Android でも同じに動く。

use crate::convert::{is_skipped_role, last_text_line, Line, Page, CLOSERS, OPEN_BRACKETS};
use serde::{Deserialize, Serialize};

/// 1行だけのものは、句読点や読み違いの枠で外れやすいので、少し厳しく見る（字）
const ONE_ROW: f32 = 1.8;
const MIN: f32 = 1.4;
const MAX: f32 = 8.5;
/// まとまりの中で許す、頭の位置の差（段落の頭は1字下がる）
const SPREAD: f32 = 1.6;

/// まとまりの中の1行
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub line: usize,
    /// 調べたときの行の text（変わっていたら直さない）
    pub text: String,
    /// 本文の頭から何字下がっているか（いちばん浅い行がちょうど候補の字数になるように合わせたもの）。
    /// 割注や、割注で割れた行の続きは None（頭を見ない）
    pub off: Option<f32>,
}

/// 見つけたまとまり
#[derive(Debug, Clone)]
pub struct Block {
    /// 字下げの字数の候補（近い順）
    pub sizes: Vec<usize>,
    /// (ページの番号, 行, 下がった字数)
    pub rows: Vec<(usize, usize, Option<f32>)>,
    /// 切り抜きに見せる範囲（最初のページ。隣の行と、本文の頭も入れる）
    pub area: [i32; 4],
}

impl Block {
    /// 頭を見た行の数（割注などを除く）
    pub fn count(&self) -> usize {
        self.rows.iter().filter(|r| r.2.is_some()).count()
    }
}

fn mid(mut v: Vec<f32>) -> Option<f32> {
    v.sort_by(|a, b| a.total_cmp(b));
    v.get(v.len() / 2).copied()
}

fn chars(text: &str) -> usize {
    let cs: Vec<char> = text.chars().collect();
    crate::imgcheck::plain_at(&cs).len()
}

/// 見る行：柱・ノンブル・空の行・横書きの行を除く
fn rows_of(page: &Page) -> Vec<(usize, &Line)> {
    page.lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let n = chars(&l.text);
            !is_skipped_role(&l.role) && n > 0 && (l.bbox[3] as f32 > l.bbox[2] as f32 * 1.5 || l.role == "割注" || n <= 2)
        })
        .collect()
}

/// ページの本文の頭：頭が3行以上そろう所のうち、いちばん上
fn page_top(rows: &[(usize, &Line)], pitch: f32) -> Option<f32> {
    let mut y: Vec<f32> = rows.iter().filter(|(_, l)| l.role == "本文" && l.bbox[3] as f32 > pitch * 5.0).map(|(_, l)| l.bbox[1] as f32).collect();
    y.sort_by(|a, b| a.total_cmp(b));
    y.iter().find_map(|&a| {
        let near: Vec<f32> = y.iter().copied().filter(|&v| v >= a && v <= a + pitch * 0.35).collect();
        (near.len() >= 3).then(|| mid(near)).flatten()
    })
}

/// 左右（縦書きの行の並ぶ向き）が重なるか
fn same_column(a: &[i32; 4], b: &[i32; 4]) -> bool {
    let over = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    over as f32 > a[2].min(b[2]) as f32 * 0.4
}

/// 本全体から、字下げのまとまりを探す。skip(ページ, 行) が真の行（もう注記のある所など）では、まとまりを切る
pub fn find(pages: &[Option<Page>], skip: &dyn Fn(usize, usize) -> bool) -> Vec<Block> {
    let all: Vec<Option<Vec<(usize, &Line)>>> = pages.iter().map(|p| p.as_ref().map(rows_of)).collect();
    // 1字の送り：長い行の「枠の長さ÷字数」の中央値
    let Some(pitch) = mid(
        all.iter()
            .flatten()
            .flatten()
            .filter_map(|(_, l)| {
                let n = chars(&l.text);
                (n >= 25).then(|| l.bbox[3] as f32 / n as f32)
            })
            .collect(),
    )
    .filter(|p| *p > 1.0) else {
        return vec![];
    };
    // 本文の頭は、見開きの左右で少し違うことがあるので、別々に本全体の中央値を取る
    let own: Vec<Option<f32>> = all.iter().map(|r| r.as_ref().and_then(|r| page_top(r, pitch))).collect();
    let side = |p: usize| mid(own.iter().skip(p).step_by(2).flatten().copied().collect());
    let sides = [side(0).or(side(1)), side(1).or(side(0))];

    struct Cur {
        min: f32,
        page: usize,
        rows: Vec<(usize, usize, Option<f32>)>,
    }
    let mut done: Vec<Cur> = Vec::new();
    let mut cur: Option<Cur> = None;
    let mut tops: Vec<f32> = vec![0.0; pages.len()];
    for (pi, rows) in all.iter().enumerate() {
        let (Some(rows), Some(book)) = (rows, sides[pi % 2]) else {
            done.extend(cur.take());
            continue;
        };
        // 字下げの行ばかりのページは、そのページだけでは本文の頭が分からない。本全体の頭から離れていたら使わない
        let top = own[pi].filter(|t| (t - book).abs() < pitch).unwrap_or(book);
        tops[pi] = top;
        let mut first = true;
        for (r, &(k, l)) in rows.iter().enumerate() {
            let b = l.bbox;
            if skip(pi, k) {
                done.extend(cur.take());
                first = false;
                continue;
            }
            // 同じ列の上に別の枠がある：割注で割れた行の続き。すぐ前の行と同じ列なら、そのまとまりに付ける
            let below = rows.iter().any(|(q, o)| *q != k && same_column(&o.bbox, &b) && (o.bbox[1] + o.bbox[3]) as f32 <= b[1] as f32 + pitch * 0.8);
            if below || l.role == "割注" {
                let next_to = r > 0 && (l.role == "割注" || rows[r - 1].1.role == "割注" || same_column(&rows[r - 1].1.bbox, &b));
                match cur.as_mut().filter(|c| c.page == pi && next_to) {
                    Some(c) => c.rows.push((pi, k, None)),
                    None => done.extend(cur.take()),
                }
                first = false;
                continue;
            }
            let off = (b[1] as f32 - top) / pitch;
            if l.role != "本文" || !(MIN..=MAX).contains(&off) {
                done.extend(cur.take());
                first = false;
                continue;
            }
            match cur.as_mut().filter(|c| (c.page == pi || (first && c.page + 1 == pi)) && (off - c.min).abs() <= SPREAD) {
                Some(c) => {
                    c.min = c.min.min(off);
                    c.page = pi;
                    c.rows.push((pi, k, Some(off)));
                }
                None => {
                    done.extend(cur.take());
                    cur = Some(Cur { min: off, page: pi, rows: vec![(pi, k, Some(off))] });
                }
            }
            first = false;
        }
    }
    done.extend(cur);

    done.into_iter()
        .filter_map(|c| {
            let offs: Vec<f32> = c.rows.iter().filter_map(|r| r.2).collect();
            if offs.len() == 1 && offs[0] < ONE_ROW {
                return None;
            }
            // いちばん浅い行たち（段落の頭でない行）の位置で、字数を決める
            let low = mid(offs.iter().copied().filter(|o| *o <= c.min + 0.6).collect())?;
            let n = (low.round() as usize).max(1);
            // 近い順に、となりの字数も候補に
            let sizes = if low > n as f32 || n == 1 { vec![n, n + 1, n.saturating_sub(1)] } else { vec![n, n - 1, n + 1] };
            let sizes = sizes.into_iter().filter(|s| *s >= 1).collect();
            let rows: Vec<_> = c.rows.iter().map(|&(p, k, o)| (p, k, o.map(|o| ((o - low + n as f32) * 100.0).round() / 100.0))).collect();
            let area = area(pages, &c.rows, tops[c.rows[0].0], pitch)?;
            Some(Block { sizes, rows, area })
        })
        .collect()
}

/// 切り抜きに見せる範囲：最初のページの行（多ければ頭の8行）と、その前後の2行ぶん。縦は本文の頭の少し上から、行の頭の8字ぶん
fn area(pages: &[Option<Page>], rows: &[(usize, usize, Option<f32>)], top: f32, pitch: f32) -> Option<[i32; 4]> {
    let page = pages[rows[0].0].as_ref()?;
    let bs: Vec<[i32; 4]> = rows.iter().filter(|r| r.0 == rows[0].0 && r.2.is_some()).take(8).map(|r| page.lines[r.1].bbox).collect();
    let side = pitch * 3.0;
    let x0 = (bs.iter().map(|b| b[0]).min()? as f32 - side).max(0.0);
    let x1 = (bs.iter().map(|b| b[0] + b[2]).max()? as f32 + side).min(page.size[0] as f32);
    let y0 = (top - pitch * 1.5).max(0.0);
    let y1 = (bs.iter().map(|b| b[1]).max()? as f32 + pitch * 8.0).min(page.size[1] as f32);
    Some([x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32])
}

/// 注記の文字（範囲なら始まりだけ）
pub fn note(size: usize, rows: usize) -> String {
    let n: String = size.to_string().chars().map(|c| char::from_u32(c as u32 + 0xFEE0).unwrap_or(c)).collect();
    if rows == 1 {
        format!("［＃{n}字下げ］")
    } else {
        format!("［＃ここから{n}字下げ］")
    }
}

/// 注記の字数（［＃ここから２字下げ］ → 2）
fn note_size(note: &str) -> Option<usize> {
    let s: String = note.chars().filter_map(|c| matches!(c, '０'..='９').then(|| char::from_u32(c as u32 - 0xFEE0).unwrap())).collect();
    s.parse().ok()
}

/// 1つのページの中の、まとまりの行を直す。rows はこのページの行（上から順）。
/// open・close：まとまりの始まり・終わりがこのページにあるか
pub fn apply(page: &mut Page, rows: &[&Row], note: &str, open: bool, close: bool) {
    let Some(size) = note_size(note) else { return };
    let range = note.starts_with("［＃ここから");
    let last = last_text_line(&page.lines);
    // 列の下端：まとまりの中で3行以上そろう所があればそこ、なければページの本文の下端
    let bottom = |l: &Line| l.bbox[1] + l.bbox[3];
    let heads: Vec<usize> = rows.iter().filter(|r| r.off.is_some()).map(|r| r.line).collect();
    let mut widths: Vec<i32> = heads.iter().map(|&k| page.lines[k].bbox[2]).collect();
    widths.sort_unstable();
    let ch = widths.get(widths.len() / 2).copied().unwrap_or(1).max(1) as f32;
    let low = heads.iter().map(|&k| bottom(&page.lines[k])).max().unwrap_or(0);
    let even = heads.iter().filter(|&&k| (low - bottom(&page.lines[k])) as f32 <= ch * 0.7).count() >= 3;
    let end = if even { low } else { page.lines.iter().filter(|l| l.role == "本文").map(bottom).max().unwrap_or(low) };
    let short = |l: &Line| (end - bottom(l)) as f32 > ch * 1.2;

    // 段落の頭：選んだ字数より1字ほど下がった行。かぎ括弧で始まる行は、段落の途中でも枠が字の形で半字ほど下がるので、
    // 前の行が途中で終わっているか、文が終わっているときだけ段落の頭とみる。
    // 1行だけのもの（［＃○字下げ］）は、注記が段落の頭を決めるので変えない
    for (i, r) in rows.iter().enumerate() {
        let Some(off) = r.off else { continue };
        let d = off - size as f32;
        let starts_open = page.lines[r.line].text.chars().next().map_or(false, |c| OPEN_BRACKETS.contains(c));
        let new_para = match i.checked_sub(1).map(|p| &page.lines[rows[p].line]) {
            Some(p) => short(p) || p.text.chars().last().map_or(true, |c| CLOSERS.contains(c)),
            None => d >= 0.25,
        };
        if range {
            page.lines[r.line].indent = d >= 0.7 || (starts_open && new_para);
        }
    }
    // つながり：割注の前後は、今のまま
    for (i, r) in rows.iter().enumerate() {
        let next = rows.get(i + 1);
        if r.off.is_none() || next.map_or(false, |n| n.off.is_none()) {
            continue;
        }
        let l = &page.lines[r.line];
        let ends = l.text.chars().last().map_or(true, |c| CLOSERS.contains(c));
        let joins = match next {
            Some(n) => {
                let n = &page.lines[n.line];
                let gap = (l.bbox[0] - n.bbox[0]).abs() as f32 > ch * 2.5;
                let talk = ends && n.text.chars().next().map_or(false, |c| OPEN_BRACKETS.contains(c));
                l.blank == 0 && !n.indent && !short(l) && !gap && !talk
            }
            // まとまりの終わり。次のページへ続くときは、下端まで届いていればつなぐ
            None => !close && l.blank == 0 && !short(l),
        };
        if Some(r.line) == last {
            page.continues = joins;
        }
        page.lines[r.line].joins = Some(joins);
    }
    if close && range {
        if let Some(r) = rows.last() {
            page.lines[r.line].text.push_str("［＃ここで字下げ終わり］");
        }
    }
    if open {
        if let Some(r) = rows.first() {
            page.lines[r.line].text.insert_str(0, note);
        }
    }
}
