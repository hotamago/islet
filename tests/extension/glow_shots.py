"""Kịch bản chụp viền sáng của viên thuốc, chạy trong shell headless.

Chạy bởi tests/extension/probe khi gọi
`ISLET_TEST_DRIVER=$PWD/tests/extension/glow_shots.py tests/extension/run-headless.sh target/extension-glow`.
Dùng daemon giả, nền tối như demo.py; chụp viên thuốc ở listening với mức cố định 0, 0,3, 0,7, 1,0; ở thinking
(hai khung cách nhau 0,5 s để thấy vệt chạy), done, error. Ảnh cắt sát quanh viên thuốc và phóng to 2 lần.
Thời gian vẽ một lần vfunc_repaint (Glow ghi ra shell.log) ghi vào checks.txt.
"""

from __future__ import annotations

import os
import re
import sys
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

OUT = sys.argv[1]
HERE = os.path.dirname(os.path.abspath(__file__))
# `python3 -I` không thêm thư mục script vào sys.path: thêm tay để dùng lại Daemon và make_wallpaper.
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True  # không để __pycache__ trong repo
from fake_daemon import PROBE_NAME, SHELL_NAME, Daemon, wait_owner  # noqa: E402
from demo import make_wallpaper  # noqa: E402

from PIL import Image  # noqa: E402


def log(msg: str) -> None:
    with open(os.path.join(OUT, "glow.log"), "a", encoding="utf-8") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {msg}\n")


def hold_level(d: Daemon, level: float, seconds: float):
    """Phát mức cố định liên tục để Animator giữ đúng mức (mức tự giảm nếu không có tín hiệu mới)."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        d.level(level)
        yield 0.04


def crop_pill(name: str, insp: dict) -> str:
    """Cắt sát quanh viên thuốc và phóng to 2 lần; trả đường dẫn ảnh đã cắt."""
    src = os.path.join(OUT, f"full-{name}.png")
    pill = insp["pill"]
    pad = 8
    box = (max(0, pill["x"] - pad), max(0, pill["y"] - pad),
           pill["x"] + pill["w"] + pad, pill["y"] + pill["h"] + pad)
    img = Image.open(src).convert("RGB")
    crop = img.crop(box)
    crop = crop.resize((crop.width * 2, crop.height * 2), Image.LANCZOS)
    dst = os.path.join(OUT, f"{name}.png")
    crop.save(dst)
    return dst


def repaint_ms() -> float | None:
    """Đọc thời gian vẽ Glow ghi ra shell.log (một lần sau 60 lần vẽ)."""
    path = os.path.join(OUT, "shell.log")
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                m = re.search(r"Islet: glow repaint ([\d.]+) ms", line)
                if m:
                    return float(m.group(1))
    except FileNotFoundError:
        pass
    return None


def scenario(d: Daemon):
    yield from wait_owner(d, SHELL_NAME)
    yield from wait_owner(d, PROBE_NAME)
    d.check("extension giữ tên Shell", d.has_owner(SHELL_NAME))
    d.setting("theme", GLib.Variant("s", "dark"))

    wallpaper = os.path.join(OUT, "wallpaper.png")
    make_wallpaper(wallpaper)
    d.probe("SetWallpaper", GLib.Variant("(s)", (Gio.File.new_for_path(wallpaper).get_uri(),)))
    yield 1.0

    # ---------- listening: mức cố định 0, 0,3, 0,7, 1,0 ----------
    d.set_state("listening")
    yield 0.7
    for level in (0.0, 0.3, 0.7, 1.0):
        yield from hold_level(d, level, 0.5)
        insp = d.inspect()
        d.check(f"viên thuốc hiện ở listening mức {level:.1f}", insp["pill"]["visible"], insp["pill"])
        d.snap(f"full-listening-{level:.1f}")
        crop_pill(f"listening-{level:.1f}", insp)
        yield 0.1

    # ---------- thinking: hai khung cách nhau 0,5 s để thấy vệt chạy ----------
    d.set_state("thinking", layer=2, message="Gửi Claude…", transcript="thử viền sáng")
    yield 0.7
    insp = d.inspect()
    d.check("viên thuốc hiện ở thinking", insp["pill"]["visible"], insp["pill"])
    d.snap("full-thinking-1")
    crop_pill("thinking-1", insp)
    yield 0.5
    insp = d.inspect()
    d.snap("full-thinking-2")
    crop_pill("thinking-2", insp)

    # ---------- done ----------
    d.set_state("done", layer=1, message="Đã xong")
    yield 0.7
    insp = d.inspect()
    d.check("viên thuốc hiện ở done", insp["pill"]["visible"], insp["pill"])
    d.snap("full-done")
    crop_pill("done", insp)

    # ---------- error ----------
    d.set_state("error", message="Không nghe rõ, nói lại nhé", transcript="ờ ờ")
    yield 0.7
    insp = d.inspect()
    d.check("viên thuốc hiện ở error", insp["pill"]["visible"], insp["pill"])
    d.snap("full-error")
    crop_pill("error", insp)

    # ---------- thời gian vẽ ----------
    ms = None
    for _ in range(10):
        ms = repaint_ms()
        if ms is not None:
            break
        yield 0.2
    d.check("đo được thời gian vẽ viền sáng", ms is not None, ms)
    if ms is not None:
        with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
            f.write(f"THỜI GIAN VẼ: {ms:.2f} ms\n")
        # Viền vẽ 30 khung mỗi giây. Đo được khoảng 3,7 ms lúc máy rảnh; 6 ms chừa chỗ cho máy đang bận.
        d.check("thời gian vẽ dưới 6 ms", ms < 6.0, ms)

    # ---------- kiểm ảnh ----------
    for name in ("listening-0.0", "listening-0.3", "listening-0.7", "listening-1.0",
                 "thinking-1", "thinking-2", "done", "error"):
        p = os.path.join(OUT, f"{name}.png")
        d.check(f"có ảnh {name}.png", os.path.exists(p) and os.path.getsize(p) > 0)

    d.set_state("idle")
    yield 0.5
    failed = [c for c in d.checks if not c[0]]
    log(f"XONG: {len(d.checks) - len(failed)}/{len(d.checks)} đạt")
    with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
        f.write(f"TỔNG: {len(d.checks) - len(failed)}/{len(d.checks)} đạt\n")


def main() -> None:
    d = Daemon()
    loop = GLib.MainLoop()
    gen = scenario(d)

    def step() -> bool:
        try:
            delay = next(gen)
        except StopIteration:
            loop.quit()
            return False
        except Exception as e:  # ghi lỗi kịch bản rồi dừng
            import traceback
            log("LỖI KỊCH BẢN: " + "".join(traceback.format_exception(e)))
            with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
                f.write(f"FAIL  kịch bản dừng vì lỗi: {e}\n")
            loop.quit()
            return False
        GLib.timeout_add(int(delay * 1000), step)
        return False

    GLib.idle_add(step)
    loop.run()


if __name__ == "__main__":
    main()
