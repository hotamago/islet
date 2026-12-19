//! Khớp một câu với NFA đã biên dịch bằng quy hoạch động kiểu Viterbi.
//!
//! Với mỗi vị trí trong câu và mỗi trạng thái, chỉ giữ đường đi tốt nhất (phạt ít nhất, rồi nhiều từ cố định nhất,
//! rồi ít từ wildcard nhất). Phạt không phụ thuộc phần còn lại của câu nên giữ một đường mỗi trạng thái là đúng.

use std::collections::{BTreeMap, HashMap};

use crate::compile::{Compiled, StateId, Trans};
use crate::number::parse_prefixes;
use crate::text::{PENALTY_SKIP, PENALTY_WILDCARD, WordKey, tokenize, word_penalty};
use crate::{Match, SlotValue};

const EPS: f32 = 1e-6;

#[derive(Debug, Clone, Copy)]
enum CapValue {
    Value(u32),
    Number(i64),
    Wildcard,
}

#[derive(Debug, Clone, Copy)]
struct Cap {
    slot: u16,
    start: u16,
    end: u16,
    value: CapValue,
}

#[derive(Debug, Clone, Default)]
struct Path {
    cost: f32,
    literals: u16,
    wild: u16,
    caps: Vec<Cap>,
    open: Option<(u16, u16)>,
}

impl Path {
    fn better_than(&self, other: &Path) -> bool {
        if self.cost < other.cost - EPS {
            return true;
        }
        if self.cost > other.cost + EPS {
            return false;
        }
        (self.literals, std::cmp::Reverse(self.wild))
            > (other.literals, std::cmp::Reverse(other.wild))
    }
}

/// Đặt `path` vào `slot` nếu tốt hơn đường đang có. Trả về `true` nếu đã thay.
fn relax(frontier: &mut HashMap<StateId, Path>, state: StateId, path: Path) -> bool {
    match frontier.get(&state) {
        Some(old) if !path.better_than(old) => false,
        _ => {
            frontier.insert(state, path);
            true
        }
    }
}

/// Bảng phạt từ đã tính, theo (vị trí, từ vựng).
struct PenaltyCache<'a> {
    heard: Vec<WordKey>,
    words: &'a [WordKey],
    cache: Vec<HashMap<u32, Option<f32>>>,
}

impl PenaltyCache<'_> {
    fn get(&mut self, pos: usize, word: u32) -> Option<f32> {
        if let Some(&p) = self.cache[pos].get(&word) {
            return p;
        }
        let p = word_penalty(&self.heard[pos], &self.words[word as usize]);
        self.cache[pos].insert(word, p);
        p
    }
}

pub(crate) struct Candidate {
    pub template: u32,
    pub score: f32,
    pub literals: u16,
    pub wild: u16,
    pub slots: BTreeMap<String, SlotValue>,
}

/// Trả về đường tốt nhất cho từng mẫu câu khớp trọn câu. `allowed[i]` cho biết intent `i` có được xét không.
pub(crate) fn run(c: &Compiled, text: &str, allowed: Option<&[bool]>) -> Vec<Candidate> {
    let tokens = tokenize(text);
    let n = tokens.len();
    if n == 0 || n > u16::MAX as usize {
        return Vec::new();
    }
    let token_refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
    let numbers: Vec<Vec<(usize, i64)>> =
        (0..n).map(|i| parse_prefixes(&token_refs[i..])).collect();
    let skip: Vec<bool> = tokens.iter().map(|t| c.skip_words.contains(t)).collect();
    let mut pen = PenaltyCache {
        heard: tokens.iter().map(|t| WordKey::new(t)).collect(),
        words: &c.words,
        cache: vec![HashMap::new(); n],
    };

    let mut frontier: Vec<HashMap<StateId, Path>> = vec![HashMap::new(); n + 1];
    for &(state, template) in &c.starts {
        let intent = c.templates[template as usize].intent as usize;
        if allowed.is_none_or(|a| a.get(intent).copied().unwrap_or(false)) {
            frontier[0].insert(state, Path::default());
        }
    }

    let mut accepted: HashMap<u32, Path> = HashMap::new();
    for p in 0..=n {
        // Bao đóng epsilon tại vị trí p.
        let mut stack: Vec<StateId> = frontier[p].keys().copied().collect();
        while let Some(s) = stack.pop() {
            let Some(path) = frontier[p].get(&s).cloned() else {
                continue;
            };
            for t in &c.states[s as usize] {
                match *t {
                    Trans::Eps(to) => {
                        if relax(&mut frontier[p], to, path.clone()) {
                            stack.push(to);
                        }
                    }
                    Trans::Open { slot, to } => {
                        let mut np = path.clone();
                        np.open = Some((slot, p as u16));
                        if relax(&mut frontier[p], to, np) {
                            stack.push(to);
                        }
                    }
                    Trans::Close { slot, value, to } => {
                        if let Some(np) = close(&path, slot, p, CapValue::Value(value))
                            && relax(&mut frontier[p], to, np)
                        {
                            stack.push(to);
                        }
                    }
                    Trans::CloseWildcard { slot, to } => {
                        if let Some(np) = close(&path, slot, p, CapValue::Wildcard)
                            && relax(&mut frontier[p], to, np)
                        {
                            stack.push(to);
                        }
                    }
                    Trans::Accept(template) if p == n => {
                        let better = accepted
                            .get(&template)
                            .is_none_or(|old| path.better_than(old));
                        if better {
                            accepted.insert(template, path.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        if p == n {
            break;
        }
        // Tiêu thụ từ thứ p.
        let (head, tail) = frontier.split_at_mut(p + 1);
        let here = &head[p];
        for (&s, path) in here {
            if skip[p] {
                let mut np = path.clone();
                np.cost += PENALTY_SKIP;
                relax(&mut tail[0], s, np);
            }
            for t in &c.states[s as usize] {
                match *t {
                    Trans::Word { word, to } => {
                        if let Some(penalty) = pen.get(p, word) {
                            let mut np = path.clone();
                            np.cost += penalty;
                            np.literals += 1;
                            relax(&mut tail[0], to, np);
                        }
                    }
                    Trans::Any { to } => {
                        let mut np = path.clone();
                        np.cost += PENALTY_WILDCARD;
                        np.wild += 1;
                        relax(&mut tail[0], to, np);
                    }
                    Trans::Number {
                        slot,
                        min,
                        max,
                        step,
                        to,
                    } => {
                        for &(len, value) in &numbers[p] {
                            if value < min || value > max || (value - min) % step != 0 {
                                continue;
                            }
                            let mut np = path.clone();
                            np.caps.push(Cap {
                                slot,
                                start: p as u16,
                                end: (p + len) as u16,
                                value: CapValue::Number(value),
                            });
                            relax(&mut tail[len - 1], to, np);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    accepted
        .into_iter()
        .map(|(template, path)| {
            let info = &c.templates[template as usize];
            let mut slots = BTreeMap::new();
            for (slot, value) in &info.fixed {
                slots.insert(
                    c.slots[*slot as usize].clone(),
                    SlotValue {
                        value: value.clone(),
                        text: String::new(),
                    },
                );
            }
            for cap in &path.caps {
                let text = tokens[cap.start as usize..cap.end as usize].join(" ");
                let value = match cap.value {
                    CapValue::Value(v) => c.values[v as usize].clone(),
                    CapValue::Number(n) => n.to_string(),
                    CapValue::Wildcard => text.clone(),
                };
                slots.insert(
                    c.slots[cap.slot as usize].clone(),
                    SlotValue { value, text },
                );
            }
            Candidate {
                template,
                score: (1.0 - path.cost / n as f32).max(0.0),
                literals: path.literals,
                wild: path.wild,
                slots,
            }
        })
        .collect()
}

fn close(path: &Path, slot: u16, p: usize, value: CapValue) -> Option<Path> {
    let (open_slot, start) = path.open?;
    if open_slot != slot {
        return None;
    }
    let mut np = path.clone();
    np.open = None;
    np.caps.push(Cap {
        slot,
        start,
        end: p as u16,
        value,
    });
    Some(np)
}

/// Xếp hạng ứng viên: điểm cao trước, rồi nhiều từ cố định hơn, ít wildcard hơn, mẫu khai báo trước.
pub(crate) fn rank(c: &Compiled, mut cands: Vec<Candidate>, limit: usize) -> Vec<Match> {
    cands.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.literals.cmp(&a.literals))
            .then(a.wild.cmp(&b.wild))
            .then(a.template.cmp(&b.template))
    });
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for cand in cands {
        let info = &c.templates[cand.template as usize];
        if seen.contains(&info.intent) {
            continue;
        }
        seen.push(info.intent);
        out.push(Match {
            intent: c.intents[info.intent as usize].clone(),
            score: cand.score,
            slots: cand.slots,
            template: info.text.clone(),
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}
