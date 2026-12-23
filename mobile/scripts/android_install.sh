#!/bin/bash
# tomBinder Android 版：画面ごとアプリに入れてビルドし、USB でつないだスマホに入れる。
# 開発モード（cargo tauri android dev）と違い、Mac とスマホが同じネットワークになくても動く。
#   cd ~/Documents/GitHub/tomBinder && bash mobile/scripts/android_install.sh
# ふだんはリリース版（小さくて速い）。不具合を調べるときだけ --debug を付けるとデバッグ版になる
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT/mobile/src-tauri"

KIND=release
FLAGS=()
if [ "${1:-}" = "--debug" ]; then
  KIND=debug
  FLAGS=(--debug)
fi
echo "== ビルド（arm64、${KIND}）"
cargo tauri android build ${FLAGS[@]+"${FLAGS[@]}"} --apk --target aarch64

APK="$(find gen/android/app/build/outputs/apk -name '*.apk' -path "*/$KIND/*" -print0 | xargs -0 ls -t | head -1)"
if [ -z "$APK" ]; then
  echo "APK が見つかりません" >&2
  exit 1
fi
echo "== スマホに入れる：$APK"
# スマホが offline のあいだは、つながる（device になる）まで待つ。120秒で諦める
if ! adb get-state 2>/dev/null | grep -q '^device$'; then
  echo "スマホとつながるのを待っています（ケーブルを挿し直す・画面のロックを外す・USB デバッグを許可する）…"
  for _ in $(seq 120); do
    adb get-state 2>/dev/null | grep -q '^device$' && break
    sleep 1
  done
  adb get-state 2>/dev/null | grep -q '^device$' || { echo "スマホとつながりませんでした（adb devices が offline のまま）" >&2; exit 1; }
fi
# Xiaomi（MIUI）などでは、流し込みながら入れる方法（streamed）が理由なしで失敗するので、
# 先にファイルを送ってから入れる（--no-streaming）
adb install -r --no-streaming "$APK"
adb shell monkey -p jp.tomoyuki.tombinder.mobile -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1 || true
echo "できました（スマホで tomBinder が開きます）"
