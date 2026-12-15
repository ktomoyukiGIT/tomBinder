//! OCRエンジンの導入（段階6、仕様書7章）
//!
//! エンジンパック（zip）＝場所を移しても動く Python（python-build-standalone）に依存ライブラリと
//! NDLOCR-Lite（ocr.py・モデル）を入れたもの。scripts/make_engine_pack.sh で作る。
//!
//! zip の中身：
//! ```text
//! tomBinder-engine/
//!   manifest.json        パックの説明（下の Manifest）
//!   python/              Python 本体と依存ライブラリ
//!   ndlocr-lite/src/     ocr.py とモデル
//!   LICENSES/  README.txt
//! ```
//! これを `settings::app_support()` の engine/（Mac は `~/Library/Application Support/tomBinder/engine/`）に展開し、
//! 設定の Python と src を合わせる。

use crate::settings::{self, Settings};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    /// パックの版（作った日付など）
    pub version: String,
    /// "macos" など（std::env::consts::OS と同じ書き方）
    pub os: String,
    /// "x86_64" ／ "aarch64"
    pub arch: String,
    /// Python 本体（パックの中の相対パス）
    pub python: String,
    /// ocr.py のあるフォルダ（パックの中の相対パス）
    pub src: String,
    #[serde(default)]
    pub python_version: String,
    #[serde(default)]
    pub onnxruntime: String,
    #[serde(default)]
    pub ndlocr: String,
}

/// エンジンパックを置く場所
pub fn pack_dir() -> PathBuf {
    settings::app_support().join("engine")
}

/// 入っているエンジンパック（なければ None）
pub fn installed() -> Option<Manifest> {
    read_manifest(&pack_dir()).ok()
}

pub fn read_manifest(root: &Path) -> Result<Manifest, String> {
    let s = std::fs::read_to_string(root.join("manifest.json")).map_err(|_| "manifest.json がありません".to_string())?;
    let m: Manifest = serde_json::from_str(&s).map_err(|e| format!("manifest.json を読めません：{e}"))?;
    if m.format != 1 {
        return Err(format!("このアプリが知らない形式のエンジンパックです（format {}）", m.format));
    }
    Ok(m)
}

/// パックの Python と src の場所
pub fn paths(root: &Path, m: &Manifest) -> (PathBuf, PathBuf) {
    (root.join(&m.python), root.join(&m.src))
}

/// zip を展開する。Mac は ditto（今までどおり）、Windows・Linux は zip クレート。
/// どちらもシンボリックリンクと実行権を保つ（Linux 用のパックの python/bin にリンクがある）
fn unzip(zip: &Path, dest: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        let out = Command::new("/usr/bin/ditto")
            .arg("-x")
            .arg("-k")
            .arg(zip)
            .arg(dest)
            .output()
            .map_err(|e| format!("展開できません：{e}"))?;
        if !out.status.success() {
            return Err(format!("展開できません：{}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(())
    } else {
        extract_zip(zip, dest)
    }
}

/// zip クレートで展開する（外へ出る名前・外を指すリンクは作らない）
fn extract_zip(zip: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip).map_err(|e| format!("展開できません：{e}"))?;
    let mut a = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| format!("zip ではありません：{e}"))?;
    a.extract(dest).map_err(|e| format!("展開できません：{e}"))
}

/// 展開したフォルダの中から manifest.json のある所を探す（直下か、1段下）
fn find_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("manifest.json").is_file() {
        return Some(dir.to_path_buf());
    }
    let mut found = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "__MACOSX" {
            continue;
        }
        if p.is_dir() && p.join("manifest.json").is_file() {
            found = Some(p);
        }
    }
    found
}

/// 動くかどうか：OS が同じで、CPU が同じか、Apple Silicon の Mac で Intel 版（Rosetta で動く）
fn check_platform(m: &Manifest) -> Result<Option<String>, String> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    if m.os != os {
        return Err(format!("このエンジンパックは {} 用です（このパソコンは {os}）", m.os));
    }
    if m.arch == arch {
        return Ok(None);
    }
    if os == "macos" && arch == "aarch64" && m.arch == "x86_64" {
        return Ok(Some("Intel 版のエンジンを Rosetta で動かします（遅くなることがあります）".into()));
    }
    Err(format!("このエンジンパックは {} 用です（このパソコンは {arch}）", m.arch))
}

#[derive(Debug, Serialize)]
pub struct InstallResult {
    pub manifest: Manifest,
    pub python: String,
    pub src: String,
    pub message: String,
}

/// エンジンパック（zip）を入れる。うまく動くと確かめてから、前のエンジンと入れ替える。
/// progress には、いま何をしているかを知らせる
pub fn install(zip: &Path, progress: impl Fn(&str)) -> Result<InstallResult, String> {
    if !zip.is_file() {
        return Err(format!("ファイルがありません：{}", zip.display()));
    }
    let base = settings::app_support();
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let work = base.join(".engine-unpack");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = install_in(zip, &work, &progress);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn install_in(zip: &Path, work: &Path, progress: &impl Fn(&str)) -> Result<InstallResult, String> {
    progress("展開しています（1〜2分かかることがあります）…");
    unzip(zip, work)?;
    let root = find_root(work).ok_or("エンジンパックではありません（manifest.json がありません）")?;
    let m = read_manifest(&root)?;
    let note = check_platform(&m)?;
    let (py, src) = paths(&root, &m);
    if !py.is_file() {
        return Err(format!("パックの中に Python がありません（{}）", m.python));
    }
    if !src.join("ocr.py").is_file() {
        return Err(format!("パックの中に ocr.py がありません（{}）", m.src));
    }
    if cfg!(target_os = "macos") {
        // ダウンロードした zip から出したファイルに「隔離」の印が付いていると、Python が起動できないことがある
        let _ = Command::new("/usr/bin/xattr").args(["-dr", "com.apple.quarantine"]).arg(&root).output();
    }

    progress("動作を確かめています…");
    let probe = Settings {
        python: py.to_string_lossy().into(),
        ndlocr_src: src.to_string_lossy().into(),
        library_dir: String::new(),
        update_check: false,
    };
    let st = settings::check_engine(&probe);
    if !st.ok {
        return Err(format!("このエンジンパックは動きませんでした。\n{}", st.message));
    }

    progress("入れ替えています…");
    let dest = pack_dir();
    let old = settings::app_support().join(".engine-old");
    let _ = std::fs::remove_dir_all(&old);
    if dest.exists() {
        std::fs::rename(&dest, &old).map_err(|e| format!("前のエンジンを動かせません：{e}"))?;
    }
    if let Err(e) = std::fs::rename(&root, &dest) {
        // 失敗したら前のエンジンを戻す
        if old.exists() {
            let _ = std::fs::rename(&old, &dest);
        }
        return Err(format!("エンジンを置けません：{e}"));
    }
    let _ = std::fs::remove_dir_all(&old);

    let (py, src) = paths(&dest, &m);
    let mut message = format!(
        "OCRエンジンを入れました（エンジンパック {}・Python {}・onnxruntime {}）",
        m.version, m.python_version, m.onnxruntime
    );
    if let Some(n) = note {
        message += &format!("\n{n}");
    }
    Ok(InstallResult {
        manifest: m,
        python: py.to_string_lossy().into(),
        src: src.to_string_lossy().into(),
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// zip クレートでの展開（Windows・Linux で使う）：中のフォルダ・実行権・リンクが戻るか
    #[test]
    fn extract_keeps_tree() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("tb-unzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let zp = tmp.join("pack.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o755);
        w.add_directory("tomBinder-engine/python/bin/", opt).unwrap();
        w.start_file("tomBinder-engine/python/bin/python3.12", opt).unwrap();
        w.write_all(b"#!py").unwrap();
        // Windows はリンクを作るのに許可が要る（Windows 用のパックにリンクはない）ので、Mac・Linux だけ
        #[cfg(unix)]
        w.add_symlink("tomBinder-engine/python/bin/python3", "python3.12", opt).unwrap();
        w.start_file("tomBinder-engine/manifest.json", opt.unix_permissions(0o644)).unwrap();
        w.write_all(b"{}").unwrap();
        w.finish().unwrap();
        let out = tmp.join("out");
        std::fs::create_dir_all(&out).unwrap();
        extract_zip(&zp, &out).unwrap();
        let root = find_root(&out).expect("manifest.json");
        let py = root.join("python/bin/python3.12");
        assert_eq!(std::fs::read(&py).unwrap(), b"#!py");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&py).unwrap().permissions().mode() & 0o777, 0o755);
            let link = root.join("python/bin/python3");
            assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read(&link).unwrap(), b"#!py");
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn manifest(os: &str, arch: &str) -> Manifest {
        Manifest {
            format: 1,
            version: "test".into(),
            os: os.into(),
            arch: arch.into(),
            python: "python/bin/python3.12".into(),
            src: "ndlocr-lite/src".into(),
            python_version: String::new(),
            onnxruntime: String::new(),
            ndlocr: String::new(),
        }
    }

    #[test]
    fn platform() {
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        assert!(check_platform(&manifest(os, arch)).unwrap().is_none());
        assert!(check_platform(&manifest("windows-none", arch)).is_err());
        assert!(check_platform(&manifest(os, "riscv")).is_err());
    }

    #[test]
    fn root_and_manifest() {
        let dir = std::env::temp_dir().join(format!("tb-engine-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = dir.join("tomBinder-engine");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir_all(dir.join("__MACOSX")).unwrap();
        assert!(find_root(&dir).is_none());
        let m = manifest("macos", "x86_64");
        std::fs::write(inner.join("manifest.json"), serde_json::to_string(&m).unwrap()).unwrap();
        let root = find_root(&dir).unwrap();
        assert_eq!(root, inner);
        let r = read_manifest(&root).unwrap();
        assert_eq!(r.src, "ndlocr-lite/src");
        std::fs::write(inner.join("manifest.json"), r#"{"format":2,"version":"","os":"","arch":"","python":"","src":""}"#).unwrap();
        assert!(read_manifest(&root).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 実際のエンジンパックを入れて、ocr.py で画像を1枚読む。
    /// TB_ENGINE_ZIP=<zip> TB_IMAGE=<画像> cargo test engine_e2e -- --ignored --nocapture
    /// （HOME を一時フォルダに変えて動かすので、本物の設定やエンジンには触らない。Mac と Linux だけ）
    #[test]
    #[ignore]
    fn engine_e2e() {
        let zip = PathBuf::from(std::env::var("TB_ENGINE_ZIP").expect("TB_ENGINE_ZIP"));
        let home = std::env::temp_dir().join(format!("tb-engine-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("HOME", &home);
        std::env::remove_var("XDG_DATA_HOME"); // Linux：~/.local/share を HOME の下にする
        let t = std::time::Instant::now();
        let r = install(&zip, |m| println!("  {m}")).expect("install");
        println!("{}（{:.1}秒）", r.message, t.elapsed().as_secs_f32());
        assert!(installed().is_some());
        // 既定の設定がパックを指す
        let s = Settings::default();
        assert_eq!(s.python, r.python);
        let st = settings::check_engine(&s);
        println!("{}", st.message);
        assert!(st.ok);
        // もう一度入れても（入れ替え）動く
        install(&zip, |_| {}).expect("reinstall");
        if let Ok(img) = std::env::var("TB_IMAGE") {
            let src = home.join("in");
            let out = home.join("out");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&out).unwrap();
            std::fs::copy(&img, src.join("p.jpg")).unwrap();
            let o = settings::python_command(&s)
                .arg("ocr.py")
                .arg("--sourcedir")
                .arg(&src)
                .arg("--output")
                .arg(&out)
                .output()
                .unwrap();
            println!("{}", String::from_utf8_lossy(&o.stderr).lines().rev().take(3).collect::<Vec<_>>().join("\n"));
            let txt = std::fs::read_to_string(out.join("p.txt")).expect("p.txt");
            println!("--- OCR ---\n{}", txt.chars().take(200).collect::<String>());
            assert!(out.join("p.xml").is_file());
        }
        let _ = std::fs::remove_dir_all(&home);
    }
}
