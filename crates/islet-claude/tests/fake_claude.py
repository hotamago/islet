#!/usr/bin/env python3
"""`claude` giả cho test của islet-claude.

In stream-json đúng định dạng đã quan sát trên Claude Code 2.1.352 (xem docs/claude.md). Hành vi theo câu người dùng:
  echo <chữ>    trả lời <chữ>, chảy về thành hai phần
  tool <lệnh>   xin quyền Bash; cho phép thì "ran <lệnh>", từ chối thì "denied"
  slow <n>      in 1..n, mỗi số một phần, cách nhau 20 ms; nhận ngắt được
  hang          im lặng, không nhận ngắt (để test giết tiến trình)
  crash         in một phần chữ rồi thoát mã 3
  hook          gửi một control_request lạ, trả lời bằng subtype nhận được
Phiên lưu ở <--fake-projects>/<cwd đã đổi tên>/<id>.jsonl như CLI thật.
"""
import json
import os
import queue
import sys
import threading
import time
import uuid


def arg(name):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a else None


def dir_name(path):
    out = []
    for ch in path:
        if ch.isascii() and ch.isalnum():
            out.append(ch)
        else:
            out.append("-" * (2 if ord(ch) > 0xFFFF else 1))
    return "".join(out)


def emit(obj):
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


projects = arg("--fake-projects")
resume = arg("--resume")
created = arg("--session-id")
sid = resume or created
cwd = os.getcwd()
session_file = os.path.join(projects, dir_name(cwd), f"{sid}.jsonl")

if resume and not os.path.exists(session_file):
    emit({"type": "result", "subtype": "error_during_execution", "is_error": True, "num_turns": 0,
          "session_id": str(uuid.uuid4()), "total_cost_usd": 0,
          "errors": [f"No conversation found with session ID: {sid}"],
          "startup_failure_reason": "resume_target_not_found"})
    sys.exit(1)
if created and os.path.exists(session_file):
    sys.stderr.write(f"Error: Session ID {sid} is already in use.\n")
    sys.exit(1)

inbox = queue.Queue()


def reader():
    for line in sys.stdin:
        line = line.strip()
        if line:
            inbox.put(json.loads(line))
    inbox.put(None)


threading.Thread(target=reader, daemon=True).start()

total_cost = 0.0
turn_no = 0
held = []  # tin đến trong lúc đang xử lý lượt nhưng chưa dùng tới


def next_msg(timeout=None):
    if held:
        return held.pop(0)
    try:
        return inbox.get(timeout=timeout)
    except queue.Empty:
        return "timeout"


def ev(event):
    emit({"type": "stream_event", "event": event, "session_id": sid, "parent_tool_use_id": None,
          "uuid": str(uuid.uuid4())})


def text(t):
    for part in ([t[: len(t) // 2], t[len(t) // 2:]] if len(t) > 1 else [t]):
        if part:
            ev({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": part}})


def result(res, subtype="success", is_error=False, terminal="completed", denials=()):
    global total_cost
    total_cost += 0.001
    emit({"type": "result", "subtype": subtype, "is_error": is_error, "result": res, "num_turns": 1,
          "duration_ms": 5, "terminal_reason": terminal, "session_id": sid, "total_cost_usd": total_cost,
          "permission_denials": list(denials),
          "model_usage_since_last_result": {"fake": {"costUSD": 0.001}}})


def interrupted(req_id, reason="aborted_streaming"):
    emit({"type": "control_response", "response": {"subtype": "success", "request_id": req_id,
                                                    "response": {"still_queued": []}}})
    emit({"type": "user", "message": {"role": "user", "content": [
        {"type": "text", "text": "[Request interrupted by user]"}]}, "parent_tool_use_id": None})
    emit({"type": "result", "subtype": "error_during_execution", "is_error": True, "num_turns": 1,
          "terminal_reason": reason, "session_id": sid, "total_cost_usd": total_cost,
          "errors": ["[ede_diagnostic] fake"]})


def is_interrupt(m):
    return isinstance(m, dict) and m.get("type") == "control_request" \
        and m["request"].get("subtype") == "interrupt"


def turn(content):
    global turn_no
    turn_no += 1
    if not os.path.exists(session_file):
        os.makedirs(os.path.dirname(session_file), exist_ok=True)
        with open(session_file, "w") as f:
            f.write(json.dumps({"type": "user", "cwd": cwd, "sessionId": sid}) + "\n")
    emit({"type": "system", "subtype": "init", "cwd": cwd, "session_id": sid, "model": "fake",
          "permissionMode": arg("--permission-mode")})
    cmd, _, rest = content.partition(" ")
    if cmd == "echo":
        text(rest)
        emit({"type": "assistant", "message": {"content": [{"type": "text", "text": rest}]},
              "parent_tool_use_id": None})
        result(rest)
    elif cmd == "tool":
        tid = f"toolu_{turn_no}"
        tool_input = {"command": rest, "description": f"Chạy {rest}"}
        ev({"type": "content_block_start", "index": 0,
            "content_block": {"type": "tool_use", "id": tid, "name": "Bash", "input": {}}})
        emit({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": tid, "name": "Bash", "input": tool_input}]}, "parent_tool_use_id": None})
        req = f"perm-{turn_no}"
        emit({"type": "control_request", "request_id": req, "request": {
            "subtype": "can_use_tool", "tool_name": "Bash", "display_name": "Bash", "input": tool_input,
            "description": f"Chạy {rest}", "tool_use_id": tid}})
        while True:
            m = next_msg()
            if m is None:
                sys.exit(0)
            if is_interrupt(m):
                emit({"type": "control_cancel_request", "request_id": req})
                interrupted(m["request_id"], "aborted_tools")
                return
            if m.get("type") == "control_response" and m["response"]["request_id"] == req:
                break
            held.append(m)
        decision = m["response"]["response"]
        if decision["behavior"] == "allow":
            assert decision["updatedInput"] == tool_input, decision
            emit({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": tid, "content": "", "is_error": False}]},
                "parent_tool_use_id": None})
            text(f"ran {rest}")
            result(f"ran {rest}")
        else:
            emit({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": tid, "content": decision["message"], "is_error": True}]},
                "parent_tool_use_id": None})
            text("denied")
            result("denied", denials=[{"tool_name": "Bash", "tool_use_id": tid, "tool_input": tool_input}])
    elif cmd == "slow":
        for i in range(1, int(rest) + 1):
            ev({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": f"{i}\n"}})
            m = next_msg(timeout=0.02)
            if m is None:
                sys.exit(0)
            if is_interrupt(m):
                interrupted(m["request_id"])
                return
            if m != "timeout":
                held.append(m)
        result("\n".join(str(i) for i in range(1, int(rest) + 1)))
    elif cmd == "hang":
        while True:
            if next_msg() is None:
                time.sleep(3600)
    elif cmd == "crash":
        text("nửa câu")
        sys.stderr.write("boom\n")
        sys.stderr.flush()
        os._exit(3)
    elif cmd == "hook":
        emit({"type": "control_request", "request_id": "hook-1", "request": {"subtype": "hook_callback"}})
        while True:
            m = next_msg()
            if m is None:
                sys.exit(0)
            if m.get("type") == "control_response" and m["response"]["request_id"] == "hook-1":
                break
            held.append(m)
        res = f"hook ok: {m['response']['subtype']}"
        text(res)
        result(res)
    else:
        result("?", subtype="error_during_execution", is_error=True, terminal="model_error")


while True:
    m = next_msg()
    if m is None:
        sys.exit(0)
    if m == "timeout":
        continue
    if m.get("type") == "control_request":
        sub = m["request"].get("subtype")
        if sub == "initialize":
            emit({"type": "control_response", "response": {
                "subtype": "success", "request_id": m["request_id"],
                "response": {"claude_code_version": "fake",
                             "current_permission_mode": arg("--permission-mode"),
                             "session_state": "idle"}}})
        elif sub == "interrupt":
            emit({"type": "control_response", "response": {"subtype": "success", "request_id": m["request_id"],
                                                            "response": {"still_queued": []}}})
    elif m.get("type") == "user":
        turn(m["message"]["content"])
