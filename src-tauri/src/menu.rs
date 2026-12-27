//! メニューバーと右クリックメニュー（段階6、仕様書8章）
//!
//! - 項目を選ぶと、画面に "menu" イベントで項目の id を知らせる（動作は画面側 ui/menu.js）
//! - 使えるか（灰色か）・チェックの有無は、画面の状態に合わせて画面側から menu_state で変える
//! - 右クリックメニューは画面側が中身を決めて popup_menu で出す。id には "ctx." を付けて区別する

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::menu::{
    AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu,
    SubmenuBuilder,
};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, Window, Wry};

/// id → 項目（使える・チェックを後から変えるため）
#[derive(Default)]
pub struct MenuItems(pub Mutex<HashMap<String, MenuItemKind<Wry>>>);

struct Builder<'a> {
    app: &'a AppHandle,
    map: HashMap<String, MenuItemKind<Wry>>,
}

impl<'a> Builder<'a> {
    /// 普通の項目。最初は灰色（画面が状態を送ってきてから使えるようにする）。ただし always は最初から使える
    fn it(&mut self, id: &str, label: &str, accel: Option<&str>) -> tauri::Result<MenuItem<Wry>> {
        let enabled = ALWAYS.contains(&id);
        let m = MenuItem::with_id(self.app, id, label, enabled, accel)?;
        self.map.insert(id.into(), MenuItemKind::MenuItem(m.clone()));
        Ok(m)
    }
    /// チェックの付く項目
    fn ck(&mut self, id: &str, label: &str, accel: Option<&str>) -> tauri::Result<CheckMenuItem<Wry>> {
        let enabled = ALWAYS.contains(&id);
        let m = CheckMenuItem::with_id(self.app, id, label, enabled, false, accel)?;
        self.map.insert(id.into(), MenuItemKind::Check(m.clone()));
        Ok(m)
    }
}

/// フォルダを見るアプリで表示する、の言葉（ui/main.js の REVEAL_LABEL と同じ）
pub const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Finderで表示"
} else if cfg!(windows) {
    "エクスプローラーで表示"
} else {
    "ファイルマネージャーで表示"
};

/// 画面の状態に関係なく、最初から使える項目
const ALWAYS: &[&str] = &["settings", "view_shelf", "view_ocr", "open_book", "open_folder", "open_pdf", "install_engine"];

/// 注記＞ほかの文字飾り（id と名前）。ui/editor.js の WRAPS と同じ種類
const ANNOT_DECOS: [(&str, &str); 14] = [
    ("annot:wsesame", "白ゴマ傍点"), ("annot:circle", "丸傍点"), ("annot:wcircle", "白丸傍点"),
    ("annot:bousen2", "二重傍線"), ("annot:kusari", "鎖線"), ("annot:hasen", "破線"), ("annot:nami", "波線"),
    ("annot:italic", "斜体"), ("annot:small2", "２段階小さな文字"), ("annot:large", "１段階大きな文字"), ("annot:large2", "２段階大きな文字"),
    ("annot:h1", "大見出し"), ("annot:h2", "中見出し"), ("annot:h3", "小見出し"),
];

/// 役割（編集＞行の役割）。ui の ROLES と同じ順
pub const ROLES: [&str; 7] = ["本文", "見出し", "柱", "ノンブル", "その他", "割注", "無視"];

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let mut b = Builder { app, map: HashMap::new() };

    // ── アプリ（macOS では最初のメニューがアプリ名のメニューになる。Windows・Linux にはないので、
    //    設定…と終了はファイル、about はヘルプに置く）
    let about = AboutMetadata {
        name: Some("tomBinder".into()),
        version: Some(app.package_info().version.to_string()),
        comments: Some("自炊した縦書き書籍の画像をOCRし、修正して1冊にまとめるアプリ".into()),
        credits: Some(
            "OCR：NDLOCR-Lite（国立国会図書館 NDLラボ、CC BY 4.0）\n\
             同梱モデルは DINOv3 License にも従います。"
                .into(),
        ),
        ..Default::default()
    };
    let settings = b.it("settings", "設定…", Some("CmdOrCtrl+Comma"))?;
    #[cfg(target_os = "macos")]
    let app_menu = SubmenuBuilder::new(app, "tomBinder")
        .about(Some(about))
        .separator()
        .item(&settings)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    // ── ファイル
    let file = SubmenuBuilder::new(app, "ファイル")
        .item(&b.it("view_shelf", "本棚", Some("CmdOrCtrl+1"))?)
        .item(&b.it("view_ocr", "一括OCR", Some("CmdOrCtrl+2"))?)
        .separator()
        .item(&b.it("open_book", "開く…", Some("CmdOrCtrl+O"))?)
        .separator()
        .item(&b.it("open_folder", "画像フォルダを選んでOCR…", Some("CmdOrCtrl+Shift+O"))?)
        .item(&b.it("open_pdf", "PDFを選んでOCR…", None)?)
        .item(&b.it("install_engine", "OCRエンジンを入れる…", None)?)
        .separator()
        .item(&b.it("read_ruby", "ルビを読む", None)?)
        .item(&b.it("export", "書き出し…", Some("CmdOrCtrl+Shift+E"))?)
        .item(&b.it("reveal", REVEAL_LABEL, None)?)
        .separator()
        .item(&b.it("save", "保存", Some("CmdOrCtrl+S"))?);
    #[cfg(not(target_os = "macos"))]
    let file = file.separator().item(&settings).separator().quit_with_text("終了");
    let file = file.build()?;

    // ── 編集（取り消し〜すべて選択は標準のもの）
    let mut roles: Vec<CheckMenuItem<Wry>> = Vec::new();
    for (i, r) in ROLES.iter().enumerate() {
        let accel = format!("CmdOrCtrl+Alt+{}", i + 1);
        roles.push(b.ck(&format!("role:{r}"), r, Some(&accel))?);
    }
    let role_refs: Vec<&dyn IsMenuItem<Wry>> = roles.iter().map(|m| m as &dyn IsMenuItem<Wry>).collect();
    let role_menu = Submenu::with_items(app, "行の役割", true, &role_refs)?;
    let edit = SubmenuBuilder::new(app, "編集")
        .undo_with_text("取り消す")
        .redo_with_text("やり直す")
        .separator()
        .cut_with_text("カット")
        .copy_with_text("コピー")
        .paste_with_text("ペースト")
        .select_all_with_text("すべてを選択")
        .separator()
        .item(&b.it("search", "検索と置換…", Some("CmdOrCtrl+F"))?)
        .item(&b.it("rules", "この本の規則…", None)?)
        .item(&b.it("proof", "校正…", Some("CmdOrCtrl+Shift+F"))?)
        .item(&b.it("trail_next", "一覧の次の箇所", Some("CmdOrCtrl+G"))?)
        .item(&b.it("trail_prev", "一覧の前の箇所", Some("CmdOrCtrl+Shift+G"))?)
        .separator()
        .item(&role_menu)
        .item(&b.ck("indent", "段落の頭（字下げあり）", None)?)
        .item(&b.ck("join", "次の行につなぐ", Some("CmdOrCtrl+K"))?)
        .item(&b.ck("continues", "次のページに続く", Some("CmdOrCtrl+Alt+K"))?)
        .item(&b.it("blank_cycle", "この後に空行（なし→１→２→３）", Some("CmdOrCtrl+Shift+K"))?)
        .separator()
        .item(&b.it("ruby_all", "読み取ったルビをすべて入れる", None)?)
        .item(&b.it("reocr_line", "選んだ行を読み直す", Some("CmdOrCtrl+Shift+L"))?)
        .item(&b.it("reocr_page", "このページをOCRし直す…", None)?)
        .separator()
        // 行の枠を手で直す（段階9）
        .item(&b.ck("frame_mode", "枠を直す", Some("CmdOrCtrl+Alt+F"))?)
        .item(&b.it("frame_split", "枠を分ける", None)?)
        .item(&b.it("frame_merge", "選んだ行の枠をまとめる", None)?)
        .item(&b.it("frame_delete", "選んだ行（枠）を消す", None)?)
        .item(&b.it("frame_undo", "枠の操作を取り消す", Some("CmdOrCtrl+Alt+Z"))?)
        .separator()
        // 本文に入れない所
        .item(&b.ck("frame_ignore", "ここは無視（囲んで選ぶ）", None)?)
        .item(&b.ck("picture", "このページは画像", None)?)
        .separator()
        .item(&b.ck("status", "確認済み", None)?)
        .build()?;

    // ── 注記（段階7で拡充。id は ui/editor.js の applyAnnot の種類。「:n」は字数、「.open」「.close」は範囲の始まり・終わりだけ）
    let sub = |b: &mut Builder, label: &str, items: &[(String, String)]| -> tauri::Result<Submenu<Wry>> {
        let ms: Vec<MenuItem<Wry>> = items.iter().map(|(id, l)| b.it(id, l, None)).collect::<tauri::Result<_>>()?;
        let refs: Vec<&dyn IsMenuItem<Wry>> = ms.iter().map(|m| m as &dyn IsMenuItem<Wry>).collect();
        Submenu::with_items(app, label, true, &refs)
    };
    let nums = |kind: &str, unit: &str| -> Vec<(String, String)> {
        (1..=6).map(|n| (format!("annot:{kind}:{n}"), format!("{}{unit}", zen(n)))).collect()
    };
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> { v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
    let deco_menu = sub(&mut b, "ほかの文字飾り", &pairs(&ANNOT_DECOS))?;
    let indent_menu = sub(&mut b, "字下げ", &nums("indent", "字下げ"))?;
    let raise_menu = sub(&mut b, "地から字上げ", &nums("raise", "字上げ"))?;
    let tail_raise_menu = sub(&mut b, "ここから後ろを字上げ", &nums("tailraise", "字上げ"))?;
    let r_indent = sub(&mut b, "範囲の字下げ", &nums("rindent", "字下げ"))?;
    let r_raise = sub(&mut b, "範囲の字上げ（地寄せ）", &nums("rraise", "字上げ"))?;
    let r_open = sub(&mut b, "始まりだけ入れる", &pairs(&[
        ("annot:rindent.open:2", "２字下げ"), ("annot:rindent.open:4", "４字下げ"), ("annot:rchitsuki.open", "地付き"), ("annot:rchisoroe.open:1", "地付き揃え"),
        ("annot:rraise.open:2", "地から２字上げ"), ("annot:rcenter.open", "中央揃え"), ("annot:rsmall.open", "小さな文字"), ("annot:ryoko.open", "横組み"),
    ]))?;
    let r_close = sub(&mut b, "終わりだけ入れる", &pairs(&[
        ("annot:rindent.close", "字下げ終わり"), ("annot:rchitsuki.close", "地付き終わり"), ("annot:rchisoroe.close", "地付き揃え終わり"), ("annot:rraise.close", "字上げ終わり"),
        ("annot:rcenter.close", "中央揃え終わり"), ("annot:rsmall.close", "小さな文字終わり"), ("annot:ryoko.close", "横組み終わり"),
    ]))?;
    let range_menu = {
        let a = b.it("annot:rchitsuki", "範囲の地付き", None)?;
        let a2 = b.it("annot:rchisoroe:1", "範囲の地付き揃え（字詰めは右クリック・範囲▾で）", None)?;
        let c = b.it("annot:rcenter", "範囲の中央揃え", None)?;
        let d = b.it("annot:rsmall", "範囲の小さな文字", None)?;
        let e = b.it("annot:ryoko", "横組み", None)?;
        let sep1 = PredefinedMenuItem::separator(app)?;
        Submenu::with_items(app, "範囲（選んだ行）", true, &[&r_indent, &a, &a2, &r_raise, &c, &d, &e, &sep1, &r_open, &r_close])?
    };
    let annot = SubmenuBuilder::new(app, "注記")
        .item(&b.it("annot:ruby", "ルビ", Some("CmdOrCtrl+J"))?)
        .item(&b.it("annot:bouten", "傍点", Some("CmdOrCtrl+D"))?)
        .item(&b.it("annot:bousen", "傍線", None)?)
        .item(&b.it("annot:bold", "太字", Some("CmdOrCtrl+B"))?)
        .item(&b.it("annot:tcy", "縦中横", None)?)
        .item(&b.it("annot:small", "小さな文字", None)?)
        .item(&b.it("annot:gaiji", "外字…", None)?)
        .item(&deco_menu)
        .separator()
        .item(&b.it("annot:wari", "割注", None)?)
        .item(&b.it("annot:warinl", "割注の改行", None)?)
        .separator()
        .item(&indent_menu)
        .item(&b.it("annot:chitsuki", "地付き", None)?)
        .item(&b.it("annot:chisoroe:1", "地付き揃え", None)?)
        .item(&raise_menu)
        .item(&b.it("annot:center", "中央揃え", None)?)
        .item(&b.it("annot:tailchi", "ここから後ろを地付き", None)?)
        .item(&tail_raise_menu)
        .item(&range_menu)
        .separator()
        .item(&b.it("annot:chap", "章（目次の項目）", None)?)
        .item(&b.it("annot:chapimg", "章扉（画像）", None)?)
        .item(&b.it("annot:fig", "図・挿絵（画像）", None)?)
        .item(&b.it("annot:pagecenter", "ページの左右中央", None)?)
        .separator()
        .item(&b.it("annot:pagebreak", "改ページ", None)?)
        .item(&b.it("annot:hr", "区切り線", None)?)
        .build()?;

    // ── 表示
    let view = SubmenuBuilder::new(app, "表示")
        .item(&b.ck("view_tate", "縦書きプレビュー", Some("CmdOrCtrl+T"))?)
        .item(&b.ck("wide", "広い入力欄", Some("CmdOrCtrl+E"))?)
        .item(&b.ck("annot_bar", "注記のボタン", None)?)
        .item(&b.ck("legend", "枠の色の説明", None)?)
        .item(&b.ck("hide_frames", "枠を隠す", Some("CmdOrCtrl+Shift+H"))?)
        .separator()
        .item(&b.it("zoom_in", "拡大", Some("CmdOrCtrl+Equal"))?)
        .item(&b.it("zoom_out", "縮小", Some("CmdOrCtrl+Minus"))?)
        .item(&b.it("zoom_page", "ページ全体", Some("CmdOrCtrl+0"))?)
        .item(&b.it("zoom_width", "幅に合わせる", None)?)
        .separator()
        .item(&b.it("read", "通し読み", Some("CmdOrCtrl+Alt+R"))?)
        .item(&b.it("reload", "読み直す", None)?)
        .build()?;

    // ── 移動（←／→ は入力欄の外で効く。メニューには出せないので ⌘[ ⌘] を表示）
    let go = SubmenuBuilder::new(app, "移動")
        .item(&b.it("prev", "前のページ", Some("CmdOrCtrl+BracketLeft"))?)
        .item(&b.it("next", "次のページ", Some("CmdOrCtrl+BracketRight"))?)
        .item(&b.it("done_next", "確認済みにして次へ", Some("CmdOrCtrl+Enter"))?)
        .item(&b.it("next_todo", "次の未確認のページ", Some("CmdOrCtrl+Shift+BracketRight"))?)
        .separator()
        .item(&b.it("back", "一覧へ戻る", None)?)
        .build()?;

    #[cfg(target_os = "macos")]
    let menu = {
        let window = SubmenuBuilder::new(app, "ウインドウ").minimize_with_text("しまう").fullscreen_with_text("フルスクリーン").build()?;
        Menu::with_items(app, &[&app_menu, &file, &edit, &annot, &view, &go, &window])?
    };
    #[cfg(not(target_os = "macos"))]
    let menu = {
        let help = SubmenuBuilder::new(app, "ヘルプ").about_with_text("tomBinder について", Some(about)).build()?;
        Menu::with_items(app, &[&file, &edit, &annot, &view, &go, &help])?
    };
    *app.state::<MenuItems>().0.lock().unwrap() = b.map;
    Ok(menu)
}

fn zen(n: u32) -> String {
    n.to_string().chars().map(|c| char::from_u32(c as u32 + 0xFEE0).unwrap_or(c)).collect()
}

/// メニューの項目が選ばれたら、画面に知らせる
pub fn on_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let _ = app.emit("menu", id.to_string());
}

#[derive(Debug, Deserialize)]
pub struct ItemState {
    pub id: String,
    pub enabled: Option<bool>,
    pub checked: Option<bool>,
}

/// 画面の状態に合わせて、項目を使える／灰色、チェックあり／なしにする
#[tauri::command]
pub async fn menu_state(state: State<'_, MenuItems>, items: Vec<ItemState>) -> Result<(), String> {
    let map = state.0.lock().map_err(|e| e.to_string())?.clone();
    // 「annot:*」のように * で終わる id は、その前の部分で始まるすべての項目に当てる（注記の項目をまとめて）
    let items: Vec<ItemState> = items
        .into_iter()
        .flat_map(|s| match s.id.strip_suffix('*') {
            Some(pre) => map
                .keys()
                .filter(|k| k.starts_with(pre))
                .map(|k| ItemState { id: k.clone(), enabled: s.enabled, checked: s.checked })
                .collect::<Vec<_>>(),
            None => vec![s],
        })
        .collect();
    for s in items {
        let Some(item) = map.get(&s.id) else { continue };
        let r = match item {
            MenuItemKind::MenuItem(m) => s.enabled.map(|e| m.set_enabled(e)).transpose(),
            MenuItemKind::Check(m) => {
                let a = s.enabled.map(|e| m.set_enabled(e)).transpose();
                let b = s.checked.map(|c| m.set_checked(c)).transpose();
                a.and(b)
            }
            _ => Ok(None),
        };
        r.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 右クリックメニューの項目（画面側で組み立てる）
#[derive(Debug, Deserialize)]
pub struct PopItem {
    pub id: Option<String>,
    pub label: Option<String>,
    pub checked: Option<bool>,
    pub enabled: Option<bool>,
    #[serde(default)]
    pub sep: bool,
    /// 標準の項目（"cut" ／ "copy" ／ "paste"）。入力欄の右クリックで使う
    pub predef: Option<String>,
    pub items: Option<Vec<PopItem>>,
}

fn pop_items(app: &AppHandle, items: &[PopItem]) -> tauri::Result<Vec<MenuItemKind<Wry>>> {
    let mut out = Vec::new();
    for p in items {
        if p.sep {
            out.push(MenuItemKind::Predefined(PredefinedMenuItem::separator(app)?));
            continue;
        }
        if let Some(k) = &p.predef {
            let m = match k.as_str() {
                "cut" => PredefinedMenuItem::cut(app, Some("カット"))?,
                "copy" => PredefinedMenuItem::copy(app, Some("コピー"))?,
                "paste" => PredefinedMenuItem::paste(app, Some("ペースト"))?,
                _ => continue,
            };
            out.push(MenuItemKind::Predefined(m));
            continue;
        }
        let label = p.label.clone().unwrap_or_default();
        let enabled = p.enabled.unwrap_or(true);
        if let Some(children) = &p.items {
            let kids = pop_items(app, children)?;
            let refs: Vec<&dyn IsMenuItem<Wry>> = kids.iter().map(|k| k as &dyn IsMenuItem<Wry>).collect();
            out.push(MenuItemKind::Submenu(Submenu::with_items(app, &label, enabled, &refs)?));
            continue;
        }
        let id = format!("ctx.{}", p.id.clone().unwrap_or_default());
        match p.checked {
            Some(c) => out.push(MenuItemKind::Check(CheckMenuItem::with_id(app, id, &label, enabled, c, None::<&str>)?)),
            None => out.push(MenuItemKind::MenuItem(MenuItem::with_id(app, id, &label, enabled, None::<&str>)?)),
        }
    }
    Ok(out)
}

/// 右クリックメニューを出す（マウスの位置に）
#[tauri::command]
pub fn popup_menu(window: Window, items: Vec<PopItem>) -> Result<(), String> {
    let app = window.app_handle().clone();
    let kids = pop_items(&app, &items).map_err(|e| e.to_string())?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = kids.iter().map(|k| k as &dyn IsMenuItem<Wry>).collect();
    let menu = Menu::with_items(&app, &refs).map_err(|e| e.to_string())?;
    window.popup_menu(&menu).map_err(|e| e.to_string())
}
