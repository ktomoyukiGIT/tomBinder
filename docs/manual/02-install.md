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

> 開発する人向け：Python 3.11〜3.13 があれば、`bash scripts/setup_ndlocr.sh` でも入れられます。

## 設定

メニューの **tomBinder＞設定…**（⌘,）か、「一括OCR」のタブの **設定…** で開きます。ふつうは変える必要はありません。

| 項目 | 内容 |
|---|---|
| NDLOCR-Lite の Python | OCR に使う Python の場所。エンジンパックを入れると自動で入る |
| NDLOCR-Lite の src フォルダ | OCR の本体（ocr.py）の場所。これも自動で入る |
| 本の保存先 | 古い形の本（処理データを対象フォルダの外に置く形）の置き場所。今の本は対象フォルダの中の `_tomBinder` に作るので、ふつうは使わない |

---

前：[1. はじめに](01-intro.md) ｜ [目次](README.md) ｜ 次：[3. 全体の流れ](03-flow.md)
