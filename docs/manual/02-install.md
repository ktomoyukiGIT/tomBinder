# 2. 入れる

前：[1. はじめに](01-intro.md) ｜ [目次](README.md) ｜ 次：[3. 全体の流れ](03-flow.md)

tomBinder は、**アプリ本体**と **OCR エンジン**を別々に入れます。今は配布用のアプリ・エンジンパックを用意していないので、どちらもこのリポジトリから作ります。

## いるもの

- Mac（macOS 13 以上。作者は Intel Mac・macOS Sequoia で使っています）
- [Rust](https://www.rust-lang.org/ja/tools/install)（アプリを作るため）
- インターネット（エンジンパックを作るときに、Python やライブラリ、モデルを取ってきます）
- ディスクの空き：エンジンパックの zip が約275MB、入れたあとはその数倍

## アプリを作って入れる

1. ターミナルで、Tauri の CLI を入れる（初めに一度だけ）

   ```bash
   cargo install tauri-cli
   ```

2. このリポジトリのフォルダで、アプリを作る

   ```bash
   cd src-tauri
   cargo tauri build
   ```

3. できた `src-tauri/target/release/bundle/macos/tomBinder.app` を「アプリケーション」フォルダに移す

### 初めて開くとき（署名なしのアプリ）

アプリは Apple の署名をしていないので、初めて開くときに「開けません」と止められることがあります。そのときは次のどちらかをします。

- Finder でアプリを**右クリックして「開く」**を選び、出てきた確認でもう一度「開く」
- または、ターミナルで次を実行してから開く

  ```bash
  xattr -dr com.apple.quarantine /Applications/tomBinder.app
  ```

一度開ければ、次からはふつうに開けます。

## OCR エンジンを入れる

OCR エンジン（NDLOCR-Lite）は、Python ごと1つの zip にまとめた**エンジンパック**にして入れます。利用者の Mac に Python を入れる必要はありません。

1. ターミナルで、このリポジトリのフォルダからエンジンパックを作る

   ```bash
   bash scripts/make_engine_pack.sh
   ```

   Apple Silicon の Mac 用は次のようにします（まだ確かめていません）。

   ```bash
   ARCH=arm64 bash scripts/make_engine_pack.sh
   ```

   `dist/` の中に `tomBinder-engine-macos-…zip` ができます。

2. tomBinder を開き、メニューの **ファイル＞OCRエンジンを入れる…**（または「一括OCR」のタブの **OCRエンジンを入れる…**）で、その zip を選ぶ

3. 入れ終わると、「一括OCR」のタブの上に **NDLOCR-Lite 使用可** と出ます。これで準備ができました

エンジンは、動くことを確かめてから入れ替えます。入れ直したいときも同じ手順でかまいません。

![一括OCRのタブの上：「NDLOCR-Lite 使用可」と出ていれば準備ができている](img/02-engine.png)

### 新しい版が出たとき

NDLOCR-Lite の新しい版が出ると、「一括OCR」のタブの上に **NDLOCR-Lite 2.1.0 が出ています（今は 2.0.0）** のように出ます（2.1.0 は例です）。

![新しい版のお知らせの例](img/02-update.png)

今の版が最新なら、「使用可」の行に **最新です** と出ます。

お知らせのボタンは2つです。

- **変わった所を見る…**：NDLOCR-Lite の公開ページをブラウザで開きます
- **この版は知らせない**：次の新しい版が出るまで、お知らせを出しません

知らせるだけで、エンジンは変わりません。新しくするときは、上の手順でエンジンパックを作り直して入れます。急いで新しくしなくても、今のエンジンはそのまま使えます。

お知らせのために、1日1回まで GitHub を見に行きます（本の内容は送りません）。止めるときは、**設定…** の「NDLOCR-Lite の新しい版が出たら知らせる」を外します。

> 開発する人向け：Python 3.11〜3.13 があれば、`bash scripts/setup_ndlocr.sh` でも入れられます。

## Windows・Linux で使う（試し）

Windows と Linux でも動くようにしている途中です。テストとエンジンの入れ方は確かめています。Windows では起動するところまで確かめましたが、OCR などはまだです。Linux の画面はまだ見ていません。困ったことがあれば知らせてください。

### いるもの

- **Windows 10・11（x64）**
  - [Visual Studio Build Tools](https://visualstudio.microsoft.com/ja/visual-cpp-build-tools/)：入れるときに「C++ によるデスクトップ開発」を選ぶ
  - WebView2：Windows 11 には入っています。Windows 10 で入っていなければ、Microsoft の「WebView2 Runtime（Evergreen）」を入れる
  - [Rust](https://www.rust-lang.org/ja/tools/install)（rustup。そのままの設定で MSVC 用が入ります）
- **Linux（x86_64。Ubuntu 22.04 以降）**
  - WebKitGTK などのライブラリ。Ubuntu・Debian では次のとおり（ほかは [Tauri の前提条件](https://v2.tauri.app/start/prerequisites/)）

    ```bash
    sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf build-essential curl file
    ```

  - [Rust](https://www.rust-lang.org/ja/tools/install)

### アプリを作って入れる

Mac と同じく `cargo install tauri-cli` のあと、`src-tauri` で `cargo tauri build` をします。

- Windows：`src-tauri\target\release\bundle\nsis\` のインストーラー（.exe）を開いて入れる。署名をしていないので、「Windows によって PC が保護されました」と出たら、**詳細情報**→**実行** を押す
- Linux：`src-tauri/target/release/bundle/` の中の `.deb`（`sudo apt install ./tomBinder_….deb`）か `.AppImage`（実行できるようにしてから開く）

### OCR エンジン

エンジンパックは OS ごとです。Mac で作れます。

```bash
TARGET_OS=windows bash scripts/make_engine_pack.sh   # Windows 用
TARGET_OS=linux bash scripts/make_engine_pack.sh     # Linux 用
```

できた zip を、アプリの **ファイル＞OCRエンジンを入れる…** で選びます。エンジンは Windows では `%APPDATA%\tomBinder\engine\`、Linux では `~/.local/share/tomBinder/engine/` に入ります。

### Mac との違い

- キーは ⌘ を Ctrl、⌥ を Alt、⇧ を Shift と読みかえます（画面の説明は、その OS の書き方で出ます）
- 設定…と終了は **ファイル** のメニュー、「tomBinder について」は **ヘルプ** にあります
- 「Finderで表示」は、Windows では「エクスプローラーで表示」、Linux では「ファイルマネージャーで表示」です
- JPEG2000（.jp2）の画像は、Windows・Linux では画面に表示できません

## 設定

メニューの **tomBinder＞設定…**（⌘,。Windows・Linux では **ファイル＞設定…**、Ctrl+,）か、「一括OCR」のタブの **設定…** で開きます。ふつうは変える必要はありません。

| 項目 | 内容 |
|---|---|
| NDLOCR-Lite の Python | OCR に使う Python の場所。エンジンパックを入れると自動で入る |
| NDLOCR-Lite の src フォルダ | OCR の本体（ocr.py）の場所。これも自動で入る |
| 本の保存先 | 古い形の本（処理データを対象フォルダの外に置く形）の置き場所。今の本は対象フォルダの中の `_tomBinder` に作るので、ふつうは使わない |
| NDLOCR-Lite の新しい版が出たら知らせる | 1日1回まで GitHub を見に行き、新しい版が出ていれば「一括OCR」のタブに出す。外すと見に行かない |

---

前：[1. はじめに](01-intro.md) ｜ [目次](README.md) ｜ 次：[3. 全体の流れ](03-flow.md)
