#!/usr/bin/env bash
# Kiểm scripts/uninstall.sh với HOME giả và systemctl/gnome-extensions giả: gỡ đúng phần của user, giữ cấu hình,
# chạy lại vẫn mã 0, --purge xoá thêm cấu hình. Không cần cargo, không đụng máy thật.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d -t islet-uninstall.XXXXXX)
trap 'rm -rf "$TMP"' EXIT

FAKE_HOME=$TMP/home
FAKE_BIN=$TMP/bin
LOG=$TMP/cmd.log
mkdir -p "$FAKE_HOME" "$FAKE_BIN"

# systemctl và gnome-extensions giả: ghi nguyên tham số ra file để cuối test kiểm lại.
cat > "$FAKE_BIN/systemctl" <<'EOF'
#!/usr/bin/env bash
printf 'systemctl %s\n' "$*" >> "$CMD_LOG"
exit 0
EOF
cat > "$FAKE_BIN/gnome-extensions" <<'EOF'
#!/usr/bin/env bash
printf 'gnome-extensions %s\n' "$*" >> "$CMD_LOG"
exit 0
EOF
chmod 755 "$FAKE_BIN/systemctl" "$FAKE_BIN/gnome-extensions"

run_uninstall() {
    env -u XDG_CONFIG_HOME -u XDG_DATA_HOME HOME="$FAKE_HOME" PATH="$FAKE_BIN:$PATH" CMD_LOG="$LOG" \
        bash "$ROOT/scripts/uninstall.sh" "$@"
}

fail() {
    echo "LỖI: $*" >&2
    exit 1
}

require_missing() {
    if [ -e "$1" ]; then
        fail "còn $1"
    fi
}

require_exists() {
    if [ ! -e "$1" ]; then
        fail "thiếu $1"
    fi
}

# Cây cài kiểu mới (binary, hai unit, module khử vọng, extension, dữ liệu, cấu hình) kèm file kiểu cũ sót lại.
EXT=$FAKE_HOME/.local/share/gnome-shell/extensions/islet@hotamago.github.io
mkdir -p "$EXT" \
    "$FAKE_HOME/.local/bin" \
    "$FAKE_HOME/.config/systemd/user" \
    "$FAKE_HOME/.config/pipewire/pipewire.conf.d" \
    "$FAKE_HOME/.config/islet" \
    "$FAKE_HOME/.local/share/islet/data/intents" \
    "$FAKE_HOME/.local/share/islet/pipewire" \
    "$FAKE_HOME/.local/share/islet/voice"
touch "$EXT/metadata.json" \
    "$FAKE_HOME/.local/bin/islet" \
    "$FAKE_HOME/.config/systemd/user/islet.service" \
    "$FAKE_HOME/.config/systemd/user/islet-echo-cancel.service" \
    "$FAKE_HOME/.config/pipewire/pipewire.conf.d/islet-echo-cancel.conf" \
    "$FAKE_HOME/.config/islet/config.toml" \
    "$FAKE_HOME/.local/share/islet/data/intents/vi.yaml" \
    "$FAKE_HOME/.local/share/islet/pipewire/islet-echo-cancel.conf" \
    "$FAKE_HOME/.local/share/islet/voice/sample-1.wav"

run_uninstall
for unit in islet.service islet-echo-cancel.service; do
    grep -qx "systemctl --user disable --now $unit" "$LOG" || fail "không dừng riêng $unit"
done
if ! grep -q 'gnome-extensions disable islet@hotamago.github.io' "$LOG"; then
    fail "không tắt extension"
fi
require_missing "$FAKE_HOME/.local/bin/islet"
require_missing "$FAKE_HOME/.config/systemd/user/islet.service"
require_missing "$FAKE_HOME/.config/systemd/user/islet-echo-cancel.service"
require_missing "$FAKE_HOME/.config/pipewire/pipewire.conf.d/islet-echo-cancel.conf"
require_missing "$EXT"
require_missing "$FAKE_HOME/.local/share/islet/data"
require_missing "$FAKE_HOME/.local/share/islet/pipewire"
require_exists "$FAKE_HOME/.config/islet/config.toml"
require_exists "$FAKE_HOME/.local/share/islet/voice/sample-1.wav"

# Chạy lần hai vẫn mã 0 khi không còn gì để gỡ.
run_uninstall

# --purge xoá thêm cấu hình và toàn bộ dữ liệu.
run_uninstall --purge
require_missing "$FAKE_HOME/.config/islet"
require_missing "$FAKE_HOME/.local/share/islet"

echo "OK: scripts/uninstall.sh"
