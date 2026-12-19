//! Định dạng YAML của thư viện câu mẫu và cách gộp nhiều file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::Error;

/// Một file YAML trong `data/intents/<ngôn ngữ>/`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IntentsFile {
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub intents: BTreeMap<String, IntentDef>,
    #[serde(default)]
    pub lists: BTreeMap<String, ListDef>,
    #[serde(default)]
    pub expansion_rules: BTreeMap<String, String>,
    #[serde(default)]
    pub skip_words: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IntentDef {
    pub data: Vec<IntentData>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IntentData {
    pub sentences: Vec<String>,
    /// Slot cố định gán cho mọi câu trong khối này.
    #[serde(default)]
    pub slots: BTreeMap<String, Scalar>,
    /// Luật mở rộng chỉ dùng trong khối này, che luật chung cùng tên.
    #[serde(default)]
    pub expansion_rules: BTreeMap<String, String>,
}

/// Danh sách giá trị cho slot `{tên}`. Có thể kết hợp `values`, `range` và `wildcard`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListDef {
    #[serde(default)]
    pub values: Vec<ValueDef>,
    #[serde(default)]
    pub range: Option<RangeDef>,
    #[serde(default)]
    pub wildcard: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ValueDef {
    /// Chữ nói ra cũng là giá trị.
    Plain(String),
    /// `in` là mẫu câu (được dùng `(a|b)`, `[a]`), `out` là giá trị trả về.
    Mapped {
        #[serde(rename = "in")]
        input: String,
        out: Scalar,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RangeDef {
    pub from: i64,
    pub to: i64,
    #[serde(default = "one")]
    pub step: i64,
}

fn one() -> i64 {
    1
}

/// Giá trị vô hướng trong YAML (chuỗi, số, bool), giữ dạng chữ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scalar(pub String);

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde_yaml_ng::Value;
        match Value::deserialize(d)? {
            Value::String(s) => Ok(Scalar(s)),
            Value::Number(n) => Ok(Scalar(n.to_string())),
            Value::Bool(b) => Ok(Scalar(b.to_string())),
            other => Err(serde::de::Error::custom(format!(
                "cần chuỗi, số hoặc bool, gặp {other:?}"
            ))),
        }
    }
}

/// Toàn bộ thư viện sau khi gộp các file.
#[derive(Debug, Default, Clone)]
pub(crate) struct Library {
    pub language: Option<String>,
    /// Giữ thứ tự xuất hiện: intent khai báo trước thắng khi hoà điểm hoàn toàn.
    pub intents: Vec<(String, IntentDef)>,
    pub lists: BTreeMap<String, ListDef>,
    pub expansion_rules: BTreeMap<String, String>,
    pub skip_words: Vec<String>,
}

impl Library {
    /// Gộp một file vào thư viện. Intent cùng tên thì nối thêm khối `data`; list và luật cùng tên thì file sau thay
    /// file trước (để thư mục của người dùng ghi đè được); `skip_words` cộng dồn.
    pub fn merge(&mut self, file: IntentsFile) {
        if self.language.is_none() {
            self.language = file.language;
        }
        for (name, def) in file.intents {
            if let Some((_, existing)) = self.intents.iter_mut().find(|(n, _)| *n == name) {
                existing.data.extend(def.data);
            } else {
                self.intents.push((name, def));
            }
        }
        self.lists.extend(file.lists);
        self.expansion_rules.extend(file.expansion_rules);
        for w in file.skip_words {
            if !self.skip_words.contains(&w) {
                self.skip_words.push(w);
            }
        }
    }

    pub fn merge_yaml(&mut self, source: &str, yaml: &str) -> Result<(), Error> {
        let file: IntentsFile = serde_yaml_ng::from_str(yaml).map_err(|e| Error::Yaml {
            source_name: source.to_owned(),
            message: e.to_string(),
        })?;
        self.merge(file);
        Ok(())
    }

    /// Nạp mọi file `*.yaml`/`*.yml` trong thư mục, theo thứ tự tên file.
    pub fn merge_dir(&mut self, dir: &Path) -> Result<(), Error> {
        for path in yaml_files(dir)? {
            let text = std::fs::read_to_string(&path).map_err(|e| Error::Io {
                path: path.clone(),
                source: e,
            })?;
            self.merge_yaml(&path.display().to_string(), &text)?;
        }
        Ok(())
    }
}

/// Liệt kê file YAML trong thư mục, sắp theo tên.
pub(crate) fn yaml_files(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = std::fs::read_dir(dir).map_err(|e| Error::Io {
        path: dir.to_owned(),
        source: e,
    })?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| Error::Io {
                path: dir.to_owned(),
                source: e,
            })?
            .path();
        let is_yaml = matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("yaml" | "yml")
        );
        if is_yaml && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}
