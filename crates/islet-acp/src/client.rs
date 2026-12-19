use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_client_protocol_schema::v1::{
    ContentBlock, InitializeResponse, ListSessionsResponse, LoadSessionResponse, NewSessionResponse, PermissionOption,
    PermissionOptionKind, RequestPermissionRequest, ResumeSessionResponse, SessionConfigKind, SessionConfigOption,
    SessionNotification, SessionUpdate, SetSessionConfigOptionResponse, ToolCallStatus,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout};
use tracing::{debug, trace, warn};

use crate::error::Error;
use crate::protocol::{self, Incoming, RpcError};

/// Giữ tối đa bấy nhiêu byte cuối của stderr để báo khi tiến trình thoát.
const STDERR_TAIL: usize = 4096;
/// Chờ tiến trình tự thoát sau khi đóng stdin.
const CLOSE_GRACE: Duration = Duration::from_secs(3);
/// Số phiên tối đa `list_sessions` gom.
const MAX_SESSIONS: usize = 200;
/// Độ dài tối đa của `detail` trong một lần xin quyền.
const DETAIL_MAX: usize = 200;

/// Cấu hình mở một tiến trình agent ACP.
#[derive(Debug, Clone)]
pub struct AcpConfig {
    /// Chương trình và đối số, ví dụ `["omp", "acp"]`.
    pub command: Vec<String>,
    /// Biến môi trường đặt thêm cho tiến trình.
    pub env: Vec<(String, String)>,
    /// Hạn chờ bắt tay: `initialize` và mở phiên.
    pub startup_timeout: Duration,
    /// Hạn chờ phản hồi request thường (không áp cho `session/prompt`).
    pub request_timeout: Duration,
}

impl Default for AcpConfig {
    fn default() -> Self {
        AcpConfig {
            command: Vec::new(),
            env: Vec::new(),
            startup_timeout: Duration::from_secs(30),
            request_timeout: Duration::from_secs(30),
        }
    }
}

/// Cách mở phiên.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenMode {
    /// Tạo phiên mới.
    New,
    /// Mở lại phiên có sẵn theo id.
    Load(String),
}

/// Thông tin sau khi mở phiên.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub session_id: String,
    pub cwd: PathBuf,
    /// `agentInfo.name`; trống nếu agent không gửi.
    pub agent_name: String,
    /// `agentInfo.version`; trống nếu agent không gửi.
    pub agent_version: String,
}

/// Một lựa chọn cấu hình của phiên (model, mức suy nghĩ, chế độ…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    /// `"model"`, `"thought_level"`, `"mode"`…
    pub category: Option<String>,
    pub current: String,
    /// Các giá trị chọn được: (value, name).
    pub choices: Vec<(String, String)>,
}

/// Một phiên trong `session/list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: String,
    /// Trống nếu agent không gửi tiêu đề.
    pub title: String,
    pub cwd: PathBuf,
    pub updated_at: String,
}

/// Lý do agent kết thúc lượt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    Cancelled,
    MaxTokens,
    Refusal,
    Other(String),
}

/// Sự kiện từ phiên ACP, theo thứ tự xảy ra.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Đã gửi câu, bắt đầu lượt.
    TurnStarted,
    /// Phần chữ agent vừa trả thêm.
    TextDelta(String),
    /// Agent bắt đầu suy nghĩ; chỉ phát một lần mỗi lượt.
    Thinking,
    /// Agent gọi một tool.
    ToolCall { id: String, title: String, kind: String },
    /// Tool chạy xong (thành công hoặc lỗi).
    ToolCallDone { id: String, failed: bool },
    /// Agent xin quyền dùng tool; trả lời bằng [`Client::respond`].
    PermissionRequest { request_id: String, title: String, kind: String, detail: String },
    /// Câu xin quyền bị huỷ (lượt bị huỷ hoặc agent rút lại).
    PermissionCancelled { request_id: String },
    /// Bộ lựa chọn cấu hình của phiên vừa đổi.
    OptionsChanged(Vec<ConfigOption>),
    /// Agent báo đang thử gọi model lại sau lỗi, qua notification mở rộng `_<agent>/retry/start` (omp có gửi).
    /// `max_attempts` không có nếu agent không báo.
    Retry { attempt: u64, max_attempts: Option<u64>, message: String },
    /// Lượt kết thúc. `text` là mọi `TextDelta` của lượt nối lại.
    TurnEnded { stop: StopReason, text: String },
    /// `session/prompt` trả lỗi JSON-RPC.
    TurnFailed(String),
    /// Tiến trình thoát. Kèm mã và phần cuối stderr.
    Exited { code: Option<i32>, stderr: String },
}

enum Cmd {
    SetOption { category: String, value: String, reply: oneshot::Sender<Result<(), Error>> },
    ListSessions { reply: oneshot::Sender<Result<Vec<SessionSummary>, Error>> },
    Prompt { blocks: Vec<String>, reply: oneshot::Sender<Result<(), Error>> },
    Respond { request_id: String, allow: bool, reply: oneshot::Sender<Result<(), Error>> },
    Cancel { reply: oneshot::Sender<Result<(), Error>> },
    Shutdown { reply: oneshot::Sender<()> },
}

enum Pending {
    SetOption(oneshot::Sender<Result<(), Error>>),
    ListSessions { reply: oneshot::Sender<Result<Vec<SessionSummary>, Error>>, sessions: Vec<SessionSummary> },
    Prompt,
}

struct PendingPermission {
    id: Value,
    options: Vec<PermissionOption>,
}

struct Turn {
    text: String,
    thinking_sent: bool,
}

/// Client giữ một tiến trình agent ACP cho một phiên. Rẻ để giữ; mọi việc chạy trong một task nền.
pub struct Client {
    tx: mpsc::Sender<Cmd>,
    info: SessionInfo,
    options: Arc<Mutex<Vec<ConfigOption>>>,
    busy: Arc<AtomicBool>,
    pid: Arc<AtomicU32>,
}

impl Client {
    /// Mở tiến trình cho `cwd` và bắt tay. Lỗi ở đây là lỗi thật (không chạy được agent, agent không hỗ trợ
    /// `session/load`, quá hạn bắt tay).
    pub async fn open(
        cfg: AcpConfig,
        cwd: PathBuf,
        mode: OpenMode,
    ) -> Result<(Client, mpsc::UnboundedReceiver<Event>), Error> {
        let proc = Proc::start(&cfg, &cwd).await?;
        let pid = Arc::new(AtomicU32::new(proc.pid));
        let busy = Arc::new(AtomicBool::new(false));
        let options = Arc::new(Mutex::new(Vec::new()));
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let (tx, rx) = mpsc::channel(16);
        let (open_tx, open_rx) = oneshot::channel();
        let actor = Actor {
            cfg,
            cwd,
            proc: Some(proc),
            session_id: String::new(),
            turn: None,
            pending: HashMap::new(),
            deadlines: HashMap::new(),
            permissions: HashMap::new(),
            raw_options: Vec::new(),
            options: options.clone(),
            events: ev_tx,
            pid: pid.clone(),
            busy: busy.clone(),
            next_id: 1,
            replaying: false,
        };
        tokio::spawn(actor.run(rx, mode, open_tx));
        let info = open_rx.await.map_err(|_| Error::Closed)??;
        Ok((Client { tx, info, options, busy, pid }, ev_rx))
    }

    /// Thông tin phiên sau khi mở.
    pub fn info(&self) -> &SessionInfo {
        &self.info
    }

    /// Bộ lựa chọn cấu hình mới nhất.
    pub fn options(&self) -> Vec<ConfigOption> {
        self.options.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Lựa chọn cấu hình mang `category` (ví dụ `"model"`, `"thought_level"`).
    pub fn option_by_category(&self, category: &str) -> Option<ConfigOption> {
        self.options
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|o| o.category.as_deref() == Some(category))
            .cloned()
    }

    /// Đổi một lựa chọn cấu hình theo category. `value` phải nằm trong `choices`.
    pub async fn set_option(&self, category: &str, value: &str) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::SetOption { category: category.to_owned(), value: value.to_owned(), reply: tx }).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Liệt kê các phiên có sẵn, theo `nextCursor` tới khi hết hoặc đủ 200 phiên.
    pub async fn list_sessions(&self) -> Result<Vec<SessionSummary>, Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::ListSessions { reply: tx }).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Gửi một câu; mỗi chuỗi là một ContentBlock text. Trả ngay khi đã gửi; kết quả đến qua kênh [`Event`].
    /// Đang có lượt chạy thì trả [`Error::Busy`].
    pub async fn prompt(&self, blocks: Vec<String>) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::Prompt { blocks, reply: tx }).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Trả lời lần xin quyền `request_id` (id JSON-RPC của `session/request_permission`).
    pub async fn respond(&self, request_id: &str, allow: bool) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::Respond { request_id: request_id.to_owned(), allow, reply: tx }).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Huỷ lượt đang chạy: gửi `session/cancel` và trả `cancelled` cho mọi câu xin quyền đang chờ.
    pub async fn cancel(&self) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::Cancel { reply: tx }).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Đang có lượt chạy.
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Relaxed)
    }

    /// pid của tiến trình agent đang chạy.
    pub fn pid(&self) -> Option<u32> {
        Some(self.pid.load(Ordering::Relaxed)).filter(|&p| p != 0)
    }

    /// Đóng tiến trình và dừng client.
    pub async fn shutdown(self) {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(Cmd::Shutdown { reply: tx }).await.is_ok() {
            let _ = rx.await;
        }
    }

    async fn call(&self, cmd: Cmd) -> Result<(), Error> {
        self.tx.send(cmd).await.map_err(|_| Error::Closed)
    }
}

struct Proc {
    child: Child,
    pid: u32,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    stderr_tail: Arc<Mutex<String>>,
    stderr_task: Option<tokio::task::JoinHandle<()>>,
}

impl Proc {
    async fn start(cfg: &AcpConfig, cwd: &Path) -> Result<Proc, Error> {
        let (program, args) = cfg.command.split_first().ok_or_else(|| Error::Startup("command rỗng".to_owned()))?;
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Nhóm tiến trình riêng: agent chạy lệnh con (bash, tool), giết agent thì giết cả nhóm.
            .process_group(0)
            .kill_on_drop(true);
        for (key, value) in &cfg.env {
            cmd.env(key, value);
        }
        debug!(program = %program, cwd = %cwd.display(), "chạy agent ACP");
        let mut child = cmd.spawn().map_err(Error::Spawn)?;
        let pid = child.id().unwrap_or(0);
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");

        let (line_tx, lines) = mpsc::channel(256);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if line_tx.send(line).await.is_err() {
                    break;
                }
            }
        });
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        let tail = stderr_tail.clone();
        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                t.push_str(&line);
                t.push('\n');
                if t.len() > STDERR_TAIL {
                    let cut = t.len() - STDERR_TAIL;
                    let cut = (cut..t.len()).find(|&i| t.is_char_boundary(i)).unwrap_or(t.len());
                    t.drain(..cut);
                }
            }
        });

        Ok(Proc { child, pid, stdin, lines, stderr_tail, stderr_task: Some(stderr_task) })
    }

    async fn write(&mut self, msg: &Value) -> Result<(), Error> {
        let stdin = self.stdin.as_mut().ok_or(Error::Closed)?;
        let mut line = serde_json::to_string(msg).map_err(|e| Error::Protocol(e.to_string()))?;
        trace!(target: "islet_acp::wire", "-> {}", line);
        line.push('\n');
        stdin.write_all(line.as_bytes()).await?;
        stdin.flush().await?;
        Ok(())
    }

    fn stderr(&self) -> String {
        self.stderr_tail.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Đóng stdin, chờ tự thoát; quá hạn thì giết cả nhóm. Lệnh con còn sót sau khi agent tự thoát cũng bị giết.
    async fn close(&mut self) -> Option<i32> {
        self.stdin = None;
        let code = match timeout(CLOSE_GRACE, self.child.wait()).await {
            Ok(Ok(status)) => status.code(),
            _ => {
                self.signal_group(libc::SIGKILL);
                self.child.wait().await.ok().and_then(|s| s.code())
            }
        };
        self.signal_group(libc::SIGKILL);
        code
    }

    /// Giết cả nhóm tiến trình và chờ.
    async fn kill(&mut self) -> Option<i32> {
        self.stdin = None;
        self.signal_group(libc::SIGKILL);
        let _ = self.child.kill().await;
        self.child.wait().await.ok().and_then(|s| s.code())
    }

    fn signal_group(&self, sig: libc::c_int) {
        if self.pid > 0 {
            // SAFETY: killpg chỉ gửi tín hiệu; pid là trưởng nhóm do process_group(0) tạo.
            unsafe {
                libc::killpg(self.pid as libc::pid_t, sig);
            }
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        self.signal_group(libc::SIGKILL);
    }
}

struct Actor {
    cfg: AcpConfig,
    cwd: PathBuf,
    proc: Option<Proc>,
    session_id: String,
    turn: Option<Turn>,
    pending: HashMap<u64, Pending>,
    deadlines: HashMap<u64, Instant>,
    permissions: HashMap<String, PendingPermission>,
    raw_options: Vec<SessionConfigOption>,
    options: Arc<Mutex<Vec<ConfigOption>>>,
    events: mpsc::UnboundedSender<Event>,
    pid: Arc<AtomicU32>,
    busy: Arc<AtomicBool>,
    next_id: u64,
    replaying: bool,
}

impl Actor {
    async fn run(
        mut self,
        mut rx: mpsc::Receiver<Cmd>,
        mode: OpenMode,
        open_tx: oneshot::Sender<Result<SessionInfo, Error>>,
    ) {
        let result = timeout(self.cfg.startup_timeout, self.handshake(mode)).await;
        let info = match result {
            Ok(Ok(info)) => info,
            Ok(Err(e)) => {
                self.kill().await;
                let _ = open_tx.send(Err(e));
                return;
            }
            Err(_) => {
                self.kill().await;
                let ms = self.cfg.startup_timeout.as_millis() as u64;
                let _ = open_tx.send(Err(Error::Startup(format!("quá hạn bắt tay {ms} ms"))));
                return;
            }
        };
        self.session_id = info.session_id.clone();
        if open_tx.send(Ok(info)).is_err() {
            self.stop().await;
            return;
        }
        loop {
            let next_deadline = self.deadlines.values().min().copied();
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(Cmd::Shutdown { reply }) => {
                        self.stop().await;
                        let _ = reply.send(());
                        return;
                    }
                    Some(cmd) => self.handle_cmd(cmd).await,
                    None => {
                        self.stop().await;
                        return;
                    }
                },
                line = next_line(&mut self.proc) => match line {
                    Some(line) => self.handle_line(&line).await,
                    None => {
                        self.on_exit().await;
                        return;
                    }
                },
                _ = sleep_until(next_deadline.unwrap_or_else(Instant::now)), if next_deadline.is_some() => {
                    self.expire_deadlines();
                }
            }
        }
    }

    async fn handshake(&mut self, mode: OpenMode) -> Result<SessionInfo, Error> {
        let init: InitializeResponse = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": {"readTextFile": false, "writeTextFile": false},
                        "terminal": false,
                    },
                    "clientInfo": {"name": "islet", "version": env!("CARGO_PKG_VERSION")},
                }),
            )
            .await?;
        let caps = &init.agent_capabilities;
        let (session_id, config_options) = match mode {
            OpenMode::New => {
                let response: NewSessionResponse =
                    self.request("session/new", json!({"cwd": self.cwd, "mcpServers": []})).await?;
                (response.session_id.0.to_string(), response.config_options.unwrap_or_default())
            }
            OpenMode::Load(id) => {
                if caps.session_capabilities.resume.is_some() {
                    self.replaying = true;
                    let response: ResumeSessionResponse = self
                        .request("session/resume", json!({"sessionId": id, "cwd": self.cwd, "mcpServers": []}))
                        .await?;
                    self.replaying = false;
                    (id, response.config_options.unwrap_or_default())
                } else if caps.load_session {
                    self.replaying = true;
                    let response: LoadSessionResponse = self
                        .request("session/load", json!({"sessionId": id, "cwd": self.cwd, "mcpServers": []}))
                        .await?;
                    self.replaying = false;
                    (id, response.config_options.unwrap_or_default())
                } else {
                    return Err(Error::Startup("agent không hỗ trợ session/load hay session/resume".to_owned()));
                }
            }
        };
        self.set_options(config_options);
        let agent_name = init.agent_info.as_ref().map(|i| i.name.clone()).unwrap_or_default();
        let agent_version = init.agent_info.as_ref().map(|i| i.version.clone()).unwrap_or_default();
        Ok(SessionInfo { session_id, cwd: self.cwd.clone(), agent_name, agent_version })
    }

    async fn request<T: serde::de::DeserializeOwned>(&mut self, method: &str, params: Value) -> Result<T, Error> {
        let id = self.take_id();
        self.write(&protocol::request(id, method, params)).await?;
        loop {
            let Some(line) = next_line(&mut self.proc).await else {
                self.wait_stderr().await;
                return Err(Error::Startup(self.stderr()));
            };
            match protocol::parse_line(&line) {
                Incoming::Response { id: rid, result } if rid == id => {
                    let value = result.map_err(|e| Error::Rpc { code: e.code, message: e.message })?;
                    return serde_json::from_value(value).map_err(|e| Error::Protocol(format!("{method}: {e}")));
                }
                incoming => self.handle_incoming(incoming).await,
            }
        }
    }

    async fn handle_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::SetOption { category, value, reply } => self.set_option(&category, &value, reply).await,
            Cmd::ListSessions { reply } => self.list_sessions(reply).await,
            Cmd::Prompt { blocks, reply } => self.prompt(blocks, reply).await,
            Cmd::Respond { request_id, allow, reply } => self.respond(&request_id, allow, reply).await,
            Cmd::Cancel { reply } => self.cancel(reply).await,
            Cmd::Shutdown { .. } => unreachable!("xử lý trong run"),
        }
    }

    async fn set_option(&mut self, category: &str, value: &str, reply: oneshot::Sender<Result<(), Error>>) {
        let option = self.options_snapshot().into_iter().find(|o| o.category.as_deref() == Some(category));
        let Some(option) = option else {
            let _ = reply.send(Err(Error::InvalidOption(format!("không có lựa chọn {category}"))));
            return;
        };
        if !option.choices.iter().any(|(v, _)| v == value) {
            let _ = reply.send(Err(Error::InvalidOption(format!("không có giá trị {value} cho {category}"))));
            return;
        }
        let boolean = self
            .raw_options
            .iter()
            .find(|o| o.id.0.as_ref() == option.id)
            .is_some_and(|o| matches!(o.kind, SessionConfigKind::Boolean(_)));
        let params = if boolean {
            json!({"sessionId": self.session_id, "configId": option.id, "type": "boolean", "value": value == "true"})
        } else {
            json!({"sessionId": self.session_id, "configId": option.id, "value": value})
        };
        let id = self.take_id();
        if let Err(e) = self.write(&protocol::request(id, "session/set_config_option", params)).await {
            let _ = reply.send(Err(e));
            return;
        }
        self.pending.insert(id, Pending::SetOption(reply));
        self.deadlines.insert(id, Instant::now() + self.cfg.request_timeout);
    }

    async fn list_sessions(&mut self, reply: oneshot::Sender<Result<Vec<SessionSummary>, Error>>) {
        let id = self.take_id();
        if let Err(e) = self.write(&protocol::request(id, "session/list", json!({}))).await {
            let _ = reply.send(Err(e));
            return;
        }
        self.pending.insert(id, Pending::ListSessions { reply, sessions: Vec::new() });
        self.deadlines.insert(id, Instant::now() + self.cfg.request_timeout);
    }

    async fn prompt(&mut self, blocks: Vec<String>, reply: oneshot::Sender<Result<(), Error>>) {
        if self.turn.is_some() {
            let _ = reply.send(Err(Error::Busy));
            return;
        }
        let prompt: Vec<Value> = blocks.into_iter().map(|text| json!({"type": "text", "text": text})).collect();
        let id = self.take_id();
        let params = json!({"sessionId": self.session_id, "prompt": prompt});
        if let Err(e) = self.write(&protocol::request(id, "session/prompt", params)).await {
            let _ = reply.send(Err(e));
            return;
        }
        self.pending.insert(id, Pending::Prompt);
        self.turn = Some(Turn { text: String::new(), thinking_sent: false });
        self.busy.store(true, Ordering::Relaxed);
        self.emit(Event::TurnStarted);
        let _ = reply.send(Ok(()));
    }

    async fn respond(&mut self, request_id: &str, allow: bool, reply: oneshot::Sender<Result<(), Error>>) {
        let Some(pending) = self.permissions.remove(request_id) else {
            let _ = reply.send(Err(Error::UnknownRequest(request_id.to_owned())));
            return;
        };
        let outcome = match choose_option(&pending.options, allow) {
            Some(option) => json!({"outcome": {"outcome": "selected", "optionId": option.option_id.0}}),
            None => json!({"outcome": {"outcome": "cancelled"}}),
        };
        let result = self.write(&protocol::response(&pending.id, outcome)).await;
        let _ = reply.send(result);
    }

    async fn cancel(&mut self, reply: oneshot::Sender<Result<(), Error>>) {
        let result = self.write(&protocol::notification("session/cancel", json!({"sessionId": self.session_id}))).await;
        self.cancel_permissions().await;
        let _ = reply.send(result);
    }

    async fn handle_line(&mut self, line: &str) {
        trace!(target: "islet_acp::wire", "<- {line}");
        self.handle_incoming(protocol::parse_line(line)).await;
    }

    async fn handle_incoming(&mut self, incoming: Incoming) {
        match incoming {
            Incoming::Notification { method, params } => self.handle_notification(&method, params),
            Incoming::Request { id, method, params } => self.handle_request(id, &method, params).await,
            Incoming::Response { id, result } => self.handle_response(id, result).await,
            Incoming::Ignored => {}
        }
    }

    fn handle_notification(&mut self, method: &str, params: Value) {
        if self.replaying {
            return;
        }
        if method.starts_with('_') && method.ends_with("/retry/start") {
            self.handle_retry(&params);
            return;
        }
        if method != "session/update" {
            debug!(method, "bỏ qua notification");
            return;
        }
        let notification: SessionNotification = match serde_json::from_value(params) {
            Ok(notification) => notification,
            Err(e) => {
                debug!("session/update không đọc được: {e}");
                return;
            }
        };
        self.handle_update(notification.update);
    }

    fn handle_update(&mut self, update: SessionUpdate) {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => {
                if let ContentBlock::Text(text) = chunk.content {
                    if let Some(turn) = self.turn.as_mut() {
                        turn.text.push_str(&text.text);
                    }
                    self.emit(Event::TextDelta(text.text));
                }
            }
            SessionUpdate::AgentThoughtChunk(_) => {
                let first = match self.turn.as_mut() {
                    Some(turn) if !turn.thinking_sent => {
                        turn.thinking_sent = true;
                        true
                    }
                    _ => false,
                };
                if first {
                    self.emit(Event::Thinking);
                }
            }
            SessionUpdate::ToolCall(call) => {
                self.emit(Event::ToolCall {
                    id: call.tool_call_id.0.to_string(),
                    title: call.title,
                    kind: protocol::tool_kind(&call.kind),
                });
            }
            SessionUpdate::ToolCallUpdate(update) => {
                if let Some(status) = update.fields.status {
                    let id = update.tool_call_id.0.to_string();
                    match status {
                        ToolCallStatus::Completed => self.emit(Event::ToolCallDone { id, failed: false }),
                        ToolCallStatus::Failed => self.emit(Event::ToolCallDone { id, failed: true }),
                        _ => {}
                    }
                }
            }
            SessionUpdate::ConfigOptionUpdate(update) => {
                self.set_options(update.config_options);
                self.emit(Event::OptionsChanged(self.options_snapshot()));
            }
            _ => {}
        }
    }

    async fn handle_request(&mut self, id: Value, method: &str, params: Value) {
        if method != "session/request_permission" {
            let message = format!("islet không hỗ trợ {method}");
            if let Err(e) = self.write(&protocol::error_response(&id, -32601, &message)).await {
                debug!("gửi lỗi -32601 thất bại: {e}");
            }
            return;
        }
        let request: RequestPermissionRequest = match serde_json::from_value(params) {
            Ok(request) => request,
            Err(e) => {
                debug!("session/request_permission không đọc được: {e}");
                let _ = self.write(&protocol::error_response(&id, -32602, "params không hợp lệ")).await;
                return;
            }
        };
        let request_id = id_to_string(&id);
        let kind = request.tool_call.fields.kind.as_ref().map(protocol::tool_kind).unwrap_or_default();
        let title = request
            .tool_call
            .fields
            .title
            .clone()
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| if kind.is_empty() { "other".to_owned() } else { kind.clone() });
        let detail = detail_of(request.tool_call.fields.raw_input.as_ref());
        self.permissions.insert(request_id.clone(), PendingPermission { id, options: request.options });
        self.emit(Event::PermissionRequest { request_id, title, kind, detail });
    }

    async fn handle_response(&mut self, id: u64, result: Result<Value, RpcError>) {
        self.deadlines.remove(&id);
        let Some(pending) = self.pending.remove(&id) else {
            debug!(id, "bỏ qua phản hồi không chờ");
            return;
        };
        match pending {
            Pending::SetOption(reply) => match result {
                Ok(value) => match serde_json::from_value::<SetSessionConfigOptionResponse>(value) {
                    Ok(response) => {
                        self.set_options(response.config_options);
                        let _ = reply.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(Error::Protocol(format!("session/set_config_option: {e}"))));
                    }
                },
                Err(e) => {
                    let _ = reply.send(Err(Error::Rpc { code: e.code, message: e.message }));
                }
            },
            Pending::ListSessions { reply, mut sessions } => match result {
                Ok(value) => match serde_json::from_value::<ListSessionsResponse>(value) {
                    Ok(response) => {
                        sessions.extend(response.sessions.iter().map(protocol::session_summary));
                        sessions.truncate(MAX_SESSIONS);
                        if sessions.len() < MAX_SESSIONS
                            && let Some(cursor) = response.next_cursor
                        {
                            let id = self.take_id();
                            let params = json!({"cursor": cursor});
                            if let Err(e) = self.write(&protocol::request(id, "session/list", params)).await {
                                let _ = reply.send(Err(e));
                                return;
                            }
                            self.pending.insert(id, Pending::ListSessions { reply, sessions });
                            self.deadlines.insert(id, Instant::now() + self.cfg.request_timeout);
                            return;
                        }
                        let _ = reply.send(Ok(sessions));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(Error::Protocol(format!("session/list: {e}"))));
                    }
                },
                Err(e) => {
                    let _ = reply.send(Err(Error::Rpc { code: e.code, message: e.message }));
                }
            },
            Pending::Prompt => {
                let turn = self.turn.take();
                self.busy.store(false, Ordering::Relaxed);
                self.cancel_permissions().await;
                match result {
                    Ok(value) => {
                        let stop = value
                            .get("stopReason")
                            .and_then(Value::as_str)
                            .map(stop_reason)
                            .unwrap_or_else(|| StopReason::Other("unknown".to_owned()));
                        let text = turn.map(|turn| turn.text).unwrap_or_default();
                        self.emit(Event::TurnEnded { stop, text });
                    }
                    Err(e) => {
                        self.emit(Event::TurnFailed(format!("{} (mã {})", e.message, e.code)));
                    }
                }
            }
        }
    }

    fn expire_deadlines(&mut self) {
        let now = Instant::now();
        let expired: Vec<u64> =
            self.deadlines.iter().filter(|&(_, &deadline)| deadline <= now).map(|(&id, _)| id).collect();
        for id in expired {
            self.deadlines.remove(&id);
            if let Some(pending) = self.pending.remove(&id) {
                let ms = self.cfg.request_timeout.as_millis() as u64;
                match pending {
                    Pending::SetOption(reply) => {
                        let _ = reply.send(Err(Error::Timeout(ms)));
                    }
                    Pending::ListSessions { reply, .. } => {
                        let _ = reply.send(Err(Error::Timeout(ms)));
                    }
                    Pending::Prompt => {}
                }
            }
        }
    }

    async fn on_exit(&mut self) {
        let Some(mut proc) = self.proc.take() else {
            return;
        };
        let code =
            timeout(Duration::from_secs(2), proc.child.wait()).await.ok().and_then(|s| s.ok()).and_then(|s| s.code());
        if let Some(task) = proc.stderr_task.take() {
            let _ = timeout(Duration::from_secs(1), task).await;
        }
        let stderr = proc.stderr();
        self.set_pid(0);
        self.cancel_permissions().await;
        if self.turn.take().is_some() {
            self.busy.store(false, Ordering::Relaxed);
            self.emit(Event::TurnFailed(format!("agent ACP thoát giữa lượt (mã {code:?})")));
        }
        for (_, pending) in std::mem::take(&mut self.pending) {
            match pending {
                Pending::SetOption(reply) => {
                    let _ = reply.send(Err(Error::Closed));
                }
                Pending::ListSessions { reply, .. } => {
                    let _ = reply.send(Err(Error::Closed));
                }
                Pending::Prompt => {}
            }
        }
        self.deadlines.clear();
        warn!(?code, "agent ACP thoát");
        self.emit(Event::Exited { code, stderr });
    }

    async fn cancel_permissions(&mut self) {
        for (request_id, pending) in std::mem::take(&mut self.permissions) {
            let message = protocol::response(&pending.id, json!({"outcome": {"outcome": "cancelled"}}));
            if let Err(e) = self.write(&message).await {
                debug!("gửi cancelled thất bại: {e}");
            }
            self.emit(Event::PermissionCancelled { request_id });
        }
    }

    async fn kill(&mut self) {
        if let Some(mut proc) = self.proc.take() {
            proc.kill().await;
        }
        self.set_pid(0);
    }

    async fn stop(&mut self) {
        if let Some(mut proc) = self.proc.take() {
            proc.close().await;
        }
        self.set_pid(0);
    }

    async fn write(&mut self, msg: &Value) -> Result<(), Error> {
        self.proc.as_mut().ok_or(Error::Closed)?.write(msg).await
    }

    /// Chờ task đọc stderr đọc nốt phần còn lại trước khi lấy đuôi.
    async fn wait_stderr(&mut self) {
        if let Some(proc) = self.proc.as_mut()
            && let Some(task) = proc.stderr_task.take()
        {
            let _ = timeout(Duration::from_secs(1), task).await;
        }
    }

    fn stderr(&self) -> String {
        self.proc.as_ref().map(Proc::stderr).unwrap_or_default()
    }

    fn set_options(&mut self, raw: Vec<SessionConfigOption>) {
        let converted: Vec<ConfigOption> = raw.iter().map(protocol::config_option).collect();
        *self.options.lock().unwrap_or_else(|e| e.into_inner()) = converted;
        self.raw_options = raw;
    }

    fn options_snapshot(&self) -> Vec<ConfigOption> {
        self.options.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_pid(&self, pid: u32) {
        self.pid.store(pid, Ordering::Relaxed);
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// `_<agent>/retry/start`: `{sessionId, attempt, maxAttempts, errorMessage}` (dạng omp gửi). Của phiên khác thì bỏ.
    fn handle_retry(&mut self, params: &Value) {
        if params.get("sessionId").and_then(Value::as_str).is_some_and(|id| id != self.session_id) {
            return;
        }
        let attempt = params.get("attempt").and_then(Value::as_u64).unwrap_or(0);
        let max_attempts = params.get("maxAttempts").and_then(Value::as_u64);
        let message = params.get("errorMessage").and_then(Value::as_str).unwrap_or_default().to_owned();
        self.emit(Event::Retry { attempt, max_attempts, message });
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
    }
}

async fn next_line(proc: &mut Option<Proc>) -> Option<String> {
    match proc.as_mut() {
        Some(proc) => proc.lines.recv().await,
        None => std::future::pending().await,
    }
}

fn id_to_string(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Null => "null".to_owned(),
        other => other.to_string(),
    }
}

fn detail_of(raw: Option<&Value>) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    let text = if let Some(obj) = raw.as_object() {
        ["command", "cmd", "file_path", "path", "url", "query", "pattern", "description"]
            .into_iter()
            .find_map(|k| obj.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()))
            .map(str::to_owned)
            .unwrap_or_else(|| serde_json::to_string(raw).unwrap_or_default())
    } else {
        serde_json::to_string(raw).unwrap_or_default()
    };
    if text.chars().count() <= DETAIL_MAX { text } else { text.chars().take(DETAIL_MAX).collect() }
}

fn choose_option(options: &[PermissionOption], allow: bool) -> Option<&PermissionOption> {
    let (preferred, fallback) = if allow {
        (PermissionOptionKind::AllowOnce, PermissionOptionKind::AllowAlways)
    } else {
        (PermissionOptionKind::RejectOnce, PermissionOptionKind::RejectAlways)
    };
    options.iter().find(|o| o.kind == preferred).or_else(|| options.iter().find(|o| o.kind == fallback))
}

fn stop_reason(raw: &str) -> StopReason {
    match raw {
        "end_turn" => StopReason::EndTurn,
        "cancelled" => StopReason::Cancelled,
        "max_tokens" => StopReason::MaxTokens,
        "refusal" => StopReason::Refusal,
        other => StopReason::Other(other.to_owned()),
    }
}
