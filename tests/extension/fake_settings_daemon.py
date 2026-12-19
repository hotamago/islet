"""Daemon Islet giả cho bộ kiểm cửa sổ cài đặt (tests/extension/prefs_test.js).

Giữ tên io.github.hotamago.Islet và phục vụ interface io.github.hotamago.Islet1.Settings với dữ liệu giả.
Ghi mọi lời gọi vào OUT/settings-calls.jsonl để test đọc. Chạy bởi prefs_test.js, không chạy tay.
"""

from __future__ import annotations

import json
import os
import sys
from datetime import datetime, timedelta, timezone

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

OUT = sys.argv[1]
NAME = "io.github.hotamago.Islet"
PATH = "/io/github/hotamago/Islet"
IFACE = "io.github.hotamago.Islet1.Settings"
CALLS = os.path.join(OUT, "settings-calls.jsonl")

XML = """
<node>
  <interface name="io.github.hotamago.Islet1.Settings">
    <method name="ListAgents"><arg type="a(ssbs)" name="agents" direction="out"/></method>
    <method name="GetAgent"><arg type="a{sv}" name="agent" direction="out"/></method>
    <method name="AgentOptions"><arg type="a{sv}" name="options" direction="out"/></method>
    <method name="ListSessions"><arg type="a(ssss)" name="sessions" direction="out"/></method>
    <method name="SetAgent">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="agent" direction="out"/>
    </method>
    <signal name="AgentChanged"><arg type="a{sv}" name="agent"/></signal>
    <method name="GetGeneral"><arg type="a{sv}" name="general" direction="out"/></method>
    <method name="SetGeneral">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="general" direction="out"/>
    </method>
    <method name="CheckUpdate"><arg type="a{sv}" name="general" direction="out"/></method>
    <method name="GetWake"><arg type="a{sv}" name="wake" direction="out"/></method>
    <method name="GetAsr"><arg type="a{sv}" name="asr" direction="out"/></method>
    <method name="SetAsr">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="asr" direction="out"/>
    </method>
    <method name="GetSpeech"><arg type="a{sv}" name="speech" direction="out"/></method>
    <method name="SetSpeech">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="speech" direction="out"/>
    </method>
    <method name="TestSpeech"><arg type="s" name="text" direction="in"/></method>
    <method name="CheckKeywords">
      <arg type="as" name="keywords" direction="in"/>
      <arg type="a(sbs)" name="results" direction="out"/>
    </method>
    <method name="SetWake">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="wake" direction="out"/>
    </method>
    <method name="StartWakeTest"><arg type="a{sv}" name="options" direction="in"/></method>
    <method name="StopWakeTest"/>
    <method name="StartVoiceEnroll">
      <arg type="a{sv}" name="options" direction="in"/>
      <arg type="u" name="count" direction="out"/>
    </method>
    <method name="StopVoiceEnroll"/>
    <signal name="WakeTestHeard">
      <arg type="s" name="text"/>
      <arg type="s" name="tokens"/>
      <arg type="b" name="final"/>
    </signal>
    <signal name="WakeTestHit">
      <arg type="s" name="keyword"/>
      <arg type="s" name="phrase"/>
    </signal>
    <signal name="WakeTestLevel"><arg type="d" name="level"/></signal>
    <signal name="WakeTestStopped"><arg type="s" name="reason"/></signal>
    <signal name="WakeTestScore">
      <arg type="d" name="score"/>
      <arg type="d" name="threshold"/>
    </signal>
    <signal name="VoiceEnrollStep">
      <arg type="b" name="accepted"/>
      <arg type="u" name="count"/>
      <arg type="s" name="message"/>
    </signal>
    <signal name="VoiceEnrollDone">
      <arg type="u" name="count"/>
      <arg type="d" name="consistency"/>
    </signal>
    <signal name="VoiceEnrollStopped"><arg type="s" name="reason"/></signal>
  </interface>
</node>
"""

AGENTS = [
    ("claude", "Claude Code", True, "/usr/bin/claude"),
    ("omp", "omp", True, "/usr/bin/omp"),
    ("agy", "agy", False, "Không tìm thấy agy trong PATH"),
]

MODELS = [("sonnet", "Sonnet 4.5"), ("opus", "Opus 4.5"), ("haiku", "Haiku 4.5")]
EFFORTS = [("low", "Thấp"), ("medium", "Trung bình"), ("high", "Cao")]

CALL_WORDS = ["HEY", "HI", "HIGH", "OKAY", "OK"]
NEKO_WORDS = ["NEKO", "NECK", "NEGO", "NECO", "NICK", "NICKO", "NAKO"]
DEFAULT_KEYWORDS = [f"{call} {neko}" for call in CALL_WORDS for neko in NEKO_WORDS]
DEFAULT_THRESHOLD = 0.3

VALID_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ "


def iso_minutes_ago(minutes: int) -> str:
    return (datetime.now(timezone.utc) - timedelta(minutes=minutes)).isoformat()


SESSIONS = []
for i in range(18):
    title = "" if i % 3 == 1 else f"Phiên thử {i + 1}"
    cwd = "/home/user/notes" if i % 2 == 0 else "/home/user/code/islet"
    SESSIONS.append((f"a1b2c3d4-{i + 1:04d}", title, cwd, iso_minutes_ago(5 + i * 37)))


def fake_tokens(keyword: str) -> str:
    """Chuỗi token giả kiểu SentencePiece: ▁HE Y ▁NE K O."""
    parts = []
    for word in keyword.split():
        if len(word) <= 2:
            parts.append("▁" + word)
        else:
            parts.append("▁" + word[:2] + " " + " ".join(word[2:]))
    return " ".join(parts)


def keyword_ok(keyword: str) -> bool:
    return bool(keyword) and all(char in VALID_CHARS for char in keyword)


class Daemon:
    def __init__(self) -> None:
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.agent = "claude"
        self.model = ""
        self.effort = ""
        self.session = SESSIONS[0][0]
        self.yolo = False
        self.asr = {
            "mode": "offline",
            "online_provider": "groq",
            "groq_model": "whisper-large-v3-turbo",
            "groq_has_key": False,
            "elevenlabs_model": "scribe_v2",
            "elevenlabs_has_key": False,
            "language": "vi",
            "offline_model": "asr-vi-int8-2025-04-20",
            "offline_models": ["asr-vi-int8-2025-04-20", "asr-whisper-base"],
            "online_error": "",
        }
        self.speech = {
            "enabled": True,
            "mode": "auto",
            "online_provider": "edge",
            "edge_voice": "vi-VN-HoaiMyNeural",
            "elevenlabs_model": "eleven_flash_v2_5",
            "elevenlabs_voice": "EXAVITQu4vr4xnSDxMaL",
            "elevenlabs_has_key": False,
            "offline_provider": "vieneu",
            "vieneu_voice": "Trúc Ly",
            "piper_model": "tts-vi-vais1000",
            "piper_models": ["tts-vi-25hours", "tts-vi-vais1000", "tts-vi-vivos"],
            "edge_ready": True,
            "vieneu_ready": True,
            "online_error": "",
        }
        self.general = {
            "language": "vi",
            "check_updates": True,
            "current_version": "0.1.0",
            "latest_version": "",
            "update_available": False,
            "release_url": "https://github.com/hotamago/islet/releases",
            "update_error": "",
        }
        self.wake_enabled = True
        self.keywords = list(DEFAULT_KEYWORDS)
        self.threshold = DEFAULT_THRESHOLD
        self.custom = False
        self.voice_samples = 0
        self.voice_enabled = True
        self.voice_threshold = 0.8
        self.voice_default_threshold = 0.8
        self.enrolling = False
        self.enroll_count = 0
        self.enroll_accepted = 0
        self.enroll_sources: list[dict] = []
        self.low_consistency = os.environ.get("FAKE_ENROLL_LOW") == "1"
        self.test_sources: list[int] = []
        node = Gio.DBusNodeInfo.new_for_xml(XML)
        self.bus.register_object(PATH, node.interfaces[0], self._on_call, None, None)
        self.name_id = Gio.bus_own_name_on_connection(self.bus, NAME, Gio.BusNameOwnerFlags.NONE, None, None)

    # --- D-Bus ---
    def _on_call(self, _conn, _sender, _path, _iface, method, params, invocation) -> None:
        args = params.unpack()
        self._log(method, args)
        try:
            result = self._dispatch(method, args)
        except ValueError as e:
            invocation.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", str(e))
            return
        except Exception as e:  # noqa: BLE001 - daemon giả, báo mọi lỗi còn lại
            invocation.return_dbus_error("org.freedesktop.DBus.Error.Failed", str(e))
            return
        if result is None:
            invocation.return_value(None)
        else:
            signature, value = result
            invocation.return_value(GLib.Variant(signature, value))

    def _log(self, method: str, args: object) -> None:
        with open(CALLS, "a", encoding="utf-8") as f:
            f.write(json.dumps({"method": method, "args": args}, ensure_ascii=False) + "\n")

    def _emit(self, signal: str, signature: str, *args) -> None:
        self.bus.emit_signal(None, PATH, IFACE, signal, GLib.Variant(signature, args))

    def _dispatch(self, method: str, args: list):
        if method == "ListAgents":
            return "(a(ssbs))", [[list(agent) for agent in AGENTS]]
        if method == "GetAgent":
            return "(a{sv})", [self._agent_dict()]
        if method == "AgentOptions":
            return "(a{sv})", [self._options_dict()]
        if method == "ListSessions":
            return "(a(ssss))", [[list(session) for session in SESSIONS]]
        if method == "SetAgent":
            return "(a{sv})", [self._set_agent(args[0])]
        if method == "GetGeneral":
            return "(a{sv})", [self._general_dict()]
        if method == "SetGeneral":
            return "(a{sv})", [self._set_general(args[0])]
        if method == "CheckUpdate":
            return "(a{sv})", [self._check_update()]
        if method == "GetWake":
            return "(a{sv})", [self._wake_dict()]
        if method == "GetAsr":
            return "(a{sv})", [self._asr_dict()]
        if method == "SetAsr":
            return "(a{sv})", [self._set_asr(args[0])]
        if method == "GetSpeech":
            return "(a{sv})", [self._speech_dict()]
        if method == "SetSpeech":
            return "(a{sv})", [self._set_speech(args[0])]
        if method == "TestSpeech":
            return None
        if method == "CheckKeywords":
            return "(a(sbs))", [self._check_keywords(args[0])]
        if method == "SetWake":
            return "(a{sv})", [self._set_wake(args[0])]
        if method == "StartWakeTest":
            self._start_wake_test(args[0])
            return None
        if method == "StopWakeTest":
            self._stop_wake_test()
            return None
        if method == "StartVoiceEnroll":
            return "(u)", [self._start_voice_enroll(args[0])]
        if method == "StopVoiceEnroll":
            self._stop_voice_enroll()
            return None
        raise ValueError(f"method lạ: {method}")

    # --- dữ liệu ---
    def _agent_dict(self) -> dict:
        label = next((agent[1] for agent in AGENTS if agent[0] == self.agent), self.agent)
        return {
            "agent": GLib.Variant("s", self.agent),
            "label": GLib.Variant("s", label),
            "model": GLib.Variant("s", self.model),
            "effort": GLib.Variant("s", self.effort),
            "session": GLib.Variant("s", self.session),
            "cwd": GLib.Variant("s", SESSIONS[0][2]),
            "ready": GLib.Variant("b", True),
            "error": GLib.Variant("s", ""),
            "yolo": GLib.Variant("b", self.yolo),
        }

    def _options_dict(self) -> dict:
        return {
            "models": GLib.Variant("a(ss)", [list(model) for model in MODELS]),
            "efforts": GLib.Variant("a(ss)", [list(effort) for effort in EFFORTS]),
            "model": GLib.Variant("s", self.model),
            "effort": GLib.Variant("s", self.effort),
            "custom_model": GLib.Variant("b", self.agent == "claude"),
        }

    def _asr_dict(self) -> dict:
        a = self.asr
        return {
            "mode": GLib.Variant("s", a["mode"]),
            "online_provider": GLib.Variant("s", a["online_provider"]),
            "groq_model": GLib.Variant("s", a["groq_model"]),
            "groq_has_key": GLib.Variant("b", a["groq_has_key"]),
            "elevenlabs_model": GLib.Variant("s", a["elevenlabs_model"]),
            "elevenlabs_has_key": GLib.Variant("b", a["elevenlabs_has_key"]),
            "language": GLib.Variant("s", a["language"]),
            "offline_model": GLib.Variant("s", a["offline_model"]),
            "offline_models": GLib.Variant("as", a["offline_models"]),
            "online_error": GLib.Variant("s", a["online_error"]),
        }

    def _set_asr(self, changes: dict) -> dict:
        if changes.get("groq_clear_key"):
            self.asr["groq_has_key"] = False
        elif changes.get("groq_api_key"):
            self.asr["groq_has_key"] = True
        for key in ("mode", "online_provider", "groq_model", "elevenlabs_model", "language", "offline_model"):
            if key in changes:
                self.asr[key] = changes[key]
        return self._asr_dict()

    def _general_dict(self) -> dict:
        g = self.general
        return {
            "language": GLib.Variant("s", g["language"]),
            "check_updates": GLib.Variant("b", g["check_updates"]),
            "current_version": GLib.Variant("s", g["current_version"]),
            "latest_version": GLib.Variant("s", g["latest_version"]),
            "update_available": GLib.Variant("b", g["update_available"]),
            "release_url": GLib.Variant("s", g["release_url"]),
            "update_error": GLib.Variant("s", g["update_error"]),
        }

    def _set_general(self, changes: dict) -> dict:
        if "language" in changes:
            self.general["language"] = changes["language"]
        if "check_updates" in changes:
            self.general["check_updates"] = bool(changes["check_updates"])
        return self._general_dict()

    def _check_update(self) -> dict:
        self.general["latest_version"] = "0.2.0"
        self.general["update_available"] = True
        self.general["release_url"] = "https://github.com/hotamago/islet/releases/tag/v0.2.0"
        self.general["update_error"] = ""
        return self._general_dict()

    def _speech_dict(self) -> dict:
        s = self.speech
        return {
            "enabled": GLib.Variant("b", s["enabled"]),
            "mode": GLib.Variant("s", s["mode"]),
            "online_provider": GLib.Variant("s", s["online_provider"]),
            "edge_voice": GLib.Variant("s", s["edge_voice"]),
            "elevenlabs_model": GLib.Variant("s", s["elevenlabs_model"]),
            "elevenlabs_voice": GLib.Variant("s", s["elevenlabs_voice"]),
            "elevenlabs_has_key": GLib.Variant("b", s["elevenlabs_has_key"]),
            "offline_provider": GLib.Variant("s", s["offline_provider"]),
            "vieneu_voice": GLib.Variant("s", s["vieneu_voice"]),
            "piper_model": GLib.Variant("s", s["piper_model"]),
            "piper_models": GLib.Variant("as", s["piper_models"]),
            "edge_ready": GLib.Variant("b", s["edge_ready"]),
            "vieneu_ready": GLib.Variant("b", s["vieneu_ready"]),
            "online_error": GLib.Variant("s", s["online_error"]),
        }

    def _set_speech(self, changes: dict) -> dict:
        if "enabled" in changes:
            self.speech["enabled"] = bool(changes["enabled"])
        if changes.get("elevenlabs_clear_key"):
            self.speech["elevenlabs_has_key"] = False
        elif changes.get("elevenlabs_api_key"):
            self.speech["elevenlabs_has_key"] = True
        for key in ("mode", "online_provider", "edge_voice", "elevenlabs_model",
                    "elevenlabs_voice", "offline_provider", "vieneu_voice", "piper_model"):
            if key in changes:
                self.speech[key] = changes[key]
        return self._speech_dict()

    def _wake_dict(self) -> dict:
        return {
            "enabled": GLib.Variant("b", self.wake_enabled),
            "keywords": GLib.Variant("as", self.keywords),
            "threshold": GLib.Variant("d", self.threshold),
            "default_keywords": GLib.Variant("as", DEFAULT_KEYWORDS),
            "default_threshold": GLib.Variant("d", DEFAULT_THRESHOLD),
            "custom": GLib.Variant("b", self.custom),
            "voice_samples": GLib.Variant("u", self.voice_samples),
            "voice_enabled": GLib.Variant("b", self.voice_enabled),
            "voice_active": GLib.Variant("b", self.voice_samples > 0 and self.voice_enabled),
            "voice_threshold": GLib.Variant("d", self.voice_threshold),
            "voice_default_threshold": GLib.Variant("d", self.voice_default_threshold),
        }

    def _set_agent(self, changes: dict) -> dict:
        if "agent" in changes:
            agent = changes["agent"]
            found = next((item for item in AGENTS if item[0] == agent), None)
            if found is None:
                raise ValueError(f"Agent không có: {agent}")
            if not found[2]:
                raise ValueError(f"Agent không dùng được: {found[3]}")
            self.agent = agent
        if "model" in changes:
            model = changes["model"]
            if model and model not in [item[0] for item in MODELS]:
                raise ValueError(f"Model không có: {model}")
            self.model = model
        if "effort" in changes:
            effort = changes["effort"]
            if effort and effort not in [item[0] for item in EFFORTS]:
                raise ValueError(f"Effort không có: {effort}")
            self.effort = effort
        if "session" in changes:
            session = changes["session"]
            if session != "new" and session not in [item[0] for item in SESSIONS]:
                raise ValueError(f"Phiên không có: {session}")
            self.session = session
        if "yolo" in changes:
            self.yolo = bool(changes["yolo"])
        self._emit("AgentChanged", "(a{sv})", self._agent_dict())
        return self._agent_dict()

    def _check_keywords(self, keywords: list[str]) -> list[list]:
        results = []
        for keyword in keywords:
            if keyword_ok(keyword):
                results.append([keyword, True, fake_tokens(keyword)])
            else:
                results.append([keyword, False, "Chỉ dùng chữ A–Z và dấu cách"])
        return results

    def _set_wake(self, changes: dict) -> dict:
        if changes.get("reset"):
            self.keywords = list(DEFAULT_KEYWORDS)
            self.threshold = DEFAULT_THRESHOLD
            self.voice_threshold = self.voice_default_threshold
            self.custom = False
            return self._wake_dict()
        if "enabled" in changes:
            self.wake_enabled = bool(changes["enabled"])
        if "keywords" in changes:
            for keyword in changes["keywords"]:
                if not keyword_ok(keyword):
                    raise ValueError(f"Cách viết không hợp lệ: {keyword}")
        if "threshold" in changes:
            threshold = changes["threshold"]
            if not 0.05 <= threshold <= 0.95:
                raise ValueError("Ngưỡng phải trong khoảng 0,05–0,95")
        if "voice_threshold" in changes:
            voice_threshold = changes["voice_threshold"]
            if not 0.6 <= voice_threshold <= 0.95:
                raise ValueError("Ngưỡng mẫu giọng phải trong khoảng 0,6–0,95")
        if changes.get("voice_enabled") and self.voice_samples == 0:
            raise ValueError("Chưa có mẫu giọng để bật")
        if "enabled" in changes:
            self.wake_enabled = bool(changes["enabled"])
        if "keywords" in changes:
            self.keywords = list(changes["keywords"])
        if "threshold" in changes:
            self.threshold = changes["threshold"]
        if "voice_threshold" in changes:
            self.voice_threshold = changes["voice_threshold"]
        if "voice_enabled" in changes:
            self.voice_enabled = bool(changes["voice_enabled"])
        if changes.get("voice_delete"):
            self.voice_samples = 0
            self.voice_enabled = False
        self.custom = True
        return self._wake_dict()

    # --- nghe thử ---
    def _start_wake_test(self, options: dict) -> None:
        self._stop_wake_test(emit=False)
        self._stop_voice_enroll(emit=True)
        voice = options.get("voice", self.voice_samples > 0 and self.voice_enabled)
        if voice:
            threshold = options.get("voice_threshold", self.voice_threshold)
            steps = [
                (0, lambda: self._emit("WakeTestLevel", "(d)", 0.2)),
                (100, lambda: self._emit("WakeTestScore", "(dd)", 0.62, threshold)),
                (200, lambda: self._emit("WakeTestHit", "(ss)", "VOICE", "")),
                (300, lambda: self._emit("WakeTestScore", "(dd)", 0.88, threshold)),
                (400, lambda: self._emit("WakeTestLevel", "(d)", 0.1)),
            ]
        else:
            steps = [
                (0, lambda: self._emit("WakeTestLevel", "(d)", 0.2)),
                (100, lambda: self._emit("WakeTestHeard", "(ssb)", "HEY NE", "▁HE Y ▁NE", False)),
                (200, lambda: self._emit("WakeTestHeard", "(ssb)", "HEY NECK", "▁HE Y ▁NE CK", False)),
                (300, lambda: self._emit("WakeTestHeard", "(ssb)", "HEY NECK O", "▁HE Y ▁NE CK ▁O", True)),
                (400, lambda: self._emit("WakeTestHit", "(ss)", "HEY_NECK", "HEY NECK")),
                (500, lambda: self._emit("WakeTestLevel", "(d)", 0.1)),
            ]
        for delay, fn in steps:
            self._schedule(delay, fn)

    def _schedule(self, delay: int, fn, sources: list | None = None) -> None:
        holder: dict = {}

        def run() -> bool:
            holder["done"] = True
            fn()
            return GLib.SOURCE_REMOVE

        holder["id"] = GLib.timeout_add(delay, run)
        (sources if sources is not None else self.test_sources).append(holder)

    def _stop_wake_test(self, emit: bool = True) -> None:
        for holder in self.test_sources:
            if not holder.get("done"):
                GLib.source_remove(holder["id"])
        self.test_sources = []
        if emit:
            self._emit("WakeTestStopped", "(s)", "")

    # --- ghi mẫu giọng ---
    def _start_voice_enroll(self, options: dict) -> int:
        self._stop_wake_test(emit=True)
        self._stop_voice_enroll(emit=False)
        count = int(options.get("count", 4))
        if not 3 <= count <= 8:
            raise ValueError("Số lần nói phải trong khoảng 3–8")
        self.enrolling = True
        self.enroll_count = count
        self.enroll_accepted = 0
        consistency = 0.7 if self.low_consistency else 0.86
        steps = [
            (0, lambda: self._emit("WakeTestLevel", "(d)", 0.3)),
            (300, lambda: self._emit("VoiceEnrollStep", "(bus)", False, 0,
                                     "Ngắn quá: nói đủ cả từ đánh thức")),
        ]
        for k in range(1, count + 1):
            steps.append((300 + 300 * k,
                          lambda k=k: self._emit("VoiceEnrollStep", "(bus)", True, k, "")))
        steps.append((300 + 300 * count + 500,
                      lambda: self._finish_voice_enroll(count, consistency)))
        for delay, fn in steps:
            self._schedule(delay, fn, self.enroll_sources)
        return count

    def _finish_voice_enroll(self, count: int, consistency: float) -> None:
        self.enrolling = False
        self.enroll_sources = []
        self.voice_samples = count
        self.voice_enabled = True
        self._emit("VoiceEnrollDone", "(ud)", count, consistency)

    def _stop_voice_enroll(self, emit: bool = True) -> None:
        was_enrolling = self.enrolling
        for holder in self.enroll_sources:
            if not holder.get("done"):
                GLib.source_remove(holder["id"])
        self.enroll_sources = []
        self.enrolling = False
        if emit and was_enrolling:
            self._emit("VoiceEnrollStopped", "(s)", "")


def main() -> None:
    daemon = Daemon()  # noqa: F841 - giữ tham chiếu trong lúc chạy
    GLib.MainLoop().run()


if __name__ == "__main__":
    main()
