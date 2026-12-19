//! Biên dịch thư viện câu mẫu thành một NFA chung trên từ.
//!
//! Mỗi mẫu câu thành một nhánh của NFA (dựng kiểu Thompson); luật `<…>` được chèn thẳng vào chỗ dùng, slot thành
//! các nhánh giá trị có đánh dấu mở/đóng để bộ khớp biết slot bắt đầu, kết thúc ở đâu và mang giá trị gì.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::Error;
use crate::data::{Library, ListDef, ValueDef};
use crate::template::{Node, parse};
use crate::text::{WordKey, tokenize};

pub(crate) type StateId = u32;

#[derive(Debug, Clone)]
pub(crate) enum Trans {
    Eps(StateId),
    /// Tiêu thụ một từ khớp (có thể khớp mờ) với từ vựng `word`.
    Word {
        word: u32,
        to: StateId,
    },
    /// Bắt đầu một slot (không tiêu thụ từ).
    Open {
        slot: u16,
        to: StateId,
    },
    /// Kết thúc slot với giá trị `values[value]`.
    Close {
        slot: u16,
        value: u32,
        to: StateId,
    },
    /// Kết thúc slot wildcard; giá trị là các từ đã nuốt.
    CloseWildcard {
        slot: u16,
        to: StateId,
    },
    /// Tiêu thụ một số (một hoặc nhiều từ) trong khoảng cho phép và ghi vào slot.
    Number {
        slot: u16,
        min: i64,
        max: i64,
        step: i64,
        to: StateId,
    },
    /// Tiêu thụ một từ bất kỳ (wildcard).
    Any {
        to: StateId,
    },
    /// Mẫu câu `template` khớp trọn.
    Accept(u32),
}

#[derive(Debug, Clone)]
pub(crate) struct TemplateInfo {
    pub intent: u32,
    pub text: String,
    /// Slot cố định của khối `data` chứa mẫu này.
    pub fixed: Vec<(u16, String)>,
}

/// Thư viện đã biên dịch, chỉ đọc khi khớp.
#[derive(Debug, Default)]
pub(crate) struct Compiled {
    pub states: Vec<Vec<Trans>>,
    /// Trạng thái đầu của từng mẫu câu.
    pub starts: Vec<(StateId, u32)>,
    pub words: Vec<WordKey>,
    pub slots: Vec<String>,
    pub values: Vec<String>,
    pub templates: Vec<TemplateInfo>,
    pub intents: Vec<String>,
    pub skip_words: HashSet<String>,
    pub hotwords: Vec<String>,
}

/// Giá trị thêm lúc chạy cho một list (ví dụ tên app). Chữ là chữ thường, không phải mẫu câu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListValue {
    /// Chữ người dùng nói, ví dụ "Google Chrome".
    pub text: String,
    /// Giá trị trả về trong slot, ví dụ "google-chrome.desktop".
    pub value: String,
}

/// Độ sâu tối đa khi chèn luật lồng nhau, để bắt luật gọi vòng.
const MAX_RULE_DEPTH: usize = 16;

struct Builder<'a> {
    lib: &'a Library,
    runtime: &'a BTreeMap<String, Vec<ListValue>>,
    out: Compiled,
    word_ids: HashMap<String, u32>,
    slot_ids: HashMap<String, u16>,
    value_ids: HashMap<String, u32>,
    /// Cache cây cú pháp của luật và của `in` trong list.
    parsed: HashMap<String, Node>,
    hotwords: HashSet<String>,
}

pub(crate) fn compile(
    lib: &Library,
    runtime: &BTreeMap<String, Vec<ListValue>>,
) -> Result<Compiled, Error> {
    let mut b = Builder {
        lib,
        runtime,
        out: Compiled::default(),
        word_ids: HashMap::new(),
        slot_ids: HashMap::new(),
        value_ids: HashMap::new(),
        parsed: HashMap::new(),
        hotwords: HashSet::new(),
    };
    b.out.skip_words = lib.skip_words.iter().flat_map(|w| tokenize(w)).collect();
    for (intent_idx, (name, def)) in lib.intents.iter().enumerate() {
        b.out.intents.push(name.clone());
        for data in &def.data {
            let fixed: Vec<(u16, String)> = data
                .slots
                .iter()
                .map(|(k, v)| (b.slot_id(k), v.0.clone()))
                .collect();
            for sentence in &data.sentences {
                let node = parse(sentence).map_err(|message| Error::Template {
                    intent: name.clone(),
                    template: sentence.clone(),
                    message,
                })?;
                let template_idx = b.out.templates.len() as u32;
                b.out.templates.push(TemplateInfo {
                    intent: intent_idx as u32,
                    text: sentence.clone(),
                    fixed: fixed.clone(),
                });
                let start = b.new_state();
                let mut ctx = Ctx {
                    intent: name,
                    local_rules: &data.expansion_rules,
                    rule_stack: Vec::new(),
                };
                let end = b.build(&node, start, &mut ctx)?;
                b.out.states[end as usize].push(Trans::Accept(template_idx));
                b.out.starts.push((start, template_idx));
                b.collect_hotwords(&node, &ctx);
            }
        }
    }
    let mut hotwords: Vec<String> = b.hotwords.into_iter().collect();
    hotwords.sort();
    b.out.hotwords = hotwords;
    Ok(b.out)
}

struct Ctx<'a> {
    intent: &'a str,
    local_rules: &'a BTreeMap<String, String>,
    rule_stack: Vec<String>,
}

impl Builder<'_> {
    fn new_state(&mut self) -> StateId {
        self.out.states.push(Vec::new());
        (self.out.states.len() - 1) as StateId
    }

    fn edge(&mut self, from: StateId, t: Trans) {
        self.out.states[from as usize].push(t);
    }

    fn word_id(&mut self, w: &str) -> u32 {
        if let Some(&id) = self.word_ids.get(w) {
            return id;
        }
        let id = self.out.words.len() as u32;
        self.out.words.push(WordKey::new(w));
        self.word_ids.insert(w.to_owned(), id);
        id
    }

    fn slot_id(&mut self, s: &str) -> u16 {
        if let Some(&id) = self.slot_ids.get(s) {
            return id;
        }
        let id = self.out.slots.len() as u16;
        self.out.slots.push(s.to_owned());
        self.slot_ids.insert(s.to_owned(), id);
        id
    }

    fn value_id(&mut self, v: &str) -> u32 {
        if let Some(&id) = self.value_ids.get(v) {
            return id;
        }
        let id = self.out.values.len() as u32;
        self.out.values.push(v.to_owned());
        self.value_ids.insert(v.to_owned(), id);
        id
    }

    fn rule_text(&self, name: &str, ctx: &Ctx) -> Option<String> {
        ctx.local_rules
            .get(name)
            .or_else(|| self.lib.expansion_rules.get(name))
            .cloned()
    }

    fn parse_cached(&mut self, key: String, text: &str, ctx: &Ctx) -> Result<Node, Error> {
        if let Some(n) = self.parsed.get(&key) {
            return Ok(n.clone());
        }
        let node = parse(text).map_err(|message| Error::Template {
            intent: ctx.intent.to_owned(),
            template: text.to_owned(),
            message,
        })?;
        self.parsed.insert(key, node.clone());
        Ok(node)
    }

    /// Dựng NFA cho `node` bắt đầu từ `from`, trả về trạng thái cuối.
    fn build(&mut self, node: &Node, from: StateId, ctx: &mut Ctx) -> Result<StateId, Error> {
        match node {
            Node::Word(w) => {
                let word = self.word_id(w);
                let to = self.new_state();
                self.edge(from, Trans::Word { word, to });
                Ok(to)
            }
            Node::Seq(items) => {
                let mut cur = from;
                for item in items {
                    cur = self.build(item, cur, ctx)?;
                }
                Ok(cur)
            }
            Node::Alt(alts) => {
                let end = self.new_state();
                for alt in alts {
                    let s = self.new_state();
                    self.edge(from, Trans::Eps(s));
                    let e = self.build(alt, s, ctx)?;
                    self.edge(e, Trans::Eps(end));
                }
                Ok(end)
            }
            Node::Opt(inner) => {
                let s = self.new_state();
                self.edge(from, Trans::Eps(s));
                let e = self.build(inner, s, ctx)?;
                self.edge(from, Trans::Eps(e));
                Ok(e)
            }
            Node::Rule(name) => {
                if ctx.rule_stack.iter().any(|r| r == name)
                    || ctx.rule_stack.len() >= MAX_RULE_DEPTH
                {
                    return Err(Error::RuleCycle { rule: name.clone() });
                }
                let text = self
                    .rule_text(name, ctx)
                    .ok_or_else(|| Error::UnknownRule {
                        intent: ctx.intent.to_owned(),
                        rule: name.clone(),
                    })?;
                let key = if ctx.local_rules.contains_key(name) {
                    format!("local:{}:{name}:{text}", ctx.intent)
                } else {
                    format!("rule:{name}")
                };
                let node = self.parse_cached(key, &text, ctx)?;
                ctx.rule_stack.push(name.clone());
                let end = self.build(&node, from, ctx);
                ctx.rule_stack.pop();
                end
            }
            Node::Slot { list, slot } => self.build_slot(list, slot, from, ctx),
        }
    }

    fn build_slot(
        &mut self,
        list: &str,
        slot: &str,
        from: StateId,
        ctx: &mut Ctx,
    ) -> Result<StateId, Error> {
        let runtime = self.runtime.get(list);
        let def: ListDef = match (self.lib.lists.get(list), runtime) {
            (Some(d), _) => d.clone(),
            (None, Some(_)) => ListDef::default(),
            (None, None) => {
                return Err(Error::UnknownList {
                    intent: ctx.intent.to_owned(),
                    list: list.to_owned(),
                });
            }
        };
        let slot_id = self.slot_id(slot);
        let end = self.new_state();
        let open = self.new_state();
        self.edge(
            from,
            Trans::Open {
                slot: slot_id,
                to: open,
            },
        );

        for value in &def.values {
            let (key, text, out) = match value {
                ValueDef::Plain(s) => (format!("value:{s}"), s.clone(), s.clone()),
                ValueDef::Mapped { input, out } => {
                    (format!("value:{input}"), input.clone(), out.0.clone())
                }
            };
            let node = self.parse_cached(key, &text, ctx)?;
            let value_id = self.value_id(&out);
            let s = self.new_state();
            self.edge(open, Trans::Eps(s));
            let e = self.build(&node, s, ctx)?;
            self.edge(
                e,
                Trans::Close {
                    slot: slot_id,
                    value: value_id,
                    to: end,
                },
            );
        }
        if let Some(values) = runtime {
            for v in values {
                let words = tokenize(&v.text);
                if words.is_empty() {
                    continue;
                }
                let value_id = self.value_id(&v.value);
                let mut cur = self.new_state();
                self.edge(open, Trans::Eps(cur));
                for w in &words {
                    let word = self.word_id(w);
                    let to = self.new_state();
                    self.edge(cur, Trans::Word { word, to });
                    cur = to;
                }
                self.edge(
                    cur,
                    Trans::Close {
                        slot: slot_id,
                        value: value_id,
                        to: end,
                    },
                );
            }
        }
        if let Some(r) = &def.range {
            if r.step < 1 || r.from > r.to {
                return Err(Error::List {
                    list: list.to_owned(),
                    message: "range cần from <= to và step >= 1".into(),
                });
            }
            // Số không cần dấu mở slot: cạnh Number tự ghi slot.
            self.edge(
                from,
                Trans::Number {
                    slot: slot_id,
                    min: r.from,
                    max: r.to,
                    step: r.step,
                    to: end,
                },
            );
        }
        if def.wildcard {
            let first = self.new_state();
            let more = self.new_state();
            self.edge(open, Trans::Any { to: first });
            self.edge(first, Trans::Eps(more));
            self.edge(more, Trans::Any { to: more });
            self.edge(
                more,
                Trans::CloseWildcard {
                    slot: slot_id,
                    to: end,
                },
            );
        }
        Ok(end)
    }

    /// Gom các dãy từ cố định liên tiếp làm gợi ý cho ASR (hotwords).
    fn collect_hotwords(&mut self, node: &Node, ctx: &Ctx) {
        let mut runs = Vec::new();
        let mut cur = Vec::new();
        self.runs(node, ctx, &mut cur, &mut runs, 0);
        if !cur.is_empty() {
            runs.push(cur.join(" "));
        }
        self.hotwords.extend(runs);
    }

    fn runs(
        &self,
        node: &Node,
        ctx: &Ctx,
        cur: &mut Vec<String>,
        runs: &mut Vec<String>,
        depth: usize,
    ) {
        let cut = |cur: &mut Vec<String>, runs: &mut Vec<String>| {
            if !cur.is_empty() {
                runs.push(cur.join(" "));
                cur.clear();
            }
        };
        match node {
            Node::Word(w) => cur.push(w.clone()),
            Node::Seq(items) => {
                for i in items {
                    self.runs(i, ctx, cur, runs, depth);
                }
            }
            Node::Alt(alts) => {
                cut(cur, runs);
                for a in alts {
                    let mut inner = Vec::new();
                    self.runs(a, ctx, &mut inner, runs, depth);
                    if !inner.is_empty() {
                        runs.push(inner.join(" "));
                    }
                }
            }
            Node::Opt(inner) => {
                self.runs(&Node::Alt(vec![(**inner).clone()]), ctx, cur, runs, depth)
            }
            Node::Rule(name) => {
                cut(cur, runs);
                if depth < MAX_RULE_DEPTH {
                    let key = if ctx.local_rules.contains_key(name) {
                        let text = ctx.local_rules.get(name).cloned().unwrap_or_default();
                        format!("local:{}:{name}:{text}", ctx.intent)
                    } else {
                        format!("rule:{name}")
                    };
                    if let Some(n) = self.parsed.get(&key) {
                        let mut inner = Vec::new();
                        self.runs(n, ctx, &mut inner, runs, depth + 1);
                        if !inner.is_empty() {
                            runs.push(inner.join(" "));
                        }
                    }
                }
            }
            Node::Slot { list, .. } => {
                cut(cur, runs);
                if let Some(def) = self.lib.lists.get(list) {
                    for v in &def.values {
                        let text = match v {
                            ValueDef::Plain(s) => s,
                            ValueDef::Mapped { input, .. } => input,
                        };
                        if let Some(n) = self.parsed.get(&format!("value:{text}")) {
                            let mut inner = Vec::new();
                            self.runs(n, ctx, &mut inner, runs, depth + 1);
                            if !inner.is_empty() {
                                runs.push(inner.join(" "));
                            }
                        }
                    }
                }
                if let Some(values) = self.runtime.get(list) {
                    runs.extend(
                        values
                            .iter()
                            .map(|v| tokenize(&v.text).join(" "))
                            .filter(|s| !s.is_empty()),
                    );
                }
            }
        }
    }
}
