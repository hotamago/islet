//! Đọc file `bpe.model` (SentencePiece) và tách từ theo thuật toán unigram.
//!
//! sherpa-onnx không tự tách từ khoá cho KWS, nên Islet tách ở đây: người dùng ghi từ khoá bằng chữ thường
//! ("HEY X BOT") thay vì chuỗi token. Chỉ hỗ trợ đúng phần các model của sherpa-onnx dùng: model unigram,
//! chuẩn hoá NFKC, thêm "▁" ở đầu. Kết quả khớp `sentencepiece` gốc (có test đối chiếu).

use std::collections::HashMap;
use std::path::Path;

use unicode_normalization::UnicodeNormalization;

use crate::AudioError;

const SPACE: char = '\u{2581}'; // ▁
const UNK_PENALTY: f32 = 10.0;

/// Loại piece trong SentencePiece (`SentencePiece.Type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PieceType {
    Normal,
    Unknown,
    Control,
    UserDefined,
    Unused,
    Byte,
}

impl PieceType {
    fn from_raw(v: u64) -> Self {
        match v {
            2 => Self::Unknown,
            3 => Self::Control,
            4 => Self::UserDefined,
            5 => Self::Unused,
            6 => Self::Byte,
            _ => Self::Normal,
        }
    }
}

/// Model SentencePiece unigram đã nạp.
#[derive(Debug)]
pub struct SpmModel {
    pieces: HashMap<String, f32>,
    unk: String,
    min_score: f32,
    max_piece_chars: usize,
    add_dummy_prefix: bool,
}

impl SpmModel {
    /// Nạp `bpe.model`. Báo lỗi nếu không phải model unigram.
    pub fn load(path: &Path) -> Result<Self, AudioError> {
        let bytes = std::fs::read(path).map_err(|e| AudioError::io(path, e))?;
        Self::parse(&bytes).map_err(|msg| AudioError::Model(format!("{}: {msg}", path.display())))
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut pieces = HashMap::new();
        let mut unk = String::from("<unk>");
        let mut model_type = 1u64; // UNIGRAM là mặc định của proto
        let mut add_dummy_prefix = true;
        let mut r = Reader::new(bytes);
        while let Some((field, value)) = r.next_field()? {
            match (field, value) {
                (1, Value::Bytes(b)) => {
                    let (piece, score, kind) = parse_piece(b)?;
                    match kind {
                        PieceType::Normal | PieceType::UserDefined => {
                            pieces.insert(piece, score);
                        }
                        PieceType::Unknown => unk = piece,
                        _ => {}
                    }
                }
                (2, Value::Bytes(b)) => {
                    let mut t = Reader::new(b);
                    while let Some((f, v)) = t.next_field()? {
                        if let (3, Value::Varint(x)) = (f, v) {
                            model_type = x;
                        }
                    }
                }
                (3, Value::Bytes(b)) => {
                    let mut n = Reader::new(b);
                    while let Some((f, v)) = n.next_field()? {
                        if let (3, Value::Varint(x)) = (f, v) {
                            add_dummy_prefix = x != 0;
                        }
                    }
                }
                _ => {}
            }
        }
        if model_type != 1 {
            return Err(format!("chỉ hỗ trợ model unigram, model này loại {model_type}"));
        }
        if pieces.is_empty() {
            return Err("model không có piece nào".into());
        }
        let min_score = pieces.values().copied().fold(f32::INFINITY, f32::min);
        let max_piece_chars = pieces.keys().map(|p| p.chars().count()).max().unwrap_or(1);
        Ok(Self { pieces, unk, min_score, max_piece_chars, add_dummy_prefix })
    }

    /// Tách `text` thành các piece, giống `SentencePieceProcessor::Encode` với model unigram.
    pub fn encode(&self, text: &str) -> Vec<String> {
        let norm = self.normalize(text);
        let chars: Vec<char> = norm.chars().collect();
        if chars.is_empty() {
            return Vec::new();
        }
        // Viterbi trên ranh giới ký tự: best[i] là điểm tốt nhất cho chars[..i].
        let n = chars.len();
        let mut best = vec![f32::NEG_INFINITY; n + 1];
        let mut back: Vec<(usize, bool)> = vec![(0, false); n + 1];
        best[0] = 0.0;
        let unk_score = self.min_score - UNK_PENALTY;
        for end in 1..=n {
            let lo = end.saturating_sub(self.max_piece_chars);
            for start in lo..end {
                if best[start] == f32::NEG_INFINITY {
                    continue;
                }
                let piece: String = chars[start..end].iter().collect();
                if let Some(&s) = self.pieces.get(&piece) {
                    let cand = best[start] + s;
                    if cand > best[end] {
                        best[end] = cand;
                        back[end] = (start, false);
                    }
                }
            }
            // Ký tự không piece nào phủ: đi qua bằng <unk>.
            if best[end] == f32::NEG_INFINITY && best[end - 1] > f32::NEG_INFINITY {
                best[end] = best[end - 1] + unk_score;
                back[end] = (end - 1, true);
            }
        }
        let mut out = Vec::new();
        let mut end = n;
        while end > 0 {
            let (start, is_unk) = back[end];
            if is_unk {
                // Gộp các ký tự unk liền nhau như sentencepiece.
                if out.last().is_some_and(|l: &String| l == &self.unk) {
                    end = start;
                    continue;
                }
                out.push(self.unk.clone());
            } else {
                out.push(chars[start..end].iter().collect());
            }
            end = start;
        }
        out.reverse();
        out
    }

    fn normalize(&self, text: &str) -> String {
        let nfkc: String = text.nfkc().collect();
        let words: Vec<&str> = nfkc.split_whitespace().collect();
        let mut s = String::new();
        for (i, w) in words.iter().enumerate() {
            if i > 0 || self.add_dummy_prefix {
                s.push(SPACE);
            }
            s.push_str(w);
        }
        s
    }
}

fn parse_piece(bytes: &[u8]) -> Result<(String, f32, PieceType), String> {
    let mut piece = String::new();
    let mut score = 0.0;
    let mut kind = PieceType::Normal;
    let mut r = Reader::new(bytes);
    while let Some((field, value)) = r.next_field()? {
        match (field, value) {
            (1, Value::Bytes(b)) => {
                piece = String::from_utf8(b.to_vec()).map_err(|_| "piece không phải UTF-8")?
            }
            (2, Value::Fixed32(v)) => score = f32::from_bits(v),
            (3, Value::Varint(v)) => kind = PieceType::from_raw(v),
            _ => {}
        }
    }
    Ok((piece, score, kind))
}

/// Bộ đọc wire format protobuf tối thiểu, đủ cho `ModelProto`.
struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

enum Value<'a> {
    Varint(u64),
    Fixed64,
    Bytes(&'a [u8]),
    Fixed32(u32),
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = *self.buf.get(self.pos).ok_or("protobuf cụt")?;
            self.pos += 1;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("varint quá dài".into())
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or("protobuf cụt")?;
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn next_field(&mut self) -> Result<Option<(u64, Value<'a>)>, String> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let key = self.varint()?;
        let value = match key & 7 {
            0 => Value::Varint(self.varint()?),
            1 => {
                self.take(8)?;
                Value::Fixed64
            }
            2 => {
                let len = usize::try_from(self.varint()?).map_err(|_| "độ dài quá lớn")?;
                Value::Bytes(self.take(len)?)
            }
            5 => {
                let b = self.take(4)?;
                Value::Fixed32(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            }
            w => return Err(format!("wire type {w} không hỗ trợ")),
        };
        Ok(Some((key >> 3, value)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(entries: &[(&str, f32)]) -> SpmModel {
        SpmModel {
            pieces: entries.iter().map(|(p, s)| ((*p).to_string(), *s)).collect(),
            unk: "<unk>".into(),
            min_score: entries.iter().map(|e| e.1).fold(f32::INFINITY, f32::min),
            max_piece_chars: entries.iter().map(|e| e.0.chars().count()).max().unwrap_or(1),
            add_dummy_prefix: true,
        }
    }

    #[test]
    fn viterbi_prefers_higher_total_score() {
        let m = model(&[("▁HE", -1.0), ("Y", -2.0), ("▁HEY", -5.0), ("▁", -3.0), ("H", -4.0), ("E", -4.0)]);
        assert_eq!(m.encode("HEY"), vec!["▁HE", "Y"]);
    }

    #[test]
    fn unknown_chars_collapse_into_one_unk() {
        let m = model(&[("▁A", -1.0), ("▁", -2.0)]);
        assert_eq!(m.encode("A ZZ"), vec!["▁A", "▁", "<unk>"]);
    }
}
