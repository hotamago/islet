//! Bộ giám sát agent lớp 2: giữ agent đang chạy (Claude Code hoặc ACP), đổi agent/model/effort/phiên lúc đang chạy,
//! và phục vụ phần agent của interface `io.github.hotamago.Islet1.Settings`.
//!
//! Một task giữ agent, nhận lệnh lớp 2 từ lõi qua kênh, nhận yêu cầu từ D-Bus qua kênh khác, và chuyển sự kiện của
//! agent thành `AgentEvt` cho lõi. Agent đang dùng lấy từ khoá `agent` trong bảng `setting`, không có thì
//! `[agent] default`; agent đã lưu không còn dùng được thì `warn` và dùng `default`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, oneshot};
use tracing::warn;

use crate::bus::UiMsg;
use crate::config::{Config, expand_tilde, home};
use crate::core::{AgentEvt, AgentPort, Input};
use crate::settings::{AGENT, AGENT_CLAUDE, AGENT_YOLO, agent_effort, agent_model};
use crate::store::Store;

use super::{acp, claude};

/// Một agent lớp 2 trong danh sách `ListAgents`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentEntry {
    pub id: String,
    pub label: String,
    pub usable: bool,
    pub detail: String,
}

/// Trạng thái `GetAgent`/`AgentChanged`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgentInfo {
    pub agent: String,
    pub label: String,
    pub model: String,
    pub effort: String,
    pub session: String,
    pub cwd: String,
    pub ready: bool,
    pub error: String,
    pub yolo: bool,
}

/// Lựa chọn của agent đang dùng (`AgentOptions`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgentOptions {
    pub models: Vec<(String, String)>,
    pub efforts: Vec<(String, String)>,
    pub model: String,
    pub effort: String,
    pub custom_model: bool,
}

/// Một phiên trong `ListSessions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub updated_at: String,
}

/// Thay đổi của `SetAgent`; mọi khoá đều tuỳ chọn.
#[derive(Debug, Clone, Default)]
pub struct AgentChanges {
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub session: Option<String>,
    pub yolo: Option<bool>,
}

/// Lỗi của phần agent; lớp D-Bus đổi thành lỗi `SettingsError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    Busy(String),
    Invalid(String),
    Failed(String),
}

enum Cmd {
    Send(String),
    Respond(String, bool),
    Interrupt,
}

enum Request {
    ListAgents(oneshot::Sender<Vec<AgentEntry>>),
    GetAgent(oneshot::Sender<AgentInfo>),
    Options(oneshot::Sender<Result<AgentOptions, AgentError>>),
    ListSessions(oneshot::Sender<Result<Vec<SessionEntry>, AgentError>>),
    SetAgent(AgentChanges, oneshot::Sender<Result<AgentInfo, AgentError>>),
}

/// Tay cầm cho lớp D-Bus: mọi lời gọi đi qua kênh tới bộ giám sát.
#[derive(Clone)]
pub struct AgentControl {
    tx: mpsc::UnboundedSender<Request>,
}

impl AgentControl {
    async fn call<T>(&self, make: impl FnOnce(oneshot::Sender<T>) -> Request) -> Result<T, AgentError> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(make(tx)).map_err(|_| AgentError::Failed("bộ giám sát agent đã dừng".into()))?;
        rx.await.map_err(|_| AgentError::Failed("bộ giám sát agent đã dừng".into()))
    }

    pub async fn list_agents(&self) -> Result<Vec<AgentEntry>, AgentError> {
        self.call(Request::ListAgents).await
    }

    pub async fn get_agent(&self) -> Result<AgentInfo, AgentError> {
        self.call(Request::GetAgent).await
    }

    pub async fn agent_options(&self) -> Result<AgentOptions, AgentError> {
        self.call(Request::Options).await?
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionEntry>, AgentError> {
        self.call(Request::ListSessions).await?
    }

    pub async fn set_agent(&self, changes: AgentChanges) -> Result<AgentInfo, AgentError> {
        self.call(|tx| Request::SetAgent(changes, tx)).await?
    }
}

/// Cổng lõi dùng. Mọi lời gọi chỉ đẩy lệnh vào kênh, không chặn lõi.
pub struct AgentBridge {
    tx: mpsc::UnboundedSender<Cmd>,
    label: Arc<Mutex<String>>,
    available: Arc<AtomicBool>,
}

impl AgentPort for AgentBridge {
    fn available(&self) -> bool {
        self.available.load(Ordering::Relaxed)
    }
    fn label(&self) -> String {
        self.label.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn send(&mut self, text: String) {
        let _ = self.tx.send(Cmd::Send(text));
    }
    fn respond(&mut self, id: String, allow: bool) {
        let _ = self.tx.send(Cmd::Respond(id, allow));
    }
    fn interrupt(&mut self) {
        let _ = self.tx.send(Cmd::Interrupt);
    }
}

pub fn initial_yolo(cfg: &Config, store: &Store) -> bool {
    store.setting(AGENT_YOLO).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(cfg.agent.yolo)
}

pub fn start(
    cfg: &Config,
    store: &Arc<Store>,
    inputs: mpsc::UnboundedSender<Input>,
    ui: mpsc::UnboundedSender<UiMsg>,
    enabled: bool,
    yolo: Arc<AtomicBool>,
) -> (Box<dyn AgentPort>, AgentControl) {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (req_tx, req_rx) = mpsc::unbounded_channel();
    let label = Arc::new(Mutex::new(String::new()));
    let available = Arc::new(AtomicBool::new(false));
    let supervisor =
        Supervisor::new(cfg, store, inputs, ui, cmd_rx, req_rx, enabled, label.clone(), available.clone(), yolo);
    tokio::spawn(supervisor.run());
    let port: Box<dyn AgentPort> =
        if enabled { Box::new(AgentBridge { tx: cmd_tx, label, available }) } else { no_agent(cmd_tx) };
    (port, AgentControl { tx: req_tx })
}

/// Cổng lõi khi lớp 2 tắt: không gửi gì, nhưng giữ kênh lệnh để bộ giám sát còn phục vụ interface cài đặt.
struct NoAgent {
    _tx: mpsc::UnboundedSender<Cmd>,
}

impl AgentPort for NoAgent {
    fn available(&self) -> bool {
        false
    }
    fn label(&self) -> String {
        "Claude".into()
    }
    fn send(&mut self, _text: String) {}
    fn respond(&mut self, _id: String, _allow: bool) {}
    fn interrupt(&mut self) {}
}

fn no_agent(tx: mpsc::UnboundedSender<Cmd>) -> Box<dyn AgentPort> {
    Box::new(NoAgent { _tx: tx })
}

/// Danh sách agent lớp 2: Claude, rồi các agent ACP khai trong cấu hình (có sẵn `omp`, `agy`).
pub fn catalog(cfg: &Config, enabled: bool) -> Vec<AgentEntry> {
    let mut out = Vec::new();
    let (usable, detail) = if !enabled || !cfg.claude.enabled {
        (false, "lớp 2 đã tắt trong cấu hình".to_owned())
    } else {
        match claude::proc_config(cfg).ok().and_then(|pc| pc.resolve_program()) {
            Some(p) => (true, p.display().to_string()),
            None => (false, "không tìm thấy chương trình claude".to_owned()),
        }
    };
    out.push(AgentEntry { id: AGENT_CLAUDE.to_owned(), label: "Claude".to_owned(), usable, detail });
    let mut ids: Vec<&String> = cfg.agent.acp.keys().collect();
    ids.sort();
    for id in ids {
        let agent = &cfg.agent.acp[id];
        let (usable, detail) = if !enabled {
            (false, "lớp 2 đã tắt trong cấu hình".to_owned())
        } else {
            match resolve_command(&agent.command) {
                Some(p) => (true, p.display().to_string()),
                None => (
                    false,
                    format!("không tìm thấy chương trình {}", agent.command.first().map(String::as_str).unwrap_or("")),
                ),
            }
        };
        out.push(AgentEntry { id: id.clone(), label: agent.label.clone(), usable, detail });
    }
    out
}

/// Chương trình của một lệnh: đường dẫn có `/` thì dùng thẳng, không thì tìm trong `PATH` rồi `~/.local/bin`.
pub fn resolve_command(command: &[String]) -> Option<PathBuf> {
    let first = command.first()?;
    let path = Path::new(first);
    if path.components().count() > 1 {
        let path = expand_tilde(path);
        return is_executable(&path).then_some(path);
    }
    find_in_path(path).or_else(|| {
        let path = home().join(".local/bin").join(first);
        is_executable(&path).then_some(path)
    })
}

fn find_in_path(name: &Path) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| is_executable(p))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

enum Running {
    Claude(claude::ClaudeAgent),
    Acp(acp::AcpAgent),
}

impl Running {
    fn is_open(&self) -> bool {
        match self {
            Running::Claude(a) => a.is_open(),
            Running::Acp(a) => a.is_open(),
        }
    }

    fn session_id(&self) -> String {
        match self {
            Running::Claude(a) => a.session_id(),
            Running::Acp(a) => a.session_id(),
        }
    }

    fn cwd(&self) -> PathBuf {
        match self {
            Running::Claude(a) => a.cwd(),
            Running::Acp(a) => a.cwd(),
        }
    }

    fn options(&self) -> AgentOptions {
        match self {
            Running::Claude(a) => a.options(),
            Running::Acp(a) => a.options(),
        }
    }

    async fn close(&mut self) {
        match self {
            Running::Claude(a) => a.close().await,
            Running::Acp(a) => a.close().await,
        }
    }

    async fn list_sessions(&self) -> Result<Vec<SessionEntry>, String> {
        match self {
            Running::Claude(a) => Ok(a.list_sessions()),
            Running::Acp(a) => a.list_sessions().await,
        }
    }

    fn clear_events(&mut self) {
        match self {
            Running::Claude(a) => a.clear_events(),
            Running::Acp(a) => a.clear_events(),
        }
    }
}

enum AgentEvent {
    Core(AgentEvt),
    /// Lượt kết thúc mà lõi không cần biết (bị huỷ).
    TurnFinished,
}

struct Supervisor {
    cfg: Config,
    store: Arc<Store>,
    inputs: mpsc::UnboundedSender<Input>,
    ui: mpsc::UnboundedSender<UiMsg>,
    cmds: mpsc::UnboundedReceiver<Cmd>,
    reqs: mpsc::UnboundedReceiver<Request>,
    enabled: bool,
    agent_id: String,
    label: Arc<Mutex<String>>,
    available: Arc<AtomicBool>,
    yolo: Arc<AtomicBool>,
    running: Option<Running>,
    busy: bool,
    last_error: String,
}

impl Supervisor {
    #[allow(clippy::too_many_arguments)]
    fn new(
        cfg: &Config,
        store: &Arc<Store>,
        inputs: mpsc::UnboundedSender<Input>,
        ui: mpsc::UnboundedSender<UiMsg>,
        cmds: mpsc::UnboundedReceiver<Cmd>,
        reqs: mpsc::UnboundedReceiver<Request>,
        enabled: bool,
        label: Arc<Mutex<String>>,
        available: Arc<AtomicBool>,
        yolo: Arc<AtomicBool>,
    ) -> Self {
        let catalog = catalog(cfg, enabled);
        let stored = store.setting(AGENT).ok().flatten().and_then(|v| v.as_str().map(str::to_owned));
        let default = cfg.agent.default.clone();
        let agent_id = match stored {
            Some(id) if catalog.iter().any(|e| e.id == id && e.usable) => id,
            Some(id) => {
                if enabled {
                    warn!(agent = %id, "agent đã lưu không dùng được, dùng {default}");
                }
                default
            }
            None => default,
        };
        let entry = catalog.iter().find(|e| e.id == agent_id);
        *label.lock().unwrap_or_else(|e| e.into_inner()) =
            entry.map(|e| e.label.clone()).unwrap_or_else(|| agent_id.clone());
        available.store(enabled && entry.is_some_and(|e| e.usable), Ordering::Relaxed);
        Self {
            cfg: cfg.clone(),
            store: store.clone(),
            inputs,
            ui,
            cmds,
            reqs,
            enabled,
            agent_id,
            label,
            available,
            yolo,
            running: None,
            busy: false,
            last_error: String::new(),
        }
    }

    async fn run(mut self) {
        // Claude mở sẵn để câu hỏi đầu tiên không phải chờ khởi động; agent ACP mở khi cần.
        if self.enabled
            && self.agent_id == AGENT_CLAUDE
            && let Err(e) = self.ensure_open().await
        {
            warn!("chưa mở được phiên {}: {e}", self.label());
        }
        self.emit_changed();
        loop {
            let label = self.label();
            tokio::select! {
                cmd = self.cmds.recv() => match cmd {
                    Some(cmd) => self.on_cmd(cmd).await,
                    None => break,
                },
                req = self.reqs.recv() => match req {
                    Some(req) => self.on_request(req).await,
                    None => break,
                },
                ev = next_agent_event(&mut self.running, &label) => match ev {
                    Some(ev) => self.on_event(ev).await,
                    None => self.clear_events(),
                },
            }
        }
        self.close().await;
    }

    async fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Send(text) => {
                if !self.enabled || !self.available.load(Ordering::Relaxed) {
                    self.emit(AgentEvt::Error("Lớp 2 đã tắt".into()));
                    return;
                }
                if let Err(e) = self.ensure_open().await {
                    self.busy = false;
                    self.emit(AgentEvt::Error(format!("Không mở được phiên {}: {e}", self.label())));
                    return;
                }
                self.busy = true;
                let result = match self.running.as_mut() {
                    Some(Running::Claude(a)) => a.send(text).await,
                    Some(Running::Acp(a)) => a.send(text).await.map(|_| None),
                    None => Err("chưa mở agent".into()),
                };
                match result {
                    Ok(notice) => {
                        if let Some(notice) = notice {
                            self.emit(AgentEvt::Notice(notice));
                        }
                    }
                    Err(e) => {
                        self.busy = false;
                        self.emit(AgentEvt::Error(format!("Gửi {} lỗi: {e}", self.label())));
                    }
                }
            }
            Cmd::Respond(id, allow) => {
                let result = match self.running.as_mut() {
                    Some(Running::Claude(a)) => a.respond(&id, allow).await,
                    Some(Running::Acp(a)) => a.respond(&id, allow).await,
                    None => Ok(()),
                };
                if let Err(e) = result {
                    tracing::debug!("trả lời quyền {id}: {e}");
                }
            }
            Cmd::Interrupt => {
                self.busy = false;
                let result = match self.running.as_mut() {
                    Some(Running::Claude(a)) => a.interrupt().await,
                    Some(Running::Acp(a)) => a.interrupt().await,
                    None => Ok(()),
                };
                if let Err(e) = result {
                    warn!("ngắt {} lỗi: {e}", self.label());
                }
            }
        }
    }

    async fn on_event(&mut self, ev: AgentEvent) {
        match ev {
            AgentEvent::Core(evt) => {
                if matches!(evt, AgentEvt::Done { .. } | AgentEvt::Error(_)) {
                    self.busy = false;
                }
                self.emit(evt);
            }
            AgentEvent::TurnFinished => self.busy = false,
        }
    }

    async fn on_request(&mut self, req: Request) {
        match req {
            Request::ListAgents(reply) => {
                let _ = reply.send(catalog(&self.cfg, self.enabled));
            }
            Request::GetAgent(reply) => {
                let _ = reply.send(self.get_agent());
            }
            Request::Options(reply) => {
                let _ = reply.send(self.agent_options().await);
            }
            Request::ListSessions(reply) => {
                let _ = reply.send(self.list_sessions().await);
            }
            Request::SetAgent(changes, reply) => {
                let _ = reply.send(self.set_agent(changes).await);
            }
        }
    }

    async fn agent_options(&mut self) -> Result<AgentOptions, AgentError> {
        if !self.enabled {
            return Err(AgentError::Failed("lớp 2 đã tắt trong cấu hình".into()));
        }
        if self.agent_id == AGENT_CLAUDE {
            return Ok(match self.running.as_ref() {
                Some(Running::Claude(a)) => a.options(),
                _ => claude::ClaudeAgent::static_options(&self.model_setting(), &self.effort_setting()),
            });
        }
        self.ensure_open().await.map_err(AgentError::Failed)?;
        Ok(self.running.as_ref().map(Running::options).unwrap_or_default())
    }

    async fn list_sessions(&mut self) -> Result<Vec<SessionEntry>, AgentError> {
        if !self.enabled {
            return Err(AgentError::Failed("lớp 2 đã tắt trong cấu hình".into()));
        }
        if self.agent_id == AGENT_CLAUDE {
            if let Some(Running::Claude(agent)) = self.running.as_ref() {
                return Ok(agent.list_sessions());
            }
            let pc = claude::proc_config(&self.cfg).map_err(|e| AgentError::Failed(format!("{e:#}")))?;
            return Ok(islet_claude::session::list_sessions(&pc.projects_dir(), 50)
                .into_iter()
                .map(|s| SessionEntry {
                    id: s.id,
                    title: s.title,
                    cwd: s.cwd.to_string_lossy().into_owned(),
                    updated_at: s.updated_at,
                })
                .collect());
        }
        self.ensure_open().await.map_err(AgentError::Failed)?;
        match self.running.as_ref() {
            Some(running) => running.list_sessions().await.map_err(AgentError::Failed),
            None => Ok(Vec::new()),
        }
    }

    async fn set_agent(&mut self, changes: AgentChanges) -> Result<AgentInfo, AgentError> {
        if !self.enabled {
            return Err(AgentError::Failed("lớp 2 đã tắt trong cấu hình".into()));
        }
        // Chỉ bật/tắt YOLO thì lưu và áp ngay, kể cả khi agent đang chạy hoặc chưa mở.
        if let Some(yolo) = changes.yolo
            && changes.agent.is_none()
            && changes.model.is_none()
            && changes.effort.is_none()
            && changes.session.is_none()
        {
            self.store.set_setting(AGENT_YOLO, &serde_json::json!(yolo)).map_err(db_error)?;
            self.yolo.store(yolo, Ordering::Relaxed);
            self.emit_changed();
            return Ok(self.get_agent());
        }
        if self.busy {
            return Err(AgentError::Busy("Đang có lượt chạy, đổi agent sau khi xong".into()));
        }
        let target = changes.agent.clone().unwrap_or_else(|| self.agent_id.clone());
        let catalog = catalog(&self.cfg, self.enabled);
        let entry = catalog
            .iter()
            .find(|e| e.id == target)
            .ok_or_else(|| AgentError::Invalid(format!("không có agent {target}")))?;
        if !entry.usable {
            return Err(AgentError::Invalid(format!("agent {target} không dùng được: {}", entry.detail)));
        }
        let switched = target != self.agent_id;

        if switched {
            let new_model = self.stored_str(&agent_model(&target)).unwrap_or_default();
            let new_effort = self.stored_str(&agent_effort(&target)).unwrap_or_default();
            let new_running = self.open_agent(&target, &new_model, &new_effort).await.map_err(AgentError::Failed)?;
            if let Err(e) = validate_options(&new_running, changes.model.as_deref(), changes.effort.as_deref()) {
                let mut new_running = new_running;
                new_running.close().await;
                return Err(e);
            }
            if let Some(mut old) = self.running.take() {
                old.close().await;
            }
            self.running = Some(new_running);
            self.agent_id = target.clone();
            self.update_label(&catalog);
            // Lưu ngay khi đã đổi: bước mở phiên dưới đây có lỗi thì agent đang chạy và agent đã lưu vẫn khớp nhau.
            self.store.set_setting(AGENT, &serde_json::json!(target)).map_err(db_error)?;
            self.last_error.clear();
            self.emit_changed();
        } else {
            self.ensure_open().await.map_err(AgentError::Failed)?;
            validate_options(self.running.as_ref().unwrap(), changes.model.as_deref(), changes.effort.as_deref())?;
        }

        if let Some(session) = changes.session.clone() {
            if session == "new" {
                self.open_new_session().await.map_err(AgentError::Failed)?;
            } else {
                let sessions = self.list_sessions().await?;
                let found = sessions
                    .into_iter()
                    .find(|s| s.id == session)
                    .ok_or_else(|| AgentError::Invalid(format!("không có phiên {session}")))?;
                self.open_session(&found).await.map_err(AgentError::Failed)?;
            }
        }

        if changes.agent.is_some() && !switched {
            self.store.set_setting(AGENT, &serde_json::json!(target)).map_err(db_error)?;
        }
        if let Some(model) = &changes.model {
            self.save_setting(&agent_model(&target), model)?;
        }
        if let Some(effort) = &changes.effort {
            self.save_setting(&agent_effort(&target), effort)?;
        }
        if let Some(yolo) = changes.yolo {
            self.store.set_setting(AGENT_YOLO, &serde_json::json!(yolo)).map_err(db_error)?;
            self.yolo.store(yolo, Ordering::Relaxed);
        }

        self.apply_model_effort(changes.model.as_deref(), changes.effort.as_deref()).await?;
        self.emit_changed();
        Ok(self.get_agent())
    }

    fn save_setting(&self, key: &str, value: &str) -> Result<(), AgentError> {
        if value.is_empty() {
            self.store.delete_setting(key).map_err(db_error)
        } else {
            self.store.set_setting(key, &serde_json::json!(value)).map_err(db_error)
        }
    }

    async fn apply_model_effort(&mut self, model: Option<&str>, effort: Option<&str>) -> Result<(), AgentError> {
        if model.is_none() && effort.is_none() {
            return Ok(());
        }
        let full_model = model.map(str::to_owned).unwrap_or_else(|| self.model_setting());
        let full_effort = effort.map(str::to_owned).unwrap_or_else(|| self.effort_setting());
        let Some(running) = self.running.as_mut() else { return Ok(()) };
        match running {
            Running::Claude(a) => {
                a.update_model_effort(&full_model, &full_effort).await.map_err(AgentError::Failed)?;
            }
            Running::Acp(a) => {
                a.set_model_effort(&full_model, &full_effort);
                // Chỉ đụng tới lựa chọn vừa đổi. Chuỗi rỗng là trả về mặc định của agent: ACP không có cách bỏ một
                // lựa chọn nên phải mở lại tiến trình. Lựa chọn không đổi thì để nguyên, kể cả khi nó đang rỗng.
                let mut reopen = false;
                for (category, value) in [("model", model), ("thought_level", effort)] {
                    match value {
                        Some("") => reopen = true,
                        Some(v) => a.set_option(category, v).await.map_err(AgentError::Failed)?,
                        None => {}
                    }
                }
                if reopen {
                    a.reopen().await.map_err(AgentError::Failed)?;
                }
            }
        }
        Ok(())
    }

    async fn open_agent(&self, id: &str, model: &str, effort: &str) -> Result<Running, String> {
        if id == AGENT_CLAUDE {
            Ok(Running::Claude(claude::ClaudeAgent::open(&self.cfg, &self.store, model, effort).await?))
        } else {
            Ok(Running::Acp(acp::AcpAgent::open(&self.cfg, id, &self.store, model, effort).await?))
        }
    }

    async fn open_new_session(&mut self) -> Result<(), String> {
        let model = self.model_setting();
        let effort = self.effort_setting();
        let id = self.agent_id.clone();
        let running = if id == AGENT_CLAUDE {
            Running::Claude(claude::ClaudeAgent::open_new(&self.cfg, &self.store, &model, &effort).await?)
        } else {
            Running::Acp(acp::AcpAgent::open_new(&self.cfg, &id, &self.store, &model, &effort).await?)
        };
        if let Some(mut old) = self.running.take() {
            old.close().await;
        }
        self.running = Some(running);
        Ok(())
    }

    async fn open_session(&mut self, entry: &SessionEntry) -> Result<(), String> {
        let model = self.model_setting();
        let effort = self.effort_setting();
        let id = self.agent_id.clone();
        let cwd = PathBuf::from(&entry.cwd);
        let running = if id == AGENT_CLAUDE {
            Running::Claude(
                claude::ClaudeAgent::open_session(
                    &self.cfg,
                    &self.store,
                    &model,
                    &effort,
                    islet_claude::SessionRef::new(entry.id.clone(), cwd),
                )
                .await?,
            )
        } else {
            Running::Acp(
                acp::AcpAgent::open_session(&self.cfg, &id, &self.store, &model, &effort, entry.id.clone(), cwd)
                    .await?,
            )
        };
        if let Some(mut old) = self.running.take() {
            old.close().await;
        }
        self.running = Some(running);
        Ok(())
    }

    async fn ensure_open(&mut self) -> Result<(), String> {
        if self.running.as_ref().is_some_and(Running::is_open) {
            return Ok(());
        }
        let model = self.model_setting();
        let effort = self.effort_setting();
        let id = self.agent_id.clone();
        match self.open_agent(&id, &model, &effort).await {
            Ok(running) => {
                self.running = Some(running);
                self.last_error.clear();
                self.emit_changed();
                Ok(())
            }
            Err(e) => {
                self.last_error = e.clone();
                self.emit_changed();
                Err(e)
            }
        }
    }

    fn get_agent(&self) -> AgentInfo {
        let pinned = self.store.pinned_session(&self.agent_id).ok().flatten();
        let running_session = self.running.as_ref().map(Running::session_id).unwrap_or_default();
        let running_cwd = self.running.as_ref().map(Running::cwd).unwrap_or_default();
        let session = pinned.as_ref().map(|p| p.id.clone()).filter(|s| !s.is_empty()).unwrap_or(running_session);
        let cwd = pinned.as_ref().map(|p| p.cwd.clone()).unwrap_or(running_cwd);
        let cwd = if cwd.as_os_str().is_empty() { expand_tilde(&self.cfg.claude.default_cwd) } else { cwd };
        AgentInfo {
            agent: self.agent_id.clone(),
            label: self.label(),
            model: self.model_setting(),
            effort: self.effort_setting(),
            session,
            cwd: cwd.to_string_lossy().into_owned(),
            ready: self.running.as_ref().is_some_and(Running::is_open),
            error: self.last_error.clone(),
            yolo: self.yolo.load(Ordering::Relaxed),
        }
    }

    fn model_setting(&self) -> String {
        self.stored_str(&agent_model(&self.agent_id)).unwrap_or_else(|| {
            if self.agent_id == AGENT_CLAUDE {
                claude::proc_config(&self.cfg).ok().and_then(|pc| pc.model).unwrap_or_default()
            } else {
                String::new()
            }
        })
    }

    fn effort_setting(&self) -> String {
        self.stored_str(&agent_effort(&self.agent_id)).unwrap_or_default()
    }

    fn stored_str(&self, key: &str) -> Option<String> {
        self.store.setting(key).ok().flatten().and_then(|v| v.as_str().map(str::to_owned))
    }

    fn label(&self) -> String {
        self.label.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn update_label(&self, catalog: &[AgentEntry]) {
        let entry = catalog.iter().find(|e| e.id == self.agent_id);
        *self.label.lock().unwrap_or_else(|e| e.into_inner()) =
            entry.map(|e| e.label.clone()).unwrap_or_else(|| self.agent_id.clone());
        self.available.store(self.enabled && entry.is_some_and(|e| e.usable), Ordering::Relaxed);
    }

    fn emit(&self, evt: AgentEvt) {
        let _ = self.inputs.send(Input::Agent(evt));
    }

    fn emit_changed(&self) {
        let _ = self.ui.send(UiMsg::AgentChanged(self.get_agent()));
    }

    fn clear_events(&mut self) {
        if let Some(running) = self.running.as_mut() {
            running.clear_events();
        }
    }

    async fn close(&mut self) {
        if let Some(mut running) = self.running.take() {
            running.close().await;
        }
    }
}

fn db_error(e: anyhow::Error) -> AgentError {
    AgentError::Failed(format!("cơ sở dữ liệu: {e:#}"))
}

fn validate_options(running: &Running, model: Option<&str>, effort: Option<&str>) -> Result<(), AgentError> {
    let options = running.options();
    if let Some(model) = model.filter(|m| !m.is_empty())
        && !options.custom_model
        && !options.models.iter().any(|(v, _)| v == model)
    {
        return Err(AgentError::Invalid(format!("model {model} không có trong lựa chọn")));
    }
    if let Some(effort) = effort.filter(|e| !e.is_empty())
        && !options.efforts.iter().any(|(v, _)| v == effort)
    {
        return Err(AgentError::Invalid(format!("effort {effort} không có trong lựa chọn")));
    }
    Ok(())
}

async fn next_agent_event(running: &mut Option<Running>, label: &str) -> Option<AgentEvent> {
    loop {
        let ev = match running {
            Some(Running::Claude(agent)) => agent.next_event().await.map(|ev| claude_event(ev, label)),
            Some(Running::Acp(agent)) => {
                let ev = agent.next_event().await;
                Some(match ev {
                    Some(ev) => {
                        if matches!(ev, islet_acp::Event::Exited { .. }) {
                            agent.mark_dead();
                        }
                        acp_event(ev, label)
                    }
                    None => None,
                })
            }
            None => std::future::pending().await,
        };
        match ev {
            Some(Some(ev)) => return Some(ev),
            Some(None) => continue,
            None => return None,
        }
    }
}

fn claude_event(ev: islet_claude::Event, label: &str) -> Option<AgentEvent> {
    use islet_claude::{Event, TurnOutcome};
    Some(match ev {
        Event::TextDelta(text) => AgentEvent::Core(AgentEvt::Delta(text)),
        Event::Thinking => AgentEvent::Core(AgentEvt::Notice("Đang suy nghĩ…".into())),
        Event::ToolUse { name, summary, .. } => AgentEvent::Core(AgentEvt::Tool { name, summary }),
        Event::PermissionRequest { request_id, tool_name, summary, .. } => AgentEvent::Core(AgentEvt::Permission {
            id: request_id,
            tool: tool_name,
            kind: String::new(),
            detail: summary,
        }),
        Event::PermissionCancelled { request_id } => AgentEvent::Core(AgentEvt::PermissionCancelled(request_id)),
        Event::TurnEnded(summary) => match summary.outcome {
            TurnOutcome::Completed => AgentEvent::Core(AgentEvt::Done { text: summary.text }),
            // Lõi đã tự huỷ lượt khi ngắt, không cần báo.
            TurnOutcome::Interrupted => AgentEvent::TurnFinished,
            TurnOutcome::Failed(e) => AgentEvent::Core(AgentEvt::Error(e)),
        },
        Event::Exited { code, stderr } => {
            tracing::debug!("stderr của {label}: {stderr}");
            AgentEvent::Core(AgentEvt::Error(format!(
                "{label} đã thoát (mã {})",
                code.map_or("?".into(), |c| c.to_string())
            )))
        }
        Event::TurnStarted | Event::ToolResult { .. } => return None,
    })
}

fn acp_event(ev: islet_acp::Event, label: &str) -> Option<AgentEvent> {
    use islet_acp::{Event, StopReason};
    Some(match ev {
        Event::TextDelta(text) => AgentEvent::Core(AgentEvt::Delta(text)),
        Event::Thinking => AgentEvent::Core(AgentEvt::Notice("Đang suy nghĩ…".into())),
        Event::ToolCall { title, kind, .. } => {
            let (name, summary) = if kind == "execute" && title.chars().count() > 50 {
                (title, "Đang chạy lệnh…".into())
            } else {
                (if title.is_empty() { kind } else { title }, String::new())
            };
            AgentEvent::Core(AgentEvt::Tool { name, summary })
        }
        Event::PermissionRequest { request_id, title, kind, detail } => {
            AgentEvent::Core(AgentEvt::Permission { id: request_id, tool: title, kind, detail })
        }
        Event::PermissionCancelled { request_id } => AgentEvent::Core(AgentEvt::PermissionCancelled(request_id)),
        Event::TurnEnded { stop, text } => match stop {
            StopReason::Cancelled => AgentEvent::TurnFinished,
            _ => AgentEvent::Core(AgentEvt::Done { text }),
        },
        Event::TurnFailed(e) => AgentEvent::Core(AgentEvt::Error(e)),
        Event::Exited { code, stderr } => {
            tracing::debug!("stderr của {label}: {stderr}");
            AgentEvent::Core(AgentEvt::Error(format!(
                "{label} đã thoát (mã {})",
                code.map_or("?".into(), |c| c.to_string())
            )))
        }
        Event::Retry { attempt, max_attempts, message } => {
            AgentEvent::Core(AgentEvt::Notice(retry_notice(label, attempt, max_attempts, &message)))
        }
        Event::TurnStarted | Event::ToolCallDone { .. } | Event::OptionsChanged(_) => return None,
    })
}

/// Câu hiện trên hòn đảo khi agent thử gọi model lại, ví dụ "omp thử lại 2/10: Couldn't connect…". Câu lỗi dài thì cắt.
fn retry_notice(label: &str, attempt: u64, max_attempts: Option<u64>, message: &str) -> String {
    const MAX_CHARS: usize = 80;
    let count = max_attempts.map_or(attempt.to_string(), |max| format!("{attempt}/{max}"));
    let message = message.trim();
    let short: String = message.chars().take(MAX_CHARS).collect();
    let short = if short.len() < message.len() { format!("{}…", short.trim_end()) } else { short };
    if short.is_empty() {
        format!("{label} thử lại {count}")
    } else {
        format!("{label} thử lại {count}: {short}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use tokio::sync::mpsc;

    use super::*;
    use crate::core::Input;
    use crate::settings::AGENT;
    use crate::store::Store;

    fn fake_acp() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/islet-acp/tests/fake_agent.py")
    }

    fn fake_claude() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/islet-claude/tests/fake_claude.py")
    }

    /// `claude` giả: chương trình thật là `python3 -I fake_claude.py --fake-projects <thư mục>`.
    fn claude_wrapper(tmp: &Path, projects: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = tmp.join("claude");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\nexec python3 -I \"{}\" --fake-projects \"{}\" \"$@\"\n",
                fake_claude().display(),
                projects.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn test_config(tmp: &Path, scenario: &str, voice_prompt: &str) -> Config {
        let projects = tmp.join("projects");
        let sessions = tmp.join("sessions");
        std::fs::create_dir_all(&projects).unwrap();
        std::fs::create_dir_all(&sessions).unwrap();
        let claude = claude_wrapper(tmp, &projects);
        let log = tmp.join("acp.log");
        let text = format!(
            r#"
            [claude]
            enabled = true
            default_cwd = "{tmp}"
            voice_prompt = "{voice_prompt}"
            [claude.process]
            bin = "{claude}"
            projects_dir = "{projects}"
            sessions_dir = "{sessions}"
            [agent]
            default = "fake"
            [agent.acp.fake]
            command = ["python3", "-I", "{acp}"]
            label = "Fake"
            [agent.acp.fake.env]
            FAKE_ACP_SCENARIO = "{scenario}"
            FAKE_ACP_LOG = "{log}"
            "#,
            tmp = tmp.display(),
            claude = claude.display(),
            projects = projects.display(),
            sessions = sessions.display(),
            acp = fake_acp().display(),
            log = log.display(),
            voice_prompt = voice_prompt,
        );
        toml::from_str(&text).unwrap()
    }

    struct H {
        _tmp: tempfile::TempDir,
        control: AgentControl,
        bridge: Box<dyn AgentPort>,
        inputs: mpsc::UnboundedReceiver<Input>,
        ui: mpsc::UnboundedReceiver<UiMsg>,
        store: Arc<Store>,
        log: PathBuf,
    }

    fn harness(scenario: &str, voice_prompt: &str) -> H {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = test_config(tmp.path(), scenario, voice_prompt);
        let log = tmp.path().join("acp.log");
        let store = Arc::new(Store::open_in_memory().unwrap());
        let (in_tx, inputs) = mpsc::unbounded_channel();
        let (ui_tx, ui) = mpsc::unbounded_channel();
        let yolo = Arc::new(AtomicBool::new(initial_yolo(&cfg, &store)));
        let (bridge, control) = start(&cfg, &store, in_tx, ui_tx, true, yolo);
        H { _tmp: tmp, control, bridge, inputs, ui, store, log }
    }

    impl H {
        async fn next_agent_input(&mut self) -> AgentEvt {
            loop {
                match tokio::time::timeout(Duration::from_secs(10), self.inputs.recv()).await {
                    Ok(Some(Input::Agent(evt))) => return evt,
                    Ok(Some(_)) => continue,
                    Ok(None) => panic!("kênh input đóng"),
                    Err(_) => panic!("hết giờ chờ sự kiện agent"),
                }
            }
        }

        async fn wait_done(&mut self) -> String {
            loop {
                match self.next_agent_input().await {
                    AgentEvt::Done { text } => return text,
                    AgentEvt::Error(e) => panic!("agent lỗi: {e}"),
                    _ => {}
                }
            }
        }

        async fn wait_permission(&mut self) -> (String, String) {
            loop {
                match self.next_agent_input().await {
                    AgentEvt::Permission { id, tool, .. } => return (id, tool),
                    AgentEvt::Error(e) => panic!("agent lỗi: {e}"),
                    _ => {}
                }
            }
        }
    }

    fn read_log(path: &Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    #[tokio::test]
    async fn list_agents_and_default() {
        let h = harness("normal", "");
        let agents = h.control.list_agents().await.unwrap();
        let ids: Vec<&str> = agents.iter().map(|a| a.id.as_str()).collect();
        assert!(ids.contains(&"claude"), "{ids:?}");
        assert!(ids.contains(&"fake"), "{ids:?}");
        let fake = agents.iter().find(|a| a.id == "fake").unwrap();
        assert!(fake.usable, "{fake:?}");
        assert!(!fake.detail.is_empty(), "{fake:?}");
        let info = h.control.get_agent().await.unwrap();
        assert_eq!(info.agent, "fake");
        assert_eq!(info.label, "Fake");
        assert!(!info.ready);
        assert!(info.session.is_empty());
    }

    #[tokio::test]
    async fn set_agent_opens_and_pins() {
        let mut h = harness("normal", "");
        let info =
            h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await.unwrap();
        assert_eq!(info.agent, "fake");
        assert!(info.ready);
        assert!(!info.session.is_empty());
        assert_eq!(h.store.setting(AGENT).unwrap().unwrap(), serde_json::json!("fake"));
        assert_eq!(h.store.pinned_session("fake").unwrap().unwrap().id, info.session);
        let messages: Vec<UiMsg> = std::iter::from_fn(|| h.ui.try_recv().ok()).collect();
        assert!(
            messages.iter().any(|m| matches!(m, UiMsg::AgentChanged(info) if info.agent == "fake" && info.ready)),
            "không có AgentChanged: {messages:?}"
        );

        let info =
            h.control.set_agent(AgentChanges { agent: Some("claude".into()), ..Default::default() }).await.unwrap();
        assert_eq!(info.agent, "claude");
        assert!(info.ready);
        assert!(!info.session.is_empty());
        assert_eq!(h.store.pinned_session("claude").unwrap().unwrap().id, info.session);
    }

    #[tokio::test]
    async fn switch_is_saved_even_if_the_chosen_session_is_missing() {
        let h = harness("normal", "");
        let err = h
            .control
            .set_agent(AgentChanges {
                agent: Some("claude".into()),
                session: Some("không-có-phiên-này".into()),
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(format!("{err:?}").contains("không có phiên"), "{err:?}");
        let info = h.control.get_agent().await.unwrap();
        assert_eq!(info.agent, "claude");
        assert_eq!(h.store.setting(AGENT).unwrap().unwrap(), serde_json::json!("claude"));
    }

    #[tokio::test]
    async fn set_agent_is_busy_during_a_turn() {
        let mut h = harness("long", "");
        h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await.unwrap();
        h.bridge.send("chạy lâu".into());
        loop {
            match h.next_agent_input().await {
                AgentEvt::Delta(_) => break,
                AgentEvt::Error(e) => panic!("{e}"),
                _ => {}
            }
        }
        let err =
            h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await.unwrap_err();
        assert!(matches!(err, AgentError::Busy(_)), "{err:?}");
        h.bridge.interrupt();
        // Lệnh ngắt và yêu cầu đổi agent đi hai kênh khác nhau: chờ bộ giám sát xử lý ngắt xong.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let info = loop {
            match h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await {
                Ok(info) => break info,
                Err(AgentError::Busy(_)) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(e) => panic!("{e:?}"),
            }
        };
        assert_eq!(info.agent, "fake");
    }

    #[test]
    fn retry_notice_is_short() {
        assert_eq!(retry_notice("omp", 2, Some(10), "mất kết nối"), "omp thử lại 2/10: mất kết nối");
        assert_eq!(retry_notice("omp", 3, None, ""), "omp thử lại 3");
        let long = retry_notice("omp", 1, Some(10), &"x".repeat(200));
        assert!(long.ends_with('…') && long.chars().count() < 110, "{long}");
    }

    #[tokio::test]
    async fn changing_only_effort_keeps_the_process() {
        let h = harness("normal", "");
        h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await.unwrap();
        let info =
            h.control.set_agent(AgentChanges { effort: Some("high".into()), ..Default::default() }).await.unwrap();
        assert_eq!(info.effort, "high");
        assert_eq!(info.model, "");
        let messages = read_log(&h.log);
        let count =
            |method: &str| messages.iter().filter(|m| m.get("method").and_then(|v| v.as_str()) == Some(method)).count();
        assert_eq!(count("initialize"), 1, "{messages:?}");
        assert_eq!(count("session/set_config_option"), 1, "{messages:?}");
    }

    #[tokio::test]
    async fn acp_model_and_effort_use_set_config_option() {
        let h = harness("normal", "");
        let info = h
            .control
            .set_agent(AgentChanges {
                agent: Some("fake".into()),
                model: Some("other-model".into()),
                effort: Some("high".into()),
                session: None,
                yolo: None,
            })
            .await
            .unwrap();
        assert_eq!(info.model, "other-model");
        assert_eq!(info.effort, "high");
        let messages = read_log(&h.log);
        let has = |config_id: &str, value: &str| {
            messages.iter().any(|m| {
                m.get("method").and_then(|v| v.as_str()) == Some("session/set_config_option")
                    && m.get("params").and_then(|p| p.get("configId")).and_then(|v| v.as_str()) == Some(config_id)
                    && m.get("params").and_then(|p| p.get("value")).and_then(|v| v.as_str()) == Some(value)
            })
        };
        assert!(has("model", "other-model"), "{messages:?}");
        assert!(has("thinking", "high"), "{messages:?}");
    }

    #[tokio::test]
    async fn voice_prompt_only_with_the_first_send() {
        let mut h = harness("normal", "DẶN");
        h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await.unwrap();
        h.bridge.send("câu một".into());
        assert_eq!(h.wait_done().await, "xin chào bạn");
        h.bridge.send("câu hai".into());
        assert_eq!(h.wait_done().await, "xin chào bạn");
        let messages = read_log(&h.log);
        let prompts: Vec<&serde_json::Value> =
            messages.iter().filter(|m| m.get("method").and_then(|v| v.as_str()) == Some("session/prompt")).collect();
        assert_eq!(prompts.len(), 2, "{messages:?}");
        let blocks = |m: &serde_json::Value| -> Vec<String> {
            m["params"]["prompt"].as_array().unwrap().iter().map(|b| b["text"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(blocks(prompts[0]), ["DẶN", "câu một"]);
        assert_eq!(blocks(prompts[1]), ["câu hai"]);
    }

    #[tokio::test]
    async fn permission_request_carries_the_agent_label() {
        let mut h = harness("permission", "");
        h.control.set_agent(AgentChanges { agent: Some("fake".into()), ..Default::default() }).await.unwrap();
        assert_eq!(h.bridge.label(), "Fake");
        h.bridge.send("tool".into());
        let (id, tool) = h.wait_permission().await;
        assert_eq!(tool, "Chạy lệnh");
        h.bridge.respond(id, true);
        assert_eq!(h.wait_done().await, "chọn allow_once");
    }
}
