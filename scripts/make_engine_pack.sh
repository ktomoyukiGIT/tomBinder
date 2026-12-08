#!/bin/bash
# tomBinder の「エンジンパック」（OCRエンジン一式の zip）を作る。（段階6、仕様書7章）
#
#   中身：場所を移しても動く Python（python-build-standalone）＋ 依存ライブラリ ＋ NDLOCR-Lite（ocr.py・モデル）
#   使い方：アプリの「OCRエンジンを入れる…」でこの zip を選ぶ。利用者のパソコンに Python は要らない
#
#   bash scripts/make_engine_pack.sh                     → dist/tomBinder-engine-macos-x86_64-YYYYMMDD.zip
#   TARGET_OS=windows bash scripts/make_engine_pack.sh  → dist/tomBinder-engine-windows-x86_64-YYYYMMDD.zip
#
# どの OS 用のパックも、Mac でも Linux でも作れる（ライブラリは pip の --platform 指定で、対象の OS 用のものを取ってくる）。
# 変えられる設定（環境変数）：
#   ARCH=x86_64|arm64        対象の CPU（初期値 x86_64＝Intel Mac）
#   PY_VERSION / PBS_TAG     Python の版と python-build-standalone のリリース名
#   ORT_VERSION              onnxruntime の版（Intel Mac 向けは 1.23 系が最後）
#   MAC_MIN                  対象の macOS の最低版（onnxruntime 1.23.2 の Intel 版は 13.0 以上）
#   OUT                      zip を置くフォルダ（初期値 dist/）
#   NDL_REF                  ndlocr-lite のブランチ・タグ（初期値 master の最新）
#   TARGET_OS=linux|windows  Linux（x86_64）・Windows（x86_64）向けのパックを作る（初期値 macos）
set -euo pipefail

ARCH="${ARCH:-x86_64}"
TARGET_OS="${TARGET_OS:-macos}"
PY_VERSION="${PY_VERSION:-3.12.13}"
PBS_TAG="${PBS_TAG:-20260718}"
ORT_VERSION="${ORT_VERSION:-1.23.2}"
MAC_MIN="${MAC_MIN:-13_0}"
NDL_REPO="${NDL_REPO:-https://github.com/ndl-lab/ndlocr-lite.git}"
NDL_REF="${NDL_REF:-}"
HERE="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${OUT:-$HERE/dist}"
STAMP="$(date +%Y%m%d)"

PYMM="${PY_VERSION%.*}"            # 3.12
PYTAG="cp${PYMM/./}"               # cp312
case "$TARGET_OS" in
  macos)
    case "$ARCH" in
      x86_64) PBS_TRIPLE="x86_64-apple-darwin"; PIP_PLAT="macosx_${MAC_MIN}_x86_64"; MF_ARCH="x86_64";;
      arm64|aarch64) PBS_TRIPLE="aarch64-apple-darwin"; PIP_PLAT="macosx_${MAC_MIN}_arm64"; MF_ARCH="aarch64";;
      *) echo "ARCH は x86_64 か arm64"; exit 1;;
    esac;;
  linux)
    PBS_TRIPLE="x86_64-unknown-linux-gnu"; PIP_PLAT="manylinux_2_28_x86_64 manylinux_2_17_x86_64 manylinux2014_x86_64"; MF_ARCH="x86_64";;
  windows)
    PBS_TRIPLE="x86_64-pc-windows-msvc"; PIP_PLAT="win_amd64"; MF_ARCH="x86_64";;
  *) echo "TARGET_OS は macos・linux・windows のどれか"; exit 1;;
esac
NAME="tomBinder-engine-${TARGET_OS}-${MF_ARCH}-${STAMP}"
PBS_URL="${PBS_URL:-https://github.com/astral-sh/python-build-standalone/releases/download/${PBS_TAG}/cpython-${PY_VERSION}%2B${PBS_TAG}-${PBS_TRIPLE}-install_only_stripped.tar.gz}"

say() { printf '\n== %s\n' "$*"; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tb-engine.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
ROOT="$WORK/tomBinder-engine"
mkdir -p "$ROOT" "$OUT"

# --- 1. Python 本体 ---
say "Python ${PY_VERSION}（${PBS_TRIPLE}）を取得しています"
curl -fsSL --retry 3 -o "$WORK/python.tar.gz" "$PBS_URL"
tar -xzf "$WORK/python.tar.gz" -C "$ROOT"      # → $ROOT/python/
# Windows の Python は中の並びが違う（python.exe が直下、ライブラリは Lib/）
if [ "$TARGET_OS" = windows ]; then
  PYBIN="python/python.exe"
  SITE="$ROOT/python/Lib/site-packages"
else
  PYBIN="python/bin/python${PYMM}"
  SITE="$ROOT/python/lib/python${PYMM}/site-packages"
fi
[ -f "$ROOT/$PYBIN" ] || { echo "Python が見つかりません：$PYBIN"; exit 1; }

# --- 2. NDLOCR-Lite ---
say "NDLOCR-Lite を取得しています（約160MB）"
if [ -n "$NDL_REF" ]; then
  git clone -q --depth 1 --branch "$NDL_REF" "$NDL_REPO" "$WORK/ndlocr-lite"
else
  git clone -q --depth 1 "$NDL_REPO" "$WORK/ndlocr-lite"
fi
NDL_COMMIT="$(git -C "$WORK/ndlocr-lite" log -1 --format='%h %cd' --date=short)"
NDL_VERSION="$(sed -n 's/^__version__ *= *["'"'"']\(.*\)["'"'"'].*/\1/p' "$WORK/ndlocr-lite/src/version.py" 2>/dev/null || true)"
case "$NDL_VERSION" in 0.0.0*) NDL_VERSION="";; esac   # リポジトリの version.py は仮の値
mkdir -p "$ROOT/ndlocr-lite"
cp -R "$WORK/ndlocr-lite/src" "$ROOT/ndlocr-lite/src"
find "$ROOT/ndlocr-lite/src" -name '__pycache__' -type d -prune -exec rm -rf {} +
mkdir -p "$ROOT/LICENSES"
for f in LICENCE LICENCE_DEPENDENCEIES; do
  [ -f "$WORK/ndlocr-lite/$f" ] && cp "$WORK/ndlocr-lite/$f" "$ROOT/LICENSES/ndlocr-lite_$f.txt"
done
for f in "$ROOT/python/lib/python${PYMM}/LICENSE.txt" "$ROOT/python/LICENSE.txt"; do
  [ -f "$f" ] && { cp "$f" "$ROOT/LICENSES/python_LICENSE.txt"; break; }
done

# --- 3. 依存ライブラリ（対象の OS 用の wheel だけを使う） ---
# GUI 用の flet は使わない。cryptography は pypdf の暗号化PDF用で、ocr.py には要らない（Intel Mac 用の wheel もない）
# onnxruntime は決めた版に置き換える（requirements.txt の環境マーカーは作る側の環境で判定されてしまうため）
grep -vE '^(flet|onnxruntime|cryptography)' "$WORK/ndlocr-lite/requirements.txt" > "$WORK/req.txt"
echo "onnxruntime==${ORT_VERSION}" >> "$WORK/req.txt"
say "ライブラリを入れています（${PIP_PLAT}・${PYTAG}）"
# pip を動かす Python：パックの Python がこの機械で動けばそれを、動かなければこの機械の python3
if "$ROOT/$PYBIN" -c 'import sys' >/dev/null 2>&1; then
  RUNPY="$ROOT/$PYBIN"
else
  RUNPY="$(command -v python3)"
fi
PLAT_ARGS=()
for p in $PIP_PLAT; do PLAT_ARGS+=(--platform "$p"); done
PIP_ARGS=(install -q --no-compile --disable-pip-version-check --target "$SITE"
  "${PLAT_ARGS[@]}" --python-version "$PYMM" --implementation cp --abi "$PYTAG" --only-binary=:all:
  -r "$WORK/req.txt")
"$RUNPY" -m pip "${PIP_ARGS[@]}"
ORT_GOT="$(ls "$SITE" | sed -n 's/^onnxruntime-\(.*\)\.dist-info$/\1/p' | head -1)"
rm -rf "$SITE/bin" "$SITE/Scripts"   # --target で入る小さな起動スクリプト（使わない）

# --- 4. 説明書き ---
cat > "$ROOT/manifest.json" <<JSON
{
  "format": 1,
  "version": "${STAMP}",
  "os": "${TARGET_OS}",
  "arch": "${MF_ARCH}",
  "python": "${PYBIN}",
  "src": "ndlocr-lite/src",
  "python_version": "${PY_VERSION}",
  "onnxruntime": "${ORT_GOT:-$ORT_VERSION}",
  "ndlocr": "${NDL_VERSION:+v$NDL_VERSION }${NDL_COMMIT}"
}
JSON
case "$TARGET_OS" in
  windows) PLACE='%APPDATA%\tomBinder\engine\';;
  linux) PLACE='~/.local/share/tomBinder/engine/';;
  *) PLACE='~/Library/Application Support/tomBinder/engine/';;
esac
cat > "$ROOT/README.txt" <<TXT
tomBinder エンジンパック（${TARGET_OS} ${MF_ARCH}、${STAMP}）

tomBinder の「OCRエンジンを入れる…」でこの zip を選ぶと、
${PLACE} に展開され、設定も自動で合わせられます。

中身
  python/            Python ${PY_VERSION}（python-build-standalone）と依存ライブラリ（onnxruntime ${ORT_GOT:-$ORT_VERSION} など）
  ndlocr-lite/src/   NDLOCR-Lite（${NDL_VERSION:+v$NDL_VERSION }${NDL_COMMIT}）の ocr.py とモデル

クレジット・ライセンス
  OCR：NDLOCR-Lite（国立国会図書館 NDLラボ、CC BY 4.0）https://github.com/ndl-lab/ndlocr-lite
  同梱のモデルは DINOv3 License にも従います（LICENSES/ を参照）。
  Python：Python Software Foundation License（LICENSES/python_LICENSE.txt）
TXT

# --- 5. zip にまとめる（シンボリックリンクはリンクのまま） ---
say "zip にまとめています"
ZIP="$OUT/$NAME.zip"
rm -f "$ZIP"
(cd "$WORK" && zip -qry "$ZIP" tomBinder-engine)
SIZE="$(du -h "$ZIP" | cut -f1)"
cat <<MSG

できました：${ZIP}（${SIZE}）
  Python ${PY_VERSION} / onnxruntime ${ORT_GOT:-$ORT_VERSION} / NDLOCR-Lite ${NDL_VERSION:+v$NDL_VERSION }${NDL_COMMIT}
tomBinder の「OCRエンジンを入れる…」でこの zip を選んでください。
MSG
