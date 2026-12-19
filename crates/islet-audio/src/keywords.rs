//! Đổi từ khoá đánh thức dạng chữ thành dòng token cho KWS của sherpa-onnx.
//!
//! Model âm vị (có `*.phone`, như `kws-zh-en-3M`) tra từ điển phát âm; model BPE (có `bpe.model`, như
//! `kws-gigaspeech-3.3M`) tách bằng SentencePiece. Một từ có nhiều cách phát âm thì sinh nhiều dòng cùng nhãn.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::config::Keyword;
use crate::spm::SpmModel;
use crate::AudioError;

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
        Err(AudioError::Model(format!(
            "{}: không có *.phone hay bpe.model để tách từ khoá",
            dir.display()
        )))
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
                             (\"XBOT\" thành \"X BOT\") hoặc ghi `tokens`"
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
                    return Err(AudioError::Keyword {
                        phrase: phrase.to_owned(),
                        reason: "rỗng".into(),
                    });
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
        let (variants, threshold, boost) = match kw {
            Keyword::Phrase(p) => (tok.tokenize(p)?, None, None),
            Keyword::Detailed { tokens: Some(t), threshold, boost, .. } => {
                (vec![t.split_whitespace().map(str::to_owned).collect()], *threshold, *boost)
            }
            Keyword::Detailed { phrase, tokens: None, threshold, boost } => {
                (tok.tokenize(phrase)?, *threshold, *boost)
            }
        };
        for v in variants {
            if let Some(bad) = v.iter().find(|t| !tokens.contains(*t)) {
                return Err(AudioError::Keyword {
                    phrase: phrase.to_owned(),
                    reason: format!("token \"{bad}\" không có trong tokens.txt của model"),
                });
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
        let e = lex().tokenize("hey xbot").unwrap_err();
        assert!(e.to_string().contains("XBOT"), "{e}");
    }

    #[test]
    fn keyword_lines_carry_label_threshold_and_boost() {
        let tokens: HashSet<String> =
            ["HH", "EY1", "B", "AO1", "AA1", "T"].iter().map(|s| s.to_string()).collect();
        let kws = vec![Keyword::Detailed {
            phrase: "hey bot".into(),
            tokens: None,
            threshold: Some(0.2),
            boost: Some(1.5),
        }];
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
