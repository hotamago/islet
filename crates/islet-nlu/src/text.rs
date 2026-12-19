//! Chuẩn hoá chữ tiếng Việt và so khớp mờ từng từ (âm tiết).

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Dấu thanh tiếng Việt ở dạng tổ hợp (NFD): huyền, sắc, ngã, hỏi, nặng.
const TONE_MARKS: [char; 5] = ['\u{0300}', '\u{0301}', '\u{0303}', '\u{0309}', '\u{0323}'];

/// Phạt khi chỉ khác dấu thanh ("bat" nghe thành "bát").
pub(crate) const PENALTY_TONE: f32 = 0.12;
/// Phạt khi khác cả dấu mũ, móc, trăng hoặc đ/d ("bât" so với "bắt").
pub(crate) const PENALTY_MARKS: f32 = 0.18;
/// Phạt khi lệch một ký tự (thêm, bớt, thay) sau khi bỏ hết dấu. Chỉ áp cho từ từ 4 chữ cái trở lên và cùng chữ cái
/// đầu: đổi phụ âm đầu là đổi hẳn nghĩa ("khởi" với "thôi"), không phải lỗi nghe nhẹ.
pub(crate) const PENALTY_EDIT: f32 = 0.35;
/// Phạt cho mỗi từ đệm (skip word) bị bỏ qua. Nhỏ, chỉ để mẫu có sẵn từ đó thắng.
pub(crate) const PENALTY_SKIP: f32 = 0.01;
/// Phạt cho mỗi từ bị slot wildcard nuốt.
pub(crate) const PENALTY_WILDCARD: f32 = 0.08;

/// Chuẩn hoá một câu: NFC, chữ thường, bỏ dấu câu, `%` thành "phần trăm", tách số khỏi chữ, gộp khoảng trắng.
/// Kết quả là các từ cách nhau đúng một dấu cách.
pub fn normalize(text: &str) -> String {
    tokenize(text).join(" ")
}

/// Tách câu thành các từ đã chuẩn hoá.
pub(crate) fn tokenize(text: &str) -> Vec<String> {
    let lowered: String = text.nfc().flat_map(char::to_lowercase).collect();
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut cur_is_digit = false;
    let flush = |cur: &mut String, tokens: &mut Vec<String>| {
        if !cur.is_empty() {
            tokens.push(std::mem::take(cur));
        }
    };
    for ch in lowered.chars() {
        if ch == '%' {
            flush(&mut cur, &mut tokens);
            tokens.push("phần".into());
            tokens.push("trăm".into());
        } else if ch.is_alphanumeric() || is_combining_mark(ch) {
            let is_digit = ch.is_ascii_digit();
            if !cur.is_empty() && is_digit != cur_is_digit && !is_combining_mark(ch) {
                flush(&mut cur, &mut tokens);
            }
            if cur.is_empty() {
                cur_is_digit = is_digit;
            }
            cur.push(ch);
        } else {
            flush(&mut cur, &mut tokens);
        }
    }
    flush(&mut cur, &mut tokens);
    // NFC lại sau khi gộp dấu tổ hợp rời (văn bản đầu vào ở dạng NFD vẫn ra đúng).
    tokens.into_iter().map(|t| t.nfc().collect()).collect()
}

/// Khoá so khớp của một từ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WordKey {
    /// Dạng NFC, chữ thường.
    pub full: String,
    /// Bỏ dấu thanh, giữ dấu mũ/móc/trăng. "huỷ" và "hủy" cùng ra "huy" + thanh hỏi.
    pub notone: String,
    /// Dấu thanh: 0 là thanh ngang, 1..=5 theo `TONE_MARKS`.
    pub tone: u8,
    /// Bỏ mọi dấu, đ thành d.
    pub bare: String,
    /// Số ký tự của `bare`.
    pub bare_len: usize,
}

impl WordKey {
    pub fn new(word: &str) -> Self {
        let full: String = word.nfc().collect();
        let mut tone = 0u8;
        let mut notone = String::with_capacity(full.len());
        let mut bare = String::with_capacity(full.len());
        for ch in full.nfd() {
            if let Some(i) = TONE_MARKS.iter().position(|&t| t == ch) {
                tone = i as u8 + 1;
                continue;
            }
            notone.push(ch);
            if is_combining_mark(ch) {
                continue;
            }
            bare.push(match ch {
                'đ' => 'd',
                c => c,
            });
        }
        let notone: String = notone.nfc().collect();
        let bare_len = bare.chars().count();
        WordKey {
            full,
            notone,
            tone,
            bare,
            bare_len,
        }
    }
}

/// Phạt khi coi từ nghe được `heard` là từ mẫu `expected`. `None` nghĩa là không khớp.
pub(crate) fn word_penalty(heard: &WordKey, expected: &WordKey) -> Option<f32> {
    if heard.notone == expected.notone {
        return Some(if heard.tone == expected.tone {
            0.0
        } else {
            PENALTY_TONE
        });
    }
    if heard.bare == expected.bare {
        return Some(PENALTY_MARKS);
    }
    if heard.bare_len >= 4
        && expected.bare_len >= 4
        && initial(heard) == initial(expected)
        && within_one_edit(&heard.bare, &expected.bare)
    {
        return Some(PENALTY_EDIT);
    }
    None
}

/// Chữ cái đầu để so phụ âm đầu: bỏ dấu nhưng giữ đ khác d ("động" và "dừng" khác phụ âm đầu).
fn initial(k: &WordKey) -> Option<char> {
    if k.notone.starts_with('đ') {
        Some('đ')
    } else {
        k.bare.chars().next()
    }
}

/// Hai chuỗi lệch nhau đúng một phép thêm, bớt hoặc thay một ký tự (hoặc bằng nhau).
fn within_one_edit(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if long.len() - short.len() > 1 {
        return false;
    }
    let mut i = 0;
    let mut j = 0;
    let mut edits = 0;
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return false;
        }
        if short.len() == long.len() {
            i += 1;
        }
        j += 1;
    }
    edits + (long.len() - j) + (short.len() - i) <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_basic() {
        assert_eq!(
            tokenize("Chụp  màn hình, NHÉ!"),
            vec!["chụp", "màn", "hình", "nhé"]
        );
        assert_eq!(
            tokenize("âm lượng 50%"),
            vec!["âm", "lượng", "50", "phần", "trăm"]
        );
        assert_eq!(tokenize("workspace2"), vec!["workspace", "2"]);
    }

    #[test]
    fn tokenize_nfd_input() {
        let nfd: String = "chụp màn hình".nfd().collect();
        assert_eq!(tokenize(&nfd), vec!["chụp", "màn", "hình"]);
    }

    #[test]
    fn tone_placement_variants_are_equal() {
        assert_eq!(
            word_penalty(&WordKey::new("huỷ"), &WordKey::new("hủy")),
            Some(0.0)
        );
        assert_eq!(
            word_penalty(&WordKey::new("hoà"), &WordKey::new("hòa")),
            Some(0.0)
        );
    }

    #[test]
    fn penalties() {
        let k = WordKey::new;
        assert_eq!(word_penalty(&k("chup"), &k("chụp")), Some(PENALTY_TONE));
        assert_eq!(word_penalty(&k("bat"), &k("bật")), Some(PENALTY_MARKS));
        assert_eq!(word_penalty(&k("dong"), &k("đóng")), Some(PENALTY_MARKS));
        assert_eq!(word_penalty(&k("chụb"), &k("chụp")), Some(PENALTY_EDIT));
        // Từ ngắn không được lệch ký tự: "tắt" không được thành "bật".
        assert_eq!(word_penalty(&k("tắt"), &k("bật")), None);
        assert_eq!(word_penalty(&k("màn"), &k("hình")), None);
        // Đổi phụ âm đầu không phải lỗi nghe nhẹ.
        assert_eq!(word_penalty(&k("khởi"), &k("thôi")), None);
        assert_eq!(word_penalty(&k("động"), &k("dừng")), None);
    }

    #[test]
    fn one_edit() {
        assert!(within_one_edit("chup", "chup"));
        assert!(within_one_edit("chup", "chub"));
        assert!(within_one_edit("chup", "chupp"));
        assert!(within_one_edit("chup", "hup"));
        assert!(!within_one_edit("chup", "cuhp"));
        assert!(!within_one_edit("chup", "ch"));
    }
}
