//! D-Bus: dịch vụ `io.github.hotamago.Islet1` của daemon và proxy tới extension (`Islet.Shell1`).
//! Hợp đồng ở docs/design.md mục "Giao diện D-Bus".

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::message::Header;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{OwnedVariant, Variant, fdo, interface, proxy};

use crate::core::Input;
use crate::glue::agent::{AgentChanges, AgentControl, AgentInfo, AgentOptions};
use crate::glue::audio::WakeControl;
use crate::settings::{SettingsError, SettingsService, asr_map, general_map, speech_map, wake_map};

pub const BUS_NAME: &str = "io.github.hotamago.Islet";
pub const OBJECT_PATH: &str = "/io/github/hotamago/Islet";
pub const SHELL_BUS_NAME: &str = "io.github.hotamago.Islet.Shell";

/// Đối tượng D-Bus của daemon. Chỉ chuyển lời gọi thành `Input` cho lõi; trạng thái do lõi giữ.
pub struct IsletIface {
    inputs: mpsc::UnboundedSender<Input>,
    state: Arc<Mutex<String>>,
    mic_paused: Arc<AtomicBool>,
}

impl IsletIface {
    pub fn new(inputs: mpsc::UnboundedSender<Input>, state: Arc<Mutex<String>>, mic_paused: Arc<AtomicBool>) -> Self {
        Self { inputs, state, mic_paused }
    }

    fn push(&self, input: Input) -> fdo::Result<()> {
        self.inputs.send(input).map_err(|_| fdo::Error::Failed("daemon đang tắt".into()))
    }
}

#[interface(
    name = "io.github.hotamago.Islet1",
    proxy(default_service = "io.github.hotamago.Islet", default_path = "/io/github/hotamago/Islet")
)]
impl IsletIface {
    /// Bắt đầu nghe như vừa nghe từ đánh thức.
    async fn activate(&self) -> fdo::Result<()> {
        self.push(Input::Activate)
    }

    /// Huỷ việc đang làm, đưa về idle.
    async fn cancel(&self) -> fdo::Result<()> {
        self.push(Input::Cancel)
    }

    /// Trả lời câu hỏi đang chờ: `allow` hoặc `deny`.
    async fn respond(&self, request_id: String, choice: String) -> fdo::Result<()> {
        let allow = match choice.as_str() {
            "allow" => true,
            "deny" => false,
            other => {
                return Err(fdo::Error::InvalidArgs(format!("choice phải là allow hoặc deny, không phải {other}")));
            }
        };
        self.push(Input::Respond { request_id, allow })
    }

    /// Đưa thẳng một câu vào bước khớp lệnh, bỏ qua micro.
    async fn submit_text(&self, text: String) -> fdo::Result<()> {
        self.push(Input::SubmitText(text))
    }

    /// Dừng đọc thành tiếng ngay nhưng vẫn giữ nguyên thẻ và trạng thái hiện tại.
    async fn stop_speaking(&self) -> fdo::Result<()> {
        self.push(Input::StopSpeaking)
    }

    /// Tạm tắt hoặc bật lại micro khi ở trạng thái rảnh (chế độ riêng tư).
    async fn set_mic_paused(&self, paused: bool) -> fdo::Result<()> {
        self.push(Input::SetMicPaused(paused))
    }

    #[zbus(property)]
    async fn state(&self) -> String {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    #[zbus(property)]
    async fn mic_paused(&self) -> bool {
        self.mic_paused.load(Ordering::Relaxed)
    }

    #[zbus(signal, name = "StateChanged")]
    async fn emit_state_changed(
        emitter: &SignalEmitter<'_>,
        state: &str,
        data: HashMap<&str, Variant<'_>>,
    ) -> zbus::Result<()>;

    #[zbus(signal, name = "Level")]
    async fn emit_level(emitter: &SignalEmitter<'_>, level: f64) -> zbus::Result<()>;

    #[zbus(signal, name = "Transcript")]
    async fn emit_transcript(emitter: &SignalEmitter<'_>, text: &str, is_final: bool) -> zbus::Result<()>;

    #[zbus(signal, name = "ReplyDelta")]
    async fn emit_reply_delta(emitter: &SignalEmitter<'_>, text: &str) -> zbus::Result<()>;

    /// Bắt đầu hoặc thôi đọc thành tiếng. Trong lúc đọc, `Level` là mức âm của giọng đọc.
    #[zbus(signal, name = "Speaking")]
    async fn emit_speaking(emitter: &SignalEmitter<'_>, speaking: bool) -> zbus::Result<()>;

    #[zbus(signal, name = "MicPaused")]
    async fn emit_mic_paused(emitter: &SignalEmitter<'_>, paused: bool) -> zbus::Result<()>;

    #[zbus(signal, name = "UpdateAvailable")]
    async fn emit_update_available(emitter: &SignalEmitter<'_>, version: &str, url: &str) -> zbus::Result<()>;
}

/// Interface cài đặt của daemon (`io.github.hotamago.Islet1.Settings`), cùng object với interface chính. Phần từ
/// đánh thức nằm ở [`SettingsService`], phần agent đi qua [`AgentControl`]; đây chỉ là lớp zbus.
pub struct SettingsIface {
    service: Arc<SettingsService>,
    agent: AgentControl,
}

impl SettingsIface {
    pub fn new(service: Arc<SettingsService>, agent: AgentControl) -> Self {
        Self { service, agent }
    }
}

#[interface(name = "io.github.hotamago.Islet1.Settings")]
impl SettingsIface {
    async fn get_wake(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        wake_map(&self.service.get_wake()?)
    }

    async fn get_general(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        general_map(&self.service.get_general())
    }

    async fn set_general(
        &self,
        changes: HashMap<String, OwnedVariant>,
    ) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        general_map(&self.service.set_general(&changes)?)
    }

    async fn check_update(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        general_map(&self.service.check_update().await)
    }

    async fn get_speech(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        speech_map(&self.service.get_speech())
    }

    async fn get_asr(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        asr_map(&self.service.get_asr())
    }

    async fn set_asr(
        &self,
        changes: HashMap<String, OwnedVariant>,
    ) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        asr_map(&self.service.set_asr(&changes)?)
    }

    async fn set_speech(
        &self,
        changes: HashMap<String, OwnedVariant>,
    ) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        speech_map(&self.service.set_speech(&changes)?)
    }

    async fn test_speech(&self, text: String) -> Result<(), SettingsError> {
        self.service.test_speech(&text)
    }

    /// Kiểm từng cách viết: (cách viết, được không, chuỗi token hoặc câu báo lỗi).
    async fn check_keywords(&self, keywords: Vec<String>) -> Result<Vec<(String, bool, String)>, SettingsError> {
        Ok(self
            .service
            .check_keywords(&keywords)?
            .into_iter()
            .map(|c| match c.result {
                Ok(tokens) => (c.phrase, true, tokens),
                Err(reason) => (c.phrase, false, reason),
            })
            .collect())
    }

    async fn set_wake(
        &self,
        changes: HashMap<String, OwnedVariant>,
    ) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        wake_map(&self.service.set_wake(&changes)?)
    }

    /// Bắt đầu nghe thử. Người gọi rời bus thì lần thử dừng theo.
    async fn start_wake_test(
        &self,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> Result<(), SettingsError> {
        let caller = header.sender().map(|s| s.to_string());
        let generation = self.service.start_wake_test(&options)?;
        if let Some(caller) = caller {
            let wake = self.service.wake_control();
            let conn = conn.clone();
            tokio::spawn(async move { watch_caller(conn, caller, wake, generation).await });
        }
        Ok(())
    }

    async fn stop_wake_test(&self) -> Result<(), SettingsError> {
        self.service.stop_wake_test();
        Ok(())
    }

    /// Bắt đầu ghi mẫu giọng; trả số lần cần nói. Người gọi rời bus thì dừng ghi, bỏ phần đã nhận.
    async fn start_voice_enroll(
        &self,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> Result<u32, SettingsError> {
        let caller = header.sender().map(|s| s.to_string());
        let (generation, needed) = self.service.start_voice_enroll(&options)?;
        if let Some(caller) = caller {
            let wake = self.service.wake_control();
            let conn = conn.clone();
            tokio::spawn(async move { watch_caller(conn, caller, wake, generation).await });
        }
        Ok(needed)
    }

    async fn stop_voice_enroll(&self) -> Result<(), SettingsError> {
        self.service.stop_voice_enroll();
        Ok(())
    }

    /// Các agent lớp 2: (id, tên hiển thị, dùng được không, chi tiết).
    async fn list_agents(&self) -> Result<Vec<(String, String, bool, String)>, SettingsError> {
        Ok(self.agent.list_agents().await?.into_iter().map(|a| (a.id, a.label, a.usable, a.detail)).collect())
    }

    async fn get_agent(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        info_map(&self.agent.get_agent().await?)
    }

    async fn agent_options(&self) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        options_map(&self.agent.agent_options().await?)
    }

    async fn list_sessions(&self) -> Result<Vec<(String, String, String, String)>, SettingsError> {
        Ok(self.agent.list_sessions().await?.into_iter().map(|s| (s.id, s.title, s.cwd, s.updated_at)).collect())
    }

    async fn set_agent(
        &self,
        changes: HashMap<String, OwnedVariant>,
    ) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
        let changes = parse_changes(&changes)?;
        info_map(&self.agent.set_agent(changes).await?)
    }

    #[zbus(signal, name = "AgentChanged")]
    async fn emit_agent_changed(emitter: &SignalEmitter<'_>, agent: HashMap<&str, Variant<'_>>) -> zbus::Result<()>;

    #[zbus(signal, name = "WakeTestHeard")]
    async fn emit_wake_test_heard(
        emitter: &SignalEmitter<'_>,
        text: &str,
        tokens: &str,
        is_final: bool,
    ) -> zbus::Result<()>;

    #[zbus(signal, name = "WakeTestHit")]
    async fn emit_wake_test_hit(emitter: &SignalEmitter<'_>, keyword: &str, phrase: &str) -> zbus::Result<()>;

    #[zbus(signal, name = "WakeTestLevel")]
    async fn emit_wake_test_level(emitter: &SignalEmitter<'_>, level: f64) -> zbus::Result<()>;

    #[zbus(signal, name = "WakeTestStopped")]
    async fn emit_wake_test_stopped(emitter: &SignalEmitter<'_>, reason: &str) -> zbus::Result<()>;

    #[zbus(signal, name = "WakeTestScore")]
    async fn emit_wake_test_score(emitter: &SignalEmitter<'_>, score: f64, threshold: f64) -> zbus::Result<()>;

    #[zbus(signal, name = "VoiceEnrollStep")]
    async fn emit_voice_enroll_step(
        emitter: &SignalEmitter<'_>,
        accepted: bool,
        count: u32,
        message: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal, name = "VoiceEnrollDone")]
    async fn emit_voice_enroll_done(emitter: &SignalEmitter<'_>, count: u32, consistency: f64) -> zbus::Result<()>;

    #[zbus(signal, name = "VoiceEnrollStopped")]
    async fn emit_voice_enroll_stopped(emitter: &SignalEmitter<'_>, reason: &str) -> zbus::Result<()>;
}

/// Theo dõi tên unique của người gọi `StartWakeTest` hay `StartVoiceEnroll`; rời bus thì dừng lần đó.
async fn watch_caller(conn: zbus::Connection, caller: String, wake: Arc<WakeControl>, generation: u64) {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else { return };
    let Ok(mut changes) = dbus.receive_name_owner_changed_with_args(&[(0, caller.as_str())]).await else {
        return;
    };
    while let Some(signal) = changes.next().await {
        let Ok(args) = signal.args() else { continue };
        if args.new_owner().is_none() {
            wake.stop_if(generation, "");
            return;
        }
    }
}

/// Hành động trong shell, do extension làm.
#[proxy(
    interface = "io.github.hotamago.Islet.Shell1",
    default_service = "io.github.hotamago.Islet.Shell",
    default_path = "/io/github/hotamago/Islet/Shell"
)]
pub trait Shell {
    fn run(&self, action: &str, args: HashMap<&str, Variant<'_>>) -> zbus::Result<HashMap<String, OwnedVariant>>;
    fn list_apps(&self) -> zbus::Result<Vec<(String, String)>>;
}

/// Giá trị trong `data` của `StateChanged`.
#[derive(Debug, Clone, PartialEq)]
pub enum UiVal {
    Str(String),
    U32(u32),
    Bool(bool),
}

/// Tin lõi gửi ra giao diện. Một task duy nhất phát lần lượt để giữ đúng thứ tự.
#[derive(Debug, Clone, PartialEq)]
pub enum UiMsg {
    State { state: &'static str, data: Vec<(&'static str, UiVal)> },
    Level(f64),
    Transcript { text: String, is_final: bool },
    ReplyDelta(String),
    Speaking(bool),
    MicPaused(bool),
    UpdateAvailable { version: String, url: String },
    WakeTestHeard { text: String, tokens: String, is_final: bool },
    WakeTestHit { keyword: String, phrase: String },
    WakeTestLevel(f64),
    WakeTestStopped(String),
    WakeTestScore { score: f64, threshold: f64 },
    VoiceEnrollStep { accepted: bool, count: u32, message: String },
    VoiceEnrollDone { count: u32, consistency: f64 },
    VoiceEnrollStopped(String),
    AgentChanged(AgentInfo),
}

/// Phát tin giao diện ra D-Bus theo đúng thứ tự nhận.
pub async fn run_emitter(
    iface: InterfaceRef<IsletIface>,
    settings: InterfaceRef<SettingsIface>,
    mut rx: mpsc::UnboundedReceiver<UiMsg>,
) {
    let emitter = iface.signal_emitter().clone();
    let settings_emitter = settings.signal_emitter().clone();
    while let Some(msg) = rx.recv().await {
        let res = match msg {
            UiMsg::State { state, data } => {
                let map: HashMap<&str, Variant<'_>> = data
                    .iter()
                    .map(|(k, v)| {
                        let v = match v {
                            UiVal::Str(s) => Variant::from(s.as_str()),
                            UiVal::U32(n) => Variant::from(*n),
                            UiVal::Bool(b) => Variant::from(*b),
                        };
                        (*k, v)
                    })
                    .collect();
                let r = IsletIface::emit_state_changed(&emitter, state, map).await;
                // Property State đổi theo; báo PropertiesChanged cho client đọc property.
                let iface_guard = iface.get().await;
                let _ = iface_guard.state_changed(&emitter).await;
                r
            }
            UiMsg::Level(l) => IsletIface::emit_level(&emitter, l).await,
            UiMsg::Transcript { text, is_final } => IsletIface::emit_transcript(&emitter, &text, is_final).await,
            UiMsg::ReplyDelta(t) => IsletIface::emit_reply_delta(&emitter, &t).await,
            UiMsg::Speaking(b) => IsletIface::emit_speaking(&emitter, b).await,
            UiMsg::MicPaused(b) => {
                let r = IsletIface::emit_mic_paused(&emitter, b).await;
                let iface_guard = iface.get().await;
                let _ = iface_guard.mic_paused_changed(&emitter).await;
                r
            }
            UiMsg::UpdateAvailable { version, url } => {
                IsletIface::emit_update_available(&emitter, &version, &url).await
            }
            UiMsg::WakeTestHeard { text, tokens, is_final } => {
                SettingsIface::emit_wake_test_heard(&settings_emitter, &text, &tokens, is_final).await
            }
            UiMsg::WakeTestHit { keyword, phrase } => {
                SettingsIface::emit_wake_test_hit(&settings_emitter, &keyword, &phrase).await
            }
            UiMsg::WakeTestLevel(l) => SettingsIface::emit_wake_test_level(&settings_emitter, l).await,
            UiMsg::WakeTestStopped(reason) => SettingsIface::emit_wake_test_stopped(&settings_emitter, &reason).await,
            UiMsg::WakeTestScore { score, threshold } => {
                SettingsIface::emit_wake_test_score(&settings_emitter, score, threshold).await
            }
            UiMsg::VoiceEnrollStep { accepted, count, message } => {
                SettingsIface::emit_voice_enroll_step(&settings_emitter, accepted, count, &message).await
            }
            UiMsg::VoiceEnrollDone { count, consistency } => {
                SettingsIface::emit_voice_enroll_done(&settings_emitter, count, consistency).await
            }
            UiMsg::VoiceEnrollStopped(reason) => {
                SettingsIface::emit_voice_enroll_stopped(&settings_emitter, &reason).await
            }
            UiMsg::AgentChanged(info) => {
                SettingsIface::emit_agent_changed(&settings_emitter, agent_variants(&info)).await
            }
        };
        if let Err(e) = res {
            tracing::warn!("phát tín hiệu D-Bus lỗi: {e}");
        }
    }
}

fn parse_changes(changes: &HashMap<String, OwnedVariant>) -> Result<AgentChanges, SettingsError> {
    let mut out = AgentChanges::default();
    for (key, value) in changes {
        if key == "yolo" {
            out.yolo = Some(
                bool::try_from(value.clone()).map_err(|_| SettingsError::invalid("yolo phải là true hoặc false"))?,
            );
            continue;
        }
        let text =
            String::try_from(value.clone()).map_err(|_| SettingsError::invalid(format!("{key} phải là chuỗi")))?;
        match key.as_str() {
            "agent" => out.agent = Some(text),
            "model" => out.model = Some(text),
            "effort" => out.effort = Some(text),
            "session" => out.session = Some(text),
            other => return Err(SettingsError::invalid(format!("khoá lạ trong changes: {other}"))),
        }
    }
    Ok(out)
}

fn info_map(info: &AgentInfo) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("agent".to_owned(), owned(info.agent.clone())?);
    map.insert("label".to_owned(), owned(info.label.clone())?);
    map.insert("model".to_owned(), owned(info.model.clone())?);
    map.insert("effort".to_owned(), owned(info.effort.clone())?);
    map.insert("session".to_owned(), owned(info.session.clone())?);
    map.insert("cwd".to_owned(), owned(info.cwd.clone())?);
    map.insert("ready".to_owned(), OwnedVariant::from(info.ready));
    map.insert("error".to_owned(), owned(info.error.clone())?);
    map.insert("yolo".to_owned(), OwnedVariant::from(info.yolo));
    Ok(map)
}

fn options_map(options: &AgentOptions) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("models".to_owned(), owned(options.models.clone())?);
    map.insert("efforts".to_owned(), owned(options.efforts.clone())?);
    map.insert("model".to_owned(), owned(options.model.clone())?);
    map.insert("effort".to_owned(), owned(options.effort.clone())?);
    map.insert("custom_model".to_owned(), OwnedVariant::from(options.custom_model));
    Ok(map)
}

fn agent_variants(info: &AgentInfo) -> HashMap<&str, Variant<'_>> {
    let mut map = HashMap::new();
    map.insert("agent", Variant::from(info.agent.as_str()));
    map.insert("label", Variant::from(info.label.as_str()));
    map.insert("model", Variant::from(info.model.as_str()));
    map.insert("effort", Variant::from(info.effort.as_str()));
    map.insert("session", Variant::from(info.session.as_str()));
    map.insert("cwd", Variant::from(info.cwd.as_str()));
    map.insert("ready", Variant::from(info.ready));
    map.insert("error", Variant::from(info.error.as_str()));
    map.insert("yolo", Variant::from(info.yolo));
    map
}

fn owned<T: Into<Variant<'static>>>(value: T) -> Result<OwnedVariant, SettingsError> {
    OwnedVariant::try_from(value.into()).map_err(|e| SettingsError::failed(format!("giá trị D-Bus: {e}")))
}

/// Đọc một giá trị chuỗi trong kết quả `Run` của extension.
pub fn result_str(map: &HashMap<String, OwnedVariant>, key: &str) -> Option<String> {
    map.get(key).and_then(|v| String::try_from(v.clone()).ok())
}

pub fn result_bool(map: &HashMap<String, OwnedVariant>, key: &str) -> Option<bool> {
    map.get(key).and_then(|v| bool::try_from(v.clone()).ok())
}
