#!/usr/bin/env bash
# Kiểm extension Islet trong một GNOME Shell ẩn (không đụng phiên đang dùng).
# Dựng bản extension tạm (có schema đã biên dịch), chạy shell headless với extension thăm dò,
# extension thăm dò nạp Islet và chạy daemon giả theo kịch bản. Kết quả: THƯ_MỤC/checks.txt, ảnh *.png, shell.log.
#
# Dùng: tests/extension/run-headless.sh [THƯ_MỤC_KẾT_QUẢ]
#   ISLET_TEST_WITH_USER_EXTS=1  bật kèm các extension đang bật ở phiên thật (kiểm xung đột)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
tool=${GNOME_HEADLESS_TEST:-$HOME/work/personal/tools/gnome-headless-test/gnome-headless-test.sh}
out=$(mkdir -p "${1:-$repo/target/extension-test}" && cd "${1:-$repo/target/extension-test}" && pwd)
rm -f "$out"/*.png "$out"/checks.txt "$out"/fake-daemon.* "$out"/probe-error.txt

stage=$(mktemp -d "${TMPDIR:-/tmp}/islet-ext.XXXXXX")
trap 'rm -rf "$stage"' EXIT
# Cài bằng chính script cài thật, vào thư mục tạm: kiểm luôn bố cục sau khi cài.
XDG_DATA_HOME="$stage" "$repo/scripts/install-extension.sh" >/dev/null
ext="$stage/gnome-shell/extensions/islet@hotamago.github.io"

# Ảnh chụp thử được lưu vào thư mục ảnh của user rồi xoá; ghi nhớ thư mục nào có sẵn để dọn thư mục do bộ kiểm tạo.
shots=("$HOME/Screenshots" "$HOME/Pictures/Screenshots")
pre=()
for d in "${shots[@]}"; do [ -d "$d" ] && pre+=("$d"); done

python3 -I - "$out/config.json" "$ext" "$here/fake_daemon.py" <<'PY'
import json, sys
json.dump({"extDir": sys.argv[2], "fakeDaemon": sys.argv[3]}, open(sys.argv[1], "w"))
PY

exts=(-e 'islet-probe@local')
[ -n "${ISLET_TEST_WITH_USER_EXTS:-}" ] && exts=()
"$tool" -p "$here/probe" "${exts[@]}" -s 1920x1080 -t "${ISLET_TEST_SECONDS:-150}" "$out" >/dev/null

for d in "${shots[@]}"; do
  if [ -d "$d" ] && [[ ! " ${pre[*]-} " == *" $d "* ]]; then rmdir "$d" 2>/dev/null || true; fi
done

echo "== Kết quả: $out"
cat "$out/checks.txt" 2>/dev/null || echo "(không có checks.txt: xem $out/probe-error.txt, $out/fake-daemon.out)"
echo "== Lỗi JS / cảnh báo của Islet trong shell.log:"
/usr/bin/grep -nE 'JS ERROR|JS WARNING|islet|Islet' "$out/shell.log" | /usr/bin/grep -v 'islet-probe' | head -40 || echo "(không có)"
! /usr/bin/grep -q '^FAIL' "$out/checks.txt"
