//! Nối `islet-claude` vào cổng `ClaudePort` của lõi.
//!
//! Một task giữ `Client`, nhận lệnh từ lõi qua kênh, chuyển sự kiện của Claude thành `Input::Claude`.
//! Phiên được chọn theo thứ tự: phiên đã ghim trong DB, phiên trong cấu hình (`claude.initial_session`), phiên mới.
//! Phiên ghim không còn file thì tạo phiên mới và ghim nó.
//!
//! Tiến trình `claude` giữ lịch sử lúc nó mở. Phiên ghim còn được dùng ở terminal, nên trước mỗi câu hỏi task so tin
//! nhắn cuối trong file phiên với lần cuối nó thấy: khác nghĩa là nơi khác vừa thêm lượt, thì mở lại tiến trình
//! (`--resume`) để câu hỏi nối đúng sau lượt mới nhất thay vì rẽ nhánh từ lịch sử cũ.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use islet_claude::session::{find_session, last_message_uuid, locate_session_file, session_holders, session_known};
use islet_claude::{ClaudeConfig as ProcConfig, Client, Decision, Event, OpenMode, SessionRef, TurnOutcome};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::config::{Config, expand_tilde};
use crate::core::{ClaudeEvt, ClaudePort, Input};
use crate::store::Store;

enum Cmd {
    Send(String),
    Respond(String, bool),
    Interrupt,
}

/// Cổng lõi dùng. Mọi lời gọi chỉ đẩy lệnh vào kênh, không chặn lõi.
pub struct ClaudeBridge {
    tx: UnboundedSender<Cmd>,
    available: Arc<AtomicBool>,
}

impl ClaudePort for ClaudeBridge {
    fn available(&self) -> bool {
        self.available.load(Ordering::Relaxed)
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

/// Đọc cấu hình tiến trình `claude` từ mục `[claude.process]`, thêm lời dặn của Islet (`voice_prompt`).
pub fn proc_config(cfg: &Config) -> anyhow::Result<ProcConfig> {
    let mut pc: ProcConfig = toml::Value::Table(cfg.claude.process.clone()).try_into()?;
    if !cfg.claude.voice_prompt.trim().is_empty() {
        pc.extra_args.extend(["--append-system-prompt".to_owned(), cfg.claude.voice_prompt.clone()]);
    }
    Ok(pc)
}

pub fn start(cfg: &Config, store: &Arc<Store>, inputs: UnboundedSender<Input>) -> Box<dyn ClaudePort> {
    let available = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::unbounded_channel();
    match proc_config(cfg) {
        Ok(pc) if pc.resolve_program().is_some() => {
            available.store(true, Ordering::Relaxed);
            let worker = Worker {
                pc,
                cfg: cfg.clone(),
                store: store.clone(),
                inputs,
                client: None,
                events: None,
                available: available.clone(),
                session: None,
                seen: None,
            };
            tokio::spawn(worker.run(rx));
        }
        Ok(_) => tracing::warn!("không tìm thấy chương trình claude: lớp 2 tắt"),
        Err(e) => tracing::warn!("cấu hình [claude.process] sai, lớp 2 tắt: {e:#}"),
    }
    Box::new(ClaudeBridge { tx, available })
}

struct Worker {
    pc: ProcConfig,
    cfg: Config,
    store: Arc<Store>,
    inputs: UnboundedSender<Input>,
    client: Option<Client>,
    events: Option<UnboundedReceiver<Event>>,
    available: Arc<AtomicBool>,
    /// Phiên đang mở. File phiên có thể chưa có ngay khi vừa tạo, nên tìm lại mỗi lần cần.
    session: Option<SessionRef>,
    /// Tin nhắn cuối trong file phiên lúc tiến trình của mình biết lịch sử mới nhất (lúc mở, lúc xong mỗi lượt).
    seen: Option<String>,
}

impl Worker {
    async fn run(mut self, mut cmds: UnboundedReceiver<Cmd>) {
        // Mở sẵn để câu hỏi đầu tiên không phải chờ khởi động.
        if let Err(e) = self.ensure_open().await {
            tracing::warn!("chưa mở được phiên Claude: {e}");
        }
        loop {
            tokio::select! {
                cmd = cmds.recv() => match cmd {
                    Some(cmd) => self.on_cmd(cmd).await,
                    None => break,
                },
                ev = next_event(&mut self.events) => match ev {
                    Some(ev) => self.forward(ev),
                    None => self.events = None,
                },
            }
        }
        self.close().await;
    }

    async fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Send(text) => {
                if let Err(e) = self.ensure_open().await {
                    self.emit(ClaudeEvt::Error(format!("Không mở được phiên Claude: {e}")));
                    return;
                }
                if self.history_is_stale() {
                    tracing::info!("phiên có lượt mới từ nơi khác, mở lại để nạp lịch sử");
                    self.emit(ClaudeEvt::Notice("Nạp lại lịch sử phiên…".into()));
                    self.close().await;
                    if let Err(e) = self.ensure_open().await {
                        self.emit(ClaudeEvt::Error(format!("Không mở lại được phiên Claude: {e}")));
                        return;
                    }
                }
                let Some(client) = self.client.as_ref() else { return };
                let id = client.info().session.id.clone();
                let holders =
                    session_holders(&self.pc.sessions_dir(), &id, &client.pid().into_iter().collect::<Vec<_>>());
                if let Some(h) = holders.first() {
                    let where_ = match h.entrypoint.as_deref() {
                        Some("cli") => "một terminal",
                        _ => "một tiến trình Claude khác",
                    };
                    self.emit(ClaudeEvt::Notice(format!(
                        "Phiên cũng đang mở ở {where_} (pid {}): nơi đó không thấy lượt này, nói tiếp ở đó sẽ rẽ nhánh",
                        h.pid
                    )));
                }
                // Vừa ngắt lượt trước thì CLI có thể còn bận vài chục ms.
                for attempt in 0..20 {
                    match client.send(text.clone()).await {
                        Ok(()) => return,
                        Err(islet_claude::Error::Busy) if attempt < 19 => {
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                        Err(e) => {
                            self.emit(ClaudeEvt::Error(format!("Gửi Claude lỗi: {e}")));
                            return;
                        }
                    }
                }
            }
            Cmd::Respond(id, allow) => {
                if let Some(c) = &self.client {
                    let d = if allow { Decision::Allow } else { Decision::deny() };
                    if let Err(e) = c.respond(&id, d).await {
                        tracing::debug!("trả lời quyền {id}: {e}");
                    }
                }
            }
            Cmd::Interrupt => {
                if let Some(c) = &self.client
                    && let Err(e) = c.interrupt().await
                {
                    tracing::warn!("ngắt Claude lỗi: {e}");
                }
            }
        }
    }

    /// Nơi khác đã thêm lượt vào phiên sau lần cuối tiến trình của mình thấy file.
    fn history_is_stale(&self) -> bool {
        let now = self.session_file().and_then(|f| last_message_uuid(&f));
        now.is_some() && now != self.seen
    }

    fn remember_history(&mut self) {
        self.seen = self.session_file().and_then(|f| last_message_uuid(&f));
    }

    fn session_file(&self) -> Option<PathBuf> {
        locate_session_file(&self.pc.projects_dir(), self.session.as_ref()?)
    }

    async fn close(&mut self) {
        if let Some(c) = self.client.take() {
            c.shutdown().await;
        }
        self.events = None;
    }

    /// Chuyển sự kiện của Claude sang lõi.
    fn forward(&mut self, ev: Event) {
        if matches!(ev, Event::TurnEnded(_)) {
            self.remember_history();
        }
        let evt = match ev {
            Event::TextDelta(t) => ClaudeEvt::Delta(t),
            Event::Thinking => ClaudeEvt::Notice("Đang suy nghĩ…".into()),
            Event::ToolUse { name, summary, .. } => ClaudeEvt::Tool { name, summary },
            Event::PermissionRequest { request_id, tool_name, summary, .. } => {
                ClaudeEvt::Permission { id: request_id, tool: tool_name, detail: summary }
            }
            Event::PermissionCancelled { request_id } => ClaudeEvt::PermissionCancelled(request_id),
            Event::TurnEnded(s) => match s.outcome {
                TurnOutcome::Completed => {
                    tracing::info!(cost_usd = ?s.cost_usd, duration_ms = ?s.duration_ms, "Claude xong một lượt");
                    ClaudeEvt::Done { text: s.text }
                }
                // Lõi đã tự huỷ lượt khi ngắt, không cần báo.
                TurnOutcome::Interrupted => return,
                TurnOutcome::Failed(e) => ClaudeEvt::Error(e),
            },
            Event::Exited { code, stderr } => {
                tracing::debug!("stderr của claude: {stderr}");
                ClaudeEvt::Error(format!("Claude đã thoát (mã {})", code.map_or("?".into(), |c| c.to_string())))
            }
            Event::TurnStarted | Event::ToolResult { .. } => return,
        };
        self.emit(evt);
    }

    fn emit(&self, evt: ClaudeEvt) {
        let _ = self.inputs.send(Input::Claude(evt));
    }

    /// Mở tiến trình cho phiên đã ghim, hoặc tạo phiên mới và ghim nó.
    async fn ensure_open(&mut self) -> Result<(), String> {
        if self.client.is_some() {
            return Ok(());
        }
        let projects = self.pc.projects_dir();
        let pinned = self.store.pinned_session().map_err(|e| e.to_string())?;
        let candidate = match pinned {
            Some(p) => Some(SessionRef::new(p.id, p.cwd)),
            None => {
                self.cfg.claude.initial_session.as_ref().map(|s| SessionRef::new(s.id.clone(), expand_tilde(&s.cwd)))
            }
        };
        let (session, mode) = match candidate {
            Some(s) if session_known(&projects, &s) => (s, OpenMode::Resume),
            Some(s) => {
                tracing::warn!(id = %s.id, "phiên đã ghim không còn, tạo phiên mới");
                (SessionRef::generate(expand_tilde(&self.cfg.claude.default_cwd)), OpenMode::Create)
            }
            None => (SessionRef::generate(expand_tilde(&self.cfg.claude.default_cwd)), OpenMode::Create),
        };
        match Client::open(self.pc.clone(), session.clone(), mode).await {
            Ok((client, events)) => {
                self.store.pin_session(&session.id, &session.cwd).map_err(|e| e.to_string())?;
                tracing::info!(id = %session.id, created = client.info().created, "đã mở phiên Claude");
                self.client = Some(client);
                self.events = Some(events);
                self.session = Some(session.clone());
                self.remember_history();
                self.available.store(true, Ordering::Relaxed);
                Ok(())
            }
            Err(e) => Err(e.to_string()),
        }
    }
}

async fn next_event(events: &mut Option<UnboundedReceiver<Event>>) -> Option<Event> {
    match events {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

/// Phiên `id` có tồn tại không; trả cwd ghi trong file phiên nếu tìm được.
pub fn find(cfg: &Config, id: &str) -> Option<Option<std::path::PathBuf>> {
    let pc = proc_config(cfg).unwrap_or_default();
    find_session(&pc.projects_dir(), id).map(|f| f.cwd)
}

pub fn exists(cfg: &Config, id: &str, cwd: &std::path::Path) -> bool {
    let pc = proc_config(cfg).unwrap_or_default();
    session_known(&pc.projects_dir(), &SessionRef::new(id, cwd))
}
