"""Daemon Islet giả để kiểm extension trong shell headless.

Giữ tên io.github.hotamago.Islet, phát trạng thái theo một kịch bản, gọi các hành động của
io.github.hotamago.Islet.Shell1 và điều khiển extension thăm dò (chụp màn hình ảo, bấm phím, bấm chuột).
Kết quả từng mục kiểm ghi vào OUT/checks.txt (PASS/FAIL), nhật ký vào OUT/fake-daemon.log.

Chạy bởi tests/extension/probe (bên trong shell headless), không chạy tay.
"""

from __future__ import annotations

import json
import math
import os
import subprocess
import sys
import time

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, Gio, GLib  # noqa: E402

OUT = sys.argv[1]
HERE = os.path.dirname(os.path.abspath(__file__))

NAME = "io.github.hotamago.Islet"
PATH = "/io/github/hotamago/Islet"
IFACE = "io.github.hotamago.Islet1"
SHELL_NAME = "io.github.hotamago.Islet.Shell"
SHELL_PATH = "/io/github/hotamago/Islet/Shell"
SHELL_IFACE = "io.github.hotamago.Islet.Shell1"
PROBE_NAME = "io.github.hotamago.IsletProbe"
PROBE_PATH = "/io/github/hotamago/IsletProbe"

XML = """
<node>
  <interface name="io.github.hotamago.Islet1">
    <method name="Activate"/>
    <method name="Cancel"/>
    <method name="Respond">
      <arg type="s" name="request_id" direction="in"/>
      <arg type="s" name="choice" direction="in"/>
    </method>
    <method name="SubmitText"><arg type="s" name="text" direction="in"/></method>
    <method name="StopSpeaking"/>
    <method name="SetMicPaused"><arg type="b" name="paused" direction="in"/></method>
    <property name="State" type="s" access="read"/>
    <property name="MicPaused" type="b" access="read"/>
    <signal name="StateChanged"><arg type="s" name="state"/><arg type="a{sv}" name="data"/></signal>
    <signal name="Level"><arg type="d" name="level"/></signal>
    <signal name="Transcript"><arg type="s" name="text"/><arg type="b" name="final"/></signal>
    <signal name="ReplyDelta"><arg type="s" name="text"/></signal>
    <signal name="Speaking"><arg type="b" name="speaking"/></signal>
    <signal name="MicPaused"><arg type="b" name="paused"/></signal>
  </interface>
</node>
"""

DATA_TYPES = {"layer": "u"}

REPLY = (
    "Hôm nay anh có **3 việc** chính:\n\n"
    "- Họp nhóm lúc 9 giờ về `islet`\n"
    "- Review PR cho *ctdozlite*\n"
    "- Chép dữ liệu HDD sang `/hdd`\n\n"
    "Muốn em nhắc trước mỗi việc 10 phút không?"
)


def log(msg: str) -> None:
    with open(os.path.join(OUT, "fake-daemon.log"), "a", encoding="utf-8") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {msg}\n")


class Daemon:
    def __init__(self) -> None:
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.state = "idle"
        self.mic_paused = False
        self.calls: list[tuple[str, tuple]] = []
        self.checks: list[tuple[bool, str, str]] = []
        node = Gio.DBusNodeInfo.new_for_xml(XML)
        self.bus.register_object(PATH, node.interfaces[0], self._on_call, self._on_get, None)
        self.name_id = 0
        self.own()

    # --- phía daemon ---
    def own(self) -> None:
        self.name_id = Gio.bus_own_name_on_connection(self.bus, NAME, Gio.BusNameOwnerFlags.NONE, None, None)

    def unown(self) -> None:
        Gio.bus_unown_name(self.name_id)
        self.name_id = 0

    def _on_call(self, _conn, sender, _path, _iface, method, params, invocation) -> None:
        args = params.unpack()
        self.calls.append((method, args))
        log(f"gọi {method}{args} từ {sender}")
        invocation.return_value(None)
        if method == "Cancel" and self.state != "idle":
            # Như daemon thật (core.rs cancel): đang idle thì không phát gì, còn lại về idle.
            GLib.idle_add(lambda: self.set_state("idle") or False)
        elif method == "StopSpeaking":
            GLib.idle_add(lambda: self.speaking(False) or False)
        elif method == "SetMicPaused":
            self.mic_paused = bool(args[0])
            GLib.idle_add(lambda: self.emit("MicPaused", "(b)", self.mic_paused) or False)

    def _on_get(self, _conn, _sender, _path, _iface, prop):
        if prop == "MicPaused":
            return GLib.Variant("b", self.mic_paused)
        return GLib.Variant("s", self.state)

    def emit(self, signal: str, sig: str, *args) -> None:
        self.bus.emit_signal(None, PATH, IFACE, signal, GLib.Variant(sig, args))

    def set_state(self, state: str, **data) -> None:
        self.state = state
        vardict = {k: GLib.Variant(DATA_TYPES.get(k, "s"), v) for k, v in data.items()}
        self.emit("StateChanged", "(sa{sv})", state, vardict)
        log(f"trạng thái {state} {data}")

    def level(self, value: float) -> None:
        self.emit("Level", "(d)", value)

    def transcript(self, text: str, final: bool) -> None:
        self.emit("Transcript", "(sb)", text, final)

    def reply(self, text: str) -> None:
        self.emit("ReplyDelta", "(s)", text)

    def speaking(self, on: bool) -> None:
        self.emit("Speaking", "(b)", on)

    # --- gọi ra ngoài ---
    def call(self, name, path, iface, method, args, ret, conn=None):
        conn = conn or self.bus
        res = conn.call_sync(name, path, iface, method, args,
                             GLib.VariantType(ret) if ret else None,
                             Gio.DBusCallFlags.NONE, 15000, None)
        return res.unpack() if res is not None else None

    def run(self, action: str, **args) -> dict:
        vargs = {}
        for k, v in args.items():
            vargs[k] = GLib.Variant("b", v) if isinstance(v, bool) else GLib.Variant("s", str(v))
        (result,) = self.call(SHELL_NAME, SHELL_PATH, SHELL_IFACE, "Run",
                              GLib.Variant("(sa{sv})", (action, vargs)), "(a{sv})")
        log(f"Run {action} {args} -> {result}")
        return result

    def probe(self, method: str, args=None, ret=None):
        return self.call(PROBE_NAME, PROBE_PATH, PROBE_NAME, method, args, ret)

    def inspect(self) -> dict:
        (js,) = self.probe("Inspect", None, "(s)")
        return json.loads(js)

    def snap(self, name: str) -> None:
        self.probe("Snap", GLib.Variant("(s)", (name,)))

    def key(self, combo: str) -> None:
        self.probe("Key", GLib.Variant("(s)", (combo,)))

    def click(self, target: str) -> bool:
        (found,) = self.probe("Click", GLib.Variant("(s)", (target,)), "(b)")
        return found

    def hover(self, target: str) -> bool:
        (found,) = self.probe("Hover", GLib.Variant("(s)", (target,)), "(b)")
        return found

    def setting(self, key: str, value: GLib.Variant) -> None:
        self.probe("SetSetting", GLib.Variant("(sv)", (key, value)))

    def has_owner(self, name: str) -> bool:
        (has,) = self.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
                           "NameHasOwner", GLib.Variant("(s)", (name,)), "(b)")
        return has

    # --- kiểm ---
    def check(self, name: str, ok: bool, info: object = "") -> None:
        self.checks.append((bool(ok), name, str(info)))
        line = f"{'PASS' if ok else 'FAIL'}  {name}  {info if not ok else ''}".rstrip()
        log(line)
        with open(os.path.join(OUT, "checks.txt"), "a", encoding="utf-8") as f:
            f.write(line + "\n")

    def called(self, method: str, since: int) -> list[tuple]:
        return [a for m, a in self.calls[since:] if m == method]


def levels(d: Daemon, seconds: float):
    """Phát mức âm giả kiểu giọng nói trong `seconds` giây (25 lần/giây)."""
    n = int(seconds * 25)
    for i in range(n):
        t = i / 25
        v = max(0.0, 0.55 + 0.45 * math.sin(t * 7.0) * math.sin(t * 2.3))
        d.level(v)
        yield 0.04


def wait_owner(d: Daemon, name: str, timeout: float = 15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if d.has_owner(name):
            return
        yield 0.2


def island_in_png(path: str, insp: dict) -> bool:
    """Ảnh có chứa viền xanh của viên thuốc không (lấy mẫu mép trái viên thuốc)."""
    pb = GdkPixbuf.Pixbuf.new_from_file(path)
    pill = insp["pill"]
    x = pill["x"] + 1
    y = pill["y"] + pill["h"] // 2
    pixels = pb.get_pixels()
    rs, nc = pb.get_rowstride(), pb.get_n_channels()
    r, g, b = pixels[y * rs + x * nc: y * rs + x * nc + 3]
    log(f"mẫu ảnh tại ({x},{y}) = {(r, g, b)}")
    return b > 150 and b > r + 80


def scenario(d: Daemon):
    yield from wait_owner(d, SHELL_NAME)
    yield from wait_owner(d, PROBE_NAME)
    d.check("extension giữ tên Shell", d.has_owner(SHELL_NAME))
    d.setting("theme", GLib.Variant("s", "dark"))

    env = dict(os.environ)
    wins = [subprocess.Popen(["python3", "-I", os.path.join(HERE, "gtk_window.py"), t], env=env)
            for t in ("Cửa sổ A", "Cửa sổ B")]
    yield 1.5
    # Mở lần lượt để B là cửa sổ đang chọn.
    yield 1.5
    insp = d.inspect()
    d.check("mở được 2 cửa sổ thử", insp["focus"] in ("Cửa sổ A", "Cửa sổ B"), insp)
    focus_before = insp["focus"]

    (apps,) = d.call(SHELL_NAME, SHELL_PATH, SHELL_IFACE, "ListApps", None, "(a(ss))")
    d.check("ListApps trả danh sách", len(apps) > 0, len(apps))
    log(f"vài app: {apps[:5]}")
    d.check("ban đầu hòn đảo ẩn", not d.inspect()["pill"]["visible"])

    # ---------- lớp 1 ----------
    d.set_state("listening")
    for i, step in enumerate(levels(d, 1.4)):
        if i == 10:
            d.transcript("chụp", False)
        if i == 22:
            d.transcript("chụp màn hình", False)
        yield step
    insp = d.inspect()
    mon = insp["monitor"]
    p = insp["pill"]
    d.check("viên thuốc hiện ở giữa mép trên",
            p["visible"] and abs(p["x"] + p["w"] / 2 - mon["w"] / 2) <= 2 and p["y"] == insp["panelBottom"] + 12
            and p["w"] == 510
            and p["h"] == 70 and p["opacity"] == 255, p)
    d.check("không cướp focus", insp["focus"] == focus_before, insp["focus"])
    d.check("chặn banner thông báo khi hòn đảo hiện", insp["bannerBlocked"])
    d.check("chữ tạm thời hiện trong viên thuốc", insp["pillText"] == "chụp màn hình", insp["pillText"])
    d.snap("01-listening")

    d.transcript("chụp màn hình", True)
    d.set_state("transcribing", transcript="chụp màn hình")
    yield 0.3
    d.set_state("executing", layer=1, intent="Screenshot", message="Đang chụp màn hình", transcript="chụp màn hình",
                icon="camera-photo-symbolic")
    yield 0.5
    insp = d.inspect()
    res = d.run("screenshot", mode="screen")
    path = res.get("path", "")
    d.check("chụp màn hình trả file", res.get("ok") and path and os.path.exists(path), res)
    if path and os.path.exists(path):
        d.check("ảnh chụp không dính hòn đảo", not island_in_png(path, insp))
        os.remove(path)
    yield 0.3
    d.check("hòn đảo hiện lại sau khi chụp", d.inspect()["pill"]["opacity"] == 255)
    # Như daemon thật: done chỉ có layer và message, icon đã gửi lúc executing.
    d.set_state("done", layer=1, message="Đã chụp màn hình")
    yield 0.6
    insp = d.inspect()
    d.check("done dùng lại icon của executing", insp["statusIcon"] == "camera-photo-symbolic", insp["statusIcon"])
    d.snap("02-done-layer1")
    yield 1.0
    d.check("kết quả còn hiện tới khi daemon về idle", d.inspect()["pill"]["visible"])
    d.set_state("idle")
    yield 0.8
    insp = d.inspect()
    d.check("daemon về idle thì thu lại", not insp["pill"]["visible"])
    d.check("thu lại thì bỏ chặn banner", not insp["bannerBlocked"])

    # ---------- lớp 2 ----------
    q = "tóm tắt giúp tôi việc hôm nay"
    d.set_state("listening")
    # Hiệu ứng thả xuống: độ mờ không được tụt giữa chừng (lỗi tràn số khi dùng easing BACK cho opacity).
    opacities = []
    for i in range(6):
        d.snap(f"anim-{i}")
        opacities.append(d.inspect()["pill"]["opacity"])
        yield 0.05
    d.check("hiệu ứng thả xuống không chớp mờ", all(b >= a for a, b in zip(opacities, opacities[1:])), opacities)
    yield from levels(d, 0.8)
    d.transcript(q, True)
    d.set_state("transcribing", transcript=q)
    yield 0.3
    d.set_state("thinking", layer=2, message="Gửi Claude…", transcript=q)
    yield 0.7
    insp = d.inspect()
    d.check("thinking lần 1 hiện 'Gửi Claude…'", insp["pillText"] == "Gửi Claude…", insp["pillText"])
    d.check("thẻ hiện câu hỏi khi chờ Claude", insp["card"]["visible"] and insp["query"] == f"“{q}”", insp)
    d.snap("03-thinking-grace")
    d.set_state("thinking", layer=2, agent="omp")
    yield 0.05
    insp = d.inspect()
    d.check("thinking lần 2 cập nhật chữ theo agent, không thả lại",
            insp["pillText"] == "Đang hỏi omp…" and insp["pill"]["y"] == insp["panelBottom"] + 12
            and insp["pill"]["opacity"] == 255,
            insp["pill"])
    yield 0.6
    d.set_state("answering", layer=2, agent="omp")
    yield 0.05
    insp = d.inspect()
    d.check("answering ghi tên agent", insp["pillText"] == "omp đang trả lời…", insp["pillText"])
    for i in range(0, len(REPLY), 6):
        d.reply(REPLY[i:i + 6])
        yield 0.03
    yield 0.6
    d.snap("04-answering")
    d.set_state("answering", layer=2, message="Đang chạy Bash: ls")
    yield 0.3
    insp = d.inspect()
    d.check("cập nhật cùng trạng thái giữ nguyên chữ trả lời",
            insp["reply"] and "Muốn em nhắc" in insp["reply"] and insp["pillText"].startswith("Đang chạy Bash: ls"),
            insp)

    long_text = "\n\n" + "\n".join(f"- Dòng thử số {i} để kiểm thanh cuộn và chiều cao tối đa của thẻ." for i in range(40))
    for i in range(0, len(long_text), 40):
        d.reply(long_text[i:i + 40])
        yield 0.01
    yield 0.8
    insp = d.inspect()
    d.check("thẻ không cao quá giới hạn", insp["card"]["h"] <= 640, insp["card"])
    d.snap("05-answer-long")

    d.set_state("confirm", layer=2, request_id="r1", message="Claude muốn chạy lệnh Bash",
                detail="rm -rf ~/tmp/islet-test")
    yield 0.6
    insp = d.inspect()
    d.check("confirm có nút và tiêu đề", insp["buttons"] and insp["confirmTitle"] == "Claude muốn chạy lệnh Bash", insp)
    d.check("thẻ không bị cắt", insp["card"]["h"] >= insp["cardNeed"] - 1, (insp["card"], insp["cardNeed"]))
    # Như daemon thật: phát lại chỉ có request_id, message, detail (không kèm layer).
    d.set_state("confirm", request_id="r1", message="Nói “đồng ý” hoặc “huỷ”", detail="rm -rf ~/tmp/islet-test")
    yield 0.4
    insp = d.inspect()
    d.check("confirm cập nhật lời nhắc, giữ tiêu đề",
            insp["confirmTitle"] == "Claude muốn chạy lệnh Bash" and insp["hint"] == "Nói “đồng ý” hoặc “huỷ”", insp)
    d.check("phát lại thiếu layer vẫn hiện lệnh như mã, không như câu nói",
            insp["detail"] == "rm -rf ~/tmp/islet-test" and insp["query"] == f"“{q}”", insp)
    d.snap("06-confirm")
    n = len(d.calls)
    d.check("bấm được nút Đồng ý", d.click("islet-button-primary"))
    yield 0.5
    d.check("bấm Đồng ý gửi Respond(r1, allow)", ("r1", "allow") in d.called("Respond", n), d.calls[n:])

    d.set_state("answering", layer=2)
    d.reply("\n\nĐã xong.")
    yield 0.3
    d.set_state("done", layer=2)
    yield 0.2
    # Daemon đọc đoạn đầu: quả cầu nhịp theo giọng đọc, đọc xong thì về yên.
    d.speaking(True)
    for v in (0.2, 0.7, 0.4, 0.8):
        d.level(v)
        yield 0.05
    insp = d.inspect()
    d.check("đang đọc thì quả cầu nhịp theo giọng", insp["orbMode"] == "listen", insp["orbMode"])
    n = len(d.calls)
    d.check("bấm được nút tắt tiếng đọc", d.click("islet-mute"))
    yield 0.4
    d.check("nút tắt tiếng gửi StopSpeaking mà giữ nguyên thẻ",
            d.called("StopSpeaking", n) and d.inspect()["card"]["visible"], d.calls[n:])
    d.speaking(False)
    yield 0.2
    insp = d.inspect()
    d.check("đọc xong quả cầu về yên", insp["orbMode"] == "calm", insp["orbMode"])
    d.check("rê chuột lên thẻ", d.hover("islet-card-frame"))
    yield 0.4
    d.set_state("idle")
    yield 1.5
    d.check("đang rê chuột thì giữ câu trả lời sau idle", d.inspect()["card"]["visible"])
    n = len(d.calls)
    d.key("escape")
    yield 0.6
    insp = d.inspect()
    d.check("Esc gửi Cancel", d.called("Cancel", n), d.calls[n:])
    d.check("Esc thu hòn đảo", not insp["pill"]["visible"] and not insp["card"]["visible"], insp)
    # Daemon đã idle nên Cancel không phát gì; lượt mới ngay sau đó vẫn phải hiện.
    d.set_state("executing", layer=1, intent="Time", icon="preferences-system-time-symbolic")
    yield 0.5
    d.check("đóng lúc daemon đã idle không chặn lượt mới", d.inspect()["pill"]["visible"])
    d.set_state("done", layer=1, message="9 giờ 5 phút")
    yield 0.3
    d.set_state("idle")
    yield 0.8
    d.hover("away")
    yield 0.3
    n = len(d.calls)
    d.key("escape")
    yield 0.4
    d.check("lúc ẩn không giữ Esc", not d.called("Cancel", n), d.calls[n:])

    # Đang giữ câu trả lời cho người đọc, daemon mở lượt gõ mới (không qua listening): xoá chữ cũ.
    d.set_state("answering", layer=2, transcript="câu A")
    d.reply("Trả lời cho câu A")
    yield 0.4
    d.set_state("done", layer=2)
    yield 0.3
    d.hover("islet-card-frame")
    yield 0.3
    d.set_state("idle")
    yield 1.0
    d.set_state("executing", layer=1, intent="Screenshot", icon="camera-photo-symbolic", transcript="chụp màn hình")
    yield 0.5
    insp = d.inspect()
    d.check("lượt gõ mới khi đang giữ kết quả xoá chữ cũ",
            insp["pill"]["visible"] and insp["reply"] is None and insp["query"] is None, insp)
    d.hover("away")
    d.set_state("done", layer=1, message="Đã chụp")
    yield 0.3
    d.set_state("idle")
    yield 0.8
    d.check("lượt đó thu lại sau idle", not d.inspect()["pill"]["visible"])

    # Câu gõ mới trong lúc Claude đang trả lời: daemon phát Transcript(B) rồi executing, không qua listening.
    d.set_state("answering", layer=2, transcript="câu A")
    d.reply("Trả lời cho câu A đang chảy")
    yield 0.6
    d.transcript("chụp màn hình", True)
    d.set_state("executing", layer=1, intent="Screenshot", icon="camera-photo-symbolic", transcript="chụp màn hình")
    yield 0.6
    insp = d.inspect()
    d.check("câu gõ mới lúc đang trả lời xoá chữ cũ",
            insp["pill"]["visible"] and insp["reply"] is None and insp["query"] is None, insp)
    # Như trên nhưng không có tín hiệu Transcript: nhận ra nhờ transcript trong data đổi.
    d.set_state("answering", layer=2, transcript="câu C")
    d.reply("Trả lời cho câu C")
    yield 0.4
    d.set_state("thinking", layer=2, transcript="câu D", message="Gửi Claude…")
    yield 0.6
    insp = d.inspect()
    d.check("transcript trong data đổi thì là lượt mới", insp["query"] == "“câu D”" and insp["reply"] is None, insp)
    d.set_state("done", layer=2, message="Chưa có lệnh này")
    d.set_state("idle")
    yield 0.8

    # Tín hiệu daemon gửi trễ ngay sau khi người dùng đóng không làm hòn đảo bật lại.
    d.set_state("answering", layer=2, transcript="câu cũ")
    d.reply("Câu trả lời cũ")
    yield 0.8
    d.key("escape")
    d.set_state("answering", layer=2, message="tín hiệu trễ")
    d.reply(" còn chảy")
    yield 0.8
    d.check("tín hiệu trễ sau khi đóng không bật lại", not d.inspect()["pill"]["visible"])
    # Lượt mới bắt đầu thẳng bằng thinking (SubmitText): không còn chữ của lượt trước.
    d.set_state("thinking", layer=2, transcript="câu mới")
    yield 0.8
    insp = d.inspect()
    d.check("lượt mới không qua listening xoá chữ lượt trước",
            insp["pill"]["visible"] and insp["query"] == "“câu mới”" and insp["reply"] is None, insp)
    d.key("escape")
    yield 0.8

    # ---------- phím tắt, nút đóng ----------
    n = len(d.calls)
    d.key("super+alt+space")
    yield 0.5
    d.check("phím tắt gọi Activate", d.called("Activate", n), d.calls[n:])
    d.set_state("listening")
    yield 0.8
    n = len(d.calls)
    d.key("super+alt+space")
    yield 0.6
    d.check("phím tắt lúc đang nghe thì huỷ", d.called("Cancel", n) and not d.inspect()["pill"]["visible"],
            d.calls[n:])
    d.set_state("listening")
    yield 0.9
    n = len(d.calls)
    d.check("bấm được nút đóng", d.click("islet-close"))
    yield 1.0
    d.check("nút đóng gửi Cancel và thu lại", d.called("Cancel", n) and not d.inspect()["pill"]["visible"],
            d.calls[n:])

    d.set_state("error", message="Không nghe rõ, nói lại nhé", transcript="ờ ờ")
    yield 0.6
    d.snap("07-error")
    d.key("escape")
    yield 0.6

    # ---------- hành động trong shell ----------
    insp = d.inspect()
    before = insp["focus"]
    res = d.run("switch-window", target="next")
    yield 0.4
    insp = d.inspect()
    d.check("switch-window next", res.get("ok") and insp["focus"] != before, (before, insp["focus"]))
    res = d.run("switch-window", target="previous")
    yield 0.4
    d.check("switch-window previous", res.get("ok") and d.inspect()["focus"] == before, res)
    d.check("switch-window hướng sai bị từ chối", not d.run("switch-window", target="up").get("ok"))

    d.run("window", op="maximize")
    yield 0.5
    d.check("window maximize", d.inspect()["focusMaximized"])
    d.run("window", op="unmaximize")
    yield 0.5
    d.check("window unmaximize", not d.inspect()["focusMaximized"])
    d.run("window", op="fullscreen")
    yield 0.6
    d.check("window fullscreen", d.inspect()["focusFullscreen"])
    # Hòn đảo vẫn hiện trên cửa sổ toàn màn hình.
    d.set_state("listening")
    yield 0.9
    insp = d.inspect()
    d.check("hòn đảo hiện trên cửa sổ toàn màn hình", insp["pill"]["visible"] and insp["pill"]["opacity"] == 255,
            insp["pill"])
    d.snap("08-over-fullscreen")
    d.key("escape")
    yield 0.5
    d.run("window", op="fullscreen")
    yield 0.6
    d.check("window thoát fullscreen", not d.inspect()["focusFullscreen"])
    res = d.run("screenshot", mode="window")
    d.check("chụp cửa sổ", res.get("ok") and os.path.exists(res.get("path", "")), res)
    if res.get("path") and os.path.exists(res["path"]):
        os.remove(res["path"])
    d.check("window op sai bị từ chối", not d.run("window", op="explode").get("ok"))
    focus = d.inspect()["focus"]
    res = d.run("window", op="minimize")
    yield 0.5
    d.check("window minimize", res.get("ok") and d.inspect()["focus"] != focus, res)

    insp = d.inspect()
    res = d.run("workspace", target="next")
    yield 0.6
    d.check("workspace next", res.get("ok") and d.inspect()["workspace"] == insp["workspace"] + 1,
            (res, insp["nWorkspaces"]))
    res = d.run("workspace", target="previous")
    yield 0.6
    d.check("workspace previous", res.get("ok") and d.inspect()["workspace"] == insp["workspace"], res)
    d.check("workspace số không có bị từ chối", not d.run("workspace", target="99").get("ok"))

    d.run("overview", show=True)
    yield 0.8
    d.check("overview show", d.inspect()["overview"])
    d.run("overview", show=False)
    yield 0.8
    d.check("overview hide", not d.inspect()["overview"])
    d.run("overview", show="true")
    yield 0.8
    d.check("overview nhận tham số chuỗi 'true'", d.inspect()["overview"])
    d.run("overview", show="false")
    yield 0.8
    d.check("overview nhận tham số chuỗi 'false'", not d.inspect()["overview"])
    d.run("show-apps")
    yield 0.8
    d.check("show-apps mở Overview", d.inspect()["overview"])
    d.run("overview", show=False)
    yield 0.8

    res = d.run("focus-app", app="ứng dụng không tồn tại xyz")
    d.check("focus-app không thấy thì báo", not res.get("ok") and "Không tìm thấy" in res.get("message", ""), res)

    res = d.run("screenshot", mode="area")
    yield 0.8
    d.check("screenshot area mở giao diện chụp", res.get("ok") and d.inspect()["screenshotUI"], res)
    d.key("escape")
    yield 0.6
    d.check("đóng giao diện chụp", not d.inspect()["screenshotUI"])

    try:
        d.run("nope")
        d.check("hành động lạ bị từ chối", False, "không có lỗi")
    except GLib.Error as e:
        d.check("hành động lạ bị từ chối", "UnknownAction" in e.message, e.message)

    other = Gio.DBusConnection.new_for_address_sync(
        Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, None),
        Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
        None, None)
    try:
        d.call(SHELL_NAME, SHELL_PATH, SHELL_IFACE, "Run",
               GLib.Variant("(sa{sv})", ("overview", {})), "(a{sv})", conn=other)
        d.check("tiến trình khác bị AccessDenied", False, "gọi được")
    except GLib.Error as e:
        d.check("tiến trình khác bị AccessDenied", "AccessDenied" in e.message, e.message)
    try:
        d.call(SHELL_NAME, SHELL_PATH, SHELL_IFACE, "ListApps", None, "(a(ss))", conn=other)
        d.check("ListApps từ tiến trình khác bị AccessDenied", False, "gọi được")
    except GLib.Error as e:
        d.check("ListApps từ tiến trình khác bị AccessDenied", "AccessDenied" in e.message, e.message)

    # ---------- chủ đề sáng ----------
    d.setting("theme", GLib.Variant("s", "light"))
    d.set_state("listening")
    yield 0.6
    d.set_state("answering", layer=2, transcript="thử chủ đề sáng")
    d.reply("Đây là thẻ trả lời ở **chủ đề sáng**. Xem [tài liệu](https://example.com) nhé.\n\n> Ghi chú ngắn gọn\n\n```sh\necho hello\n```")
    yield 0.8
    d.snap("09-light")
    d.key("escape")
    yield 0.6
    d.setting("theme", GLib.Variant("s", "dark"))

    # ---------- tắt/bật lại extension ----------
    d.probe("SetIsletEnabled", GLib.Variant("(b)", (False,)))
    yield 1.0
    insp = d.inspect()
    d.check("tắt extension: gỡ giao diện và nhả tên",
            insp["pill"] is None and insp["card"] is None and not d.has_owner(SHELL_NAME), insp)
    d.probe("SetIsletEnabled", GLib.Variant("(b)", (True,)))
    yield 1.5
    d.check("bật lại extension: giữ lại tên", d.has_owner(SHELL_NAME))

    # ---------- daemon biến mất ----------
    d.set_state("listening")
    yield 1.0
    d.check("bật lại vẫn nhận trạng thái", d.inspect()["pill"]["visible"])
    d.unown()
    yield 1.2
    d.check("daemon biến mất thì hòn đảo thu lại", not d.inspect()["pill"]["visible"])
    n = len(d.calls)
    d.key("super+alt+space")
    yield 0.6
    insp = d.inspect()
    d.check("phím tắt khi không có daemon báo lỗi", insp["pill"]["visible"] and "chưa chạy" in (insp["pillText"] or ""),
            insp["pillText"])
    d.snap("10-no-daemon")

    for w in wins:
        w.terminate()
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
