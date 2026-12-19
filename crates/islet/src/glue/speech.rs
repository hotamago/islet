//! Nối bộ đọc thành tiếng của `islet-audio` vào lõi và cung cấp tay cầm đổi cấu hình lúc chạy cho cửa sổ cài đặt.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use islet_audio::{SpeakEvent, Speaker, TtsConfig};
use tokio::sync::mpsc::UnboundedSender;

use crate::core::{Input, SpeechEvt, SpeechPort};

/// Tay cầm cho dịch vụ cài đặt đổi giọng đọc ngay lúc chạy hoặc đọc thử.
pub struct SpeechControl {
    speaker: Option<Arc<Speaker>>,
}

impl SpeechControl {
    pub fn disabled() -> Self {
        Self { speaker: None }
    }

    pub fn new(speaker: Arc<Speaker>) -> Self {
        Self { speaker: Some(speaker) }
    }

    pub fn reconfigure(&self, cfg: TtsConfig) {
        if let Some(s) = &self.speaker {
            s.reconfigure(cfg);
        }
    }

    pub fn test_say(&self, text: &str) -> Result<(), String> {
        let s = self.speaker.as_ref().ok_or_else(|| "bộ đọc thành tiếng đang tắt".to_owned())?;
        // Dùng mã lớn để không đụng số thứ tự `speech_seq` của lõi.
        s.say(u64::MAX / 2, text);
        Ok(())
    }

    pub fn last_online_error(&self) -> Option<String> {
        self.speaker.as_ref().and_then(|s| s.last_online_error())
    }
}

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

/// Chạy bộ đọc với `TtsConfig` hiệu lực (đã đè cài đặt lưu trong SQLite và nạp API key nếu có).
pub fn start(
    tts: TtsConfig,
    models_dir: PathBuf,
    inputs: UnboundedSender<Input>,
) -> Result<(Box<dyn SpeechPort>, Arc<SpeechControl>)> {
    let speaker = Arc::new(
        Speaker::start(tts, models_dir, move |e| {
            let evt = match e {
                SpeakEvent::Level(l) => SpeechEvt::Level(l),
                SpeakEvent::Finished(id) => SpeechEvt::Finished(id),
                SpeakEvent::Error(e) => SpeechEvt::Error(e),
            };
            let _ = inputs.send(Input::Speech(evt));
        })
        .context("không chạy được bộ đọc thành tiếng")?,
    );
    Ok((Box::new(SpeechBridge { speaker: speaker.clone() }), Arc::new(SpeechControl::new(speaker))))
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
