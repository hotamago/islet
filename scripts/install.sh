#!/usr/bin/env bash
# Cài Islet cho user hiện tại: binary, dữ liệu, cấu hình mẫu, unit systemd --user và extension GNOME Shell.
#   scripts/install.sh            build release, cài, khởi động lại daemon
#   scripts/install.sh --no-start cài nhưng không bật daemon
#   scripts/install.sh --no-aec   không cài module khử vọng của PipeWire (islet-echo-cancel.service)
# Gói phát hành có sẵn bin/islet thì dùng luôn, không build lại.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
START=1
AEC=1
for a in "$@"; do
    case $a in
        --no-start) START=0 ;;
        --no-aec) AEC=0 ;;
        *) echo "đối số lạ: $a" >&2; exit 2 ;;
    esac
done

BIN_DIR=$HOME/.local/bin
DATA_DIR=${XDG_DATA_HOME:-$HOME/.local/share}/islet
CONF_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/islet
UNIT_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user

echo "== build"
if [ -x "$ROOT/bin/islet" ]; then
    echo "dùng binary dựng sẵn trong $ROOT/bin/islet"
    BIN=$ROOT/bin/islet
else
    cargo build --release -p islet --manifest-path "$ROOT/Cargo.toml"
    BIN=$ROOT/target/release/islet
fi

echo "== cài binary vào $BIN_DIR"
install -Dm755 "$BIN" "$BIN_DIR/islet"

echo "== chép thư viện câu và hành động vào $DATA_DIR/data"
mkdir -p "$DATA_DIR"
rsync -a --delete --exclude 'config.example.toml' "$ROOT/data/" "$DATA_DIR/data/"

if [ ! -e "$CONF_DIR/config.toml" ]; then
    echo "== tạo $CONF_DIR/config.toml từ cấu hình mẫu"
    install -Dm644 "$ROOT/data/config.example.toml" "$CONF_DIR/config.toml"
else
    echo "== giữ nguyên $CONF_DIR/config.toml"
fi
mkdir -p "$CONF_DIR/intents"

# Bản cũ chép module khử vọng vào pipewire.conf.d nên nó nằm trong tiến trình pipewire chung và sống mãi trong đó,
# kể cả sau khi Islet bị gỡ. Không tự khởi động lại pipewire của user.
PW_OLD=${XDG_CONFIG_HOME:-$HOME/.config}/pipewire/pipewire.conf.d/islet-echo-cancel.conf
if [ -f "$PW_OLD" ]; then
    rm -f "$PW_OLD"
    echo "== đã xoá $PW_OLD (bản cài cũ)"
    echo "   bản cũ còn chạy trong pipewire tới lần đăng nhập sau; muốn tắt ngay thì systemctl --user restart pipewire"
fi

echo "== unit systemd --user"
install -Dm644 "$ROOT/packaging/systemd/islet.service" "$UNIT_DIR/islet.service"
if [ "$AEC" = 1 ]; then
    echo "== khử vọng PipeWire: module chạy trong islet-echo-cancel.service"
    install -Dm644 "$ROOT/packaging/pipewire/islet-echo-cancel.conf" "$DATA_DIR/pipewire/islet-echo-cancel.conf"
    install -Dm644 "$ROOT/packaging/systemd/islet-echo-cancel.service" "$UNIT_DIR/islet-echo-cancel.service"
fi
systemctl --user daemon-reload

# Trước khi (khởi động lại) daemon: còn bật thì islet.service kéo nó dậy theo.
if [ "$AEC" = 1 ]; then
    systemctl --user enable islet-echo-cancel.service
else
    systemctl --user disable --now islet-echo-cancel.service >/dev/null 2>&1 || true
fi

if [ -x "$ROOT/scripts/install-extension.sh" ]; then
    echo "== extension GNOME Shell"
    "$ROOT/scripts/install-extension.sh"
fi

echo "== kiểm"
"$BIN_DIR/islet" doctor || true

if [ "$START" = 1 ]; then
    systemctl --user enable islet.service
    if [ "$AEC" = 1 ]; then
        # Một lượt restart: systemd xếp islet-echo-cancel.service (Before=islet.service) lên trước islet.
        systemctl --user restart islet-echo-cancel.service islet.service
    else
        systemctl --user restart islet.service
    fi
    sleep 1
    systemctl --user --no-pager --lines=5 status islet.service || true
fi
