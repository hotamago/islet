//! Danh mục hành động (`data/actions.yaml`): intent nào làm gì, và điền slot vào lệnh.
//!
//! Phần này chỉ đọc, kiểm và điền; daemon `islet` là bên thực thi.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{Match, Nlu};

/// Các builtin daemon phải cài. Thêm builtin mới thì thêm tên vào đây và cài trong daemon.
pub const BUILTINS: &[&str] = &[
    "cancel", "allow", "deny", "help", "time", "date", "media", "repeat",
];

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("không đọc được {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("YAML sai trong {source_name}: {message}")]
    Yaml {
        source_name: String,
        message: String,
    },
    #[error("hành động của {intent} sai: {message}")]
    Invalid { intent: String, message: String },
    #[error("intent {intent} chưa có hành động")]
    NoAction { intent: String },
    #[error(
        "hành động của {intent} cần slot `{slot}` mà câu không có và không có giá trị mặc định"
    )]
    MissingSlot { intent: String, slot: String },
}

/// Giá trị tham số: giữ kiểu để daemon chuyển sang kiểu D-Bus đúng (`b`, `x`, `s`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    Bool(bool),
    Int(i64),
    Str(String),
}

/// Một mục trong `actions.yaml`. Đúng một trong `shell`, `exec`, `builtin`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionSpec {
    /// Hành động trong extension (`Run(action, args)`).
    #[serde(default)]
    pub shell: Option<String>,
    /// argv chạy thẳng, không qua shell.
    #[serde(default)]
    pub exec: Option<Vec<String>>,
    /// Hành động daemon tự làm, tên thuộc [`BUILTINS`].
    #[serde(default)]
    pub builtin: Option<String>,
    /// Tham số cho `shell` và `builtin`. Chuỗi được điền slot.
    #[serde(default)]
    pub args: BTreeMap<String, ArgValue>,
    /// Giá trị dùng khi câu không có slot đó (slot tuỳ chọn như "[{step} phần trăm]").
    #[serde(default)]
    pub defaults: BTreeMap<String, String>,
    /// Hỏi lại câu này trước khi làm.
    #[serde(default)]
    pub confirm: Option<String>,
    /// Chữ hiện trên hòn đảo khi xong.
    #[serde(default)]
    pub reply: Option<String>,
    /// Mô tả ngắn cho danh sách lệnh (builtin `help`).
    #[serde(default)]
    pub title: Option<String>,
}

/// Loại hành động, mượn từ [`ActionSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind<'a> {
    Shell(&'a str),
    Exec(&'a [String]),
    Builtin(&'a str),
}

impl ActionSpec {
    pub fn kind(&self) -> ActionKind<'_> {
        match (&self.shell, &self.exec, &self.builtin) {
            (Some(s), _, _) => ActionKind::Shell(s),
            (_, Some(e), _) => ActionKind::Exec(e),
            (_, _, Some(b)) => ActionKind::Builtin(b),
            // `validate` bảo đảm luôn có đúng một loại.
            _ => ActionKind::Builtin("cancel"),
        }
    }

    fn validate(&self, intent: &str) -> Result<(), ActionError> {
        let invalid = |message: String| ActionError::Invalid {
            intent: intent.to_owned(),
            message,
        };
        let count = [
            self.shell.is_some(),
            self.exec.is_some(),
            self.builtin.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count();
        if count != 1 {
            return Err(invalid("cần đúng một trong shell, exec, builtin".into()));
        }
        if let Some(argv) = &self.exec {
            if argv.is_empty() || argv[0].trim().is_empty() {
                return Err(invalid("exec rỗng".into()));
            }
            if !self.args.is_empty() {
                return Err(invalid(
                    "exec không dùng args; điền slot thẳng vào argv".into(),
                ));
            }
            for a in argv {
                placeholders(a).map_err(invalid)?;
            }
        }
        if let Some(b) = &self.builtin
            && !BUILTINS.contains(&b.as_str())
        {
            return Err(invalid(format!(
                "builtin `{b}` không có; có: {}",
                BUILTINS.join(", ")
            )));
        }
        for v in self.args.values() {
            if let ArgValue::Str(s) = v {
                placeholders(s).map_err(invalid)?;
            }
        }
        for s in [&self.confirm, &self.reply].into_iter().flatten() {
            placeholders(s).map_err(invalid)?;
        }
        Ok(())
    }

    /// Tên slot mà hành động cần (không tính các slot đã có giá trị mặc định).
    pub fn required_slots(&self) -> Vec<String> {
        let mut texts: Vec<&str> = Vec::new();
        if let Some(argv) = &self.exec {
            texts.extend(argv.iter().map(String::as_str));
        }
        for v in self.args.values() {
            if let ArgValue::Str(s) = v {
                texts.push(s);
            }
        }
        texts.extend(self.confirm.as_deref());
        texts.extend(self.reply.as_deref());
        let mut out: Vec<String> = Vec::new();
        for t in texts {
            for p in placeholders(t).unwrap_or_default() {
                let slot = p.strip_suffix(".text").unwrap_or(&p).to_owned();
                if !self.defaults.contains_key(&slot) && !out.contains(&slot) {
                    out.push(slot);
                }
            }
        }
        out
    }
}

/// Hành động đã điền slot, sẵn sàng cho daemon thực thi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedAction {
    pub intent: String,
    pub kind: RenderedKind,
    pub confirm: Option<String>,
    pub reply: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedKind {
    Shell {
        action: String,
        args: BTreeMap<String, ArgValue>,
    },
    /// `~/` ở đầu một phần tử đã được đổi thành thư mục home.
    Exec { argv: Vec<String> },
    Builtin {
        name: String,
        args: BTreeMap<String, ArgValue>,
    },
}

/// Toàn bộ `actions.yaml`, khoá là tên intent.
#[derive(Debug, Clone, Default)]
pub struct ActionCatalog {
    actions: BTreeMap<String, ActionSpec>,
}

impl ActionCatalog {
    pub fn from_yaml(source_name: &str, yaml: &str) -> Result<Self, ActionError> {
        let actions: BTreeMap<String, ActionSpec> =
            serde_yaml_ng::from_str(yaml).map_err(|e| ActionError::Yaml {
                source_name: source_name.to_owned(),
                message: e.to_string(),
            })?;
        for (intent, spec) in &actions {
            spec.validate(intent)?;
        }
        Ok(ActionCatalog { actions })
    }

    pub fn from_file(path: &Path) -> Result<Self, ActionError> {
        let text = std::fs::read_to_string(path).map_err(|e| ActionError::Io {
            path: path.to_owned(),
            source: e,
        })?;
        Self::from_yaml(&path.display().to_string(), &text)
    }

    /// Ghi đè bằng danh mục khác (của người dùng): intent trùng tên thì lấy bản mới.
    pub fn merge(&mut self, other: ActionCatalog) {
        self.actions.extend(other.actions);
    }

    pub fn get(&self, intent: &str) -> Option<&ActionSpec> {
        self.actions.get(intent)
    }

    pub fn intents(&self) -> impl Iterator<Item = &str> {
        self.actions.keys().map(String::as_str)
    }

    /// Điền slot của `m` vào hành động của intent đó.
    pub fn render(&self, m: &Match) -> Result<RenderedAction, ActionError> {
        let spec = self
            .actions
            .get(&m.intent)
            .ok_or_else(|| ActionError::NoAction {
                intent: m.intent.clone(),
            })?;
        let fill = |s: &str| fill(s, m, &spec.defaults);
        let fill_args =
            |args: &BTreeMap<String, ArgValue>| -> Result<BTreeMap<String, ArgValue>, ActionError> {
                args.iter()
                    .map(|(k, v)| {
                        let v = match v {
                            ArgValue::Str(s) => ArgValue::Str(fill(s)?),
                            other => other.clone(),
                        };
                        Ok((k.clone(), v))
                    })
                    .collect()
            };
        let kind = match spec.kind() {
            ActionKind::Shell(action) => RenderedKind::Shell {
                action: action.to_owned(),
                args: fill_args(&spec.args)?,
            },
            ActionKind::Builtin(name) => RenderedKind::Builtin {
                name: name.to_owned(),
                args: fill_args(&spec.args)?,
            },
            ActionKind::Exec(argv) => {
                let argv = argv
                    .iter()
                    .map(|a| fill(a).map(|s| expand_home(&s)))
                    .collect::<Result<Vec<_>, _>>()?;
                RenderedKind::Exec { argv }
            }
        };
        Ok(RenderedAction {
            intent: m.intent.clone(),
            kind,
            confirm: spec.confirm.as_deref().map(fill).transpose()?,
            reply: spec.reply.as_deref().map(fill).transpose()?,
            title: spec.title.clone(),
        })
    }

    /// Đối chiếu với thư viện câu: intent không có hành động, hành động không có intent, hành động cần slot mà không
    /// mẫu câu nào của intent đó cung cấp được thì không kiểm ở đây (cần chạy thử từng câu). Rỗng là khớp.
    pub fn check_against(&self, nlu: &Nlu) -> Vec<String> {
        let mut problems = Vec::new();
        for intent in nlu.intents() {
            if !self.actions.contains_key(intent) {
                problems.push(format!("intent {intent} chưa có hành động"));
            }
        }
        for intent in self.actions.keys() {
            if !nlu.has_intent(intent) {
                problems.push(format!(
                    "hành động {intent} không có intent nào trong thư viện câu"
                ));
            }
        }
        problems
    }
}

/// Các chỗ `{…}` trong chuỗi. `{{` và `}}` là dấu ngoặc thật.
fn placeholders(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
            }
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => name.push(c),
                        None => return Err(format!("thiếu `}}` trong \"{s}\"")),
                    }
                }
                if name.trim().is_empty() {
                    return Err(format!("`{{}}` rỗng trong \"{s}\""));
                }
                out.push(name.trim().to_owned());
            }
            '}' => return Err(format!("`}}` lẻ trong \"{s}\"")),
            _ => {}
        }
    }
    Ok(out)
}

/// Điền `{slot}` (giá trị) và `{slot.text}` (chữ đã nói).
fn fill(s: &str, m: &Match, defaults: &BTreeMap<String, String>) -> Result<String, ActionError> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let name: String = chars.by_ref().take_while(|&c| c != '}').collect();
                let name = name.trim();
                let (slot, want_text) = match name.strip_suffix(".text") {
                    Some(base) => (base, true),
                    None => (name, false),
                };
                let value = match m.slots.get(slot) {
                    Some(v) if want_text && !v.text.is_empty() => v.text.clone(),
                    Some(v) => v.value.clone(),
                    None => {
                        defaults
                            .get(slot)
                            .cloned()
                            .ok_or_else(|| ActionError::MissingSlot {
                                intent: m.intent.clone(),
                                slot: slot.to_owned(),
                            })?
                    }
                };
                out.push_str(&value);
            }
            c => out.push(c),
        }
    }
    Ok(out)
}

fn expand_home(s: &str) -> String {
    match (s.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => {
            format!("{}/{rest}", home.to_string_lossy().trim_end_matches('/'))
        }
        _ => s.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SlotValue;

    fn m(intent: &str, slots: &[(&str, &str, &str)]) -> Match {
        Match {
            intent: intent.into(),
            score: 1.0,
            template: String::new(),
            slots: slots
                .iter()
                .map(|(k, v, t)| {
                    (
                        k.to_string(),
                        SlotValue {
                            value: v.to_string(),
                            text: t.to_string(),
                        },
                    )
                })
                .collect(),
        }
    }

    const YAML: &str = r#"
VolumeUp:
  exec: [wpctl, set-volume, -l, "1.0", "@DEFAULT_AUDIO_SINK@", "{step}%+"]
  defaults: { step: "10" }
  reply: "Tăng {step}%"
Screenshot:
  shell: screenshot
  args: { mode: "{mode}", interactive: false }
OpenFolder:
  exec: [xdg-open, "{folder}"]
  reply: "Mở {folder.text}"
Cancel:
  builtin: cancel
"#;

    #[test]
    fn render_kinds() {
        let cat = ActionCatalog::from_yaml("t", YAML).unwrap();
        let r = cat
            .render(&m("VolumeUp", &[("step", "20", "hai mươi")]))
            .unwrap();
        assert_eq!(
            r.kind,
            RenderedKind::Exec {
                argv: [
                    "wpctl",
                    "set-volume",
                    "-l",
                    "1.0",
                    "@DEFAULT_AUDIO_SINK@",
                    "20%+"
                ]
                .map(String::from)
                .to_vec()
            }
        );
        assert_eq!(r.reply.as_deref(), Some("Tăng 20%"));
        let r = cat.render(&m("VolumeUp", &[])).unwrap();
        assert_eq!(r.reply.as_deref(), Some("Tăng 10%"));

        let r = cat
            .render(&m("Screenshot", &[("mode", "window", "")]))
            .unwrap();
        let RenderedKind::Shell { action, args } = r.kind else {
            panic!()
        };
        assert_eq!(action, "screenshot");
        assert_eq!(args["mode"], ArgValue::Str("window".into()));
        assert_eq!(args["interactive"], ArgValue::Bool(false));
    }

    #[test]
    fn render_text_and_home() {
        let cat = ActionCatalog::from_yaml("t", YAML).unwrap();
        let r = cat
            .render(&m("OpenFolder", &[("folder", "~/Downloads", "tải về")]))
            .unwrap();
        let RenderedKind::Exec { argv } = r.kind else {
            panic!()
        };
        assert!(!argv[1].starts_with('~') && argv[1].ends_with("/Downloads"));
        assert_eq!(r.reply.as_deref(), Some("Mở tải về"));
    }

    #[test]
    fn missing_slot_is_an_error() {
        let cat = ActionCatalog::from_yaml("t", YAML).unwrap();
        assert!(matches!(
            cat.render(&m("Screenshot", &[])),
            Err(ActionError::MissingSlot { .. })
        ));
        assert!(matches!(
            cat.render(&m("Nope", &[])),
            Err(ActionError::NoAction { .. })
        ));
    }

    #[test]
    fn invalid_specs() {
        assert!(ActionCatalog::from_yaml("t", "A: { exec: [] }").is_err());
        assert!(ActionCatalog::from_yaml("t", "A: { builtin: fly }").is_err());
        assert!(ActionCatalog::from_yaml("t", "A: { shell: x, builtin: cancel }").is_err());
        assert!(ActionCatalog::from_yaml("t", "A: { shell: x, args: { a: \"{b\" } }").is_err());
        assert!(ActionCatalog::from_yaml("t", "A: { shell: x, colour: red }").is_err());
    }

    #[test]
    fn required_slots() {
        let cat = ActionCatalog::from_yaml("t", YAML).unwrap();
        assert!(cat.get("VolumeUp").unwrap().required_slots().is_empty());
        assert_eq!(
            cat.get("OpenFolder").unwrap().required_slots(),
            vec!["folder"]
        );
    }
}
