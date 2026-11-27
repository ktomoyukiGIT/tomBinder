#!/bin/bash
# tomBinder Android 版：画面ごとアプリに入れてビルドし、USB でつないだスマホに入れる。
# 開発モード（cargo tauri android dev）と違い、Mac とスマホが同じネットワークになくても動く。
#   cd ~/Documents/GitHub/tomBinder && bash mobile/scripts/android_install.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT/mobile/src-tauri"

echo "== ビルド（arm64、デバッグ版）"
cargo tauri android build --debug --apk --target aarch64

APK="$(find gen/android/app/build/outputs/apk -name '*.apk' -path '*debug*' -print0 | xargs -0 ls -t | head -1)"
if [ -z "$APK" ]; then
  echo "APK が見つかりません" >&2
  exit 1
fi
echo "== スマホに入れる：$APK"
adb install -r "$APK"
adb shell monkey -p jp.tomoyuki.tombinder.mobile -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1 || true
echo "できました（スマホで tomBinder が開きます）"
