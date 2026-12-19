//! Đọc các phản hồi thật của omp và agy trong tests/fixtures bằng kiểu của crate schema và phần chuyển đổi
//! của crate này.

use std::path::{Path, PathBuf};

use agent_client_protocol_schema::v1::{
    InitializeResponse, ListSessionsResponse, LoadSessionResponse, SessionNotification,
};
use islet_acp::convert;
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn result(name: &str) -> Value {
    fixture(name)["result"].clone()
}

#[test]
fn init_fixtures() {
    let omp: InitializeResponse = serde_json::from_value(result("omp.init.json")).unwrap();
    let info = omp.agent_info.as_ref().unwrap();
    assert_eq!(info.name, "omp");
    assert_eq!(info.version, "19.8.2");
    assert!(omp.agent_capabilities.session_capabilities.resume.is_some());
    assert!(omp.agent_capabilities.load_session);

    let agy: InitializeResponse = serde_json::from_value(result("agy.init.json")).unwrap();
    let info = agy.agent_info.as_ref().unwrap();
    assert_eq!(info.name, "Antigravity ACP Server");
    assert_eq!(info.version, "1.6.1");
    assert!(agy.agent_capabilities.session_capabilities.resume.is_some());
}

#[test]
fn load_fixtures_config_options() {
    let omp: LoadSessionResponse = serde_json::from_value(result("omp.load.json")).unwrap();
    let options: Vec<_> = omp.config_options.unwrap().iter().map(convert::config_option).collect();
    let thinking = options.iter().find(|o| o.category.as_deref() == Some("thought_level")).unwrap();
    assert_eq!(thinking.id, "thinking");
    assert_eq!(thinking.current, "low");
    assert!(thinking.choices.iter().any(|(value, _)| value == "high"));
    let model = options.iter().find(|o| o.category.as_deref() == Some("model")).unwrap();
    assert_eq!(model.id, "model");

    let agy: LoadSessionResponse = serde_json::from_value(result("agy.load.json")).unwrap();
    let options: Vec<_> = agy.config_options.unwrap().iter().map(convert::config_option).collect();
    let thinking = options.iter().find(|o| o.category.as_deref() == Some("thought_level")).unwrap();
    assert_eq!(thinking.id, "thought_level");
    assert_eq!(thinking.current, "high");
    let model = options.iter().find(|o| o.category.as_deref() == Some("model")).unwrap();
    assert_eq!(model.id, "model");
}

#[test]
fn list_fixtures_sessions() {
    let omp: ListSessionsResponse = serde_json::from_value(result("omp.list.json")).unwrap();
    let sessions: Vec<_> = omp.sessions.iter().map(convert::session_summary).collect();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0].title, "");
    assert_eq!(sessions[0].cwd, PathBuf::from("/home/user/project"));
    assert!(!sessions[0].updated_at.is_empty());

    let agy: ListSessionsResponse = serde_json::from_value(result("agy.list.json")).unwrap();
    let sessions: Vec<_> = agy.sessions.iter().map(convert::session_summary).collect();
    assert_eq!(sessions[0].title, "Create Hello.txt File");
    assert_eq!(sessions[1].title, "Fixing Writing Grading Error");
}

#[test]
fn notification_fixtures_parse() {
    for name in ["omp.notifs.jsonl", "agy.notifs.jsonl"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
        let text = std::fs::read_to_string(path).unwrap();
        let mut count = 0;
        for line in text.lines() {
            let value: Value = serde_json::from_str(line).unwrap();
            let notification: SessionNotification = serde_json::from_value(value["params"].clone()).unwrap();
            let _ = notification.update;
            count += 1;
        }
        assert!(count > 0, "{name} rỗng");
    }
}
