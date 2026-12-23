//! 画像の配信（Android 版）：tbimg の /full/<パス>（画面用）と /thumb/<パス>（一覧用）
//!
//! 300〜600dpi の元画像はスマホには大きいので、縮めて JPEG にし、アプリの一時領域（キャッシュ）に置く。
//! 同期するフォルダには何も書かない。縮め方は Windows・Linux 版と共通（core/src/images.rs）。
//! 出すのは本の画像だけ（そのフォルダに _tomBinder/project.json がある画像）。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tombinder_core::images::{ext_of, percent_decode, save_jpeg, to_jpeg, Slots, THUMB_PX};
use tombinder_core::project::{IMAGE_EXTS, WORK_DIR};

/// 画面用の長辺（対照編集で拡大しても字が読める程度）
pub const FULL_PX: u32 = 2000;
/// キャッシュの上限（起動のたびに古いものから消す）
pub const CACHE_MAX_BYTES: u64 = 400 * 1024 * 1024;
/// 一度に縮める枚数（スマホのメモリを使いすぎないよう2枚まで）
static SLOTS: Slots = Slots::new(2);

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
    let _slot = SLOTS.take();
    if let Ok(b) = std::fs::read(&dst) {
        return Ok((b, "image/jpeg"));
    }
    let buf = to_jpeg(src, Some(px), 80)?;
    if std::fs::create_dir_all(cache).is_ok() {
        let _ = save_jpeg(&dst, &buf);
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
