//! Đổi từ khoá đánh thức dạng chữ thành dòng token cho KWS của sherpa-onnx.
//!
//! Model âm vị (có `*.phone`, như `kws-zh-en-3M`) tra từ điển phát âm; model BPE (có `bpe.model`, như
//! `kws-gigaspeech-3.3M`) tách bằng SentencePiece. Một từ có nhiều cách phát âm thì sinh nhiều dòng cùng nhãn.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::AudioError;
use crate::config::{Keyword, WakeConfig};
use crate::models::{model_dir, require, token_set};
use crate::spm::SpmModel;

/// Giới hạn số tổ hợp phát âm cho một từ khoá.
const MAX_VARIANTS: usize = 8;

pub(crate) enum Tokenizer {
    Lexicon(HashMap<String, Vec<Vec<String>>>),
    Spm(SpmModel),
}

impl Tokenizer {
    /// Chọn cách tách theo file có trong thư mục model.
    pub(crate) fn for_model_dir(dir: &Path) -> Result<Self, AudioError> {
        let phone = std::fs::read_dir(dir)
            .map_err(|e| AudioError::io(dir, e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|x| x == "phone"));
        if let Some(p) = phone {
            let text = std::fs::read_to_string(&p).map_err(|e| AudioError::io(&p, e))?;
            let mut lex: HashMap<String, Vec<Vec<String>>> = HashMap::new();
            for line in text.lines() {
                let mut it = line.split_whitespace();
                if let Some(word) = it.next() {
                    let phones: Vec<String> = it.map(str::to_owned).collect();
                    if !phones.is_empty() {
                        lex.entry(word.to_owned()).or_default().push(phones);
                    }
                }
            }
            return Ok(Self::Lexicon(lex));
        }
        let bpe = dir.join("bpe.model");
        if bpe.is_file() {
            return Ok(Self::Spm(SpmModel::load(&bpe)?));
        }
        Err(AudioError::Model(format!("{}: không có *.phone hay bpe.model để tách từ khoá", dir.display())))
    }

    /// Các cách viết token của `phrase` (ít nhất một).
    pub(crate) fn tokenize(&self, phrase: &str) -> Result<Vec<Vec<String>>, AudioError> {
        let upper = phrase.to_uppercase();
        match self {
            Self::Spm(m) => Ok(vec![m.encode(&upper)]),
            Self::Lexicon(lex) => {
                let mut out: Vec<Vec<String>> = vec![Vec::new()];
                for word in upper.split_whitespace() {
                    let prons = lex.get(word).ok_or_else(|| AudioError::Keyword {
                        phrase: phrase.to_owned(),
                        reason: format!(
                            "từ \"{word}\" không có trong từ điển phát âm; tách thành từ quen hơn \
                             (\"NEKO\" thành \"NECK O\") hoặc ghi `tokens`"
                        ),
                    })?;
                    let mut next = Vec::new();
                    for prefix in &out {
                        for p in prons {
                            if next.len() >= MAX_VARIANTS {
                                break;
                            }
                            let mut v = prefix.clone();
                            v.extend(p.iter().cloned());
                            next.push(v);
                        }
                    }
                    out = next;
                }
                if out.iter().all(Vec::is_empty) {
                    return Err(AudioError::Keyword { phrase: phrase.to_owned(), reason: "rỗng".into() });
                }
                Ok(out)
            }
        }
    }
}

/// Nhãn của từ khoá trong kết quả KWS: chữ hoa, khoảng trắng thành `_`.
pub fn label(phrase: &str) -> String {
    phrase.split_whitespace().map(str::to_uppercase).collect::<Vec<_>>().join("_")
}

/// Các cách viết token của một từ khoá, cùng ngưỡng và boost riêng nếu có.
struct Variants {
    tokens: Vec<Vec<String>>,
    threshold: Option<f32>,
    boost: Option<f32>,
}

fn variants_of(tok: &Tokenizer, kw: &Keyword) -> Result<Variants, AudioError> {
    Ok(match kw {
        Keyword::Phrase(p) => Variants { tokens: tok.tokenize(p)?, threshold: None, boost: None },
        Keyword::Detailed { tokens: Some(t), threshold, boost, .. } => Variants {
            tokens: vec![t.split_whitespace().map(str::to_owned).collect()],
            threshold: *threshold,
            boost: *boost,
        },
        Keyword::Detailed { phrase, tokens: None, threshold, boost } => {
            Variants { tokens: tok.tokenize(phrase)?, threshold: *threshold, boost: *boost }
        }
    })
}

/// Lý do một chuỗi token không dùng được làm từ đánh thức: có token ngoài `tokens.txt`, hoặc `<unk>` (chữ mà
/// model không biết, ví dụ chữ có dấu; model BPE tách được nhưng không bao giờ nghe ra nó).
fn bad_token(tokens: &[String], known: &HashSet<String>) -> Option<String> {
    if tokens.iter().any(|t| t == "<unk>") {
        return Some("có chữ model không biết; chỉ dùng chữ A–Z không dấu".into());
    }
    let bad = tokens.iter().find(|t| !known.contains(*t))?;
    Some(format!("token \"{bad}\" không có trong tokens.txt của model"))
}

/// Ghép nội dung "keywords file" cho KWS: mỗi dòng `tokens :boost #threshold @NHÃN`.
pub(crate) fn keywords_buf(
    tok: &Tokenizer,
    tokens: &HashSet<String>,
    keywords: &[Keyword],
) -> Result<String, AudioError> {
    if keywords.is_empty() {
        return Err(AudioError::Config("chưa có từ đánh thức nào".into()));
    }
    let mut lines: Vec<String> = Vec::new();
    for kw in keywords {
        let phrase = kw.phrase();
        let Variants { tokens: variants, threshold, boost } = variants_of(tok, kw)?;
        for v in variants {
            if let Some(reason) = bad_token(&v, tokens) {
                return Err(AudioError::Keyword { phrase: phrase.to_owned(), reason });
            }
            let mut line = v.join(" ");
            if let Some(b) = boost {
                line.push_str(&format!(" :{b}"));
            }
            if let Some(t) = threshold {
                line.push_str(&format!(" #{t}"));
            }
            line.push_str(&format!(" @{}", label(phrase)));
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    Ok(lines.join("\n"))
}

/// Kết quả kiểm một cách viết từ đánh thức.
#[derive(Clone, Debug, PartialEq)]
pub struct KeywordCheck {
    pub phrase: String,
    /// `Ok` là chuỗi token cách nhau bởi dấu cách (nhiều cách phát âm nối bằng ` | `), `Err` là câu báo lỗi tiếng Việt.
    pub result: Result<String, String>,
}

/// Kiểm từng cách viết như [`keywords_buf`] nhưng báo hết mọi cách viết thay vì dừng ở lỗi đầu.
/// Lỗi chung (thiếu model, thiếu `tokens.txt`) mới trả `Err`.
pub fn check_keywords(
    wake: &WakeConfig,
    models_dir: &Path,
    keywords: &[Keyword],
) -> Result<Vec<KeywordCheck>, AudioError> {
    let dir = model_dir(models_dir, &wake.model)?;
    let tokens = require(&dir, "tokens.txt")?;
    let tok = Tokenizer::for_model_dir(&dir)?;
    let known = token_set(&tokens)?;
    Ok(keywords
        .iter()
        .map(|kw| {
            let phrase = kw.phrase().to_owned();
            let result = variants_of(&tok, kw)
                .and_then(|variants| {
                    let mut out = Vec::with_capacity(variants.tokens.len());
                    for v in variants.tokens {
                        if let Some(reason) = bad_token(&v, &known) {
                            return Err(AudioError::Keyword { phrase: phrase.clone(), reason });
                        }
                        out.push(v.join(" "));
                    }
                    Ok(out.join(" | "))
                })
                .map_err(|e| e.to_string());
            KeywordCheck { phrase, result }
        })
        .collect())
}

/// Dòng hotword cho ASR: tách từng cụm theo BPE của model ASR, viết hoa như token của model.
pub(crate) fn hotwords_buf(spm: &SpmModel, phrases: &[String], score: f32) -> String {
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    for p in phrases {
        let p = p.trim();
        if p.is_empty() || !seen.insert(p.to_uppercase()) {
            continue;
        }
        let toks = spm.encode(&p.to_uppercase());
        if toks.is_empty() {
            continue;
        }
        lines.push(format!("{} :{score}", toks.join(" ")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex() -> Tokenizer {
        let mut m = HashMap::new();
        m.insert("HEY".into(), vec![vec!["HH".into(), "EY1".into()]]);
        m.insert(
            "BOT".into(),
            vec![vec!["B".into(), "AO1".into(), "T".into()], vec!["B".into(), "AA1".into(), "T".into()]],
        );
        Tokenizer::Lexicon(m)
    }

    #[test]
    fn lexicon_expands_pronunciation_variants() {
        let v = lex().tokenize("hey bot").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].join(" "), "HH EY1 B AO1 T");
    }

    #[test]
    fn unknown_word_is_reported() {
        let e = lex().tokenize("hey neko").unwrap_err();
        assert!(e.to_string().contains("NEKO"), "{e}");
    }

    #[test]
    fn keyword_lines_carry_label_threshold_and_boost() {
        let tokens: HashSet<String> = ["HH", "EY1", "B", "AO1", "AA1", "T"].iter().map(|s| s.to_string()).collect();
        let kws =
            vec![Keyword::Detailed { phrase: "hey bot".into(), tokens: None, threshold: Some(0.2), boost: Some(1.5) }];
        let buf = keywords_buf(&lex(), &tokens, &kws).unwrap();
        assert_eq!(buf, "HH EY1 B AO1 T :1.5 #0.2 @HEY_BOT\nHH EY1 B AA1 T :1.5 #0.2 @HEY_BOT");
    }

    #[test]
    fn token_outside_model_is_rejected() {
        let tokens: HashSet<String> = ["HH"].iter().map(|s| s.to_string()).collect();
        let e = keywords_buf(&lex(), &tokens, &[Keyword::Phrase("hey".into())]).unwrap_err();
        assert!(e.to_string().contains("EY1"), "{e}");
    }
}
