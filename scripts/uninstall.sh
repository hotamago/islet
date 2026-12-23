#!/usr/bin/env bash
# Gỡ Islet cho user hiện tại: dừng dịch vụ, tắt extension, xoá binary, unit, module khử vọng, extension và dữ liệu.
#   scripts/uninstall.sh           giữ cấu hình, phiên ghim, mẫu giọng, model và môi trường giọng đọc
#   scripts/uninstall.sh --purge   xoá thêm ~/.config/islet và toàn bộ ~/.local/share/islet
# Chạy lại nhiều lần vẫn an toàn. Không bao giờ xoá model ở /data/ai/islet/models (chỉ in đường dẫn).
set -euo pipefail

PURGE=0
for a in "$@"; do
    case "$a" in
        --purge) PURGE=1 ;;
        -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
        *) echo "đối số lạ: $a" >&2; exit 2 ;;
    esac
done

DATA_DIR=${XDG_DATA_HOME:-$HOME/.local/share}/islet
CONF_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/islet
UNIT_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
EXT_DIR=${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/islet@hotamago.github.io
# Bản cũ chép module khử vọng vào pipewire.conf.d; bản hiện tại chạy nó trong islet-echo-cancel.service.
PW_OLD=${XDG_CONFIG_HOME:-$HOME/.config}/pipewire/pipewire.conf.d/islet-echo-cancel.conf
MODELS_DIR=/data/ai/islet/models

echo "== dừng dịch vụ"
# Từng unit một: gọi chung thì một unit chưa từng cài làm systemctl dừng lại trước khi tắt unit kia.
for unit in islet.service islet-echo-cancel.service; do
    systemctl --user disable --now "$unit" >/dev/null 2>&1 || true
done

echo "== tắt extension"
if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions disable islet@hotamago.github.io >/dev/null 2>&1 || true
fi

echo "== xoá binary, unit, module khử vọng, extension và dữ liệu"
rm -f "$HOME/.local/bin/islet"
rm -f "$UNIT_DIR/islet.service" "$UNIT_DIR/islet-echo-cancel.service"
if [ -f "$PW_OLD" ]; then
    rm -f "$PW_OLD"
    echo "   đã xoá $PW_OLD (bản cài cũ)"
    echo "   bản cũ còn chạy trong pipewire tới lần đăng nhập sau; muốn tắt ngay thì systemctl --user restart pipewire"
fi
rm -rf "$EXT_DIR"
rm -rf "$DATA_DIR/data" "$DATA_DIR/pipewire"
systemctl --user daemon-reload >/dev/null 2>&1 || true

if [ "$PURGE" = 1 ]; then
    echo "== --purge: xoá cấu hình, phiên ghim và mẫu giọng"
    rm -rf "$CONF_DIR" "$DATA_DIR"
fi

echo "== xong"
if [ "$PURGE" = 1 ]; then
    echo "Đã xoá cấu hình, phiên ghim và dữ liệu của Islet."
else
    echo "Giữ lại $CONF_DIR (cấu hình, phiên ghim, mẫu giọng); thêm --purge để xoá cả cấu hình và $DATA_DIR."
fi
if [ -d "$MODELS_DIR" ]; then
    echo "Model không bị xoá: $MODELS_DIR (muốn xoá thì tự xoá tay)."
fi
