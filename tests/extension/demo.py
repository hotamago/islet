"""Kịch bản demo cho ảnh và GIF của README, chạy trong shell headless.

Chạy bởi tests/extension/probe khi gọi `run-headless.sh --demo`, không chạy tay. Dùng lại lớp `Daemon` của
fake_daemon.py (không chép lại), đặt hình nền gradient trong phiên ẩn qua probe, rồi đi qua các trạng thái của hòn đảo
với nội dung tiếng Việt chung chung:

- lớp 1: nghe "chụp màn hình", thực hiện, xong;
- lớp 2: hỏi tin tức công nghệ, chờ Claude, trả lời có đậm và gạch đầu dòng, đọc thành tiếng;
- hỏi lại: "tắt máy";
- một thẻ trả lời ở chủ đề sáng.

Ảnh tĩnh ghi vào OUT/<tên>.png; chuỗi khung cho GIF ghi vào OUT/frames/gif-NNNN.png. Hình học của hòn đảo và thẻ ghi
vào OUT/geometry.json để scripts/make-readme-media.py cắt ảnh. Kết quả kiểm vào OUT/checks.txt.
"""

from __future__ import annotations

import json
import math
import os
import sys
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

OUT = sys.argv[1]
HERE = os.path.dirname(os.path.abspath(__file__))
# `python3 -I` không thêm thư mục script vào sys.path: thêm tay để dùng lại lớp Daemon của fake_daemon.py.
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True  # không để __pycache__ trong repo
from fake_daemon import PROBE_NAME, SHELL_NAME, Daemon, wait_owner  # noqa: E402

FIRST = "Hôm nay có "
ANSWER = (
    FIRST + "**ba tin đáng chú ý**:\n\n"
    "- Một mô hình ngôn ngữ mới vừa được công bố\n"
    "- Chip cho thiết bị nhỏ chạy nhanh hơn thế hệ trước\n"
    "- Chuẩn kết nối không dây mới bắt đầu được dùng\n\n"
    "Bạn muốn nghe kỹ tin nào?"
)


def log(msg: str) -> None:
    with open(os.path.join(OUT, "demo.log"), "a", encoding="utf-8") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {msg}\n")


def make_wallpaper(path: str) -> None:
    """Nền 1920x1080: gradient xanh đêm sang tím, hai quầng sáng mềm hợp màu hòn đảo."""
    from PIL import Image, ImageChops, ImageDraw, ImageFilter

    w, h = 1920, 1080
    c0, c1 = (0x05, 0x0A, 0x26), (0x2A, 0x1A, 0xA8)
    small = Image.new("RGB", (64, 36))
    px = small.load()
    for y in range(36):
        for x in range(64):
            t = x / 63 * 0.55 + y / 35 * 0.45
            px[x, y] = tuple(round(a + (b - a) * t) for a, b in zip(c0, c1))
    img = small.resize((w, h), Image.BICUBIC)

    glow = Image.new("RGB", (w, h), (0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((int(w * 0.08), int(h * 0.02), int(w * 0.58), int(h * 0.78)), fill=(0x8A, 0x5C, 0xFF))
    gd.ellipse((int(w * 0.52), int(h * 0.30), int(w * 1.08), int(h * 1.08)), fill=(0x3F, 0xD8, 0xFF))
    glow = glow.filter(ImageFilter.GaussianBlur(190)).point(lambda v: int(v * 0.24))
    img = ImageChops.add(img, glow)

    vignette = Image.new("L", (w, h), 0)
    ImageDraw.Draw(vignette).ellipse((-int(w * 0.25), -int(h * 0.25), int(w * 1.25), int(h * 1.25)), fill=255)
    vignette = vignette.filter(ImageFilter.GaussianBlur(220))
    dark = Image.new("RGB", (w, h), (0, 0, 0))
    img = Image.composite(img, Image.blend(img, dark, 0.45), vignette)
    img.save(path, optimize=True)


def level_at(t: float) -> float:
    """Mức âm giả kiểu giọng nói, như fake_daemon.levels nhưng tính theo thời gian thực."""
    return max(0.0, 0.55 + 0.45 * math.sin(t * 7.0) * math.sin(t * 2.3))


class Capture:
    """Chụp khung GIF liên tiếp; Snap là lời gọi đồng bộ nên nhịp khung là thời gian Snap thật."""

    def __init__(self, d: Daemon) -> None:
        self.d = d
        self.n = 0
        self.stamps: list[float] = []

    def frame(self) -> None:
        self.stamps.append(time.monotonic())
        self.d.snap(f"frames/gif-{self.n:04d}")
        self.n += 1

    @property
    def fps(self) -> float:
        if len(self.stamps) < 2:
            return 0.0
        return (len(self.stamps) - 1) / (self.stamps[-1] - self.stamps[0])


def frames(cap: Capture, seconds: float, tick=None, fps: float = 11.0):
    """Chụp khung trong `seconds` giây, nhịp tối đa `fps`; `tick` chạy trước mỗi khung (phát mức âm)."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if tick:
            tick()
        t = time.monotonic()
        cap.frame()
        yield max(0.0, 1.0 / fps - (time.monotonic() - t))


def record_geo(d: Daemon, geo: dict, name: str) -> None:
    insp = d.inspect()
    geo["monitor"] = insp["monitor"]
    geo["panelBottom"] = insp["panelBottom"]
    card = insp["card"]
    geo["snaps"][name] = {
        "pill": insp["pill"],
        "card": card if card and card.get("visible") else None,
    }


def record_gif(d: Daemon, geo: dict) -> None:
    """Gộp vùng lớn nhất của hòn đảo và thẻ trong lúc quay GIF (khung phải cùng cỡ)."""
    insp = d.inspect()
    geo["monitor"] = insp["monitor"]
    geo["panelBottom"] = insp["panelBottom"]
    for key in ("pill", "card"):
        rect = insp[key]
        if not rect or not rect.get("visible"):
            continue
        cur = geo["gif"].get(key)
        if cur is None:
            geo["gif"][key] = dict(rect)
            continue
        x0, y0 = min(cur["x"], rect["x"]), min(cur["y"], rect["y"])
        x1 = max(cur["x"] + cur["w"], rect["x"] + rect["w"])
        y1 = max(cur["y"] + cur["h"], rect["y"] + rect["h"])
        geo["gif"][key] = {"visible": True, "x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0, "opacity": 255}


def scenario(d: Daemon):
    yield from wait_owner(d, SHELL_NAME)
    yield from wait_owner(d, PROBE_NAME)
    d.check("extension giữ tên Shell", d.has_owner(SHELL_NAME))

    os.makedirs(os.path.join(OUT, "frames"), exist_ok=True)
    wallpaper = os.path.join(OUT, "wallpaper.png")
    make_wallpaper(wallpaper)
    d.probe("SetWallpaper", GLib.Variant("(s)", (Gio.File.new_for_path(wallpaper).get_uri(),)))
    d.setting("theme", GLib.Variant("s", "dark"))
    yield 1.0

    geo = {"monitor": None, "panelBottom": 0, "snaps": {}, "gif": {"pill": None, "card": None}, "fps": 0.0}
    cap = Capture(d)

    # ---------- lớp 1, đồng thời quay GIF ----------
    d.set_state("listening")
    t0 = time.monotonic()
    yield from frames(cap, 0.8, lambda: d.level(level_at(time.monotonic() - t0)))
    d.transcript("chụp", False)
    yield from frames(cap, 0.25, lambda: d.level(level_at(time.monotonic() - t0)))
    d.transcript("chụp màn hình", False)
    yield from frames(cap, 0.35, lambda: d.level(level_at(time.monotonic() - t0)))
    d.transcript("chụp màn hình", True)
    yield from frames(cap, 0.3, lambda: d.level(level_at(time.monotonic() - t0)))
    d.snap("listening")
    record_geo(d, geo, "listening")
    record_gif(d, geo)

    d.set_state("executing", layer=1, intent="Screenshot", message="Đang chụp màn hình",
                transcript="chụp màn hình", icon="camera-photo-symbolic")
    yield from frames(cap, 0.6)
    record_gif(d, geo)
    d.set_state("done", layer=1, message="Đã chụp màn hình")
    yield from frames(cap, 0.5)
    d.snap("done")
    record_geo(d, geo, "done")
    record_gif(d, geo)
    yield from frames(cap, 0.4)
    d.set_state("idle")
    yield from frames(cap, 0.5)

    # ---------- đầu lớp 2, vẫn quay GIF ----------
    q = "tóm tắt giúp tôi tin tức công nghệ hôm nay"
    d.set_state("listening")
    t0 = time.monotonic()
    yield from frames(cap, 0.6, lambda: d.level(level_at(time.monotonic() - t0)))
    d.transcript(q, True)
    yield from frames(cap, 0.3, lambda: d.level(level_at(time.monotonic() - t0)))
    d.set_state("thinking", layer=2, message="Gửi Claude…", transcript=q)
    yield from frames(cap, 0.7)
    record_gif(d, geo)
    d.set_state("thinking", layer=2)
    yield from frames(cap, 0.6)
    record_gif(d, geo)
    geo["fps"] = round(cap.fps, 2)
    log(f"GIF: {cap.n} khung, {cap.fps:.1f} khung/giây")

    # ---------- phần còn lại của lớp 2 ----------
    d.set_state("answering", layer=2)
    for i in range(0, len(ANSWER), 6):
        d.reply(ANSWER[i:i + 6])
        yield 0.03
    yield 0.5
    d.snap("answer")
    record_geo(d, geo, "answer")
    d.set_state("done", layer=2)
    yield 0.3
    d.speaking(True)
    for v in (0.2, 0.7, 0.4, 0.8, 0.3, 0.6):
        d.level(v)
        yield 0.06
    d.speaking(False)
    yield 0.3
    d.set_state("idle")
    yield 0.7

    # ---------- hỏi lại lớp 1 ----------
    d.set_state("confirm", layer=1, request_id="demo-1", message="Tắt máy nhé?",
                intent="PowerOff", transcript="tắt máy", detail="tắt máy")
    yield 0.7
    d.snap("confirm")
    record_geo(d, geo, "confirm")
    d.set_state("idle")
    yield 0.6

    # ---------- chủ đề sáng ----------
    d.setting("theme", GLib.Variant("s", "light"))
    d.set_state("answering", layer=2, transcript="thử chủ đề sáng")
    d.reply("Đây là thẻ trả lời ở **chủ đề sáng**. Viên thuốc giữ màu tối như một hòn đảo.")
    yield 0.9
    d.snap("light")
    record_geo(d, geo, "light")
    d.set_state("idle")
    yield 0.6
    d.setting("theme", GLib.Variant("s", "dark"))

    # ---------- kiểm và ghi kết quả ----------
    for name in ("listening", "done", "answer", "confirm", "light"):
        p = os.path.join(OUT, f"{name}.png")
        d.check(f"có ảnh {name}.png", os.path.exists(p) and os.path.getsize(p) > 0)
    d.check("có khung GIF", cap.n >= 20, cap.n)
    with open(os.path.join(OUT, "geometry.json"), "w", encoding="utf-8") as f:
        json.dump(geo, f, ensure_ascii=False, indent=1)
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
