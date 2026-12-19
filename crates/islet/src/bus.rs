//! D-Bus: dịch vụ `io.github.hotamago.Islet1` của daemon và proxy tới extension (`Islet.Shell1`).
//! Hợp đồng ở docs/design.md mục "Giao diện D-Bus".

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{OwnedVariant, Variant, fdo, interface, proxy};

use crate::core::Input;

pub const BUS_NAME: &str = "io.github.hotamago.Islet";
pub const OBJECT_PATH: &str = "/io/github/hotamago/Islet";
pub const SHELL_BUS_NAME: &str = "io.github.hotamago.Islet.Shell";

/// Đối tượng D-Bus của daemon. Chỉ chuyển lời gọi thành `Input` cho lõi; trạng thái do lõi giữ.
pub struct IsletIface {
    inputs: mpsc::UnboundedSender<Input>,
    state: Arc<Mutex<String>>,
}

impl IsletIface {
    pub fn new(inputs: mpsc::UnboundedSender<Input>, state: Arc<Mutex<String>>) -> Self {
        Self { inputs, state }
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

    #[zbus(property)]
    async fn state(&self) -> String {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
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
}

/// Tin lõi gửi ra giao diện. Một task duy nhất phát lần lượt để giữ đúng thứ tự.
#[derive(Debug, Clone, PartialEq)]
pub enum UiMsg {
    State { state: &'static str, data: Vec<(&'static str, UiVal)> },
    Level(f64),
    Transcript { text: String, is_final: bool },
    ReplyDelta(String),
    Speaking(bool),
}

/// Phát tin giao diện ra D-Bus theo đúng thứ tự nhận.
pub async fn run_emitter(iface: InterfaceRef<IsletIface>, mut rx: mpsc::UnboundedReceiver<UiMsg>) {
    let emitter = iface.signal_emitter().clone();
    while let Some(msg) = rx.recv().await {
        let res = match msg {
            UiMsg::State { state, data } => {
                let map: HashMap<&str, Variant<'_>> = data
                    .iter()
                    .map(|(k, v)| {
                        let v = match v {
                            UiVal::Str(s) => Variant::from(s.as_str()),
                            UiVal::U32(n) => Variant::from(*n),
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
        };
        if let Err(e) = res {
            tracing::warn!("phát tín hiệu D-Bus lỗi: {e}");
        }
    }
}

/// Đọc một giá trị chuỗi trong kết quả `Run` của extension.
pub fn result_str(map: &HashMap<String, OwnedVariant>, key: &str) -> Option<String> {
    map.get(key).and_then(|v| String::try_from(v.clone()).ok())
}

pub fn result_bool(map: &HashMap<String, OwnedVariant>, key: &str) -> Option<bool> {
    map.get(key).and_then(|v| bool::try_from(v.clone()).ok())
}
