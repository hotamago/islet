//! Lớp JSON-RPC 2.0 (mỗi tin một dòng JSON qua stdin/stdout) và chuyển đổi kiểu giữa crate schema và kiểu
//! công khai của Islet.

use agent_client_protocol_schema::v1::{
    SessionConfigKind, SessionConfigOption, SessionConfigSelectOptions, SessionInfo as AcpSessionInfo, ToolKind,
};
use serde_json::{Value, json};
use tracing::debug;

use crate::client::{ConfigOption, SessionSummary};

/// Một dòng từ stdout của agent, đã phân loại.
pub(crate) enum Incoming {
    /// Phản hồi cho request của client; `id` là id số của client.
    Response { id: u64, result: Result<Value, RpcError> },
    /// Request từ agent (cần trả lời).
    Request { id: Value, method: String, params: Value },
    /// Notification từ agent (không cần trả lời).
    Notification { method: String, params: Value },
    /// Dòng không dùng được.
    Ignored,
}

/// Lỗi JSON-RPC trong phản hồi.
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
}

/// Request gửi agent.
pub(crate) fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

/// Notification gửi agent.
pub(crate) fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

/// Phản hồi thành công cho request của agent.
pub(crate) fn response(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// Phản hồi lỗi cho request của agent.
pub(crate) fn error_response(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Phân loại một dòng stdout.
pub(crate) fn parse_line(line: &str) -> Incoming {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        debug!(target: "islet_acp::wire", "bỏ qua dòng không phải JSON");
        return Incoming::Ignored;
    };
    let method = value.get("method").and_then(Value::as_str);
    let id = value.get("id");
    match (method, id) {
        (Some(method), Some(id)) if !id.is_null() => Incoming::Request {
            id: id.clone(),
            method: method.to_owned(),
            params: value.get("params").cloned().unwrap_or(Value::Null),
        },
        (Some(method), _) => Incoming::Notification {
            method: method.to_owned(),
            params: value.get("params").cloned().unwrap_or(Value::Null),
        },
        (None, Some(id)) => {
            let Some(id) = id.as_u64() else {
                return Incoming::Ignored;
            };
            match value.get("error") {
                Some(err) => Incoming::Response {
                    id,
                    result: Err(RpcError {
                        code: err.get("code").and_then(Value::as_i64).unwrap_or(0),
                        message: err.get("message").and_then(Value::as_str).unwrap_or("lỗi không rõ").to_owned(),
                    }),
                },
                None => Incoming::Response { id, result: Ok(value.get("result").cloned().unwrap_or(Value::Null)) },
            }
        }
        (None, None) => Incoming::Ignored,
    }
}

/// Chuyển một lựa chọn cấu hình của crate schema sang kiểu công khai.
pub fn config_option(raw: &SessionConfigOption) -> ConfigOption {
    let category =
        raw.category.as_ref().and_then(|c| serde_json::to_value(c).ok()).and_then(|v| v.as_str().map(str::to_owned));
    let (current, choices) = match &raw.kind {
        SessionConfigKind::Select(select) => {
            let choices = match &select.options {
                SessionConfigSelectOptions::Ungrouped(options) => {
                    options.iter().map(|o| (o.value.0.to_string(), o.name.clone())).collect()
                }
                SessionConfigSelectOptions::Grouped(groups) => groups
                    .iter()
                    .flat_map(|g| g.options.iter())
                    .map(|o| (o.value.0.to_string(), o.name.clone()))
                    .collect(),
                _ => Vec::new(),
            };
            (select.current_value.0.to_string(), choices)
        }
        SessionConfigKind::Boolean(boolean) => (
            boolean.current_value.to_string(),
            vec![("true".to_owned(), "true".to_owned()), ("false".to_owned(), "false".to_owned())],
        ),
        _ => (String::new(), Vec::new()),
    };
    ConfigOption { id: raw.id.0.to_string(), name: raw.name.clone(), category, current, choices }
}

/// Chuyển một phiên trong `session/list` sang kiểu công khai.
pub fn session_summary(info: &AcpSessionInfo) -> SessionSummary {
    SessionSummary {
        id: info.session_id.0.to_string(),
        title: info.title.clone().unwrap_or_default(),
        cwd: info.cwd.clone(),
        updated_at: info.updated_at.clone().unwrap_or_default(),
    }
}

/// Tên chuỗi của loại tool (`read`, `edit`, `execute`…).
pub(crate) fn tool_kind(kind: &ToolKind) -> String {
    serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| "other".to_owned())
}
