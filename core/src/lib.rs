//! tomBinder の中心部（段階8で切り出し）。Mac 版（src-tauri）と Android 版（mobile/src-tauri）で共有する。
//! ファイルの読み書きは std::fs だけを使い、OS 専用の部分（sips・OCR・メニュー・ゴミ箱など）は持たない。
//!
//! - convert：ページの形（Page・Line）、NDLOCR-Lite の XML からの変換、取り込み時の整え
//! - library：本の一覧、ページの読み込み・保存
//! - binder：結合・書き出し・ページのプレビュー
//! - project：本のフォルダ（project.json）、本を作る・移す
//! - ruby：ルビの割り当てと本文への挿入
//! - shelf：本棚（works.json）とフォルダの判定
//! - conflict：両方で直したページ（Syncthing の食い違い）の選択（段階8の③）
//! - frames：行の枠を手で直す（足す・分ける・まとめる。段階9）
//! - search：本全体の検索・置換と本の規則（段階10③）
//! - proof：校正（本全体の怪しい所の一覧・候補で直す・これは正しい）
//! - imgcheck：画像で調べた結果（校正の「読み直しの違い」「・の抜け」「パ行・バ行」「ページの順」）
//! - differ：画像を読み直した行と今の行の違う所（校正の「読み直しの違い」）
//! - images：画像の配信に共通の部分（URL のパス・縮小）

pub mod binder;
pub mod conflict;
pub mod differ;
pub mod frames;
pub mod images;
pub mod imgcheck;
pub mod convert;
pub mod library;
pub mod indents;
pub mod missing;
pub mod project;
pub mod proof;
pub mod ruby;
pub mod search;
pub mod shelf;
