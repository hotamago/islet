//! Nghe thử từ đánh thức: giải mã micro bằng chính model KWS như một bộ nhận dạng streaming thường, để xem model
//! nghe ra gì. Chỉ dùng trong chế độ nghe thử của engine.

use std::path::Path;

use sherpa_onnx::{
    OnlineModelConfig, OnlineRecognizer, OnlineRecognizerConfig, OnlineStream, OnlineTransducerModelConfig,
};

use crate::config::WakeConfig;
use crate::engine::WakeTestEvent;
use crate::models::{model_dir, path_str, pick_onnx, require};
use crate::{AudioError, SAMPLE_RATE};

/// Bộ giải mã nghe thử: cùng encoder, decoder, joiner, `tokens.txt` của model KWS, giải mã tham lam, không endpoint.
pub(crate) struct WakeProbe {
    rec: OnlineRecognizer,
    stream: OnlineStream,
    /// Chữ của lần giải mã trước, để chỉ phát khi chữ đổi.
    last_text: String,
}

impl WakeProbe {
    pub(crate) fn new(cfg: &WakeConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        let tokens = require(&dir, "tokens.txt")?;
        let variant = cfg.variant.as_deref();
        let config = OnlineRecognizerConfig {
            model_config: OnlineModelConfig {
                transducer: OnlineTransducerModelConfig {
                    encoder: path_str(&pick_onnx(&dir, "encoder", variant, true)?),
                    decoder: path_str(&pick_onnx(&dir, "decoder", variant, false)?),
                    joiner: path_str(&pick_onnx(&dir, "joiner", variant, true)?),
                },
                tokens: path_str(&tokens),
                num_threads: cfg.num_threads.max(1),
                ..Default::default()
            },
            decoding_method: Some("greedy_search".into()),
            enable_endpoint: false,
            ..Default::default()
        };
        let rec = OnlineRecognizer::create(&config)
            .ok_or_else(|| AudioError::Model(format!("không tạo được bộ nhận dạng từ {}", dir.display())))?;
        let stream = rec.create_stream();
        Ok(Self { rec, stream, last_text: String::new() })
    }

    /// Đưa thêm mẫu vào; trả `Heard` mỗi khi chữ đổi.
    pub(crate) fn accept(&mut self, samples: &[f32]) -> Vec<WakeTestEvent> {
        self.stream.accept_waveform(SAMPLE_RATE as i32, samples);
        self.decode_ready();
        let mut out = Vec::new();
        if let Some(r) = self.rec.get_result(&self.stream)
            && r.text != self.last_text
        {
            self.last_text = r.text.clone();
            if !r.text.is_empty() {
                out.push(WakeTestEvent::Heard { text: r.text, tokens: r.tokens.join(" "), is_final: false });
            }
        }
        out
    }

    /// Cổng VAD đóng: giải mã nốt phần còn lại, phát lần cuối với `is_final: true` nếu chữ không rỗng, rồi reset.
    pub(crate) fn finish(&mut self) -> Option<WakeTestEvent> {
        self.stream.input_finished();
        self.decode_ready();
        let out = self.rec.get_result(&self.stream).and_then(|r| {
            (!r.text.is_empty()).then(|| WakeTestEvent::Heard {
                text: r.text,
                tokens: r.tokens.join(" "),
                is_final: true,
            })
        });
        self.reset();
        out
    }

    /// Bỏ trạng thái giải mã, bắt đầu luồng mới.
    pub(crate) fn reset(&mut self) {
        self.stream = self.rec.create_stream();
        self.last_text.clear();
    }

    fn decode_ready(&self) {
        while self.rec.is_ready(&self.stream) {
            self.rec.decode(&self.stream);
        }
    }
}
