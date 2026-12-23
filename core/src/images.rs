//! 画像の配信（tbimg）で、Mac 版と Android 版に共通の部分：URL のパス・同時に縮める枚数・縮小。
//! 縮小（to_jpeg・save_jpeg）は機能 "shrink" を付けたときだけ入る（Mac 版は sips で縮めるので付けない）

use std::path::Path;
use std::sync::{Condvar, Mutex};

/// 一覧用の長辺
pub const THUMB_PX: u32 = 360;

/// URL の %XX を戻す
pub fn percent_decode(s: &str) -> String {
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

/// 拡張子（小文字）
pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// 同時に縮める枚数の制限。一覧を開くと一度にたくさん頼まれるので、max 枚までにして、あとは順番を待つ
pub struct Slots {
    max: usize,
    used: Mutex<usize>,
    freed: Condvar,
}

impl Slots {
    pub const fn new(max: usize) -> Slots {
        Slots { max, used: Mutex::new(0), freed: Condvar::new() }
    }
    /// 空くまで待って1枚分取る。返したものを捨てると空く
    pub fn take(&self) -> Slot<'_> {
        let mut n = self.used.lock().unwrap();
        while *n >= self.max {
            n = self.freed.wait(n).unwrap();
        }
        *n += 1;
        Slot(self)
    }
}

pub struct Slot<'a>(&'a Slots);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.used.lock().unwrap() -= 1;
        self.0.freed.notify_one();
    }
}

/// 書きかけを読まれないよう、一時ファイルに書いてから置き換える
#[cfg(feature = "shrink")]
pub fn save_jpeg(dst: &Path, jpeg: &[u8]) -> Result<(), String> {
    let tmp = dst.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, jpeg).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dst).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// 画像を JPEG にする。max_px があれば長辺をそこまで縮める
#[cfg(feature = "shrink")]
pub fn to_jpeg(src: &Path, max_px: Option<u32>, quality: u8) -> Result<Vec<u8>, String> {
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
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality)
        .encode_image(&img)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

/// 画像を読む。JPEG は長辺が px 以上になる範囲で縮小して読む（1/2・1/4・1/8。大きな画像でもメモリと時間を抑える）
#[cfg(feature = "shrink")]
fn decode(src: &Path, px: Option<u32>) -> Result<image::DynamicImage, String> {
    use image::DynamicImage;
    if !matches!(ext_of(src).as_str(), "jpg" | "jpeg") {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_path() {
        assert_eq!(percent_decode("%2FUsers%2F%E6%9C%AC%2Fa.jpg"), "/Users/本/a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("100%"), "100%");
    }

    /// 同時に取れるのは max 枚まで
    #[test]
    fn slots_limit() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let (slots, now, most) = (Slots::new(2), AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let _slot = slots.take();
                    most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    now.fetch_sub(1, SeqCst);
                });
            }
        });
        assert!(most.load(SeqCst) <= 2);
    }
}
