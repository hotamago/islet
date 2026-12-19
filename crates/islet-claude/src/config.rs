use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Cấu hình cách chạy `claude`. Đọc được từ TOML (mục `[claude]` trong cấu hình daemon).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeConfig {
    /// Chương trình `claude` (mở rộng `~`). Trống thì tìm trong PATH rồi `~/.local/bin/claude`.
    /// Daemon chạy dưới systemd --user nên PATH thường không có `~/.local/bin`: đặt rõ thì chắc hơn.
    pub bin: Option<PathBuf>,
    /// Model, ví dụ `sonnet`, `opus`, `haiku`. Trống thì theo cài đặt của Claude Code.
    pub model: Option<String>,
    /// `--permission-mode`: `default`, `acceptEdits`, `plan`, `bypassPermissions`…
    /// Mặc định `default`: mọi tool cần quyền đều hỏi qua hòn đảo.
    pub permission_mode: String,
    /// Đối số thêm, nối vào cuối lệnh. Phần tử bắt đầu bằng `~/` được mở rộng thành thư mục nhà, ví dụ
    /// `["--system-prompt-file", "~/.claude/system-prompt.md"]` để phiên chạy cùng system prompt như trong terminal.
    pub extra_args: Vec<String>,
    /// Chờ bắt tay `initialize` tối đa bao lâu.
    #[serde(rename = "startup_timeout_ms", with = "millis")]
    pub startup_timeout: Duration,
    /// Ngắt lượt mà CLI không xác nhận trong khoảng này thì giết tiến trình.
    #[serde(rename = "interrupt_timeout_ms", with = "millis")]
    pub interrupt_timeout: Duration,
    /// Rảnh quá lâu thì đóng tiến trình (lần gửi sau tự mở lại bằng `--resume`). `None` (0 trong TOML): giữ mãi.
    #[serde(rename = "idle_timeout_ms", with = "opt_millis")]
    pub idle_timeout: Option<Duration>,
    /// Thư mục phiên của Claude Code. Trống thì `~/.claude/projects`.
    pub projects_dir: Option<PathBuf>,
    /// Thư mục đăng ký tiến trình đang chạy. Trống thì `~/.claude/sessions`.
    pub sessions_dir: Option<PathBuf>,
}

impl Default for ClaudeConfig {
    fn default() -> Self {
        Self {
            bin: None,
            model: None,
            permission_mode: "default".into(),
            extra_args: Vec::new(),
            startup_timeout: Duration::from_secs(30),
            interrupt_timeout: Duration::from_secs(2),
            idle_timeout: Some(Duration::from_secs(600)),
            projects_dir: None,
            sessions_dir: None,
        }
    }
}

impl ClaudeConfig {
    /// Chương trình sẽ chạy.
    pub fn resolve_program(&self) -> Option<PathBuf> {
        if let Some(p) = &self.bin {
            let p = expand_tilde(p);
            return if p.components().count() > 1 {
                is_executable(&p).then_some(p)
            } else {
                find_in_path(&p)
            };
        }
        find_in_path(Path::new("claude")).or_else(|| {
            let p = home_dir()?.join(".local/bin/claude");
            p.is_file().then_some(p)
        })
    }

    /// Đối số thêm sau khi mở rộng `~/`.
    pub fn expanded_extra_args(&self) -> Vec<String> {
        self.extra_args
            .iter()
            .map(|a| match (a.strip_prefix("~/"), home_dir()) {
                (Some(rest), Some(home)) => home.join(rest).to_string_lossy().into_owned(),
                _ => a.clone(),
            })
            .collect()
    }

    /// `~/.claude/projects` hoặc giá trị đã cấu hình.
    pub fn projects_dir(&self) -> PathBuf {
        self.projects_dir
            .as_deref()
            .map(expand_tilde)
            .unwrap_or_else(|| claude_home().join("projects"))
    }

    /// `~/.claude/sessions` hoặc giá trị đã cấu hình.
    pub fn sessions_dir(&self) -> PathBuf {
        self.sessions_dir
            .as_deref()
            .map(expand_tilde)
            .unwrap_or_else(|| claude_home().join("sessions"))
    }
}

/// Mở rộng `~` hoặc `~/…` thành thư mục nhà.
pub fn expand_tilde(p: &Path) -> PathBuf {
    let Some(home) = home_dir() else {
        return p.to_path_buf();
    };
    match p.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => p.to_path_buf(),
    }
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

fn claude_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    home_dir()
        .unwrap_or_else(|| PathBuf::from("/"))
        .join(".claude")
}

fn find_in_path(name: &Path) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

mod millis {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::Duration;

    pub fn serialize<S: Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(d.as_millis() as u64)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
        Ok(Duration::from_millis(u64::deserialize(d)?))
    }
}

mod opt_millis {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::Duration;

    pub fn serialize<S: Serializer>(d: &Option<Duration>, s: S) -> Result<S::Ok, S::Error> {
        // 0 nghĩa là không đóng khi rảnh.
        s.serialize_u64(d.map(|d| d.as_millis() as u64).unwrap_or(0))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Duration>, D::Error> {
        let ms = u64::deserialize(d)?;
        Ok((ms > 0).then(|| Duration::from_millis(ms)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilde_and_toml_keys() {
        let home = home_dir().unwrap();
        let cfg: ClaudeConfig = toml_like(
            r#"{"bin":"~/.local/bin/claude","extra_args":["--system-prompt-file","~/.claude/system-prompt.md","~x"],"idle_timeout_ms":0}"#,
        );
        assert_eq!(
            expand_tilde(cfg.bin.as_deref().unwrap()),
            home.join(".local/bin/claude")
        );
        let args = cfg.expanded_extra_args();
        assert_eq!(
            args[1],
            home.join(".claude/system-prompt.md").to_string_lossy()
        );
        assert_eq!(args[2], "~x");
        assert_eq!(cfg.idle_timeout, None);
        assert_eq!(cfg.permission_mode, "default");
        assert_eq!(expand_tilde(Path::new("/abs")), PathBuf::from("/abs"));
    }

    fn toml_like(json: &str) -> ClaudeConfig {
        serde_json::from_str(json).unwrap()
    }
}
