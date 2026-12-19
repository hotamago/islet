#!/usr/bin/env python3
"""Agent ACP giả cho test của islet-acp.

Chạy bằng `python3 -I`. Kịch bản chọn bằng biến môi trường FAKE_ACP_SCENARIO:
  normal          trả vài agent_message_chunk rồi end_turn
  thought_tool    agent_thought_chunk (hai lần), tool_call, tool_call_update completed, chữ, end_turn
  permission      xin quyền, chờ client trả lời, phát chữ theo optionId nhận được
  long            phát một chunk rồi chờ session/cancel, trả cancelled
  crash           phát một chunk, in stderr, thoát mã 3
  options         phát config_option_update rồi chữ, end_turn
  retry           phát _fake/retry/start của phiên khác rồi của phiên này (kiểu omp), rồi chữ, end_turn
  garbage         phát một dòng không phải JSON rồi chữ, end_turn
  unknown_request gửi một request lạ, chờ lỗi -32601, phát mã lỗi
  load            initialize không khai resume; session/load phát lại lịch sử rồi trả lời
  no_load         initialize không khai loadSession lẫn resume
  hang_init       không trả lời initialize
  hang_set_option không trả lời session/set_config_option
Ghi mọi tin nhận được ra FAKE_ACP_LOG nếu có.
"""
import json
import os
import sys
import time

SCENARIO = os.environ.get("FAKE_ACP_SCENARIO", "normal")
LOG = os.environ.get("FAKE_ACP_LOG")

CONFIG_OPTIONS = [
    {
        "id": "model",
        "name": "Model",
        "category": "model",
        "type": "select",
        "currentValue": "fake-model",
        "options": [
            {"value": "fake-model", "name": "Fake Model"},
            {"value": "other-model", "name": "Other Model"},
        ],
    },
    {
        "id": "thinking",
        "name": "Thinking",
        "category": "thought_level",
        "type": "select",
        "currentValue": "low",
        "options": [
            {"value": "off", "name": "Off"},
            {"value": "low", "name": "Low"},
            {"value": "high", "name": "High"},
        ],
    },
]


def log(msg):
    if LOG:
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(json.dumps(msg, ensure_ascii=False) + "\n")


def emit(obj):
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def respond(req_id, result):
    emit({"jsonrpc": "2.0", "id": req_id, "result": result})


def error(req_id, code, message):
    emit({"jsonrpc": "2.0", "id": req_id, "error": {"code": code, "message": message}})


def notify(method, params):
    emit({"jsonrpc": "2.0", "method": method, "params": params})


def update(session_id, body):
    notify("session/update", {"sessionId": session_id, "update": body})


def chunk(session_id, text):
    update(session_id, {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})


def thought(session_id, text):
    update(session_id, {"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": text}})


def read_message():
    while True:
        line = sys.stdin.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        log(msg)
        return msg


def wait_response(req_id):
    while True:
        msg = read_message()
        if msg is None:
            sys.exit(0)
        if msg.get("method") == "session/cancel":
            return {"cancelled": True}
        if msg.get("id") == req_id and "method" not in msg:
            return msg


def wait_cancel():
    while True:
        msg = read_message()
        if msg is None:
            sys.exit(0)
        if msg.get("method") == "session/cancel":
            return


def init_capabilities():
    if SCENARIO == "load":
        return {"loadSession": True, "sessionCapabilities": {"list": {}}}
    if SCENARIO == "no_load":
        return {"loadSession": False, "sessionCapabilities": {}}
    return {"loadSession": True, "sessionCapabilities": {"resume": {}, "list": {}}}


def replay_history(session_id):
    update(session_id, {"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "câu cũ"}})
    update(session_id, {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "trả lời cũ"}})
    update(
        session_id,
        {"sessionUpdate": "tool_call", "toolCallId": "old-tool", "title": "tool cũ", "kind": "read", "status": "completed"},
    )


def handle_list(msg):
    cursor = (msg.get("params") or {}).get("cursor")
    cwd = os.getcwd()
    if cursor is None:
        respond(
            msg["id"],
            {
                "sessions": [
                    {"sessionId": "s1", "cwd": cwd, "title": "Phiên một", "updatedAt": "2026-12-19T08:00:00Z"},
                    {"sessionId": "s2", "cwd": cwd, "updatedAt": "2026-12-18T08:00:00Z"},
                ],
                "nextCursor": "page2",
            },
        )
    else:
        respond(
            msg["id"],
            {"sessions": [{"sessionId": "s3", "cwd": cwd, "title": "Phiên ba", "updatedAt": "2026-12-17T08:00:00Z"}]},
        )


def handle_set_option(msg):
    params = msg.get("params") or {}
    config_id = params.get("configId")
    value = params.get("value")
    for option in CONFIG_OPTIONS:
        if option["id"] == config_id:
            option["currentValue"] = value
    respond(msg["id"], {"configOptions": CONFIG_OPTIONS})


def prompt_text(msg):
    return "".join(
        block.get("text", "") for block in (msg.get("params") or {}).get("prompt", []) if block.get("type") == "text"
    )


def handle_prompt(msg):
    session_id = (msg.get("params") or {}).get("sessionId")
    prompt_id = msg["id"]
    text = prompt_text(msg)
    if SCENARIO == "normal":
        for part in ["xin ", "chào ", "bạn"]:
            chunk(session_id, part)
        respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "retry":
        for sid in ("phiên-khác", session_id):
            notify("_fake/retry/start", {"sessionId": sid, "attempt": 2, "maxAttempts": 10, "delayMs": 500.0,
                                         "errorMessage": "Couldn't connect to 127.0.0.1:8080 (connection refused)."})
        chunk(session_id, "đã nối lại")
        respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "thought_tool":
        thought(session_id, "nghĩ một")
        thought(session_id, "nghĩ hai")
        update(
            session_id,
            {"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Đọc file", "kind": "read", "status": "pending"},
        )
        update(session_id, {"sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed"})
        chunk(session_id, "xong")
        respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "permission":
        tool_call = {"toolCallId": "t2", "kind": "execute"}
        if "no-title" not in text:
            tool_call["title"] = "Chạy lệnh"
        if "long-input" in text:
            tool_call["rawInput"] = {"command": "x" * 300}
        else:
            tool_call["rawInput"] = {"command": "ls -la"}
        emit(
            {
                "jsonrpc": "2.0",
                "id": 100,
                "method": "session/request_permission",
                "params": {
                    "sessionId": session_id,
                    "toolCall": tool_call,
                    "options": [
                        {"optionId": "allow_once", "name": "Cho phép một lần", "kind": "allow_once"},
                        {"optionId": "allow_always", "name": "Cho phép luôn", "kind": "allow_always"},
                        {"optionId": "reject_once", "name": "Từ chối một lần", "kind": "reject_once"},
                        {"optionId": "reject_always", "name": "Từ chối luôn", "kind": "reject_always"},
                    ],
                },
            }
        )
        result = wait_response(100)
        if result.get("cancelled"):
            respond(prompt_id, {"stopReason": "cancelled"})
        else:
            outcome = result["result"]["outcome"]
            if outcome["outcome"] == "selected":
                chunk(session_id, f"chọn {outcome['optionId']}")
            else:
                chunk(session_id, "huỷ quyền")
            respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "long":
        chunk(session_id, "đang chạy")
        wait_cancel()
        respond(prompt_id, {"stopReason": "cancelled"})
    elif SCENARIO == "child":
        # Mở một lệnh con chạy lâu (như agent chạy bash) và ghi pid ra file để test kiểm nó bị dọn.
        import subprocess
        child = subprocess.Popen(["sleep", "60"])
        with open(os.environ["FAKE_ACP_CHILD_PID"], "w") as f:
            f.write(str(child.pid))
        chunk(session_id, "đã mở lệnh con")
        respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "crash":
        chunk(session_id, "nửa câu")
        sys.stderr.write("boom\n")
        sys.stderr.flush()
        os._exit(3)
    elif SCENARIO == "options":
        changed = json.loads(json.dumps(CONFIG_OPTIONS))
        for option in changed:
            if option["id"] == "model":
                option["currentValue"] = "other-model"
        update(session_id, {"sessionUpdate": "config_option_update", "configOptions": changed})
        chunk(session_id, "đổi xong")
        respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "garbage":
        sys.stdout.write("dòng rác không phải JSON\n")
        sys.stdout.flush()
        chunk(session_id, "vẫn chạy")
        respond(prompt_id, {"stopReason": "end_turn"})
    elif SCENARIO == "unknown_request":
        emit({"jsonrpc": "2.0", "id": 200, "method": "foo/bar", "params": {}})
        result = wait_response(200)
        code = result.get("error", {}).get("code", 0)
        chunk(session_id, f"mã lỗi {code}")
        respond(prompt_id, {"stopReason": "end_turn"})
    else:
        respond(prompt_id, {"stopReason": "end_turn"})


def main():
    while True:
        msg = read_message()
        if msg is None:
            return
        method = msg.get("method")
        if method is None:
            continue
        if method == "initialize":
            if SCENARIO == "hang_init":
                time.sleep(3600)
            respond(
                msg["id"],
                {
                    "protocolVersion": 1,
                    "agentInfo": {"name": "fake-acp", "version": "1.0"},
                    "agentCapabilities": init_capabilities(),
                },
            )
        elif method == "session/new":
            respond(msg["id"], {"sessionId": "sess-new", "configOptions": CONFIG_OPTIONS})
        elif method == "session/load":
            session_id = (msg.get("params") or {}).get("sessionId")
            if SCENARIO == "load":
                replay_history(session_id)
            respond(msg["id"], {"configOptions": CONFIG_OPTIONS})
        elif method == "session/resume":
            respond(msg["id"], {"configOptions": CONFIG_OPTIONS})
        elif method == "session/list":
            handle_list(msg)
        elif method == "session/set_config_option":
            if SCENARIO == "hang_set_option":
                continue
            handle_set_option(msg)
        elif method == "session/prompt":
            handle_prompt(msg)
        elif method == "session/cancel":
            continue
        else:
            if "id" in msg:
                error(msg["id"], -32601, f"không hỗ trợ {method}")


if __name__ == "__main__":
    main()
