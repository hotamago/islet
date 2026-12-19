//! Test client với agent ACP giả (tests/fake_agent.py): không gọi omp hay agy thật.

use std::path::{Path, PathBuf};
use std::time::Duration;

use islet_acp::{AcpConfig, Client, Error, Event, OpenMode, StopReason};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

struct Env {
    _tmp: tempfile::TempDir,
    cfg: AcpConfig,
    cwd: PathBuf,
    log: PathBuf,
}

fn fake_agent() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake_agent.py")
}

fn env(scenario: &str) -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let cwd = tmp.path().join("làm việc");
    std::fs::create_dir_all(&cwd).unwrap();
    let log = tmp.path().join("log.jsonl");
    let cfg = AcpConfig {
        command: vec!["python3".into(), "-I".into(), fake_agent().to_string_lossy().into_owned()],
        env: vec![
            ("FAKE_ACP_SCENARIO".into(), scenario.into()),
            ("FAKE_ACP_LOG".into(), log.to_string_lossy().into_owned()),
        ],
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(5),
    };
    Env { _tmp: tmp, cfg, cwd, log }
}

fn log_messages(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

fn find_message<'a>(messages: &'a [Value], method: &str) -> &'a Value {
    messages
        .iter()
        .find(|m| m.get("method").and_then(Value::as_str) == Some(method))
        .unwrap_or_else(|| panic!("không có {method} trong log"))
}

async fn next_event(rx: &mut UnboundedReceiver<Event>) -> Event {
    timeout(Duration::from_secs(10), rx.recv()).await.expect("hết giờ chờ sự kiện").expect("kênh sự kiện đóng")
}

async fn until_end(rx: &mut UnboundedReceiver<Event>) -> (Vec<Event>, StopReason, String) {
    let mut seen = Vec::new();
    loop {
        match next_event(rx).await {
            Event::TurnEnded { stop, text } => return (seen, stop, text),
            Event::TurnFailed(message) => panic!("lượt lỗi: {message}"),
            other => seen.push(other),
        }
    }
}

async fn next_permission(rx: &mut UnboundedReceiver<Event>) -> (String, String, String) {
    loop {
        match next_event(rx).await {
            Event::PermissionRequest { request_id, title, detail } => return (request_id, title, detail),
            Event::TurnEnded { stop, .. } => panic!("lượt kết thúc trước khi xin quyền: {stop:?}"),
            _ => {}
        }
    }
}

fn streamed(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Event::TextDelta(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn open_new_sends_initialize_and_session_new() {
    let e = env("normal");
    let (client, _rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    assert_eq!(client.info().session_id, "sess-new");
    assert_eq!(client.info().cwd, e.cwd);
    assert_eq!(client.info().agent_name, "fake-acp");
    assert_eq!(client.info().agent_version, "1.0");
    let thinking = client.option_by_category("thought_level").unwrap();
    assert_eq!(thinking.id, "thinking");
    assert_eq!(thinking.current, "low");
    assert!(thinking.choices.iter().any(|(value, _)| value == "high"));
    assert_eq!(client.option_by_category("model").unwrap().id, "model");

    let messages = log_messages(&e.log);
    let init = find_message(&messages, "initialize");
    assert_eq!(init["params"]["protocolVersion"], 1);
    assert_eq!(init["params"]["clientInfo"]["name"], "islet");
    assert_eq!(init["params"]["clientCapabilities"]["terminal"], false);
    assert_eq!(init["params"]["clientCapabilities"]["fs"]["readTextFile"], false);
    let new = find_message(&messages, "session/new");
    assert_eq!(new["params"]["mcpServers"], serde_json::json!([]));
    assert_eq!(new["params"]["cwd"].as_str().unwrap(), e.cwd.to_string_lossy());
    client.shutdown().await;
}

#[tokio::test]
async fn prompt_streams_text_and_ends_turn() {
    let e = env("normal");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["xin chào".into()]).await.unwrap();
    assert!(client.is_busy());
    let (events, stop, text) = until_end(&mut rx).await;
    assert_eq!(events[0], Event::TurnStarted);
    assert_eq!(streamed(&events), "xin chào bạn");
    assert_eq!(text, "xin chào bạn");
    assert_eq!(stop, StopReason::EndTurn);
    assert!(!client.is_busy());
    client.shutdown().await;
}

#[tokio::test]
async fn prompt_while_busy_is_rejected() {
    let e = env("long");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["chạy dài".into()]).await.unwrap();
    assert!(matches!(client.prompt(vec!["chen".into()]).await, Err(Error::Busy)));
    loop {
        if let Event::TextDelta(_) = next_event(&mut rx).await {
            break;
        }
    }
    client.cancel().await.unwrap();
    let (_, stop, _) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::Cancelled);
    assert!(!client.is_busy());
    client.shutdown().await;
}

#[tokio::test]
async fn thinking_once_and_tool_events() {
    let e = env("thought_tool");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["đọc file".into()]).await.unwrap();
    let (events, stop, text) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(text, "xong");
    assert_eq!(events.iter().filter(|e| matches!(e, Event::Thinking)).count(), 1);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ToolCall { id, title, kind } if id == "t1" && title == "Đọc file" && kind == "read"
    )));
    assert!(events.iter().any(|e| matches!(e, Event::ToolCallDone { id, failed: false } if id == "t1")));
    client.shutdown().await;
}

#[tokio::test]
async fn retry_notification_of_this_session_becomes_an_event() {
    let e = env("retry");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["hi".into()]).await.unwrap();
    let (events, stop, text) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(text, "đã nối lại");
    let retries: Vec<_> = events.iter().filter(|e| matches!(e, Event::Retry { .. })).collect();
    assert_eq!(retries.len(), 1, "{events:?}");
    assert!(matches!(
        retries[0],
        Event::Retry { attempt: 2, max_attempts: Some(10), message } if message.contains("connection refused")
    ));
    client.shutdown().await;
}

#[tokio::test]
async fn permission_allow_and_deny() {
    let e = env("permission");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();

    client.prompt(vec!["tool".into()]).await.unwrap();
    let (request_id, title, detail) = next_permission(&mut rx).await;
    assert_eq!(request_id, "100");
    assert_eq!(title, "Chạy lệnh");
    assert_eq!(detail, r#"{"command":"ls -la"}"#);
    client.respond(&request_id, true).await.unwrap();
    let (_, stop, text) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(text, "chọn allow_once");

    client.prompt(vec!["tool".into()]).await.unwrap();
    let (request_id, _, _) = next_permission(&mut rx).await;
    client.respond(&request_id, false).await.unwrap();
    let (_, _, text) = until_end(&mut rx).await;
    assert_eq!(text, "chọn reject_once");

    assert!(matches!(client.respond(&request_id, true).await, Err(Error::UnknownRequest(_))));

    let messages = log_messages(&e.log);
    let responses: Vec<&Value> =
        messages.iter().filter(|m| m.get("method").is_none() && m.get("id") == Some(&serde_json::json!(100))).collect();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0]["result"]["outcome"]["optionId"], "allow_once");
    assert_eq!(responses[1]["result"]["outcome"]["optionId"], "reject_once");
    client.shutdown().await;
}

#[tokio::test]
async fn permission_title_fallback_and_detail_truncation() {
    let e = env("permission");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();

    client.prompt(vec!["no-title".into()]).await.unwrap();
    let (request_id, title, _) = next_permission(&mut rx).await;
    assert_eq!(title, "execute");
    client.respond(&request_id, true).await.unwrap();
    until_end(&mut rx).await;

    client.prompt(vec!["long-input".into()]).await.unwrap();
    let (request_id, _, detail) = next_permission(&mut rx).await;
    assert_eq!(detail.chars().count(), 200);
    assert!(detail.starts_with(r#"{"command":"xxx"#));
    client.respond(&request_id, true).await.unwrap();
    until_end(&mut rx).await;
    client.shutdown().await;
}

#[tokio::test]
async fn cancel_while_permission_pending() {
    let e = env("permission");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["tool".into()]).await.unwrap();
    let (request_id, _, _) = next_permission(&mut rx).await;
    client.cancel().await.unwrap();
    let (events, stop, _) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::Cancelled);
    assert!(events.contains(&Event::PermissionCancelled { request_id: request_id.clone() }));
    assert!(matches!(client.respond(&request_id, true).await, Err(Error::UnknownRequest(_))));
    client.shutdown().await;
}

#[tokio::test]
async fn set_option_by_category() {
    let e = env("normal");
    let (client, _rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.set_option("thought_level", "high").await.unwrap();
    assert_eq!(client.option_by_category("thought_level").unwrap().current, "high");
    assert!(matches!(client.set_option("thought_level", "xhigh").await, Err(Error::InvalidOption(_))));
    assert!(matches!(client.set_option("mode", "plan").await, Err(Error::InvalidOption(_))));

    let messages = log_messages(&e.log);
    let set = find_message(&messages, "session/set_config_option");
    assert_eq!(set["params"]["configId"], "thinking");
    assert_eq!(set["params"]["value"], "high");
    client.shutdown().await;
}

#[tokio::test]
async fn list_sessions_follows_cursor() {
    let e = env("normal");
    let (client, _rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    let sessions = client.list_sessions().await.unwrap();
    assert_eq!(sessions.len(), 3);
    assert_eq!(sessions[0].id, "s1");
    assert_eq!(sessions[0].title, "Phiên một");
    assert_eq!(sessions[1].title, "");
    assert_eq!(sessions[2].id, "s3");
    assert_eq!(sessions[0].cwd, std::fs::canonicalize(&e.cwd).unwrap());
    assert!(!sessions[0].updated_at.is_empty());

    let messages = log_messages(&e.log);
    let lists: Vec<&Value> =
        messages.iter().filter(|m| m.get("method").and_then(Value::as_str) == Some("session/list")).collect();
    assert_eq!(lists.len(), 2);
    assert!(lists[0]["params"].get("cwd").is_none());
    assert_eq!(lists[1]["params"]["cursor"], "page2");
    client.shutdown().await;
}

#[tokio::test]
async fn config_option_update_event() {
    let e = env("options");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["đổi".into()]).await.unwrap();
    let (events, stop, _) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::OptionsChanged(options) if options.iter().any(|o| o.id == "model" && o.current == "other-model")
    )));
    assert_eq!(client.option_by_category("model").unwrap().current, "other-model");
    client.shutdown().await;
}

#[tokio::test]
async fn load_drops_replayed_history() {
    let e = env("load");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::Load("sess-old".into())).await.unwrap();
    assert_eq!(client.info().session_id, "sess-old");
    assert!(rx.try_recv().is_err(), "lịch sử phát lại không được thành sự kiện");
    client.prompt(vec!["tiếp".into()]).await.unwrap();
    let (_, stop, _) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);

    let messages = log_messages(&e.log);
    let load = find_message(&messages, "session/load");
    assert_eq!(load["params"]["sessionId"], "sess-old");
    assert!(messages.iter().all(|m| m.get("method").and_then(Value::as_str) != Some("session/resume")));
    client.shutdown().await;
}

#[tokio::test]
async fn load_uses_resume_when_available() {
    let e = env("normal");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::Load("sess-old".into())).await.unwrap();
    assert_eq!(client.info().session_id, "sess-old");
    assert!(rx.try_recv().is_err());
    let messages = log_messages(&e.log);
    assert!(messages.iter().any(|m| m.get("method").and_then(Value::as_str) == Some("session/resume")));
    assert!(messages.iter().all(|m| m.get("method").and_then(Value::as_str) != Some("session/load")));
    client.shutdown().await;
}

#[tokio::test]
async fn load_unsupported_is_startup_error() {
    let e = env("no_load");
    let err = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::Load("sess-old".into())).await.err().unwrap();
    assert!(matches!(err, Error::Startup(_)), "{err:?}");
}

#[tokio::test]
async fn crash_reports_turn_failed_then_exited() {
    let e = env("crash");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["chết".into()]).await.unwrap();
    let mut events = Vec::new();
    let (code, stderr) = loop {
        match next_event(&mut rx).await {
            Event::Exited { code, stderr } => break (code, stderr),
            other => events.push(other),
        }
    };
    assert_eq!(streamed(&events), "nửa câu");
    assert!(events.iter().any(|e| matches!(e, Event::TurnFailed(_))));
    assert_eq!(code, Some(3));
    assert!(stderr.contains("boom"));
    assert!(!client.is_busy());
    client.shutdown().await;
}

#[tokio::test]
async fn garbage_line_is_ignored() {
    let e = env("garbage");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["rác".into()]).await.unwrap();
    let (_, stop, text) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(text, "vẫn chạy");
    client.shutdown().await;
}

#[tokio::test]
async fn unknown_request_gets_method_not_found() {
    let e = env("unknown_request");
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["lạ".into()]).await.unwrap();
    let (_, stop, text) = until_end(&mut rx).await;
    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(text, "mã lỗi -32601");
    client.shutdown().await;
}

#[tokio::test]
async fn startup_timeout_kills_process() {
    let mut e = env("hang_init");
    e.cfg.startup_timeout = Duration::from_millis(300);
    let started = std::time::Instant::now();
    let err = Client::open(e.cfg, e.cwd, OpenMode::New).await.err().unwrap();
    assert!(matches!(err, Error::Startup(_)), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
}

#[tokio::test]
async fn request_timeout_on_set_option() {
    let mut e = env("hang_set_option");
    e.cfg.request_timeout = Duration::from_millis(300);
    let (client, _rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    let started = std::time::Instant::now();
    let err = client.set_option("thought_level", "high").await.err().unwrap();
    assert!(matches!(err, Error::Timeout(_)), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    client.shutdown().await;
}

#[tokio::test]
async fn shutdown_stops_process() {
    let e = env("normal");
    let (client, _rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    let pid = client.pid().unwrap();
    client.shutdown().await;
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "tiến trình còn sống");
}

#[tokio::test]
async fn shutdown_kills_child_processes() {
    let mut e = env("child");
    let pid_file = e.log.with_file_name("child.pid");
    e.cfg.env.push(("FAKE_ACP_CHILD_PID".into(), pid_file.to_string_lossy().into_owned()));
    let (client, mut rx) = Client::open(e.cfg.clone(), e.cwd.clone(), OpenMode::New).await.unwrap();
    client.prompt(vec!["mở lệnh con".into()]).await.unwrap();
    until_end(&mut rx).await;
    let child: u32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    assert!(Path::new(&format!("/proc/{child}")).exists(), "lệnh con chưa chạy");
    client.shutdown().await;
    // Lệnh con thuộc nhóm của agent: bị giết cùng (có thể còn là zombie của init vài ms).
    for _ in 0..50 {
        let state = std::fs::read_to_string(format!("/proc/{child}/stat")).unwrap_or_default();
        if state.is_empty() || state.contains(") Z ") {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("lệnh con {child} còn sống sau khi đóng client");
}

#[tokio::test]
async fn missing_program_is_spawn_error() {
    let mut e = env("normal");
    e.cfg.command = vec!["/không/có/agent".into()];
    let err = Client::open(e.cfg, e.cwd, OpenMode::New).await.err().unwrap();
    assert!(matches!(err, Error::Spawn(_)), "{err:?}");
}
