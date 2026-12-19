"""Kiểm daemon Islet thật cùng extension trong shell headless, không dùng daemon giả.

Chạy bởi tests/extension/probe khi gọi `run-headless.sh --real`, không chạy tay. Kịch bản:
- tạo một app thử (file .desktop) mà thư viện câu không biết, chạy daemon thật, rồi mới nạp extension;
- gửi câu bằng `islet say`, trả lời bằng `islet respond … deny`, huỷ bằng `islet cancel`, Esc, nút Huỷ;
- ghi mọi StateChanged daemon phát (OUT/states.log) làm bằng chứng, kiểm hòn đảo qua extension thăm dò.

An toàn: daemon chạy với PATH chỉ gồm thư mục lệnh giả. Mọi `exec` trong data/actions.yaml (systemctl, wpctl,
nmcli, gsettings, xdg-open…) chỉ ghi vào OUT/exec-shim.log rồi báo lỗi, không đụng máy thật. Trước khi gửi, mỗi câu
được thử bằng `islet nlu`; câu ra hành động `exec` không có bước hỏi lại thì không gửi. Câu hỏi lại chỉ được từ chối.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

import gi
import yaml

gi.require_version("Gio", "2.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, Gio, GLib  # noqa: E402

OUT = sys.argv[1]
HERE = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(OUT, "config.json"), encoding="utf-8") as _f:
    CFG = json.load(_f)
ISLET = CFG["isletBin"]
REPO = CFG["repo"]

NAME = "io.github.hotamago.Islet"
PATH = "/io/github/hotamago/Islet"
IFACE = "io.github.hotamago.Islet1"
SETTINGS_IFACE = "io.github.hotamago.Islet1.Settings"
SHELL_NAME = "io.github.hotamago.Islet.Shell"
PROBE_NAME = "io.github.hotamago.IsletProbe"
PROBE_PATH = "/io/github/hotamago/IsletProbe"

APP_ID = "islet-test-notebook.desktop"
APP_NAME = "Sổ tay đảo"
APP_SENTENCE = "mở sổ tay đảo"

# Thư mục ảnh của shell ẩn: cấu hình XDG tạm không có user-dirs.dirs nên GNOME lưu vào ~/Screenshots.
SHOT_DIR = os.path.join(os.path.expanduser("~"), "Screenshots")

# Lệnh giả: mọi argv[0] của exec trong actions.yaml, thêm vài lệnh hệ thống phòng khi thư viện đổi.
EXTRA_SHIMS = ["systemctl", "loginctl", "shutdown", "reboot", "poweroff", "gnome-session-quit", "wpctl", "pactl",
               "amixer", "nmcli", "bluetoothctl", "rfkill", "gsettings", "dconf", "xdg-open", "gio", "gdbus",
               "dbus-send", "busctl", "playerctl", "sh", "bash"]


def log(msg: str) -> None:
    with open(os.path.join(OUT, "real-daemon.log"), "a", encoding="utf-8") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {msg}\n")


class Harness:
    def __init__(self) -> None:
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.states: list[tuple[float, str, dict]] = []
        self.checks: list[tuple[bool, str]] = []
        self.daemon: subprocess.Popen | None = None
        self.procs: list[subprocess.Popen] = []
        self.bus.signal_subscribe(None, IFACE, None, PATH, None, Gio.DBusSignalFlags.NONE, self._on_signal)
        self.tmp = tempfile.mkdtemp(prefix="islet-real.", dir=os.environ["XDG_RUNTIME_DIR"])
        self.shim_log = os.path.join(OUT, "exec-shim.log")
        open(self.shim_log, "w").close()
        self.daemon_log_path = os.path.join(OUT, "daemon.log")
        self.config = os.path.join(self.tmp, "islet.toml")
        self.env = self._daemon_env()

    # ---------- môi trường daemon ----------
    def _daemon_env(self) -> dict:
        home = os.path.join(self.tmp, "home")
        shim = os.path.join(self.tmp, "shim")
        for d in (home, shim, os.path.join(self.tmp, "config"), os.path.join(self.tmp, "data"),
                  os.path.join(self.tmp, "cache")):
            os.makedirs(d, exist_ok=True)
        with open(os.path.join(REPO, "data", "actions.yaml"), encoding="utf-8") as f:
            actions = yaml.safe_load(f)
        names = {spec["exec"][0] for spec in actions.values() if isinstance(spec, dict) and spec.get("exec")}
        names.update(EXTRA_SHIMS)
        for n in sorted(names):
            if not re.fullmatch(r"[A-Za-z0-9._-]+", n):
                raise ValueError(f"tên lệnh lạ trong actions.yaml: {n!r}")
            p = os.path.join(shim, n)
            with open(p, "w", encoding="utf-8") as f:
                f.write("#!/bin/sh\n"
                        f"printf '%s\\n' \"$0 $*\" >> '{self.shim_log}'\n"
                        "echo 'bị chặn trong bộ kiểm' >&2\n"
                        "exit 1\n")
            os.chmod(p, 0o755)
        log(f"lệnh giả: {sorted(names)}")
        with open(self.config, "w", encoding="utf-8") as f:
            f.write(f'[nlu]\ndata_dir = "{REPO}/data"\n\n[claude]\nenabled = false\n')
        return {
            "HOME": home,
            "XDG_CONFIG_HOME": os.path.join(self.tmp, "config"),
            "XDG_DATA_HOME": os.path.join(self.tmp, "data"),
            "XDG_CACHE_HOME": os.path.join(self.tmp, "cache"),
            "XDG_RUNTIME_DIR": os.environ["XDG_RUNTIME_DIR"],
            "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
            "PATH": shim,
            "LANG": "C.UTF-8",
            "RUST_LOG": "info",
            "NO_COLOR": "1",
        }

    def start_daemon(self) -> None:
        out = open(self.daemon_log_path, "w", encoding="utf-8")
        self.daemon = subprocess.Popen([ISLET, "--config", self.config, "run", "--no-audio", "--no-claude", "--no-speech"],
                                       env=self.env, stdout=out, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        log(f"daemon pid {self.daemon.pid}")

    def daemon_log(self) -> str:
        with open(self.daemon_log_path, encoding="utf-8", errors="replace") as f:
            return f.read()

    def shim_calls(self) -> str:
        with open(self.shim_log, encoding="utf-8") as f:
            return f.read()

    # ---------- lệnh islet ----------
    def cli(self, *args: str) -> subprocess.CompletedProcess:
        r = subprocess.run([ISLET, "--config", self.config, *args], env=self.env, capture_output=True,
                           text=True, timeout=20)
        log(f"islet {' '.join(args)} -> {r.returncode} {r.stdout.strip()} {r.stderr.strip()}")
        return r

    def nlu(self, text: str) -> str:
        return self.cli("nlu", text).stdout

    def safe(self, text: str, allow_confirm: bool = False) -> bool:
        """Câu chỉ được gửi nếu ra hành động shell/builtin, lớp 2, hoặc exec có hỏi lại (khi cho phép)."""
        out = self.nlu(text)
        line = next((ln for ln in out.splitlines() if ln.startswith("lớp 1:")), "")
        if "Exec" in line and not (allow_confirm and "(hỏi lại:" in line):
            self.check(f"không gửi câu chạy lệnh thật: {text}", False, line)
            return False
        return True

    def say(self, text: str, allow_confirm: bool = False) -> bool:
        if not self.safe(text, allow_confirm):
            return False
        return self.cli("say", text).returncode == 0

    def respond_deny(self, request_id: str) -> bool:
        return self.cli("respond", request_id, "deny").returncode == 0

    # ---------- bus, thăm dò ----------
    def _on_signal(self, _c, _sender, _path, _iface, signal_name, params, *_a) -> None:
        if signal_name == "StateChanged":
            state, data = params.unpack()
            self.states.append((time.monotonic(), state, data))
            with open(os.path.join(OUT, "states.log"), "a", encoding="utf-8") as f:
                f.write(f"{time.strftime('%H:%M:%S')} {state} {json.dumps(data, ensure_ascii=False)}\n")
        elif signal_name in ("Transcript", "ReplyDelta"):
            with open(os.path.join(OUT, "states.log"), "a", encoding="utf-8") as f:
                f.write(f"{time.strftime('%H:%M:%S')}   {signal_name} {params.unpack()}\n")

    def call(self, name, path, iface, method, args=None, ret=None):
        res = self.bus.call_sync(name, path, iface, method, args, GLib.VariantType(ret) if ret else None,
                                 Gio.DBusCallFlags.NONE, 15000, None)
        return res.unpack() if res is not None else None

    def probe(self, method, args=None, ret=None):
        return self.call(PROBE_NAME, PROBE_PATH, PROBE_NAME, method, args, ret)

    def settings(self, method, args=None, ret=None):
        return self.call(NAME, PATH, SETTINGS_IFACE, method, args, ret)

    def inspect(self) -> dict:
        (js,) = self.probe("Inspect", None, "(s)")
        return json.loads(js)

    def windows(self) -> list[dict]:
        (js,) = self.probe("Windows", None, "(s)")
        return json.loads(js)

    def snap(self, name: str) -> None:
        self.probe("Snap", GLib.Variant("(s)", (name,)))

    def key(self, combo: str) -> None:
        self.probe("Key", GLib.Variant("(s)", (combo,)))

    def click(self, target: str) -> bool:
        (found,) = self.probe("Click", GLib.Variant("(s)", (target,)), "(b)")
        return found

    def has_owner(self, name: str) -> bool:
        (has,) = self.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
                           "NameHasOwner", GLib.Variant("(s)", (name,)), "(b)")
        return has

    def daemon_state(self) -> str:
        (v,) = self.call(NAME, PATH, "org.freedesktop.DBus.Properties", "Get",
                         GLib.Variant("(ss)", (IFACE, "State")), "(v)")
        return v

    def check(self, name: str, ok: object, info: object = "") -> bool:
        ok = bool(ok)
        self.checks.append((ok, name))
        line = f"{'PASS' if ok else 'FAIL'}  {name}  {info if not ok else ''}".rstrip()
        log(line)
        with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
            f.write(line + "\n")
        return ok

    def since(self, n: int) -> list[tuple[str, dict]]:
        return [(s, d) for _t, s, d in self.states[n:]]


def wait_for(cond, timeout: float):
    """Chờ tới khi cond() đúng (kiểm mỗi 50 ms). Trả True/False qua `yield from`."""
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if cond():
            return True
        yield 0.05
    return bool(cond())


def turn(h: Harness, text: str, until=("done", "error"), timeout: float = 12, allow_confirm: bool = False):
    """Gửi một câu, chờ daemon tới một trong các trạng thái `until`. Trả danh sách (state, data) của lượt."""
    n = len(h.states)
    if not h.say(text, allow_confirm):
        return []
    yield from wait_for(lambda: any(s in until for s, _ in h.since(n)), timeout)
    got = h.since(n)
    log(f"lượt “{text}”: {[s for s, _ in got]}")
    return got


def last(states, name):
    return next((d for s, d in reversed(states) if s == name), None)


def wait_idle(h: Harness, n: int, timeout: float = 6):
    ok = yield from wait_for(lambda: any(s == "idle" for s, _ in h.since(n)), timeout)
    return ok


def island_in_png(path: str, pill: dict) -> bool:
    pb = GdkPixbuf.Pixbuf.new_from_file(path)
    x, y = pill["x"] + 1, pill["y"] + pill["h"] // 2
    px, rs, nc = pb.get_pixels(), pb.get_rowstride(), pb.get_n_channels()
    r, g, b = px[y * rs + x * nc: y * rs + x * nc + 3]
    log(f"mẫu ảnh chụp tại ({x},{y}) = {(r, g, b)}")
    return b > 150 and b > r + 80


def scenario(h: Harness):
    yield from wait_for(lambda: h.has_owner(PROBE_NAME), 15)

    # ---------- chuẩn bị: app thử mà thư viện câu không biết ----------
    apps_dir = os.path.join(os.environ["XDG_DATA_HOME"], "applications")
    os.makedirs(apps_dir, exist_ok=True)
    with open(os.path.join(apps_dir, APP_ID), "w", encoding="utf-8") as f:
        f.write("[Desktop Entry]\nType=Application\n"
                f"Name={APP_NAME}\n"
                f'Exec=python3 -I "{HERE}/gtk_window.py" "{APP_NAME}"\n')
    ok = yield from wait_for(lambda: h.probe("LookupApp", GLib.Variant("(s)", (APP_ID,)), "(s)")[0] == APP_NAME, 15)
    h.check("shell thấy app thử", ok)
    offline = h.nlu(APP_SENTENCE)
    h.check("thư viện câu chưa biết tên app thử (chỉ biết khi extension gửi)", "LaunchApp" not in offline, offline)

    for title in ("Cửa sổ A", "Cửa sổ B"):
        h.procs.append(subprocess.Popen(["python3", "-I", os.path.join(HERE, "gtk_window.py"), title]))
        yield 1.2

    # ---------- daemon trước, extension sau ----------
    h.start_daemon()
    ok = yield from wait_for(lambda: h.has_owner(NAME), 20)
    h.check("daemon thật lên bus", ok, h.daemon_log()[-800:])
    if not ok:
        return
    h.check("daemon ở idle", h.daemon_state() == "idle")

    # ---------- agent lớp 2 qua D-Bus (daemon chạy --no-claude: chỉ đọc được danh sách và trạng thái) ----------
    agents = h.settings("ListAgents", None, "(a(ssbs))")[0]
    ids = [a[0] for a in agents]
    h.check("ListAgents có claude, omp, agy", {"claude", "omp", "agy"} <= set(ids), agents)
    h.check("ListAgents: mỗi mục có tên hiển thị và chi tiết", all(a[1] and a[3] for a in agents), agents)
    agent = h.settings("GetAgent", None, "(a{sv})")[0]
    h.check("GetAgent đủ khoá",
            {"agent", "label", "model", "effort", "session", "cwd", "ready", "error"} <= set(agent), agent)
    h.check("GetAgent: agent mặc định claude", agent.get("agent") == "claude", agent)

    # ---------- cài đặt từ đánh thức qua D-Bus (daemon chạy --no-audio) ----------
    wake = h.settings("GetWake", None, "(a{sv})")[0]
    h.check("GetWake có keywords, threshold và mặc định",
            wake.get("keywords") and isinstance(wake.get("threshold"), float)
            and wake.get("default_keywords") and isinstance(wake.get("default_threshold"), float)
            and wake.get("custom") is False, wake)
    checks = h.settings("CheckKeywords", GLib.Variant("(as)", (["HEY NEKO", "HÂY"],)), "(a(sbs))")[0]
    h.check("CheckKeywords trả kết quả cho từng cách viết", [c[0] for c in checks] == ["HEY NEKO", "HÂY"], checks)
    h.check("CheckKeywords: HEY NEKO dùng được", checks[0][1] and "▁HE Y" in checks[0][2], checks[0])
    h.check("CheckKeywords: HÂY bị báo chữ model không biết", not checks[1][1] and "không biết" in checks[1][2], checks[1])
    wake = h.settings("SetWake", GLib.Variant("(a{sv})", ({"threshold": GLib.Variant("d", 0.55)},)), "(a{sv})")[0]
    h.check("SetWake lưu ngưỡng mới", abs(wake["threshold"] - 0.55) < 1e-6 and wake["custom"], wake)
    wake = h.settings("GetWake", None, "(a{sv})")[0]
    h.check("GetWake thấy ngưỡng đã lưu", abs(wake["threshold"] - 0.55) < 1e-6 and wake["custom"], wake)
    try:
        h.settings("SetWake", GLib.Variant("(a{sv})", ({"threshold": GLib.Variant("d", 2.0)},)), "(a{sv})")
        h.check("SetWake ngưỡng ngoài khoảng trả InvalidArgs", False)
    except GLib.Error as e:
        h.check("SetWake ngưỡng ngoài khoảng trả InvalidArgs",
                "org.freedesktop.DBus.Error.InvalidArgs" in e.message, e.message)
    wake = h.settings("SetWake", GLib.Variant("(a{sv})", ({"reset": GLib.Variant("b", True)},)), "(a{sv})")[0]
    h.check("SetWake reset về config.toml",
            abs(wake["threshold"] - wake["default_threshold"]) < 1e-6 and not wake["custom"], wake)
    try:
        h.settings("StartWakeTest", GLib.Variant("(a{sv})", ({},)), None)
        h.check("StartWakeTest khi không có âm thanh trả Failed", False)
    except GLib.Error as e:
        h.check("StartWakeTest khi không có âm thanh trả Failed",
                "org.freedesktop.DBus.Error.Failed" in e.message, e.message)
    h.check("GetWake có các khoá mẫu giọng, chưa ghi mẫu",
            wake.get("voice_samples") == 0 and wake.get("voice_enabled") is True and wake.get("voice_active") is False
            and isinstance(wake.get("voice_threshold"), float)
            and isinstance(wake.get("voice_default_threshold"), float), wake)
    try:
        h.settings("StartVoiceEnroll", GLib.Variant("(a{sv})", ({},)), "(u)")
        h.check("StartVoiceEnroll khi không có âm thanh trả Failed", False)
    except GLib.Error as e:
        h.check("StartVoiceEnroll khi không có âm thanh trả Failed",
                "org.freedesktop.DBus.Error.Failed" in e.message, e.message)

    h.probe("LoadIslet")
    ok = yield from wait_for(lambda: h.has_owner(SHELL_NAME), 10)
    h.check("extension lên sau daemon, giữ tên Shell", ok)
    ok = yield from wait_for(lambda: "đã nạp tên app từ extension" in h.daemon_log(), 10)
    line = next((ln for ln in h.daemon_log().splitlines() if "đã nạp tên app từ extension" in ln), "")
    m = re.search(r"count=(\d+)", line)
    h.check("daemon nạp tên app từ extension", ok and m and int(m.group(1)) > 0, line or h.daemon_log()[-800:])
    insp = h.inspect()
    h.check("extension bật không lỗi", insp["extState"] == 1 and not insp["extError"], insp["extError"])

    # ---------- mở app bằng tên lấy từ extension ----------
    st = yield from turn(h, APP_SENTENCE)
    ex, done = last(st, "executing"), last(st, "done")
    h.check("mở app thử: executing LaunchApp", ex and ex.get("intent") == "LaunchApp", st)
    h.check("mở app thử: done", done and done.get("message", "").startswith("Đang mở"), st)
    insp = h.inspect()
    h.check("viên thuốc hiện kết quả của daemon", insp["pillText"] == (done or {}).get("message"), insp["pillText"])
    h.check("icon của executing giữ ở done", insp["statusIcon"] == (ex or {}).get("icon"), (insp["statusIcon"], ex))
    yield 0.6  # để hiệu ứng thả xuống chạy xong rồi mới chụp
    h.snap("r01-launch-done")
    ok = yield from wait_for(lambda: any(w["title"] == APP_NAME for w in h.windows()), 8)
    h.check("cửa sổ của app thử hiện ra", ok, h.windows())
    n = len(h.states) - 1
    ok = yield from wait_idle(h, n)
    h.check("daemon tự về idle sau done", ok, h.since(n))
    yield 0.8
    h.check("hòn đảo thu lại khi daemon về idle", not h.inspect()["pill"]["visible"])

    # ---------- cửa sổ ----------
    ok = yield from wait_for(lambda: h.inspect()["focus"] == APP_NAME, 5)
    h.check("cửa sổ app thử đang được chọn", ok, h.inspect()["focus"])
    st = yield from turn(h, "phóng to cửa sổ")
    yield 0.5
    h.check("phóng to cửa sổ", last(st, "done") and h.inspect()["focusMaximized"], st)
    st = yield from turn(h, "bỏ phóng to cửa sổ")
    yield 0.5
    h.check("bỏ phóng to cửa sổ", last(st, "done") and not h.inspect()["focusMaximized"], st)
    st = yield from turn(h, "đóng cửa sổ")
    ok = yield from wait_for(lambda: not any(w["title"] == APP_NAME for w in h.windows()), 5)
    h.check("đóng cửa sổ", last(st, "done") and ok, (st, h.windows()))
    yield 0.5
    before = h.inspect()["focus"]
    st = yield from turn(h, "chuyển cửa sổ")
    yield 0.5
    after = h.inspect()["focus"]
    h.check("chuyển cửa sổ", last(st, "done") and after and after != before, (before, after, st))
    st = yield from turn(h, "thu nhỏ cửa sổ")
    yield 0.6
    mini = [w["title"] for w in h.windows() if w["minimized"]]
    h.check("thu nhỏ cửa sổ", last(st, "done") and after in mini, (mini, st))

    # ---------- workspace, Overview ----------
    ws0 = h.inspect()["workspace"]
    st = yield from turn(h, "sang workspace tiếp theo")
    yield 0.6
    h.check("sang workspace tiếp theo", last(st, "done") and h.inspect()["workspace"] == ws0 + 1, st)
    st = yield from turn(h, "về workspace trước")
    yield 0.6
    h.check("về workspace trước", last(st, "done") and h.inspect()["workspace"] == ws0, st)
    st = yield from turn(h, "chuyển sang workspace 2")
    yield 0.6
    h.check("chuyển sang workspace 2", last(st, "done") and h.inspect()["workspace"] == 1, st)
    st = yield from turn(h, "chuyển sang workspace 1")
    yield 0.6
    h.check("chuyển sang workspace 1", last(st, "done") and h.inspect()["workspace"] == 0, st)
    st = yield from turn(h, "mở overview")
    yield 0.8
    insp = h.inspect()
    h.check("mở overview", last(st, "done") and insp["overview"], st)
    h.check("hòn đảo hiện trên Overview", insp["pill"]["visible"], insp["pill"])
    h.snap("r02-over-overview")
    st = yield from turn(h, "đóng overview")
    yield 0.8
    h.check("đóng overview", last(st, "done") and not h.inspect()["overview"], st)
    st = yield from turn(h, "mở lưới ứng dụng")
    yield 0.8
    h.check("mở lưới ứng dụng", last(st, "done") and h.inspect()["overview"], st)
    yield from turn(h, "đóng overview")
    yield 0.8

    # ---------- chụp màn hình ----------
    shots_before = set(os.listdir(SHOT_DIR)) if os.path.isdir(SHOT_DIR) else set()
    pill = h.inspect()["pill"]
    st = yield from turn(h, "chụp màn hình")
    ex, done = last(st, "executing"), last(st, "done")
    h.check("chụp màn hình: executing Screenshot", ex and ex.get("intent") == "Screenshot", st)
    h.check("chụp màn hình: done", done and done.get("message"), st)
    insp = h.inspect()
    h.check("chụp màn hình: icon máy ảnh ở done", insp["statusIcon"] == "camera-photo-symbolic", insp["statusIcon"])
    h.snap("r03-screenshot-done")
    new = sorted(set(os.listdir(SHOT_DIR)) - shots_before) if os.path.isdir(SHOT_DIR) else []
    h.check("chụp màn hình: có file ảnh mới", len(new) == 1, new)
    for name in new:
        path = os.path.join(SHOT_DIR, name)
        if name.startswith("Screenshot From ") and name.endswith(".png"):
            if pill and pill.get("w"):
                h.check("ảnh chụp không dính hòn đảo", not island_in_png(path, insp["pill"]))
            os.remove(path)

    # ---------- hành động shell báo không làm được: daemon chuyển sang error ----------
    st = yield from turn(h, "chuyển sang workspace 9")
    err = last(st, "error") or {}
    yield 0.4
    insp = h.inspect()
    h.check("hành động không làm được: error kèm lý do của extension", "workspace 9" in err.get("message", ""), st)
    h.check("viên thuốc hiện lỗi", insp["pillText"] == err.get("message") and insp["statusIcon"] == err.get("icon"),
            (insp["pillText"], insp["statusIcon"]))
    h.snap("r06-error")
    n = len(h.states) - 1
    ok = yield from wait_idle(h, n, 8)
    yield 0.8
    h.check("lỗi tự thu khi daemon về idle", ok and not h.inspect()["pill"]["visible"], h.since(n))

    # ---------- builtin, lớp 2 khi không có Claude ----------
    st = yield from turn(h, "mấy giờ rồi")
    msg = (last(st, "done") or {}).get("message", "")
    h.check("mấy giờ rồi: done có giờ", re.fullmatch(r"\d{1,2} giờ( \d{1,2} phút| đúng)", msg), st)
    yield 0.3
    h.check("viên thuốc hiện giờ", h.inspect()["pillText"] == msg, h.inspect()["pillText"])
    yield 0.6
    h.snap("r04-time")
    st = yield from turn(h, "hôm nay ngày mấy")
    msg = (last(st, "done") or {}).get("message", "")
    h.check("hôm nay ngày mấy: done có ngày", re.match(r"(Thứ \w+|Chủ nhật), ngày \d+ tháng \d+ năm \d{4}", msg), st)
    st = yield from turn(h, "kể chuyện cười đi")
    done = last(st, "done") or {}
    yield 0.4
    insp = h.inspect()
    h.check("lớp 2 khi tắt Claude: báo chưa có lệnh", done.get("layer") == 2 and done.get("message"), st)
    h.check("lớp 2 khi tắt Claude: không mở thẻ", not insp["card"]["visible"], insp["card"])
    n = len(h.states) - 1
    ok = yield from wait_idle(h, n)
    yield 0.8
    h.check("về idle và thu lại", ok and not h.inspect()["pill"]["visible"])

    # ---------- xác nhận (lệnh nguy hiểm: chỉ kiểm hỏi lại, rồi từ chối) ----------
    st = yield from turn(h, "tắt máy", until=("confirm",), allow_confirm=True)
    c = last(st, "confirm") or {}
    rid = c.get("request_id", "")
    h.check("tắt máy: hỏi lại", c.get("intent") == "PowerOff" and rid and c.get("message"), st)
    yield 0.6
    insp = h.inspect()
    h.check("thẻ xác nhận có câu hỏi và nút", insp["buttons"] and insp["confirmTitle"] == c.get("message"), insp)
    h.check("thẻ xác nhận hiện câu đã nói", insp["query"] == "“tắt máy”", insp["query"])
    h.check("thẻ xác nhận không bị cắt", insp["card"]["h"] >= insp["cardNeed"] - 1, (insp["card"], insp["cardNeed"]))
    h.snap("r05-confirm")
    n = len(h.states)
    h.say("ừm để xem")
    ok = yield from wait_for(lambda: any(s == "confirm" for s, _ in h.since(n)), 5)
    yield 0.3
    insp = h.inspect()
    h.check("câu khác lúc hỏi lại: nhắc, giữ câu hỏi",
            ok and insp["confirmTitle"] == c.get("message") and insp["hint"], (h.since(n), insp))
    n = len(h.states)
    h.check("islet respond deny", h.respond_deny(rid))
    yield from wait_for(lambda: any(s == "done" for s, _ in h.since(n)), 5)
    h.check("từ chối thì báo đã huỷ", (last(h.since(n), "done") or {}).get("message") == "Đã huỷ", h.since(n))
    ok = yield from wait_idle(h, n)
    yield 0.8
    h.check("từ chối rồi về idle, thu lại", ok and not h.inspect()["pill"]["visible"], h.since(n))

    st = yield from turn(h, "tắt máy", until=("confirm",), allow_confirm=True)
    yield 0.4
    n = len(h.states)
    h.check("islet cancel", h.cli("cancel").returncode == 0)
    ok = yield from wait_idle(h, n)
    yield 0.8
    h.check("cancel lúc hỏi lại: về idle ngay, thu lại",
            ok and [s for s, _ in h.since(n)] == ["idle"] and not h.inspect()["pill"]["visible"], h.since(n))

    st = yield from turn(h, "tắt máy", until=("confirm",), allow_confirm=True)
    rid = (last(st, "confirm") or {}).get("request_id")
    yield 0.6
    n = len(h.states)
    h.check("bấm được nút Huỷ", h.click("islet-deny"))
    yield from wait_for(lambda: any(s == "done" for s, _ in h.since(n)), 5)
    h.check("nút Huỷ từ chối", (last(h.since(n), "done") or {}).get("message") == "Đã huỷ",
            (rid, h.since(n), h.daemon_log()[-400:]))
    yield from wait_idle(h, n)

    st = yield from turn(h, "tắt máy", until=("confirm",), allow_confirm=True)
    yield 0.3
    n = len(h.states)
    h.say("huỷ")
    yield from wait_for(lambda: any(s == "done" for s, _ in h.since(n)), 5)
    h.check("nói huỷ lúc hỏi lại", (last(h.since(n), "done") or {}).get("message") == "Đã huỷ", h.since(n))
    yield from wait_idle(h, n)

    st = yield from turn(h, "tắt máy", until=("confirm",), allow_confirm=True)
    yield 0.6
    n = len(h.states)
    h.key("escape")
    ok = yield from wait_idle(h, n)
    yield 0.6
    h.check("Esc lúc hỏi lại: daemon về idle, hòn đảo thu", ok and not h.inspect()["pill"]["visible"], h.since(n))

    st = yield from turn(h, "tắt máy", until=("confirm",), allow_confirm=True)
    n = len(h.states)
    yield from wait_for(lambda: any(s == "done" for s, _ in h.since(n)), 14)
    h.check("hết giờ hỏi lại thì tự huỷ", "Hết giờ" in (last(h.since(n), "done") or {}).get("message", ""),
            h.since(n))
    yield from wait_idle(h, n)
    h.check("không lệnh exec nào chạy (kể cả lệnh giả)", h.shim_calls() == "", h.shim_calls())

    # ---------- huỷ, idle ----------
    yield 0.8
    n = len(h.states)
    h.cli("activate")
    yield from wait_for(lambda: any(s == "listening" for s, _ in h.since(n)), 5)
    yield 0.6
    insp = h.inspect()
    h.check("activate: hòn đảo nghe", insp["pill"]["visible"] and insp["pillText"] == "Đang nghe…", insp)
    n = len(h.states)
    h.cli("cancel")
    ok = yield from wait_idle(h, n)
    yield 0.8
    h.check("islet cancel lúc nghe: idle, thu lại", ok and not h.inspect()["pill"]["visible"], h.since(n))

    n = len(h.states)
    h.cli("activate")
    yield from wait_for(lambda: any(s == "listening" for s, _ in h.since(n)), 5)
    yield 0.6
    n = len(h.states)
    h.key("escape")
    ok = yield from wait_idle(h, n)
    yield 0.6
    h.check("Esc lúc nghe: idle, thu lại", ok and not h.inspect()["pill"]["visible"], h.since(n))

    n = len(h.states)
    h.key("super+alt+space")
    ok = yield from wait_for(lambda: any(s == "listening" for s, _ in h.since(n)), 5)
    h.check("phím tắt gọi daemon nghe", ok, h.since(n))
    yield 0.6
    n = len(h.states)
    h.key("super+alt+space")
    ok = yield from wait_idle(h, n)
    yield 0.6
    h.check("phím tắt lần nữa thì huỷ", ok and not h.inspect()["pill"]["visible"], h.since(n))

    n = len(h.states)
    h.cli("activate")
    yield from wait_for(lambda: any(s == "listening" for s, _ in h.since(n)), 5)
    n = len(h.states)
    h.say("huỷ")
    ok = yield from wait_idle(h, n, 4)
    yield 0.6
    h.check("nói huỷ lúc nghe: Đã huỷ rồi idle",
            ok and (last(h.since(n), "done") or {}).get("message") == "Đã huỷ"
            and not h.inspect()["pill"]["visible"], h.since(n))

    n = len(h.states)
    h.say("huỷ")
    yield 1.5
    log(f"quan sát: nói huỷ lúc idle -> {h.since(n)}")
    st = yield from turn(h, "mấy giờ rồi")
    h.check("lượt sau khi nói huỷ lúc idle vẫn chạy", last(st, "done"), st)
    n = len(h.states) - 1
    yield from wait_idle(h, n)
    yield 0.8
    h.check("cuối: daemon idle, hòn đảo ẩn", h.daemon_state() == "idle" and not h.inspect()["pill"]["visible"])

    # ---------- daemon dừng ----------
    n = len(h.states)
    h.cli("activate")
    yield from wait_for(lambda: any(s == "listening" for s, _ in h.since(n)), 5)
    yield 0.5
    h.daemon.send_signal(signal.SIGTERM)
    yield from wait_for(lambda: h.daemon.poll() is not None, 5)
    yield 1.0
    h.check("daemon dừng êm", h.daemon.returncode == 0, h.daemon.returncode)
    h.check("daemon dừng thì hòn đảo thu", not h.inspect()["pill"]["visible"])

    h.check("không lệnh exec nào chạy (cuối)", h.shim_calls() == "", h.shim_calls())
    bad = [ln for ln in h.daemon_log().splitlines() if re.search(r"\b(WARN|ERROR)\b", ln)]
    h.check("log daemon không có WARN/ERROR", not bad, bad[:5])
    seen = sorted({s for _t, s, _d in h.states})
    log(f"các trạng thái daemon đã phát: {seen}")


def main() -> None:
    h = Harness()
    loop = GLib.MainLoop()
    gen = scenario(h)

    def step() -> bool:
        try:
            delay = next(gen)
        except StopIteration:
            loop.quit()
            return False
        except Exception as e:
            import traceback
            log("LỖI KỊCH BẢN: " + "".join(traceback.format_exception(e)))
            with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
                f.write(f"FAIL  kịch bản dừng vì lỗi: {e}\n")
            loop.quit()
            return False
        GLib.timeout_add(int(delay * 1000), step)
        return False

    GLib.idle_add(step)
    try:
        loop.run()
    finally:
        if h.daemon and h.daemon.poll() is None:
            h.daemon.terminate()
            try:
                h.daemon.wait(5)
            except subprocess.TimeoutExpired:
                h.daemon.kill()
        for p in h.procs:
            p.terminate()
        shutil.rmtree(h.tmp, ignore_errors=True)
        failed = [c for c in h.checks if not c[0]]
        with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
            f.write(f"TỔNG: {len(h.checks) - len(failed)}/{len(h.checks)} đạt\n")


if __name__ == "__main__":
    main()
