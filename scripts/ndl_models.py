"""tomBinder：NDLOCR-Lite の文字認識モデル（PARSeq）を用意する（read_lines.py・read_ruby.py・check_image.py で共有）。

onnxruntime は、モデルを読むたびに中身を速い形へ組み替える。3つ読むと12秒ほどかかり、行を1つ読み直すたびに待たされる。
組み替えた形を一度保存しておき、次からはそれを読む（3秒ほど。読みの結果は同じ）。
- 置く場所は環境変数 TB_MODEL_CACHE（アプリが渡す）。なければ保存しない
- 組み替えた形は、モデル・onnxruntime の版・CPU によって違うので、どれかが変わったら作り直し、古いものは消す
- 保存できない・読めないときは、元のモデルをそのまま使う
"""
import hashlib
import os
import platform
import re

MODELS = {30: "parseq-ndl-24x256-30", 50: "parseq-ndl-24x384-50", 100: "parseq-ndl-24x768-100"}


def find_model(src, prefix):
    d = os.path.join(src, "model")
    for f in sorted(os.listdir(d)):
        if f.startswith(prefix) and f.endswith(".onnx"):
            return os.path.join(d, f)
    raise SystemExit(f"認識モデル {prefix}*.onnx が見つかりません：{d}")


def cache_path(model, n, version):
    """組み替えた形の置き場所（保存しないときは None）"""
    d = os.environ.get("TB_MODEL_CACHE")
    if not d:
        return None
    st = os.stat(model)
    key = "|".join([os.path.abspath(model), str(st.st_size), str(st.st_mtime_ns), version, platform.machine(), platform.processor()])
    return os.path.join(d, f"parseq{n}-{hashlib.sha256(key.encode('utf-8')).hexdigest()[:16]}.onnx")


def remove(path):
    try:
        os.remove(path)
    except OSError:
        pass


def clean_old(path, n):
    """同じ字数用の、前の形（エンジンを入れ替える前など）を消す"""
    d = os.path.dirname(path)
    for f in os.listdir(d):
        if f.startswith(f"parseq{n}-") and f != os.path.basename(path):
            remove(os.path.join(d, f))


def open_model(PARSEQ, ort, model, charlist, n):
    """認識器を作る。PARSEQ は中で InferenceSession を作るので、その間だけ差し替えて、読むファイルと組み替え方を変える"""
    real = ort.InferenceSession
    cached = cache_path(model, n, ort.__version__)

    def make(path=None, save=None):
        def session(p, options=None, **kw):
            options = options or ort.SessionOptions()
            if path:
                options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_DISABLE_ALL
            if save:
                options.optimized_model_filepath = save
                options.log_severity_level = 3  # 「この機械用の形」という知らせを出さない
            return real(path or p, options, **kw)

        ort.InferenceSession = session
        try:
            return PARSEQ(model_path=model, charlist=charlist)
        finally:
            ort.InferenceSession = real

    if not cached:
        return make()
    if os.path.isfile(cached):
        try:
            return make(path=cached)
        except Exception:
            remove(cached)  # 壊れていたら作り直す
    tmp = f"{cached}.{os.getpid()}.tmp"
    try:
        os.makedirs(os.path.dirname(cached), exist_ok=True)
        rec = make(save=tmp)
        os.replace(tmp, cached)
        clean_old(cached, n)
        return rec
    except Exception:
        remove(tmp)
        return make()


def load_models(src, sizes=(30, 50, 100)):
    """認識器 {字数: PARSEQ} と文字の表。src（NDLOCR-Lite の src）は sys.path に入れてから呼ぶ"""
    import onnxruntime as ort
    from parseq import PARSEQ  # NDLOCR-Lite の認識器
    from yaml import safe_load

    with open(os.path.join(src, "config", "NDLmoji.yaml"), encoding="utf-8") as f:
        charlist = list(safe_load(f)["model"]["charset_train"])
    return {n: open_model(PARSEQ, ort, find_model(src, MODELS[n]), charlist, n) for n in sizes}, charlist


def crop(img, x, y, w, h, along=0.0, across=0.0):
    """枠を切り抜く。along：行の方向に字の幅の何倍広げるか、across：行と直角の方向に行幅の何倍広げるか"""
    H, W = img.shape[:2]
    vertical = h >= w
    size = w if vertical else h  # 字の大きさの目安＝行の幅
    if vertical:
        dx, dy = int(round(w * across)), int(round(size * along))
    else:
        dx, dy = int(round(size * along)), int(round(h * across))
    x0, y0 = max(0, x - dx), max(0, y - dy)
    x1, y1 = min(W, x + w + dx), min(H, y + h + dy)
    if x1 <= x0 or y1 <= y0:
        return None
    return img[y0:y1, x0:x1]


def clean(s):
    return re.sub(r"\s+", "", s or "")


def guess_chars(w, h):
    """枠の形から字数を見積もる（縦書きは高さ÷幅）"""
    return max(h, w) / max(1, min(h, w))


def cascade(recs, c, chars):
    """見積もった字数に合うモデルから読み、ocr.py と同じく字数が多ければ大きいモデルに回す。
    （30字用のモデルに長い行を読ませると、字を落として短く返すことがある）"""
    n = 30 if chars <= 22 else 50 if chars <= 40 else 100
    t = clean(recs[n].read(c))
    if n == 30 and len(t) >= 25:
        n, t = 50, clean(recs[50].read(c))
    if n == 50 and len(t) >= 45:
        t = clean(recs[100].read(c))
    return t


def read_wide(recs, img, box):
    """行を広めに切り抜いて1通りだけ読む（今の行との違い・抜けた括弧を探すのは、これだけで足りる）"""
    x, y, w, h = (int(v) for v in box)
    c = crop(img, x, y, w, h, along=0.6, across=0.12)
    return "" if c is None or c.size == 0 else cascade(recs, c, guess_chars(w, h))
