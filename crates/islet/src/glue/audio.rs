//! Nối `islet-audio` vào lõi: chạy engine (micro hoặc file wav), chuyển sự kiện thành `Input`, đổi chế độ theo lõi,
//! và giữ tay cầm cho dịch vụ cài đặt (đổi từ đánh thức, nghe thử).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use islet_audio::{
    AudioConfig, AudioEvent, Engine, Input as Source, Keyword, KeywordCheck, Mode, WakeConfig, WakeTestEvent,
};
use tokio::sync::mpsc::UnboundedSender;

use super::nlu::Nlu;
use crate::bus::UiMsg;
use crate::config::Config;
use crate::core::{AudioEvt, AudioMode, AudioPort, Input};

/// Thời gian tối đa của một lần nghe thử.
const WAKE_TEST_TIMEOUT: Duration = Duration::from_secs(120);

pub struct AudioBridge {
    engine: Arc<Engine>,
    wake: Arc<WakeControl>,
}

impl AudioPort for AudioBridge {
    fn set_mode(&mut self, mode: AudioMode) {
        // Lõi gọi (phím tắt, câu gõ) trong lúc đang nghe thử: dừng thử trước, rồi mới nghe câu.
        self.wake.core_mode(mode);
        self.engine.set_mode(match mode {
            AudioMode::WaitWake => Mode::WaitWake,
            AudioMode::Listen => Mode::Listen,
            AudioMode::Barge => Mode::Barge,
        });
    }
}

/// Tay cầm của dịch vụ cài đặt: kiểm cách viết, áp cấu hình mới, bắt đầu và dừng nghe thử.
pub struct WakeControl {
    engine: Option<Arc<Engine>>,
    ui: Option<UnboundedSender<UiMsg>>,
    /// `[audio.wake]` của `config.toml`: model và các tham số khác để kiểm cách viết.
    base: WakeConfig,
    models_dir: PathBuf,
    test: Mutex<TestState>,
}

#[derive(Default)]
struct TestState {
    running: bool,
    generation: u64,
}

impl WakeControl {
    fn new(engine: Arc<Engine>, ui: UnboundedSender<UiMsg>, base: WakeConfig, models_dir: PathBuf) -> Self {
        Self { engine: Some(engine), ui: Some(ui), base, models_dir, test: Mutex::new(TestState::default()) }
    }

    /// Không có lớp âm thanh (`--no-audio` hay engine lỗi): vẫn kiểm được cách viết, nhưng không nghe thử được.
    pub fn disabled(base: WakeConfig, models_dir: PathBuf) -> Self {
        Self { engine: None, ui: None, base, models_dir, test: Mutex::new(TestState::default()) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, TestState> {
        self.test.lock().unwrap_or_else(|e| e.into_inner())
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

    pub fn testing(&self) -> bool {
        self.lock().running
    }

    /// Bắt đầu nghe thử; trả số thế hệ để dừng đúng lần thử này.
    pub fn start_test(self: &Arc<Self>, wake: &WakeConfig) -> Result<u64, String> {
        let Some(engine) = &self.engine else {
            return Err("lớp âm thanh không chạy".into());
        };
        engine.start_wake_test(wake.clone()).map_err(|e| e.to_string())?;
        let generation = {
            let mut test = self.lock();
            test.running = true;
            test.generation += 1;
            test.generation
        };
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(WAKE_TEST_TIMEOUT).await;
            if let Some(control) = weak.upgrade() {
                control.stop_if(generation, "timeout");
            }
        });
        Ok(generation)
    }

    /// Dừng nghe thử nếu đang thử.
    pub fn stop(&self, reason: &str) {
        let generation = {
            let test = self.lock();
            if !test.running {
                return;
            }
            test.generation
        };
        self.stop_if(generation, reason);
    }

    /// Dừng nghe thử nếu đây vẫn là lần thử `generation`.
    pub fn stop_if(&self, generation: u64, reason: &str) {
        {
            let mut test = self.lock();
            if !test.running || test.generation != generation {
                return;
            }
            test.running = false;
        }
        if let Some(engine) = &self.engine {
            engine.stop_wake_test();
        }
        if let Some(ui) = &self.ui {
            let _ = ui.send(UiMsg::WakeTestStopped(reason.to_owned()));
        }
    }

    /// Lõi đổi chế độ nghe. Sang `Listen` trong lúc đang thử (phím tắt, câu gõ) thì dừng thử trước.
    pub fn core_mode(&self, mode: AudioMode) {
        if mode == AudioMode::Listen && self.testing() {
            self.stop("Islet được gọi nên dừng nghe thử");
        }
    }
}

/// Đọc mục `[audio]` của cấu hình.
pub fn audio_config(cfg: &Config) -> Result<AudioConfig> {
    let mut acfg: AudioConfig =
        toml::Value::Table(cfg.audio.clone()).try_into().context("mục [audio] trong cấu hình sai")?;
    acfg.models_dir = crate::config::expand_tilde(&acfg.models_dir);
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
) -> Result<(Box<dyn AudioPort>, Arc<WakeControl>)> {
    let mut acfg = audio_config(cfg)?;
    let base = acfg.wake.clone();
    let models_dir = acfg.models_dir.clone();
    acfg.wake = wake.clone();
    let source = match wav {
        Some(path) => Source::File { path, realtime: true },
        None => Source::Microphone,
    };
    let events_ui = ui.clone();
    let engine = Engine::start(acfg, source, move |ev| forward(&inputs, &events_ui, ev))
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
    Ok((Box::new(AudioBridge { engine, wake: control.clone() }), control))
}

/// Chạy trên luồng âm thanh: chỉ đẩy sang kênh của lõi hay giao diện, không chặn.
fn forward(inputs: &UnboundedSender<Input>, ui: &UnboundedSender<UiMsg>, ev: AudioEvent) {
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
            };
            let _ = ui.send(msg);
            return;
        }
        AudioEvent::SpeechStart | AudioEvent::ModeChanged(_) => return,
    };
    let _ = inputs.send(Input::Audio(evt));
}
