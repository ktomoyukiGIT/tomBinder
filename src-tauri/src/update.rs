//! NDLOCR-Lite の新しい公開版のお知らせ（仕様書7章）
//!
//! 入っている版（src の version.py）と、GitHub の最新の公開版（試しの版は入らない）を版の番号で比べる。
//! 見に行くのは1日1回まで。つながらないときは何も知らせない。知らせるだけで、エンジンは変えない。

use crate::settings::{self, Settings};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const LATEST_API: &str = "https://api.github.com/repos/ndl-lab/ndlocr-lite/releases/latest";
/// 最新の公開版のページ
pub const RELEASE_PAGE: &str = "https://github.com/ndl-lab/ndlocr-lite/releases/latest";
const DAY: u64 = 24 * 60 * 60;

/// 見に行った結果の控え（設定と同じフォルダの ndlocr-update.json）
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Cache {
    /// 最後に見に行けた時刻（1970年からの秒）
    checked: u64,
    /// そのときの最新の公開版
    latest: String,
    /// 「この版は知らせない」とした版
    hidden: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub current: String,
    pub latest: String,
    /// true なら新しい版が出ている。false なら今の版が最新
    pub newer: bool,
}

/// 「2.0.0」「v2.0.0」を数の並びにする。番号だけでないもの（2.1.0-preview など）と 0.0.0（仮の値）は None
fn parse(v: &str) -> Option<Vec<u64>> {
    let v = v.trim();
    let mut n = v.strip_prefix('v').unwrap_or(v).split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?;
    // 2.1 と 2.1.0 は同じ版
    while n.last() == Some(&0) {
        n.pop();
    }
    (!n.is_empty()).then_some(n)
}

/// 入っている NDLOCR-Lite の版（version.py の __version__）。分からなければ None
pub fn installed_version(src: &Path) -> Option<String> {
    let s = std::fs::read_to_string(src.join("version.py")).ok()?;
    let v = s.lines().find_map(|l| l.strip_prefix("__version__")?.trim_start().strip_prefix('='))?;
    let v = v.trim().trim_matches(['"', '\'']);
    parse(v).map(|_| v.to_string())
}

/// 画面に出すこと：新しい版が出ている（「知らせない」とした版なら出さない）か、今の版が最新か。
/// 「最新」は、1日以内に見に行けたとき（fresh）だけ言う
fn compare(current: &str, c: &Cache, fresh: bool) -> Option<Update> {
    let newer = parse(&c.latest)? > parse(current)?;
    let show = if newer { c.latest != c.hidden } else { fresh };
    show.then(|| Update { current: current.into(), latest: c.latest.clone(), newer })
}

/// 見に行くか：前に見てから1日たったか、時計が戻っているとき
fn due(checked: u64, now: u64) -> bool {
    now < checked || now - checked >= DAY
}

/// GitHub の最新の公開版の番号（curl は Mac・Windows 10 以降に入っている。ないときは知らせないだけ）
fn fetch() -> Option<String> {
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--max-time", "10", "-A", "tomBinder", "-H", "Accept: application/vnd.github+json", LATEST_API]);
    settings::hide_console(&mut c);
    let out = c.output().ok().filter(|o| o.status.success())?;
    tag_of(&out.stdout)
}

fn tag_of(json: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let tag = v["tag_name"].as_str()?;
    parse(tag)?;
    Some(tag.strip_prefix('v').unwrap_or(tag).to_string())
}

fn cache_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("ndlocr-update.json"))
}

fn load(app: &AppHandle) -> Cache {
    cache_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn store(app: &AppHandle, c: &Cache) -> Result<(), String> {
    let p = cache_path(app).ok_or("設定のフォルダが分かりません")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    tombinder_core::library::write_atomic(&p, json).map_err(|e| e.to_string())
}

/// 新しい公開版があるか、今の版が最新か。分からなければ None
pub fn check(app: &AppHandle, s: &Settings) -> Option<Update> {
    if !s.update_check {
        return None;
    }
    let current = installed_version(Path::new(&s.ndlocr_src))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if due(load(app).checked, now) {
        if let Some(latest) = fetch() {
            // 待っている間に「知らせない」を押していることがあるので、読み直してから書く
            let c = Cache { checked: now, latest, ..load(app) };
            let _ = store(app, &c);
        }
    }
    let c = load(app);
    compare(&current, &c, !due(c.checked, now))
}

/// この版はもう知らせない
pub fn hide(app: &AppHandle, version: String) -> Result<(), String> {
    store(app, &Cache { hidden: version, ..load(app) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(latest: &str, hidden: &str) -> Cache {
        Cache { checked: 0, latest: latest.into(), hidden: hidden.into() }
    }

    #[test]
    fn compare_versions() {
        // 出すこと：Some(true)＝新しい版がある、Some(false)＝最新、None＝何も出さない
        let f = |cur: &str, latest: &str, hidden: &str, fresh: bool| compare(cur, &c(latest, hidden), fresh).map(|u| u.newer);
        assert_eq!(f("2.0.0", "2.1.0", "", true), Some(true));
        assert_eq!(f("2.9.0", "2.10.0", "", true), Some(true)); // 文字でなく数で比べる
        assert_eq!(f("2.0.0", "2.0.0", "", true), Some(false));
        assert_eq!(f("2.0", "2.0.0", "", true), Some(false));
        assert_eq!(f("2.1.0", "2.0.0", "", true), Some(false));
        assert_eq!(f("2.0.0", "2.1.0-preview", "", true), None);
        assert_eq!(f("2.0.0", "", "", true), None); // まだ見に行けていない
        // 「知らせない」はその版だけ。新しい版があるので「最新」とも言わない
        assert_eq!(f("2.0.0", "2.1.0", "2.1.0", true), None);
        assert_eq!(f("2.0.0", "2.2.0", "2.1.0", true), Some(true));
        // 見に行けずに1日以上たった控えでは「最新」と言わない
        assert_eq!(f("2.0.0", "2.0.0", "", false), None);
        assert_eq!(f("2.0.0", "2.1.0", "", false), Some(true));
    }

    #[test]
    fn read_versions() {
        assert_eq!(tag_of(br#"{"tag_name":"v2.1.0"}"#).as_deref(), Some("2.1.0"));
        assert_eq!(tag_of(br#"{"message":"rate limit"}"#), None);
        assert_eq!(tag_of(b"<html>"), None);
        assert!(!due(1000, 1000 + DAY - 1) && due(1000, 1000 + DAY) && due(1000, 10));

        let dir = std::env::temp_dir().join(format!("tb-ver-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |s: &str| std::fs::write(dir.join("version.py"), s).unwrap();
        write("\"\"\"Application version.\n\"\"\"\n\n__version__ = \"2.0.0\"");
        assert_eq!(installed_version(&dir).as_deref(), Some("2.0.0"));
        write("__version__ = '0.0.0'\n");
        assert_eq!(installed_version(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(installed_version(&dir), None);
    }

    /// 本物の GitHub に見に行く（ふだんは動かさない）：cargo test -- --ignored fetch_latest
    #[test]
    #[ignore]
    fn fetch_latest() {
        let v = fetch().expect("最新の版が取れません");
        println!("{v}");
        assert!(parse(&v).is_some());
    }
}
