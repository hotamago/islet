//! Cấu hình daemon: `~/.config/islet/config.toml`. Mọi khoá đều có mặc định, file rỗng vẫn chạy được.
//!
//! Mục `[audio]` và `[claude.process]` được chuyển nguyên cho crate tương ứng, nên daemon không phải biết
//! hết khoá của chúng.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub nlu: NluConfig,
    pub claude: ClaudeConfig,
    pub agent: AgentConfig,
    pub ui: UiConfig,
    pub speech: SpeechConfig,
    /// Chuyển nguyên cho `islet-audio`.
    pub audio: toml::Table,
}

/// Lớp 2 chạy agent nào, và các agent ACP khai thêm.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    /// Agent mặc định khi bảng `setting` chưa có khoá `agent`.
    pub default: String,
    /// Tự động cho phép agent chạy công cụ mà không hỏi xác nhận (mặc định khi `setting` chưa có `agent.yolo`).
    pub yolo: bool,
    /// Agent ACP theo id: `omp`, `agy` có sẵn, người dùng khai thêm hoặc ghi đè.
    pub acp: HashMap<String, AcpAgentConfig>,
}

/// Một agent ACP: lệnh chạy, tên hiển thị, biến môi trường.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpAgentConfig {
    pub command: Vec<String>,
    pub label: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

impl Default for AgentConfig {
    fn default() -> Self {
        let mut acp = HashMap::new();
        acp.insert(
            "omp".to_owned(),
            AcpAgentConfig { command: vec!["omp".into(), "acp".into()], label: "omp".into(), env: HashMap::new() },
        );
        acp.insert(
            "agy".to_owned(),
            AcpAgentConfig {
                command: vec!["agy".into(), "acp".into()],
                label: "Antigravity".into(),
                env: HashMap::new(),
            },
        );
        Self { default: "claude".into(), yolo: false, acp }
    }
}

impl<'de> Deserialize<'de> for AgentConfig {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize, Default)]
        #[serde(default, deny_unknown_fields)]
        struct Raw {
            default: Option<String>,
            yolo: Option<bool>,
            acp: Option<HashMap<String, AcpAgentConfig>>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let mut out = AgentConfig::default();
        if let Some(default) = raw.default {
            out.default = default;
        }
        if let Some(yolo) = raw.yolo {
            out.yolo = yolo;
        }
        if let Some(acp) = raw.acp {
            out.acp.extend(acp);
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NluConfig {
    /// Thư mục chứa `intents/<ngôn ngữ>/*.yaml` và `actions.yaml`. Trống thì dùng thư mục dữ liệu đã cài.
    pub data_dir: Option<PathBuf>,
    pub language: String,
    /// Điểm tối thiểu để chạy lệnh lớp 1; thấp hơn thì chuyển lớp 2.
    pub min_score: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClaudeConfig {
    pub enabled: bool,
    /// Thời gian hiện câu sắp gửi để còn kịp huỷ.
    pub grace_ms: u64,
    /// Hết thời gian chờ trả lời câu hỏi quyền thì từ chối.
    pub confirm_timeout_ms: u64,
    /// Thư mục làm việc khi phải tạo phiên mới.
    pub default_cwd: PathBuf,
    /// Phiên ghim lần đầu khi DB chưa có phiên nào.
    pub initial_session: Option<SessionSeed>,
    /// Dặn thêm tiến trình Claude của daemon (`--append-system-prompt`): câu trả lời hiện trên thẻ nhỏ và đoạn
    /// đầu được đọc thành tiếng. Chỉ áp cho tiến trình của Islet, không đổi phiên khi mở trong terminal. Trống thì
    /// không dặn.
    pub voice_prompt: String,
    /// Chuyển nguyên cho `islet-claude` (đường dẫn claude, model, permission_mode, đối số thêm).
    pub process: toml::Table,
}

/// Mặc định của `[claude] voice_prompt`.
pub const VOICE_PROMPT: &str = "Câu hỏi này đến từ Islet, trợ lý giọng nói trên máy của người dùng. Câu trả lời \
hiện trên một thẻ nhỏ và đoạn đầu tiên được đọc thành tiếng. Hãy mở đầu bằng một hoặc hai câu ngắn trả lời thẳng ý \
chính, viết như lời nói: không markdown, không mã, không đường dẫn, không bảng. Chi tiết, nếu cần, đặt sau một dòng \
trống.";

/// Tự mở nghe tiếp sau khi agent trả lời xong.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FollowupMode {
    /// Không tự mở nghe tiếp.
    Off,
    /// Chỉ tự nghe tiếp khi câu trả lời của agent kết thúc bằng dấu `?`.
    #[default]
    Question,
    /// Luôn tự nghe tiếp sau mọi lượt giọng nói với agent.
    Always,
}

/// Đọc thành tiếng. Giọng, tốc độ, loa nằm ở `[audio.tts]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpeechConfig {
    pub enabled: bool,
    /// Đọc cả lượt gõ chữ (`islet say`, ô nhập của hòn đảo). Mặc định chỉ đọc lượt gọi bằng giọng nói.
    pub speak_typed: bool,
    /// Đọc tối đa chừng này ký tự của câu trả lời Claude (chỉ đoạn đầu).
    pub max_chars: usize,
    /// Đọc xong mà đã quá giờ thu thì hiện thêm chừng này (ms) rồi thu.
    pub linger_ms: u64,
    /// Phát âm báo ngắn (earcon) khi nghe từ đánh thức, hỏi xác nhận và báo lỗi.
    pub earcon: bool,
    /// Tự động nghe câu nối tiếp sau khi agent trả lời xong.
    pub followup: FollowupMode,
}

impl Default for SpeechConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            speak_typed: false,
            max_chars: 500,
            linger_ms: 1500,
            earcon: true,
            followup: FollowupMode::Question,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSeed {
    pub id: String,
    pub cwd: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    /// Hiện kết quả lớp 1 bao lâu rồi thu lại.
    pub done_hide_ms: u64,
    /// Câu trả lời của Claude hiện ít nhất và nhiều nhất bao lâu (tính theo độ dài chữ).
    pub reply_hide_min_ms: u64,
    pub reply_hide_max_ms: u64,
    /// Mỗi ký tự trả lời cộng thêm bao nhiêu ms thời gian hiện.
    pub reply_ms_per_char: u64,
    /// Thời gian chờ câu trả lời "đồng ý/huỷ" cho lệnh cần xác nhận.
    pub confirm_timeout_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            nlu: NluConfig::default(),
            claude: ClaudeConfig::default(),
            agent: AgentConfig::default(),
            ui: UiConfig::default(),
            speech: SpeechConfig::default(),
            audio: toml::Table::new(),
        }
    }
}

impl Default for NluConfig {
    fn default() -> Self {
        Self { data_dir: None, language: "vi".into(), min_score: 0.75 }
    }
}

impl Default for ClaudeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            grace_ms: 1200,
            confirm_timeout_ms: 20_000,
            default_cwd: home(),
            initial_session: None,
            voice_prompt: VOICE_PROMPT.into(),
            process: toml::Table::new(),
        }
    }
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            done_hide_ms: 2500,
            reply_hide_min_ms: 6000,
            reply_hide_max_ms: 30_000,
            reply_ms_per_char: 60,
            confirm_timeout_ms: 10_000,
        }
    }
}

impl Config {
    /// Đọc file cấu hình; không có file thì dùng mặc định.
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let path = path.map(Path::to_path_buf).unwrap_or_else(default_config_path);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path).with_context(|| format!("đọc {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("phân tích {}", path.display()))
    }

    /// Thư mục dữ liệu (câu mẫu, hành động): cấu hình, `ISLET_DATA_DIR` (AppImage), bản cài cho user,
    /// `/usr/share/islet/data` (.deb), rồi thư mục `data/` của repo khi chạy dev.
    pub fn data_dir(&self) -> PathBuf {
        if let Some(d) = &self.nlu.data_dir {
            return expand_tilde(d);
        }
        if let Some(d) = std::env::var_os("ISLET_DATA_DIR") {
            let p = PathBuf::from(d);
            if p.join("actions.yaml").exists() {
                return p;
            }
        }
        let installed = data_home().join("data");
        if installed.join("actions.yaml").exists() {
            return installed;
        }
        let system = PathBuf::from("/usr/share/islet/data");
        if system.join("actions.yaml").exists() {
            return system;
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    /// Thư mục câu mẫu người dùng tự thêm, nạp sau thư viện chính.
    pub fn user_intents_dir(&self) -> PathBuf {
        config_home().join("intents")
    }
}

pub fn home() -> PathBuf {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn config_home() -> PathBuf {
    directories::BaseDirs::new().map(|b| b.config_dir().join("islet")).unwrap_or_else(|| home().join(".config/islet"))
}

pub fn data_home() -> PathBuf {
    directories::BaseDirs::new()
        .map(|b| b.data_dir().join("islet"))
        .unwrap_or_else(|| home().join(".local/share/islet"))
}

pub fn default_config_path() -> PathBuf {
    config_home().join("config.toml")
}

pub fn expand_tilde(p: &Path) -> PathBuf {
    match p.strip_prefix("~") {
        Ok(rest) => home().join(rest),
        Err(_) => p.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c.nlu.min_score, 0.75);
        assert!(c.claude.enabled);
    }

    #[test]
    fn seed_and_passthrough_tables() {
        let c: Config = toml::from_str(
            r#"
            [audio]
            device = "USB"
            [claude]
            grace_ms = 500
            [claude.initial_session]
            id = "abc"
            cwd = "/tmp"
            [claude.process]
            model = "haiku"
            "#,
        )
        .unwrap();
        assert_eq!(c.claude.grace_ms, 500);
        assert_eq!(c.claude.initial_session.unwrap().id, "abc");
        assert_eq!(c.claude.process["model"].as_str(), Some("haiku"));
        assert_eq!(c.audio["device"].as_str(), Some("USB"));
    }

    #[test]
    fn agent_defaults_and_user_override() {
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c.agent.default, "claude");
        assert!(!c.agent.yolo);
        assert_eq!(c.agent.acp["omp"].command, ["omp", "acp"]);
        assert_eq!(c.agent.acp["agy"].label, "Antigravity");

        let c: Config = toml::from_str(
            r#"
            [agent]
            default = "omp"
            yolo = true
            [agent.acp.omp]
            command = ["/opt/omp", "acp"]
            label = "omp riêng"
            [agent.acp.omp.env]
            OMP_MODE = "yolo"
            [agent.acp.mine]
            command = ["mine", "acp"]
            label = "Mine"
            "#,
        )
        .unwrap();
        assert_eq!(c.agent.default, "omp");
        assert!(c.agent.yolo);
        assert_eq!(c.agent.acp["omp"].command, ["/opt/omp", "acp"]);
        assert_eq!(c.agent.acp["omp"].label, "omp riêng");
        assert_eq!(c.agent.acp["omp"].env["OMP_MODE"], "yolo");
        assert_eq!(c.agent.acp["mine"].label, "Mine");
        // Agent có sẵn không bị ghi đè thì giữ nguyên.
        assert_eq!(c.agent.acp["agy"].command, ["agy", "acp"]);
    }

    #[test]
    fn unknown_key_is_an_error() {
        assert!(toml::from_str::<Config>("[ui]\nfoo = 1").is_err());
    }

    #[test]
    fn example_config_parses() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/config.example.toml");
        let c = Config::load(Some(&path)).unwrap();
        assert_eq!(c.claude.grace_ms, 1200);
        crate::glue::claude::proc_config(&c).unwrap();
        let a = crate::glue::audio::audio_config(&c).unwrap();
        let d = islet_audio::AudioConfig::default();
        assert_eq!(a.vad.endpoint_silence_ms, d.vad.endpoint_silence_ms);
        assert_eq!(a.asr.unload_after_s, d.asr.unload_after_s);
    }
}
