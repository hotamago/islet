#!/usr/bin/env bash
# Cài extension GNOME Shell của Islet cho user hiện tại (chép thẳng file, biên dịch schema). Không tự bật.
#
# Dùng: scripts/install-extension.sh [--pack-only | --uninstall]
#   --pack-only  chỉ đóng gói zip vào target/extension (để chia sẻ), không cài
#   --uninstall  gỡ extension đã cài
#
# Sau lần cài đầu: đăng xuất rồi đăng nhập lại (Wayland không nạp extension mới khi đang chạy), rồi
#   gnome-extensions enable islet@hotamago.github.io
# Cài đè lên extension đang bật cũng phải đăng nhập lại thì shell mới chạy code mới.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
uuid=islet@hotamago.github.io
src="$repo/extension"
dest="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid"

glib-compile-schemas --strict --dry-run "$src/schemas"

case "${1:-}" in
  --pack-only)
    out="$repo/target/extension"
    mkdir -p "$out"
    gnome-extensions pack "$src" --force --out-dir="$out" --extra-source=lib \
      --extra-source=prefs.js --extra-source=prefs --extra-source=icon.svg \
      --schema=schemas/org.gnome.shell.extensions.islet.gschema.xml
    echo "$out/$uuid.shell-extension.zip"
    exit 0
    ;;
  --uninstall)
    rm -rf -- "$dest"
    echo "Đã gỡ $dest"
    exit 0
    ;;
  "") ;;
  *) sed -n '2,10p' "$0"; exit 2 ;;
esac

# Chép vào thư mục tạm rồi đổi tên, để không bao giờ để lại một bản cài dở dang.
tmp="$dest.new.$$"
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp"
cp -r "$src/metadata.json" "$src/extension.js" "$src/prefs.js" "$src/prefs" "$src/stylesheet.css" "$src/lib" \
  "$src/icon.svg" "$src/schemas" "$tmp/"
rm -f "$tmp/schemas/gschemas.compiled"
glib-compile-schemas --strict "$tmp/schemas"
rm -rf -- "$dest"
mv "$tmp" "$dest"
echo "Đã cài $uuid vào $dest (chưa bật)."
if gnome-extensions list --enabled 2>/dev/null | grep -qx "$uuid"; then
  echo "Extension đang bật: đăng xuất rồi đăng nhập lại để chạy bản mới."
else
  echo "Lần đầu: đăng xuất rồi đăng nhập lại, sau đó: gnome-extensions enable $uuid"
fi
