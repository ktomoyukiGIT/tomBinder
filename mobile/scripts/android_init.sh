#!/bin/bash
# tomBinder Android 版：Android のプロジェクト（mobile/src-tauri/gen/android）を作り、tomBinder 用に手を入れる。
# 一度だけ実行する（gen/android がすでにあれば作り直さず、手入れだけやり直す）。
#   cd ~/Documents/GitHub/tomBinder && bash mobile/scripts/android_init.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT/mobile/src-tauri"

if [ ! -d gen/android ]; then
  echo "== cargo tauri android init"
  cargo tauri android init
fi

# アイコン（Mac 版と同じ絵）
cargo tauri icon "$ROOT/src-tauri/icons/icon.png" >/dev/null 2>&1 || echo "（アイコンは作れませんでした。あとで cargo tauri icon でも可）"

# 1. 「すべてのファイルへのアクセス」の権限
MANIFEST="gen/android/app/src/main/AndroidManifest.xml"
if ! grep -q MANAGE_EXTERNAL_STORAGE "$MANIFEST"; then
  perl -0pi -e 's#(<application)#<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />\n\n    $1#' "$MANIFEST"
  echo "== 権限を追加：$MANIFEST"
fi

# 2. MainActivity.kt を tomBinder 用に置き換える（package の行は元のものを使う）
ACT="$(find gen/android/app/src/main -name MainActivity.kt | head -1)"
if [ -z "$ACT" ]; then
  echo "MainActivity.kt が見つかりません" >&2
  exit 1
fi
PKG="$(grep -m1 '^package ' "$ACT")"
{ echo "$PKG"; echo; cat "$ROOT/mobile/android/MainActivity.kt"; } > "$ACT"
echo "== 置き換え：$ACT"

echo "できました。スマホをつないで： cd mobile/src-tauri && cargo tauri android dev"
