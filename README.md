# tomBinder

<p align="center"><img src="src-tauri/icons/src/icon.svg" width="200" alt="tomBinder のアイコン（リングのバインダーと赤ペンのチェック）"></p>

**バージョン 0.12.2（公開ベータ）**：作者は Intel Mac（macOS Sequoia）と Android の実機で使っています。Apple Silicon の Mac ではまだ確かめていません。配布用のアプリ・エンジンパックは、まだ用意していません（ソースから作ります。[マニュアル](docs/manual/README.md)の「入れる」）。

**マニュアル**：[https://ktomoyukigit.github.io/tomBinder/manual/tomBinder-manual.html](https://ktomoyukigit.github.io/tomBinder/manual/tomBinder-manual.html)（ウェブで読む。[PDF](https://ktomoyukigit.github.io/tomBinder/manual/tomBinder-manual.pdf)）

自炊した本（主に縦書きの日本語）の画像を OCR し、画像と見比べながら直して、1冊分の**青空文庫形式のテキスト**に組み立てる Mac 用アプリです（Windows・Linux でも動くようにしている途中で、まだ試しの段階です）。出先で確認・修正するための Android 版もあります。

tomBinder は電子書籍を作るアプリではなく、電子書籍の**元になるテキスト**を組み立てるアプリです。注記（ルビ・傍点・字下げなど）も入れられますが、仕上げ（EPUB にすること）は別のアプリで行う前提です。作者は、青空文庫形式から EPUB を作る別のアプリ SoraEPUB と組み合わせて使っています。

## できること

- 画像のフォルダか PDF をまとめて OCR（PDF はページを画像にしてから。[NDLOCR-Lite](https://github.com/ndl-lab/ndlocr-lite) を使う）。ルビも読み取る
- 対照編集：左に画像と行の枠、右に行ごとのテキスト。自信度の低い行・ルビのある行が一目で分かる
- 取り込み時の整え：日本語の行の括弧・ダッシュ・数字・記号・三点リーダー・引用符などを全角に（英文の中は半角のまま）
- 行のつながり（改行するか）・段落の頭・柱やノンブルの除外・ページをまたぐ文のつなぎ
- 行の枠を手で直す（足す・分ける・まとめる・消す）、行の読み直し、ページの OCR のし直し
- 注記の入力（ルビ・傍点・傍線・縦中横・字下げ・地付き・割注・範囲の注記など）と、縦書きのプレビュー・通し読み
- 本全体の検索と置換、本ごとの置き換えの規則
- 校正：読み違いらしい所を一覧にして、その場で確かめて直す。抜けた括弧は画像を読み直して候補を出す。字下げのまとまりは、注記と段落の頭をまとめて付ける。「画像で調べる」（Mac 版）で、画像をもう一度読んで今の本文と違う所、「・」の抜け、パ行・バ行の読み違いとページの順も調べられる
- 青空文庫形式のテキスト（UTF-8）で書き出し
- Android 版：画像／エディタ／縦書きのタブで確認・修正（OCR は Mac で）。本のフォルダを同期（Syncthing など）してやり取りし、両方で直したページは選んで残せる

## 動かす環境

- macOS（Intel Mac・macOS Sequoia で開発。Apple Silicon でも動く見込み）
- Windows 10・11（x64）、Linux（x86_64。Ubuntu 22.04 以降）：**試しの段階**。テストとエンジンの入れ方は GitHub Actions で確かめています。Windows では、作ったアプリが起動するところまで確かめました（OCR などはまだ）。Linux の画面はまだ見ていません
  - Windows：Visual Studio Build Tools（「C++ によるデスクトップ開発」）と WebView2（Windows 11 は入っている）
  - Linux：WebKitGTK など（Ubuntu・Debian は `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf build-essential curl file`。ほかは [Tauri の前提条件](https://v2.tauri.app/start/prerequisites/)）
- Rust と [Tauri v2](https://v2.tauri.app/) の CLI（`cargo install tauri-cli`）
- OCR エンジン：NDLOCR-Lite（下の「OCR エンジン」）
- Android 版：Android Studio（SDK・NDK）、Android 実機

## 使い方（開発版）

使い方は [マニュアル](docs/manual/README.md) にあります。ここでは、ソースから動かす・作る方法だけを書きます。

```bash
cd src-tauri
cargo tauri dev      # Mac 版を動かす
cargo tauri build    # .app を作る（src-tauri/target/release/bundle/macos/）
```

Windows では `bundle/nsis/` にインストーラー（.exe）、Linux では `bundle/deb/`・`bundle/appimage/` に .deb・.AppImage ができます。GitHub Actions の **build**（手で動かす）でも、Windows・Linux 用を作って成果物に残せます（署名なし）。

### OCR エンジン

OCR エンジンはアプリと別に入れます。どちらかの方法で。

- **エンジンパック**（おすすめ）：`bash scripts/make_engine_pack.sh` で Python ごと入った zip を作り、アプリの ファイル＞OCRエンジンを入れる… で選ぶ。パックは OS ごとで、Windows 用は `TARGET_OS=windows`、Linux 用は `TARGET_OS=linux` を付けて作る（どれも Mac で作れる）。GitHub Actions の **engine**（手で動かす）でも作れる
- **開発用**：`bash scripts/setup_ndlocr.sh`（Python 3.11〜3.13 が要る）

### Android 版

```bash
bash mobile/scripts/android_init.sh     # 初めに一度だけ
bash mobile/scripts/android_install.sh  # USB でつないだスマホに入れる
```

「すべてのファイルへのアクセス」の許可が要ります（自分で入れて使う前提で、ストアには出していません）。

## 確かめ方

```bash
cd core && cargo test
cd src-tauri && cargo test
cd mobile/src-tauri && cargo test
node scripts/check_ui.mjs   # 画面の JavaScript・CSS の確かめ
node scripts/test_ui.mjs    # 注記の入れ方とプレビューの動きの確かめ
```

## 文書

- [`docs/manual/`](docs/manual/README.md)：マニュアル（初めての人向け。入れ方から1冊を書き出すまで、キーの一覧、よくある質問）。1つにまとめた [HTML](docs/manual/tomBinder-manual.html)・[PDF](docs/manual/tomBinder-manual.pdf) もある
- [`docs/使い方.md`](docs/使い方.md)：短い手引き（流れをざっと知りたいとき）
- `01_仕様書.md`：今の仕様
- `05_SoraEPUB注記連携仕様.md`：SoraEPUB に渡す注記の決まり（第1版）
- `CLAUDE.md`：AI（Claude Code）と開発するときの作業の決まり

## ライセンスとクレジット

- tomBinder：MIT License（`LICENSE`）
- OCR エンジン [NDLOCR-Lite](https://github.com/ndl-lab/ndlocr-lite)：国立国会図書館 NDLラボ、CC BY 4.0。このリポジトリには含みません。エンジンパックを作って配る場合は、NDLOCR-Lite のクレジットと、同梱のモデルのライセンス（DINOv3 ライセンスを含む）に従ってください
- 依存している Rust のライブラリ（Tauri など）は、それぞれのライセンス（主に MIT・Apache-2.0。一部 MPL-2.0）に従います
- アプリのアイコンは tomBinder のために作ったもので、MIT License に含みます（元の SVG は `src-tauri/icons/src/`。`bash scripts/make_icons.sh` で各大きさを作り直せます）
- 自炊画像・OCR の結果・書籍の本文は、このリポジトリに含めていません

## 使うときの注意

- 自分が持っている本を、自分で読むために電子化する（私的複製の範囲で使う）ことを想定しています。作ったテキストの扱いは、著作権法などに従ってください
