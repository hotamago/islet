//! Nối các crate islet-nlu, islet-audio, islet-claude, islet-acp vào các cổng của lõi.

pub mod acp;
pub mod agent;
pub mod audio;
pub mod claude;
pub mod nlu;
pub mod speech;

pub use nlu::{Nlu, load_actions, load_nlu, watch_shell_apps};

use std::path::PathBuf;
use std::sync::Arc;

use islet_audio::WakeConfig;
use tokio::sync::mpsc::UnboundedSender;

use crate::bus::UiMsg;
use crate::config::Config;
use crate::core::{AgentPort, AudioEvt, AudioMode, AudioPort, Input, SpeechPort};
use crate::store::Store;

pub use agent::{AgentControl, initial_yolo};
pub use audio::WakeControl;

struct NoAudio;
impl AudioPort for NoAudio {
    fn set_mode(&mut self, _mode: AudioMode) {}
}

pub fn no_audio() -> Box<dyn AudioPort> {
    Box::new(NoAudio)
}

/// Âm thanh không mở được (thiếu model, lỗi micro lúc khởi động): daemon vẫn chạy để dùng phím tắt và gõ chữ, còn
/// mỗi lần cần nghe thì báo lỗi lên hòn đảo thay vì đứng chờ.
struct BrokenAudio {
    reason: String,
    inputs: UnboundedSender<Input>,
}
impl AudioPort for BrokenAudio {
    fn set_mode(&mut self, mode: AudioMode) {
        if mode == AudioMode::Listen {
            let _ = self.inputs.send(Input::Audio(AudioEvt::Error(self.reason.clone())));
        }
    }
}

pub fn start_audio(
    cfg: &Config,
    wav: Option<PathBuf>,
    nlu: &Arc<Nlu>,
    inputs: UnboundedSender<Input>,
    ui: UnboundedSender<UiMsg>,
    wake: &WakeConfig,
    asr: &islet_audio::AsrConfig,
) -> (Box<dyn AudioPort>, Arc<WakeControl>) {
    match audio::start(cfg, wav, nlu, inputs.clone(), ui, wake, asr) {
        Ok((a, w)) => (a, w),
        Err(e) => {
            tracing::error!("lớp âm thanh không chạy, chỉ dùng được phím tắt và gõ chữ: {e:#}");
            let (base, models_dir) = audio::wake_base(cfg);
            (
                Box::new(BrokenAudio { reason: format!("{e:#}"), inputs }),
                Arc::new(WakeControl::disabled(base, models_dir)),
            )
        }
    }
}

pub fn start_agent(
    cfg: &Config,
    store: &Arc<Store>,
    inputs: UnboundedSender<Input>,
    ui: UnboundedSender<UiMsg>,
    enabled: bool,
    yolo: Arc<std::sync::atomic::AtomicBool>,
) -> (Box<dyn AgentPort>, AgentControl) {
    agent::start(cfg, store, inputs, ui, enabled, yolo)
}

pub use speech::{SpeechControl, no_speech};

/// Bộ đọc thành tiếng; thiếu giọng hay espeak-ng thì daemon vẫn chạy, chỉ không đọc.
pub fn start_speech(
    cfg: &Config,
    tts: islet_audio::TtsConfig,
    models_dir: std::path::PathBuf,
    inputs: UnboundedSender<Input>,
) -> (Box<dyn SpeechPort>, Arc<SpeechControl>) {
    if !cfg.speech.enabled {
        return (no_speech(), Arc::new(SpeechControl::disabled()));
    }
    match speech::start(tts, models_dir, inputs) {
        Ok(pair) => pair,
        Err(e) => {
            tracing::warn!("không đọc thành tiếng được: {e:#}");
            (no_speech(), Arc::new(SpeechControl::disabled()))
        }
    }
}
