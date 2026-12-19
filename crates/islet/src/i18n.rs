//! Đa ngôn ngữ tối giản cho thông báo lõi của daemon (`vi` / `en`).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Vi,
    En,
}

/// Xác định ngôn ngữ hiệu lực từ cài đặt (`"vi"`, `"en"`, hoặc `"auto"` theo locale môi trường).
pub fn resolve_lang(setting: &str) -> Lang {
    match setting.trim().to_ascii_lowercase().as_str() {
        "vi" => Lang::Vi,
        "en" => Lang::En,
        "auto" => {
            for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                if let Ok(val) = std::env::var(key) {
                    let v = val.trim().to_ascii_lowercase();
                    if v.is_empty() || v == "c" || v == "posix" {
                        continue;
                    }
                    return if v.starts_with("vi") { Lang::Vi } else { Lang::En };
                }
            }
            Lang::Vi
        }
        _ => Lang::Vi,
    }
}

pub fn no_match(lang: Lang) -> &'static str {
    match lang {
        Lang::Vi => "Chưa có lệnh này",
        Lang::En => "Unknown command",
    }
}

pub fn missing_agent_title(lang: Lang) -> &'static str {
    match lang {
        Lang::Vi => "Chưa cài trợ lý CLI lớp 2",
        Lang::En => "No layer-2 CLI agent installed",
    }
}

pub fn missing_agent_body(lang: Lang) -> &'static str {
    match lang {
        Lang::Vi => {
            "Câu này nằm ngoài từ điển lệnh nhanh (lớp 1), nhưng máy chưa cài CLI agent lớp 2 nào.\n\nHãy cài ít nhất một trợ lý CLI hỗ trợ (**Claude Code**, **omp** hoặc **Antigravity**) rồi chọn trong **Cài đặt → Trợ lý**."
        }
        Lang::En => {
            "This request is outside the built-in quick commands (layer 1), and no layer-2 CLI agent is installed.\n\nInstall at least one supported CLI agent (**Claude Code**, **omp**, or **Antigravity**) and select it in **Settings → Assistant**."
        }
    }
}

pub fn missing_agent_tts(lang: Lang) -> &'static str {
    match lang {
        Lang::Vi => {
            "Câu này nằm ngoài từ điển lệnh nhanh. Hãy cài ít nhất một trợ lý CLI như Claude Code, omp hoặc Antigravity."
        }
        Lang::En => {
            "This is outside the quick command dictionary. Please install a supported CLI agent such as Claude Code, omp, or Antigravity."
        }
    }
}

pub fn sending_to(lang: Lang, label: &str) -> String {
    match lang {
        Lang::Vi => format!("Gửi {label}…"),
        Lang::En => format!("Sending to {label}…"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_explicit_languages() {
        assert_eq!(resolve_lang("vi"), Lang::Vi);
        assert_eq!(resolve_lang("en"), Lang::En);
        assert_eq!(resolve_lang("VI"), Lang::Vi);
        assert_eq!(resolve_lang("EN"), Lang::En);
        assert_eq!(resolve_lang("unknown"), Lang::Vi);
    }

    #[test]
    fn messages_match_language() {
        assert!(missing_agent_body(Lang::Vi).contains("Trợ lý"));
        assert!(missing_agent_body(Lang::En).contains("Assistant"));
        assert_eq!(no_match(Lang::En), "Unknown command");
        assert_eq!(sending_to(Lang::En, "omp"), "Sending to omp…");
    }
}
