//! Nối `islet-audio` vào lõi: chạy engine (micro hoặc file wav), chuyển sự kiện thành `Input`, đổi chế độ theo lõi.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use islet_audio::{AudioConfig, AudioEvent, Engine, Input as Source, Mode};
use tokio::sync::mpsc::UnboundedSender;

use super::nlu::Nlu;
use crate::config::Config;
use crate::core::{AudioEvt, AudioMode, AudioPort, Input};

pub struct AudioBridge {
    engine: Arc<Engine>,
}

impl AudioPort for AudioBridge {
    fn set_mode(&mut self, mode: AudioMode) {
        self.engine.set_mode(match mode {
            AudioMode::WaitWake => Mode::WaitWake,
            AudioMode::Listen => Mode::Listen,
            AudioMode::Barge => Mode::Barge,
        });
    }
}

/// Đọc mục `[audio]` của cấu hình.
pub fn audio_config(cfg: &Config) -> Result<AudioConfig> {
    let mut acfg: AudioConfig =
        toml::Value::Table(cfg.audio.clone()).try_into().context("mục [audio] trong cấu hình sai")?;
    acfg.models_dir = crate::config::expand_tilde(&acfg.models_dir);
    Ok(acfg)
}

/// Mở engine. `wav`: đọc file thay micro (theo nhịp thật), để thử cả đường đi mà không cần nói.
pub fn start(
    cfg: &Config,
    wav: Option<PathBuf>,
    nlu: &Arc<Nlu>,
    inputs: UnboundedSender<Input>,
) -> Result<Box<dyn AudioPort>> {
    let acfg = audio_config(cfg)?;
    let source = match wav {
        Some(path) => Source::File { path, realtime: true },
        None => Source::Microphone,
    };
    let engine =
        Engine::start(acfg, source, move |ev| forward(&inputs, ev)).context("không khởi động được lớp âm thanh")?;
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
    Ok(Box::new(AudioBridge { engine }))
}

/// Chạy trên luồng âm thanh: chỉ đẩy sang kênh của lõi, không chặn.
fn forward(inputs: &UnboundedSender<Input>, ev: AudioEvent) {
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
        AudioEvent::SpeechStart | AudioEvent::ModeChanged(_) => return,
    };
    let _ = inputs.send(Input::Audio(evt));
}
