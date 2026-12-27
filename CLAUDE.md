# tomBinder — Claude への作業の決まり

自炊した縦書き書籍の画像を NDLOCR-Lite で OCR し、画像と見比べて修正し、1冊の青空文庫形式のテキストにまとめるアプリ（Rust＋Tauri v2）。Mac 版で作業し、Android 版（確認・修正用）で出先でも直す。EPUB にするのは別のアプリ SoraEPUB。

## このアプリの立ち位置（いつも意識する）
- tomBinder は**電子書籍を作るアプリではない**。自炊画像をもとに、電子書籍の**元になるテキストを組み立てる**アプリ
- 力を入れるのは、OCR の読み違いを画像と見比べて直すこと、行のつながり・段落・ページの順を正しく組み立てること
- 注記は入れられるが、これで完結しない。SoraEPUB でさらに編集するための**一種のメモ**でもある。注記の入力は手早く・思った位置に入ればよく、見た目の作り込み（プレビューの再現度など）や EPUB の細かな表し方は SoraEPUB の受け持ち
- 迷ったら「テキストを正しく速く組み立てる役に立つか」で決める。電子書籍の仕上げに寄る機能は、まず SoraEPUB 側でやれないかを考える

## やりとり
- 返答は日本語で、スマホでも読みやすい長さにする
- ソースを直接書き換えたときは、全文を貼らず、変更したファイルと要点だけ伝える
- 次の段階に進むときはそう伝え、新しい会話に貼る引き継ぎ文を用意する
- 作業の区切りごとに、Claude が main にコミットする（日本語の要約1行と、何をなぜ変えたか・どう確かめたかの説明を付ける）。区切りが2つ以上たまっていたら、区切りごとに分けてコミットする。プッシュは利用者が GitHub Desktop でする

## 文書
- `01_仕様書.md`：今の仕様（決まっていることだけ。1〜6章が目的・構成・データ・画面・書き出し、7〜12章が取り込み・対照編集の補助・注記・検索と規則・Android 版・食い違い、13章が SoraEPUB との連携、14章が範囲外、15章が校正）。決めたこと・作ったものは Claude が今の形に直して書く（経緯や日付は書かない）
- `04_開発ログ.md`：日付ごとの記録。Claude が直接書き足す。**ファイル名の「グ」は NFD**（濁点が別の文字）なので、`ls` で実際の名前を取ってから開く
- `docs/manual/`：初めての人向けのマニュアル（章ごとのファイル。目次は README.md）。画面や操作を変えたら合わせて直す。画面写真は作り物の「試しの本」（`scripts/make_sample_book.py`）で撮る（撮り方は `docs/manual/img/README.md`）。マニュアルを直したら `python3 scripts/make_manual.py` で、1つにまとめた HTML・PDF（docs/manual/tomBinder-manual.*）も作り直してコミットする
- `docs/使い方.md`：短い手引き。マニュアルと食い違わないように直す
- `docs/index.html`・`docs/.nojekyll`：公開用リポジトリの GitHub Pages（main の /docs）の入り口。https://ktomoyukigit.github.io/tomBinder/ からマニュアルの HTML・PDF へ。Pages に出るのは公開用リポジトリを新しくしたときだけ
- `05_SoraEPUB注記連携仕様.md`：SoraEPUB に渡す注記の決まり（利用者が SoraEPUB 側で作ったもの）。書き出しや注記を変えるときは合っているか確かめる
- 文書は長いので、必要な章だけを読む（`grep -n '^## '` で章を探す）

## 構成
- `core/`（tombinder-core）：中心部。Mac 版と Android 版で共有（変換・結合と書き出し・保存・枠・検索と規則・校正・画像で調べた結果・ルビ・食い違い・抜けた記号・読み直しの違い・字下げのまとまり）
- `src-tauri/`：Mac 版（OCR・行の読み直し・ルビの読み取り・校正の「画像で調べる」は Python の NDLOCR-Lite を呼ぶ）
- `ui/`：Mac 版の画面（素の JavaScript）。対照編集は `editor.js` と `ed_*.js`（役割ごと。並びは editor.js の先頭に）。`aozora.js` は青空文庫形式の注記の描画（プレビュー・通し読み）、`annot_core.js` は注記の入れ方、`lines.js` は行のつながり・ルビ・数行の選択の決まり、`common.js` はページの保存と小さな道具、`frames_core.js` は枠の操作、`aozora.css` は注記の見た目（どれも Android 版と共有）。`trail.js` は校正・検索の一覧から行った先の帯
- `mobile/`：Android 版。`mobile/src-tauri`（Rust）と `mobile/ui`（画面）
- `scripts/`：read_lines.py・read_ruby.py・check_image.py と、共有の ndl_models.py（アプリに埋め込む）、エンジンの準備、check_ui.mjs（画面の確認）、test_ui.mjs（共有の JS の動きの試験）、make_sample_book.py（マニュアルの写真用の試しの本）、make_manual.py（マニュアルの HTML・PDF）、make_icons.sh（アイコンを src-tauri/icons/src/ の SVG から作り直す）
- `samples/`・`検証/`：試しの画像と OCR の結果（git には入れない）

## 確かめ方
```
cd core && cargo test              # 87件＋受け渡しの見本2件（core/tests/handoff）
cd src-tauri && cargo test         # 8件
cd mobile/src-tauri && cargo test  # 2件
node scripts/check_ui.mjs          # 画面の JS・CSS：文法・読み込み・名前の重なり・写し
node scripts/test_ui.mjs           # 共有の JS の動き：注記の位置、プレビューで本文・読みが残るか、保存と枠の操作、無視・画像のページ、校正の字の拡大と印（25件）
cd src-tauri && cargo tauri dev    # Mac 版を動かす
```
- GitHub Actions（.github/workflows）：test は push のたびに Linux・Windows で上の3か所のテストと check_ui.mjs・test_ui.mjs（手で動かすと macOS も）。engine（手動）は Windows・Linux 用のエンジンパックを作って、それぞれの OS で入れて動かす。build（手動・v のタグ）は Windows・Linux のアプリを作って成果物に残す。利用者の手元は Intel Mac と Android だけなので、Windows・Linux はここで確かめる。OS で分ける所は cfg で分け、Mac の動きは変えない
- Android の実機へは `bash mobile/scripts/android_install.sh`（リリース版。`--debug` でデバッグ版）。`ui/aozora.js`・`ui/conflict.js`・`ui/annot_core.js`・`ui/lines.js`・`ui/common.js`・`ui/frames_core.js`・`ui/aozora.css` は ui/ が元で、ビルドの前に mobile/ui/ へ自動で写る（mobile の tauri.conf.json の beforeDevCommand・beforeBuildCommand）。mobile/ui の写しは .gitignore 済みで git に入れない（直すのは ui/ の側だけ）
- Mac は Intel・macOS Sequoia。画面は WKWebView なので、Chrome で動いても Mac で違うことがある（flex の高さ、日本語入力の確定の Enter が keyCode 229 で来る、など）
- 警告を残さない

## 書き方の決まり
- **全角まわりの整形は、指摘を待たずに確かめて変換する**（日本語の行の括弧・ダッシュ・数字・記号・！？のあとの空白・三点リーダー・引用符など。仕様書4章の「取り込み時の自動処理」）。英文の中は半角のまま
- ページのファイル（pages/NNNN.json）は手で直した内容を守る：確認済みのページは自動の処理で変えない。新しい項目は、ないときは省く（serde の default と skip_serializing_if）
- 保存は一時ファイルに書いてから置き換える（library::write_page）
- Mac 版と Android 版で同じ操作は、両方に入れる。注記の文字と入れる位置は `ui/annot_core.js`（両方で共有）に書き、帯・メニューは `ui/ed_annot.js` と `mobile/ui/annot.js` に足す。行のつながりとルビの決まりは `ui/lines.js`、保存は `ui/common.js`、枠の操作は `ui/frames_core.js`
- コメントと画面の言葉は、やさしい日本語で
