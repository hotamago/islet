//! Nối `islet-audio` vào lõi: chạy engine (micro hoặc file wav), chuyển sự kiện thành `Input`, đổi chế độ theo lõi,
//! và giữ tay cầm cho dịch vụ cài đặt (đổi từ đánh thức, nghe thử).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use islet_audio::{
    AsrConfig, AudioConfig, AudioEvent, Engine, EnrollEvent, EnrollStep, Input as Source, Keyword, KeywordCheck, Mode,
    WakeConfig, WakeTestEvent,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use super::nlu::Nlu;
use crate::bus::UiMsg;
use crate::config::Config;
use crate::core::{AudioEvt, AudioMode, AudioPort, Input};

/// Thời gian tối đa của một lần nghe thử hay ghi mẫu giọng.
const WAKE_TEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Kết quả một lần ghi mẫu giọng đủ số lần.
#[derive(Debug, Clone, PartialEq)]
pub struct Enrolled {
    pub clips: Vec<Vec<f32>>,
    pub consistency: f32,
}

pub struct AudioBridge {
    engine: Arc<Engine>,
    wake: Arc<WakeControl>,
}

impl AudioPort for AudioBridge {
    fn set_mode(&mut self, mode: AudioMode) {
        // Lõi gọi (phím tắt, câu gõ) trong lúc đang nghe thử: dừng thử trước, rồi mới nghe câu.
        self.wake.core_mode(mode);
        self.engine.set_mode(match mode {
            AudioMode::Paused => Mode::Paused,
            AudioMode::WaitWake => Mode::WaitWake,
            AudioMode::Listen => Mode::Listen,
            AudioMode::Barge => Mode::Barge,
        });
    }
}

/// Tay cầm của dịch vụ cài đặt: kiểm cách viết, áp cấu hình mới, nghe thử và ghi mẫu giọng.
pub struct WakeControl {
    engine: Option<Arc<Engine>>,
    ui: Option<UnboundedSender<UiMsg>>,
    /// `[audio.wake]` của `config.toml`: model và các tham số khác để kiểm cách viết.
    base: WakeConfig,
    models_dir: PathBuf,
    session: Mutex<Session>,
}

/// Việc đang chiếm micro trong cửa sổ cài đặt. Nghe thử và ghi mẫu không chạy cùng lúc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Test,
    Enroll,
}

#[derive(Default)]
struct Session {
    kind: Option<Kind>,
    /// Tăng mỗi lần bắt đầu (cả thử lẫn ghi), để hẹn giờ hay người gọi rời bus chỉ dừng đúng lần của mình.
    generation: u64,
    /// Ghi mẫu: nơi gửi các đoạn đã nhận khi đủ.
    done: Option<oneshot::Sender<Enrolled>>,
}

impl WakeControl {
    fn new(engine: Arc<Engine>, ui: UnboundedSender<UiMsg>, base: WakeConfig, models_dir: PathBuf) -> Self {
        Self { engine: Some(engine), ui: Some(ui), base, models_dir, session: Mutex::new(Session::default()) }
    }

    /// Không có lớp âm thanh (`--no-audio` hay engine lỗi): vẫn kiểm được cách viết, nhưng không nghe thử hay ghi mẫu
    /// được.
    pub fn disabled(base: WakeConfig, models_dir: PathBuf) -> Self {
        Self { engine: None, ui: None, base, models_dir, session: Mutex::new(Session::default()) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gửi một tin ra giao diện (tín hiệu D-Bus).
    pub fn notify(&self, msg: UiMsg) {
        if let Some(ui) = &self.ui {
            let _ = ui.send(msg);
        }
    }

    /// Tin báo đã dừng của từng loại việc.
    fn stopped(kind: Kind, reason: &str) -> UiMsg {
        match kind {
            Kind::Test => UiMsg::WakeTestStopped(reason.to_owned()),
            Kind::Enroll => UiMsg::VoiceEnrollStopped(reason.to_owned()),
        }
    }

    /// Bắt đầu một việc mới: việc cũ (nếu khác loại) đã bị engine bỏ, báo nó dừng. Trả số thế hệ mới.
    fn begin(self: &Arc<Self>, kind: Kind, done: Option<oneshot::Sender<Enrolled>>) -> u64 {
        let (generation, replaced) = {
            let mut s = self.lock();
            let replaced = s.kind.filter(|k| *k != kind);
            s.kind = Some(kind);
            s.generation += 1;
            s.done = done;
            (s.generation, replaced)
        };
        if let Some(old) = replaced {
            self.notify(Self::stopped(old, ""));
        }
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(WAKE_TEST_TIMEOUT).await;
            if let Some(control) = weak.upgrade() {
                control.stop_if(generation, "timeout");
            }
        });
        generation
    }

    pub fn check_keywords(&self, keywords: &[String]) -> Result<Vec<KeywordCheck>, String> {
        let keywords: Vec<Keyword> = keywords.iter().map(|s| Keyword::Phrase(s.clone())).collect();
        islet_audio::check_keywords(&self.base, &self.models_dir, &keywords).map_err(|e| e.to_string())
    }

    /// Áp cấu hình từ đánh thức mới cho bộ dò thường. Không có lớp âm thanh thì chỉ lưu, áp lúc daemon chạy lại.
    pub fn apply(&self, wake: &WakeConfig) -> Result<(), String> {
        match &self.engine {
            Some(engine) => engine.set_wake(wake.clone()).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }

    /// Áp cấu hình ASR mới ngay lúc chạy. Không có lớp âm thanh thì chỉ lưu, áp lúc daemon chạy lại.
    pub fn apply_asr(&self, asr: &AsrConfig) -> Result<(), String> {
        match &self.engine {
            Some(engine) => engine.set_asr(asr.clone()).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }

    /// Lỗi ASR online gần nhất (nếu có).
    pub fn last_asr_online_error(&self) -> Option<String> {
        self.engine.as_ref().and_then(|e| e.last_asr_online_error())
    }

    pub fn testing(&self) -> bool {
        self.lock().kind == Some(Kind::Test)
    }

    pub fn enrolling(&self) -> bool {
        self.lock().kind == Some(Kind::Enroll)
    }

    fn engine(&self) -> Result<&Arc<Engine>, String> {
        self.engine.as_ref().ok_or_else(|| "lớp âm thanh không chạy".into())
    }

    /// Bắt đầu nghe thử; trả số thế hệ để dừng đúng lần thử này. Đang ghi mẫu giọng thì bỏ lần ghi đó.
    pub fn start_test(self: &Arc<Self>, wake: &WakeConfig) -> Result<u64, String> {
        self.engine()?.start_wake_test(wake.clone()).map_err(|e| e.to_string())?;
        Ok(self.begin(Kind::Test, None))
    }

    /// Bắt đầu ghi `needed` mẫu giọng; trả số thế hệ và nơi nhận các đoạn khi đủ. Đang nghe thử thì dừng thử.
    pub fn start_enroll(self: &Arc<Self>, needed: usize) -> Result<(u64, oneshot::Receiver<Enrolled>), String> {
        self.engine()?.start_enroll(needed).map_err(|e| e.to_string())?;
        let (tx, rx) = oneshot::channel();
        Ok((self.begin(Kind::Enroll, Some(tx)), rx))
    }

    /// Engine báo đã đủ mẫu (và đã tự thoát chế độ ghi): chuyển các đoạn cho dịch vụ cài đặt lưu.
    fn enroll_finished(&self, enrolled: Enrolled) {
        let done = {
            let mut s = self.lock();
            if s.kind != Some(Kind::Enroll) {
                return;
            }
            s.kind = None;
            s.done.take()
        };
        if let Some(done) = done {
            let _ = done.send(enrolled);
        }
    }

    /// Dừng việc đang chạy (nghe thử hay ghi mẫu), nếu có.
    pub fn stop(&self, reason: &str) {
        let generation = {
            let s = self.lock();
            if s.kind.is_none() {
                return;
            }
            s.generation
        };
        self.stop_if(generation, reason);
    }

    /// Dừng nghe thử nếu đang thử.
    pub fn stop_test(&self, reason: &str) {
        if self.testing() {
            self.stop(reason);
        }
    }

    /// Dừng ghi mẫu giọng nếu đang ghi; các mẫu đã nhận bị bỏ.
    pub fn stop_enroll(&self, reason: &str) {
        if self.enrolling() {
            self.stop(reason);
        }
    }

    /// Dừng việc đang chạy nếu đây vẫn là lần `generation`.
    pub fn stop_if(&self, generation: u64, reason: &str) {
        let kind = {
            let mut s = self.lock();
            let Some(kind) = s.kind.filter(|_| s.generation == generation) else { return };
            s.kind = None;
            s.done = None;
            kind
        };
        if let Some(engine) = &self.engine {
            match kind {
                Kind::Test => engine.stop_wake_test(),
                Kind::Enroll => engine.stop_enroll(),
            }
        }
        self.notify(Self::stopped(kind, reason));
    }

    /// Lõi đổi chế độ nghe. Sang `Listen` trong lúc đang thử hay ghi mẫu (phím tắt, câu gõ) thì dừng việc đó trước.
    pub fn core_mode(&self, mode: AudioMode) {
        if mode != AudioMode::Listen {
            return;
        }
        let kind = self.lock().kind;
        match kind {
            Some(Kind::Test) => self.stop("Islet được gọi nên dừng nghe thử"),
            Some(Kind::Enroll) => self.stop("Islet được gọi nên dừng ghi mẫu giọng"),
            None => {}
        }
    }
}

/// Đọc mục `[audio]` của cấu hình.
pub fn audio_config(cfg: &Config) -> Result<AudioConfig> {
    let mut acfg: AudioConfig =
        toml::Value::Table(cfg.audio.clone()).try_into().context("mục [audio] trong cấu hình sai")?;
    acfg.models_dir = crate::config::expand_tilde(&acfg.models_dir);
    acfg.wake.voice_samples = acfg.wake.voice_samples.iter().map(|p| crate::config::expand_tilde(p)).collect();
    Ok(acfg)
}

/// `[audio.wake]` và thư mục model của cấu hình, dùng khi lớp âm thanh không mở được.
pub fn wake_base(cfg: &Config) -> (WakeConfig, PathBuf) {
    match audio_config(cfg) {
        Ok(a) => (a.wake, a.models_dir),
        Err(_) => (WakeConfig::default(), AudioConfig::default().models_dir),
    }
}

/// Mở engine. `wav`: đọc file thay micro (theo nhịp thật), để thử cả đường đi mà không cần nói. `wake`: cấu hình
/// từ đánh thức hiệu lực (đã đè cài đặt trong cửa sổ cài đặt).
pub fn start(
    cfg: &Config,
    wav: Option<PathBuf>,
    nlu: &Arc<Nlu>,
    inputs: UnboundedSender<Input>,
    ui: UnboundedSender<UiMsg>,
    wake: &WakeConfig,
    asr: &AsrConfig,
) -> Result<(Box<dyn AudioPort>, Arc<WakeControl>)> {
    let mut acfg = audio_config(cfg)?;
    let base = acfg.wake.clone();
    let models_dir = acfg.models_dir.clone();
    acfg.wake = wake.clone();
    acfg.asr = asr.clone();
    let source = match wav {
        Some(path) => Source::File { path, realtime: true },
        None => Source::Microphone,
    };
    let events_ui = ui.clone();
    let (enroll_tx, mut enroll_rx) = unbounded_channel();
    let engine = Engine::start(acfg, source, move |ev| forward(&inputs, &events_ui, &enroll_tx, ev))
        .context("không khởi động được lớp âm thanh")?;
    let engine = Arc::new(engine);
    engine.set_hotwords(nlu.hotwords());

    // Tên app nạp từ extension làm đổi hotword: đưa bản mới cho ASR.
    let (weak, nlu, mut changes) = (Arc::downgrade(&engine), nlu.clone(), nlu.subscribe());
    tokio::spawn(async move {
        while changes.changed().await.is_ok() {
            let Some(engine) = weak.upgrade() else { break };
            engine.set_hotwords(nlu.hotwords());
        }
    });
    let control = Arc::new(WakeControl::new(engine.clone(), ui, base, models_dir));
    // Ghi mẫu đủ: engine chạy trên luồng riêng, chuyển qua đây cho tay cầm.
    let weak = Arc::downgrade(&control);
    tokio::spawn(async move {
        while let Some(enrolled) = enroll_rx.recv().await {
            let Some(control) = weak.upgrade() else { break };
            control.enroll_finished(enrolled);
        }
    });
    Ok((Box::new(AudioBridge { engine, wake: control.clone() }), control))
}

/// Chạy trên luồng âm thanh: chỉ đẩy sang kênh của lõi hay giao diện, không chặn.
fn forward(
    inputs: &UnboundedSender<Input>,
    ui: &UnboundedSender<UiMsg>,
    enrolled: &UnboundedSender<Enrolled>,
    ev: AudioEvent,
) {
    let evt = match ev {
        AudioEvent::Wake { keyword } => {
            tracing::debug!(keyword, "nghe thấy từ đánh thức");
            AudioEvt::Wake
        }
        AudioEvent::Level(l) => AudioEvt::Level(l),
        AudioEvent::Utterance(u) => {
            tracing::debug!(text = %u.text, mode = ?u.mode, audio_ms = u.audio_ms, decode_ms = u.decode_ms, "nghe được câu");
            AudioEvt::Utterance { text: u.text }
        }
        AudioEvent::NoSpeech => AudioEvt::NoSpeech,
        AudioEvent::Error(e) => AudioEvt::Error(e),
        AudioEvent::Ready { input } => {
            tracing::info!(input, "đã mở nguồn âm thanh");
            return;
        }
        AudioEvent::InputEnded => {
            tracing::info!("hết file âm thanh");
            return;
        }
        // Chữ nghe được trong lúc thử chỉ đi qua tín hiệu D-Bus, không ghi log ở mức info.
        AudioEvent::WakeTest(test) => {
            let msg = match test {
                WakeTestEvent::Heard { text, tokens, is_final } => {
                    tracing::debug!(text = %text, is_final, "nghe thử từ đánh thức");
                    UiMsg::WakeTestHeard { text, tokens, is_final }
                }
                WakeTestEvent::Hit { keyword, phrase } => {
                    tracing::debug!(keyword = %keyword, "nghe thử bắt được từ đánh thức");
                    UiMsg::WakeTestHit { keyword, phrase }
                }
                WakeTestEvent::Level(l) => UiMsg::WakeTestLevel(f64::from(l)),
                WakeTestEvent::Score { score, threshold } => {
                    tracing::debug!(score, threshold, "nghe thử: điểm khớp mẫu giọng");
                    UiMsg::WakeTestScore { score: f64::from(score), threshold: f64::from(threshold) }
                }
            };
            let _ = ui.send(msg);
            return;
        }
        AudioEvent::Enroll(e) => {
            let msg = match e {
                EnrollEvent::Level(l) => UiMsg::WakeTestLevel(f64::from(l)),
                EnrollEvent::Step(EnrollStep::Accepted { count }) => {
                    UiMsg::VoiceEnrollStep { accepted: true, count: count as u32, message: String::new() }
                }
                EnrollEvent::Step(EnrollStep::Rejected { count, reason }) => {
                    UiMsg::VoiceEnrollStep { accepted: false, count: count as u32, message: reason }
                }
                EnrollEvent::Done { clips, consistency } => {
                    let _ = enrolled.send(Enrolled { clips, consistency });
                    return;
                }
            };
            let _ = ui.send(msg);
            return;
        }
        AudioEvent::SpeechStart | AudioEvent::ModeChanged(_) => return,
    };
    let _ = inputs.send(Input::Audio(evt));
}
