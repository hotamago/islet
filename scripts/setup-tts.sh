#!/usr/bin/env bash
# Cài môi trường Python dùng chung cho Edge Neural (edge-tts) và VieNeu-TTS v3 Turbo (ONNX CPU) trên /data.
# Dùng: scripts/setup-tts.sh
# Có thể ghi đè vị trí venv qua ISLET_TTS_VENV (mặc định /data/ai/islet/venv-tts).
set -euo pipefail

VENV=${ISLET_TTS_VENV:-/data/ai/islet/venv-tts}
export UV_CACHE_DIR=${UV_CACHE_DIR:-/data/cache/uv}
export HF_HOME=${HF_HOME:-/data/cache/huggingface}

if ! command -v uv >/dev/null 2>&1; then
    echo "lỗi: thiếu uv (cài tại https://docs.astral.sh/uv/)" >&2
    exit 1
fi

echo "== tạo venv tại $VENV"
mkdir -p "$(dirname "$VENV")"
uv venv --python 3.12 --allow-existing "$VENV"

echo "== cài edge-tts, vieneu và tokenizers<1"
uv pip install --python "$VENV/bin/python" edge-tts vieneu "tokenizers<1"

echo "== tải trước model VieNeu-TTS v3 Turbo (int8) vào $HF_HOME"
"$VENV/bin/python" -c '
from vieneu import Vieneu
tts = Vieneu(precision="int8")
available = [v[1] if isinstance(v, (tuple, list)) and len(v) > 1 else v for v in tts.list_preset_voices()]
for want in ("Trúc Ly", "Ngọc Huyền"):
    status = "có" if want in available else "không thấy"
    print(f"  giọng {want}: {status}")
print("  sẵn sàng!")
'

echo "== hoàn tất: $VENV"
