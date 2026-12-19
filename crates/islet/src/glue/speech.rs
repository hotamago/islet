//! Nối bộ đọc thành tiếng của `islet-audio` vào lõi.

use std::sync::Arc;

use anyhow::{Context, Result};
use islet_audio::{SpeakEvent, Speaker};
use tokio::sync::mpsc::UnboundedSender;

use super::audio::audio_config;
use crate::config::Config;
use crate::core::{Input, SpeechEvt, SpeechPort};

pub struct SpeechBridge {
    speaker: Arc<Speaker>,
}

impl SpeechPort for SpeechBridge {
    fn available(&self) -> bool {
        true
    }
    fn say(&mut self, id: u64, text: &str) {
        tracing::debug!(id, text, "đọc");
        self.speaker.say(id, text);
    }
    fn stop(&mut self) {
        self.speaker.stop();
    }
    fn warm(&mut self) {
        self.speaker.warm();
    }
    fn earcon(&mut self, kind: islet_audio::Earcon) {
        self.speaker.play_earcon(kind);
    }
}

impl Drop for SpeechBridge {
    fn drop(&mut self) {
        self.speaker.shutdown();
    }
}

/// Chạy bộ đọc. Giọng chỉ nạp ở lần đọc đầu; ở đây chỉ kiểm có đủ file và espeak-ng.
pub fn start(cfg: &Config, inputs: UnboundedSender<Input>) -> Result<Box<dyn SpeechPort>> {
    let acfg = audio_config(cfg)?;
    let speaker = Speaker::start(acfg.tts, acfg.models_dir, move |e| {
        let evt = match e {
            SpeakEvent::Level(l) => SpeechEvt::Level(l),
            SpeakEvent::Finished(id) => SpeechEvt::Finished(id),
            SpeakEvent::Error(e) => SpeechEvt::Error(e),
        };
        let _ = inputs.send(Input::Speech(evt));
    })
    .context("không chạy được bộ đọc thành tiếng")?;
    Ok(Box::new(SpeechBridge { speaker: Arc::new(speaker) }))
}

struct NoSpeech;
impl SpeechPort for NoSpeech {
    fn available(&self) -> bool {
        false
    }
    fn say(&mut self, _id: u64, _text: &str) {}
    fn stop(&mut self) {}
}

pub fn no_speech() -> Box<dyn SpeechPort> {
    Box::new(NoSpeech)
}
