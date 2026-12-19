//! Đọc số tiếng Việt viết bằng chữ ("hai mươi lăm", "một trăm linh năm") hoặc chữ số.
//!
//! Trả về mọi cách đọc bắt đầu tại một vị trí (độ dài, giá trị), để bộ khớp tự chọn cách làm cả câu khớp:
//! "năm mươi phần trăm" có thể là 5 rồi "mươi…", hoặc 50 rồi "phần trăm"; chỉ cách sau khớp được mẫu.

/// Chữ số đứng một mình hoặc đứng đầu.
fn unit(word: &str) -> Option<i64> {
    Some(match word {
        "không" => 0,
        "một" => 1,
        "hai" => 2,
        "ba" => 3,
        "bốn" | "tư" => 4,
        "năm" => 5,
        "sáu" => 6,
        "bảy" | "bẩy" => 7,
        "tám" => 8,
        "chín" => 9,
        _ => return None,
    })
}

/// Chữ số đứng sau "mươi" hoặc sau hàng chục nói tắt ("hai mốt", "ba lăm").
fn unit_after_tens(word: &str) -> Option<i64> {
    match word {
        "mốt" => Some(1),
        "lăm" | "nhăm" => Some(5),
        "không" => None,
        w => unit(w),
    }
}

/// Chữ số đứng sau "mười" ("mười một", "mười lăm").
fn unit_after_ten(word: &str) -> Option<i64> {
    match word {
        "lăm" => Some(5),
        "mốt" | "không" => None,
        w => unit(w),
    }
}

fn push(out: &mut Vec<(usize, i64)>, item: (usize, i64)) {
    if !out.contains(&item) {
        out.push(item);
    }
}

/// Số từ 0 đến 99.
fn below_hundred(t: &[&str]) -> Vec<(usize, i64)> {
    let mut out = Vec::new();
    let Some(&first) = t.first() else { return out };
    if let Ok(n) = first.parse::<i64>() {
        push(&mut out, (1, n));
        return out;
    }
    if first == "mười" {
        push(&mut out, (1, 10));
        if let Some(u) = t.get(1).and_then(|w| unit_after_ten(w)) {
            push(&mut out, (2, 10 + u));
        }
        return out;
    }
    let Some(u) = unit(first) else { return out };
    push(&mut out, (1, u));
    if u < 1 {
        return out;
    }
    match t.get(1).copied() {
        Some("mươi") if u >= 2 => {
            push(&mut out, (2, u * 10));
            if let Some(v) = t.get(2).and_then(|w| unit_after_tens(w)) {
                push(&mut out, (3, u * 10 + v));
            }
        }
        Some("chục") => push(&mut out, (2, u * 10)),
        // Nói tắt: "hai mốt" = 21, "ba lăm" = 35, "hai tư" = 24. Chỉ nhận các chữ không thể là số đứng riêng.
        Some(w @ ("mốt" | "lăm" | "nhăm" | "tư")) if u >= 2 => {
            if let Some(v) = unit_after_tens(w) {
                push(&mut out, (2, u * 10 + v));
            }
        }
        _ => {}
    }
    out
}

/// Số từ 0 đến 999.
fn below_thousand(t: &[&str]) -> Vec<(usize, i64)> {
    let mut out = below_hundred(t);
    let Some(&first) = t.first() else { return out };
    let hundreds = if first == "trăm" {
        Some((1usize, 100i64))
    } else if let (Some(u), Some(&"trăm")) = (unit(first), t.get(1)) {
        (u >= 1).then_some((2, u * 100))
    } else {
        None
    };
    if let Some((len, base)) = hundreds {
        push(&mut out, (len, base));
        let rest = &t[len..];
        match rest.first().copied() {
            Some("linh" | "lẻ") => {
                if let Some(u) = rest.get(1).and_then(|w| unit(w)).filter(|&u| u >= 1) {
                    push(&mut out, (len + 2, base + u));
                }
            }
            Some(_) => {
                for (l, v) in below_hundred(rest) {
                    // "hai trăm năm" (250) là cách nói tắt hàng chục; "hai trăm năm mươi" là 250.
                    let v = if l == 1
                        && (1..=9).contains(&v)
                        && !rest[0].chars().all(|c| c.is_ascii_digit())
                    {
                        v * 10
                    } else {
                        v
                    };
                    if v < 100 {
                        push(&mut out, (len + l, base + v));
                    }
                }
            }
            None => {}
        }
    }
    out
}

/// Mọi cách đọc số bắt đầu ở đầu `t`, giới hạn dưới 1 000 000.
pub(crate) fn parse_prefixes(t: &[&str]) -> Vec<(usize, i64)> {
    let mut out = below_thousand(t);
    let base = out.clone();
    for (len, v) in base {
        if let Some(&("nghìn" | "ngàn")) = t.get(len)
            && (1..1000).contains(&v)
        {
            let thousands = v * 1000;
            push(&mut out, (len + 1, thousands));
            for (l2, v2) in below_thousand(&t[len + 1..]) {
                push(&mut out, (len + 1 + l2, thousands + v2));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn longest(s: &str) -> Option<i64> {
        let words: Vec<&str> = s.split_whitespace().collect();
        parse_prefixes(&words)
            .into_iter()
            .filter(|(l, _)| *l == words.len())
            .map(|(_, v)| v)
            .next()
    }

    #[test]
    fn numbers() {
        let cases = [
            ("không", 0),
            ("năm", 5),
            ("mười", 10),
            ("mười lăm", 15),
            ("mười một", 11),
            ("hai mươi", 20),
            ("hai mươi mốt", 21),
            ("hai mươi tư", 24),
            ("năm mươi", 50),
            ("năm mươi lăm", 55),
            ("hai lăm", 25),
            ("ba mốt", 31),
            ("bảy chục", 70),
            ("một trăm", 100),
            ("trăm", 100),
            ("một trăm linh năm", 105),
            ("một trăm hai mươi", 120),
            ("hai trăm năm", 250),
            ("hai nghìn", 2000),
            ("hai nghìn năm trăm", 2500),
            ("75", 75),
        ];
        for (text, want) in cases {
            assert_eq!(longest(text), Some(want), "{text}");
        }
    }

    #[test]
    fn prefixes_are_all_offered() {
        let words = ["năm", "mươi", "phần", "trăm"];
        let got = parse_prefixes(&words);
        assert!(got.contains(&(1, 5)));
        assert!(got.contains(&(2, 50)));
    }

    #[test]
    fn not_a_number() {
        assert!(parse_prefixes(&["chụp"]).is_empty());
        assert!(parse_prefixes(&["mươi"]).is_empty());
    }
}
