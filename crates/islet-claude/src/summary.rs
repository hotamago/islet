use serde_json::Value;

/// Độ dài tối đa của tóm tắt hiện trên hòn đảo.
const MAX_SUMMARY: usize = 80;

/// Tóm tắt ngắn một lần gọi tool để hiện cho người dùng, ví dụ `Bash: Xoá file tạm` hay `Read: src/main.rs`.
pub fn summarize_tool(name: &str, input: &Value) -> String {
    let field = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let detail = match name {
        "Bash" => field("description").or_else(|| field("command")),
        "Read" | "Write" | "Edit" | "NotebookEdit" => {
            field("file_path").or_else(|| field("notebook_path"))
        }
        "Grep" | "Glob" => field("pattern"),
        "WebSearch" => field("query"),
        "WebFetch" => field("url"),
        "Agent" | "Task" => field("description"),
        _ => field("description")
            .or_else(|| field("command"))
            .or_else(|| field("file_path"))
            .or_else(|| field("query"))
            .or_else(|| field("url")),
    };
    match detail {
        Some(d) => format!("{name}: {}", truncate(first_line(d), MAX_SUMMARY)),
        None => name.to_string(),
    }
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or(s)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summaries() {
        assert_eq!(
            summarize_tool(
                "Bash",
                &json!({"command": "rm x", "description": "Xoá file tạm"})
            ),
            "Bash: Xoá file tạm"
        );
        assert_eq!(
            summarize_tool("Bash", &json!({"command": "ls\npwd"})),
            "Bash: ls"
        );
        assert_eq!(
            summarize_tool("Read", &json!({"file_path": "/a/b.rs"})),
            "Read: /a/b.rs"
        );
        assert_eq!(summarize_tool("mcp__x__y", &json!({})), "mcp__x__y");
        let long = "a".repeat(200);
        let s = summarize_tool("WebFetch", &json!({ "url": long }));
        assert_eq!(s.chars().count(), "WebFetch: ".len() + MAX_SUMMARY);
        assert!(s.ends_with('…'));
    }
}
