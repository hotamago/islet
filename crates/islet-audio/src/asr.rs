//! Nhận dạng giọng nói offline qua sherpa-onnx: tự nhận Zipformer transducer (tiếng Việt thuần, cực nhẹ)
//! hoặc Whisper ONNX (đa ngôn ngữ, mix Việt–Anh).

use std::path::{Path, PathBuf};
use std::time::Instant;

use sherpa_onnx::{
    OfflineModelConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
    OfflineWhisperModelConfig,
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
    spm: Option<SpmModel>,
    hotwords: String,
    hotwords_score: f32,
}

/// Các file của model ASR, tìm sẵn để kiểm lúc khởi động mà chưa nạp.
enum AsrFiles {
    Transducer { dir: PathBuf, encoder: PathBuf, decoder: PathBuf, joiner: PathBuf, tokens: PathBuf, bpe: PathBuf },
    Whisper { dir: PathBuf, encoder: PathBuf, decoder: PathBuf, tokens: PathBuf },
}

fn find_tokens(dir: &Path) -> Option<PathBuf> {
    let plain = dir.join("tokens.txt");
    if plain.is_file() {
        return Some(plain);
    }
    let mut matches: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("tokens.txt")))
        .collect();
    matches.sort();
    matches.into_iter().next()
}

/// Tìm file ONNX theo vai trò (`encoder`/`decoder`) cho model Whisper (tên dạng `base-encoder.int8.onnx`).
fn find_whisper_onnx(dir: &Path, role: &str) -> Result<PathBuf, AudioError> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| AudioError::Model(format!("không đọc được {}: {e}", dir.display())))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".onnx") && (n.starts_with(role) || n.contains(&format!("-{role}"))))
        })
        .collect();
    // Ưu tiên bản int8 trước bản fp32 để nhẹ RAM và nhanh trên CPU.
    files.sort_by_key(|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        (!name.contains(".int8."), name.to_owned())
    });
    files
        .into_iter()
        .next()
        .ok_or_else(|| AudioError::Model(format!("thiếu file {role}*.onnx trong {}", dir.display())))
}

impl AsrFiles {
    fn find(cfg: &AsrConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        // Có joiner*.onnx là Zipformer transducer; ngược lại nếu có encoder/decoder/tokens thì là Whisper ONNX.
        if let Ok(joiner) = pick_onnx(&dir, "joiner", None, true) {
            return Ok(Self::Transducer {
                encoder: pick_onnx(&dir, "encoder", None, true)?,
                decoder: pick_onnx(&dir, "decoder", None, false)?,
                joiner,
                tokens: require(&dir, "tokens.txt")?,
                bpe: require(&dir, "bpe.model")?,
                dir,
            });
        }
        let encoder = find_whisper_onnx(&dir, "encoder")?;
        let decoder = find_whisper_onnx(&dir, "decoder")?;
        let tokens =
            find_tokens(&dir).ok_or_else(|| AudioError::Model(format!("thiếu tokens.txt trong {}", dir.display())))?;
        Ok(Self::Whisper { dir, encoder, decoder, tokens })
    }
}

/// Liệt kê các thư mục model ASR (`asr-*`) hợp lệ trong `models_dir` (cả Zipformer lẫn Whisper).
pub fn list_asr_models(models_dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(models_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("asr-") {
            continue;
        }
        let cfg = AsrConfig { model: name.to_owned(), ..Default::default() };
        if AsrFiles::find(&cfg, models_dir).is_ok() {
            out.push(name.to_owned());
        }
    }
    out.sort();
    out
}

impl Transcriber {
    /// Kiểm model có đủ file mà không nạp (nạp mất khoảng 0,5 s và 140 MB RAM).
    pub fn check(cfg: &AsrConfig, models_dir: &Path) -> Result<(), AudioError> {
        AsrFiles::find(cfg, models_dir).map(|_| ())
    }

    pub fn new(cfg: &AsrConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let files = AsrFiles::find(cfg, models_dir)?;
        let (dir, config, spm, hotwords_score) = match files {
            AsrFiles::Transducer { dir, encoder, decoder, joiner, tokens, bpe } => {
                let spm = SpmModel::load(&bpe)?;
                // Có hotword thì phải giải mã modified_beam_search; chi phí thêm rất nhỏ với câu ngắn.
                let beam = cfg.hotwords_score > 0.0;
                let config = OfflineRecognizerConfig {
                    model_config: OfflineModelConfig {
                        transducer: OfflineTransducerModelConfig {
                            encoder: path_str(&encoder),
                            decoder: path_str(&decoder),
                            joiner: path_str(&joiner),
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
                (dir, config, Some(spm), cfg.hotwords_score)
            }
            AsrFiles::Whisper { dir, encoder, decoder, tokens } => {
                let lang = cfg.language.trim();
                let config = OfflineRecognizerConfig {
                    model_config: OfflineModelConfig {
                        whisper: OfflineWhisperModelConfig {
                            encoder: path_str(&encoder),
                            decoder: path_str(&decoder),
                            language: (!lang.is_empty()).then(|| lang.to_owned()),
                            task: Some("transcribe".into()),
                            ..Default::default()
                        },
                        tokens: path_str(&tokens),
                        num_threads: cfg.num_threads.max(1),
                        debug: crate::models::sherpa_debug(),
                        ..Default::default()
                    },
                    decoding_method: Some("greedy_search".into()),
                    ..Default::default()
                };
                (dir, config, None, 0.0)
            }
        };
        let rec = OfflineRecognizer::create(&config)
            .ok_or_else(|| AudioError::Model(format!("không tạo được bộ nhận dạng từ {}", dir.display())))?;
        Ok(Self { rec, spm, hotwords: String::new(), hotwords_score })
    }

    /// Đặt danh sách cụm từ được ưu tiên khi giải mã (chỉ áp dụng cho Zipformer). Rỗng thì bỏ.
    pub fn set_hotwords(&mut self, phrases: &[String]) {
        self.hotwords = match (&self.spm, self.hotwords_score > 0.0) {
            (Some(spm), true) => hotwords_buf(spm, phrases, self.hotwords_score),
            _ => String::new(),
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
        Transcript { text: normalize(&raw), decode_ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX) }
    }
}

/// Chữ model trả về là chữ hoa; đưa về chữ thường, gộp khoảng trắng.
pub(crate) fn normalize(raw: &str) -> String {
    raw.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_zipformer_and_whisper_models() {
        let tmp = std::env::temp_dir().join(format!("islet-asr-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let zip_dir = tmp.join("asr-vi-test");
        let wh_dir = tmp.join("asr-whisper-base");
        let bad_dir = tmp.join("asr-broken");
        std::fs::create_dir_all(&zip_dir).unwrap();
        std::fs::create_dir_all(&wh_dir).unwrap();
        std::fs::create_dir_all(&bad_dir).unwrap();

        for f in ["encoder.int8.onnx", "decoder.onnx", "joiner.int8.onnx", "tokens.txt", "bpe.model"] {
            std::fs::write(zip_dir.join(f), b"x").unwrap();
        }
        for f in ["base-encoder.int8.onnx", "base-decoder.int8.onnx", "base-tokens.txt"] {
            std::fs::write(wh_dir.join(f), b"x").unwrap();
        }

        let found = list_asr_models(&tmp);
        assert_eq!(found, vec!["asr-vi-test".to_owned(), "asr-whisper-base".to_owned()]);
        assert!(matches!(
            AsrFiles::find(&AsrConfig { model: "asr-whisper-base".into(), ..Default::default() }, &tmp).unwrap(),
            AsrFiles::Whisper { .. }
        ));
        assert!(matches!(
            AsrFiles::find(&AsrConfig { model: "asr-vi-test".into(), ..Default::default() }, &tmp).unwrap(),
            AsrFiles::Transducer { .. }
        ));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
