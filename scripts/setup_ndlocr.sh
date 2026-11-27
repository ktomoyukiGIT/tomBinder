#!/bin/bash
# tomBinder 用に NDLOCR-Lite（コマンドライン版）を導入する（開発用・上級者向け）。
# ふだんは scripts/make_engine_pack.sh で作るエンジンパックを、アプリの「OCRエンジンを入れる…」で入れる。
#   導入先：~/Library/Application Support/tomBinder/ndlocr-lite
#   - GitHub から ndlocr-lite を取得（モデル込み、約160MB）
#   - 専用の Python 仮想環境（.venv）を作り、必要なライブラリを入れる
# もう一度実行すると、最新版に更新してライブラリを入れ直す。
#
# 使い方：  bash scripts/setup_ndlocr.sh
set -euo pipefail

BASE="$HOME/Library/Application Support/tomBinder/ndlocr-lite"
REPO="https://github.com/ndl-lab/ndlocr-lite.git"

say() { printf '\n== %s\n' "$*"; }

# --- 1. Python 3.11〜3.13 を探す（Mac 版 onnxruntime 1.23.2 が対応する範囲） ---
say "Python を探しています"
PY=""
for dir in "" "$HOME/.homebrew/bin/" "/opt/homebrew/bin/" "/usr/local/bin/" "/Library/Frameworks/Python.framework/Versions/Current/bin/"; do
  for name in python3.12 python3.13 python3.11 python3; do
    cand="${dir}${name}"
    if command -v "$cand" >/dev/null 2>&1; then
      ver=$("$cand" -c 'import sys;print("%d.%d"%sys.version_info[:2])' 2>/dev/null || true)
      case "$ver" in 3.11|3.12|3.13) PY="$cand"; break 2;; esac
    fi
  done
done

USE_UV=0
if [ -z "${PY}" ]; then
  if command -v uv >/dev/null 2>&1; then
    echo "対応する Python が見つからないので、uv で Python 3.12 を用意します"
    USE_UV=1
  else
    cat <<'MSG'
Python 3.11〜3.13 が見つかりません。次のどちらかで入れてから、もう一度実行してください。
  brew install python@3.12
  brew install uv      （uv があれば、このスクリプトが Python を自動で用意します）
MSG
    exit 1
  fi
else
  echo "使用する Python：${PY}（$("${PY}" --version)）"
fi

# --- 2. ndlocr-lite を取得 ---
mkdir -p "$(dirname "${BASE}")"
if [ -d "${BASE}/.git" ]; then
  say "ndlocr-lite を更新しています"
  git -C "${BASE}" pull --ff-only
else
  say "ndlocr-lite を取得しています（約160MB）"
  git clone --depth 1 "${REPO}" "${BASE}"
fi

# --- 3. 仮想環境とライブラリ ---
say "Python の仮想環境を作っています"
cd "${BASE}"
if [ "${USE_UV}" = 1 ]; then
  uv venv --python 3.12 --clear .venv
  # GUI（flet）は使わないので除く
  grep -v '^flet' requirements.txt > .requirements-cli.txt
  uv pip install --python .venv/bin/python -r .requirements-cli.txt
else
  rm -rf .venv
  "${PY}" -m venv .venv
  .venv/bin/python -m pip install -q --upgrade pip
  grep -v '^flet' requirements.txt > .requirements-cli.txt
  say "ライブラリを入れています（数分かかります）"
  .venv/bin/python -m pip install -r .requirements-cli.txt
fi

# --- 4. 確認 ---
say "動作確認"
cd "${BASE}/src"
"${BASE}/.venv/bin/python" -c "import onnxruntime, cv2, PIL, lxml, yaml, networkx; print('onnxruntime', onnxruntime.__version__, '/', onnxruntime.get_device())"
ls model/deim-*.onnx >/dev/null
git -C "${BASE}" log -1 --format='ndlocr-lite %h（%cd）' --date=short

cat <<MSG

導入できました。tomBinder の設定は次のとおり（初期値のままで使えます）：
  Python     ${BASE}/.venv/bin/python
  src        ${BASE}/src
MSG
