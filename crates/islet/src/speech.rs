//! Chọn và làm sạch phần chữ sẽ đọc thành tiếng.
//!
//! Câu trả lời của Claude là markdown, có thể dài. Islet chỉ đọc đoạn đầu (tiến trình Claude của daemon được dặn mở
//! đầu bằng một hai câu nói được, xem `[claude] voice_prompt`), bỏ ký hiệu markdown, khối mã, bảng và đường link.
//! [`Feed`] nhận chữ đang chảy về và nhả từng câu trọn vẹn để đọc ngay, không chờ hết câu trả lời.

fn starts_special(s: &str) -> bool {
    let t = s.trim_start();
    t.is_empty() || t.starts_with(['`', '~', '|', '#'])
}

/// Chữ thường (không markdown) dùng để đọc: bỏ ký hiệu định dạng, giữ chữ.
pub fn spoken(text: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code || t.starts_with('|') {
            continue;
        }
        let cleaned = clean_line(t);
        if !cleaned.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&cleaned);
        }
    }
    out
}

/// Bỏ ký hiệu markdown ở một dòng.
fn clean_line(line: &str) -> String {
    let mut t = line.trim_start_matches('>').trim();
    t = t.trim_start_matches('#').trim();
    // Gạch đầu dòng và danh sách đánh số.
    for bullet in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = t.strip_prefix(bullet) {
            t = rest;
        }
    }
    if let Some(i) = t.find(". ")
        && i <= 3
        && t[..i].chars().all(|c| c.is_ascii_digit())
    {
        t = &t[i + 2..];
    }
    let t = strip_links(t);
    let mut out = String::with_capacity(t.len());
    for w in t.split_whitespace() {
        let bare = w.trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>' | ',' | '.'));
        let word = if bare.starts_with("http://") || bare.starts_with("https://") || bare.starts_with("www.") {
            "đường link"
        } else {
            w
        };
        let word: String = word.chars().filter(|c| !matches!(c, '*' | '`' | '~')).collect();
        // Gạch dưới dùng để in nghiêng (`_chữ_`) thì bỏ; trong tên (`file_name`) thì giữ.
        let word = word.trim_matches('_');
        if word.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// `[chữ](url)` thành `chữ`; ảnh `![...](...)` bỏ hẳn.
fn strip_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|i| open + i) else { break };
        let Some(end) = rest[close..].find(')').map(|i| close + i) else { break };
        let image = open > 0 && rest[..open].ends_with('!');
        out.push_str(&rest[..if image { open - 1 } else { open }]);
        if !image {
            out.push_str(&rest[open + 1..close]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Nhận chữ trả lời đang chảy về, nhả các câu của đoạn đầu để đọc.
pub struct Feed {
    /// Chữ đã nhận mà chưa thành câu trọn.
    pending: String,
    /// `pending` là phần sau của một dòng đã nhả bớt câu (không còn ở đầu dòng).
    mid_line: bool,
    /// Số ký tự đã nhả.
    said: usize,
    max_chars: usize,
    in_code: bool,
    /// Đã hết đoạn đầu hoặc đủ độ dài: không nhả thêm.
    closed: bool,
}

impl Feed {
    pub fn new(max_chars: usize) -> Self {
        Self { pending: String::new(), mid_line: false, said: 0, max_chars, in_code: false, closed: false }
    }

    /// Thêm chữ mới, trả các câu đã trọn để đọc.
    pub fn push(&mut self, delta: &str) -> Vec<String> {
        let mut out = Vec::new();
        if self.closed {
            return out;
        }
        self.pending.push_str(delta);
        while let Some(nl) = self.pending.find('\n') {
            let line: String = self.pending.drain(..=nl).collect();
            let mid = std::mem::replace(&mut self.mid_line, false);
            self.take_line(line.trim_end_matches('\n'), mid, &mut out);
            if self.closed {
                return out;
            }
        }
        // Dòng đang dở: chỉ nhả câu trọn khi đó là dòng chữ thường (không phải mã, bảng, tiêu đề).
        if !self.in_code && (self.mid_line || !starts_special(&self.pending)) {
            let partial = std::mem::take(&mut self.pending);
            let rest = self.take_sentences(&partial, &mut out);
            if rest.len() != partial.len() {
                self.mid_line = true;
            }
            self.pending = rest;
        }
        out
    }

    /// Hết câu trả lời: trả phần còn lại của đoạn đầu (nếu còn).
    pub fn finish(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.closed {
            let rest = std::mem::take(&mut self.pending);
            let mid = self.mid_line;
            self.take_line(&rest, mid, &mut out);
            self.closed = true;
        }
        out
    }

    /// Một dòng trọn. `mid`: dòng này đã nhả bớt câu đầu nên không xét dấu hiệu đầu dòng nữa.
    fn take_line(&mut self, line: &str, mid: bool, out: &mut Vec<String>) {
        let t = line.trim();
        if !mid {
            if t.starts_with("```") || t.starts_with("~~~") {
                // Khối mã sau phần đã đọc thì coi như hết phần nói được; ở đầu thì bỏ qua cả khối.
                if self.said > 0 {
                    self.closed = true;
                } else {
                    self.in_code = !self.in_code;
                }
                return;
            }
            if self.in_code || t.starts_with('|') {
                return;
            }
            if t.starts_with('#') {
                // Tiêu đề ở đầu thì bỏ; sau phần đã đọc là sang mục mới.
                if self.said > 0 {
                    self.closed = true;
                }
                return;
            }
            if t.is_empty() {
                // Dòng trống giữa các dòng/đoạn: bỏ qua và tiếp tục đọc cho tới max_chars hoặc mục/khối mã mới.
                return;
            }
        }
        let rest = self.take_sentences(t, out);
        self.emit(&rest, out);
    }

    /// Nhả các câu trọn (kết thúc bằng . ! ? … rồi khoảng trắng) trong `text`, trả phần dư.
    fn take_sentences(&mut self, text: &str, out: &mut Vec<String>) -> String {
        let mut start = 0;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        for (k, &(i, c)) in chars.iter().enumerate() {
            if !matches!(c, '.' | '!' | '?' | '…') {
                continue;
            }
            let next = chars.get(k + 1).map(|&(_, n)| n);
            if next.is_some_and(char::is_whitespace) {
                let end = i + c.len_utf8();
                self.emit(&text[start..end], out);
                start = end;
                if self.closed {
                    return String::new();
                }
            }
        }
        text[start..].to_owned()
    }

    fn emit(&mut self, raw: &str, out: &mut Vec<String>) {
        if self.closed {
            return;
        }
        let s = clean_line(raw.trim());
        if s.is_empty() || !s.chars().any(char::is_alphanumeric) {
            return;
        }
        self.said += s.chars().count();
        out.push(s);
        if self.said >= self.max_chars {
            self.closed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_all(chunks: &[&str], max: usize) -> Vec<String> {
        let mut f = Feed::new(max);
        let mut out = Vec::new();
        for c in chunks {
            out.extend(f.push(c));
        }
        out.extend(f.finish());
        out
    }

    #[test]
    fn markdown_is_stripped() {
        assert_eq!(spoken("**Hà Nội** là `thủ đô`."), "Hà Nội là thủ đô.");
        assert_eq!(spoken("- Mục _một_\n- Mục hai"), "Mục một Mục hai");
        assert_eq!(spoken("Xem [tài liệu](https://x.y/z) nhé"), "Xem tài liệu nhé");
        assert_eq!(spoken("Mở https://example.com đi"), "Mở đường link đi");
        assert_eq!(spoken("Chạy:\n```sh\nrm -rf /\n```\nxong"), "Chạy: xong");
        assert_eq!(spoken("## Tiêu đề\n1. Bước đầu"), "Tiêu đề Bước đầu");
        assert_eq!(spoken("file_name.rs"), "file_name.rs");
    }

    #[test]
    fn sentences_come_out_as_soon_as_they_end() {
        let mut f = Feed::new(500);
        assert!(f.push("Hà Nội là thủ").is_empty());
        assert_eq!(f.push(" đô. Nó nằm ở"), vec!["Hà Nội là thủ đô."]);
        assert_eq!(f.push(" miền Bắc.\n"), vec!["Nó nằm ở miền Bắc."]);
    }

    #[test]
    fn multiple_paragraphs_are_spoken_until_heading_or_code() {
        let out = feed_all(
            &["Có ba việc.\nViệc đầu là họp.", "\n\nViệc thứ hai là ăn trưa.\n\n## Chi tiết\n- Họp lúc 9 giờ.\n"],
            500,
        );
        assert_eq!(out, vec!["Có ba việc.", "Việc đầu là họp.", "Việc thứ hai là ăn trưa."]);
    }

    #[test]
    fn multiple_paragraphs_without_heading_are_all_spoken() {
        let out = feed_all(&["Hôm nay trời mát.\n\nBuổi tối có gió nhẹ.\n\nNgày mai trời nắng."], 500);
        assert_eq!(out, vec!["Hôm nay trời mát.", "Buổi tối có gió nhẹ.", "Ngày mai trời nắng."]);
    }

    #[test]
    fn leading_heading_and_code_are_skipped() {
        let out = feed_all(&["# Kết quả\n```\nls\n```\nĐã xong rồi.", " Không lỗi."], 500);
        assert_eq!(out, vec!["Đã xong rồi.", "Không lỗi."]);
        // Mã đang chảy về dở dòng cũng không bị đọc.
        let out = feed_all(&["```sh\nrm -rf /tmp/x. Rồi", " chạy.\n```\nĐã xong rồi."], 500);
        assert_eq!(out, vec!["Đã xong rồi."]);
        let out = feed_all(&["Lệnh là:\n```sh\nls -la\n```\nvà thế thôi."], 500);
        assert_eq!(out, vec!["Lệnh là:"]);
    }

    #[test]
    fn length_cap_stops_at_a_sentence() {
        let out = feed_all(&["Một hai ba bốn. Năm sáu bảy tám. Chín mười."], 20);
        assert_eq!(out, vec!["Một hai ba bốn.", "Năm sáu bảy tám."]);
    }

    #[test]
    fn decimals_do_not_split() {
        let out = feed_all(&["Giá là 3.5 triệu. Rẻ."], 500);
        assert_eq!(out, vec!["Giá là 3.5 triệu.", "Rẻ."]);
    }

    #[test]
    fn last_sentence_without_punctuation_is_kept() {
        assert_eq!(feed_all(&["Xong rồi nhé"], 500), vec!["Xong rồi nhé"]);
    }
}
