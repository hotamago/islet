//! Đọc mẫu câu theo cú pháp hassil thành cây cú pháp.
//!
//! | Cú pháp      | Nghĩa                                   |
//! |--------------|-----------------------------------------|
//! | `(a\|b)`     | chọn một                                 |
//! | `[a\|b]`     | chọn một hoặc bỏ                         |
//! | `(a;b;c)`    | đủ các phần, thứ tự tuỳ ý               |
//! | `{list}`     | slot lấy giá trị từ `lists.list`        |
//! | `{list:tên}` | như trên, nhưng slot tên là `tên`       |
//! | `<luật>`     | thay bằng `expansion_rules.luật`         |

use crate::text::tokenize;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Word(String),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Opt(Box<Node>),
    Slot { list: String, slot: String },
    Rule(String),
}

/// Số phần tối đa của một nhóm hoán vị `(a;b;c)`. 4 phần là 24 cách xếp.
const MAX_PERMUTATION_ITEMS: usize = 4;

pub(crate) fn parse(template: &str) -> Result<Node, String> {
    let chars: Vec<char> = template.chars().collect();
    let mut p = Parser {
        chars: &chars,
        pos: 0,
    };
    let seq = p.seq()?;
    if p.pos < chars.len() {
        return Err(format!("ký tự `{}` thừa ở vị trí {}", chars[p.pos], p.pos));
    }
    Ok(Node::Seq(seq))
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// Đọc một dãy phần tử tới khi gặp `)`, `]`, `|`, `;` hoặc hết chuỗi.
    fn seq(&mut self) -> Result<Vec<Node>, String> {
        let mut items = Vec::new();
        let mut word = String::new();
        while let Some(c) = self.peek() {
            match c {
                ')' | ']' | '|' | ';' => break,
                '(' | '[' | '{' | '<' => {
                    flush_word(&mut word, &mut items);
                    self.pos += 1;
                    items.push(match c {
                        '(' => self.group(')')?,
                        '[' => Node::Opt(Box::new(self.group(']')?)),
                        '{' => self.slot()?,
                        _ => Node::Rule(self.name('>')?),
                    });
                }
                '}' | '>' => return Err(format!("`{c}` không có cặp mở ở vị trí {}", self.pos)),
                c if c.is_whitespace() => {
                    flush_word(&mut word, &mut items);
                    self.pos += 1;
                }
                c => {
                    word.push(c);
                    self.pos += 1;
                }
            }
        }
        flush_word(&mut word, &mut items);
        Ok(items)
    }

    /// Đọc phần trong ngoặc, vị trí đang ở ngay sau ngoặc mở.
    fn group(&mut self, close: char) -> Result<Node, String> {
        let start = self.pos;
        let mut alts = Vec::new();
        let mut perm = false;
        loop {
            alts.push(Node::Seq(self.seq()?));
            match self.peek() {
                Some('|') => self.pos += 1,
                Some(';') => {
                    perm = true;
                    self.pos += 1;
                }
                Some(c) if c == close => {
                    self.pos += 1;
                    break;
                }
                Some(c) => return Err(format!("gặp `{c}` ở vị trí {}, cần `{close}`", self.pos)),
                None => {
                    return Err(format!(
                        "thiếu `{close}` cho nhóm mở ở vị trí {}",
                        start.saturating_sub(1)
                    ));
                }
            }
        }
        if perm {
            if alts.len() > MAX_PERMUTATION_ITEMS {
                return Err(format!(
                    "nhóm hoán vị có {} phần, tối đa {MAX_PERMUTATION_ITEMS}",
                    alts.len()
                ));
            }
            let mut out = Vec::new();
            permutations(
                &alts,
                &mut Vec::new(),
                &mut vec![false; alts.len()],
                &mut out,
            );
            return Ok(Node::Alt(out));
        }
        Ok(Node::Alt(alts))
    }

    fn slot(&mut self) -> Result<Node, String> {
        let inner = self.name('}')?;
        let (list, slot) = match inner.split_once(':') {
            Some((l, s)) => (l.trim().to_owned(), s.trim().to_owned()),
            None => (inner.clone(), inner),
        };
        if list.is_empty() || slot.is_empty() {
            return Err("slot thiếu tên".into());
        }
        Ok(Node::Slot { list, slot })
    }

    fn name(&mut self, close: char) -> Result<String, String> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == close {
                let name: String = self.chars[start..self.pos - 1].iter().collect();
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return Err(format!("tên rỗng trong `…{close}` ở vị trí {start}"));
                }
                return Ok(name);
            }
        }
        Err(format!("thiếu `{close}` cho tên bắt đầu ở vị trí {start}"))
    }
}

fn flush_word(word: &mut String, items: &mut Vec<Node>) {
    if word.is_empty() {
        return;
    }
    for token in tokenize(word) {
        items.push(Node::Word(token));
    }
    word.clear();
}

fn permutations(items: &[Node], cur: &mut Vec<Node>, used: &mut Vec<bool>, out: &mut Vec<Node>) {
    if cur.len() == items.len() {
        out.push(Node::Seq(cur.clone()));
        return;
    }
    for i in 0..items.len() {
        if !used[i] {
            used[i] = true;
            cur.push(items[i].clone());
            permutations(items, cur, used, out);
            cur.pop();
            used[i] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Node {
        Node::Word(s.into())
    }

    #[test]
    fn parse_basic() {
        let n = parse("[xin] chào {name}").unwrap();
        assert_eq!(
            n,
            Node::Seq(vec![
                Node::Opt(Box::new(Node::Alt(vec![Node::Seq(vec![w("xin")])]))),
                w("chào"),
                Node::Slot {
                    list: "name".into(),
                    slot: "name".into()
                },
            ])
        );
    }

    #[test]
    fn parse_alt_rule_and_named_slot() {
        let n = parse("(Tắt|bật) <tiếng> {number:target}").unwrap();
        let Node::Seq(items) = n else { panic!() };
        assert_eq!(
            items[0],
            Node::Alt(vec![Node::Seq(vec![w("tắt")]), Node::Seq(vec![w("bật")])])
        );
        assert_eq!(items[1], Node::Rule("tiếng".into()));
        assert_eq!(
            items[2],
            Node::Slot {
                list: "number".into(),
                slot: "target".into()
            }
        );
    }

    #[test]
    fn parse_permutation() {
        let Node::Seq(items) = parse("(a;b)").unwrap() else {
            panic!()
        };
        let Node::Alt(alts) = &items[0] else { panic!() };
        assert_eq!(alts.len(), 2);
    }

    #[test]
    fn parse_errors() {
        assert!(parse("(a|b").is_err());
        assert!(parse("a]").is_err());
        assert!(parse("{a").is_err());
        assert!(parse("a > b").is_err());
    }
}
