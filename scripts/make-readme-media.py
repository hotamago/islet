#!/usr/bin/env python3
"""Dựng ảnh và GIF cho README từ thư mục demo của `tests/extension/run-headless.sh --demo`.

Dùng: python3 -I scripts/make-readme-media.py [THƯ_MỤC_DEMO]   (mặc định target/extension-demo)

Đọc geometry.json do demo.py ghi, cắt vùng giữa phía trên chứa hòn đảo và thẻ (bỏ thanh trên cùng), bo góc nhẹ, đổ
bóng mềm, rồi xuất vào docs/assets/:

- demo.gif: rộng khoảng 900 px, lặp mãi, dưới 4 MB (ffmpeg palettegen/paletteuse);
- shot-listening.png, shot-done.png, shot-answer.png, shot-confirm.png, shot-light.png: rộng khoảng 1200 px, PNG tối ưu.

Chạy lại được, ghi đè file cũ.
"""

from __future__ import annotations

import glob
import json
import os
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "docs", "assets")
SHOTS = ("listening", "done", "answer", "confirm", "light")
CROP_W = 1200          # bề rộng vùng cắt, đủ chứa thẻ 1080 px và lề hai bên
SHOT_W = 1200          # bề rộng ảnh PNG sau khi thêm lề bóng
GIF_W = 900            # bề rộng GIF
RADIUS = 22            # bo góc (px trên vùng cắt)
PAD = 26               # lề quanh ảnh để chứa bóng
SHADOW_BLUR = 16
SHADOW_OFFSET = 10
SHADOW_ALPHA = 0.5
PILL_MARGIN_X = 110    # ảnh chỉ có viên thuốc: cắt sát, chừa lề hai bên để thấy quầng sáng
PILL_MARGIN_Y = 34


def rounded_mask(size: tuple[int, int], radius: int) -> Image.Image:
    mask = Image.new("L", size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), radius=radius, fill=255)
    return mask


def compose(img: Image.Image, bg: tuple[int, int, int, int] | None = None) -> Image.Image:
    """Bo góc ảnh, đổ bóng mềm; nền trong suốt (PNG) hoặc một màu (GIF)."""
    w, h = img.size
    mask = rounded_mask((w, h), RADIUS)
    tile = img.convert("RGBA")
    tile.putalpha(mask)

    canvas = Image.new("RGBA", (w + 2 * PAD, h + 2 * PAD), bg if bg else (0, 0, 0, 0))
    shadow = Image.new("L", (w, h), 0)
    shadow.paste(mask, (0, 0))
    shadow = shadow.filter(ImageFilter.GaussianBlur(SHADOW_BLUR)).point(lambda a: int(a * SHADOW_ALPHA))
    shadow_tile = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    shadow_tile.putalpha(shadow)
    canvas.alpha_composite(shadow_tile, (PAD, PAD + SHADOW_OFFSET))
    canvas.alpha_composite(tile, (PAD, PAD))
    return canvas


def crop_box(geo: dict, entry: dict) -> tuple[int, int, int, int]:
    """Vùng cắt: giữa màn hình theo chiều ngang, từ dưới thanh trên cùng tới đáy thẻ (hoặc viên thuốc)."""
    mon = geo["monitor"]
    pill = entry["pill"]
    card = entry.get("card")
    top = geo.get("panelBottom", 0) + 6
    if not card:
        # Chỉ có viên thuốc: cắt sát để vào bảng hai cột chữ vẫn đọc được.
        width = pill["w"] + 2 * PILL_MARGIN_X
        x0 = pill["x"] + pill["w"] // 2 - width // 2
        return (x0, top, x0 + width, pill["y"] + pill["h"] + PILL_MARGIN_Y)
    bottom = max(pill["y"] + pill["h"], card["y"] + card["h"]) + 40
    x0 = (mon["w"] - CROP_W) // 2
    return (x0, top, x0 + CROP_W, bottom)


def make_shot(geo: dict, name: str, src: str, dst: str) -> None:
    img = Image.open(src).convert("RGB").crop(crop_box(geo, geo["snaps"][name]))
    out = compose(img)
    if out.width > SHOT_W:
        out = out.resize((SHOT_W, round(out.height * SHOT_W / out.width)), Image.LANCZOS)
    out.save(dst, optimize=True)


def make_gif(geo: dict, demo: str, dst: str) -> None:
    frames = sorted(glob.glob(os.path.join(demo, "frames", "gif-*.png")))
    if not frames:
        raise SystemExit(f"không có khung GIF trong {demo}/frames")
    box = crop_box(geo, geo["gif"])
    fps = min(15.0, max(5.0, float(geo.get("fps") or 10.0)))
    # Nền GIF là màu góc trên trái của vùng cắt (nền tối của hình nền), để bóng đổ lên đó.
    bg = Image.open(frames[0]).convert("RGB").crop(box).getpixel((0, 0)) + (255,)

    tmp = tempfile.mkdtemp(prefix="islet-media.")
    try:
        for i, f in enumerate(frames):
            img = Image.open(f).convert("RGB").crop(box)
            out = compose(img, bg=bg)
            out = out.resize((GIF_W, round(out.height * GIF_W / out.width)), Image.LANCZOS)
            out.convert("RGB").save(os.path.join(tmp, f"f-{i:04d}.png"))
        subprocess.run([
            "ffmpeg", "-y", "-loglevel", "error",
            "-start_number", "0", "-framerate", f"{fps:.2f}",
            "-i", os.path.join(tmp, "f-%04d.png"),
            "-filter_complex",
            "[0:v]split[a][b];[a]palettegen=max_colors=256:stats_mode=diff[p];"
            "[b][p]paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle",
            "-loop", "0", dst,
        ], check=True)
    finally:
        shutil.rmtree(tmp)


def main() -> None:
    demo = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "extension-demo")
    geo_path = os.path.join(demo, "geometry.json")
    if not os.path.exists(geo_path):
        raise SystemExit(f"thiếu {geo_path}: chạy tests/extension/run-headless.sh --demo trước")
    with open(geo_path, encoding="utf-8") as f:
        geo = json.load(f)

    os.makedirs(ASSETS, exist_ok=True)
    for name in SHOTS:
        dst = os.path.join(ASSETS, f"shot-{name}.png")
        make_shot(geo, name, os.path.join(demo, f"{name}.png"), dst)
        print(f"{dst}  {os.path.getsize(dst) / 1024:.0f} KB")
    dst = os.path.join(ASSETS, "demo.gif")
    make_gif(geo, demo, dst)
    print(f"{dst}  {os.path.getsize(dst) / 1024 / 1024:.2f} MB  ({geo.get('fps')} khung/giây)")


if __name__ == "__main__":
    main()
