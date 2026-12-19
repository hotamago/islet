#!/usr/bin/env bash
# Cài môi trường Python dùng chung cho Edge Neural (edge-tts) và VieNeu-TTS v3 Turbo (ONNX CPU).
# Dùng: scripts/setup-tts.sh
# Có thể ghi đè vị trí venv qua ISLET_TTS_VENV.
# Mặc định chọn /data/ai/islet/venv-tts nếu /data đã có hoặc ghi được, ngược lại ~/.local/share/islet/venv-tts.
set -euo pipefail

if [[ -n "${ISLET_TTS_VENV:-}" ]]; then
    VENV=$ISLET_TTS_VENV
elif [[ -d /data/ai/islet/venv-tts || ( -d /data && -w /data ) ]]; then
    VENV=/data/ai/islet/venv-tts
else
    VENV=${XDG_DATA_HOME:-$HOME/.local/share}/islet/venv-tts
fi

if [[ -n "${UV_CACHE_DIR:-}" ]]; then
    export UV_CACHE_DIR
elif [[ -d /data && -w /data ]]; then
    export UV_CACHE_DIR=/data/cache/uv
fi

if [[ -n "${HF_HOME:-}" ]]; then
    export HF_HOME
elif [[ -d /data && -w /data ]]; then
    export HF_HOME=/data/cache/huggingface
else
    export HF_HOME=${XDG_CACHE_HOME:-$HOME/.cache}/huggingface
fi

echo "== tạo venv tại $VENV"
mkdir -p "$(dirname "$VENV")"
if command -v uv >/dev/null 2>&1; then
    uv venv --python 3.12 --allow-existing "$VENV"
    echo "== cài edge-tts, vieneu và tokenizers<1 (bằng uv)"
    uv pip install --python "$VENV/bin/python" edge-tts vieneu "tokenizers<1"
else
    if ! command -v python3 >/dev/null 2>&1; then
        echo "lỗi: thiếu python3 (và uv). Hãy cài python3 python3-venv python3-pip." >&2
        exit 1
    fi
    echo "== không có uv, dùng python3 -m venv + pip"
    python3 -m venv "$VENV"
    "$VENV/bin/pip" install --upgrade pip
    "$VENV/bin/pip" install edge-tts vieneu "tokenizers<1"
fi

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
