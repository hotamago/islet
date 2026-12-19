//! Nối các crate islet-nlu, islet-audio, islet-claude vào các cổng của lõi.

pub mod audio;
pub mod claude;
pub mod nlu;
pub mod speech;

pub use nlu::{Nlu, load_actions, load_nlu, watch_shell_apps};

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc::UnboundedSender;

use crate::config::Config;
use crate::core::{AudioEvt, AudioMode, AudioPort, ClaudePort, Input, SpeechPort};
use crate::store::Store;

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
) -> Box<dyn AudioPort> {
    match audio::start(cfg, wav, nlu, inputs.clone()) {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("lớp âm thanh không chạy, chỉ dùng được phím tắt và gõ chữ: {e:#}");
            Box::new(BrokenAudio { reason: format!("{e:#}"), inputs })
        }
    }
}

struct NoClaude;
impl ClaudePort for NoClaude {
    fn available(&self) -> bool {
        false
    }
    fn send(&mut self, _text: String) {}
    fn respond(&mut self, _id: String, _allow: bool) {}
    fn interrupt(&mut self) {}
}

pub fn no_claude() -> Box<dyn ClaudePort> {
    Box::new(NoClaude)
}

pub fn start_claude(cfg: &Config, store: &Arc<Store>, inputs: UnboundedSender<Input>) -> Box<dyn ClaudePort> {
    claude::start(cfg, store, inputs)
}

pub use speech::no_speech;

/// Bộ đọc thành tiếng; thiếu giọng hay espeak-ng thì daemon vẫn chạy, chỉ không đọc.
pub fn start_speech(cfg: &Config, inputs: UnboundedSender<Input>) -> Box<dyn SpeechPort> {
    if !cfg.speech.enabled {
        return no_speech();
    }
    match speech::start(cfg, inputs) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("không đọc thành tiếng được: {e:#}");
            no_speech()
        }
    }
}
