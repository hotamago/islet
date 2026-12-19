//! Tin nhắn stream-json giữa Islet và Claude Code. Chỉ đọc những trường cần dùng, bỏ qua phần còn lại,
//! để bản CLI mới thêm loại tin hay trường mới không làm hỏng client.

use serde_json::{Value, json};

use crate::client::Decision;

/// Yêu cầu bắt tay đầu tiên (chế độ SDK).
pub(crate) fn initialize(request_id: &str) -> Value {
    json!({"type": "control_request", "request_id": request_id,
           "request": {"subtype": "initialize", "hooks": null}})
}

/// Một câu của người dùng.
pub(crate) fn user_message(text: &str) -> Value {
    json!({"type": "user", "message": {"role": "user", "content": text},
           "parent_tool_use_id": null, "session_id": "default"})
}

/// Ngắt lượt đang chạy.
pub(crate) fn interrupt(request_id: &str) -> Value {
    json!({"type": "control_request", "request_id": request_id, "request": {"subtype": "interrupt"}})
}

/// Trả lời một `can_use_tool`.
pub(crate) fn permission_response(request_id: &str, decision: &Decision, input: &Value) -> Value {
    let body = match decision {
        Decision::Allow => json!({"behavior": "allow", "updatedInput": input}),
        Decision::Deny { message } => json!({"behavior": "deny", "message": message}),
    };
    json!({"type": "control_response",
           "response": {"subtype": "success", "request_id": request_id, "response": body}})
}

/// Từ chối một yêu cầu điều khiển mà Islet không hỗ trợ, để CLI không chờ mãi.
pub(crate) fn error_response(request_id: &str, message: &str) -> Value {
    json!({"type": "control_response",
           "response": {"subtype": "error", "request_id": request_id, "error": message}})
}

/// Một dòng từ stdout của CLI, đã lọc theo những gì client cần.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Incoming {
    TextDelta(String),
    ThinkingStarted,
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        id: String,
        is_error: bool,
    },
    PermissionRequest(PermissionRequest),
    /// Yêu cầu điều khiển khác (hook_callback, mcp_message…): phải trả lỗi.
    OtherControlRequest {
        request_id: String,
        subtype: String,
    },
    /// CLI rút lại một yêu cầu (ví dụ xin quyền khi lượt bị ngắt).
    ControlCancel {
        request_id: String,
    },
    ControlResponse {
        request_id: String,
        ok: bool,
        body: Value,
        error: Option<String>,
    },
    Result(ResultMsg),
    Ignored,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PermissionRequest {
    pub request_id: String,
    pub tool_name: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub input: Value,
    pub tool_use_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ResultMsg {
    pub subtype: String,
    pub is_error: bool,
    pub result: Option<String>,
    pub terminal_reason: Option<String>,
    pub errors: Vec<String>,
    pub startup_failure_reason: Option<String>,
    /// Tổng chi phí từ lúc tiến trình chạy (cộng dồn qua các lượt).
    pub total_cost_usd: Option<f64>,
    /// Chi phí riêng lượt này (`model_usage_since_last_result`), nếu CLI có gửi.
    pub turn_cost_usd: Option<f64>,
    pub duration_ms: Option<u64>,
    pub num_turns: Option<u32>,
    pub permission_denials: usize,
    pub session_id: Option<String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}

fn is_main_agent(v: &Value) -> bool {
    v.get("parent_tool_use_id").is_none_or(Value::is_null)
}

pub(crate) fn parse_line(line: &str) -> Incoming {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Incoming::Ignored;
    };
    match v.get("type").and_then(Value::as_str).unwrap_or("") {
        "stream_event" if is_main_agent(&v) => parse_stream_event(&v["event"]),
        "assistant" if is_main_agent(&v) => {
            // Lấy tool_use đầy đủ (đã có input) từ tin assistant hoàn chỉnh.
            let blocks = v["message"]["content"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            blocks
                .into_iter()
                .find(|b| b["type"] == "tool_use")
                .map(|b| Incoming::ToolUse {
                    id: s(&b, "id").unwrap_or_default(),
                    name: s(&b, "name").unwrap_or_default(),
                    input: b.get("input").cloned().unwrap_or(Value::Null),
                })
                .unwrap_or(Incoming::Ignored)
        }
        "user" if is_main_agent(&v) => v["message"]["content"]
            .as_array()
            .and_then(|blocks| blocks.iter().find(|b| b["type"] == "tool_result"))
            .map(|b| Incoming::ToolResult {
                id: s(b, "tool_use_id").unwrap_or_default(),
                is_error: b["is_error"].as_bool().unwrap_or(false),
            })
            .unwrap_or(Incoming::Ignored),
        "control_request" => {
            let request_id = s(&v, "request_id").unwrap_or_default();
            let req = &v["request"];
            let subtype = s(req, "subtype").unwrap_or_default();
            if subtype == "can_use_tool" {
                Incoming::PermissionRequest(PermissionRequest {
                    request_id,
                    tool_name: s(req, "tool_name").unwrap_or_default(),
                    display_name: s(req, "display_name"),
                    description: s(req, "description"),
                    input: req.get("input").cloned().unwrap_or(Value::Null),
                    tool_use_id: s(req, "tool_use_id"),
                })
            } else {
                Incoming::OtherControlRequest {
                    request_id,
                    subtype,
                }
            }
        }
        "control_cancel_request" => Incoming::ControlCancel {
            request_id: s(&v, "request_id").unwrap_or_default(),
        },
        "control_response" => {
            let r = &v["response"];
            Incoming::ControlResponse {
                request_id: s(r, "request_id").unwrap_or_default(),
                ok: r["subtype"] == "success",
                body: r.get("response").cloned().unwrap_or(Value::Null),
                error: s(r, "error"),
            }
        }
        "result" => Incoming::Result(parse_result(&v)),
        _ => Incoming::Ignored,
    }
}

fn parse_stream_event(e: &Value) -> Incoming {
    match e["type"].as_str().unwrap_or("") {
        "content_block_delta" if e["delta"]["type"] == "text_delta" => e["delta"]["text"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(|t| Incoming::TextDelta(t.to_owned()))
            .unwrap_or(Incoming::Ignored),
        "content_block_start" if e["content_block"]["type"] == "thinking" => {
            Incoming::ThinkingStarted
        }
        _ => Incoming::Ignored,
    }
}

fn parse_result(v: &Value) -> ResultMsg {
    let turn_cost_usd = v["model_usage_since_last_result"]
        .as_object()
        .map(|models| {
            models
                .values()
                .filter_map(|m| m["costUSD"].as_f64())
                .sum::<f64>()
        });
    ResultMsg {
        subtype: s(v, "subtype").unwrap_or_default(),
        is_error: v["is_error"].as_bool().unwrap_or(false),
        result: s(v, "result"),
        terminal_reason: s(v, "terminal_reason"),
        errors: v["errors"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| e.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        startup_failure_reason: s(v, "startup_failure_reason"),
        total_cost_usd: v["total_cost_usd"].as_f64(),
        turn_cost_usd,
        duration_ms: v["duration_ms"].as_u64(),
        num_turns: v["num_turns"].as_u64().map(|n| n as u32),
        permission_denials: v["permission_denials"].as_array().map_or(0, Vec::len),
        session_id: s(v, "session_id"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Các dòng dưới đây rút gọn từ log thật của Claude Code 2.1.352.

    #[test]
    fn text_delta_and_thinking() {
        let l = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"PONG"}},"session_id":"s","parent_tool_use_id":null,"uuid":"u"}"#;
        assert_eq!(parse_line(l), Incoming::TextDelta("PONG".into()));
        let l = r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}},"parent_tool_use_id":null}"#;
        assert_eq!(parse_line(l), Incoming::ThinkingStarted);
        // Luồng của subagent bị bỏ qua.
        let l = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"x"}},"parent_tool_use_id":"toolu_1"}"#;
        assert_eq!(parse_line(l), Incoming::Ignored);
    }

    #[test]
    fn permission_request() {
        let l = r#"{"type":"control_request","request_id":"4e47","request":{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo hello > made.txt","description":"Write hello into made.txt"},"description":"Write hello into made.txt","permission_suggestions":[],"blocked_path":"/w/made.txt","tool_use_id":"toolu_01"}}"#;
        let Incoming::PermissionRequest(p) = parse_line(l) else {
            panic!()
        };
        assert_eq!(p.request_id, "4e47");
        assert_eq!(p.tool_name, "Bash");
        assert_eq!(p.description.as_deref(), Some("Write hello into made.txt"));
        assert_eq!(p.input["command"], "echo hello > made.txt");
    }

    #[test]
    fn result_interrupted_and_missing_session() {
        let l = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming","total_cost_usd":0.0067,"num_turns":2,"duration_ms":1675,"permission_denials":[],"errors":["[ede_diagnostic] x"],"session_id":"s"}"#;
        let Incoming::Result(r) = parse_line(l) else {
            panic!()
        };
        assert_eq!(r.terminal_reason.as_deref(), Some("aborted_streaming"));
        assert!(r.is_error);
        let l = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"session_id":"2e07","total_cost_usd":0,"errors":["No conversation found with session ID: 2e07"],"startup_failure_reason":"resume_target_not_found"}"#;
        let Incoming::Result(r) = parse_line(l) else {
            panic!()
        };
        assert_eq!(
            r.startup_failure_reason.as_deref(),
            Some("resume_target_not_found")
        );
    }

    #[test]
    fn result_turn_cost() {
        let l = r#"{"type":"result","subtype":"success","is_error":false,"result":"PING2","total_cost_usd":0.0039,"model_usage_since_last_result":{"claude-haiku-5-5":{"costUSD":0.00068}}}"#;
        let Incoming::Result(r) = parse_line(l) else {
            panic!()
        };
        assert_eq!(r.result.as_deref(), Some("PING2"));
        assert!((r.turn_cost_usd.unwrap() - 0.00068).abs() < 1e-9);
    }

    #[test]
    fn cancel_and_unknown() {
        assert_eq!(
            parse_line(r#"{"type":"control_cancel_request","request_id":"6ff3"}"#),
            Incoming::ControlCancel {
                request_id: "6ff3".into()
            }
        );
        assert_eq!(
            parse_line(r#"{"type":"rate_limit_event"}"#),
            Incoming::Ignored
        );
        assert_eq!(parse_line("not json"), Incoming::Ignored);
        assert_eq!(
            parse_line(
                r#"{"type":"control_request","request_id":"h1","request":{"subtype":"hook_callback"}}"#
            ),
            Incoming::OtherControlRequest {
                request_id: "h1".into(),
                subtype: "hook_callback".into()
            }
        );
    }
}
