//! 画像の配信（tbimg://localhost/full/… ・ /thumb/…）。縮小は macOS の sips（Mac 専用）

use std::path::{Path, PathBuf};
use tombinder_core::project::IMAGE_EXTS;


fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime(path: &Path) -> &'static str {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("tif") | Some("tiff") => "image/tiff",
        Some("jp2") => "image/jp2",
        _ => "image/jpeg",
    }
}

/// macOS の sips で縮小・JPEG化した画像を本の .thumbs/ に作る（あれば使い回す）。
/// max_px が None なら大きさはそのまま（TIFF・JPEG2000 を表示用にJPEG化するとき）。
/// 対象フォルダの中の本（段階7）では、作業用フォルダの .thumbs/ に元のファイル名で作る
fn cached_jpeg(src: &Path, max_px: Option<u32>) -> Option<PathBuf> {
    let parent = src.parent()?;
    let inplace = parent.join(crate::project::WORK_DIR);
    let (thumbs, stem) = if inplace.is_dir() {
        (inplace.join(".thumbs"), src.file_name()?.to_string_lossy().to_string())
    } else {
        (parent.parent()?.join(".thumbs"), src.file_stem()?.to_string_lossy().to_string())
    };
    let name = match max_px {
        Some(px) => format!("{stem}.t{px}.jpg"),
        None => format!("{stem}.full.jpg"),
    };
    let dst = thumbs.join(name);
    let fresh = |d: &Path| -> bool {
        match (std::fs::metadata(d).and_then(|m| m.modified()), std::fs::metadata(src).and_then(|m| m.modified())) {
            (Ok(a), Ok(b)) => a >= b,
            _ => false,
        }
    };
    if fresh(&dst) {
        return Some(dst);
    }
    // 一覧を開くと一度にたくさん頼まれるので、sips は同時に4つまで
    let _slot = SipsSlot::take();
    if fresh(&dst) {
        return Some(dst);
    }
    std::fs::create_dir_all(dst.parent()?).ok()?;
    let mut cmd = std::process::Command::new("sips");
    cmd.args(["-s", "format", "jpeg", "-s", "formatOptions", "75"]);
    if let Some(px) = max_px {
        cmd.args(["-Z", &px.to_string()]);
    }
    let ok = cmd
        .arg(src)
        .arg("--out")
        .arg(&dst)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok && dst.is_file() {
        Some(dst)
    } else {
        None
    }
}

pub const THUMB_PX: u32 = 360;

static SIPS: (std::sync::Mutex<usize>, std::sync::Condvar) = (std::sync::Mutex::new(0), std::sync::Condvar::new());
const SIPS_MAX: usize = 4;

struct SipsSlot;
impl SipsSlot {
    fn take() -> SipsSlot {
        let mut n = SIPS.0.lock().unwrap();
        while *n >= SIPS_MAX {
            n = SIPS.1.wait(n).unwrap();
        }
        *n += 1;
        SipsSlot
    }
}
impl Drop for SipsSlot {
    fn drop(&mut self) {
        *SIPS.0.lock().unwrap() -= 1;
        SIPS.1.notify_one();
    }
}

/// URL のパス部分（"/thumb/%2FUsers%2F…%2F0001.jpg"）から返す画像を決める。
/// 返すのは本の画像だけ：対象フォルダの中に本（_tomBinder/project.json）がある画像（段階7）と、
/// roots の中にある images/ の画像（段階6までの本）。
/// roots：画像を出してよい場所（本の保存先と、開いた本のフォルダ）
pub fn serve_image(roots: &[PathBuf], url_path: &str) -> Result<(Vec<u8>, &'static str), (u16, String)> {
    let rest = url_path.trim_start_matches('/');
    let (kind, enc) = rest.split_once('/').ok_or((400, "bad path".to_string()))?;
    let path = PathBuf::from(percent_decode(enc));
    let ext_ok = path
        .extension()
        .map(|e| IMAGE_EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false);
    let in_images = path.parent().and_then(|p| p.file_name()).map_or(false, |n| n == "images");
    let canon = path.canonicalize().map_err(|_| (404, "not found".to_string()))?;
    let allowed = roots
        .iter()
        .any(|r| canon.starts_with(r.canonicalize().unwrap_or_else(|_| r.to_path_buf())));
    let inplace = canon
        .parent()
        .map_or(false, |p| p.join(crate::project::WORK_DIR).join("project.json").is_file());
    if !ext_ok || !(inplace || (in_images && allowed)) {
        return Err((403, "forbidden".into()));
    }
    let ext = canon.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let file = match kind {
        "thumb" => cached_jpeg(&canon, Some(THUMB_PX)).unwrap_or_else(|| canon.clone()),
        "full" if matches!(ext.as_str(), "tif" | "tiff" | "jp2" | "bmp") => {
            cached_jpeg(&canon, None).unwrap_or_else(|| canon.clone())
        }
        "full" => canon.clone(),
        _ => return Err((400, "bad kind".into())),
    };
    let bytes = std::fs::read(&file).map_err(|e| (500, e.to_string()))?;
    Ok((bytes, mime(&file)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode() {
        assert_eq!(percent_decode("%2FUsers%2F%E6%9C%AC%2Fa.jpg"), "/Users/本/a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("100%"), "100%");
    }

}
