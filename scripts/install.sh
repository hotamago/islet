#!/usr/bin/env bash
# Cài Islet cho user hiện tại: binary, dữ liệu, cấu hình mẫu, unit systemd --user và extension GNOME Shell.
#   scripts/install.sh            build release, cài, khởi động lại daemon
#   scripts/install.sh --no-start cài nhưng không bật daemon
#   scripts/install.sh --no-aec   không cài module khử vọng của PipeWire (packaging/pipewire)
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

if [ "$AEC" = 1 ]; then
    PW_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/pipewire/pipewire.conf.d
    if [ -f "$PW_DIR/islet-echo-cancel.conf" ] && cmp -s "$ROOT/packaging/pipewire/islet-echo-cancel.conf" "$PW_DIR/islet-echo-cancel.conf"; then
        echo "== khử vọng PipeWire: đã có"
    else
        echo "== khử vọng PipeWire: $PW_DIR/islet-echo-cancel.conf (có hiệu lực sau khi đăng nhập lại)"
        install -Dm644 "$ROOT/packaging/pipewire/islet-echo-cancel.conf" "$PW_DIR/islet-echo-cancel.conf"
    fi
fi

echo "== unit systemd --user"
install -Dm644 "$ROOT/packaging/systemd/islet.service" "$UNIT_DIR/islet.service"
systemctl --user daemon-reload

if [ -x "$ROOT/scripts/install-extension.sh" ]; then
    echo "== extension GNOME Shell"
    "$ROOT/scripts/install-extension.sh"
fi

echo "== kiểm"
"$BIN_DIR/islet" doctor || true

if [ "$START" = 1 ]; then
    systemctl --user enable islet.service
    systemctl --user restart islet.service
    sleep 1
    systemctl --user --no-pager --lines=5 status islet.service || true
fi
