// Mac で画面を試すとき用（cd mobile/src-tauri && cargo tauri dev）。Android では lib.rs の run が呼ばれる
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tombinder_mobile_lib::run()
}
