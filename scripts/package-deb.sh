#!/usr/bin/env bash
# Đóng gói Islet thành gói Debian (.deb) trong dist/islet_<VERSION>_amd64.deb.
# Dùng: scripts/package-deb.sh [VERSION]
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

manifest_version() {
    awk '
        /^\[workspace\.package\]/ { section = "workspace"; next }
        /^\[package\]/ { section = "package"; next }
        /^\[/ { section = "" }
        section != "" && /^version[[:space:]]*=/ {
            sub(/^[^"]*"/, "")
            sub(/".*$/, "")
            print
            exit
        }
    ' Cargo.toml
}

WANT=$(manifest_version)
VERSION=${1:-$WANT}
if [[ "$VERSION" != "$WANT" ]]; then
    echo "VERSION $VERSION không khớp version $WANT trong Cargo.toml" >&2
    exit 1
fi

if [[ ! -x "$ROOT/target/release/islet" ]]; then
    echo "== build release"
    cargo build --release -p islet --locked
fi

DIST=$ROOT/dist
mkdir -p "$DIST"
WORK=$(mktemp -d -t islet-deb.XXXXXX)
trap 'rm -rf "$WORK"' EXIT

PKG=$WORK/pkg
EXT_DIR=$PKG/usr/share/gnome-shell/extensions/islet@hotamago.github.io

echo "== dựng cây gói .deb"
install -Dm755 "$ROOT/target/release/islet" "$PKG/usr/bin/islet"

mkdir -p "$PKG/usr/share/islet/data" "$PKG/usr/share/islet/packaging" "$PKG/usr/share/islet/scripts"
cp -a "$ROOT/data/." "$PKG/usr/share/islet/data/"
cp -a "$ROOT/packaging/." "$PKG/usr/share/islet/packaging/"
install -m755 "$ROOT/scripts/fetch-models.sh" "$ROOT/scripts/setup-tts.sh" "$ROOT/scripts/install-all.sh" \
    "$ROOT/scripts/uninstall.sh" "$PKG/usr/share/islet/scripts/"

# Script cấu hình cho user thường sau khi cài .deb
cat > "$PKG/usr/bin/islet-setup" <<'EOF'
#!/usr/bin/env bash
# Hoàn tất cài đặt Islet cho user hiện tại sau khi cài gói .deb.
# Tuỳ chọn: --no-tts-venv, --no-aec, --no-start
#          --uninstall [--purge]   gỡ phần của user (gọi /usr/share/islet/scripts/uninstall.sh)
set -euo pipefail

WITH_TTS_VENV=1
AEC=1
START=1
UNINSTALL=0
PURGE=0
for a in "$@"; do
    case "$a" in
        --no-tts-venv) WITH_TTS_VENV=0 ;;
        --no-aec) AEC=0 ;;
        --no-start) START=0 ;;
        --uninstall) UNINSTALL=1 ;;
        --purge) PURGE=1 ;;
        -h|--help)
            echo "Dùng: islet-setup [--no-tts-venv] [--no-aec] [--no-start]"
            echo "      islet-setup --uninstall [--purge]"
            exit 0
            ;;
        *) echo "đối số lạ: $a" >&2; exit 2 ;;
    esac
done

if [[ "$UNINSTALL" == 1 ]]; then
    if [[ "$PURGE" == 1 ]]; then
        exec /usr/share/islet/scripts/uninstall.sh --purge
    fi
    exec /usr/share/islet/scripts/uninstall.sh
fi
if [[ "$PURGE" == 1 ]]; then
    echo "lỗi: --purge chỉ dùng cùng --uninstall" >&2
    exit 2
fi

if [[ -n "${ISLET_MODELS:-}" ]]; then
    MODELS_DIR=$ISLET_MODELS
elif [[ -d /data/ai/islet/models || ( -d /data && -w /data ) ]]; then
    MODELS_DIR=/data/ai/islet/models
else
    MODELS_DIR=${XDG_DATA_HOME:-$HOME/.local/share}/islet/models
fi

echo "== tải model cục bộ vào $MODELS_DIR"
ISLET_MODELS="$MODELS_DIR" /usr/share/islet/scripts/fetch-models.sh

if [[ "$WITH_TTS_VENV" == 1 ]]; then
    echo "== cài môi trường giọng đọc Edge Neural & VieNeu-TTS v3 Turbo"
    if ! /usr/share/islet/scripts/setup-tts.sh; then
        echo "Cảnh báo: không cài được venv Edge/VieNeu-TTS; vẫn dùng được Piper offline." >&2
    fi
fi

CONF_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/islet
mkdir -p "$CONF_DIR/intents"
if [[ ! -e "$CONF_DIR/config.toml" ]]; then
    install -Dm644 /usr/share/islet/data/config.example.toml "$CONF_DIR/config.toml"
fi
if [[ "$MODELS_DIR" != "/data/ai/islet/models" ]] && grep -q '^models_dir = "/data/ai/islet/models"$' "$CONF_DIR/config.toml"; then
    sed -i "s|^models_dir = \"/data/ai/islet/models\"$|models_dir = \"$MODELS_DIR\"|" "$CONF_DIR/config.toml"
fi

# Bản cũ chép module khử vọng vào pipewire.conf.d nên nó nằm trong tiến trình pipewire chung và sống mãi trong đó.
PW_OLD=${XDG_CONFIG_HOME:-$HOME/.config}/pipewire/pipewire.conf.d/islet-echo-cancel.conf
if [[ -f "$PW_OLD" ]]; then
    rm -f "$PW_OLD"
    echo "== đã xoá $PW_OLD (bản cài cũ)"
    echo "   bản cũ còn chạy trong pipewire tới lần đăng nhập sau; muốn tắt ngay thì systemctl --user restart pipewire"
fi

systemctl --user daemon-reload || true
if [[ "$AEC" == 1 ]]; then
    systemctl --user enable islet-echo-cancel.service || true
else
    systemctl --user disable --now islet-echo-cancel.service >/dev/null 2>&1 || true
fi
if [[ "$START" == 1 ]]; then
    if [[ "$AEC" == 1 ]]; then
        systemctl --user restart islet-echo-cancel.service || true
    fi
    systemctl --user enable --now islet.service || true
fi
if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions enable islet@hotamago.github.io >/dev/null 2>&1 || true
fi

FOUND_AGENTS=()
for bin in claude omp agy; do
    if command -v "$bin" >/dev/null 2>&1; then
        FOUND_AGENTS+=("$bin")
    fi
done

echo ""
echo "Hoàn tất thiết lập Islet!"
if ((${#FOUND_AGENTS[@]} == 0)); then
    echo "Lưu ý: chưa tìm thấy CLI agent lớp 2 (claude, omp, agy)."
    echo "Lệnh nhanh lớp 1 dùng được ngay; để hỏi AI tự do hãy cài ít nhất một CLI agent hỗ trợ."
fi
echo "Nếu đây là lần đầu bật extension trên Wayland, hãy đăng xuất rồi đăng nhập lại."
echo "Kiểm tra: islet doctor"
EOF
chmod 755 "$PKG/usr/bin/islet-setup"

# Unit systemd --user dùng /usr/bin/islet
mkdir -p "$PKG/usr/lib/systemd/user"
sed 's|ExecStart=%h/.local/bin/islet run|ExecStart=/usr/bin/islet run|' \
    "$ROOT/packaging/systemd/islet.service" > "$PKG/usr/lib/systemd/user/islet.service"
# Module khử vọng chạy trong tiến trình pipewire riêng, đọc thẳng cấu hình trong /usr/share của gói.
sed 's|ExecStart=/usr/bin/pipewire -c %h/.local/share/islet/pipewire/islet-echo-cancel.conf|ExecStart=/usr/bin/pipewire -c /usr/share/islet/packaging/pipewire/islet-echo-cancel.conf|' \
    "$ROOT/packaging/systemd/islet-echo-cancel.service" > "$PKG/usr/lib/systemd/user/islet-echo-cancel.service"

# Extension GNOME Shell (kèm prefs và schema đã biên dịch)
mkdir -p "$EXT_DIR"
cp -a "$ROOT/extension/." "$EXT_DIR/"
if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas "$EXT_DIR/schemas"
else
    echo "lỗi: thiếu glib-compile-schemas để biên dịch schema cho gói .deb" >&2
    exit 1
fi

# Icon và desktop entry cho cửa sổ cài đặt
install -Dm644 "$ROOT/docs/assets/logo.svg" "$PKG/usr/share/icons/hicolor/scalable/apps/islet.svg"
mkdir -p "$PKG/usr/share/applications"
cat > "$PKG/usr/share/applications/islet-prefs.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Cài đặt Islet
Comment=Trợ lý giọng nói dynamic island cho GNOME 50 Wayland
Exec=gnome-extensions prefs islet@hotamago.github.io
Icon=islet
Terminal=false
Categories=Settings;Utility;
EOF

# Metadata Debian
mkdir -p "$PKG/DEBIAN"
cat > "$PKG/DEBIAN/control" <<EOF
Package: islet
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: hotamago <https://github.com/hotamago/islet>
Homepage: https://github.com/hotamago/islet
Depends: libc6, libasound2t64 | libasound2, libpulse0, libglib2.0-bin, libespeak-ng1, python3, python3-venv, curl, bzip2, tar, rsync
Description: Dynamic island voice assistant for GNOME 50 Wayland
 Local wake word, VAD and Vietnamese ASR with multi-provider TTS/ASR
 and pinned CLI agent sessions (Claude Code, omp, Antigravity).
EOF

cat > "$PKG/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "configure" ]; then
    echo "Islet đã cài xong. Chạy lệnh sau bằng user thường để tải model và bật dịch vụ:"
    echo "  islet-setup"
fi
exit 0
EOF
chmod 755 "$PKG/DEBIAN/postinst"

# Dừng dịch vụ của mọi user đang đăng nhập khi gỡ; nâng cấp thì để user tự khởi động lại (islet-setup).
cat > "$PKG/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "deconfigure" ]; then
    if command -v deb-systemd-invoke >/dev/null 2>&1; then
        deb-systemd-invoke --user stop islet.service islet-echo-cancel.service >/dev/null 2>&1 || true
    fi
fi
exit 0
EOF
chmod 755 "$PKG/DEBIAN/prerm"

# Nhắc phần còn lại trong home: gói đã gỡ thì uninstall.sh trong /usr/share cũng mất, nên phải dọn trước.
cat > "$PKG/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ]; then
    echo "Phần Islet còn trong home (~/.local/bin/islet, ~/.config/systemd/user/islet*.service, ~/.local/share/islet, ~/.config/islet, extension GNOME Shell, file khử vọng cũ): dọn bằng 'islet-setup --uninstall [--purge]' TRƯỚC khi gỡ gói, hoặc scripts/uninstall.sh trong repo."
fi
exit 0
EOF
chmod 755 "$PKG/DEBIAN/postrm"

OUT="$DIST/islet_${VERSION}_amd64.deb"
rm -f "$OUT"
dpkg-deb --build --root-owner-group "$PKG" "$OUT"
echo "== xong: $OUT"
ls -lh "$OUT"
