//! 行の枠を手で直す（段階9、2026-11-14）。足す・分ける・まとめるで新しい行を作る。
//! 画面はこの結果を保存前の行として持ち、保存（library::apply_edit）で行ごとの src と base として送る。
//! 消す・位置と大きさを直すは画面だけで行う（行を除く・box を変えて hand を付ける）

use crate::convert::{is_skipped_role, Line, Mark};
use serde::{Deserialize, Serialize};

/// 画面から頼む操作
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum FrameOp {
    /// 枠を分ける。axis は "x"（左右に分ける）か "y"（上下に分ける）、cut は区切りの位置（画像の座標）。
    /// text_at はテキストを分ける位置（文字の数）。なければ前の行に全部残す。lines は分ける1行
    Split { axis: String, cut: i32, #[serde(default)] text_at: Option<usize> },
    /// lines（2行以上、並びの順）を1つの枠にまとめる
    Merge,
    /// 枠を足す。lines はページの今の全行（入れる場所と字下げを決めるため）
    Add {
        #[serde(rename = "box")]
        bbox: [i32; 4],
    },
}

/// 操作の結果。Add は lines に新しい1行、at に入れる場所（何行目の前か）
#[derive(Debug, Serialize)]
pub struct FrameOut {
    pub lines: Vec<Line>,
    pub at: usize,
}

fn is_vertical(b: &[i32; 4]) -> bool {
    b[3] >= b[2]
}

/// 枠を画像の中に収め、幅・高さを1以上にする
pub fn clamp_box(b: [i32; 4], size: [i32; 2]) -> [i32; 4] {
    let (w, h) = (size[0].max(1), size[1].max(1));
    let x = b[0].clamp(0, w - 1);
    let y = b[1].clamp(0, h - 1);
    let bw = b[2].clamp(1, w - x);
    let bh = b[3].clamp(1, h - y);
    [x, y, bw, bh]
}

/// 縦書きのルビ（marks のルビ）が行の右にあるか（convert.rs の取り込みと同じ規則）。あれば右端との隙間
fn ruby_gap(b: &[i32; 4], rb: &[i32; 4]) -> Option<i32> {
    if !is_vertical(b) || rb[2] as f32 > b[2] as f32 * 0.8 {
        return None;
    }
    let gap = (rb[0] - (b[0] + b[2])).abs();
    let overlap = (b[1] + b[3]).min(rb[1] + rb[3]) - b[1].max(rb[1]);
    (gap as f32 <= b[2] as f32 * 0.4 && overlap > 0).then_some(gap)
}

fn has_ruby_mark(b: &[i32; 4], marks: &[Mark]) -> bool {
    marks.iter().filter(|m| m.role == "ルビ").any(|m| ruby_gap(b, &m.bbox).is_some())
}

fn blank(bbox: [i32; 4]) -> Line {
    Line {
        bbox,
        ocr: String::new(),
        text: String::new(),
        conf: 0.0,
        role: "本文".into(),
        indent: false,
        ruby: false,
        rubies: Vec::new(),
        joins: None,
        flag: None,
        cands: None,
        hand: true,
        blank: 0,
    }
}

/// 枠を分ける。読み順で前になるほうを先に返す（縦書きは右・上、横書きは左・上が先）
pub fn split(line: &Line, axis: &str, cut: i32, text_at: Option<usize>, marks: &[Mark]) -> Result<(Line, Line), String> {
    let b = line.bbox;
    let (p, q) = match axis {
        "x" => {
            if cut <= b[0] || cut >= b[0] + b[2] {
                return Err("区切りの位置が枠の外です".into());
            }
            let left = [b[0], b[1], cut - b[0], b[3]];
            let right = [cut, b[1], b[0] + b[2] - cut, b[3]];
            if is_vertical(&b) { (right, left) } else { (left, right) }
        }
        "y" => {
            if cut <= b[1] || cut >= b[1] + b[3] {
                return Err("区切りの位置が枠の外です".into());
            }
            ([b[0], b[1], b[2], cut - b[1]], [b[0], cut, b[2], b[1] + b[3] - cut])
        }
        _ => return Err(format!("分ける向きが不正です：{axis}")),
    };
    let mut a = line.clone();
    let mut c = blank(q);
    a.bbox = p;
    a.hand = true;
    a.joins = None;
    a.cands = None;
    c.role = line.role.clone();
    c.flag = line.flag.clone();
    // テキスト：分ける位置があればそこで分ける。OCRの原文も、本文がまだ原文のままなら同じ位置で分ける
    if let Some(k) = text_at {
        let t: Vec<char> = line.text.chars().collect();
        let k = k.min(t.len());
        a.text = t[..k].iter().collect();
        c.text = t[k..].iter().collect();
        if line.text == line.ocr {
            let o: Vec<char> = line.ocr.chars().collect();
            a.ocr = o[..k].iter().collect();
            c.ocr = o[k..].iter().collect();
        }
    }
    // ルビ：位置で近いほうの行へ
    let rubies = std::mem::take(&mut a.rubies);
    for r in rubies {
        let to_c = match axis {
            "y" => {
                let cy = r.bbox[1] + r.bbox[3] / 2;
                cy >= q[1]
            }
            _ => {
                let ga = ruby_gap(&p, &r.bbox).unwrap_or(i32::MAX);
                let gc = ruby_gap(&q, &r.bbox).unwrap_or(i32::MAX);
                gc < ga
            }
        };
        if to_c {
            let mut r = r;
            if axis == "y" {
                r.at = r.at.saturating_sub(a.text.chars().count());
            }
            c.rubies.push(r);
        } else {
            a.rubies.push(r);
        }
    }
    a.ruby = !a.rubies.is_empty() || has_ruby_mark(&p, marks);
    c.ruby = !c.rubies.is_empty() || has_ruby_mark(&q, marks);
    Ok((a, c))
}

/// 2行以上を1つの枠にまとめる（並びの順にテキストをつなぐ）
pub fn merge(lines: &[Line], marks: &[Mark]) -> Result<Line, String> {
    let first = lines.first().ok_or("まとめる行がありません")?;
    if lines.len() < 2 {
        return Err("2行以上を選んでください".into());
    }
    let mut m = first.clone();
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for l in lines {
        let b = l.bbox;
        x0 = x0.min(b[0]);
        y0 = y0.min(b[1]);
        x1 = x1.max(b[0] + b[2]);
        y1 = y1.max(b[1] + b[3]);
    }
    m.bbox = [x0, y0, x1 - x0, y1 - y0];
    let mut off = 0;
    m.text = String::new();
    m.ocr = String::new();
    m.rubies = Vec::new();
    for l in lines {
        for r in &l.rubies {
            let mut r = r.clone();
            r.at += off;
            m.rubies.push(r);
        }
        off += l.text.chars().count();
        m.text.push_str(&l.text);
        m.ocr.push_str(&l.ocr);
    }
    m.conf = lines.iter().filter(|l| !l.hand).map(|l| l.conf).fold(f32::NAN, f32::min);
    if m.conf.is_nan() {
        m.conf = 0.0;
    }
    m.ruby = lines.iter().any(|l| l.ruby) || has_ruby_mark(&m.bbox, marks);
    m.flag = lines.iter().find_map(|l| l.flag.clone());
    m.cands = None;
    m.joins = None;
    m.hand = true;
    Ok(m)
}

/// 枠を足す。新しい行と、入れる場所（何行目の前か）を返す。
/// 縦書き：同じ段（上下が重なる行）のうち、右にある一番近い行のすぐ後ろ。右に行がなければ段の最初の行の前。
/// 横書きは上と左で同じように。同じ段の行がなければ最後（柱・ノンブルより前）に
pub fn add(lines: &[Line], bbox: [i32; 4], marks: &[Mark]) -> (Line, usize) {
    let mut l = blank(bbox);
    let v = is_vertical(&bbox);
    // 同じ段の行（向きが同じで、読みの向きの範囲が3割以上重なる）
    let same: Vec<usize> = (0..lines.len())
        .filter(|&k| {
            let b = lines[k].bbox;
            if is_skipped_role(&lines[k].role) || lines[k].role == "割注" || is_vertical(&b) != v {
                return false;
            }
            let (s0, s1, t0, t1) = if v {
                (b[1], b[1] + b[3], bbox[1], bbox[1] + bbox[3])
            } else {
                (b[0], b[0] + b[2], bbox[0], bbox[0] + bbox[2])
            };
            let overlap = s1.min(t1) - s0.max(t0);
            overlap as f32 > (s1 - s0).min(t1 - t0).max(1) as f32 * 0.3
        })
        .collect();
    // 行の並ぶ向きの中心（縦書きは右から左なので符号を反転し、小さいほど前）
    let key = |b: &[i32; 4]| if v { -(b[0] * 2 + b[2]) } else { b[1] * 2 + b[3] };
    let me = key(&bbox);
    let at = if same.is_empty() {
        lines.iter().rposition(|x| !is_skipped_role(&x.role)).map_or(0, |k| k + 1)
    } else if let Some(&k) = same.iter().filter(|&&k| key(&lines[k].bbox) < me).max_by_key(|&&k| key(&lines[k].bbox)) {
        k + 1
    } else {
        *same.iter().min().unwrap()
    };
    // 字下げ：段の頭から0.7字以上下がっていれば（字の大きさは段の行幅の中央値）
    if !same.is_empty() {
        let mut ws: Vec<i32> = same.iter().map(|&k| if v { lines[k].bbox[2] } else { lines[k].bbox[3] }).collect();
        ws.sort_unstable();
        let ch = ws[ws.len() / 2].max(1) as f32;
        let head = same.iter().map(|&k| if v { lines[k].bbox[1] } else { lines[k].bbox[0] }).min().unwrap();
        let mine = if v { bbox[1] } else { bbox[0] };
        l.indent = (mine - head) as f32 >= ch * 0.7;
    }
    l.ruby = has_ruby_mark(&bbox, marks);
    (l, at)
}

/// 画面からの操作をまとめて受ける（Mac・Android のコマンドから呼ぶ）
pub fn apply(op: FrameOp, lines: Vec<Line>, marks: &[Mark], size: [i32; 2]) -> Result<FrameOut, String> {
    match op {
        FrameOp::Split { axis, cut, text_at } => {
            let l = lines.first().ok_or("分ける行がありません")?;
            let (a, b) = split(l, &axis, cut, text_at, marks)?;
            Ok(FrameOut { lines: vec![a, b], at: 0 })
        }
        FrameOp::Merge => Ok(FrameOut { lines: vec![merge(&lines, marks)?], at: 0 }),
        FrameOp::Add { bbox } => {
            let b = clamp_box(bbox, size);
            if b[2] < 4 || b[3] < 4 {
                return Err("枠が小さすぎます".into());
            }
            let (l, at) = add(&lines, b, marks);
            Ok(FrameOut { lines: vec![l], at })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::Ruby;

    fn ln(b: [i32; 4], t: &str) -> Line {
        let mut l = blank(b);
        l.hand = false;
        l.text = t.into();
        l.ocr = t.into();
        l.conf = 0.95;
        l.joins = Some(true);
        l
    }

    #[test]
    fn split_vertical() {
        // 縦書きで2行がくっついた枠（右の行が先）
        let mut l = ln([100, 50, 60, 500], "右の行左の行");
        l.rubies.push(Ruby { bbox: [162, 80, 12, 30], text: "みぎ".into(), base: "右".into(), at: 0 });
        l.rubies.push(Ruby { bbox: [132, 300, 12, 30], text: "ひだり".into(), base: "左".into(), at: 4 });
        let (a, b) = split(&l, "x", 130, Some(3), &[]).unwrap();
        assert_eq!(a.bbox, [130, 50, 30, 500]);
        assert_eq!(b.bbox, [100, 50, 30, 500]);
        assert_eq!((a.text.as_str(), b.text.as_str()), ("右の行", "左の行"));
        assert_eq!((a.ocr.as_str(), b.ocr.as_str()), ("右の行", "左の行"));
        assert_eq!(a.rubies.len(), 1);
        assert_eq!(b.rubies[0].text, "ひだり");
        assert!(a.hand && b.hand && a.ruby && b.ruby);
        assert!(a.joins.is_none() && b.joins.is_none());
        // 位置が枠の外
        assert!(split(&l, "x", 100, None, &[]).is_err());
        // テキストの位置がなければ前に全部
        let (a, b) = split(&l, "y", 300, None, &[]).unwrap();
        assert_eq!((a.text.as_str(), b.text.as_str()), ("右の行左の行", ""));
        assert_eq!(b.bbox, [100, 300, 60, 250]);
    }

    #[test]
    fn merge_lines() {
        let a = ln([130, 50, 30, 200], "上の");
        let mut b = ln([130, 260, 30, 200], "続き");
        b.conf = 0.5;
        let m = merge(&[a.clone(), b], &[]).unwrap();
        assert_eq!(m.bbox, [130, 50, 30, 410]);
        assert_eq!(m.text, "上の続き");
        assert_eq!(m.conf, 0.5);
        assert!(m.hand);
        assert!(merge(&[a], &[]).is_err());
    }

    #[test]
    fn add_position() {
        // 縦書きの3行（右から左）。2行目と3行目の間が抜けている
        let lines = vec![
            ln([300, 50, 30, 500], "一"),
            ln([260, 50, 30, 500], "二"),
            ln([180, 50, 30, 500], "四"),
            {
                let mut n = ln([20, 600, 30, 20], "12");
                n.role = "ノンブル".into();
                n
            },
        ];
        let (l, at) = add(&lines, [220, 80, 30, 470], &[]);
        assert_eq!(at, 2);
        assert!(l.hand && l.text.is_empty() && l.indent);
        // 一番右なら段の最初
        let (_, at) = add(&lines, [340, 50, 30, 500], &[]);
        assert_eq!(at, 0);
        // 一番左
        let (l, at) = add(&lines, [140, 50, 30, 500], &[]);
        assert_eq!(at, 3);
        assert!(!l.indent);
        // 段のない場所（横書きの枠）は柱・ノンブルの前
        let (_, at) = add(&lines, [50, 700, 300, 30], &[]);
        assert_eq!(at, 3);
        // ルビの印
        let marks = vec![Mark { bbox: [252, 100, 12, 30], role: "ルビ".into() }];
        assert!(add(&lines, [220, 80, 30, 470], &marks).0.ruby);
    }

    #[test]
    fn apply_add_clamps() {
        let out = apply(FrameOp::Add { bbox: [-10, 10, 50, 5000] }, vec![], &[], [400, 600]).unwrap();
        assert_eq!(out.lines[0].bbox, [0, 10, 50, 590]);
        assert!(apply(FrameOp::Add { bbox: [10, 10, 2, 50] }, vec![], &[], [400, 600]).is_err());
    }
}
