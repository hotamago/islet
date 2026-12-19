//! `islet-nlu`: khớp câu lệnh tiếng Việt với thư viện câu mẫu (lớp 1 của Islet).
//!
//! Thư viện câu là các file YAML theo cú pháp mẫu câu của hassil (Home Assistant): `(a|b)`, `[a]`, `{slot}`,
//! `<luật>`. Nạp một lần, biên dịch thành NFA trên từ, rồi khớp từng câu bằng quy hoạch động. Khớp chịu được lỗi
//! nhận dạng nhẹ (sai dấu, lệch một ký tự) bằng cách trừ điểm. Xem `docs/intents.md`.
//!
//! ```
//! use islet_nlu::Nlu;
//!
//! let yaml = r#"
//! intents:
//!   Greet:
//!     data:
//!       - sentences: ["[xin] chào {name}"]
//! lists:
//!   name:
//!     values: ["xbot", { in: "(bạn|cậu)", out: "you" }]
//! "#;
//! let nlu = Nlu::from_yaml_sources(&[("vd", yaml)]).unwrap();
//! let m = nlu.recognize("Xin chào bạn!").unwrap();
//! assert_eq!(m.intent, "Greet");
//! assert_eq!(m.slots["name"].value, "you");
//! assert_eq!(m.score, 1.0);
//! ```

mod actions;
mod compile;
mod data;
mod matcher;
mod number;
mod template;
mod text;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use actions::{
    ActionCatalog, ActionError, ActionKind, ActionSpec, ArgValue, RenderedAction, RenderedKind,
};
pub use compile::ListValue;
pub use data::Scalar;
pub use text::normalize;

use compile::Compiled;
use data::Library;

/// Lỗi khi nạp hoặc biên dịch thư viện câu.
#[derive(Debug, thiserror::Error)]
pub enum Error {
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
    #[error("mẫu câu sai (intent {intent}): \"{template}\": {message}")]
    Template {
        intent: String,
        template: String,
        message: String,
    },
    #[error("intent {intent} dùng list `{{{list}}}` chưa khai báo")]
    UnknownList { intent: String, list: String },
    #[error("intent {intent} dùng luật `<{rule}>` chưa khai báo")]
    UnknownRule { intent: String, rule: String },
    #[error("luật `<{rule}>` gọi vòng lại chính nó")]
    RuleCycle { rule: String },
    #[error("list `{list}`: {message}")]
    List { list: String, message: String },
}

/// Một slot đã khớp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotValue {
    /// Giá trị (`out` của list, số đã đọc, hoặc giá trị cố định của khối `data`).
    pub value: String,
    /// Chữ người dùng nói cho slot này (đã chuẩn hoá). Rỗng với slot cố định.
    pub text: String,
}

/// Kết quả khớp một câu.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub intent: String,
    /// 1.0 là khớp đúng từng từ. Mỗi lỗi nhận dạng nhẹ trừ một phần, chia theo số từ của câu.
    pub score: f32,
    pub slots: BTreeMap<String, SlotValue>,
    /// Mẫu câu đã khớp, để gỡ lỗi.
    pub template: String,
}

/// Bộ khớp câu: thư viện đã nạp và bản biên dịch của nó.
#[derive(Debug)]
pub struct Nlu {
    library: Library,
    runtime: BTreeMap<String, Vec<ListValue>>,
    compiled: Compiled,
}

impl Nlu {
    /// Nạp mọi file YAML trong các thư mục, theo thứ tự: thư mục sau ghi đè list và luật của thư mục trước, intent
    /// cùng tên thì cộng thêm câu.
    pub fn from_dirs<P: AsRef<Path>>(dirs: &[P]) -> Result<Self, Error> {
        let mut library = Library::default();
        for dir in dirs {
            library.merge_dir(dir.as_ref())?;
        }
        Self::build(library)
    }

    /// Nạp từ chuỗi YAML: mỗi phần tử là (tên nguồn để báo lỗi, nội dung).
    pub fn from_yaml_sources(sources: &[(&str, &str)]) -> Result<Self, Error> {
        let mut library = Library::default();
        for (name, yaml) in sources {
            library.merge_yaml(name, yaml)?;
        }
        Self::build(library)
    }

    fn build(library: Library) -> Result<Self, Error> {
        let runtime = BTreeMap::new();
        let compiled = compile::compile(&library, &runtime)?;
        Ok(Nlu {
            library,
            runtime,
            compiled,
        })
    }

    /// Thay các giá trị nạp lúc chạy của list `list` (ví dụ tên app lấy từ extension) rồi biên dịch lại.
    /// Giá trị khai báo trong YAML vẫn giữ. List chưa có trong YAML cũng nhận được, nhưng chỉ có ích nếu mẫu câu
    /// có dùng `{list}`.
    pub fn set_list_values(&mut self, list: &str, values: Vec<ListValue>) -> Result<(), Error> {
        let old = self.runtime.insert(list.to_owned(), values);
        match compile::compile(&self.library, &self.runtime) {
            Ok(c) => {
                self.compiled = c;
                Ok(())
            }
            Err(e) => {
                match old {
                    Some(v) => self.runtime.insert(list.to_owned(), v),
                    None => self.runtime.remove(list),
                };
                Err(e)
            }
        }
    }

    /// Intent khớp tốt nhất, bất kể điểm. Người gọi tự so với ngưỡng (`min_score`).
    pub fn recognize(&self, text: &str) -> Option<Match> {
        self.rank(text, None, 1).into_iter().next()
    }

    /// Như `recognize` nhưng chỉ xét các intent trong `intents` (chế độ chen ngang, chờ xác nhận).
    /// Tên intent không có trong thư viện bị bỏ qua.
    pub fn recognize_among(&self, text: &str, intents: &[&str]) -> Option<Match> {
        self.rank(text, Some(intents), 1).into_iter().next()
    }

    /// Tối đa `limit` intent khớp, mỗi intent một kết quả tốt nhất, xếp từ tốt tới kém.
    pub fn rank(&self, text: &str, intents: Option<&[&str]>, limit: usize) -> Vec<Match> {
        let allowed: Option<Vec<bool>> = intents.map(|names| {
            self.compiled
                .intents
                .iter()
                .map(|i| names.contains(&i.as_str()))
                .collect()
        });
        let cands = matcher::run(&self.compiled, text, allowed.as_deref());
        matcher::rank(&self.compiled, cands, limit)
    }

    /// Tên các intent theo thứ tự khai báo.
    pub fn intents(&self) -> impl Iterator<Item = &str> {
        self.compiled.intents.iter().map(String::as_str)
    }

    /// Có intent tên này không.
    pub fn has_intent(&self, name: &str) -> bool {
        self.compiled.intents.iter().any(|i| i == name)
    }

    /// Các cụm từ cố định trong mẫu câu và giá trị list, để ASR dùng làm hotwords. Đã sắp xếp, không trùng.
    pub fn hotwords(&self) -> &[String] {
        &self.compiled.hotwords
    }

    /// Mọi từ (âm tiết) xuất hiện trong thư viện, dạng chuẩn hoá.
    pub fn vocabulary(&self) -> Vec<String> {
        let mut v: Vec<String> = self.compiled.words.iter().map(|w| w.full.clone()).collect();
        v.sort();
        v
    }

    /// Ngôn ngữ khai báo trong file đầu tiên có trường `language`.
    pub fn language(&self) -> Option<&str> {
        self.library.language.as_deref()
    }

    /// Số mẫu câu (sau khi gộp file, chưa mở rộng tổ hợp).
    pub fn template_count(&self) -> usize {
        self.compiled.templates.len()
    }

    /// Số trạng thái NFA, để theo dõi cỡ thư viện.
    pub fn state_count(&self) -> usize {
        self.compiled.states.len()
    }
}
