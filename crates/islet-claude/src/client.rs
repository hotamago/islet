use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout};
use tracing::{debug, trace, warn};

use crate::config::ClaudeConfig;
use crate::error::Error;
use crate::protocol::{self, Incoming, ResultMsg};
use crate::session::{self, OpenMode, SessionRef};
use crate::summary::summarize_tool;

/// Giữ tối đa bấy nhiêu byte cuối của stderr để báo lỗi.
const STDERR_TAIL: usize = 4096;
/// Chờ tiến trình tự thoát sau khi đóng stdin.
const CLOSE_GRACE: Duration = Duration::from_secs(3);

/// Trả lời một lần xin quyền.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny { message: String },
}

impl Decision {
    /// Từ chối với câu mặc định.
    pub fn deny() -> Self {
        Decision::Deny {
            message: "Người dùng từ chối qua Islet".into(),
        }
    }
}

/// Thông tin sau khi mở tiến trình.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub session: SessionRef,
    /// `true` nếu tiến trình mở bằng `--session-id` (phiên mới).
    pub created: bool,
    pub claude_code_version: Option<String>,
    pub permission_mode: Option<String>,
}

/// Kết quả một lượt.
#[derive(Debug, Clone, PartialEq)]
pub enum TurnOutcome {
    Completed,
    /// Bị ngắt bằng [`Client::interrupt`].
    Interrupted,
    /// Lỗi API, lỗi CLI, hoặc tiến trình chết giữa lượt. Kèm mô tả.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnSummary {
    pub outcome: TurnOutcome,
    /// Câu trả lời cuối (`result` của CLI); không có thì là chữ đã chảy về trong lượt.
    pub text: String,
    /// Chi phí riêng lượt này, USD.
    pub cost_usd: Option<f64>,
    pub duration_ms: Option<u64>,
    /// Số vòng gọi model trong lượt.
    pub num_turns: Option<u32>,
    /// Số lần dùng tool bị từ chối.
    pub permission_denials: usize,
}

/// Sự kiện từ phiên Claude, theo thứ tự xảy ra.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Đã gửi câu, bắt đầu lượt.
    TurnStarted,
    /// Phần chữ Claude vừa trả thêm.
    TextDelta(String),
    /// Claude bắt đầu suy nghĩ (extended thinking).
    Thinking,
    /// Claude gọi một tool. `summary` ngắn để hiện, ví dụ `Bash: Xoá file tạm`.
    ToolUse {
        id: String,
        name: String,
        summary: String,
    },
    ToolResult {
        id: String,
        is_error: bool,
    },
    /// Claude xin quyền dùng tool; trả lời bằng [`Client::respond`].
    PermissionRequest {
        request_id: String,
        tool_name: String,
        summary: String,
        input: Value,
    },
    /// CLI rút lại một lần xin quyền (ví dụ lượt bị ngắt). Ẩn câu hỏi tương ứng.
    PermissionCancelled {
        request_id: String,
    },
    TurnEnded(TurnSummary),
    /// Tiến trình thoát ngoài ý muốn. Lần [`Client::send`] sau tự mở lại.
    Exited {
        code: Option<i32>,
        stderr: String,
    },
}

enum Cmd {
    Send(String, oneshot::Sender<Result<(), Error>>),
    Respond(String, Decision, oneshot::Sender<Result<(), Error>>),
    Interrupt(oneshot::Sender<Result<bool, Error>>),
    Shutdown(oneshot::Sender<()>),
}

/// Client giữ một tiến trình `claude` cho một phiên. Rẻ để giữ; mọi việc chạy trong một task nền.
pub struct Client {
    tx: mpsc::Sender<Cmd>,
    info: SessionInfo,
    pid: Arc<AtomicU32>,
    busy: Arc<AtomicBool>,
}

impl Client {
    /// Mở tiến trình cho `session` và bắt tay. Lỗi ở đây là lỗi thật (phiên không có, trùng id, CLI hỏng).
    pub async fn open(
        cfg: ClaudeConfig,
        session: SessionRef,
        mode: OpenMode,
    ) -> Result<(Client, mpsc::UnboundedReceiver<Event>), Error> {
        let program = cfg.resolve_program().ok_or_else(|| {
            Error::ProgramNotFound(cfg.bin.clone().unwrap_or_else(|| "claude".into()))
        })?;
        if !session::is_session_id(&session.id) {
            return Err(Error::Startup(format!(
                "id phiên không hợp lệ: {}",
                session.id
            )));
        }
        let create = match mode {
            OpenMode::Resume => false,
            OpenMode::Create => true,
            OpenMode::Auto => !session::session_known(&cfg.projects_dir(), &session),
        };
        let (proc, init) = Proc::start(&cfg, &program, &session, create).await?;
        let pid = Arc::new(AtomicU32::new(proc.pid));
        let busy = Arc::new(AtomicBool::new(false));
        let info = SessionInfo {
            session: session.clone(),
            created: create,
            claude_code_version: init.version,
            permission_mode: init.permission_mode,
        };
        let (tx, rx) = mpsc::channel(16);
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let actor = Actor {
            cfg,
            program,
            session,
            proc: Some(proc),
            turn: None,
            pending: HashMap::new(),
            events: ev_tx,
            pid: pid.clone(),
            busy: busy.clone(),
            last_total_cost: 0.0,
            idle_since: Instant::now(),
        };
        tokio::spawn(actor.run(rx));
        Ok((
            Client {
                tx,
                info,
                pid,
                busy,
            },
            ev_rx,
        ))
    }

    pub fn info(&self) -> &SessionInfo {
        &self.info
    }

    /// pid của tiến trình `claude` đang chạy (để loại trừ khi tìm tiến trình khác giữ phiên).
    pub fn pid(&self) -> Option<u32> {
        Some(self.pid.load(Ordering::Relaxed)).filter(|&p| p != 0)
    }

    /// Đang có lượt chạy.
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Relaxed)
    }

    /// Gửi một câu. Tiến trình đã đóng (rảnh lâu, chết, bị giết khi ngắt) thì mở lại bằng `--resume` trước.
    /// Đang có lượt chạy thì trả [`Error::Busy`].
    pub async fn send(&self, text: impl Into<String>) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::Send(text.into(), tx)).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Trả lời lần xin quyền `request_id`.
    pub async fn respond(&self, request_id: &str, decision: Decision) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::Respond(request_id.to_owned(), decision, tx))
            .await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Ngắt lượt đang chạy. Trả `false` nếu không có lượt nào. Kết thúc lượt đến qua [`Event::TurnEnded`] với
    /// [`TurnOutcome::Interrupted`]; CLI không xác nhận trong `interrupt_timeout` thì tiến trình bị giết.
    pub async fn interrupt(&self) -> Result<bool, Error> {
        let (tx, rx) = oneshot::channel();
        self.call(Cmd::Interrupt(tx)).await?;
        rx.await.map_err(|_| Error::Closed)?
    }

    /// Đóng tiến trình (đóng stdin, chờ, rồi giết nếu cần) và dừng client.
    pub async fn shutdown(self) {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(Cmd::Shutdown(tx)).await.is_ok() {
            let _ = rx.await;
        }
    }

    async fn call(&self, cmd: Cmd) -> Result<(), Error> {
        self.tx.send(cmd).await.map_err(|_| Error::Closed)
    }
}

struct InitInfo {
    version: Option<String>,
    permission_mode: Option<String>,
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
    async fn start(
        cfg: &ClaudeConfig,
        program: &Path,
        session: &SessionRef,
        create: bool,
    ) -> Result<(Proc, InitInfo), Error> {
        if !session.cwd.is_dir() {
            return Err(Error::Startup(format!(
                "thư mục {} không tồn tại",
                session.cwd.display()
            )));
        }
        let mut cmd = Command::new(program);
        cmd.args(build_args(cfg, session, create))
            .current_dir(&session.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Nhóm tiến trình riêng để giết được cả tool con (bash, MCP) khi cần.
            .process_group(0)
            .kill_on_drop(true);
        debug!(cwd = %session.cwd.display(), create, "chạy claude");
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
                    let cut = (cut..t.len())
                        .find(|&i| t.is_char_boundary(i))
                        .unwrap_or(t.len());
                    t.drain(..cut);
                }
            }
        });

        let mut proc = Proc {
            child,
            pid,
            stdin,
            lines,
            stderr_tail,
            stderr_task: Some(stderr_task),
        };
        match timeout(cfg.startup_timeout, proc.handshake(&session.id)).await {
            Ok(Ok(info)) => Ok((proc, info)),
            Ok(Err(e)) => {
                proc.kill().await;
                Err(e)
            }
            Err(_) => {
                proc.kill().await;
                Err(Error::StartupTimeout(cfg.startup_timeout.as_millis() as u64))
            }
        }
    }

    async fn handshake(&mut self, session_id: &str) -> Result<InitInfo, Error> {
        let req_id = format!("init-{}", uuid::Uuid::new_v4());
        self.write(&protocol::initialize(&req_id)).await?;
        loop {
            let Some(line) = self.lines.recv().await else {
                // stdout đóng trước khi bắt tay xong: đọc lý do trong stderr.
                let _ = timeout(Duration::from_secs(2), self.child.wait()).await;
                if let Some(task) = self.stderr_task.take() {
                    let _ = timeout(Duration::from_secs(1), task).await;
                }
                let tail = self.stderr();
                return Err(if tail.contains("already in use") {
                    Error::SessionExists(session_id.to_owned())
                } else {
                    Error::Startup(tail.trim().to_owned())
                });
            };
            match protocol::parse_line(&line) {
                Incoming::ControlResponse {
                    request_id,
                    ok,
                    body,
                    error,
                } if request_id == req_id => {
                    if !ok {
                        return Err(Error::Startup(
                            error.unwrap_or_else(|| "initialize bị từ chối".into()),
                        ));
                    }
                    return Ok(InitInfo {
                        version: body["claude_code_version"].as_str().map(str::to_owned),
                        permission_mode: body["current_permission_mode"]
                            .as_str()
                            .map(str::to_owned),
                    });
                }
                Incoming::Result(r) => {
                    return Err(
                        if r.startup_failure_reason.as_deref() == Some("resume_target_not_found") {
                            Error::SessionNotFound(session_id.to_owned())
                        } else {
                            Error::Startup(describe_failure(&r))
                        },
                    );
                }
                Incoming::OtherControlRequest {
                    request_id,
                    subtype,
                } => {
                    self.write(&protocol::error_response(
                        &request_id,
                        &format!("islet không hỗ trợ {subtype}"),
                    ))
                    .await?;
                }
                _ => {}
            }
        }
    }

    async fn write(&mut self, msg: &Value) -> Result<(), Error> {
        let stdin = self.stdin.as_mut().ok_or(Error::Closed)?;
        let mut line = serde_json::to_string(msg).map_err(|e| Error::Io(e.into()))?;
        trace!(target: "islet_claude::wire", "-> {}", line.trim_end());
        line.push('\n');
        stdin.write_all(line.as_bytes()).await?;
        stdin.flush().await?;
        Ok(())
    }

    fn stderr(&self) -> String {
        self.stderr_tail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn signal_group(&self, sig: libc::c_int) {
        if self.pid > 0 {
            // SAFETY: killpg chỉ gửi tín hiệu; pid là trưởng nhóm do process_group(0) tạo.
            unsafe {
                libc::killpg(self.pid as libc::pid_t, sig);
            }
        }
    }

    /// Giết cả nhóm tiến trình và chờ.
    async fn kill(&mut self) -> Option<i32> {
        self.stdin = None;
        self.signal_group(libc::SIGKILL);
        self.child.wait().await.ok().and_then(|s| s.code())
    }

    /// Đóng stdin, chờ tự thoát; quá hạn thì SIGTERM rồi SIGKILL cả nhóm.
    async fn close(&mut self) -> Option<i32> {
        self.stdin = None;
        if let Ok(Ok(status)) = timeout(CLOSE_GRACE, self.child.wait()).await {
            // Tool con có thể còn sống trong nhóm.
            self.signal_group(libc::SIGKILL);
            return status.code();
        }
        self.signal_group(libc::SIGTERM);
        if let Ok(Ok(status)) = timeout(Duration::from_secs(2), self.child.wait()).await {
            return status.code();
        }
        self.kill().await
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.signal_group(libc::SIGKILL);
        }
    }
}

fn build_args(cfg: &ClaudeConfig, session: &SessionRef, create: bool) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(cfg.permission_mode.clone());
    if let Some(model) = &cfg.model {
        args.extend(["--model".into(), model.clone()]);
    }
    args.push(if create { "--session-id" } else { "--resume" }.into());
    args.push(session.id.clone());
    args.extend(cfg.expanded_extra_args());
    args
}

fn describe_failure(r: &ResultMsg) -> String {
    if r.errors.is_empty() {
        r.subtype.clone()
    } else {
        r.errors.join("; ")
    }
}

struct Turn {
    text: String,
    interrupt_deadline: Option<Instant>,
}

struct Actor {
    cfg: ClaudeConfig,
    program: PathBuf,
    session: SessionRef,
    proc: Option<Proc>,
    turn: Option<Turn>,
    /// Các lần xin quyền đang chờ: request_id -> input gốc (gửi lại khi cho phép).
    pending: HashMap<String, Value>,
    events: mpsc::UnboundedSender<Event>,
    pid: Arc<AtomicU32>,
    busy: Arc<AtomicBool>,
    last_total_cost: f64,
    idle_since: Instant,
}

impl Actor {
    async fn run(mut self, mut rx: mpsc::Receiver<Cmd>) {
        loop {
            let interrupt_deadline = self.turn.as_ref().and_then(|t| t.interrupt_deadline);
            let idle_deadline = match (&self.proc, &self.turn, self.cfg.idle_timeout) {
                (Some(_), None, Some(idle)) if self.pending.is_empty() => {
                    Some(self.idle_since + idle)
                }
                _ => None,
            };
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(Cmd::Shutdown(done)) => {
                        self.stop().await;
                        let _ = done.send(());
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
                    None => self.on_exit().await,
                },
                _ = sleep_until(interrupt_deadline.unwrap_or_else(Instant::now)), if interrupt_deadline.is_some() => {
                    warn!("claude không xác nhận ngắt, giết tiến trình");
                    if let Some(mut p) = self.proc.take() {
                        p.kill().await;
                    }
                    self.set_proc_pid(0);
                    self.end_turn(TurnSummary {
                        outcome: TurnOutcome::Interrupted,
                        text: self.turn.as_ref().map(|t| t.text.clone()).unwrap_or_default(),
                        cost_usd: None,
                        duration_ms: None,
                        num_turns: None,
                        permission_denials: 0,
                    });
                    self.last_total_cost = 0.0;
                }
                _ = sleep_until(idle_deadline.unwrap_or_else(Instant::now)), if idle_deadline.is_some() => {
                    debug!("claude rảnh lâu, đóng tiến trình");
                    self.stop().await;
                }
            }
        }
    }

    async fn handle_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Send(text, reply) => {
                let _ = reply.send(self.send(&text).await);
            }
            Cmd::Respond(id, decision, reply) => {
                let r = match self.pending.remove(&id) {
                    None => Err(Error::UnknownRequest(id)),
                    Some(input) => match self.proc.as_mut() {
                        Some(p) => {
                            p.write(&protocol::permission_response(&id, &decision, &input))
                                .await
                        }
                        None => Err(Error::Closed),
                    },
                };
                let _ = reply.send(r);
            }
            Cmd::Interrupt(reply) => {
                let r = self.interrupt().await;
                let _ = reply.send(r);
            }
            Cmd::Shutdown(_) => unreachable!("xử lý trong run"),
        }
    }

    async fn send(&mut self, text: &str) -> Result<(), Error> {
        if self.turn.is_some() {
            return Err(Error::Busy);
        }
        if self.proc.is_none() {
            let create = !session::session_known(&self.cfg.projects_dir(), &self.session);
            let (proc, _) = Proc::start(&self.cfg, &self.program, &self.session, create).await?;
            self.set_proc_pid(proc.pid);
            self.proc = Some(proc);
            self.last_total_cost = 0.0;
        }
        let proc = self.proc.as_mut().ok_or(Error::Closed)?;
        proc.write(&protocol::user_message(text)).await?;
        self.turn = Some(Turn {
            text: String::new(),
            interrupt_deadline: None,
        });
        self.busy.store(true, Ordering::Relaxed);
        self.emit(Event::TurnStarted);
        Ok(())
    }

    async fn interrupt(&mut self) -> Result<bool, Error> {
        let Some(turn) = self.turn.as_mut() else {
            return Ok(false);
        };
        if turn.interrupt_deadline.is_some() {
            return Ok(true);
        }
        turn.interrupt_deadline = Some(Instant::now() + self.cfg.interrupt_timeout);
        if let Some(p) = self.proc.as_mut() {
            let req = format!("interrupt-{}", uuid::Uuid::new_v4());
            if let Err(e) = p.write(&protocol::interrupt(&req)).await {
                // Không ghi được: để hạn chót giết tiến trình xử lý.
                debug!("gửi ngắt thất bại: {e}");
            }
        }
        Ok(true)
    }

    async fn handle_line(&mut self, line: &str) {
        trace!(target: "islet_claude::wire", "<- {line}");
        match protocol::parse_line(line) {
            Incoming::TextDelta(t) => {
                if let Some(turn) = self.turn.as_mut() {
                    turn.text.push_str(&t);
                }
                self.emit(Event::TextDelta(t));
            }
            Incoming::ThinkingStarted => self.emit(Event::Thinking),
            Incoming::ToolUse { id, name, input } => {
                let summary = summarize_tool(&name, &input);
                self.emit(Event::ToolUse { id, name, summary });
            }
            Incoming::ToolResult { id, is_error } => self.emit(Event::ToolResult { id, is_error }),
            Incoming::PermissionRequest(p) => {
                let summary = match p
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                {
                    Some(d) => {
                        format!("{}: {d}", p.display_name.as_deref().unwrap_or(&p.tool_name))
                    }
                    None => summarize_tool(&p.tool_name, &p.input),
                };
                self.pending.insert(p.request_id.clone(), p.input.clone());
                self.emit(Event::PermissionRequest {
                    request_id: p.request_id,
                    tool_name: p.tool_name,
                    summary,
                    input: p.input,
                });
            }
            Incoming::OtherControlRequest {
                request_id,
                subtype,
            } => {
                if let Some(p) = self.proc.as_mut() {
                    let msg = format!("islet không hỗ trợ {subtype}");
                    let _ = p.write(&protocol::error_response(&request_id, &msg)).await;
                }
            }
            Incoming::ControlCancel { request_id } => {
                if self.pending.remove(&request_id).is_some() {
                    self.emit(Event::PermissionCancelled { request_id });
                }
            }
            Incoming::Result(r) => self.on_result(r),
            Incoming::ControlResponse { .. } | Incoming::Ignored => {}
        }
    }

    fn on_result(&mut self, r: ResultMsg) {
        let Some(turn) = self.turn.as_ref() else {
            return;
        };
        let interrupted = turn.interrupt_deadline.is_some()
            || r.terminal_reason
                .as_deref()
                .is_some_and(|t| t.starts_with("aborted"));
        let outcome = if interrupted {
            TurnOutcome::Interrupted
        } else if r.subtype == "success" && !r.is_error {
            TurnOutcome::Completed
        } else {
            TurnOutcome::Failed(describe_failure(&r))
        };
        let cost_usd = r.turn_cost_usd.or_else(|| {
            r.total_cost_usd
                .map(|total| (total - self.last_total_cost).max(0.0))
        });
        if let Some(total) = r.total_cost_usd {
            self.last_total_cost = total;
        }
        let text = r
            .result
            .clone()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| turn.text.clone());
        self.end_turn(TurnSummary {
            outcome,
            text,
            cost_usd,
            duration_ms: r.duration_ms,
            num_turns: r.num_turns,
            permission_denials: r.permission_denials,
        });
    }

    async fn on_exit(&mut self) {
        let Some(mut p) = self.proc.take() else {
            return;
        };
        let code = timeout(Duration::from_secs(2), p.child.wait())
            .await
            .ok()
            .and_then(|s| s.ok())
            .and_then(|s| s.code());
        p.signal_group(libc::SIGKILL);
        let stderr = p.stderr();
        self.set_proc_pid(0);
        self.last_total_cost = 0.0;
        if let Some(turn) = self.turn.as_ref() {
            let outcome = if turn.interrupt_deadline.is_some() {
                TurnOutcome::Interrupted
            } else {
                TurnOutcome::Failed(format!("claude thoát giữa lượt (mã {code:?})"))
            };
            let text = turn.text.clone();
            self.end_turn(TurnSummary {
                outcome,
                text,
                cost_usd: None,
                duration_ms: None,
                num_turns: None,
                permission_denials: 0,
            });
        }
        warn!(?code, "claude thoát ngoài ý muốn");
        self.emit(Event::Exited { code, stderr });
    }

    fn end_turn(&mut self, summary: TurnSummary) {
        self.turn = None;
        self.busy.store(false, Ordering::Relaxed);
        for request_id in std::mem::take(&mut self.pending).into_keys() {
            self.emit(Event::PermissionCancelled { request_id });
        }
        self.idle_since = Instant::now();
        self.emit(Event::TurnEnded(summary));
    }

    /// Đóng tiến trình có kiểm soát (rảnh lâu, tắt client). Lượt đang chạy coi như bị ngắt.
    async fn stop(&mut self) {
        if let Some(mut p) = self.proc.take() {
            p.close().await;
        }
        self.set_proc_pid(0);
        self.last_total_cost = 0.0;
        if let Some(turn) = self.turn.as_ref() {
            let text = turn.text.clone();
            self.end_turn(TurnSummary {
                outcome: TurnOutcome::Interrupted,
                text,
                cost_usd: None,
                duration_ms: None,
                num_turns: None,
                permission_denials: 0,
            });
        }
    }

    fn set_proc_pid(&self, pid: u32) {
        self.pid.store(pid, Ordering::Relaxed);
    }

    fn emit(&self, ev: Event) {
        let _ = self.events.send(ev);
    }
}

async fn next_line(proc: &mut Option<Proc>) -> Option<String> {
    match proc.as_mut() {
        Some(p) => p.lines.recv().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_resume_and_create() {
        let cfg = ClaudeConfig {
            model: Some("haiku".into()),
            extra_args: vec!["--system-prompt-file".into(), "/p.md".into()],
            ..Default::default()
        };
        let s = SessionRef::new("abc", "/w");
        let a = build_args(&cfg, &s, false);
        let pos = |x: &str| a.iter().position(|v| v == x).unwrap();
        assert_eq!(a[pos("--resume") + 1], "abc");
        assert_eq!(a[pos("--permission-mode") + 1], "default");
        assert_eq!(a[pos("--permission-prompt-tool") + 1], "stdio");
        assert_eq!(a[pos("--model") + 1], "haiku");
        assert_eq!(a.last().unwrap(), "/p.md");
        let a = build_args(&cfg, &s, true);
        assert!(a.contains(&"--session-id".to_string()) && !a.contains(&"--resume".to_string()));
    }
}
