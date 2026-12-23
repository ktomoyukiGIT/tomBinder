//! アプリの設定（OCRエンジンの場所、本の保存先）

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// NDLOCR-Lite 用の Python（venv 内の python）
    pub python: String,
    /// NDLOCR-Lite の src フォルダ（ocr.py がある場所）
    pub ndlocr_src: String,
    /// 本のフォルダを作る場所
    pub library_dir: String,
    /// NDLOCR-Lite の新しい公開版を知らせる（update.rs）
    #[serde(default = "yes")]
    pub update_check: bool,
}

fn yes() -> bool {
    true
}

#[cfg(target_os = "macos")]
fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()))
}

/// アプリのデータの置き場所（エンジン・read_ruby.py など）
#[cfg(target_os = "macos")]
pub fn app_support() -> PathBuf {
    home().join("Library/Application Support/tomBinder")
}

/// アプリのデータの置き場所（Windows は %APPDATA%\tomBinder、Linux は ~/.local/share/tomBinder）
#[cfg(not(target_os = "macos"))]
pub fn app_support() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("tomBinder")
}

/// 本のフォルダを作る場所の初期値（書類のフォルダの中の tomBinder）
#[cfg(target_os = "macos")]
fn default_library() -> PathBuf {
    home().join("Documents/tomBinder")
}

#[cfg(not(target_os = "macos"))]
fn default_library() -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(std::env::temp_dir)
        .join("tomBinder")
}

/// setup_ndlocr.sh が作る仮想環境の Python（Windows だけ Scripts\python.exe）
fn venv_python(base: &Path) -> PathBuf {
    if cfg!(windows) {
        base.join(".venv").join("Scripts").join("python.exe")
    } else {
        base.join(".venv/bin/python")
    }
}

/// scripts/setup_ndlocr.sh が導入する場所（開発用）
pub fn engine_base() -> PathBuf {
    app_support().join("ndlocr-lite")
}

impl Default for Settings {
    /// エンジンパック（段階6）が入っていればそれを、なければ setup_ndlocr.sh の場所を使う
    fn default() -> Self {
        let (python, src) = match crate::engine::installed() {
            Some(m) => crate::engine::paths(&crate::engine::pack_dir(), &m),
            None => {
                let base = engine_base();
                (venv_python(&base), base.join("src"))
            }
        };
        Settings {
            python: python.to_string_lossy().into(),
            ndlocr_src: src.to_string_lossy().into(),
            library_dir: default_library().to_string_lossy().into(),
            update_check: true,
        }
    }
}

/// アプリに埋め込んだ Python のスクリプトを、データの場所に書き出す（同じ中身ならそのまま）
pub fn write_script(name: &str, body: &str) -> Result<PathBuf, String> {
    let dir = app_support();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(name);
    if std::fs::read_to_string(&p).ok().as_deref() != Some(body) {
        std::fs::write(&p, body).map_err(|e| format!("{name} を書き出せません：{e}"))?;
    }
    Ok(p)
}

/// 文字認識モデルを使うスクリプト。モデルを用意する ndl_models.py（共有）も隣に書き出す
pub fn write_ndl_script(name: &str, body: &str) -> Result<PathBuf, String> {
    write_script("ndl_models.py", include_str!("../../scripts/ndl_models.py"))?;
    write_script(name, body)
}

/// NDLOCR-Lite の Python を呼ぶコマンド（作業フォルダは src。利用者の ~/.local の
/// ライブラリが混ざらないようにし、出力は UTF-8・行ごとに流す）
pub fn python_command(s: &Settings) -> Command {
    let mut c = Command::new(&s.python);
    c.current_dir(&s.ndlocr_src)
        .env("PYTHONNOUSERSITE", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        // onnxruntime が組み替えたモデルの置き場所（ndl_models.py。約110MB。消しても作り直される）
        .env("TB_MODEL_CACHE", app_support().join("model-cache"));
    hide_console(&mut c);
    c
}

/// Windows で、ほかのプログラムを呼ぶたびに黒い窓（コンソール）が出ないようにする（Mac・Linux では何もしない）
pub fn hide_console(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = c;
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    settings_path(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let p = settings_path(app)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    tombinder_core::library::write_atomic(&p, json).map_err(|e| e.to_string())
}

/// 設定の Python がエンジンパックのものなら「エンジンパック 版・」
fn pack_label(s: &Settings) -> String {
    let dir = crate::engine::pack_dir();
    match crate::engine::installed() {
        Some(m) if Path::new(&s.python).starts_with(&dir) => format!("エンジンパック {}・", m.version),
        _ => String::new(),
    }
}

#[derive(Debug, Serialize)]
pub struct EngineStatus {
    pub ok: bool,
    pub message: String,
}

/// OCRエンジンが使えるかを確かめる
pub fn check_engine(s: &Settings) -> EngineStatus {
    let src = Path::new(&s.ndlocr_src);
    if !Path::new(&s.python).is_file() {
        return EngineStatus {
            ok: false,
            message: format!(
                "OCRエンジンが入っていません。\n「OCRエンジンを入れる…」で、エンジンパック（zip）を選んでください。\n（Python が見つかりません：{}）",
                s.python
            ),
        };
    }
    if !src.join("ocr.py").is_file() {
        return EngineStatus {
            ok: false,
            message: format!("ocr.py が見つかりません：{}", src.display()),
        };
    }
    let has_model = std::fs::read_dir(src.join("model"))
        .map(|rd| {
            rd.flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("deim"))
        })
        .unwrap_or(false);
    if !has_model {
        return EngineStatus {
            ok: false,
            message: "モデルファイル（src/model/*.onnx）が見つかりません。".into(),
        };
    }
    let out = python_command(s)
        .args([
            "-c",
            "import onnxruntime, PIL, lxml, yaml, numpy, cv2, networkx; print(onnxruntime.__version__)",
        ])
        .output();
    match out {
        Ok(o) if o.status.success() => EngineStatus {
            ok: true,
            message: format!(
                "NDLOCR-Lite 使用可（{}{}onnxruntime {}）",
                crate::update::installed_version(src).map(|v| v + "・").unwrap_or_default(),
                pack_label(s),
                String::from_utf8_lossy(&o.stdout).trim()
            ),
        },
        Ok(o) => EngineStatus {
            ok: false,
            message: format!(
                "Python のライブラリが足りません：\n{}",
                String::from_utf8_lossy(&o.stderr)
                    .lines()
                    .last()
                    .unwrap_or("")
            ),
        },
        Err(e) => EngineStatus {
            ok: false,
            message: format!("Python を起動できません：{e}"),
        },
    }
}
