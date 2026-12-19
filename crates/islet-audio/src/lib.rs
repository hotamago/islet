//! Lớp âm thanh của Islet: thu âm, dò từ đánh thức (KWS), cắt câu (VAD Silero) và nhận dạng tiếng Việt
//! (Zipformer), tất cả chạy cục bộ qua sherpa-onnx.
//!
//! Daemon chỉ cần [`Engine`]: tạo bằng [`Engine::start`] với [`AudioConfig`], một [`Input`] và một hàm nhận
//! [`AudioEvent`]; đổi chế độ bằng [`Engine::set_mode`]. Các khối [`Transcriber`], [`WakeDetector`] dùng
//! riêng được cho kiểm thử và công cụ dòng lệnh. Xem `docs/audio.md`.

mod asr;
mod config;
mod engine;
mod error;
mod keywords;
mod level;
mod models;
mod source;
mod spm;
mod vad;
mod wake;

pub use asr::{Transcript, Transcriber};
pub use config::{AsrConfig, AudioConfig, HostChoice, InputConfig, Keyword, VadConfig, WakeConfig};
pub use engine::{AudioEvent, Engine, Mode, Utterance};
pub use error::AudioError;
pub use keywords::label as keyword_label;
pub use source::{Input, list_input_devices, read_wav};
pub use spm::SpmModel;
pub use wake::{WakeDetector, WakeHit};

/// Tần số mẫu mọi khối bên trong dùng.
pub const SAMPLE_RATE: u32 = 16_000;
