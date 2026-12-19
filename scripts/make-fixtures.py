#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["sherpa-onnx==1.13.8", "numpy", "scipy"]
# ///
"""Sinh file wav kiểm thử bằng TTS cục bộ (giọng Piper qua sherpa-onnx). Chỉ dùng lúc phát triển.

sherpa-onnx 2.x bỏ espeak-ng khỏi TTS, nên script dùng bản Python 1.13.8 còn espeak-ng. Cần giọng trong bộ `--dev`
của scripts/fetch-models.sh.

    scripts/make-fixtures.py                 tests/fixtures: câu lệnh, từ đánh thức, câu dễ nhầm, câu ghép
    scripts/make-fixtures.py --long DIR      DIR: vài phút lời nói dài không có từ đánh thức, để đo báo nhầm
    scripts/make-fixtures.py --voice-only    chỉ sinh lại các lần ghi mẫu giọng (voice_enroll_*), giữ file khác

Giọng tiếng Việt chỉ dùng vais1000: hai giọng 25hours và vivos bỏ mất dấu thanh với espeak-ng của bản này
("Skip unknown phonemes"), nên đọc sai. Biến thể tốc độ và độ ngẫu nhiên giọng thay cho nhiều người nói.
File ra là wav 16 kHz mono 16 bit, có 0,3 s im lặng ở hai đầu. manifest.tsv ghi nội dung từng file.
"""

import math
import os
import sys
import wave
from pathlib import Path

import numpy as np
import sherpa_onnx
from scipy.signal import resample_poly

RATE = 16_000
MODELS = Path(os.environ.get("ISLET_MODELS", "/data/ai/islet/models"))
ROOT = Path(__file__).resolve().parent.parent

# (khoá, thư mục, sid, tốc độ, noise_scale)
VI_VOICES = [("vais", "tts-vi-vais1000", 0, 1.0, 0.667),
             ("vaisslow", "tts-vi-vais1000", 0, 0.85, 0.5),
             ("vaisfast", "tts-vi-vais1000", 0, 1.15, 0.9)]
EN_VOICES = [("amy", "tts-en-amy", 0, 1.0, 0.667), ("ryan", "tts-en-ryan", 0, 1.0, 0.667)]

VI_SENTENCES = [
    ("chup_man_hinh", "chụp màn hình"),
    ("tat_am_thanh", "tắt âm thanh"),
    ("bat_am_thanh", "bật âm thanh"),
    ("huy", "hủy"),
    ("huy_bo", "hủy bỏ"),
    ("dung_lai", "dừng lại"),
    ("thoi_dung_lai", "thôi dừng lại"),
    ("chuyen_cua_so", "chuyển cửa sổ"),
    ("dong_cua_so", "đóng cửa sổ"),
    ("mo_trinh_duyet", "mở trình duyệt"),
    ("tang_am_luong", "tăng âm lượng"),
    ("giam_am_luong", "giảm âm lượng"),
    ("khoa_man_hinh", "khóa màn hình"),
    ("dong_y", "đồng ý"),
    ("hoi_thoi_tiet", "hôm nay thời tiết ở hà nội thế nào"),
]
EN_SENTENCES = [
    ("wake_hey_neko", "hey neko"),
    ("wake_okay_neko", "okay neko"),
    ("wake_hi_neko", "hi neko"),
    ("neg_hey_robot", "hey robot"),
    ("neg_hello_world", "hello world"),
    ("neg_box_shop", "the box shop is open"),
    ("neg_hey_bob", "hey bob"),
]

# Các lần "ghi mẫu giọng" cho bộ dò theo mẫu giọng: cùng giọng amy nói "hey neko", đổi tốc độ và độ ngẫu nhiên như
# một người nói nhiều lần. (tốc độ, noise_scale)
ENROLL_VARIANTS = [(0.92, 0.5), (0.97, 0.8), (1.04, 0.6), (1.09, 0.9)]

# Đoạn dài để đo báo nhầm (--long): đọc liền nhiều câu, không có từ đánh thức.
LONG_VI = """Hôm nay trời Hà Nội nhiều mây, chiều có mưa rào và dông vài nơi. Nhiệt độ cao nhất khoảng hai mươi tám độ.
Bạn nhớ mang theo áo mưa khi ra ngoài. Tối nay đội tuyển bóng đá Việt Nam sẽ thi đấu trận giao hữu.
Cửa hàng đầu ngõ mới nhập thêm hoa quả tươi, giá cả phải chăng. Mẹ dặn mua thêm hai cân gạo và một chai nước mắm.
Cuộc họp chuyển sang chín giờ sáng thứ hai, mọi người chuẩn bị báo cáo tiến độ dự án.
Máy tính để bàn chạy khá nhanh sau khi nâng cấp ổ cứng, nhưng quạt hơi ồn khi chơi game.
Anh ấy kể chuyện hồi nhỏ hay ra bờ sông thả diều, chiều nào cũng về muộn và bị mẹ mắng.""".split("\n")
LONG_EN = """The weather in the city is cloudy today with a chance of rain in the afternoon.
Please remember to bring an umbrella. The team will meet at nine to review the project status.
My computer runs much faster after the upgrade, although the fan is a little noisy while gaming.
He told a story about flying kites by the river when he was a child, coming home late every evening.
Hey everyone, the box of robots arrived at the shop, and Bob will set them up tomorrow.""".split("\n")


_tts_cache: dict[tuple[str, float], sherpa_onnx.OfflineTts] = {}


def voice(dirname: str, noise: float) -> sherpa_onnx.OfflineTts:
    # noise_scale nằm trong cấu hình model, nên mỗi mức tạo một đối tượng riêng.
    key = (dirname, noise)
    if key not in _tts_cache:
        base = MODELS / dirname
        onnx = next(base.glob("*.onnx"))
        cfg = sherpa_onnx.OfflineTtsConfig(
            model=sherpa_onnx.OfflineTtsModelConfig(
                vits=sherpa_onnx.OfflineTtsVitsModelConfig(
                    model=str(onnx), tokens=str(base / "tokens.txt"),
                    data_dir=str(base / "espeak-ng-data"), noise_scale=noise),
                num_threads=4),
            max_num_sentences=1)
        _tts_cache[key] = sherpa_onnx.OfflineTts(cfg)
    return _tts_cache[key]


def speak(v: tuple, text: str) -> np.ndarray:
    _key, d, sid, speed, noise = v
    audio = voice(d, noise).generate(text, sid=sid, speed=speed)
    s = np.asarray(audio.samples, dtype=np.float32)
    if audio.sample_rate != RATE:
        g = math.gcd(RATE, audio.sample_rate)
        s = resample_poly(s, RATE // g, audio.sample_rate // g).astype(np.float32)
    peak = float(np.abs(s).max()) if s.size else 0.0
    return s * (0.707 / peak) if peak > 0 else s


def silence(ms: int) -> np.ndarray:
    return np.zeros(RATE * ms // 1000, dtype=np.float32)


def write(out: Path, name: str, parts: list[np.ndarray]) -> None:
    x = np.concatenate([silence(300), *parts, silence(300)])
    pcm = (np.clip(x, -1, 1) * 32767).astype("<i2")
    with wave.open(str(out / f"{name}.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())


def fixtures(out: Path) -> list[str]:
    rows = ["# file\tkind\tvoice\ttext"]
    wakes, cmds = [], []
    for v in EN_VOICES:
        for name, text in EN_SENTENCES:
            s = speak(v, text)
            f = f"en_{name}_{v[0]}"
            write(out, f, [s])
            kind = "wake" if name.startswith("wake") else "neg"
            rows.append(f"{f}.wav\t{kind}\t{v[0]}\t{text}")
            if name == "wake_hey_neko":
                wakes.append((v[0], s))
    for v in VI_VOICES:
        for name, text in VI_SENTENCES:
            s = speak(v, text)
            f = f"vi_{name}_{v[0]}"
            write(out, f, [s])
            rows.append(f"{f}.wav\tvi\t{v[0]}\t{text}")
            if v[0] == "vais" and name in ("chup_man_hinh", "tat_am_thanh"):
                cmds.append((f"{name}_{v[0]}", text, s))

    wk, wake_s = wakes[0]
    # Từ đánh thức rồi câu lệnh ngay sau (một hơi).
    for ck, text, s in cmds:
        f = f"combo_{wk}_{ck}"
        write(out, f, [wake_s, silence(250), s])
        rows.append(f"{f}.wav\tcombo\t{wk}+{ck}\t{text}")
    # Nghỉ 1,5 s giữa từ đánh thức và câu lệnh.
    ck, text, s = cmds[-1]
    f = f"combo_pause_{wk}_{ck}"
    write(out, f, [wake_s, silence(1500), s])
    rows.append(f"{f}.wav\tcombo\t{wk}+{ck}\t{text}")
    # Gọi rồi im lặng 6 s: phải ra sự kiện hết giờ không nói.
    f = f"combo_silent_{wk}"
    write(out, f, [wake_s, silence(6000)])
    rows.append(f"{f}.wav\tsilent\t{wk}\t")
    return rows + voice_enroll(out)


def voice_enroll(out: Path) -> list[str]:
    rows = []
    for i, (speed, noise) in enumerate(ENROLL_VARIANTS, 1):
        f = f"voice_enroll_amy_{i}"
        write(out, f, [speak(("amy", "tts-en-amy", 0, speed, noise), "hey neko")])
        rows.append(f"{f}.wav\tenroll\tamy\they neko")
    return rows


def long_negatives(out: Path) -> list[str]:
    rows = ["# file\tkind\tvoice\ttext"]
    for v, lines, lang in [(VI_VOICES[0], LONG_VI, "vi"), (VI_VOICES[1], LONG_VI, "vi"),
                           (EN_VOICES[0], LONG_EN, "en"), (EN_VOICES[1], LONG_EN, "en")]:
        parts = []
        for line in lines:
            parts += [speak(v, line.strip()), silence(400)]
        f = f"long_{lang}_{v[0]}"
        write(out, f, parts)
        rows.append(f"{f}.wav\tneg\t{v[0]}\t(đoạn dài {lang})")
    return rows


def main() -> None:
    if len(sys.argv) == 3 and sys.argv[1] == "--long":
        out, rows = Path(sys.argv[2]), None
        out.mkdir(parents=True, exist_ok=True)
        rows = long_negatives(out)
    elif sys.argv[1:] == ["--voice-only"]:
        out = ROOT / "tests" / "fixtures"
        for old in out.glob("voice_enroll_*.wav"):
            old.unlink()
        keep = [r for r in (out / "manifest.tsv").read_text(encoding="utf-8").splitlines() if "\tenroll\t" not in r]
        rows = keep + voice_enroll(out)
    elif len(sys.argv) == 1:
        out = ROOT / "tests" / "fixtures"
        out.mkdir(parents=True, exist_ok=True)
        for old in out.glob("*.wav"):
            old.unlink()
        rows = fixtures(out)
    else:
        sys.exit(__doc__)
    (out / "manifest.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
    print(f"đã ghi {len(rows) - 1} file vào {out}")


if __name__ == "__main__":
    main()
