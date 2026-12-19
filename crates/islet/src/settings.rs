//! Cài đặt chỉnh trong cửa sổ cài đặt: khoá trong bảng `setting` của SQLite đè lên `config.toml`, cấu hình từ
//! đánh thức hiệu lực, và dịch vụ phục vụ interface `io.github.hotamago.Islet1.Settings` (phần từ đánh thức; phần
//! agent là việc sau).
//!
//! Hợp đồng ở docs/design.md mục "Giao diện D-Bus" và "Cài đặt và thứ tự ưu tiên".

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use islet_audio::{
    AsrConfig, AsrMode, AudioConfig, Keyword, KeywordCheck, OfflineTtsProvider, OnlineAsrProvider, OnlineTtsProvider,
    TtsConfig, TtsMode, WakeConfig,
};
use zbus::fdo;
use zbus::{OwnedVariant, Variant};

use crate::bus::UiMsg;
use crate::config::{Config, home};
use crate::core::Input;
use crate::glue::audio::{Enrolled, WakeControl};
use crate::glue::speech::SpeechControl;
use crate::store::Store;
use crate::updater::UpdateControl;

/// Khoá trong bảng `setting`.
pub const WAKE_KEYWORDS: &str = "wake.keywords";
pub const WAKE_THRESHOLD: &str = "wake.threshold";
/// Dùng mẫu giọng khi đã ghi (mặc định có).
pub const WAKE_VOICE_ENABLED: &str = "wake.voice_enabled";
pub const WAKE_VOICE_THRESHOLD: &str = "wake.voice_threshold";
/// Agent lớp 2 đang dùng.
pub const AGENT: &str = "agent";
/// Chế độ YOLO: tự động cho phép agent chạy công cụ mà không hỏi xác nhận.
pub const AGENT_YOLO: &str = "agent.yolo";
/// Agent Claude Code.
pub const AGENT_CLAUDE: &str = "claude";

/// Bật/tắt từ đánh thức (mặc định bật).
pub const WAKE_ENABLED: &str = "wake.enabled";
/// Bật/tắt đọc thành tiếng (TTS).
pub const SPEECH_ENABLED: &str = "speech.enabled";
/// Cài đặt chung.
pub const GENERAL_CHECK_UPDATES: &str = "general.check_updates";
pub const GENERAL_LANGUAGE: &str = "general.language";
/// Khoá giọng đọc trong bảng `setting`.
pub const SPEECH_MODE: &str = "speech.mode";
pub const SPEECH_ONLINE_PROVIDER: &str = "speech.online_provider";
pub const SPEECH_EDGE_VOICE: &str = "speech.edge_voice";
pub const SPEECH_ELEVENLABS_MODEL: &str = "speech.elevenlabs_model";
pub const SPEECH_ELEVENLABS_VOICE: &str = "speech.elevenlabs_voice";
pub const SPEECH_OFFLINE_PROVIDER: &str = "speech.offline_provider";
pub const SPEECH_VIENEU_VOICE: &str = "speech.vieneu_voice";
pub const SPEECH_PIPER_MODEL: &str = "speech.piper_model";

/// Khoá nhận dạng giọng nói (ASR) trong bảng `setting`.
pub const ASR_MODE: &str = "asr.mode";
pub const ASR_ONLINE_PROVIDER: &str = "asr.online_provider";
pub const ASR_GROQ_MODEL: &str = "asr.groq_model";
pub const ASR_ELEVENLABS_MODEL: &str = "asr.elevenlabs_model";
pub const ASR_LANGUAGE: &str = "asr.language";
pub const ASR_OFFLINE_MODEL: &str = "asr.offline_model";

pub const DEFAULT_TEST_SPEECH: &str = "Xin chào anh, tôi là trợ lý giọng nói Islet.";
pub const EDGE_VOICES: &[(&str, &str)] =
    &[("vi-VN-HoaiMyNeural", "Hoài My (Nữ)"), ("vi-VN-NamMinhNeural", "Nam Minh (Nam)")];
pub const VIENEU_VOICES: &[(&str, &str)] = &[("Trúc Ly", "Trúc Ly (Nữ Bắc)"), ("Ngọc Huyền", "Ngọc Huyền (Nữ Bắc)")];

/// Đường dẫn file chứa API key ElevenLabs (quyền thư mục 700, file 600).
pub fn elevenlabs_key_path() -> PathBuf {
    home().join(".config/agent-secrets/elevenlabs.apikey")
}

/// Đường dẫn file chứa API key Groq (quyền thư mục 700, file 600).
pub fn groq_key_path() -> PathBuf {
    home().join(".config/agent-secrets/groq.apikey")
}

pub fn read_secret_at(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub fn write_secret_at(path: &std::path::Path, key: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
    }
    std::fs::write(path, key.trim())?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

pub fn delete_secret_at(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Thông tin trả về từ `GetAsr`/`SetAsr`. Không bao giờ trả giá trị API key.
#[derive(Debug, Clone, PartialEq)]
pub struct AsrInfo {
    pub mode: String,
    pub online_provider: String,
    pub groq_model: String,
    pub groq_has_key: bool,
    pub elevenlabs_model: String,
    pub elevenlabs_has_key: bool,
    pub language: String,
    pub offline_model: String,
    pub offline_models: Vec<String>,
    pub online_error: String,
}

fn asr_mode_str(m: AsrMode) -> &'static str {
    match m {
        AsrMode::Auto => "auto",
        AsrMode::Online => "online",
        AsrMode::Offline => "offline",
    }
}

fn parse_asr_mode(s: &str) -> Option<AsrMode> {
    match s {
        "auto" => Some(AsrMode::Auto),
        "online" => Some(AsrMode::Online),
        "offline" => Some(AsrMode::Offline),
        _ => None,
    }
}

fn asr_provider_str(p: OnlineAsrProvider) -> &'static str {
    match p {
        OnlineAsrProvider::Groq => "groq",
        OnlineAsrProvider::Elevenlabs => "elevenlabs",
    }
}

fn parse_asr_provider(s: &str) -> Option<OnlineAsrProvider> {
    match s {
        "groq" => Some(OnlineAsrProvider::Groq),
        "elevenlabs" => Some(OnlineAsrProvider::Elevenlabs),
        _ => None,
    }
}

/// Tính `(AsrConfig hiệu lực, models_dir)` từ `config.toml`, bảng `setting` và file secret Groq/ElevenLabs.
pub fn asr_settings(cfg: &Config, store: Option<&Store>) -> (AsrConfig, PathBuf) {
    asr_settings_with_key_paths(cfg, store, &groq_key_path(), &elevenlabs_key_path())
}

pub fn asr_settings_with_key_paths(
    cfg: &Config,
    store: Option<&Store>,
    groq_path: &std::path::Path,
    eleven_path: &std::path::Path,
) -> (AsrConfig, PathBuf) {
    let acfg = match crate::glue::audio::audio_config(cfg) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("mục [audio] sai, dùng mặc định cho nhận dạng giọng nói: {e:#}");
            AudioConfig::default()
        }
    };
    let mut asr = acfg.asr;
    let models_dir = acfg.models_dir;
    if let Some(store) = store {
        let get = |k: &str| store.setting(k).ok().flatten().and_then(|v| v.as_str().map(str::to_owned));
        if let Some(m) = get(ASR_MODE).and_then(|s| parse_asr_mode(&s)) {
            asr.mode = m;
        }
        if let Some(p) = get(ASR_ONLINE_PROVIDER).and_then(|s| parse_asr_provider(&s)) {
            asr.online_provider = p;
        }
        if let Some(v) = get(ASR_GROQ_MODEL).filter(|s| !s.trim().is_empty()) {
            asr.groq_model = v;
        }
        if let Some(v) = get(ASR_ELEVENLABS_MODEL).filter(|s| !s.trim().is_empty()) {
            asr.elevenlabs_model = v;
        }
        if let Some(v) = get(ASR_LANGUAGE) {
            asr.language = v;
        }
        if let Some(v) = get(ASR_OFFLINE_MODEL).filter(|s| !s.trim().is_empty()) {
            asr.model = v;
        }
    }
    asr.groq_api_key = read_secret_at(groq_path);
    asr.elevenlabs_api_key = read_secret_at(eleven_path);
    (asr, models_dir)
}

pub fn asr_map(info: &AsrInfo) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("mode".to_owned(), owned(info.mode.clone())?);
    map.insert("online_provider".to_owned(), owned(info.online_provider.clone())?);
    map.insert("groq_model".to_owned(), owned(info.groq_model.clone())?);
    map.insert("groq_has_key".to_owned(), OwnedVariant::from(info.groq_has_key));
    map.insert("elevenlabs_model".to_owned(), owned(info.elevenlabs_model.clone())?);
    map.insert("elevenlabs_has_key".to_owned(), OwnedVariant::from(info.elevenlabs_has_key));
    map.insert("language".to_owned(), owned(info.language.clone())?);
    map.insert("offline_model".to_owned(), owned(info.offline_model.clone())?);
    map.insert("offline_models".to_owned(), owned(info.offline_models.clone())?);
    map.insert("online_error".to_owned(), owned(info.online_error.clone())?);
    Ok(map)
}

/// Thông tin trả về từ `GetSpeech`/`SetSpeech`. Không bao giờ trả giá trị API key.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechInfo {
    pub enabled: bool,
    pub mode: String,
    pub online_provider: String,
    pub edge_voice: String,
    pub elevenlabs_model: String,
    pub elevenlabs_voice: String,
    pub elevenlabs_has_key: bool,
    pub offline_provider: String,
    pub vieneu_voice: String,
    pub piper_model: String,
    pub piper_models: Vec<String>,
    pub edge_ready: bool,
    pub vieneu_ready: bool,
    pub online_error: String,
}

fn tts_mode_str(m: TtsMode) -> &'static str {
    match m {
        TtsMode::Auto => "auto",
        TtsMode::Online => "online",
        TtsMode::Offline => "offline",
    }
}

fn parse_tts_mode(s: &str) -> Option<TtsMode> {
    match s {
        "auto" => Some(TtsMode::Auto),
        "online" => Some(TtsMode::Online),
        "offline" => Some(TtsMode::Offline),
        _ => None,
    }
}

fn online_provider_str(p: OnlineTtsProvider) -> &'static str {
    match p {
        OnlineTtsProvider::Edge => "edge",
        OnlineTtsProvider::Elevenlabs => "elevenlabs",
        OnlineTtsProvider::Google => "google",
    }
}

fn parse_online_provider(s: &str) -> Option<OnlineTtsProvider> {
    match s {
        "edge" => Some(OnlineTtsProvider::Edge),
        "elevenlabs" => Some(OnlineTtsProvider::Elevenlabs),
        "google" => Some(OnlineTtsProvider::Google),
        _ => None,
    }
}

fn offline_provider_str(p: OfflineTtsProvider) -> &'static str {
    match p {
        OfflineTtsProvider::Vieneu => "vieneu",
        OfflineTtsProvider::Piper => "piper",
    }
}

fn parse_offline_provider(s: &str) -> Option<OfflineTtsProvider> {
    match s {
        "vieneu" => Some(OfflineTtsProvider::Vieneu),
        "piper" => Some(OfflineTtsProvider::Piper),
        _ => None,
    }
}

/// Tính `(TtsConfig hiệu lực, models_dir)` từ `config.toml`, bảng `setting` và file secret ElevenLabs.
pub fn speech_settings(cfg: &Config, store: Option<&Store>) -> (TtsConfig, PathBuf) {
    speech_settings_with_key_path(cfg, store, &elevenlabs_key_path())
}

pub fn speech_settings_with_key_path(
    cfg: &Config,
    store: Option<&Store>,
    key_path: &std::path::Path,
) -> (TtsConfig, PathBuf) {
    let acfg = match crate::glue::audio::audio_config(cfg) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("mục [audio] sai, dùng mặc định cho giọng đọc: {e:#}");
            AudioConfig::default()
        }
    };
    let mut tts = acfg.tts;
    let models_dir = acfg.models_dir;
    if let Some(store) = store {
        let get = |k: &str| store.setting(k).ok().flatten().and_then(|v| v.as_str().map(str::to_owned));
        if let Some(m) = get(SPEECH_MODE).and_then(|s| parse_tts_mode(&s)) {
            tts.mode = m;
        }
        if let Some(p) = get(SPEECH_ONLINE_PROVIDER).and_then(|s| parse_online_provider(&s)) {
            tts.online_provider = p;
        }
        if let Some(v) = get(SPEECH_EDGE_VOICE).filter(|s| EDGE_VOICES.iter().any(|(id, _)| id == s)) {
            tts.edge_voice = v;
        }
        if let Some(v) = get(SPEECH_ELEVENLABS_MODEL).filter(|s| !s.trim().is_empty()) {
            tts.elevenlabs_model = v;
        }
        if let Some(v) = get(SPEECH_ELEVENLABS_VOICE).filter(|s| !s.trim().is_empty()) {
            tts.elevenlabs_voice = v;
        }
        if let Some(p) = get(SPEECH_OFFLINE_PROVIDER).and_then(|s| parse_offline_provider(&s)) {
            tts.offline_provider = p;
        }
        if let Some(v) = get(SPEECH_VIENEU_VOICE).filter(|s| VIENEU_VOICES.iter().any(|(id, _)| id == s)) {
            tts.vieneu_voice = v;
        }
        if let Some(v) = get(SPEECH_PIPER_MODEL).filter(|s| !s.trim().is_empty()) {
            tts.model = v;
        }
    }
    tts.elevenlabs_api_key = read_secret_at(key_path);
    (tts, models_dir)
}

/// Trạng thái bật/tắt TTS hiệu lực (SQLite đè `config.toml`).
pub fn speech_enabled(cfg: &Config, store: Option<&Store>) -> bool {
    store.and_then(|s| s.setting(SPEECH_ENABLED).ok().flatten()).and_then(|v| v.as_bool()).unwrap_or(cfg.speech.enabled)
}

/// Trạng thái bật/tắt từ đánh thức hiệu lực (mặc định bật).
pub fn wake_enabled(store: Option<&Store>) -> bool {
    store.and_then(|s| s.setting(WAKE_ENABLED).ok().flatten()).and_then(|v| v.as_bool()).unwrap_or(true)
}

/// Có tự động kiểm tra bản cập nhật mới trên GitHub Releases hay không (mặc định bật).
pub fn general_check_updates(store: Option<&Store>) -> bool {
    store.and_then(|s| s.setting(GENERAL_CHECK_UPDATES).ok().flatten()).and_then(|v| v.as_bool()).unwrap_or(true)
}

/// Ngôn ngữ giao diện chung (`"vi"`, `"en"`, `"auto"`).
pub fn general_language(store: Option<&Store>) -> String {
    store
        .and_then(|s| s.setting(GENERAL_LANGUAGE).ok().flatten())
        .and_then(|v| v.as_str().map(str::to_owned))
        .filter(|s| matches!(s.as_str(), "vi" | "en" | "auto"))
        .unwrap_or_else(|| "vi".to_owned())
}

/// Thông tin trả về từ `GetGeneral`/`SetGeneral`/`CheckUpdate`.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneralInfo {
    pub language: String,
    pub check_updates: bool,
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub update_error: String,
}

pub fn general_map(info: &GeneralInfo) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("language".to_owned(), owned(info.language.clone())?);
    map.insert("check_updates".to_owned(), OwnedVariant::from(info.check_updates));
    map.insert("current_version".to_owned(), owned(info.current_version.clone())?);
    map.insert("latest_version".to_owned(), owned(info.latest_version.clone())?);
    map.insert("update_available".to_owned(), OwnedVariant::from(info.update_available));
    map.insert("release_url".to_owned(), owned(info.release_url.clone())?);
    map.insert("update_error".to_owned(), owned(info.update_error.clone())?);
    Ok(map)
}

pub fn speech_map(info: &SpeechInfo) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("enabled".to_owned(), OwnedVariant::from(info.enabled));
    map.insert("mode".to_owned(), owned(info.mode.clone())?);
    map.insert("online_provider".to_owned(), owned(info.online_provider.clone())?);
    map.insert("edge_voice".to_owned(), owned(info.edge_voice.clone())?);
    map.insert("elevenlabs_model".to_owned(), owned(info.elevenlabs_model.clone())?);
    map.insert("elevenlabs_voice".to_owned(), owned(info.elevenlabs_voice.clone())?);
    map.insert("elevenlabs_has_key".to_owned(), OwnedVariant::from(info.elevenlabs_has_key));
    map.insert("offline_provider".to_owned(), owned(info.offline_provider.clone())?);
    map.insert("vieneu_voice".to_owned(), owned(info.vieneu_voice.clone())?);
    map.insert("piper_model".to_owned(), owned(info.piper_model.clone())?);
    map.insert("piper_models".to_owned(), owned(info.piper_models.clone())?);
    map.insert("edge_ready".to_owned(), OwnedVariant::from(info.edge_ready));
    map.insert("vieneu_ready".to_owned(), OwnedVariant::from(info.vieneu_ready));
    map.insert("online_error".to_owned(), owned(info.online_error.clone())?);
    Ok(map)
}

/// Khoá model của một agent.
pub fn agent_model(id: &str) -> String {
    format!("agent.{id}.model")
}

/// Khoá effort của một agent.
pub fn agent_effort(id: &str) -> String {
    format!("agent.{id}.effort")
}

/// Ngưỡng từ đánh thức dùng được.
pub const THRESHOLD_MIN: f64 = 0.05;
pub const THRESHOLD_MAX: f64 = 0.95;
/// Ngưỡng mẫu giọng dùng được. Dưới 0,6 thì giọng người khác cũng dễ khớp.
pub const VOICE_THRESHOLD_MIN: f64 = 0.6;
pub const VOICE_THRESHOLD_MAX: f64 = 0.95;
/// Số lần ghi mẫu giọng: mặc định và khoảng cho phép.
pub const VOICE_COUNT_DEFAULT: u32 = 4;
pub const VOICE_COUNT_MIN: u32 = 3;
pub const VOICE_COUNT_MAX: u32 = 8;

/// Cấu hình từ đánh thức: `base` là `[audio.wake]` của `config.toml`, `effective` là bản đã đè giá trị lưu trong
/// bảng `setting`.
pub struct WakeSettings {
    pub base: WakeConfig,
    pub effective: WakeConfig,
    /// Đã chỉnh trong cửa sổ cài đặt (có ít nhất một giá trị lưu được dùng).
    pub custom: bool,
    /// Các file mẫu giọng đã ghi (dù có dùng hay không).
    pub voice_files: Vec<PathBuf>,
    /// Người dùng cho dùng mẫu giọng (mặc định có).
    pub voice_enabled: bool,
    pub models_dir: PathBuf,
    /// Giá trị đã lưu bị bỏ vì lỗi, để `islet doctor` báo.
    pub warnings: Vec<String>,
}

/// Tính cấu hình từ đánh thức hiệu lực. Giá trị đã lưu mà `check_keywords` báo lỗi hoặc ngưỡng ngoài khoảng dùng
/// được thì ghi `warn` và dùng giá trị của `config.toml`, không dừng daemon.
pub fn wake_settings(cfg: &Config, store: Option<&Store>) -> WakeSettings {
    let acfg = match crate::glue::audio::audio_config(cfg) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("mục [audio] sai, dùng mặc định cho từ đánh thức: {e:#}");
            AudioConfig::default()
        }
    };
    let base = acfg.wake.clone();
    let models_dir = acfg.models_dir.clone();
    let mut effective = base.clone();
    let mut custom = false;
    let mut warnings = Vec::new();

    let Some(store) = store else {
        return WakeSettings {
            base,
            effective,
            custom,
            voice_files: Vec::new(),
            voice_enabled: true,
            models_dir,
            warnings,
        };
    };

    let stored = |key: &str| match store.setting(key) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("đọc cài đặt {key} lỗi: {e:#}");
            None
        }
    };

    if let Some(value) = stored(WAKE_KEYWORDS) {
        match keyword_list(&value) {
            Some(keywords) if !keywords.is_empty() => {
                match islet_audio::check_keywords(&base, &models_dir, &keywords) {
                    Ok(checks) => {
                        let bad: Vec<&KeywordCheck> = checks.iter().filter(|c| c.result.is_err()).collect();
                        if bad.is_empty() {
                            effective.keywords = keywords;
                            custom = true;
                        } else {
                            for c in bad {
                                let reason = c.result.as_ref().err().map(String::as_str).unwrap_or("");
                                let msg = format!("cách viết \"{}\" đã lưu không dùng được: {reason}", c.phrase);
                                tracing::warn!("{msg}");
                                warnings.push(msg);
                            }
                        }
                    }
                    Err(e) => {
                        // Không kiểm được (thiếu model…): giữ nguyên giá trị đã lưu, lớp âm thanh sẽ báo lỗi riêng.
                        let msg = format!("không kiểm được cách viết đã lưu ({e}), dùng nguyên");
                        tracing::warn!("{msg}");
                        effective.keywords = keywords;
                        custom = true;
                        warnings.push(msg);
                    }
                }
            }
            Some(_) => {
                let msg = "wake.keywords đã lưu rỗng, dùng config.toml".to_string();
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
            None => {
                let msg = "wake.keywords đã lưu không phải mảng chuỗi, dùng config.toml".to_string();
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
        }
    }

    if let Some(value) = stored(WAKE_THRESHOLD) {
        match value.as_f64() {
            Some(t) if (THRESHOLD_MIN..=THRESHOLD_MAX).contains(&t) => {
                effective.threshold = t as f32;
                custom = true;
            }
            _ => {
                let msg =
                    format!("wake.threshold đã lưu ({value}) ngoài {THRESHOLD_MIN}–{THRESHOLD_MAX}, dùng config.toml");
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
        }
    }

    if let Some(value) = stored(WAKE_VOICE_THRESHOLD) {
        match value.as_f64() {
            Some(t) if (VOICE_THRESHOLD_MIN..=VOICE_THRESHOLD_MAX).contains(&t) => {
                effective.voice_threshold = t as f32;
                custom = true;
            }
            _ => {
                let msg = format!(
                    "wake.voice_threshold đã lưu ({value}) ngoài {VOICE_THRESHOLD_MIN}–{VOICE_THRESHOLD_MAX}, dùng mặc định"
                );
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
        }
    }

    // Mẫu giọng ghi trong cửa sổ cài đặt thay mẫu khai trong config.toml; tắt thì dò bằng KWS.
    let voice_files = store.voice_dir().map(|d| crate::voice::sample_files(&d)).unwrap_or_default();
    let voice_enabled = stored(WAKE_VOICE_ENABLED).and_then(|v| v.as_bool()).unwrap_or(true);
    if !voice_files.is_empty() {
        effective.voice_samples = voice_files.clone();
    }
    if !voice_enabled {
        effective.voice_samples.clear();
    }

    WakeSettings { base, effective, custom, voice_files, voice_enabled, models_dir, warnings }
}

fn keyword_list(value: &serde_json::Value) -> Option<Vec<Keyword>> {
    value.as_array()?.iter().map(|v| v.as_str().map(|s| Keyword::Phrase(s.to_owned()))).collect()
}

/// Những gì `GetWake` trả về.
#[derive(Debug, Clone, PartialEq)]
pub struct WakeInfo {
    pub enabled: bool,
    pub keywords: Vec<String>,
    pub threshold: f64,
    pub default_keywords: Vec<String>,
    pub default_threshold: f64,
    pub custom: bool,
    /// Số mẫu giọng đã ghi.
    pub voice_samples: u32,
    pub voice_enabled: bool,
    /// Đang dò bằng mẫu giọng (có mẫu và được dùng).
    pub voice_active: bool,
    pub voice_threshold: f64,
    pub voice_default_threshold: f64,
}

/// Lỗi D-Bus của interface cài đặt. `Busy` có tên riêng; lỗi còn lại giữ tên chuẩn của D-Bus.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.hotamago.Islet.Error")]
pub enum SettingsError {
    /// Đang có lượt chạy.
    Busy(String),
    #[zbus(error)]
    Zbus(zbus::Error),
}

impl SettingsError {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::Zbus(zbus::Error::from(fdo::Error::InvalidArgs(message.into())))
    }

    pub(crate) fn failed(message: impl Into<String>) -> Self {
        Self::Zbus(zbus::Error::from(fdo::Error::Failed(message.into())))
    }
}

impl From<crate::glue::agent::AgentError> for SettingsError {
    fn from(e: crate::glue::agent::AgentError) -> Self {
        match e {
            crate::glue::agent::AgentError::Busy(message) => SettingsError::Busy(message),
            crate::glue::agent::AgentError::Invalid(message) => SettingsError::invalid(message),
            crate::glue::agent::AgentError::Failed(message) => SettingsError::failed(message),
        }
    }
}

/// Logic của interface `io.github.hotamago.Islet1.Settings`, tách khỏi lớp zbus để test được không cần bus.
pub struct SettingsService {
    cfg: Config,
    store: Arc<Store>,
    wake: Arc<WakeControl>,
    speech: Arc<SpeechControl>,
    updater: Arc<UpdateControl>,
    inputs: Option<tokio::sync::mpsc::UnboundedSender<Input>>,
    key_path: PathBuf,
    groq_key_path: PathBuf,
    /// Trạng thái lõi, để `StartWakeTest` và `TestSpeech` báo `Busy` khi không phải `idle`.
    state: Arc<Mutex<String>>,
}

impl SettingsService {
    pub fn new(
        cfg: Config,
        store: Arc<Store>,
        wake: Arc<WakeControl>,
        speech: Arc<SpeechControl>,
        updater: Arc<UpdateControl>,
        inputs: Option<tokio::sync::mpsc::UnboundedSender<Input>>,
        state: Arc<Mutex<String>>,
    ) -> Self {
        Self {
            cfg,
            store,
            wake,
            speech,
            updater,
            inputs,
            key_path: elevenlabs_key_path(),
            groq_key_path: groq_key_path(),
            state,
        }
    }

    pub fn get_general(&self) -> GeneralInfo {
        let up = self.updater.snapshot();
        GeneralInfo {
            language: general_language(Some(&self.store)),
            check_updates: general_check_updates(Some(&self.store)),
            current_version: up.current_version,
            latest_version: up.latest_version,
            update_available: up.update_available,
            release_url: up.release_url,
            update_error: up.error,
        }
    }

    pub fn set_general(&self, changes: &HashMap<String, OwnedVariant>) -> Result<GeneralInfo, SettingsError> {
        let mut language = None;
        let mut check_updates = None;
        for (key, value) in changes {
            match key.as_str() {
                "language" => {
                    let s = String::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("language phải là chuỗi"))?;
                    if !matches!(s.as_str(), "vi" | "en" | "auto") {
                        return Err(SettingsError::invalid(format!("language không hợp lệ: {s}")));
                    }
                    language = Some(s);
                }
                "check_updates" => {
                    check_updates = Some(
                        bool::try_from(value.clone())
                            .map_err(|_| SettingsError::invalid("check_updates phải là true hoặc false"))?,
                    );
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong changes: {other}"))),
            }
        }
        if let Some(lang) = language {
            self.store.set_setting(GENERAL_LANGUAGE, &serde_json::json!(lang)).map_err(db_error)?;
            if let Some(tx) = &self.inputs {
                let _ = tx.send(Input::SetLanguage(crate::i18n::resolve_lang(&lang)));
            }
        }
        if let Some(enabled) = check_updates {
            self.store.set_setting(GENERAL_CHECK_UPDATES, &serde_json::json!(enabled)).map_err(db_error)?;
        }
        Ok(self.get_general())
    }

    pub async fn check_update(&self) -> GeneralInfo {
        let _ = self.updater.check_now().await;
        self.get_general()
    }

    pub fn get_asr(&self) -> AsrInfo {
        let (asr, models_dir) =
            asr_settings_with_key_paths(&self.cfg, Some(&self.store), &self.groq_key_path, &self.key_path);
        AsrInfo {
            mode: asr_mode_str(asr.mode).to_owned(),
            online_provider: asr_provider_str(asr.online_provider).to_owned(),
            groq_model: asr.groq_model.clone(),
            groq_has_key: asr.groq_api_key.is_some(),
            elevenlabs_model: asr.elevenlabs_model.clone(),
            elevenlabs_has_key: asr.elevenlabs_api_key.is_some(),
            language: asr.language.clone(),
            offline_model: asr.model.clone(),
            offline_models: islet_audio::list_asr_models(&models_dir),
            online_error: self.wake.last_asr_online_error().unwrap_or_default(),
        }
    }

    pub fn set_asr(&self, changes: &HashMap<String, OwnedVariant>) -> Result<AsrInfo, SettingsError> {
        let str_of = |v: &OwnedVariant, k: &str| {
            String::try_from(v.clone()).map_err(|_| SettingsError::invalid(format!("{k} phải là chuỗi")))
        };
        let mut mode = None;
        let mut online_provider = None;
        let mut groq_model = None;
        let mut groq_api_key = None;
        let mut groq_clear_key = false;
        let mut elevenlabs_model = None;
        let mut language = None;
        let mut offline_model = None;

        let (_, models_dir) =
            asr_settings_with_key_paths(&self.cfg, Some(&self.store), &self.groq_key_path, &self.key_path);

        for (key, value) in changes {
            match key.as_str() {
                "mode" => {
                    let s = str_of(value, key)?;
                    if parse_asr_mode(&s).is_none() {
                        return Err(SettingsError::invalid(format!("mode không hợp lệ: {s}")));
                    }
                    mode = Some(s);
                }
                "online_provider" => {
                    let s = str_of(value, key)?;
                    if parse_asr_provider(&s).is_none() {
                        return Err(SettingsError::invalid(format!("online_provider không hợp lệ: {s}")));
                    }
                    online_provider = Some(s);
                }
                "groq_model" => groq_model = Some(str_of(value, key)?.trim().to_owned()),
                "groq_api_key" => groq_api_key = Some(str_of(value, key)?.trim().to_owned()),
                "groq_clear_key" => {
                    groq_clear_key = bool::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("groq_clear_key phải là true hoặc false"))?;
                }
                "elevenlabs_model" => elevenlabs_model = Some(str_of(value, key)?.trim().to_owned()),
                "language" => {
                    let s = str_of(value, key)?.trim().to_owned();
                    if !matches!(s.as_str(), "" | "vi" | "en") {
                        return Err(SettingsError::invalid(format!("language không hợp lệ: {s}")));
                    }
                    language = Some(s);
                }
                "offline_model" => {
                    let s = str_of(value, key)?.trim().to_owned();
                    let valid = islet_audio::list_asr_models(&models_dir);
                    if s.is_empty() || (!valid.is_empty() && !valid.contains(&s)) {
                        return Err(SettingsError::invalid(format!("offline_model không hợp lệ: {s}")));
                    }
                    offline_model = Some(s);
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong changes: {other}"))),
            }
        }

        if groq_clear_key {
            delete_secret_at(&self.groq_key_path)
                .map_err(|e| SettingsError::failed(format!("xoá API key Groq: {e}")))?;
        } else if let Some(key) = groq_api_key.filter(|k| !k.is_empty()) {
            write_secret_at(&self.groq_key_path, &key)
                .map_err(|e| SettingsError::failed(format!("lưu API key Groq: {e}")))?;
        }

        let save_opt = |k: &str, v: Option<String>, allow_empty: bool| -> Result<(), SettingsError> {
            if let Some(val) = v {
                if val.is_empty() && !allow_empty {
                    self.store.delete_setting(k).map_err(db_error)?;
                } else {
                    self.store.set_setting(k, &serde_json::json!(val)).map_err(db_error)?;
                }
            }
            Ok(())
        };
        save_opt(ASR_MODE, mode, false)?;
        save_opt(ASR_ONLINE_PROVIDER, online_provider, false)?;
        save_opt(ASR_GROQ_MODEL, groq_model, false)?;
        save_opt(ASR_ELEVENLABS_MODEL, elevenlabs_model, false)?;
        save_opt(ASR_LANGUAGE, language, true)?;
        save_opt(ASR_OFFLINE_MODEL, offline_model, false)?;

        let (asr, _) = asr_settings_with_key_paths(&self.cfg, Some(&self.store), &self.groq_key_path, &self.key_path);
        self.wake.apply_asr(&asr).map_err(SettingsError::failed)?;
        Ok(self.get_asr())
    }

    pub fn get_speech(&self) -> SpeechInfo {
        let (tts, models_dir) = speech_settings_with_key_path(&self.cfg, Some(&self.store), &self.key_path);
        SpeechInfo {
            enabled: speech_enabled(&self.cfg, Some(&self.store)),
            mode: tts_mode_str(tts.mode).to_owned(),
            online_provider: online_provider_str(tts.online_provider).to_owned(),
            edge_voice: tts.edge_voice.clone(),
            elevenlabs_model: tts.elevenlabs_model.clone(),
            elevenlabs_voice: tts.elevenlabs_voice.clone(),
            elevenlabs_has_key: tts.elevenlabs_api_key.is_some(),
            offline_provider: offline_provider_str(tts.offline_provider).to_owned(),
            vieneu_voice: tts.vieneu_voice.clone(),
            piper_model: tts.model.clone(),
            piper_models: islet_audio::list_piper_models(&models_dir),
            edge_ready: islet_audio::check_edge(&tts),
            vieneu_ready: islet_audio::check_vieneu(&tts),
            online_error: self.speech.last_online_error().unwrap_or_default(),
        }
    }

    pub fn set_speech(&self, changes: &HashMap<String, OwnedVariant>) -> Result<SpeechInfo, SettingsError> {
        let str_of = |v: &OwnedVariant, k: &str| {
            String::try_from(v.clone()).map_err(|_| SettingsError::invalid(format!("{k} phải là chuỗi")))
        };
        let mut enabled = None;
        let mut mode = None;
        let mut online_provider = None;
        let mut edge_voice = None;
        let mut elevenlabs_model = None;
        let mut elevenlabs_voice = None;
        let mut elevenlabs_api_key = None;
        let mut elevenlabs_clear_key = false;
        let mut offline_provider = None;
        let mut vieneu_voice = None;
        let mut piper_model = None;

        for (key, value) in changes {
            match key.as_str() {
                "enabled" => {
                    enabled = Some(
                        bool::try_from(value.clone())
                            .map_err(|_| SettingsError::invalid("enabled phải là true hoặc false"))?,
                    );
                }
                "mode" => {
                    let s = str_of(value, key)?;
                    if parse_tts_mode(&s).is_none() {
                        return Err(SettingsError::invalid(format!("mode không hợp lệ: {s}")));
                    }
                    mode = Some(s);
                }
                "online_provider" => {
                    let s = str_of(value, key)?;
                    if parse_online_provider(&s).is_none() {
                        return Err(SettingsError::invalid(format!("online_provider không hợp lệ: {s}")));
                    }
                    online_provider = Some(s);
                }
                "edge_voice" => {
                    let s = str_of(value, key)?;
                    if !EDGE_VOICES.iter().any(|(id, _)| *id == s) {
                        return Err(SettingsError::invalid(format!("edge_voice không hợp lệ: {s}")));
                    }
                    edge_voice = Some(s);
                }
                "elevenlabs_model" => elevenlabs_model = Some(str_of(value, key)?.trim().to_owned()),
                "elevenlabs_voice" => elevenlabs_voice = Some(str_of(value, key)?.trim().to_owned()),
                "elevenlabs_api_key" => elevenlabs_api_key = Some(str_of(value, key)?.trim().to_owned()),
                "elevenlabs_clear_key" => {
                    elevenlabs_clear_key = bool::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("elevenlabs_clear_key phải là true hoặc false"))?;
                }
                "offline_provider" => {
                    let s = str_of(value, key)?;
                    if parse_offline_provider(&s).is_none() {
                        return Err(SettingsError::invalid(format!("offline_provider không hợp lệ: {s}")));
                    }
                    offline_provider = Some(s);
                }
                "vieneu_voice" => {
                    let s = str_of(value, key)?;
                    if !VIENEU_VOICES.iter().any(|(id, _)| *id == s) {
                        return Err(SettingsError::invalid(format!("vieneu_voice không hợp lệ: {s}")));
                    }
                    vieneu_voice = Some(s);
                }
                "piper_model" => {
                    let s = str_of(value, key)?.trim().to_owned();
                    let (_, models_dir) = speech_settings_with_key_path(&self.cfg, Some(&self.store), &self.key_path);
                    let valid = islet_audio::list_piper_models(&models_dir);
                    if s.is_empty() || (!valid.is_empty() && !valid.contains(&s)) {
                        return Err(SettingsError::invalid(format!("piper_model không hợp lệ: {s}")));
                    }
                    piper_model = Some(s);
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong changes: {other}"))),
            }
        }

        // Ghi secret ra file riêng quyền 0600 (không lưu vào SQLite).
        if elevenlabs_clear_key {
            delete_secret_at(&self.key_path).map_err(|e| SettingsError::failed(format!("xoá API key: {e}")))?;
        } else if let Some(key) = elevenlabs_api_key.filter(|k| !k.is_empty()) {
            write_secret_at(&self.key_path, &key).map_err(|e| SettingsError::failed(format!("lưu API key: {e}")))?;
        }

        let save_opt = |k: &str, v: Option<String>| -> Result<(), SettingsError> {
            if let Some(val) = v {
                if val.is_empty() {
                    self.store.delete_setting(k).map_err(db_error)?;
                } else {
                    self.store.set_setting(k, &serde_json::json!(val)).map_err(db_error)?;
                }
            }
            Ok(())
        };
        save_opt(SPEECH_MODE, mode)?;
        save_opt(SPEECH_ONLINE_PROVIDER, online_provider)?;
        save_opt(SPEECH_EDGE_VOICE, edge_voice)?;
        save_opt(SPEECH_ELEVENLABS_MODEL, elevenlabs_model)?;
        save_opt(SPEECH_ELEVENLABS_VOICE, elevenlabs_voice)?;
        save_opt(SPEECH_OFFLINE_PROVIDER, offline_provider)?;
        save_opt(SPEECH_VIENEU_VOICE, vieneu_voice)?;
        save_opt(SPEECH_PIPER_MODEL, piper_model)?;
        if let Some(v) = enabled {
            self.store.set_setting(SPEECH_ENABLED, &serde_json::json!(v)).map_err(db_error)?;
            if let Some(tx) = &self.inputs {
                let _ = tx.send(Input::SetSpeechEnabled(v));
            }
        }

        let (tts, _) = speech_settings_with_key_path(&self.cfg, Some(&self.store), &self.key_path);
        self.speech.reconfigure(tts);
        Ok(self.get_speech())
    }

    pub fn test_speech(&self, text: &str) -> Result<(), SettingsError> {
        let state = self.state.lock().map(|s| s.clone()).unwrap_or_default();
        if state != "idle" {
            return Err(SettingsError::Busy(format!("Đang có lượt chạy ({state}), thử giọng đọc sau khi xong")));
        }
        let text = text.trim();
        let sentence = if text.is_empty() { DEFAULT_TEST_SPEECH } else { text };
        self.speech.test_say(sentence).map_err(SettingsError::failed)
    }

    pub fn wake_control(&self) -> Arc<WakeControl> {
        self.wake.clone()
    }

    pub fn get_wake(&self) -> Result<WakeInfo, SettingsError> {
        let ws = wake_settings(&self.cfg, Some(&self.store));
        Ok(WakeInfo {
            enabled: wake_enabled(Some(&self.store)),
            keywords: ws.effective.keywords.iter().map(|k| k.phrase().to_owned()).collect(),
            threshold: f64::from(ws.effective.threshold),
            default_keywords: ws.base.keywords.iter().map(|k| k.phrase().to_owned()).collect(),
            default_threshold: f64::from(ws.base.threshold),
            custom: ws.custom,
            voice_samples: ws.voice_files.len() as u32,
            voice_enabled: ws.voice_enabled,
            voice_active: !ws.effective.voice_samples.is_empty(),
            voice_threshold: f64::from(ws.effective.voice_threshold),
            voice_default_threshold: f64::from(ws.base.voice_threshold),
        })
    }

    pub fn check_keywords(&self, keywords: &[String]) -> Result<Vec<KeywordCheck>, SettingsError> {
        self.wake.check_keywords(keywords).map_err(SettingsError::failed)
    }

    /// Kiểm hết rồi mới lưu và áp. `reset` xoá phần đã chỉnh, về `config.toml`.
    pub fn set_wake(&self, changes: &HashMap<String, OwnedVariant>) -> Result<WakeInfo, SettingsError> {
        let mut enabled: Option<bool> = None;
        let mut keywords: Option<Vec<String>> = None;
        let mut threshold: Option<f64> = None;
        let mut reset = false;
        let mut voice_enabled: Option<bool> = None;
        let mut voice_threshold: Option<f64> = None;
        let mut voice_delete = false;
        let flag = |value: &OwnedVariant, key: &str| {
            bool::try_from(value.clone()).map_err(|_| SettingsError::invalid(format!("{key} phải là true hoặc false")))
        };
        for (key, value) in changes {
            match key.as_str() {
                "enabled" => enabled = Some(flag(value, "enabled")?),
                "keywords" => {
                    keywords = Some(
                        Vec::<String>::try_from(value.clone())
                            .map_err(|_| SettingsError::invalid("keywords phải là mảng chuỗi"))?,
                    );
                }
                "threshold" => {
                    threshold =
                        Some(f64::try_from(value.clone()).map_err(|_| SettingsError::invalid("threshold phải là số"))?);
                }
                "reset" => reset = flag(value, "reset")?,
                "voice_enabled" => voice_enabled = Some(flag(value, "voice_enabled")?),
                "voice_delete" => voice_delete = flag(value, "voice_delete")?,
                "voice_threshold" => {
                    voice_threshold = Some(
                        f64::try_from(value.clone())
                            .map_err(|_| SettingsError::invalid("voice_threshold phải là số"))?,
                    );
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong changes: {other}"))),
            }
        }

        // Kiểm hết rồi mới ghi: lỗi ở một khoá thì không khoá nào được lưu.
        let voice_dir = self.store.voice_dir();
        let has_voice = voice_dir.as_deref().is_some_and(|d| !crate::voice::sample_files(d).is_empty());
        if voice_enabled == Some(true) && (voice_delete || !has_voice) {
            return Err(SettingsError::invalid("Chưa ghi mẫu giọng, hãy ghi trước khi bật"));
        }
        if voice_delete && self.wake.enrolling() {
            return Err(SettingsError::Busy("Đang ghi mẫu giọng, dừng ghi trước khi xoá".into()));
        }
        if !reset {
            if let Some(t) = voice_threshold {
                validate_voice_threshold(t)?;
            }
            if let Some(keywords) = &keywords {
                self.validate_keywords(keywords)?;
            }
            if let Some(t) = threshold {
                validate_threshold(t)?;
            }
        }

        if voice_delete {
            if let Some(dir) = &voice_dir {
                crate::voice::delete(dir).map_err(|e| SettingsError::failed(format!("xoá mẫu giọng: {e:#}")))?;
            }
            self.store.delete_setting(WAKE_VOICE_ENABLED).map_err(db_error)?;
        } else if let Some(on) = voice_enabled {
            self.store.set_setting(WAKE_VOICE_ENABLED, &serde_json::json!(on)).map_err(db_error)?;
        }
        if reset {
            self.store.delete_setting(WAKE_KEYWORDS).map_err(db_error)?;
            self.store.delete_setting(WAKE_THRESHOLD).map_err(db_error)?;
            self.store.delete_setting(WAKE_VOICE_THRESHOLD).map_err(db_error)?;
        } else {
            if let Some(t) = voice_threshold {
                self.store.set_setting(WAKE_VOICE_THRESHOLD, &serde_json::json!(t)).map_err(db_error)?;
            }
            if let Some(keywords) = keywords {
                self.store.set_setting(WAKE_KEYWORDS, &serde_json::json!(keywords)).map_err(db_error)?;
            }
            if let Some(t) = threshold {
                self.store.set_setting(WAKE_THRESHOLD, &serde_json::json!(t)).map_err(db_error)?;
            }
        }

        let ws = wake_settings(&self.cfg, Some(&self.store));
        self.wake.apply(&ws.effective).map_err(SettingsError::failed)?;
        if let Some(v) = enabled {
            self.store.set_setting(WAKE_ENABLED, &serde_json::json!(v)).map_err(db_error)?;
            if let Some(tx) = &self.inputs {
                let _ = tx.send(Input::SetWakeEnabled(v));
            }
        }
        self.get_wake()
    }

    /// Bắt đầu nghe thử; trả số thế hệ của lần thử để lớp bus theo dõi người gọi rời bus.
    pub fn start_wake_test(&self, options: &HashMap<String, OwnedVariant>) -> Result<u64, SettingsError> {
        let state = self.state.lock().map(|s| s.clone()).unwrap_or_default();
        if state != "idle" {
            return Err(SettingsError::Busy(format!("Đang có lượt chạy ({state}), thử từ đánh thức sau khi xong")));
        }
        let ws = wake_settings(&self.cfg, Some(&self.store));
        let mut wake = ws.effective.clone();
        for (key, value) in options {
            match key.as_str() {
                "keywords" => {
                    let keywords = Vec::<String>::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("keywords phải là mảng chuỗi"))?;
                    self.validate_keywords(&keywords)?;
                    wake.keywords = keywords.into_iter().map(Keyword::Phrase).collect();
                }
                "threshold" => {
                    let t = f64::try_from(value.clone()).map_err(|_| SettingsError::invalid("threshold phải là số"))?;
                    validate_threshold(t)?;
                    wake.threshold = t as f32;
                }
                "voice_threshold" => {
                    let t = f64::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("voice_threshold phải là số"))?;
                    validate_voice_threshold(t)?;
                    wake.voice_threshold = t as f32;
                }
                "voice" => {
                    let on = bool::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("voice phải là true hoặc false"))?;
                    if !on {
                        wake.voice_samples.clear();
                    } else if ws.voice_files.is_empty() {
                        return Err(SettingsError::invalid("Chưa ghi mẫu giọng để thử"));
                    } else {
                        wake.voice_samples = ws.voice_files.clone();
                    }
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong options: {other}"))),
            }
        }
        self.wake.start_test(&wake).map_err(SettingsError::failed)
    }

    pub fn stop_wake_test(&self) {
        self.wake.stop_test("");
    }

    /// Bắt đầu ghi mẫu giọng; trả số thế hệ (để lớp bus theo dõi người gọi) và số lần cần nói. Đủ mẫu thì một task
    /// lưu, bật mẫu giọng, áp ngay và phát `VoiceEnrollDone`.
    pub fn start_voice_enroll(&self, options: &HashMap<String, OwnedVariant>) -> Result<(u64, u32), SettingsError> {
        let state = self.state.lock().map(|s| s.clone()).unwrap_or_default();
        if state != "idle" {
            return Err(SettingsError::Busy(format!("Đang có lượt chạy ({state}), ghi mẫu giọng sau khi xong")));
        }
        let mut needed = VOICE_COUNT_DEFAULT;
        for (key, value) in options {
            match key.as_str() {
                "count" => {
                    let n = u32::try_from(value.clone()).map_err(|_| SettingsError::invalid("count phải là số (u)"))?;
                    if !(VOICE_COUNT_MIN..=VOICE_COUNT_MAX).contains(&n) {
                        return Err(SettingsError::invalid(format!(
                            "Số lần ghi phải trong khoảng {VOICE_COUNT_MIN}–{VOICE_COUNT_MAX}, không phải {n}"
                        )));
                    }
                    needed = n;
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong options: {other}"))),
            }
        }
        if self.store.voice_dir().is_none() {
            return Err(SettingsError::failed("không có chỗ lưu mẫu giọng"));
        }
        let (generation, done) = self.wake.start_enroll(needed as usize).map_err(SettingsError::failed)?;
        let (cfg, store, wake) = (self.cfg.clone(), self.store.clone(), self.wake.clone());
        tokio::spawn(async move {
            // Lần ghi bị dừng (StopVoiceEnroll, hết giờ, người gọi rời bus) thì `done` bị bỏ, không có gì để lưu.
            let Ok(enrolled) = done.await else { return };
            let consistency = f64::from(enrolled.consistency);
            match complete_enroll(&cfg, &store, &wake, &enrolled) {
                Ok(count) => wake.notify(UiMsg::VoiceEnrollDone { count, consistency }),
                Err(e) => {
                    tracing::warn!("lưu mẫu giọng lỗi: {e}");
                    wake.notify(UiMsg::VoiceEnrollStopped(e));
                }
            }
        });
        Ok((generation, needed))
    }

    pub fn stop_voice_enroll(&self) {
        self.wake.stop_enroll("");
    }

    fn validate_keywords(&self, keywords: &[String]) -> Result<(), SettingsError> {
        if keywords.is_empty() {
            return Err(SettingsError::invalid("Cần ít nhất một cách viết từ đánh thức"));
        }
        let checks = self.wake.check_keywords(keywords).map_err(SettingsError::failed)?;
        let bad: Vec<String> =
            checks.iter().filter_map(|c| c.result.as_ref().err().map(|e| format!("\"{}\": {e}", c.phrase))).collect();
        if bad.is_empty() {
            Ok(())
        } else {
            Err(SettingsError::invalid(format!("Cách viết không dùng được: {}", bad.join("; "))))
        }
    }
}

/// Lưu các lần ghi đủ, bật mẫu giọng và áp cho bộ dò thường. Trả số mẫu đã lưu.
pub fn complete_enroll(cfg: &Config, store: &Store, wake: &WakeControl, enrolled: &Enrolled) -> Result<u32, String> {
    let dir = store.voice_dir().ok_or("không có chỗ lưu mẫu giọng")?;
    let files = crate::voice::save(&dir, &enrolled.clips).map_err(|e| format!("lưu mẫu giọng: {e:#}"))?;
    store.set_setting(WAKE_VOICE_ENABLED, &serde_json::json!(true)).map_err(|e| format!("cơ sở dữ liệu: {e:#}"))?;
    let ws = wake_settings(cfg, Some(store));
    wake.apply(&ws.effective)?;
    tracing::info!(samples = files.len(), consistency = enrolled.consistency, "đã lưu mẫu giọng");
    Ok(files.len() as u32)
}

fn validate_voice_threshold(t: f64) -> Result<(), SettingsError> {
    if (VOICE_THRESHOLD_MIN..=VOICE_THRESHOLD_MAX).contains(&t) {
        Ok(())
    } else {
        Err(SettingsError::invalid(format!(
            "Ngưỡng mẫu giọng phải trong khoảng {VOICE_THRESHOLD_MIN}–{VOICE_THRESHOLD_MAX}, không phải {t}"
        )))
    }
}

fn validate_threshold(t: f64) -> Result<(), SettingsError> {
    if (THRESHOLD_MIN..=THRESHOLD_MAX).contains(&t) {
        Ok(())
    } else {
        Err(SettingsError::invalid(format!("Ngưỡng phải trong khoảng {THRESHOLD_MIN}–{THRESHOLD_MAX}, không phải {t}")))
    }
}

fn db_error(e: anyhow::Error) -> SettingsError {
    SettingsError::failed(format!("cơ sở dữ liệu: {e:#}"))
}

/// `a{sv}` của `GetWake`/`SetWake`.
pub fn wake_map(info: &WakeInfo) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("enabled".to_owned(), OwnedVariant::from(info.enabled));
    map.insert("keywords".to_owned(), owned(info.keywords.clone())?);
    map.insert("threshold".to_owned(), OwnedVariant::from(info.threshold));
    map.insert("default_keywords".to_owned(), owned(info.default_keywords.clone())?);
    map.insert("default_threshold".to_owned(), OwnedVariant::from(info.default_threshold));
    map.insert("custom".to_owned(), OwnedVariant::from(info.custom));
    map.insert("voice_samples".to_owned(), OwnedVariant::from(info.voice_samples));
    map.insert("voice_enabled".to_owned(), OwnedVariant::from(info.voice_enabled));
    map.insert("voice_active".to_owned(), OwnedVariant::from(info.voice_active));
    map.insert("voice_threshold".to_owned(), OwnedVariant::from(info.voice_threshold));
    map.insert("voice_default_threshold".to_owned(), OwnedVariant::from(info.voice_default_threshold));
    Ok(map)
}

fn owned<T: Into<Variant<'static>>>(value: T) -> Result<OwnedVariant, SettingsError> {
    OwnedVariant::try_from(value.into()).map_err(|e| SettingsError::failed(format!("giá trị D-Bus: {e}")))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Thư mục model tối thiểu cho `check_keywords`: từ điển âm vị và `tokens.txt`.
    struct ModelDir(PathBuf);

    impl ModelDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "islet-settings-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let model = dir.join("kws-test");
            std::fs::create_dir_all(&model).unwrap();
            std::fs::write(model.join("en.phone"), "HEY HH EY1\nNEKO N EY K O\nBOT B AO1 T\n").unwrap();
            std::fs::write(model.join("tokens.txt"), "HH\nEY1\nN\nEY\nK\nO\nB\nAO1\nT\n").unwrap();
            Self(dir)
        }

        fn config(&self) -> Config {
            toml::from_str(&format!(
                r#"
                [audio]
                models_dir = "{}"
                [audio.wake]
                model = "kws-test"
                keywords = ["HEY NEKO"]
                threshold = 0.3
                "#,
                self.0.display()
            ))
            .unwrap()
        }
    }

    impl Drop for ModelDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn service(cfg: &Config, store: &Arc<Store>) -> SettingsService {
        let ws = wake_settings(cfg, Some(store));
        let wake = Arc::new(WakeControl::disabled(ws.base, ws.models_dir));
        let speech = Arc::new(SpeechControl::disabled());
        let updater = Arc::new(UpdateControl::new());
        SettingsService::new(
            cfg.clone(),
            store.clone(),
            wake,
            speech,
            updater,
            None,
            Arc::new(Mutex::new("idle".into())),
        )
    }

    fn changes(pairs: &[(&str, OwnedVariant)]) -> HashMap<String, OwnedVariant> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
    }

    #[test]
    fn no_stored_values_uses_config() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, ws.base.keywords);
        assert_eq!(ws.effective.threshold, ws.base.threshold);
        assert!(!ws.custom);
        assert!(ws.warnings.is_empty());
    }

    #[test]
    fn stored_values_override_config() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_KEYWORDS, &serde_json::json!(["HEY BOT"])).unwrap();
        store.set_setting(WAKE_THRESHOLD, &serde_json::json!(0.5)).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, vec![Keyword::Phrase("HEY BOT".into())]);
        assert_eq!(ws.effective.threshold, 0.5);
        assert!(ws.custom);
        assert!(ws.warnings.is_empty());
    }

    #[test]
    fn broken_stored_keyword_falls_back_to_config() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_KEYWORDS, &serde_json::json!(["HEY XYZ"])).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, ws.base.keywords);
        assert!(!ws.custom);
        assert_eq!(ws.warnings.len(), 1);
        assert!(ws.warnings[0].contains("HEY XYZ"), "{:?}", ws.warnings);
    }

    #[test]
    fn stored_threshold_out_of_range_falls_back() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_THRESHOLD, &serde_json::json!(0.99)).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.threshold, ws.base.threshold);
        assert!(!ws.custom);
        assert_eq!(ws.warnings.len(), 1);
    }

    #[test]
    fn valid_threshold_survives_broken_keywords() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_KEYWORDS, &serde_json::json!(["HEY XYZ"])).unwrap();
        store.set_setting(WAKE_THRESHOLD, &serde_json::json!(0.7)).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, ws.base.keywords);
        assert_eq!(ws.effective.threshold, 0.7);
        assert!(ws.custom);
    }

    #[test]
    fn set_wake_saves_and_resets() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        let info = svc.set_wake(&changes(&[("threshold", OwnedVariant::from(0.6))])).unwrap();
        assert!((info.threshold - 0.6).abs() < 1e-6, "{}", info.threshold);
        assert!(info.custom);
        assert_eq!(store.setting(WAKE_THRESHOLD).unwrap().unwrap(), serde_json::json!(0.6));

        let info = svc.set_wake(&changes(&[("keywords", owned(vec!["HEY BOT".to_owned()]).unwrap())])).unwrap();
        assert_eq!(info.keywords, vec!["HEY BOT".to_owned()]);
        assert!((info.threshold - 0.6).abs() < 1e-6, "{}", info.threshold);

        let info = svc.set_wake(&changes(&[("reset", OwnedVariant::from(true))])).unwrap();
        assert!(!info.custom);
        assert_eq!(info.keywords, info.default_keywords);
        assert_eq!(info.threshold, info.default_threshold);
        assert!(store.setting(WAKE_KEYWORDS).unwrap().is_none());
        assert!(store.setting(WAKE_THRESHOLD).unwrap().is_none());
    }

    #[test]
    fn set_wake_rejects_bad_values() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        let err = svc.set_wake(&changes(&[("threshold", OwnedVariant::from(2.0))])).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.InvalidArgs");

        let err = svc.set_wake(&changes(&[("keywords", owned(vec!["HEY XYZ".to_owned()]).unwrap())])).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.InvalidArgs");
        assert!(format!("{err}").contains("HEY XYZ"), "{err}");

        let err = svc.set_wake(&changes(&[("keywords", owned(Vec::<String>::new()).unwrap())])).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.InvalidArgs");
    }

    #[test]
    fn start_wake_test_busy_or_no_audio() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        // Không có lớp âm thanh: Failed.
        let err = svc.start_wake_test(&HashMap::new()).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.Failed");

        // Đang có lượt: Busy.
        *svc.state.lock().unwrap() = "listening".into();
        let err = svc.start_wake_test(&HashMap::new()).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "io.github.hotamago.Islet.Error.Busy");
    }

    fn err_name(err: &SettingsError) -> String {
        zbus::DBusError::name(err).as_str().to_owned()
    }

    #[test]
    fn voice_samples_drive_the_detector() {
        let model = ModelDir::new();
        let cfg = model.config();
        // Kho trên đĩa trong thư mục tạm của model: mẫu giọng nằm cạnh file cơ sở dữ liệu.
        let store = Arc::new(Store::open(&model.0.join("islet.db")).unwrap());
        let svc = service(&cfg, &store);
        const INVALID: &str = "org.freedesktop.DBus.Error.InvalidArgs";

        let info = svc.get_wake().unwrap();
        assert_eq!((info.voice_samples, info.voice_enabled, info.voice_active), (0, true, false));
        assert_eq!(info.voice_threshold, info.voice_default_threshold);
        let err = svc.set_wake(&changes(&[("voice_enabled", OwnedVariant::from(true))])).unwrap_err();
        assert_eq!(err_name(&err), INVALID, "chưa ghi thì không bật được");

        let clip: Vec<f32> = (0..12_000).map(|i| (i as f32 * 0.05).sin() * 0.2).collect();
        let enrolled = Enrolled { clips: vec![clip; 4], consistency: 0.9 };
        assert_eq!(complete_enroll(&cfg, &store, &svc.wake, &enrolled).unwrap(), 4);
        let info = svc.get_wake().unwrap();
        assert_eq!((info.voice_samples, info.voice_enabled, info.voice_active), (4, true, true));
        assert_eq!(wake_settings(&cfg, Some(&store)).effective.voice_samples.len(), 4);
        let dir = store.voice_dir().unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }

        // Tắt: giữ mẫu, dò bằng KWS.
        let info = svc.set_wake(&changes(&[("voice_enabled", OwnedVariant::from(false))])).unwrap();
        assert_eq!((info.voice_samples, info.voice_enabled, info.voice_active), (4, false, false));
        assert!(wake_settings(&cfg, Some(&store)).effective.voice_samples.is_empty());
        let info = svc.set_wake(&changes(&[("voice_enabled", OwnedVariant::from(true))])).unwrap();
        assert!(info.voice_active);

        // Ngưỡng: ngoài khoảng thì từ chối, trong khoảng thì lưu; reset về mặc định.
        let err = svc.set_wake(&changes(&[("voice_threshold", OwnedVariant::from(0.3))])).unwrap_err();
        assert_eq!(err_name(&err), INVALID);
        let info = svc.set_wake(&changes(&[("voice_threshold", OwnedVariant::from(0.85))])).unwrap();
        assert!((info.voice_threshold - 0.85).abs() < 1e-6 && info.custom);
        let info = svc.set_wake(&changes(&[("reset", OwnedVariant::from(true))])).unwrap();
        assert_eq!(info.voice_threshold, info.voice_default_threshold);
        assert!(info.voice_active, "reset không xoá mẫu giọng");

        // Một khoá sai thì không khoá nào được ghi: xoá mẫu kèm cách viết sai không xoá gì.
        let err = svc
            .set_wake(&changes(&[
                ("voice_delete", OwnedVariant::from(true)),
                ("keywords", owned(vec!["HEY XYZ".to_owned()]).unwrap()),
            ]))
            .unwrap_err();
        assert_eq!(err_name(&err), INVALID);
        assert_eq!(svc.get_wake().unwrap().voice_samples, 4, "mẫu giọng còn nguyên");
        let err = svc
            .set_wake(&changes(&[("voice_enabled", OwnedVariant::from(false)), ("threshold", OwnedVariant::from(2.0))]))
            .unwrap_err();
        assert_eq!(err_name(&err), INVALID);
        assert!(svc.get_wake().unwrap().voice_enabled, "voice_enabled không bị ghi");

        // Xoá: hết mẫu, về KWS; bật lại cùng lúc thì từ chối.
        let err = svc
            .set_wake(&changes(&[
                ("voice_delete", OwnedVariant::from(true)),
                ("voice_enabled", OwnedVariant::from(true)),
            ]))
            .unwrap_err();
        assert_eq!(err_name(&err), INVALID);
        let info = svc.set_wake(&changes(&[("voice_delete", OwnedVariant::from(true))])).unwrap();
        assert_eq!((info.voice_samples, info.voice_enabled, info.voice_active), (0, true, false));
        assert!(!dir.exists());
    }

    #[test]
    fn start_voice_enroll_checks() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open(&model.0.join("islet.db")).unwrap());
        let svc = service(&cfg, &store);
        let count = |n: u32| changes(&[("count", OwnedVariant::from(n))]);

        let err = svc.start_voice_enroll(&count(2)).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.InvalidArgs");
        let err = svc.start_voice_enroll(&changes(&[("lạ", OwnedVariant::from(1u32))])).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.InvalidArgs");
        // Không có lớp âm thanh: Failed.
        let err = svc.start_voice_enroll(&HashMap::new()).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.Failed");
        // Đang có lượt: Busy.
        *svc.state.lock().unwrap() = "thinking".into();
        let err = svc.start_voice_enroll(&HashMap::new()).unwrap_err();
        assert_eq!(err_name(&err), "io.github.hotamago.Islet.Error.Busy");
        // Kho trong RAM: không có chỗ lưu.
        let mem = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &mem);
        let err = svc.start_voice_enroll(&HashMap::new()).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.Failed");
        // Thử bằng mẫu giọng khi chưa ghi: InvalidArgs.
        let err = svc.start_wake_test(&changes(&[("voice", OwnedVariant::from(true))])).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.InvalidArgs");
    }

    #[test]
    fn speech_settings_validate_and_store_secret_safely() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut svc = service(&cfg, &store);
        svc.key_path = model.0.join("secrets/elevenlabs.apikey");

        let info = svc.get_speech();
        assert_eq!(info.mode, "auto");
        assert_eq!(info.online_provider, "edge");
        assert_eq!(info.edge_voice, "vi-VN-HoaiMyNeural");
        assert_eq!(info.offline_provider, "vieneu");
        assert_eq!(info.vieneu_voice, "Trúc Ly");
        assert!(!info.elevenlabs_has_key);

        let info = svc
            .set_speech(&changes(&[
                ("online_provider", owned("elevenlabs".to_owned()).unwrap()),
                ("elevenlabs_api_key", owned("el-secret-xyz".to_owned()).unwrap()),
                ("elevenlabs_model", owned("eleven_multilingual_v2".to_owned()).unwrap()),
                ("vieneu_voice", owned("Ngọc Huyền".to_owned()).unwrap()),
                ("mode", owned("offline".to_owned()).unwrap()),
            ]))
            .unwrap();
        assert_eq!(info.mode, "offline");
        assert_eq!(info.online_provider, "elevenlabs");
        assert_eq!(info.elevenlabs_model, "eleven_multilingual_v2");
        assert_eq!(info.vieneu_voice, "Ngọc Huyền");
        assert!(info.elevenlabs_has_key);
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&svc.key_path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // Không lưu API key trong SQLite.
        assert!(store.setting("speech.elevenlabs_api_key").unwrap().is_none());

        // Từ chối giá trị sai.
        let err = svc.set_speech(&changes(&[("vieneu_voice", owned("Giọng Lạ".to_owned()).unwrap())])).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.InvalidArgs");
        let err = svc.set_speech(&changes(&[("online_provider", owned("foo".to_owned()).unwrap())])).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.InvalidArgs");

        // Xoá API key.
        let info = svc.set_speech(&changes(&[("elevenlabs_clear_key", OwnedVariant::from(true))])).unwrap();
        assert!(!info.elevenlabs_has_key);
        assert!(!svc.key_path.exists());
    }

    #[test]
    fn asr_settings_validate_and_store_groq_key_safely() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut svc = service(&cfg, &store);
        svc.groq_key_path = model.0.join("secrets/groq.apikey");
        svc.key_path = model.0.join("secrets/elevenlabs.apikey");

        let info = svc.get_asr();
        assert_eq!(info.mode, "offline");
        assert_eq!(info.online_provider, "groq");
        assert_eq!(info.groq_model, "whisper-large-v3-turbo");
        assert_eq!(info.elevenlabs_model, "scribe_v2");
        assert_eq!(info.language, "vi");
        assert!(!info.groq_has_key);

        let info = svc
            .set_asr(&changes(&[
                ("mode", owned("auto".to_owned()).unwrap()),
                ("groq_api_key", owned("gsk-secret-123".to_owned()).unwrap()),
                ("groq_model", owned("whisper-large-v3".to_owned()).unwrap()),
                ("language", owned(String::new()).unwrap()),
            ]))
            .unwrap();
        assert_eq!(info.mode, "auto");
        assert!(info.groq_has_key);
        assert_eq!(info.groq_model, "whisper-large-v3");
        assert_eq!(info.language, "");
        assert!(store.setting("asr.groq_api_key").unwrap().is_none());

        let err = svc.set_asr(&changes(&[("online_provider", owned("bad".to_owned()).unwrap())])).unwrap_err();
        assert_eq!(err_name(&err), "org.freedesktop.DBus.Error.InvalidArgs");

        let info = svc.set_asr(&changes(&[("groq_clear_key", OwnedVariant::from(true))])).unwrap();
        assert!(!info.groq_has_key);
        assert!(!svc.groq_key_path.exists());
    }

    #[test]
    fn general_and_toggle_settings_persist() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        let g = svc.get_general();
        assert_eq!(g.language, "vi");
        assert!(g.check_updates);
        let g = svc
            .set_general(&changes(&[
                ("language", owned("en".to_owned()).unwrap()),
                ("check_updates", OwnedVariant::from(false)),
            ]))
            .unwrap();
        assert_eq!(g.language, "en");
        assert!(!g.check_updates);

        let s = svc.set_speech(&changes(&[("enabled", OwnedVariant::from(false))])).unwrap();
        assert!(!s.enabled);
        let w = svc.set_wake(&changes(&[("enabled", OwnedVariant::from(false))])).unwrap();
        assert!(!w.enabled);
    }

    #[test]
    fn key_names() {
        assert_eq!(agent_model("omp"), "agent.omp.model");
        assert_eq!(agent_effort("omp"), "agent.omp.effort");
        assert_eq!(AGENT, "agent");
    }
}
