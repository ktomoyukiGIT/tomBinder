//! 画像の配信（tbimg://localhost/full/… ・ /thumb/…）。縮小は、Mac は sips、Windows・Linux は image クレート
//! （Android 版の mobile/src-tauri/src/images.rs と同じやり方。JPEG2000 は image クレートで読めないので、Windows・Linux では出せない）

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
    // 一覧を開くと一度にたくさん頼まれるので、縮小は同時に4つまで
    let _slot = Slot::take();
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

/// image クレートで JPEG にする（Windows・Linux）。書きかけを読まないよう、一時ファイルに書いてから置き換える
#[cfg(any(not(target_os = "macos"), test))]
fn jpeg_by_image(src: &Path, dst: &Path, max_px: Option<u32>) -> Result<(), String> {
    use image::DynamicImage;
    let img = decode(src, max_px)?;
    let img = match max_px {
        Some(px) if img.width().max(img.height()) > px => img.thumbnail(px, px),
        _ => img,
    };
    let img = match img {
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageRgb8(_) => img,
        DynamicImage::ImageLumaA8(_) | DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA16(_) => {
            DynamicImage::ImageLuma8(img.to_luma8())
        }
        other => DynamicImage::ImageRgb8(other.to_rgb8()),
    };
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 75)
        .encode_image(&img)
        .map_err(|e| e.to_string())?;
    let tmp = dst.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, &buf).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dst).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// 画像を読む。JPEG は長辺が px 以上になる範囲で縮小して読む（大きな画像でもメモリと時間を抑える。
/// mobile/src-tauri/src/images.rs の decode と同じ）
#[cfg(any(not(target_os = "macos"), test))]
fn decode(src: &Path, px: Option<u32>) -> Result<image::DynamicImage, String> {
    use image::DynamicImage;
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "jpg" | "jpeg") {
        return image::open(src).map_err(|e| e.to_string());
    }
    let f = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut dec = jpeg_decoder::Decoder::new(std::io::BufReader::new(f));
    dec.read_info().map_err(|e| e.to_string())?;
    let info = dec.info().ok_or("JPEG の情報がありません")?;
    let (w, h) = (info.width as u32, info.height as u32);
    if let Some(px) = px.filter(|&px| w.max(h) > px) {
        let s = px as f32 / w.max(h) as f32;
        let rw = ((w as f32 * s).ceil() as u32).clamp(1, u16::MAX as u32) as u16;
        let rh = ((h as f32 * s).ceil() as u32).clamp(1, u16::MAX as u32) as u16;
        dec.scale(rw, rh).map_err(|e| e.to_string())?;
    }
    let pixels = dec.decode().map_err(|e| e.to_string())?;
    let info = dec.info().ok_or("JPEG の情報がありません")?;
    let (w, h) = (info.width as u32, info.height as u32);
    use jpeg_decoder::PixelFormat::*;
    let img = match info.pixel_format {
        L8 => image::GrayImage::from_raw(w, h, pixels).map(DynamicImage::ImageLuma8),
        L16 => {
            let v: Vec<u8> = pixels.chunks_exact(2).map(|c| c[0]).collect();
            image::GrayImage::from_raw(w, h, v).map(DynamicImage::ImageLuma8)
        }
        RGB24 => image::RgbImage::from_raw(w, h, pixels).map(DynamicImage::ImageRgb8),
        CMYK32 => {
            // Adobe の CMYK JPEG は反転して入っていることが多い。おおよその色で足りる
            let v: Vec<u8> = pixels
                .chunks_exact(4)
                .flat_map(|c| {
                    let k = c[3] as u32;
                    [(c[0] as u32 * k / 255) as u8, (c[1] as u32 * k / 255) as u8, (c[2] as u32 * k / 255) as u8]
                })
                .collect();
            image::RgbImage::from_raw(w, h, v).map(DynamicImage::ImageRgb8)
        }
    };
    img.ok_or_else(|| "JPEG を読めません".to_string())
}

pub const THUMB_PX: u32 = 360;

static SLOTS: (std::sync::Mutex<usize>, std::sync::Condvar) = (std::sync::Mutex::new(0), std::sync::Condvar::new());
const SLOTS_MAX: usize = 4;

struct Slot;
impl Slot {
    fn take() -> Slot {
        let mut n = SLOTS.0.lock().unwrap();
        while *n >= SLOTS_MAX {
            n = SLOTS.1.wait(n).unwrap();
        }
        *n += 1;
        Slot
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        *SLOTS.0.lock().unwrap() -= 1;
        SLOTS.1.notify_one();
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
