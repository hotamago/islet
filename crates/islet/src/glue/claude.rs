//! Agent Claude Code của lớp 2: giữ tiến trình `claude` stream-json cho phiên đã ghim.
//!
//! `ClaudeAgent` là một loại agent của bộ giám sát (`glue/agent.rs`). Phiên được chọn theo thứ tự: phiên đã ghim trong
//! DB, phiên trong cấu hình (`claude.initial_session`), phiên mới. Phiên ghim không còn file thì tạo phiên mới và ghim
//! nó.
//!
//! Tiến trình `claude` giữ lịch sử lúc nó mở. Phiên ghim còn được dùng ở terminal, nên trước mỗi câu hỏi agent so tin
//! nhắn cuối trong file phiên với lần cuối nó thấy: khác nghĩa là nơi khác vừa thêm lượt, thì mở lại tiến trình
//! (`--resume`) để câu hỏi nối đúng sau lượt mới nhất thay vì rẽ nhánh từ lịch sử cũ.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use islet_claude::session::{find_session, last_message_uuid, locate_session_file, session_holders, session_known};
use islet_claude::{ClaudeConfig as ProcConfig, Client, Decision, Event, OpenMode, SessionRef};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::config::{Config, expand_tilde};
use crate::settings::AGENT_CLAUDE;
use crate::store::Store;

use super::agent::{AgentOptions, SessionEntry};

/// Đọc cấu hình tiến trình `claude` từ mục `[claude.process]`, thêm lời dặn của Islet (`voice_prompt`).
pub fn proc_config(cfg: &Config) -> anyhow::Result<ProcConfig> {
    let mut pc: ProcConfig = toml::Value::Table(cfg.claude.process.clone()).try_into()?;
    if !cfg.claude.voice_prompt.trim().is_empty() {
        pc.extra_args.extend(["--append-system-prompt".to_owned(), cfg.claude.voice_prompt.clone()]);
    }
    Ok(pc)
}

/// Cấu hình tiến trình với model và effort của agent đè lên `[claude.process]`.
fn build_pc(cfg: &Config, model: &str, effort: &str) -> Result<ProcConfig, String> {
    let mut pc = proc_config(cfg).map_err(|e| format!("{e:#}"))?;
    if !model.is_empty() {
        pc.model = Some(model.to_owned());
    }
    if !effort.is_empty() {
        pc.extra_args.extend(["--effort".to_owned(), effort.to_owned()]);
    }
    Ok(pc)
}

/// Một tiến trình Claude Code đang giữ một phiên.
pub struct ClaudeAgent {
    cfg: Config,
    store: Arc<Store>,
    model: String,
    effort: String,
    pc: ProcConfig,
    client: Option<Client>,
    events: Option<UnboundedReceiver<Event>>,
    /// Phiên đang mở. File phiên có thể chưa có ngay khi vừa tạo, nên tìm lại mỗi lần cần.
    session: Option<SessionRef>,
    /// Tin nhắn cuối trong file phiên lúc tiến trình của mình biết lịch sử mới nhất (lúc mở, lúc xong mỗi lượt).
    seen: Option<String>,
}

impl ClaudeAgent {
    /// Mở phiên đã ghim, phiên trong cấu hình, hoặc phiên mới.
    pub async fn open(cfg: &Config, store: &Arc<Store>, model: &str, effort: &str) -> Result<Self, String> {
        let mut agent = Self::new(cfg, store, model, effort)?;
        agent.ensure_open().await?;
        Ok(agent)
    }

    /// Mở một phiên mới trong `default_cwd` và ghim nó.
    pub async fn open_new(cfg: &Config, store: &Arc<Store>, model: &str, effort: &str) -> Result<Self, String> {
        let mut agent = Self::new(cfg, store, model, effort)?;
        let session = SessionRef::generate(expand_tilde(&cfg.claude.default_cwd));
        agent.open_with(session, OpenMode::Create).await?;
        Ok(agent)
    }

    /// Mở lại một phiên có sẵn và ghim nó.
    pub async fn open_session(
        cfg: &Config,
        store: &Arc<Store>,
        model: &str,
        effort: &str,
        session: SessionRef,
    ) -> Result<Self, String> {
        let mut agent = Self::new(cfg, store, model, effort)?;
        agent.open_with(session, OpenMode::Resume).await?;
        Ok(agent)
    }

    fn new(cfg: &Config, store: &Arc<Store>, model: &str, effort: &str) -> Result<Self, String> {
        Ok(Self {
            cfg: cfg.clone(),
            store: store.clone(),
            model: model.to_owned(),
            effort: effort.to_owned(),
            pc: build_pc(cfg, model, effort)?,
            client: None,
            events: None,
            session: None,
            seen: None,
        })
    }

    /// Lựa chọn model và effort của Claude Code (tên tắt `claude --help` nêu).
    pub fn static_options(model: &str, effort: &str) -> AgentOptions {
        AgentOptions {
            models: vec![
                ("fable".into(), "Fable".into()),
                ("opus".into(), "Opus".into()),
                ("sonnet".into(), "Sonnet".into()),
            ],
            efforts: vec![
                ("low".into(), "Low".into()),
                ("medium".into(), "Medium".into()),
                ("high".into(), "High".into()),
                ("xhigh".into(), "XHigh".into()),
                ("max".into(), "Max".into()),
            ],
            model: model.to_owned(),
            effort: effort.to_owned(),
            custom_model: true,
        }
    }

    pub fn options(&self) -> AgentOptions {
        Self::static_options(&self.model, &self.effort)
    }

    pub fn is_open(&self) -> bool {
        self.client.is_some()
    }

    pub fn session_id(&self) -> String {
        self.session.as_ref().map(|s| s.id.clone()).unwrap_or_default()
    }

    pub fn cwd(&self) -> PathBuf {
        self.session.as_ref().map(|s| s.cwd.clone()).unwrap_or_default()
    }

    /// Gửi một câu. Trả `Some(câu báo)` khi cần hiện cảnh báo trước câu trả lời.
    pub async fn send(&mut self, text: String) -> Result<Option<String>, String> {
        self.ensure_open().await?;
        let mut notice = None;
        if self.history_is_stale() {
            tracing::info!("phiên có lượt mới từ nơi khác, mở lại để nạp lịch sử");
            notice = Some("Nạp lại lịch sử phiên…".into());
            self.close().await;
            self.ensure_open().await?;
        }
        let Some(client) = self.client.as_ref() else { return Err("chưa mở phiên".into()) };
        let id = client.info().session.id.clone();
        let holders = session_holders(&self.pc.sessions_dir(), &id, &client.pid().into_iter().collect::<Vec<_>>());
        if let Some(h) = holders.first() {
            let where_ = match h.entrypoint.as_deref() {
                Some("cli") => "một terminal",
                _ => "một tiến trình Claude khác",
            };
            notice = Some(format!(
                "Phiên cũng đang mở ở {where_} (pid {}): nơi đó không thấy lượt này, nói tiếp ở đó sẽ rẽ nhánh",
                h.pid
            ));
        }
        // Vừa ngắt lượt trước thì CLI có thể còn bận vài chục ms.
        for attempt in 0..20 {
            match client.send(text.clone()).await {
                Ok(()) => return Ok(notice),
                Err(islet_claude::Error::Busy) if attempt < 19 => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("agent bận".into())
    }

    pub async fn respond(&mut self, id: &str, allow: bool) -> Result<(), String> {
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        let decision = if allow { Decision::Allow } else { Decision::deny() };
        client.respond(id, decision).await.map_err(|e| e.to_string())
    }

    pub async fn interrupt(&mut self) -> Result<(), String> {
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        client.interrupt().await.map(|_| ()).map_err(|e| e.to_string())
    }

    /// Sự kiện kế tiếp của Claude; `None` khi kênh sự kiện đóng.
    pub async fn next_event(&mut self) -> Option<Event> {
        let events = self.events.as_mut()?;
        let ev = events.recv().await?;
        if matches!(ev, Event::TurnEnded(_)) {
            self.remember_history();
        }
        Some(ev)
    }

    pub async fn close(&mut self) {
        if let Some(c) = self.client.take() {
            c.shutdown().await;
        }
        self.events = None;
    }

    /// Kênh sự kiện đóng (tiến trình đã dừng hẳn): lần gửi sau mở lại.
    pub fn clear_events(&mut self) {
        self.events = None;
        self.client = None;
    }

    /// Đổi model hay effort: đóng tiến trình, lần mở sau dùng `--resume`.
    pub async fn update_model_effort(&mut self, model: &str, effort: &str) -> Result<(), String> {
        self.model = model.to_owned();
        self.effort = effort.to_owned();
        self.pc = build_pc(&self.cfg, model, effort)?;
        self.close().await;
        Ok(())
    }

    pub fn list_sessions(&self) -> Vec<SessionEntry> {
        islet_claude::session::list_sessions(&self.pc.projects_dir(), 50)
            .into_iter()
            .map(|s| SessionEntry {
                id: s.id,
                title: s.title,
                cwd: s.cwd.to_string_lossy().into_owned(),
                updated_at: s.updated_at,
            })
            .collect()
    }

    /// Mở tiến trình cho phiên đã ghim, hoặc tạo phiên mới và ghim nó.
    async fn ensure_open(&mut self) -> Result<(), String> {
        if self.client.is_some() {
            return Ok(());
        }
        let projects = self.pc.projects_dir();
        let pinned = self.store.pinned_session(AGENT_CLAUDE).map_err(|e| e.to_string())?;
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
        self.open_with(session, mode).await
    }

    async fn open_with(&mut self, session: SessionRef, mode: OpenMode) -> Result<(), String> {
        match Client::open(self.pc.clone(), session.clone(), mode).await {
            Ok((client, events)) => {
                self.store.pin_session(AGENT_CLAUDE, &session.id, &session.cwd).map_err(|e| e.to_string())?;
                tracing::info!(id = %session.id, created = client.info().created, "đã mở phiên Claude");
                self.client = Some(client);
                self.events = Some(events);
                self.session = Some(session);
                self.remember_history();
                Ok(())
            }
            Err(e) => Err(e.to_string()),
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
