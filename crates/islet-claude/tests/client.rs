//! Test client với `claude` giả (tests/fake_claude.py): không tốn API.
//! Test cuối (`real_cli_haiku`) dùng CLI thật với model haiku, bỏ qua mặc định:
//! `cargo test -p islet-claude --test client -- --ignored`.

use std::path::PathBuf;
use std::time::Duration;

use islet_claude::session::{self, OpenMode, SessionRef};
use islet_claude::{ClaudeConfig, Client, Decision, Error, Event, TurnOutcome, TurnSummary};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

struct Env {
    _tmp: tempfile::TempDir,
    cfg: ClaudeConfig,
    cwd: PathBuf,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let projects = tmp.path().join("projects");
    let cwd = tmp.path().join("làm việc.x");
    std::fs::create_dir_all(&projects).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    let cfg = ClaudeConfig {
        bin: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake_claude.py")),
        extra_args: vec![
            "--fake-projects".into(),
            projects.to_string_lossy().into_owned(),
        ],
        projects_dir: Some(projects),
        sessions_dir: Some(tmp.path().join("sessions")),
        startup_timeout: Duration::from_secs(10),
        interrupt_timeout: Duration::from_millis(300),
        ..ClaudeConfig::default()
    };
    Env {
        _tmp: tmp,
        cfg,
        cwd,
    }
}

/// Gom sự kiện tới hết lượt.
async fn until_end(rx: &mut UnboundedReceiver<Event>) -> (Vec<Event>, TurnSummary) {
    let mut seen = Vec::new();
    loop {
        let ev = timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("hết giờ chờ sự kiện")
            .expect("kênh sự kiện đóng");
        if let Event::TurnEnded(s) = ev {
            return (seen, s);
        }
        seen.push(ev);
    }
}

async fn next_permission(rx: &mut UnboundedReceiver<Event>) -> (String, String) {
    loop {
        match timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap()
        {
            Event::PermissionRequest {
                request_id,
                summary,
                ..
            } => return (request_id, summary),
            Event::TurnEnded(s) => panic!("lượt kết thúc trước khi xin quyền: {s:?}"),
            _ => {}
        }
    }
}

fn streamed(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Event::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn create_resume_and_duplicate() {
    let e = env();
    let s = SessionRef::generate(&e.cwd);
    let (c, mut rx) = Client::open(e.cfg.clone(), s.clone(), OpenMode::Create)
        .await
        .unwrap();
    assert!(c.info().created);
    assert_eq!(c.info().claude_code_version.as_deref(), Some("fake"));
    assert_eq!(c.info().permission_mode.as_deref(), Some("default"));
    c.send("echo xin chào").await.unwrap();
    let (events, end) = until_end(&mut rx).await;
    assert_eq!(events[0], Event::TurnStarted);
    assert_eq!(streamed(&events), "xin chào");
    assert_eq!(end.outcome, TurnOutcome::Completed);
    assert_eq!(end.text, "xin chào");
    assert_eq!(end.cost_usd, Some(0.001));
    c.shutdown().await;

    assert!(session::session_exists(&e.cfg.projects_dir(), &s));
    let (c, mut rx) = Client::open(e.cfg.clone(), s.clone(), OpenMode::Resume)
        .await
        .unwrap();
    assert!(!c.info().created);
    c.send("echo lần hai").await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.text, "lần hai");
    c.shutdown().await;

    let err = Client::open(e.cfg.clone(), s.clone(), OpenMode::Create)
        .await
        .err()
        .unwrap();
    assert!(
        matches!(err, Error::SessionExists(ref id) if *id == s.id),
        "{err:?}"
    );
    // Auto với phiên đã có thì resume.
    let (c, _rx) = Client::open(e.cfg.clone(), s, OpenMode::Auto)
        .await
        .unwrap();
    assert!(!c.info().created);
}

#[tokio::test]
async fn resume_missing_session() {
    let e = env();
    let err = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Resume,
    )
    .await
    .err()
    .unwrap();
    assert!(matches!(err, Error::SessionNotFound(_)), "{err:?}");
    let (c, _rx) = Client::open(e.cfg.clone(), SessionRef::generate(&e.cwd), OpenMode::Auto)
        .await
        .unwrap();
    assert!(c.info().created);
}

#[tokio::test]
async fn permission_allow_and_deny() {
    let e = env();
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();

    c.send("tool ls").await.unwrap();
    let (id, summary) = next_permission(&mut rx).await;
    assert_eq!(summary, "Bash: Chạy ls");
    c.respond(&id, Decision::Allow).await.unwrap();
    let (events, end) = until_end(&mut rx).await;
    assert_eq!(end.outcome, TurnOutcome::Completed);
    assert_eq!(end.text, "ran ls");
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ToolResult {
            is_error: false,
            ..
        }
    )));

    c.send("tool rm x").await.unwrap();
    let (id, _) = next_permission(&mut rx).await;
    c.respond(&id, Decision::deny()).await.unwrap();
    let (_, end) = until_end(&mut rx).await;
    assert_eq!(end.text, "denied");
    assert_eq!(end.permission_denials, 1);

    let err = c.respond(&id, Decision::Allow).await.err().unwrap();
    assert!(matches!(err, Error::UnknownRequest(_)), "{err:?}");
}

#[tokio::test]
async fn tool_use_event_has_summary() {
    let e = env();
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();
    c.send("tool pwd").await.unwrap();
    let mut saw_tool = false;
    loop {
        match timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap()
        {
            Event::ToolUse { name, summary, .. } => {
                assert_eq!(name, "Bash");
                assert_eq!(summary, "Bash: Chạy pwd");
                saw_tool = true;
            }
            Event::PermissionRequest { request_id, .. } => {
                assert!(saw_tool, "ToolUse phải đến trước PermissionRequest");
                c.respond(&request_id, Decision::Allow).await.unwrap();
            }
            Event::TurnEnded(_) => break,
            _ => {}
        }
    }
    assert!(saw_tool);
}

#[tokio::test]
async fn busy_then_interrupt_keeps_process() {
    let e = env();
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();
    let pid = c.pid().unwrap();
    c.send("slow 500").await.unwrap();
    assert!(c.is_busy());
    assert!(matches!(c.send("echo chen").await, Err(Error::Busy)));
    // Chờ có chữ rồi mới ngắt.
    loop {
        if let Event::TextDelta(_) = rx.recv().await.unwrap() {
            break;
        }
    }
    assert!(c.interrupt().await.unwrap());
    let (_, end) = until_end(&mut rx).await;
    assert_eq!(end.outcome, TurnOutcome::Interrupted);
    assert!(!end.text.is_empty());
    assert!(!c.is_busy());
    assert!(!c.interrupt().await.unwrap(), "không còn lượt để ngắt");
    // Ngắt qua giao thức: tiến trình vẫn sống và dùng tiếp được.
    assert_eq!(c.pid(), Some(pid));
    c.send("echo tiếp").await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.outcome, TurnOutcome::Completed);
}

#[tokio::test]
async fn interrupt_while_permission_pending() {
    let e = env();
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();
    c.send("tool rm -rf /tmp/x").await.unwrap();
    let (id, _) = next_permission(&mut rx).await;
    c.interrupt().await.unwrap();
    let (events, end) = until_end(&mut rx).await;
    assert_eq!(end.outcome, TurnOutcome::Interrupted);
    assert!(events.contains(&Event::PermissionCancelled {
        request_id: id.clone()
    }));
    assert!(matches!(
        c.respond(&id, Decision::Allow).await,
        Err(Error::UnknownRequest(_))
    ));
}

#[tokio::test]
async fn hung_turn_is_killed_and_respawned() {
    let e = env();
    let s = SessionRef::generate(&e.cwd);
    let (c, mut rx) = Client::open(e.cfg.clone(), s, OpenMode::Create)
        .await
        .unwrap();
    let pid = c.pid().unwrap();
    c.send("hang").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let t = std::time::Instant::now();
    c.interrupt().await.unwrap();
    let (_, end) = until_end(&mut rx).await;
    assert_eq!(end.outcome, TurnOutcome::Interrupted);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert_eq!(c.pid(), None);
    assert!(
        !std::path::Path::new(&format!("/proc/{pid}")).exists(),
        "tiến trình cũ còn sống"
    );
    // Lần gửi sau mở lại bằng --resume (file phiên đã có từ lượt trước).
    c.send("echo sống lại").await.unwrap();
    let (_, end) = until_end(&mut rx).await;
    assert_eq!(end.text, "sống lại");
    assert_ne!(c.pid(), Some(pid));
}

#[tokio::test]
async fn crash_reports_exit_and_respawns() {
    let e = env();
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();
    c.send("crash").await.unwrap();
    let (_, end) = until_end(&mut rx).await;
    assert!(matches!(end.outcome, TurnOutcome::Failed(_)), "{end:?}");
    assert_eq!(end.text, "nửa câu");
    match timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap()
    {
        Event::Exited { code, stderr } => {
            assert_eq!(code, Some(3));
            assert!(stderr.contains("boom"));
        }
        other => panic!("{other:?}"),
    }
    c.send("echo lại").await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.outcome, TurnOutcome::Completed);
}

#[tokio::test]
async fn idle_process_is_closed_and_reopened() {
    let mut e = env();
    e.cfg.idle_timeout = Some(Duration::from_millis(200));
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();
    c.send("echo một").await.unwrap();
    until_end(&mut rx).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(c.pid(), None, "tiến trình rảnh chưa bị đóng");
    c.send("echo hai").await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.text, "hai");
    assert!(c.pid().is_some());
}

#[tokio::test]
async fn unsupported_control_request_gets_error() {
    let e = env();
    let (c, mut rx) = Client::open(
        e.cfg.clone(),
        SessionRef::generate(&e.cwd),
        OpenMode::Create,
    )
    .await
    .unwrap();
    c.send("hook").await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.text, "hook ok: error");
}

#[tokio::test]
async fn missing_program() {
    let mut e = env();
    e.cfg.bin = Some("/không/có/claude".into());
    let err = Client::open(e.cfg, SessionRef::generate(&e.cwd), OpenMode::Create)
        .await
        .err()
        .unwrap();
    assert!(matches!(err, Error::ProgramNotFound(_)), "{err:?}");
}

/// CLI thật, model haiku, thư mục tạm. Tốn vài xu API.
#[tokio::test]
#[ignore = "gọi Claude thật"]
async fn real_cli_haiku() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = ClaudeConfig {
        bin: Some("~/.local/bin/claude".into()),
        model: Some("haiku".into()),
        extra_args: vec![
            "--system-prompt-file".into(),
            "~/.claude/system-prompt.md".into(),
        ],
        ..ClaudeConfig::default()
    };
    let s = SessionRef::generate(tmp.path());
    let (c, mut rx) = Client::open(cfg.clone(), s.clone(), OpenMode::Create)
        .await
        .unwrap();
    c.send("Reply with exactly the word PONG and nothing else.")
        .await
        .unwrap();
    let (events, end) = until_end(&mut rx).await;
    assert_eq!(end.outcome, TurnOutcome::Completed, "{end:?}");
    assert!(end.text.contains("PONG"));
    assert!(streamed(&events).contains("PONG"));
    assert!(end.cost_usd.unwrap_or(0.0) > 0.0);

    c.send("Use the Bash tool to run exactly: echo hi > made.txt")
        .await
        .unwrap();
    let (id, summary) = next_permission(&mut rx).await;
    assert!(summary.starts_with("Bash"), "{summary}");
    c.respond(&id, Decision::Allow).await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.outcome, TurnOutcome::Completed);
    assert!(tmp.path().join("made.txt").exists());

    c.send("Write the numbers from 1 to 400 in your reply, each on its own line, no other text. Do not use tools.")
        .await
        .unwrap();
    // Ngắt ngay khi lượt có hoạt động đầu tiên (chữ, suy nghĩ, hay tool).
    loop {
        match timeout(Duration::from_secs(60), rx.recv())
            .await
            .unwrap()
            .unwrap()
        {
            Event::TextDelta(_)
            | Event::Thinking
            | Event::ToolUse { .. }
            | Event::PermissionRequest { .. } => break,
            Event::TurnEnded(s) => panic!("lượt xong trước khi kịp ngắt: {s:?}"),
            _ => {}
        }
    }
    c.interrupt().await.unwrap();
    assert_eq!(until_end(&mut rx).await.1.outcome, TurnOutcome::Interrupted);
    c.shutdown().await;

    let cfg_projects = cfg.projects_dir();
    assert!(session::session_exists(&cfg_projects, &s));
    let (c, mut rx) = Client::open(cfg, s, OpenMode::Resume).await.unwrap();
    c.send(
        "What exact word did you reply with in your very first answer? Answer with that word only.",
    )
    .await
    .unwrap();
    let (_, end) = until_end(&mut rx).await;
    assert!(end.text.contains("PONG"), "{end:?}");
    c.shutdown().await;
    // Dọn phiên thử khỏi ~/.claude/projects.
    if let Some(dir) = session::project_dir(&cfg_projects, tmp.path()) {
        std::fs::remove_dir_all(dir).unwrap();
    }
}
