//! Cấu hình lớp âm thanh. Daemon đọc từ mục `[audio]` của `config.toml` (serde), mọi trường có mặc định.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Cấu hình chung.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    /// Thư mục chứa model; tên model trong các mục dưới là thư mục con của nó (hoặc đường dẫn tuyệt đối).
    pub models_dir: PathBuf,
    pub input: InputConfig,
    pub wake: WakeConfig,
    pub vad: VadConfig,
    pub asr: AsrConfig,
    pub tts: TtsConfig,
    /// Số lần phát mức âm mỗi giây khi đang nghe.
    pub level_hz: u32,
}

/// Thư mục model mặc định: ưu tiên `/data/ai/islet/models` nếu đã tồn tại, ngược lại `~/.local/share/islet/models`.
pub fn default_models_dir() -> PathBuf {
    let data = PathBuf::from("/data/ai/islet/models");
    if data.exists() {
        return data;
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        return PathBuf::from(xdg).join("islet/models");
    }
    if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
        return PathBuf::from(home).join(".local/share/islet/models");
    }
    data
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            models_dir: default_models_dir(),
            input: InputConfig::default(),
            wake: WakeConfig::default(),
            vad: VadConfig::default(),
            asr: AsrConfig::default(),
            tts: TtsConfig::default(),
            level_hz: 25,
        }
    }
}

/// Chọn micro.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InputConfig {
    /// Một phần tên thiết bị (không phân biệt hoa thường). Bỏ trống: nguồn khử vọng của Islet nếu có
    /// (xem `prefer_aec`), không thì nguồn mặc định của PipeWire/Pulse.
    pub device: Option<String>,
    /// Khi `device` trống, dùng nguồn ảo "Islet echo-cancel" (module khử vọng của PipeWire, cài bằng
    /// `scripts/install.sh`) nếu nó có mặt. Nguồn đó trừ tiếng đang phát ra loa khỏi micro, nên giọng đọc của
    /// Islet và nhạc không lọt vào từ đánh thức và nhận dạng.
    pub prefer_aec: bool,
    /// `auto` (Pulse trước, ALSA sau), `pulseaudio` hoặc `alsa`.
    pub host: HostChoice,
    /// Độ dài mỗi đoạn thu. Đoạn dài thì ít lần thức hơn (100 ms: khoảng 2 % một nhân lúc chờ, 20 ms: 4 %),
    /// đổi lại trễ thêm chừng đó.
    pub buffer_ms: u32,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self { device: None, prefer_aec: true, host: HostChoice::Auto, buffer_ms: 100 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostChoice {
    #[default]
    Auto,
    Pulseaudio,
    Alsa,
}

/// Một từ đánh thức. Trong TOML ghi được dạng chuỗi (`"HEY NEKO"`) hoặc bảng có ngưỡng riêng.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Keyword {
    Phrase(String),
    Detailed {
        /// Cụm từ, viết thường hay hoa đều được ("hey neko").
        phrase: String,
        /// Chuỗi token viết sẵn, bỏ qua bước tách tự động (để thử cách phát âm lạ).
        #[serde(default)]
        tokens: Option<String>,
        /// Ngưỡng kích hoạt riêng; thấp thì dễ bắt hơn nhưng dễ báo nhầm.
        #[serde(default)]
        threshold: Option<f32>,
        /// Điểm cộng riêng cho đường giải mã chứa từ khoá.
        #[serde(default)]
        boost: Option<f32>,
    },
}

impl Keyword {
    pub fn phrase(&self) -> &str {
        match self {
            Self::Phrase(p) | Self::Detailed { phrase: p, .. } => p,
        }
    }
}

/// Dò từ đánh thức.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WakeConfig {
    pub model: String,
    pub keywords: Vec<Keyword>,
    /// Ngưỡng chung (0..1). Mặc định của sherpa-onnx là 0.25; Islet dùng 0.3 vì có nhiều cách viết từ đánh thức.
    pub threshold: f32,
    /// Điểm cộng chung.
    pub boost: f32,
    pub num_threads: i32,
    /// Phần tên file để chọn biến thể model khi thư mục có nhiều bản (ví dụ "chunk-16").
    pub variant: Option<String>,
    /// Chỉ chạy KWS khi VAD thấy có tiếng nói (tiết kiệm CPU lúc phòng yên). Tắt nếu từ đánh thức hay bị lỡ âm đầu.
    pub vad_gate: bool,
    /// Các lần ghi mẫu giọng (wav). Có thì dò theo mẫu giọng thay KWS, `keywords` không dùng.
    pub voice_samples: Vec<PathBuf>,
    /// Ngưỡng điểm khớp mẫu giọng (0..1, cao: khó bắt nhầm hơn nhưng dễ lỡ hơn).
    pub voice_threshold: f32,
}

/// Lời gọi đứng trước tên: "hey neko", "hi neko", "ok neko". "HIGH" là cách model nghe "hai" của giọng Việt.
const WAKE_GREETINGS: [&str; 5] = ["HEY", "HI", "HIGH", "OKAY", "OK"];
/// Tên "neko" và các cách model KWS tiếng Anh nghe "nê cô" giọng Việt (giải mã giọng thật ra NECK, NEGO, NICK, NECO,
/// NAKO). Mỗi lời gọi ghép với mọi cách nghe; chi tiết và số đo ở `docs/audio.md`.
const WAKE_NAMES: [&str; 7] = ["NEKO", "NECK", "NEGO", "NECO", "NICK", "NICKO", "NAKO"];

impl Default for WakeConfig {
    fn default() -> Self {
        Self {
            model: "kws-gigaspeech-3.3M".into(),
            keywords: WAKE_GREETINGS
                .iter()
                .flat_map(|g| WAKE_NAMES.iter().map(move |n| Keyword::Phrase(format!("{g} {n}"))))
                .collect(),
            threshold: 0.3,
            boost: 1.0,
            num_threads: 1,
            variant: None,
            vad_gate: true,
            voice_samples: Vec::new(),
            voice_threshold: crate::voice::DEFAULT_VOICE_THRESHOLD,
        }
    }
}

/// Cắt câu bằng VAD.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VadConfig {
    pub model: String,
    /// Xác suất có tiếng nói để tính là đang nói.
    pub threshold: f32,
    /// Im lặng bao lâu thì coi là nói xong.
    pub endpoint_silence_ms: u32,
    /// Đoạn ngắn hơn thế này bị bỏ (tiếng gõ phím, ho).
    pub min_speech_ms: u32,
    /// Câu dài nhất; quá thì cắt.
    pub max_utterance_ms: u32,
    /// Vào chế độ nghe mà không nói gì trong khoảng này thì báo hết giờ.
    pub no_speech_timeout_ms: u32,
    /// Lấy thêm âm thanh trước điểm VAD báo bắt đầu nói, để không mất phụ âm đầu.
    pub pre_roll_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            model: "vad-silero".into(),
            threshold: 0.5,
            endpoint_silence_ms: 700,
            min_speech_ms: 200,
            max_utterance_ms: 10_000,
            no_speech_timeout_ms: 5_000,
            pre_roll_ms: 200,
        }
    }
}

/// Chế độ nhận dạng giọng nói: mặc định `offline` (chạy cục bộ bằng sherpa-onnx).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AsrMode {
    Auto,
    Online,
    #[default]
    Offline,
}

/// Nhà cung cấp nhận dạng giọng nói trực tuyến.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnlineAsrProvider {
    #[default]
    Groq,
    Elevenlabs,
}

/// Nhận dạng tiếng Việt (và mix Việt–Anh với Whisper hoặc ASR online).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AsrConfig {
    /// `offline` (mặc định), `auto` (online dự phòng offline), hoặc `online`.
    pub mode: AsrMode,
    /// Nhà cung cấp online: `groq` (Whisper miễn phí) hoặc `elevenlabs` (Scribe).
    pub online_provider: OnlineAsrProvider,
    /// Model Groq Whisper (`whisper-large-v3-turbo`, `whisper-large-v3`).
    pub groq_model: String,
    /// Đường dẫn Groq tuỳ chỉnh (dùng khi thử bằng mock server).
    pub groq_url: Option<String>,
    /// API key Groq: nạp từ `~/.config/agent-secrets/groq.apikey`, không đọc/ghi trong TOML.
    #[serde(skip)]
    pub groq_api_key: Option<String>,
    /// Model ElevenLabs Speech-to-Text (`scribe_v2`, `scribe_v1`).
    pub elevenlabs_model: String,
    /// Đường dẫn gốc ElevenLabs tuỳ chỉnh (dùng khi thử bằng mock server).
    pub elevenlabs_url: Option<String>,
    /// API key ElevenLabs: dùng chung `~/.config/agent-secrets/elevenlabs.apikey`, không đọc/ghi trong TOML.
    #[serde(skip)]
    pub elevenlabs_api_key: Option<String>,
    /// Gợi ý ngôn ngữ cho Whisper/online (`"vi"` mặc định; rỗng để tự phát hiện mix Việt–Anh).
    pub language: String,
    /// Thời gian chờ mỗi yêu cầu ASR online (ms).
    pub online_timeout_ms: u64,
    /// Thư mục model offline trong `models_dir` (hỗ trợ cả Zipformer transducer và Whisper ONNX).
    pub model: String,
    pub num_threads: i32,
    /// Điểm cộng cho cụm từ trong danh sách hotword (chỉ Zipformer). 0 thì tắt hotword.
    pub hotwords_score: f32,
    /// Bỏ model ASR khỏi RAM sau chừng này giây không dùng (khoảng 140 MB); lần gọi sau nạp lại mất ~0,5 s,
    /// làm trong lúc người dùng còn đang nói. 0 thì nạp sẵn lúc khởi động và giữ luôn.
    pub unload_after_s: u32,
}

impl Default for AsrConfig {
    fn default() -> Self {
        Self {
            mode: AsrMode::Offline,
            online_provider: OnlineAsrProvider::Groq,
            groq_model: "whisper-large-v3-turbo".into(),
            groq_url: None,
            groq_api_key: None,
            elevenlabs_model: "scribe_v2".into(),
            elevenlabs_url: None,
            elevenlabs_api_key: None,
            language: "vi".into(),
            online_timeout_ms: 8000,
            model: "asr-vi-int8-2025-04-20".into(),
            num_threads: 2,
            hotwords_score: 1.5,
            unload_after_s: 300,
        }
    }
}

/// Chế độ giọng đọc: `auto` ưu tiên online và tự rơi về offline khi lỗi/hết quota/mất mạng.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TtsMode {
    #[default]
    Auto,
    Online,
    Offline,
}

/// Nhà cung cấp TTS trực tuyến.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnlineTtsProvider {
    #[default]
    Edge,
    Elevenlabs,
    Google,
}

/// Nhà cung cấp TTS cục bộ (offline).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OfflineTtsProvider {
    #[default]
    Vieneu,
    Piper,
}

/// Đọc thành tiếng (online: Edge Neural / ElevenLabs / Google; offline: VieNeu-TTS v3 Turbo / Piper VITS).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TtsConfig {
    /// `auto` (ưu tiên online, lỗi/hết quota rơi về offline), `online` (chỉ online), `offline` (chỉ offline).
    pub mode: TtsMode,
    /// Nhà cung cấp online: `edge` (mặc định), `elevenlabs`, `google`.
    pub online_provider: OnlineTtsProvider,
    /// Giọng Microsoft Edge Neural (mặc định nữ Hoài My).
    pub edge_voice: String,
    /// Model ElevenLabs (ví dụ `eleven_flash_v2_5`, `eleven_multilingual_v2`).
    pub elevenlabs_model: String,
    /// Voice ID ElevenLabs.
    pub elevenlabs_voice: String,
    /// Đường dẫn gốc ElevenLabs (mặc định `https://api.elevenlabs.io`; hữu ích khi thử bằng mock server).
    pub elevenlabs_url: Option<String>,
    /// API key ElevenLabs: nạp từ `~/.config/agent-secrets/elevenlabs.apikey`, không đọc/ghi trong TOML.
    #[serde(skip)]
    pub elevenlabs_api_key: Option<String>,
    /// Ngôn ngữ cho TTS online Google Translate (ví dụ `"vi"`, `"en"`).
    pub online_lang: String,
    /// Thời gian chờ mỗi yêu cầu TTS online (ms).
    pub online_timeout_ms: u64,
    /// Đường dẫn gốc Google Translate TTS (mặc định Google; hữu ích khi thử bằng server cục bộ).
    pub online_url: Option<String>,
    /// Nhà cung cấp offline: `vieneu` (mặc định) hoặc `piper` (nhẹ cho laptop).
    pub offline_provider: OfflineTtsProvider,
    /// Giọng VieNeu-TTS v3 Turbo (`"Trúc Ly"` hoặc `"Ngọc Huyền"`).
    pub vieneu_voice: String,
    /// Đường dẫn python của venv TTS (bỏ trống: tự tìm `/data/ai/islet/venv-tts/bin/python`).
    pub tts_python: Option<PathBuf>,
    /// Đường dẫn script `tts_worker.py` (bỏ trống: tự tìm bản đã cài hoặc trong repo).
    pub tts_worker: Option<PathBuf>,
    /// Thư mục giọng Piper trong `models_dir` (hoặc đường dẫn tuyệt đối): file `.onnx`, `tokens.txt`, `.onnx.json`.
    pub model: String,
    /// Tốc độ đọc Piper: 1.0 bình thường, lớn hơn là nhanh hơn (0.5..2).
    pub speed: f32,
    /// Số người nói Piper, chỉ có nghĩa với giọng nhiều người.
    pub speaker: i32,
    /// Nhân biên độ trước khi phát (0..2).
    pub volume: f32,
    pub num_threads: i32,
    /// Một phần tên thiết bị phát (không phân biệt hoa thường). Bỏ trống: loa mặc định.
    pub device: Option<String>,
    pub host: HostChoice,
    /// Bỏ giọng/worker khỏi RAM sau chừng này giây không đọc. 0 thì giữ luôn.
    pub unload_after_s: u32,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            mode: TtsMode::Auto,
            online_provider: OnlineTtsProvider::Edge,
            edge_voice: "vi-VN-HoaiMyNeural".into(),
            elevenlabs_model: "eleven_flash_v2_5".into(),
            elevenlabs_voice: "EXAVITQu4vr4xnSDxMaL".into(),
            elevenlabs_url: None,
            elevenlabs_api_key: None,
            online_lang: "vi".into(),
            online_timeout_ms: 5000,
            online_url: None,
            offline_provider: OfflineTtsProvider::Vieneu,
            vieneu_voice: "Trúc Ly".into(),
            tts_python: None,
            tts_worker: None,
            model: "tts-vi-vais1000".into(),
            speed: 1.0,
            speaker: 0,
            volume: 1.0,
            num_threads: 2,
            device: None,
            host: HostChoice::Auto,
            unload_after_s: 300,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_section_with_mixed_keywords_parses() {
        let cfg: AudioConfig = toml::from_str(
            r#"
            models_dir = "/tmp/m"
            [input]
            device = "USB Audio"
            [wake]
            keywords = ["HEY NEKO", { phrase = "hây nê cô", tokens = "▁HE Y ▁NE CK", threshold = 0.2 }]
            [asr]
            unload_after_s = 0
            "#,
        )
        .unwrap();
        assert_eq!(cfg.input.device.as_deref(), Some("USB Audio"));
        assert_eq!(cfg.input.buffer_ms, 100);
        assert_eq!(cfg.wake.keywords[0], Keyword::Phrase("HEY NEKO".into()));
        assert!(matches!(
            &cfg.wake.keywords[1],
            Keyword::Detailed { tokens: Some(t), threshold: Some(_), .. } if t.starts_with("▁HE")
        ));
        assert_eq!(cfg.wake.model, "kws-gigaspeech-3.3M");
        assert_eq!(cfg.asr.unload_after_s, 0);
        assert_eq!(cfg.vad.endpoint_silence_ms, 700);
        assert!(cfg.input.prefer_aec);
        assert_eq!(cfg.tts.model, "tts-vi-vais1000");
    }

    #[test]
    fn unknown_field_is_rejected() {
        assert!(toml::from_str::<AudioConfig>("[wake]\nthreshhold = 0.3").is_err());
    }
}
