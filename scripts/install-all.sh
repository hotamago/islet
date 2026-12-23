#!/usr/bin/env bash
# Bộ cài Islet "tất cả trong một" cho Ubuntu/Debian (GNOME 50 Wayland).
# Tự cài gói hệ thống, tải bản phát hành mới nhất (hoặc dùng AppDir/repo hiện tại), tải model,
# cài môi trường TTS (Edge Neural & VieNeu-TTS v3 Turbo), cài extension GNOME Shell và bật daemon.
#
# Dùng nhanh:
#   curl -fsSL https://raw.githubusercontent.com/hotamago/islet/main/scripts/install-all.sh | bash
# Tuỳ chọn:
#   --from-source          build từ mã nguồn (clone repo nếu chưa ở trong repo)
#   --from-appdir <dir>    cài từ AppDir (AppImage gọi tự động)
#   --no-tts-venv          bỏ qua Edge Neural / VieNeu-TTS (chỉ dùng Piper offline nhẹ)
#   --no-start             cài xong không tự khởi động daemon
#   --no-aec               không cài module khử vọng PipeWire
#   --skip-apt             bỏ qua bước apt-get (đã cài đủ gói hệ thống)
#   -h, --help             xem hướng dẫn
set -euo pipefail

REPO_URL=${ISLET_REPO_URL:-https://github.com/hotamago/islet}
REPO_SLUG=${ISLET_REPO_SLUG:-hotamago/islet}

FROM_SOURCE=0
APPDIR=""
WITH_TTS_VENV=1
INSTALL_ARGS=()
SKIP_APT=0

while (($# > 0)); do
    case "$1" in
        --from-source) FROM_SOURCE=1 ;;
        --from-appdir)
            shift
            APPDIR=${1:-}
            [[ -n "$APPDIR" ]] || { echo "lỗi: thiếu đường dẫn sau --from-appdir" >&2; exit 2; }
            ;;
        --install) ;;  # AppRun truyền kèm
        --no-tts-venv) WITH_TTS_VENV=0 ;;
        --no-start|--no-aec) INSTALL_ARGS+=("$1") ;;
        --skip-apt) SKIP_APT=1 ;;
        -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
        *) echo "đối số lạ: $1" >&2; exit 2 ;;
    esac
    shift
done

say() { printf '\n==> %s\n' "$*"; }
warn() { printf 'Cảnh báo: %s\n' "$*" >&2; }

# 1. Kiểm tra hệ điều hành & desktop
if [[ -r /etc/os-release ]]; then
    # shellcheck source=/dev/null
    . /etc/os-release
    say "Hệ điều hành: ${PRETTY_NAME:-unknown}"
    if [[ "${ID:-}" != "ubuntu" && "${ID:-}" != "debian" && "${ID_LIKE:-}" != *ubuntu* && "${ID_LIKE:-}" != *debian* ]]; then
        warn "Script tối ưu cho Ubuntu/Debian; các distro khác có thể cần tự cài gói hệ thống (--skip-apt)."
    fi
fi

if [[ "${XDG_SESSION_TYPE:-}" != "wayland" ]]; then
    warn "Chưa thấy phiên Wayland (XDG_SESSION_TYPE=${XDG_SESSION_TYPE:-trống}). Islet chỉ hỗ trợ GNOME 50 trên Wayland."
fi

if [[ -n "${ISLET_MODELS:-}" ]]; then
    MODELS_DIR=$ISLET_MODELS
elif [[ -d /data/ai/islet/models || ( -d /data && -w /data ) ]]; then
    MODELS_DIR=/data/ai/islet/models
else
    MODELS_DIR=${XDG_DATA_HOME:-$HOME/.local/share}/islet/models
fi

# 2. Xác định nguồn cài (AppDir / repo hiện tại / release tarball / clone & build)
SCRIPT_DIR=""
if [[ -n "${BASH_SOURCE[0]:-}" && -f "${BASH_SOURCE[0]}" ]]; then
    SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
fi
SRC_ROOT=""
TMP_DIR=""
cleanup() {
    if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT

NEED_BUILD=0
if [[ -n "$APPDIR" ]]; then
    SRC_ROOT="$APPDIR/usr/share/islet"
elif [[ "$FROM_SOURCE" == 0 && -n "$SCRIPT_DIR" && -f "$SCRIPT_DIR/../Cargo.toml" && -d "$SCRIPT_DIR/../data" ]]; then
    SRC_ROOT=$(cd "$SCRIPT_DIR/.." && pwd)
    if [[ ! -x "$SRC_ROOT/bin/islet" ]]; then
        NEED_BUILD=1
    fi
elif [[ "$FROM_SOURCE" == 1 && -n "$SCRIPT_DIR" && -f "$SCRIPT_DIR/../Cargo.toml" && -d "$SCRIPT_DIR/../data" ]]; then
    SRC_ROOT=$(cd "$SCRIPT_DIR/.." && pwd)
    NEED_BUILD=1
fi

# 3. Cài gói hệ thống
if [[ "$SKIP_APT" == 0 ]]; then
    if command -v apt-get >/dev/null 2>&1; then
        say "Cài gói hệ thống qua apt"
        ALSA_PKG="libasound2t64"
        if ! apt-cache show libasound2t64 >/dev/null 2>&1; then
            ALSA_PKG="libasound2"
        fi
        PKGS=(curl tar bzip2 rsync ca-certificates libglib2.0-bin libespeak-ng1 libpulse0 "$ALSA_PKG" python3 python3-venv python3-pip)
        if [[ "$FROM_SOURCE" == 1 || "$NEED_BUILD" == 1 ]]; then
            PKGS+=(git build-essential pkg-config libasound2-dev libpulse-dev)
        fi
        if [[ ${EUID:-$(id -u)} -eq 0 ]]; then
            apt-get update && apt-get install -y "${PKGS[@]}"
        else
            sudo apt-get update && sudo apt-get install -y "${PKGS[@]}"
        fi
    else
        warn "Không thấy apt-get; bỏ qua cài gói hệ thống."
    fi
fi

# 4. Tải release tarball hoặc clone nguồn nếu chưa có SRC_ROOT
if [[ -z "$SRC_ROOT" ]]; then
    TMP_DIR=$(mktemp -d -t islet-install.XXXXXX)
    TAR_URL=""
    if [[ "$FROM_SOURCE" == 0 ]]; then
        say "Tìm bản phát hành mới nhất tại $REPO_SLUG"
        TAR_URL=$(curl -fsSL "https://api.github.com/repos/$REPO_SLUG/releases/latest" 2>/dev/null \
            | python3 -c '
import json, sys
try:
    data = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for a in data.get("assets", []):
    n = a.get("name", "")
    if n.startswith("islet-") and n.endswith("-x86_64-linux.tar.gz"):
        print(a.get("browser_download_url", ""))
        break
' || true)
    fi

    if [[ -n "$TAR_URL" ]]; then
        say "Tải gói $TAR_URL"
        curl -fsSL --proto '=https' --retry 3 -o "$TMP_DIR/islet.tar.gz" "$TAR_URL"
        tar -xzf "$TMP_DIR/islet.tar.gz" -C "$TMP_DIR"
        SRC_ROOT=$(find "$TMP_DIR" -maxdepth 1 -mindepth 1 -type d -name 'islet-*' | head -n 1)
        [[ -n "$SRC_ROOT" ]] || { echo "lỗi: không tìm thấy thư mục giải nén trong tarball" >&2; exit 1; }
    else
        say "Chưa có tarball phát hành (hoặc chọn --from-source): clone mã nguồn và build"
        if ! command -v git >/dev/null 2>&1; then
            echo "lỗi: thiếu git để clone mã nguồn" >&2
            exit 1
        fi
        git clone --depth 1 "$REPO_URL.git" "$TMP_DIR/islet"
        SRC_ROOT="$TMP_DIR/islet"
        NEED_BUILD=1
        if [[ "$SKIP_APT" == 0 ]] && command -v apt-get >/dev/null 2>&1; then
            BUILD_PKGS=(build-essential pkg-config libasound2-dev libpulse-dev)
            if [[ ${EUID:-$(id -u)} -eq 0 ]]; then
                apt-get install -y "${BUILD_PKGS[@]}"
            else
                sudo apt-get install -y "${BUILD_PKGS[@]}"
            fi
        fi
    fi
fi

# 5. Đảm bảo có cargo nếu cần build từ nguồn
if [[ "$NEED_BUILD" == 1 ]] && ! command -v cargo >/dev/null 2>&1; then
    say "Cài Rust (rustup)"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    # shellcheck source=/dev/null
    . "$HOME/.cargo/env"
fi

# 6. Tải model cục bộ (KWS, VAD, ASR tiếng Việt, Piper dự phòng)
say "Tải model cục bộ vào $MODELS_DIR"
ISLET_MODELS="$MODELS_DIR" "$SRC_ROOT/scripts/fetch-models.sh"

# 7. Cài môi trường TTS Edge Neural + VieNeu-TTS v3 Turbo
if [[ "$WITH_TTS_VENV" == 1 ]]; then
    say "Cài môi trường giọng đọc Edge Neural & VieNeu-TTS v3 Turbo"
    if ! "$SRC_ROOT/scripts/setup-tts.sh"; then
        warn "Không cài được môi trường Edge/VieNeu-TTS; Islet vẫn dùng được giọng offline Piper nhẹ."
    fi
fi

# 8. Cài binary, dữ liệu, unit systemd --user và extension GNOME Shell
say "Cài đặt Islet"
if [[ -n "$APPDIR" ]]; then
    BIN_DIR="$HOME/.local/bin"
    DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/islet"
    CONF_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/islet"
    UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
    install -Dm755 "$APPDIR/usr/bin/islet" "$BIN_DIR/islet"
    mkdir -p "$DATA_DIR"
    rsync -a --delete --exclude 'config.example.toml' "$APPDIR/usr/share/islet/data/" "$DATA_DIR/data/"
    if [[ ! -e "$CONF_DIR/config.toml" ]]; then
        install -Dm644 "$APPDIR/usr/share/islet/data/config.example.toml" "$CONF_DIR/config.toml"
    fi
    mkdir -p "$CONF_DIR/intents"
    NO_AEC=0
    NO_START=0
    for a in "${INSTALL_ARGS[@]}"; do
        [[ "$a" == "--no-aec" ]] && NO_AEC=1
        [[ "$a" == "--no-start" ]] && NO_START=1
    done
    # Bản cũ chép module khử vọng vào pipewire.conf.d nên nó nằm trong tiến trình pipewire chung và sống mãi trong đó.
    PW_OLD="${XDG_CONFIG_HOME:-$HOME/.config}/pipewire/pipewire.conf.d/islet-echo-cancel.conf"
    if [[ -f "$PW_OLD" ]]; then
        rm -f "$PW_OLD"
        echo "==> đã xoá $PW_OLD (bản cài cũ)"
        echo "    bản cũ còn chạy trong pipewire tới lần đăng nhập sau; muốn tắt ngay thì systemctl --user restart pipewire"
    fi
    install -Dm644 "$APPDIR/usr/share/islet/packaging/systemd/islet.service" "$UNIT_DIR/islet.service"
    if [[ "$NO_AEC" == 0 ]]; then
        install -Dm644 "$APPDIR/usr/share/islet/packaging/pipewire/islet-echo-cancel.conf" "$DATA_DIR/pipewire/islet-echo-cancel.conf"
        install -Dm644 "$APPDIR/usr/share/islet/packaging/systemd/islet-echo-cancel.service" "$UNIT_DIR/islet-echo-cancel.service"
    fi
    EXT_DEST="$HOME/.local/share/gnome-shell/extensions/islet@hotamago.github.io"
    rm -rf "$EXT_DEST"
    mkdir -p "$EXT_DEST"
    cp -a "$APPDIR/usr/share/islet/extension/." "$EXT_DEST/"
    glib-compile-schemas "$EXT_DEST/schemas"
    systemctl --user daemon-reload || true
    if [[ "$NO_AEC" == 0 ]]; then
        systemctl --user enable islet-echo-cancel.service || true
    else
        systemctl --user disable --now islet-echo-cancel.service >/dev/null 2>&1 || true
    fi
    if [[ "$NO_START" == 0 ]]; then
        if [[ "$NO_AEC" == 0 ]]; then
            systemctl --user restart islet-echo-cancel.service || true
        fi
        systemctl --user enable --now islet.service || true
    fi
else
    "$SRC_ROOT/scripts/install.sh" "${INSTALL_ARGS[@]}"
fi

# Cập nhật models_dir trong config.toml nếu máy không dùng /data
CONF_FILE="${XDG_CONFIG_HOME:-$HOME/.config}/islet/config.toml"
if [[ -f "$CONF_FILE" && "$MODELS_DIR" != "/data/ai/islet/models" ]]; then
    if grep -q '^models_dir = "/data/ai/islet/models"$' "$CONF_FILE"; then
        sed -i "s|^models_dir = \"/data/ai/islet/models\"$|models_dir = \"$MODELS_DIR\"|" "$CONF_FILE"
        systemctl --user restart islet.service >/dev/null 2>&1 || true
    fi
fi

# 9. Bật extension GNOME Shell
if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions enable islet@hotamago.github.io >/dev/null 2>&1 || true
fi

# 10. Kiểm tra CLI agent lớp 2
FOUND_AGENTS=()
for bin in claude omp agy; do
    if command -v "$bin" >/dev/null 2>&1; then
        FOUND_AGENTS+=("$bin")
    fi
done

say "Hoàn tất cài đặt Islet!"
if ((${#FOUND_AGENTS[@]} == 0)); then
    cat <<'EOF'

Lưu ý: chưa tìm thấy CLI agent lớp 2 nào (claude, omp, agy).
- Các lệnh nhanh cục bộ (lớp 1: chụp màn hình, âm lượng, mở app, khoá màn hình...) dùng được ngay.
- Để hỏi đáp AI tự do (lớp 2), hãy cài ít nhất một trợ lý CLI được hỗ trợ:
    * Claude Code:   https://docs.anthropic.com/en/docs/claude-code
    * omp:           https://github.com/hotamago/omp
    * Antigravity:   cài `agy` CLI
  rồi chọn trong: gnome-extensions prefs islet@hotamago.github.io -> trang Trợ lý.
EOF
else
    echo "CLI agent lớp 2 đã có sẵn: ${FOUND_AGENTS[*]}"
fi

echo ""
echo "Bước cuối: nếu đây là lần đầu bật extension trên Wayland, hãy ĐĂNG XUẤT rồi ĐĂNG NHẬP LẠI."
echo "Gọi Islet bằng: 'hey neko' hoặc phím tắt Super+Alt+Space."
echo "Kiểm tra hệ thống: islet doctor"
