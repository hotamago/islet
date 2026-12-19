//! Dò từ đánh thức liên tục bằng KWS của sherpa-onnx.

use std::path::Path;

use sherpa_onnx::{KeywordSpotter, KeywordSpotterConfig, OnlineModelConfig, OnlineStream, OnlineTransducerModelConfig};

use crate::config::WakeConfig;
use crate::keywords::{Tokenizer, keywords_buf};
use crate::models::{model_dir, path_str, pick_onnx, require, token_set};
use crate::{AudioError, SAMPLE_RATE};

/// Một lần bắt được từ khoá.
#[derive(Clone, Debug, PartialEq)]
pub struct WakeHit {
    /// Nhãn từ khoá (`HEY_X_BOT`).
    pub keyword: String,
    /// Vị trí mẫu (tính từ lúc bắt đầu thu) ước lượng là cuối từ khoá.
    pub end_sample: u64,
}

pub struct WakeDetector {
    kws: KeywordSpotter,
    stream: OnlineStream,
    /// Vị trí mẫu tuyệt đối ứng với đầu `stream` hiện tại.
    origin: u64,
    /// Số mẫu đã đưa vào `stream`.
    fed: u64,
}

// SAFETY: KeywordSpotter là Send; OnlineStream chỉ là con trỏ tới đối tượng C, chỉ dùng trong một luồng
// (luồng engine) và đi cùng spotter của nó.
unsafe impl Send for WakeDetector {}

/// Thời lượng ước lượng của token cuối, cộng vào mốc thời gian của nó để ra điểm kết thúc từ khoá.
const LAST_TOKEN_SEC: f32 = 0.25;

impl WakeDetector {
    pub fn new(cfg: &WakeConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        let tokens = require(&dir, "tokens.txt")?;
        let tok = Tokenizer::for_model_dir(&dir)?;
        let buf = keywords_buf(&tok, &token_set(&tokens)?, &cfg.keywords)?;
        let variant = cfg.variant.as_deref();
        let config = KeywordSpotterConfig {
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
            keywords_threshold: cfg.threshold,
            keywords_score: cfg.boost,
            keywords_buf: Some(buf),
            ..Default::default()
        };
        let kws = KeywordSpotter::create(&config)
            .ok_or_else(|| AudioError::Model(format!("không tạo được KWS từ {}", dir.display())))?;
        let stream = kws.create_stream();
        Ok(Self { kws, stream, origin: 0, fed: 0 })
    }

    /// Đưa thêm mẫu vào; trả về từ khoá nếu vừa bắt được. `pos_after` là vị trí tuyệt đối sau đoạn này.
    pub fn accept(&mut self, samples: &[f32], pos_after: u64) -> Option<WakeHit> {
        if self.fed == 0 {
            self.origin = pos_after.saturating_sub(samples.len() as u64);
        }
        self.stream.accept_waveform(SAMPLE_RATE as i32, samples);
        self.fed += samples.len() as u64;
        let mut hit = None;
        while self.kws.is_ready(&self.stream) {
            self.kws.decode(&self.stream);
            if let Some(r) = self.kws.get_result(&self.stream)
                && !r.keyword.is_empty()
            {
                let last = r.timestamps.last().copied().unwrap_or(0.0) + LAST_TOKEN_SEC;
                let end = self.origin + (last.max(0.0) * SAMPLE_RATE as f32) as u64;
                tracing::debug!(
                    keyword = %r.keyword,
                    tokens = ?r.tokens,
                    timestamps = ?r.timestamps,
                    origin = self.origin,
                    fed = self.fed,
                    pos = pos_after,
                    "KWS bắt được"
                );
                hit = Some(WakeHit { keyword: r.keyword, end_sample: end.min(pos_after) });
                // Luồng mới sau mỗi lần bắt: mốc thời gian lại tính từ đầu, không bắt lặp.
                self.reset();
                break;
            }
        }
        hit
    }

    /// Bỏ trạng thái giải mã, bắt đầu luồng mới.
    pub fn reset(&mut self) {
        self.stream = self.kws.create_stream();
        self.fed = 0;
    }
}
