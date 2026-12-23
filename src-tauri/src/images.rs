//! 画像の配信（tbimg://localhost/full/… ・ /thumb/…）。縮小は、Mac は sips、Windows・Linux は image クレート
//! （Android 版と共通の core/src/images.rs。JPEG2000 は image クレートで読めないので、Windows・Linux では出せない）

use std::path::{Path, PathBuf};
use tombinder_core::images::{ext_of, percent_decode, Slots, THUMB_PX};
use tombinder_core::project::IMAGE_EXTS;

fn mime(path: &Path) -> &'static str {
    match ext_of(path).as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "jp2" => "image/jp2",
        _ => "image/jpeg",
    }
}

/// 縮小・JPEG化した画像を本の .thumbs/ に作る（あれば使い回す）。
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
    let _slot = SLOTS.take();
    if fresh(&dst) {
        return Some(dst);
    }
    std::fs::create_dir_all(dst.parent()?).ok()?;
    if make_jpeg(src, &dst, max_px) && dst.is_file() {
        Some(dst)
    } else {
        None
    }
}

/// src を JPEG（品質75）にして dst に書く。max_px があれば長辺をそこまで縮める（Mac は sips）
#[cfg(target_os = "macos")]
fn make_jpeg(src: &Path, dst: &Path, max_px: Option<u32>) -> bool {
    let mut cmd = std::process::Command::new("sips");
    cmd.args(["-s", "format", "jpeg", "-s", "formatOptions", "75"]);
    if let Some(px) = max_px {
        cmd.args(["-Z", &px.to_string()]);
    }
    cmd.arg(src)
        .arg("--out")
        .arg(dst)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
fn make_jpeg(src: &Path, dst: &Path, max_px: Option<u32>) -> bool {
    jpeg_by_image(src, dst, max_px).is_ok()
}

/// image クレートで JPEG にする（Windows・Linux）
#[cfg(any(not(target_os = "macos"), test))]
fn jpeg_by_image(src: &Path, dst: &Path, max_px: Option<u32>) -> Result<(), String> {
    tombinder_core::images::save_jpeg(dst, &tombinder_core::images::to_jpeg(src, max_px, 75)?)
}

/// 一度に縮める枚数
static SLOTS: Slots = Slots::new(4);

/// URL のパス部分（"/thumb/%2FUsers%2F…%2F0001.jpg"）から返す画像を決める。
/// 返すのは本の画像だけ：対象フォルダの中に本（_tomBinder/project.json）がある画像（段階7）と、
/// roots の中にある images/ の画像（段階6までの本）。
/// roots：画像を出してよい場所（本の保存先と、開いた本のフォルダ）
pub fn serve_image(roots: &[PathBuf], url_path: &str) -> Result<(Vec<u8>, &'static str), (u16, String)> {
    let rest = url_path.trim_start_matches('/');
    let (kind, enc) = rest.split_once('/').ok_or((400, "bad path".to_string()))?;
    let path = PathBuf::from(percent_decode(enc));
    let ext_ok = IMAGE_EXTS.contains(&ext_of(&path).as_str());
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
    let ext = ext_of(&canon);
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

    /// Windows・Linux の縮小（image クレート）：JPEG・PNG・TIFF を長辺 THUMB_PX の JPEG にする
    #[test]
    fn shrink_by_image() {
        let tmp = std::env::temp_dir().join(format!("tb-thumb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let img = image::RgbImage::from_fn(1200, 1800, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        for ext in ["jpg", "png", "tif"] {
            let src = tmp.join(format!("p.{ext}"));
            img.save(&src).unwrap();
            let dst = tmp.join(format!("p.{ext}.t.jpg"));
            jpeg_by_image(&src, &dst, Some(THUMB_PX)).unwrap();
            let (w, h) = image::image_dimensions(&dst).unwrap();
            assert_eq!(h, THUMB_PX, "{ext}");
            assert_eq!(w, 240, "{ext}");
            // 大きさそのまま（TIFF を表示用にするとき）
            let full = tmp.join(format!("p.{ext}.full.jpg"));
            jpeg_by_image(&src, &full, None).unwrap();
            assert_eq!(image::image_dimensions(&full).unwrap(), (1200, 1800));
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
