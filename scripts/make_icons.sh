#!/bin/bash
# アイコンを作り直す。元は src-tauri/icons/src/ の SVG（icon.svg・android-fg.svg・android-bg.svg）
#   Mac 版・Windows 版：src-tauri/icons/（32x32・128x128・128x128@2x・icon.icns・icon.ico・icon.png）
#   Android 版：mobile/src-tauri/icons/ と、gen/android の mipmap-*（前景・背景・普通・丸）
# 使うもの：cargo tauri（tauri-cli）と ImageMagick（magick）
# 使い方：bash scripts/make_icons.sh
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
SRC="$ROOT/src-tauri/icons/src"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# 1. tauri の icon で各大きさを作る（一時フォルダに）
(cd "$ROOT/src-tauri" && cargo tauri icon "$SRC/manifest.json" -o "$TMP/out" >/dev/null 2>&1)

# 2. Mac 版・Windows 版（tauri.conf.json の bundle.icon にあるものだけ。icon.ico は Windows 用）
for f in 32x32.png 128x128.png 128x128@2x.png icon.icns icon.ico icon.png; do
  cp "$TMP/out/$f" "$ROOT/src-tauri/icons/$f"
done

# 3. mobile/src-tauri/icons（今あるものを置き換える）
MI="$ROOT/mobile/src-tauri/icons"
for f in "$MI"/*.png "$MI"/icon.icns "$MI"/icon.ico "$MI"/ios/*.png; do
  rel="${f#$MI/}"
  cp "$TMP/out/$rel" "$f"
done

# 4. Android の mipmap
RES="$ROOT/mobile/src-tauri/gen/android/app/src/main/res"
cp "$TMP/out/android/mipmap-anydpi-v26/ic_launcher.xml" "$RES/mipmap-anydpi-v26/ic_launcher.xml"
# 前景と背景を重ねた 108dp の絵から、見える真ん中の 72dp を切り出して、
# 古い機種向けの「普通」（角の丸い四角）と「丸」を作る
A="$TMP/out/android/mipmap-xxxhdpi"
magick "$A/ic_launcher_background.png" "$A/ic_launcher_foreground.png" -composite \
  -gravity center -crop 288x288+0+0 +repage "$TMP/full.png"
for d in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
  name="${d%%:*}"; s="${d##*:}"
  for k in foreground background; do
    cp "$TMP/out/android/mipmap-$name/ic_launcher_$k.png" "$RES/mipmap-$name/ic_launcher_$k.png"
  done
  r=$((s * 18 / 100)); e=$((s - 1)); c=$((s / 2))
  magick "$TMP/full.png" -resize "${s}x${s}" -alpha set \
    \( -size "${s}x${s}" xc:none -fill white -draw "roundrectangle 0,0 $e,$e $r,$r" \) \
    -compose dst-in -composite "$RES/mipmap-$name/ic_launcher.png"
  magick "$TMP/full.png" -resize "${s}x${s}" -alpha set \
    \( -size "${s}x${s}" xc:none -fill white -draw "circle $c,$c $c,0" \) \
    -compose dst-in -composite "$RES/mipmap-$name/ic_launcher_round.png"
done
echo "アイコンを作り直しました"
