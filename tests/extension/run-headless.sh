#!/usr/bin/env bash
# Kiểm extension Islet trong một GNOME Shell ẩn (không đụng phiên đang dùng).
# Cài extension vào thư mục tạm bằng script cài thật, chạy shell headless với extension thăm dò; extension thăm dò
# chạy một kịch bản kiểm. Kết quả: THƯ_MỤC/checks.txt, ảnh *.png, shell.log.
#
# Dùng: tests/extension/run-headless.sh [--real|--demo|--prefs] [THƯ_MỤC_KẾT_QUẢ]
#   (mặc định)  daemon giả tests/extension/fake_daemon.py: đi qua mọi trạng thái, gọi mọi hành động
#   --real      daemon thật (target/debug/islet, tự build), kịch bản tests/extension/real_daemon.py.
#               Lệnh exec của daemon bị thay bằng lệnh giả: không có gì chạy thật trên máy.
#   --demo      kịch bản tests/extension/demo.py: ảnh và khung GIF cho README, nền gradient trong phiên ẩn
#   --prefs     cửa sổ cài đặt: daemon giả tests/extension/fake_settings_daemon.py, kịch bản prefs_test.js
#   ISLET_TEST_WITH_USER_EXTS=1  bật kèm các extension đang bật ở phiên thật (kiểm xung đột)
#   ISLET_BIN=…                  dùng binary islet có sẵn thay vì build
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
tool=${GNOME_HEADLESS_TEST:-$HOME/work/personal/tools/gnome-headless-test/gnome-headless-test.sh}
mode=fake
case "${1:-}" in
  --real) mode=real; shift ;;
  --demo) mode=demo; shift ;;
  --prefs) mode=prefs; shift ;;
esac
default_out="$repo/target/extension-test"
[ "$mode" = real ] && default_out="$repo/target/extension-test-real"
[ "$mode" = demo ] && default_out="$repo/target/extension-demo"
[ "$mode" = prefs ] && default_out="$repo/target/extension-prefs"
out=$(mkdir -p "${1:-$default_out}" && cd "${1:-$default_out}" && pwd)
rm -f "$out"/*.png "$out"/*.log "$out"/*.out "$out"/checks.txt "$out"/probe-error.txt \
  "$out"/prefs-probe-error.txt "$out"/prefs-test-error.txt
rm -rf "$out"/frames "$out"/geometry.json "$out"/wallpaper.png

stage=$(mktemp -d "${TMPDIR:-/tmp}/islet-ext.XXXXXX")
trap 'rm -rf "$stage"' EXIT

if [ "$mode" = prefs ]; then
  # Cửa sổ cài đặt không cần extension đã cài: chỉ cần schema đã biên dịch và mã trong repo.
  mkdir -p "$stage/schemas"
  cp "$repo"/extension/schemas/*.gschema.xml "$stage/schemas/"
  glib-compile-schemas --strict "$stage/schemas"
  python3 -I - "$out/prefs-config.json" "$repo" "$stage/schemas" "$out" <<'PY'
import json, sys
_, path, repo, schema_dir, out = sys.argv
json.dump({"repo": repo, "schemaDir": schema_dir, "out": out}, open(path, "w"))
PY
  # Extension thăm dò tạm: chạy prefs_test.js trong phiên shell ẩn rồi tắt shell khi xong.
  mkdir -p "$stage/prefs-probe"
  cat > "$stage/prefs-probe/metadata.json" <<'JSON'
{"uuid":"islet-prefs-probe@local","name":"Islet prefs probe","description":"Chạy bộ kiểm cửa sổ cài đặt Islet trong shell headless","shell-version":["50"]}
JSON
  cat > "$stage/prefs-probe/extension.js" <<'JS'
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const OUT = GLib.getenv('PROBE_OUT');

export default class PrefsProbe extends Extension {
    enable() {
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 2500, () => {
            try {
                if (Main.overview.visible)
                    Main.overview.hide();
                const [, bytes] = GLib.file_get_contents(`${OUT}/prefs-config.json`);
                const cfg = JSON.parse(new TextDecoder().decode(bytes));
                const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.STDERR_MERGE});
                launcher.set_stdout_file_path(`${OUT}/prefs-test.out`);
                launcher.setenv('GSETTINGS_SCHEMA_DIR', cfg.schemaDir, true);
                launcher.setenv('ISLET_REPO', cfg.repo, true);
                launcher.setenv('PROBE_OUT', OUT, true);
                const proc = launcher.spawnv(['gjs', '-m', `${cfg.repo}/tests/extension/prefs_test.js`]);
                proc.wait_async(null, () => {
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 500, () => {
                        global.context.terminate();
                        return GLib.SOURCE_REMOVE;
                    });
                });
            } catch (e) {
                GLib.file_set_contents(`${OUT}/prefs-probe-error.txt`, `${e}\n${e.stack}\n`);
                global.context.terminate();
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    disable() {}
}
JS
  "$tool" -p "$stage/prefs-probe" -e 'islet-probe@local' -s 1920x1080 -t "${ISLET_TEST_SECONDS:-150}" "$out" >/dev/null
  echo "== Kết quả: $out"
  cat "$out/checks.txt" 2>/dev/null || echo "(không có checks.txt: xem $out/prefs-test.out, $out/prefs-probe-error.txt)"
  /usr/bin/grep -q '^TỔNG' "$out/checks.txt" 2>/dev/null && ! /usr/bin/grep -q '^FAIL' "$out/checks.txt"
  exit
fi

# Cài bằng chính script cài thật, vào thư mục tạm: kiểm luôn bố cục sau khi cài.
XDG_DATA_HOME="$stage" "$repo/scripts/install-extension.sh" >/dev/null
ext="$stage/gnome-shell/extensions/islet@hotamago.github.io"

bin="" driver="$here/fake_daemon.py" secs=${ISLET_TEST_SECONDS:-150}
if [ "$mode" = real ]; then
  if [ -z "${ISLET_BIN:-}" ]; then
    (cd "$repo" && cargo build -q -p islet)
    ISLET_BIN="$repo/target/debug/islet"
  fi
  # Chép ra chỗ riêng: cargo build chạy song song không thay binary giữa chừng.
  cp "$ISLET_BIN" "$stage/islet"
  bin="$stage/islet" driver="$here/real_daemon.py" secs=${ISLET_TEST_SECONDS:-300}
fi
[ "$mode" = demo ] && { driver="$here/demo.py"; secs=${ISLET_TEST_SECONDS:-240}; }
# ISLET_TEST_DRIVER=…  kịch bản khác cho chế độ giả (ví dụ tests/extension/glow_shots.py)
[ -n "${ISLET_TEST_DRIVER:-}" ] && driver=$ISLET_TEST_DRIVER

# Shell ẩn không có user-dirs.dirs nên ảnh chụp thử rơi vào ~/Screenshots (không phải thư mục ảnh của phiên thật).
# Ghi lại những gì có sẵn ở đó để chỉ xoá ảnh do bộ kiểm tạo.
shots="$HOME/Screenshots"
had_shots=0
[ -d "$shots" ] && had_shots=1
before=$(mktemp "$stage/shots.XXXXXX")
[ "$had_shots" = 1 ] && ls -1 "$shots" > "$before"

python3 -I - "$out/config.json" "$ext" "$driver" "$mode" "$bin" "$repo" <<'PY'
import json, sys
_, path, ext, driver, mode, bin_, repo = sys.argv
json.dump({"extDir": ext, "driver": driver, "driverLoadsIslet": mode == "real", "isletBin": bin_, "repo": repo},
          open(path, "w"))
PY

exts=(-e 'islet-probe@local')
[ -n "${ISLET_TEST_WITH_USER_EXTS:-}" ] && exts=()
"$tool" -p "$here/probe" "${exts[@]}" -s 1920x1080 -t "$secs" "$out" >/dev/null

if [ -d "$shots" ]; then
  ls -1 "$shots" | while IFS= read -r f; do
    case "$f" in "Screenshot From "*.png) /usr/bin/grep -qxF -- "$f" "$before" || rm -f -- "$shots/$f" ;; esac
  done
  [ "$had_shots" = 0 ] && rmdir "$shots" 2>/dev/null || true
fi

echo "== Kết quả: $out"
cat "$out/checks.txt" 2>/dev/null || echo "(không có checks.txt: xem $out/probe-error.txt, $out/driver.out)"
echo "== Lỗi JS / cảnh báo của Islet trong shell.log:"
/usr/bin/grep -nE 'JS ERROR|JS WARNING|islet|Islet' "$out/shell.log" | /usr/bin/grep -v 'islet-probe' | head -40 || echo "(không có)"
# Đạt khi kịch bản chạy hết (có dòng TỔNG) và không mục nào FAIL.
/usr/bin/grep -q '^TỔNG' "$out/checks.txt" 2>/dev/null && ! /usr/bin/grep -q '^FAIL' "$out/checks.txt"
