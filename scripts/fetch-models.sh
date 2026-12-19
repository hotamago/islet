#!/usr/bin/env bash
# Tải model cho Islet về $ISLET_MODELS (tự chọn /data/ai/islet/models nếu có /data ghi được,
# ngược lại dùng ${XDG_DATA_HOME:-$HOME/.local/share}/islet/models).
# Mỗi model kiểm sha256 trước khi giải nén (riêng các gói Whisper tuỳ chọn ghi "-" khi chưa chốt digest).
# Chạy lại thì bỏ qua model đã có (theo file .ok trong thư mục model).
#
#   scripts/fetch-models.sh                   bộ mặc định: KWS, VAD, ASR tiếng Việt, giọng đọc vais1000 (CC BY 4.0)
#   scripts/fetch-models.sh --alt             thêm model để so sánh (ASR vi 30M nhỏ hơn, KWS zh-en âm vị)
#   scripts/fetch-models.sh --dev             thêm các giọng TTS khác để sinh file wav kiểm thử (tests/fixtures)
#   scripts/fetch-models.sh --whisper-base    thêm ASR Whisper Base (nhẹ, đa ngôn ngữ / mix Việt–Anh)
#   scripts/fetch-models.sh --whisper-small   thêm ASR Whisper Small (đa ngôn ngữ / mix Việt–Anh)
#   scripts/fetch-models.sh --whisper-turbo   thêm ASR Whisper Large v3 Turbo (mix Việt–Anh tốt nhất offline)
set -euo pipefail

if [[ -n "${ISLET_MODELS:-}" ]]; then
  DEST=$ISLET_MODELS
elif [[ -d /data/ai/islet/models || ( -d /data && -w /data ) ]]; then
  DEST=/data/ai/islet/models
else
  DEST=${XDG_DATA_HOME:-$HOME/.local/share}/islet/models
fi
BASE=https://github.com/k2-fsa/sherpa-onnx/releases/download

# tên thư mục | đường dẫn trong release | sha256 | loại (tar: giải nén, lấy thư mục con duy nhất; file: một file)
DEFAULT=(
  "kws-gigaspeech-3.3M|kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2|f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a|tar"
  "asr-vi-int8-2025-04-20|asr-models/sherpa-onnx-zipformer-vi-int8-2025-04-20.tar.bz2|48d0fdc9b3515eb9b00c4dfec2883207ee5ebe5c95b1959e7afce87fc3391938|tar"
  "vad-silero|asr-models/silero_vad.onnx|9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6|file"
  "tts-vi-vais1000|tts-models/vits-piper-vi_VN-vais1000-medium-int8.tar.bz2|60e8b82a27cfb9bfa527f5789f0879d02ec73a7397659973b937c823c326d5dd|tar"
)
ALT=(
  "asr-vi-30M-int8|asr-models/sherpa-onnx-zipformer-vi-30M-int8-2026-02-09.tar.bz2|da8b637947091829d7ee9eda23da2a4ec7caa399233a3f4e34eb719fb2ea6b9b|tar"
  "kws-zh-en-3M|kws-models/sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20.tar.bz2|68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6|tar"
)
DEV=(
  "tts-vi-25hours|tts-models/vits-piper-vi_VN-25hours_single-low-int8.tar.bz2|88df4b7fdff4bd441f1f1fa9f4b4d0f03b8777d69fd0d423912e3f78bba57312|tar"
  "tts-vi-vivos|tts-models/vits-piper-vi_VN-vivos-x_low-int8.tar.bz2|dcbae732d8f8b574f66e3fb147d9210cf4bbeadaec498308dcddb85e5bf0122f|tar"
  "tts-en-amy|tts-models/vits-piper-en_US-amy-low-int8.tar.bz2|93070ac9fadf512e56c46bdd0c5d2ce96b424fdc4e683d560167410bd2c4df7d|tar"
  "tts-en-ryan|tts-models/vits-piper-en_US-ryan-low-int8.tar.bz2|659a39069edef4f0a64fa16119fa1e36c9b9644839a61aed73872f16c2e7ecb2|tar"
)
WHISPER_BASE=(
  "asr-whisper-base|asr-models/sherpa-onnx-whisper-base.tar.bz2|-|tar"
)
WHISPER_SMALL=(
  "asr-whisper-small|asr-models/sherpa-onnx-whisper-small.tar.bz2|-|tar"
)
WHISPER_TURBO=(
  "asr-whisper-turbo|asr-models/sherpa-onnx-whisper-turbo.tar.bz2|-|tar"
)

SETS=("${DEFAULT[@]}")
for arg in "$@"; do
  case "$arg" in
    --alt) SETS+=("${ALT[@]}") ;;
    --dev) SETS+=("${DEV[@]}") ;;
    --whisper-base) SETS+=("${WHISPER_BASE[@]}") ;;
    --whisper-small) SETS+=("${WHISPER_SMALL[@]}") ;;
    --whisper-turbo) SETS+=("${WHISPER_TURBO[@]}") ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "Không hiểu tham số: $arg" >&2; exit 2 ;;
  esac
done

mkdir -p "$DEST"
TMP=$(mktemp -d "$DEST/.dl.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

fetch() {
  local name=$1 path=$2 sha=$3 kind=$4
  local out="$DEST/$name"
  if [[ -f "$out/.ok" ]]; then echo "có rồi: $name"; return; fi
  local file="$TMP/${path##*/}"
  echo "tải: $name"
  curl -fsSL --proto '=https' --retry 3 -o "$file" "$BASE/$path"
  local got; got=$(sha256sum "$file" | cut -d' ' -f1)
  if [[ "$sha" != "-" && "$got" != "$sha" ]]; then
    echo "sai sha256 cho $name: $got" >&2; return 1
  fi
  rm -rf "$out.part"; mkdir -p "$out.part"
  if [[ $kind == tar ]]; then
    # Không nhận đường dẫn tuyệt đối hay ".." trong gói tải về.
    if tar tjf "$file" | grep -qE '(^/|(^|/)\.\.(/|$))'; then echo "gói $name có đường dẫn lạ" >&2; return 1; fi
    tar xjf "$file" -C "$out.part" --no-same-owner --no-same-permissions --strip-components=1
  else
    cp "$file" "$out.part/"
  fi
  echo "$got  ${path##*/}" > "$out.part/.ok"
  rm -rf "$out"; mv "$out.part" "$out"
}

for entry in "${SETS[@]}"; do
  IFS='|' read -r name path sha kind <<< "$entry"
  fetch "$name" "$path" "$sha" "$kind"
done
echo "model ở $DEST"
