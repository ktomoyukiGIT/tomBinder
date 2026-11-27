//! 画像の配信（Android 版）：tbimg の /full/<パス>（画面用）と /thumb/<パス>（一覧用）
//!
//! 300〜600dpi の元画像はスマホには大きいので、縮めて JPEG にし、アプリの一時領域（キャッシュ）に置く。
//! 同期するフォルダには何も書かない。JPEG は jpeg-decoder の縮小読み（1/2・1/4・1/8）で読んでから縮める。
//! 出すのは本の画像だけ（そのフォルダに _tomBinder/project.json がある画像）。

use image::DynamicImage;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tombinder_core::project::{IMAGE_EXTS, WORK_DIR};

/// 画面用の長辺（対照編集で拡大しても字が読める程度）
pub const FULL_PX: u32 = 2000;
/// 一覧用の長辺
pub const THUMB_PX: u32 = 360;
/// キャッシュの上限（起動のたびに古いものから消す）
pub const CACHE_MAX_BYTES: u64 = 400 * 1024 * 1024;

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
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

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// 一度に縮める枚数（スマホのメモリを使いすぎないよう2枚まで）
static SLOTS: (std::sync::Mutex<usize>, std::sync::Condvar) = (std::sync::Mutex::new(0), std::sync::Condvar::new());
const SLOTS_MAX: usize = 2;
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

/// 画像を読む。JPEG は長辺が px 以上になる範囲で縮小して読む
fn decode(src: &Path, px: u32) -> Result<DynamicImage, String> {
    if matches!(ext_of(src).as_str(), "jpg" | "jpeg") {
        let f = std::fs::File::open(src).map_err(|e| e.to_string())?;
        let mut dec = jpeg_decoder::Decoder::new(std::io::BufReader::new(f));
        dec.read_info().map_err(|e| e.to_string())?;
        let info = dec.info().ok_or("JPEG の情報がありません")?;
        let (w, h) = (info.width as u32, info.height as u32);
        if w.max(h) > px {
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
        return img.ok_or_else(|| "JPEG を読めません".to_string());
    }
    image::open(src).map_err(|e| e.to_string())
}

/// 縮めた JPEG のキャッシュの場所（元のパス・大きさ・更新日時・長辺から名前を決める）
fn cache_path(cache: &Path, src: &Path, px: u32) -> Option<PathBuf> {
    let m = std::fs::metadata(src).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let mut h = DefaultHasher::new();
    (src, m.len(), t, px).hash(&mut h);
    Some(cache.join(format!("{:016x}.jpg", h.finish())))
}

/// 長辺 px 以下の JPEG にして返す。元から小さい JPEG・PNG・WebP はそのまま
fn resized(cache: &Path, src: &Path, px: u32) -> Result<(Vec<u8>, &'static str), String> {
    let ext = ext_of(src);
    // 元から小さければそのまま（大きさはファイルの頭だけ読んで調べる）
    if let Ok((w, h)) = image::image_dimensions(src) {
        if w.max(h) <= px && matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
            let mime = match ext.as_str() {
                "png" => "image/png",
                "webp" => "image/webp",
                _ => "image/jpeg",
            };
            return std::fs::read(src).map(|b| (b, mime)).map_err(|e| e.to_string());
        }
    }
    let dst = cache_path(cache, src, px).ok_or("画像を読めません")?;
    if let Ok(b) = std::fs::read(&dst) {
        return Ok((b, "image/jpeg"));
    }
    let _slot = Slot::take();
    if let Ok(b) = std::fs::read(&dst) {
        return Ok((b, "image/jpeg"));
    }
    let img = decode(src, px)?;
    let (w, h) = (img.width(), img.height());
    let img = if w.max(h) > px { img.thumbnail(px, px) } else { img };
    let img = match img {
        DynamicImage::ImageLuma8(_) => img,
        other => DynamicImage::ImageRgb8(other.to_rgb8()),
    };
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80)
        .encode_image(&img)
        .map_err(|e| e.to_string())?;
    // 書きかけを読まないよう、一時ファイルに書いてから置き換える
    if std::fs::create_dir_all(cache).is_ok() {
        let tmp = dst.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, &buf).is_ok() {
            let _ = std::fs::rename(&tmp, &dst);
        }
    }
    Ok((buf, "image/jpeg"))
}

/// URL のパス部分（"/full/%2Fstorage%2F…%2F001.jpg"）から返す画像を決める
pub fn serve(cache: &Path, url_path: &str) -> Result<(Vec<u8>, &'static str), (u16, String)> {
    let rest = url_path.trim_start_matches('/');
    let (kind, enc) = rest.split_once('/').ok_or((400, "bad path".to_string()))?;
    let path = PathBuf::from(percent_decode(enc));
    if !IMAGE_EXTS.contains(&ext_of(&path).as_str()) {
        return Err((403, "forbidden".into()));
    }
    let canon = path.canonicalize().map_err(|_| (404, "not found".to_string()))?;
    let in_book = canon.parent().map_or(false, |p| p.join(WORK_DIR).join("project.json").is_file());
    if !in_book {
        return Err((403, "forbidden".into()));
    }
    let px = match kind {
        "full" => FULL_PX,
        "thumb" => THUMB_PX,
        _ => return Err((400, "bad kind".into())),
    };
    resized(cache, &canon, px).map_err(|e| (500, e))
}

/// キャッシュが max を超えていたら、古いものから消す
pub fn prune(cache: &Path, max: u64) {
    let Ok(rd) = std::fs::read_dir(cache) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= max * 3 / 4 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_path() {
        assert_eq!(percent_decode("%2Fstorage%2F%E6%9C%AC%2Fa.jpg"), "/storage/本/a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
    }

    /// 本の画像だけを出し、縮めたものをキャッシュに置く
    #[test]
    fn serve_resized() {
        let base = std::env::temp_dir().join(format!("tbm-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("本");
        std::fs::create_dir_all(src.join(WORK_DIR)).unwrap();
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/001.jpg");
        if !sample.is_file() {
            return; // samples は git に入れていない
        }
        std::fs::copy(&sample, src.join("001.jpg")).unwrap();
        let url = |kind: &str| format!("/{kind}/{}", src.join("001.jpg").to_string_lossy().replace('/', "%2F"));
        let cache = base.join("cache");
        // 本でないフォルダの画像は出さない
        assert_eq!(serve(&cache, &url("thumb")).unwrap_err().0, 403);
        std::fs::write(src.join(WORK_DIR).join("project.json"), "{}").unwrap();
        let (b, mime) = serve(&cache, &url("thumb")).unwrap();
        assert_eq!(mime, "image/jpeg");
        let img = image::load_from_memory(&b).unwrap();
        assert!(img.width().max(img.height()) <= THUMB_PX);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 1);
        // 2回目はキャッシュから
        assert_eq!(serve(&cache, &url("thumb")).unwrap().0, b);
        assert_eq!(serve(&cache, "/x/abc.jpg").unwrap_err().0, 404);
        let _ = std::fs::remove_dir_all(&base);
    }
}
