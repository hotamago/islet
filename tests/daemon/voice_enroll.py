"""Ghi mẫu giọng qua daemon thật, từ D-Bus tới file trên đĩa, không cần GNOME Shell hay micro.

    cargo build --release -p islet
    dbus-run-session -- python3 tests/daemon/voice_enroll.py [đường dẫn islet]

Daemon chạy với `--wav`: file ghép từ 4 s im lặng, bốn lần "hey neko" tổng hợp (tests/fixtures/voice_enroll_amy_*.wav)
cách nhau 1,2 s, rồi một lần "hey neko, chụp màn hình". Script gọi `StartVoiceEnroll` trong lúc còn im lặng, chờ
`VoiceEnrollDone`, kiểm `GetWake`, quyền file mẫu, rồi kiểm lần gọi sau đó đánh thức được bằng mẫu vừa ghi, cuối cùng
xoá mẫu. Thư mục cấu hình và dữ liệu là thư mục tạm; PATH của daemon trống nên không chạy được lệnh nào trên máy.
Thiếu model (`/data/ai/islet/models` hoặc `ISLET_MODELS`) thì in lý do và bỏ qua.
"""

from __future__ import annotations

import os
import stat
import subprocess
import sys
import tempfile
import time
import wave

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
FIX = os.path.join(REPO, "tests", "fixtures")
ISLET = sys.argv[1] if len(sys.argv) > 1 else os.path.join(REPO, "target", "release", "islet")
MODELS = os.environ.get("ISLET_MODELS", "/data/ai/islet/models")
NAME, PATH = "io.github.hotamago.Islet", "/io/github/hotamago/Islet"
IFACE, SETTINGS = "io.github.hotamago.Islet1", "io.github.hotamago.Islet1.Settings"
RATE = 16_000

failures: list[str] = []


def check(name: str, ok: object, info: object = "") -> None:
    print(("ok   " if ok else "LỖI ") + name + ("" if ok else f"  ({info})"))
    if not ok:
        failures.append(name)


def read_pcm(path: str) -> bytes:
    with wave.open(path, "rb") as w:
        assert w.getframerate() == RATE and w.getnchannels() == 1 and w.getsampwidth() == 2, path
        return w.readframes(w.getnframes())


def silence(sec: float) -> bytes:
    return b"\0\0" * int(RATE * sec)


def build_wav(out: str) -> None:
    parts = [silence(4.0)]
    for i in range(1, 5):
        parts += [read_pcm(os.path.join(FIX, f"voice_enroll_amy_{i}.wav")), silence(1.2)]
    parts += [silence(1.0), read_pcm(os.path.join(FIX, "combo_amy_chup_man_hinh_vais.wav")), silence(3.0)]
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(parts))


def main() -> int:
    for m in ("vad-silero", "asr-vi-int8-2025-04-20", "kws-gigaspeech-3.3M"):
        if not os.path.isfile(os.path.join(MODELS, m, ".ok")):
            print(f"bỏ qua: thiếu model {m}")
            return 0
    if not os.access(ISLET, os.X_OK):
        print(f"thiếu {ISLET}: chạy cargo build --release -p islet")
        return 1
    tmp = tempfile.mkdtemp(prefix="islet-voice-enroll.")
    wav, cfg = os.path.join(tmp, "input.wav"), os.path.join(tmp, "islet.toml")
    build_wav(wav)
    with open(cfg, "w", encoding="utf-8") as f:
        f.write(f'[audio]\nmodels_dir = "{MODELS}"\n')
    empty_bin = os.path.join(tmp, "bin")
    os.mkdir(empty_bin)
    data_home = os.path.join(tmp, "data")
    env = {
        "HOME": tmp,
        "PATH": empty_bin,
        "XDG_CONFIG_HOME": os.path.join(tmp, "config"),
        "XDG_DATA_HOME": data_home,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
        "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
        "RUST_LOG": "islet=debug,islet_audio=debug",
    }
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    signals: list[tuple[float, str, tuple]] = []

    def on_signal(_c, _s, _p, _i, name, params, *_a) -> None:
        signals.append((time.monotonic(), name, params.unpack()))

    bus.signal_subscribe(None, None, None, PATH, None, Gio.DBusSignalFlags.NONE, on_signal)
    log = open(os.path.join(tmp, "daemon.log"), "w", encoding="utf-8")
    daemon = subprocess.Popen([ISLET, "--config", cfg, "run", "--wav", wav, "--no-claude", "--no-speech"],
                              env=env, stdout=log, stderr=subprocess.STDOUT)
    ctx = GLib.MainContext.default()

    def pump(sec: float, until=None) -> bool:
        end = time.monotonic() + sec
        while time.monotonic() < end:
            while ctx.pending():
                ctx.iteration(False)
            if until and until():
                return True
            time.sleep(0.02)
        return bool(until and until())

    def call(method: str, args=None, ret=None, iface=SETTINGS):
        return bus.call_sync(NAME, PATH, iface, method, args, GLib.VariantType(ret) if ret else None,
                             Gio.DBusCallFlags.NONE, 10_000, None).unpack()

    def owned() -> bool:
        r = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner",
                          GLib.Variant("(s)", (NAME,)), GLib.VariantType("(b)"), Gio.DBusCallFlags.NONE, 1000, None)
        return r.unpack()[0]

    try:
        check("daemon giữ tên trên bus", pump(3.5, owned))
        wake = call("GetWake", None, "(a{sv})")[0]
        check("GetWake ban đầu: chưa có mẫu giọng",
              wake.get("voice_samples") == 0 and wake.get("voice_enabled") is True and wake.get("voice_active") is False,
              wake)
        try:
            call("SetWake", GLib.Variant("(a{sv})", ({"voice_enabled": GLib.Variant("b", True)},)), "(a{sv})")
            check("bật mẫu giọng khi chưa ghi trả InvalidArgs", False)
        except GLib.Error as e:
            check("bật mẫu giọng khi chưa ghi trả InvalidArgs", "InvalidArgs" in e.message, e.message)
        needed = call("StartVoiceEnroll", GLib.Variant("(a{sv})", ({},)), "(u)")[0]
        check("StartVoiceEnroll trả 4 lần", needed == 4, needed)
        done = lambda: any(n in ("VoiceEnrollDone", "VoiceEnrollStopped") for _, n, _ in signals)  # noqa: E731
        pump(25, done)
        steps = [a for _, n, a in signals if n == "VoiceEnrollStep"]
        check("nhận đủ 4 lần nói", [s[1] for s in steps if s[0]] == [1, 2, 3, 4], steps)
        fin = [(n, a) for _, n, a in signals if n in ("VoiceEnrollDone", "VoiceEnrollStopped")]
        check("VoiceEnrollDone(4, độ đều > 0,8)", fin and fin[0][0] == "VoiceEnrollDone" and fin[0][1][0] == 4
              and fin[0][1][1] > 0.8, fin)
        check("có mức micro trong lúc ghi", any(n == "WakeTestLevel" for _, n, _ in signals))
        wake = call("GetWake", None, "(a{sv})")[0]
        check("GetWake sau khi ghi: đang dùng 4 mẫu", wake.get("voice_samples") == 4 and wake.get("voice_active"), wake)
        vdir = os.path.join(data_home, "islet", "voice")
        files = sorted(os.listdir(vdir)) if os.path.isdir(vdir) else []
        check("4 file mẫu trên đĩa", files == [f"sample-{i}.wav" for i in range(1, 5)], files)
        modes = [stat.S_IMODE(os.stat(os.path.join(vdir, f)).st_mode) for f in files]
        check("quyền thư mục 0700, file 0600",
              files and stat.S_IMODE(os.stat(vdir).st_mode) == 0o700 and set(modes) == {0o600}, (modes,))
        # Lần gọi sau đó đánh thức bằng mẫu vừa ghi.
        t_done = next((t for t, n, _ in signals if n == "VoiceEnrollDone"), time.monotonic())
        listening = lambda: any(  # noqa: E731
            n == "StateChanged" and a[0] == "listening" and t > t_done for t, n, a in signals)
        check("gọi bằng giọng đã ghi thì đánh thức", pump(12, listening))
        wake = call("SetWake", GLib.Variant("(a{sv})", ({"voice_delete": GLib.Variant("b", True)},)), "(a{sv})")[0]
        check("xoá mẫu: về KWS, hết file", wake.get("voice_samples") == 0 and not wake.get("voice_active")
              and not os.path.exists(vdir), wake)
    finally:
        daemon.terminate()
        try:
            daemon.wait(5)
        except subprocess.TimeoutExpired:
            daemon.kill()
        log.close()
    if failures:
        print(f"{len(failures)} lỗi; log daemon: {os.path.join(tmp, 'daemon.log')}")
        return 1
    subprocess.run(["rm", "-rf", "--", tmp], check=False)
    print("tất cả qua")
    return 0


if __name__ == "__main__":
    sys.exit(main())
