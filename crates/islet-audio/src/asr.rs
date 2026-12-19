//! Nhận dạng tiếng Việt: Zipformer transducer offline của sherpa-onnx, chạy trên từng câu VAD cắt ra.

use std::path::Path;
use std::time::Instant;

use sherpa_onnx::{
    OfflineModelConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
};

use crate::config::AsrConfig;
use crate::keywords::hotwords_buf;
use crate::models::{model_dir, path_str, pick_onnx, require};
use crate::spm::SpmModel;
use crate::{AudioError, SAMPLE_RATE};

/// Kết quả một lần nhận dạng.
#[derive(Clone, Debug, PartialEq)]
pub struct Transcript {
    /// Chữ thường, NFC, khoảng trắng đơn. Rỗng nếu không nghe ra gì.
    pub text: String,
    /// Thời gian giải mã.
    pub decode_ms: u32,
}

/// Bộ nhận dạng câu. Tạo một lần, gọi `transcribe` cho từng câu.
pub struct Transcriber {
    rec: OfflineRecognizer,
    spm: SpmModel,
    hotwords: String,
    hotwords_score: f32,
}

/// Các file của model ASR, tìm sẵn để kiểm lúc khởi động mà chưa nạp.
struct AsrFiles {
    dir: std::path::PathBuf,
    encoder: std::path::PathBuf,
    decoder: std::path::PathBuf,
    joiner: std::path::PathBuf,
    tokens: std::path::PathBuf,
    bpe: std::path::PathBuf,
}

impl AsrFiles {
    fn find(cfg: &AsrConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        Ok(Self {
            encoder: pick_onnx(&dir, "encoder", None, true)?,
            decoder: pick_onnx(&dir, "decoder", None, false)?,
            joiner: pick_onnx(&dir, "joiner", None, true)?,
            tokens: require(&dir, "tokens.txt")?,
            bpe: require(&dir, "bpe.model")?,
            dir,
        })
    }
}

impl Transcriber {
    /// Kiểm model có đủ file mà không nạp (nạp mất khoảng 0,5 s và 140 MB RAM).
    pub fn check(cfg: &AsrConfig, models_dir: &Path) -> Result<(), AudioError> {
        AsrFiles::find(cfg, models_dir).map(|_| ())
    }

    pub fn new(cfg: &AsrConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let f = AsrFiles::find(cfg, models_dir)?;
        let (dir, tokens) = (f.dir.clone(), f.tokens.clone());
        let spm = SpmModel::load(&f.bpe)?;
        // Có hotword thì phải giải mã modified_beam_search; chi phí thêm rất nhỏ với câu ngắn.
        let beam = cfg.hotwords_score > 0.0;
        let config = OfflineRecognizerConfig {
            model_config: OfflineModelConfig {
                transducer: OfflineTransducerModelConfig {
                    encoder: path_str(&f.encoder),
                    decoder: path_str(&f.decoder),
                    joiner: path_str(&f.joiner),
                },
                tokens: path_str(&tokens),
                num_threads: cfg.num_threads.max(1),
                model_type: Some("transducer".into()),
                debug: crate::models::sherpa_debug(),
                ..Default::default()
            },
            decoding_method: Some(if beam { "modified_beam_search" } else { "greedy_search" }.into()),
            max_active_paths: 4,
            hotwords_score: cfg.hotwords_score,
            ..Default::default()
        };
        let rec = OfflineRecognizer::create(&config).ok_or_else(|| {
            AudioError::Model(format!("không tạo được bộ nhận dạng từ {}", dir.display()))
        })?;
        Ok(Self { rec, spm, hotwords: String::new(), hotwords_score: cfg.hotwords_score })
    }

    /// Đặt danh sách cụm từ được ưu tiên khi giải mã (từ vựng của thư viện câu mẫu). Rỗng thì bỏ.
    pub fn set_hotwords(&mut self, phrases: &[String]) {
        self.hotwords = if self.hotwords_score > 0.0 {
            hotwords_buf(&self.spm, phrases, self.hotwords_score)
        } else {
            String::new()
        };
    }

    /// Nhận dạng một câu (mẫu 16 kHz mono, -1..1).
    pub fn transcribe(&self, samples: &[f32]) -> Transcript {
        let t0 = Instant::now();
        let stream = if self.hotwords.is_empty() {
            self.rec.create_stream()
        } else {
            self.rec.create_stream_with_hotwords(&self.hotwords)
        };
        // Stream offline chỉ nhận âm thanh một lần: gọi `accept_waveform` lần hai thì C++ ném ngoại lệ và
        // tiến trình bị huỷ. Không đệm số 0 vào cuối: im lặng tuyệt đối làm model bịa thêm chữ ("đồng ý kiến").
        // Phần đuôi là âm thanh thật sau câu, do VAD lấy thêm (`post_roll`).
        stream.accept_waveform(SAMPLE_RATE as i32, samples);
        self.rec.decode(&stream);
        let raw = stream.get_result().map(|r| r.text).unwrap_or_default();
        Transcript {
            text: normalize(&raw),
            decode_ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX),
        }
    }
}

/// Chữ model trả về là chữ hoa; đưa về chữ thường, gộp khoảng trắng.
pub(crate) fn normalize(raw: &str) -> String {
    raw.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}
