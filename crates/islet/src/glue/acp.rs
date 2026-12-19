//! Agent ACP của lớp 2: giữ tiến trình `omp acp`, `agy acp` hoặc agent khai trong `[agent.acp.<id>]`.
//!
//! `AcpAgent` là một loại agent của bộ giám sát (`glue/agent.rs`). Phiên đã ghim được mở bằng `OpenMode::Load`; chưa
//! có, hoặc mở lỗi vì phiên không còn, thì mở phiên mới ở `default_cwd` rồi ghim id mới. Sau khi mở, model và effort
//! đã lưu được áp bằng `set_option` theo `category` của `configOptions` (`model`, `thought_level`).
//!
//! Lần `prompt` đầu tiên sau mỗi lần mở tiến trình gửi thêm một khối chữ `voice_prompt` trước câu hỏi; các lần sau chỉ
//! có câu hỏi.

use std::path::PathBuf;
use std::sync::Arc;

use islet_acp::{AcpConfig, Client, Event, OpenMode};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::warn;

use crate::config::{Config, expand_tilde};
use crate::store::Store;

use super::agent::{AgentOptions, SessionEntry, resolve_command};

/// Một tiến trình agent ACP đang giữ một phiên.
pub struct AcpAgent {
    id: String,
    cfg: Config,
    store: Arc<Store>,
    model: String,
    effort: String,
    voice_prompt: String,
    client: Option<Client>,
    events: Option<UnboundedReceiver<Event>>,
    session_id: String,
    cwd: PathBuf,
    /// Lần gửi đầu tiên sau mỗi lần mở tiến trình có thêm khối `voice_prompt`.
    first_send: bool,
}

impl AcpAgent {
    /// Mở phiên đã ghim, hoặc phiên mới ở `default_cwd`.
    pub async fn open(cfg: &Config, id: &str, store: &Arc<Store>, model: &str, effort: &str) -> Result<Self, String> {
        let acp = acp_config(cfg, id)?;
        let default_cwd = expand_tilde(&cfg.claude.default_cwd);
        let mut agent = Self::new(cfg, id, store, model, effort, default_cwd.clone());
        let pinned = store.pinned_session(id).map_err(|e| e.to_string())?;
        let opened = match pinned {
            Some(p) => match Client::open(acp.clone(), p.cwd.clone(), OpenMode::Load(p.id.clone())).await {
                Ok((client, events)) => Some((client, events, p.id, p.cwd)),
                Err(e) => {
                    warn!(agent = id, "phiên đã ghim không mở được ({e}), tạo phiên mới");
                    None
                }
            },
            None => None,
        };
        let (client, events, session_id, cwd) = match opened {
            Some(x) => x,
            None => {
                let (client, events) =
                    Client::open(acp, default_cwd.clone(), OpenMode::New).await.map_err(|e| e.to_string())?;
                let session_id = client.info().session_id.clone();
                (client, events, session_id, default_cwd)
            }
        };
        store.pin_session(id, &session_id, &cwd).map_err(|e| e.to_string())?;
        agent.install(client, events, session_id, cwd);
        agent.apply_stored_options().await?;
        Ok(agent)
    }

    /// Mở một phiên mới trong `default_cwd` và ghim nó.
    pub async fn open_new(
        cfg: &Config,
        id: &str,
        store: &Arc<Store>,
        model: &str,
        effort: &str,
    ) -> Result<Self, String> {
        let acp = acp_config(cfg, id)?;
        let cwd = expand_tilde(&cfg.claude.default_cwd);
        let (client, events) = Client::open(acp, cwd.clone(), OpenMode::New).await.map_err(|e| e.to_string())?;
        let session_id = client.info().session_id.clone();
        store.pin_session(id, &session_id, &cwd).map_err(|e| e.to_string())?;
        let mut agent = Self::new(cfg, id, store, model, effort, cwd.clone());
        agent.install(client, events, session_id, cwd);
        agent.apply_stored_options().await?;
        Ok(agent)
    }

    /// Mở lại một phiên có sẵn và ghim nó.
    pub async fn open_session(
        cfg: &Config,
        id: &str,
        store: &Arc<Store>,
        model: &str,
        effort: &str,
        session_id: String,
        cwd: PathBuf,
    ) -> Result<Self, String> {
        let acp = acp_config(cfg, id)?;
        let (client, events) =
            Client::open(acp, cwd.clone(), OpenMode::Load(session_id.clone())).await.map_err(|e| e.to_string())?;
        store.pin_session(id, &session_id, &cwd).map_err(|e| e.to_string())?;
        let mut agent = Self::new(cfg, id, store, model, effort, cwd.clone());
        agent.install(client, events, session_id, cwd);
        agent.apply_stored_options().await?;
        Ok(agent)
    }

    fn new(cfg: &Config, id: &str, store: &Arc<Store>, model: &str, effort: &str, cwd: PathBuf) -> Self {
        Self {
            id: id.to_owned(),
            cfg: cfg.clone(),
            store: store.clone(),
            model: model.to_owned(),
            effort: effort.to_owned(),
            voice_prompt: cfg.claude.voice_prompt.clone(),
            client: None,
            events: None,
            session_id: String::new(),
            cwd,
            first_send: true,
        }
    }

    fn install(&mut self, client: Client, events: UnboundedReceiver<Event>, session_id: String, cwd: PathBuf) {
        self.client = Some(client);
        self.events = Some(events);
        self.session_id = session_id;
        self.cwd = cwd;
        self.first_send = true;
    }

    pub fn is_open(&self) -> bool {
        self.client.is_some()
    }

    pub fn session_id(&self) -> String {
        self.session_id.clone()
    }

    pub fn cwd(&self) -> PathBuf {
        self.cwd.clone()
    }

    pub fn options(&self) -> AgentOptions {
        let options = self.client.as_ref().map(Client::options).unwrap_or_default();
        let model = options.iter().find(|o| o.category.as_deref() == Some("model"));
        let effort = options.iter().find(|o| o.category.as_deref() == Some("thought_level"));
        AgentOptions {
            models: model.map(|o| o.choices.clone()).unwrap_or_default(),
            efforts: effort.map(|o| o.choices.clone()).unwrap_or_default(),
            model: model.map(|o| o.current.clone()).unwrap_or_default(),
            effort: effort.map(|o| o.current.clone()).unwrap_or_default(),
            custom_model: false,
        }
    }

    /// Gửi một câu; lần đầu sau mỗi lần mở tiến trình có thêm khối `voice_prompt`.
    pub async fn send(&mut self, text: String) -> Result<(), String> {
        if self.client.is_none() {
            self.reopen().await?;
        }
        let blocks = if self.first_send && !self.voice_prompt.trim().is_empty() {
            vec![self.voice_prompt.clone(), text]
        } else {
            vec![text]
        };
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        client.prompt(blocks).await.map_err(|e| e.to_string())?;
        self.first_send = false;
        Ok(())
    }

    pub async fn respond(&mut self, id: &str, allow: bool) -> Result<(), String> {
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        client.respond(id, allow).await.map_err(|e| e.to_string())
    }

    pub async fn interrupt(&mut self) -> Result<(), String> {
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        client.cancel().await.map_err(|e| e.to_string())
    }

    /// Sự kiện kế tiếp của agent; `None` khi kênh sự kiện đóng.
    pub async fn next_event(&mut self) -> Option<Event> {
        self.events.as_mut()?.recv().await
    }

    pub async fn close(&mut self) {
        if let Some(c) = self.client.take() {
            c.shutdown().await;
        }
        self.events = None;
    }

    /// Tiến trình đã thoát: lần gửi sau mở lại.
    pub fn mark_dead(&mut self) {
        self.client = None;
        self.events = None;
    }

    /// Kênh sự kiện đóng: lần gửi sau mở lại.
    pub fn clear_events(&mut self) {
        self.mark_dead();
    }

    pub fn set_model_effort(&mut self, model: &str, effort: &str) {
        self.model = model.to_owned();
        self.effort = effort.to_owned();
    }

    /// Đổi một lựa chọn cấu hình của phiên đang mở.
    pub async fn set_option(&mut self, category: &str, value: &str) -> Result<(), String> {
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        client.set_option(category, value).await.map_err(|e| e.to_string())
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionEntry>, String> {
        let client = self.client.as_ref().ok_or("chưa mở phiên")?;
        let mut sessions = client.list_sessions().await.map_err(|e| e.to_string())?;
        sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        sessions.truncate(50);
        Ok(sessions
            .into_iter()
            .map(|s| SessionEntry {
                id: s.id,
                title: s.title,
                cwd: s.cwd.to_string_lossy().into_owned(),
                updated_at: s.updated_at,
            })
            .collect())
    }

    /// Mở lại tiến trình cho phiên đã ghim (hoặc phiên mới) sau khi tiến trình thoát.
    pub async fn reopen(&mut self) -> Result<(), String> {
        let acp = acp_config(&self.cfg, &self.id)?;
        let pinned = self.store.pinned_session(&self.id).map_err(|e| e.to_string())?;
        let (client, events, session_id, cwd) = match pinned {
            Some(p) => match Client::open(acp.clone(), p.cwd.clone(), OpenMode::Load(p.id.clone())).await {
                Ok((client, events)) => (client, events, p.id, p.cwd),
                Err(e) => {
                    warn!(agent = %self.id, "phiên đã ghim không mở được ({e}), tạo phiên mới");
                    let (client, events) =
                        Client::open(acp, self.cwd.clone(), OpenMode::New).await.map_err(|e| e.to_string())?;
                    let session_id = client.info().session_id.clone();
                    (client, events, session_id, self.cwd.clone())
                }
            },
            None => {
                let (client, events) =
                    Client::open(acp, self.cwd.clone(), OpenMode::New).await.map_err(|e| e.to_string())?;
                let session_id = client.info().session_id.clone();
                (client, events, session_id, self.cwd.clone())
            }
        };
        self.store.pin_session(&self.id, &session_id, &cwd).map_err(|e| e.to_string())?;
        self.install(client, events, session_id, cwd);
        self.apply_stored_options().await
    }

    async fn apply_stored_options(&mut self) -> Result<(), String> {
        let model = self.model.clone();
        if !model.is_empty() {
            self.apply_option("model", &model).await?;
        }
        let effort = self.effort.clone();
        if !effort.is_empty() {
            self.apply_option("thought_level", &effort).await?;
        }
        Ok(())
    }

    async fn apply_option(&mut self, category: &str, value: &str) -> Result<(), String> {
        let Some(client) = self.client.as_ref() else { return Ok(()) };
        let Some(option) = client.option_by_category(category) else {
            warn!(agent = %self.id, category, "agent không có lựa chọn {category}, bỏ qua");
            return Ok(());
        };
        if !option.choices.iter().any(|(v, _)| v == value) {
            warn!(agent = %self.id, category, value, "giá trị đã lưu không còn trong lựa chọn, bỏ qua");
            return Ok(());
        }
        client.set_option(category, value).await.map_err(|e| e.to_string())
    }
}

/// Cấu hình mở tiến trình của agent `id`, tìm chương trình theo `PATH` rồi `~/.local/bin`.
fn acp_config(cfg: &Config, id: &str) -> Result<AcpConfig, String> {
    let agent = cfg.agent.acp.get(id).ok_or_else(|| format!("không có agent {id} trong cấu hình"))?;
    let program = resolve_command(&agent.command).ok_or_else(|| {
        format!("không tìm thấy chương trình {}", agent.command.first().map(String::as_str).unwrap_or(""))
    })?;
    let mut command = agent.command.clone();
    command[0] = program.to_string_lossy().into_owned();
    Ok(AcpConfig {
        command,
        env: agent.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        ..AcpConfig::default()
    })
}
