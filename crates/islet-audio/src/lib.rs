//! Lớp âm thanh của Islet: thu âm, dò từ đánh thức (KWS), cắt câu (VAD Silero), nhận dạng tiếng Việt
//! (Zipformer) và đọc thành tiếng (Piper VITS), tất cả chạy cục bộ qua sherpa-onnx.
//!
//! Daemon chỉ cần [`Engine`]: tạo bằng [`Engine::start`] với [`AudioConfig`], một [`Input`] và một hàm nhận
//! [`AudioEvent`]; đổi chế độ bằng [`Engine::set_mode`]. Đọc thành tiếng dùng [`Speaker`]. Các khối [`Transcriber`], [`WakeDetector`] dùng
//! riêng được cho kiểm thử và công cụ dòng lệnh. Xem `docs/audio.md`.

mod asr;
mod config;
mod engine;
mod error;
mod keywords;
mod level;
mod models;
mod online_asr;
mod online_tts;
mod phonemize;
mod probe;
mod source;
mod spm;
mod tts;
mod vad;
mod voice;
mod wake;
mod worker_tts;

pub use asr::{Transcriber, Transcript, list_asr_models};
pub use config::{
    AsrConfig, AsrMode, AudioConfig, HostChoice, InputConfig, Keyword, OfflineTtsProvider, OnlineAsrProvider,
    OnlineTtsProvider, TtsConfig, TtsMode, VadConfig, WakeConfig, default_models_dir,
};
pub use engine::{AudioEvent, Engine, EnrollEvent, Mode, Utterance, WakeTestEvent};
pub use error::AudioError;
pub use keywords::{KeywordCheck, check_keywords, label as keyword_label};
pub use online_asr::{ElevenLabsAsr, GroqAsr, encode_wav_pcm16};
pub use online_tts::{ElevenLabsTts, OnlineTts};
pub use source::{AEC_SOURCE, Input, list_input_devices, read_wav};
pub use spm::SpmModel;
pub use tts::{Earcon, SpeakEvent, Speaker, Voice, list_output_devices, synthesize_earcon, write_wav};
pub use voice::{
    DEFAULT_VOICE_THRESHOLD, EnrollStep, Enrollment, VOICE_KEYWORD, VoiceSpotter, frame_scores, trim_speech,
};
pub use wake::{WakeDetector, WakeHit};
pub use worker_tts::{
    PyTtsWorker, check_edge, check_vieneu, list_piper_models, resolve_tts_python, resolve_tts_worker,
};

/// Tần số mẫu mọi khối bên trong dùng.
pub const SAMPLE_RATE: u32 = 16_000;
