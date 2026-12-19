//! Lõi daemon: máy trạng thái của một lượt gọi (docs/design.md mục "Luồng một lần gọi" và "Trạng thái").
//!
//! Lõi chạy trong một task, nhận mọi thứ qua `Input` và nói chuyện với thế giới ngoài qua các cổng (trait), nên
//! test được bằng bản giả mà không cần micro, Claude hay GNOME Shell.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use islet_nlu::{Match, RenderedAction, RenderedKind};
use tokio::sync::mpsc::UnboundedSender;

use crate::actions::{Actions, Executor, Outcome};
use crate::bus::{UiMsg, UiVal};
use crate::config::FollowupMode;
use crate::speech::{self, Feed};
use crate::store::{InteractionRecord, Store};

/// Chế độ nghe của lớp âm thanh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMode {
    /// Tạm tắt micro khi rảnh (chế độ riêng tư).
    Paused,
    /// Chỉ dò từ đánh thức.
    WaitWake,
    /// Nghe một câu lệnh.
    Listen,
    /// Đang bận (Claude, hành động): vẫn dò từ đánh thức và nghe câu ngắn để bắt lệnh huỷ.
    Barge,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AudioEvt {
    Wake,
    Level(f32),
    Utterance { text: String },
    NoSpeech,
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvt {
    Delta(String),
    Tool {
        name: String,
        summary: String,
    },
    Permission {
        id: String,
        tool: String,
        kind: String,
        detail: String,
    },
    /// Agent rút lại một lần xin quyền (ví dụ lượt bị ngắt).
    PermissionCancelled(String),
    /// Thông báo ngắn hiện trên hòn đảo, không đổi trạng thái (cảnh báo, "đang suy nghĩ").
    Notice(String),
    Done {
        text: String,
    },
    Error(String),
}

/// Sự kiện của bộ đọc thành tiếng.
#[derive(Debug, Clone, PartialEq)]
pub enum SpeechEvt {
    /// Mức âm đang phát (0..1).
    Level(f32),
    /// Đã đọc hết mọi đoạn đưa vào, kể cả lần `say` cuối cùng có mã này (số thứ tự của lần `say`, xem
    /// `Core::speech_seq`).
    Finished(u64),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKind {
    Hide,
    AgentGrace,
    ConfirmTimeout,
}

#[derive(Debug)]
pub enum Input {
    Activate,
    Cancel,
    Respond { request_id: String, allow: bool },
    SubmitText(String),
    StopSpeaking,
    SetMicPaused(bool),
    SetWakeEnabled(bool),
    SetSpeechEnabled(bool),
    SetLanguage(crate::i18n::Lang),
    Audio(AudioEvt),
    Agent(AgentEvt),
    Speech(SpeechEvt),
    ActionDone { epoch: u64, outcome: Outcome },
    Timer { epoch: u64, kind: TimerKind },
}

pub trait AudioPort: Send {
    fn set_mode(&mut self, mode: AudioMode);
}

pub trait AgentPort: Send {
    /// Có dùng được lớp 2 không (đã cấu hình và mở được phiên).
    fn available(&self) -> bool;
    /// Tên hiển thị của agent đang dùng ("Claude", "omp", "Antigravity"…).
    fn label(&self) -> String;
    fn send(&mut self, text: String);
    fn respond(&mut self, id: String, allow: bool);
    fn interrupt(&mut self);
}

pub trait SpeechPort: Send {
    /// Có giọng đọc dùng được không.
    fn available(&self) -> bool;
    /// Đưa một đoạn vào hàng đọc, gắn mã `id` (số thứ tự tăng dần do lõi đếm); gọi nhiều lần thì đọc nối tiếp.
    /// `Finished` mang mã của lần gọi cuối cùng.
    fn say(&mut self, id: u64, text: &str);
    /// Cắt tiếng ngay, bỏ mọi đoạn đang chờ.
    fn stop(&mut self);
    /// Sắp cần đọc (lượt gọi bằng giọng vừa bắt đầu): nạp giọng trước.
    fn warm(&mut self) {}
    /// Phát âm báo ngắn mà không đổi trạng thái đọc.
    fn earcon(&mut self, _kind: islet_audio::Earcon) {}
}

pub trait NluPort: Send + Sync {
    /// Khớp câu, trả kết quả tốt nhất bất kể điểm. `only` giới hạn trong một nhóm intent (chen ngang, xác nhận).
    fn recognize(&self, text: &str, only: Option<&[String]>) -> Option<Match>;
}

#[derive(Debug, Clone)]
pub struct CoreConfig {
    pub min_score: f32,
    pub agent_enabled: bool,
    pub grace: Duration,
    pub permission_timeout: Duration,
    pub confirm_timeout: Duration,
    pub done_hide: Duration,
    pub cancel_hide: Duration,
    pub reply_hide_min: Duration,
    pub reply_hide_max: Duration,
    pub reply_ms_per_char: u64,
    /// Đọc thành tiếng kết quả và câu trả lời của lượt gọi bằng giọng nói.
    pub speak: bool,
    /// Đọc cả lượt gõ chữ (`islet say`, ô nhập).
    pub speak_typed: bool,
    /// Đọc tối đa chừng này ký tự của câu trả lời Claude (đoạn đầu).
    pub speak_max_chars: usize,
    /// Đọc xong thì hiện thêm chừng này rồi mới thu (khi đã quá giờ thu trong lúc đọc).
    pub speak_linger: Duration,
    /// Phát âm báo nhẹ (earcon).
    pub earcon: bool,
    /// Chế độ tự mở nghe câu nối tiếp sau khi agent trả lời.
    pub followup: FollowupMode,
    /// Tự động cho phép agent chạy công cụ mà không hỏi xác nhận (chia sẻ với bộ giám sát agent).
    pub yolo: Arc<AtomicBool>,
    /// Dò từ đánh thức khi rảnh (`false`: micro nghỉ lúc rảnh, vẫn dùng được phím tắt).
    pub wake_enabled: bool,
    /// Ngôn ngữ hiển thị thông báo của lõi (`vi` / `en`).
    pub lang: crate::i18n::Lang,
}

impl CoreConfig {
    pub fn from_config(c: &crate::config::Config, yolo: Arc<AtomicBool>) -> Self {
        Self {
            min_score: c.nlu.min_score,
            agent_enabled: c.claude.enabled,
            grace: Duration::from_millis(c.claude.grace_ms),
            permission_timeout: Duration::from_millis(c.claude.confirm_timeout_ms),
            confirm_timeout: Duration::from_millis(c.ui.confirm_timeout_ms),
            done_hide: Duration::from_millis(c.ui.done_hide_ms),
            cancel_hide: Duration::from_millis(900),
            reply_hide_min: Duration::from_millis(c.ui.reply_hide_min_ms),
            reply_hide_max: Duration::from_millis(c.ui.reply_hide_max_ms),
            reply_ms_per_char: c.ui.reply_ms_per_char,
            speak: c.speech.enabled,
            speak_typed: c.speech.speak_typed,
            speak_max_chars: c.speech.max_chars,
            speak_linger: Duration::from_millis(c.speech.linger_ms),
            earcon: c.speech.earcon,
            followup: c.speech.followup,
            yolo,
            wake_enabled: true,
            lang: crate::i18n::Lang::Vi,
        }
    }
}

// Builtin mà lõi tự xử lý vì chúng đổi trạng thái (tên theo islet_nlu::BUILTINS).
const B_CANCEL: &str = "cancel";
const B_ALLOW: &str = "allow";
const B_DENY: &str = "deny";
const B_REPEAT: &str = "repeat";
/// Câu chỉ gồm lời gọi ("hây nê cô"): nghe tiếp câu lệnh, không gửi lớp 2.
const B_RECALL: &str = "recall";

#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Action { action: RenderedAction },
    Permission { agent_id: String },
}

#[derive(Debug, Clone, PartialEq)]
enum St {
    Idle,
    Listening,
    Executing,
    /// Đang hiện câu sắp gửi Claude, còn kịp huỷ.
    Grace {
        text: String,
    },
    Thinking,
    Answering,
    Confirm {
        request_id: String,
        pending: Pending,
        message: String,
        detail: String,
    },
    Done,
    Error,
}

impl St {
    fn name(&self) -> &'static str {
        match self {
            St::Idle => "idle",
            St::Listening => "listening",
            St::Executing => "executing",
            St::Grace { .. } | St::Thinking => "thinking",
            St::Answering => "answering",
            St::Confirm { .. } => "confirm",
            St::Done => "done",
            St::Error => "error",
        }
    }

    /// Đang có việc chạy (hành động, Claude) mà câu gõ mới phải thay.
    fn busy(&self) -> bool {
        matches!(self, St::Executing | St::Grace { .. } | St::Thinking | St::Answering)
    }
}

/// Một lượt gọi, để ghi nhật ký khi xong.
struct Turn {
    started: Instant,
    source: &'static str,
    transcript: Option<String>,
    layer: Option<u8>,
    intent: Option<String>,
    score: Option<f32>,
}

pub struct Ports {
    pub audio: Box<dyn AudioPort>,
    pub agent: Box<dyn AgentPort>,
    pub speech: Box<dyn SpeechPort>,
    pub nlu: Arc<dyn NluPort>,
    pub exec: Arc<dyn Executor>,
    pub ui: UnboundedSender<UiMsg>,
    /// Để hẹn giờ và báo hành động xong quay lại chính lõi.
    pub inputs: UnboundedSender<Input>,
    pub store: Option<Arc<Store>>,
    pub state_name: Arc<Mutex<String>>,
    pub mic_paused: Arc<AtomicBool>,
}

pub struct Core {
    cfg: CoreConfig,
    actions: Arc<Actions>,
    p: Ports,
    st: St,
    epoch: u64,
    turn: Option<Turn>,
    reply_chars: usize,
    /// Toàn bộ chữ trả lời trong lượt lớp 2 hiện tại (để xét follow-up khi kết thúc bằng `?`).
    reply_text: String,
    /// Đang chờ đọc xong để tự mở nghe nối tiếp.
    followup_pending: bool,
    /// Tạm tắt micro khi rảnh (chế độ riêng tư).
    mic_paused: bool,
    last_action: Option<RenderedAction>,
    cancel_intents: Vec<String>,
    confirm_intents: Vec<String>,
    /// Lượt hiện tại được đọc thành tiếng (gọi bằng giọng nói). Giữ cả sau khi lượt đã ghi nhật ký.
    turn_voice: bool,
    /// Đang đọc: micro chỉ dò từ đánh thức, để không nghe lại chính giọng đọc.
    speaking: bool,
    /// Số thứ tự của lần `say` gần nhất; `Finished` chỉ có tác dụng khi mang đúng số này.
    speech_seq: u64,
    /// Đã `say` từ lần `stop` gần nhất: bộ đọc có thể còn tiếng dù cờ `speaking` đã tắt.
    speech_used: bool,
    /// Đã quá giờ thu trong lúc đọc: thu khi đọc xong.
    hide_pending: bool,
    /// Câu trả lời của Claude đang chảy về, chọn câu để đọc.
    feed: Option<Feed>,
    /// Chế độ micro đã đặt lần cuối.
    audio_mode: AudioMode,
}

impl Core {
    pub fn new(cfg: CoreConfig, actions: Arc<Actions>, mut p: Ports) -> Self {
        let cancel_intents = actions.intents_with(&[B_CANCEL]);
        let confirm_intents = actions.intents_with(&[B_ALLOW, B_DENY, B_CANCEL]);
        let mic_paused = p.mic_paused.load(Ordering::Relaxed);
        let audio_mode = if mic_paused { AudioMode::Paused } else { AudioMode::WaitWake };
        p.audio.set_mode(audio_mode);
        Self {
            cfg,
            actions,
            p,
            st: St::Idle,
            epoch: 0,
            turn: None,
            reply_chars: 0,
            reply_text: String::new(),
            followup_pending: false,
            mic_paused,
            last_action: None,
            cancel_intents,
            confirm_intents,
            turn_voice: false,
            speaking: false,
            speech_seq: 0,
            speech_used: false,
            hide_pending: false,
            feed: None,
            audio_mode,
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> &'static str {
        self.st.name()
    }

    pub async fn run(mut self, mut rx: tokio::sync::mpsc::UnboundedReceiver<Input>) {
        while let Some(input) = rx.recv().await {
            self.handle(input);
        }
    }

    pub fn handle(&mut self, input: Input) {
        if !matches!(input, Input::Audio(AudioEvt::Level(_))) {
            tracing::debug!(state = self.st.name(), epoch = self.epoch, ?input, "đầu vào");
        }
        match input {
            Input::Activate => self.start_listening("manual"),
            Input::Audio(AudioEvt::Wake) => self.start_listening("wake"),
            Input::Cancel => self.cancel(false),
            Input::Respond { request_id, allow } => {
                if matches!(&self.st, St::Confirm { request_id: r, .. } if *r == request_id) {
                    self.resolve(allow);
                }
            }
            Input::SubmitText(text) => self.on_text(text),
            Input::StopSpeaking => self.on_stop_speaking(),
            Input::SetMicPaused(paused) => self.on_set_mic_paused(paused),
            Input::SetWakeEnabled(enabled) => {
                self.cfg.wake_enabled = enabled;
                self.apply_audio();
            }
            Input::SetSpeechEnabled(enabled) => {
                self.cfg.speak = enabled;
                if !enabled {
                    self.turn_voice = false;
                    self.stop_speaking();
                }
            }
            Input::SetLanguage(lang) => self.cfg.lang = lang,
            Input::Audio(AudioEvt::Level(l)) => {
                if self.st == St::Listening {
                    self.ui(UiMsg::Level(f64::from(l.clamp(0.0, 1.0))));
                }
            }
            Input::Audio(AudioEvt::Utterance { text }) => match self.st {
                St::Listening => self.on_heard(text),
                St::Confirm { .. } => self.on_confirm_text(text),
                _ if self.st.busy() => self.on_barge_text(text),
                _ => {}
            },
            Input::Audio(AudioEvt::NoSpeech) => {
                if self.st == St::Listening {
                    self.finish("no_speech");
                    self.go_idle();
                }
            }
            Input::Audio(AudioEvt::Error(e)) => {
                tracing::warn!("âm thanh lỗi: {e}");
                if self.st == St::Listening {
                    self.finish("audio_error");
                    self.show_error(format!("Micro lỗi: {e}"));
                }
            }
            Input::Agent(evt) => self.on_agent(evt),
            Input::Speech(evt) => self.on_speech(evt),
            Input::ActionDone { epoch, outcome } => {
                if epoch == self.epoch && self.st == St::Executing {
                    if outcome.ok {
                        self.finish("ok");
                        self.show_done(outcome.message.clone(), 1, self.cfg.done_hide);
                        self.speak(&outcome.message);
                    } else {
                        self.finish("action_error");
                        self.show_error(outcome.message.clone());
                        self.speak(&spoken_error(&outcome.message));
                    }
                }
            }
            Input::Timer { epoch, kind } => {
                if epoch == self.epoch {
                    self.on_timer(kind);
                }
            }
        }
    }

    // ---- các bước của một lượt ----

    fn begin_turn(&mut self, source: &'static str) {
        if self.turn.is_some() {
            self.finish("superseded");
        }
        self.stop_speaking();
        self.followup_pending = false;
        self.turn_voice = self.cfg.speak && self.p.speech.available() && (source != "text" || self.cfg.speak_typed);
        if self.turn_voice {
            self.p.speech.warm();
        }
        self.epoch += 1;
        self.reply_chars = 0;
        self.reply_text.clear();
        self.turn =
            Some(Turn { started: Instant::now(), source, transcript: None, layer: None, intent: None, score: None });
    }

    fn start_listening(&mut self, source: &'static str) {
        // Đang chờ Claude hay đang hỏi quyền thì dừng việc đó trước.
        self.abort_agent_work();
        self.begin_turn(source);
        if self.cfg.earcon && source != "text" {
            self.p.speech.earcon(islet_audio::Earcon::Wake);
        }
        self.set_state(St::Listening, vec![]);
    }

    fn start_followup_listening(&mut self) {
        self.begin_turn("followup");
        if self.cfg.earcon {
            self.p.speech.earcon(islet_audio::Earcon::Wake);
        }
        self.set_state(
            St::Listening,
            vec![("followup", UiVal::Bool(true)), ("message", UiVal::Str("Đang nghe tiếp…".into()))],
        );
    }

    fn on_stop_speaking(&mut self) {
        self.followup_pending = false;
        let was_hide_pending = self.hide_pending;
        self.stop_speaking();
        self.apply_audio();
        // Nếu đã quá giờ thu trong lúc đọc thì gia hạn để người dùng vẫn đọc được thẻ.
        if was_hide_pending && matches!(self.st, St::Done | St::Error) {
            self.arm(TimerKind::Hide, self.cfg.reply_hide_min);
        }
    }

    fn on_set_mic_paused(&mut self, paused: bool) {
        self.mic_paused = paused;
        self.p.mic_paused.store(paused, Ordering::Relaxed);
        self.apply_audio();
        self.ui(UiMsg::MicPaused(paused));
    }

    /// Câu gõ (`islet say`, D-Bus `SubmitText`). Người gõ chủ ý nên khác câu nghe lỏm lúc bận: câu huỷ thì huỷ,
    /// câu khác thì dừng việc cũ và mở lượt mới.
    fn on_text(&mut self, text: String) {
        if !self.cfg.speak_typed {
            // Gõ chữ vào lượt đang mở bằng giọng (phím tắt rồi gõ, gõ câu trả lời xác nhận): từ đây không đọc nữa.
            self.stop_speaking();
            self.turn_voice = false;
            self.apply_audio();
        }
        match self.st {
            St::Confirm { .. } => self.on_confirm_text(text),
            St::Listening => self.on_utterance(text),
            _ => {
                if self.st.busy() {
                    if self.is_cancel(&text) {
                        return self.cancel(true);
                    }
                    self.abort_agent_work();
                }
                self.begin_turn("text");
                self.on_utterance(text);
            }
        }
    }

    /// Câu nghe được lúc đang nghe. Câu chỉ gồm lời gọi là người dùng gọi lại (thường vì chưa thấy hòn đảo hiện, hoặc
    /// từ đánh thức báo trễ nên lần gọi lặp lại bị cắt thành câu): nghe tiếp, không coi là câu lệnh.
    fn on_heard(&mut self, text: String) {
        let recall = self
            .p
            .nlu
            .recognize(text.trim(), None)
            .is_some_and(|m| m.score >= self.cfg.min_score && self.actions.builtin_of(&m.intent) == Some(B_RECALL));
        if recall {
            tracing::debug!("câu chỉ gồm lời gọi, nghe tiếp");
            return self.set_state(St::Listening, vec![]);
        }
        self.on_utterance(text);
    }

    fn on_utterance(&mut self, text: String) {
        let text = text.trim().to_string();
        self.ui(UiMsg::Transcript { text: text.clone(), is_final: true });
        if let Some(t) = self.turn.as_mut() {
            t.transcript = Some(text.clone());
        }
        if text.is_empty() {
            self.finish("empty");
            return self.say_done("Không nghe rõ", 1);
        }
        let m =
            self.p.nlu.recognize(&text, None).filter(|m| m.score >= self.cfg.min_score && self.actions.has(&m.intent));
        let Some(m) = m else {
            return self.send_to_agent(text);
        };
        if self.actions.builtin_of(&m.intent) == Some(B_RECALL) {
            // Câu gõ chỉ gồm lời gọi (câu nói thì `on_heard` đã giữ lại): để agent đáp.
            return self.send_to_agent(text);
        }
        if let Some(t) = self.turn.as_mut() {
            t.layer = Some(1);
            t.intent = Some(m.intent.clone());
            t.score = Some(m.score);
        }
        match self.actions.builtin_of(&m.intent) {
            Some(B_CANCEL) => return self.cancel(true),
            Some(B_ALLOW | B_DENY) => {
                self.finish("nothing_to_confirm");
                return self.say_done("Không có gì cần xác nhận", 1);
            }
            Some(B_REPEAT) => {
                return match self.last_action.clone() {
                    Some(a) => self.execute(a),
                    None => {
                        self.finish("nothing_to_repeat");
                        self.say_done("Chưa có lệnh nào để lặp lại", 1)
                    }
                };
            }
            _ => {}
        }
        let action = match self.actions.render(&m) {
            Ok(a) => a,
            Err(e) => {
                self.finish("render_error");
                let msg = format!("{e:#}");
                self.show_error(msg.clone());
                return self.speak(&spoken_error(&msg));
            }
        };
        if let Some(q) = action.confirm.clone() {
            let st = St::Confirm {
                request_id: format!("c{}", self.epoch),
                pending: Pending::Action { action },
                message: q.clone(),
                detail: text,
            };
            self.set_state(st, vec![]);
            self.arm(TimerKind::ConfirmTimeout, self.cfg.confirm_timeout);
            if self.cfg.earcon {
                self.p.speech.earcon(islet_audio::Earcon::Confirm);
            }
            // Chỉ đọc câu hỏi, không đọc "đồng ý/huỷ": micro nghe câu trả lời ngay sau khi đọc xong.
            self.speak(&q);
            return;
        }
        self.execute(action);
    }

    fn execute(&mut self, action: RenderedAction) {
        self.last_action = Some(action.clone());
        // `title` dài, dành cho danh sách lệnh; lúc chạy hòn đảo hiện câu đã nói và icon.
        let data = vec![
            ("intent", UiVal::Str(action.intent.clone())),
            ("layer", UiVal::U32(1)),
            ("icon", UiVal::Str(icon_for(&action).into())),
        ];
        self.set_state(St::Executing, data);
        let epoch = self.epoch;
        let fut = self.p.exec.run(action);
        let tx = self.p.inputs.clone();
        tokio::spawn(async move {
            let outcome = fut.await;
            let _ = tx.send(Input::ActionDone { epoch, outcome });
        });
    }

    fn send_to_agent(&mut self, text: String) {
        if let Some(t) = self.turn.as_mut() {
            t.layer = Some(2);
        }
        if !self.cfg.agent_enabled {
            self.finish("no_match");
            return self.say_done(crate::i18n::no_match(self.cfg.lang), 2);
        }
        if !self.p.agent.available() {
            self.finish("no_agent");
            let lang = self.cfg.lang;
            self.ui(UiMsg::ReplyDelta(crate::i18n::missing_agent_body(lang).to_owned()));
            self.set_state(
                St::Done,
                vec![
                    ("layer", UiVal::U32(2)),
                    ("transcript", UiVal::Str(text)),
                    ("message", UiVal::Str(crate::i18n::missing_agent_title(lang).into())),
                    ("icon", UiVal::Str("dialog-information-symbolic".into())),
                ],
            );
            self.arm(TimerKind::Hide, self.cfg.reply_hide_min.max(Duration::from_secs(10)));
            self.speak(crate::i18n::missing_agent_tts(lang));
            return;
        }
        let label = self.p.agent.label();
        self.set_state(
            St::Grace { text: text.clone() },
            vec![
                ("transcript", UiVal::Str(text)),
                ("layer", UiVal::U32(2)),
                ("message", UiVal::Str(crate::i18n::sending_to(self.cfg.lang, &label))),
            ],
        );
        self.arm(TimerKind::AgentGrace, self.cfg.grace);
    }

    fn on_agent(&mut self, evt: AgentEvt) {
        let waiting_permission = matches!(&self.st, St::Confirm { pending: Pending::Permission { .. }, .. });
        let busy = matches!(self.st, St::Thinking | St::Answering) || waiting_permission;
        match evt {
            AgentEvt::Delta(t) if busy => {
                if self.st == St::Thinking {
                    self.set_state(St::Answering, vec![("layer", UiVal::U32(2))]);
                }
                self.reply_chars += t.chars().count();
                self.reply_text.push_str(&t);
                self.feed_speech(Some(&t));
                self.ui(UiMsg::ReplyDelta(t));
            }
            AgentEvt::Tool { name, summary } if busy && !waiting_permission => {
                let message = if summary.is_empty() { format!("Đang dùng {name}") } else { summary };
                self.update_message(message);
            }
            AgentEvt::Notice(message) if busy && !waiting_permission => self.update_message(message),
            AgentEvt::Permission { id, tool, kind, detail } => {
                if !busy {
                    // Lượt đã bị huỷ: không ai trả lời nên từ chối luôn.
                    self.p.agent.respond(id, false);
                    return;
                }
                if self.cfg.yolo.load(Ordering::Relaxed) {
                    self.p.agent.respond(id, true);
                    self.update_message(permission_running_label(&tool, &kind));
                    return;
                }
                let label = self.p.agent.label();
                let (message, clean_detail) = permission_display(&label, &tool, &kind, &detail);
                let st = St::Confirm {
                    request_id: format!("p{}-{id}", self.epoch),
                    pending: Pending::Permission { agent_id: id },
                    message,
                    detail: clean_detail,
                };
                self.set_state(st, vec![]);
                self.arm(TimerKind::ConfirmTimeout, self.cfg.permission_timeout);
                if self.cfg.earcon {
                    self.p.speech.earcon(islet_audio::Earcon::Confirm);
                }
                self.speak(&permission_spoken(&label, &tool, &kind));
            }
            AgentEvt::PermissionCancelled(id) => {
                if matches!(&self.st, St::Confirm { pending: Pending::Permission { agent_id }, .. } if *agent_id == id)
                {
                    let next = if self.reply_chars > 0 { St::Answering } else { St::Thinking };
                    self.set_state(next, vec![("layer", UiVal::U32(2))]);
                }
            }
            AgentEvt::Done { text } if busy => {
                if self.reply_chars == 0 && !text.is_empty() {
                    self.reply_chars = text.chars().count();
                    self.reply_text.push_str(&text);
                    self.feed_speech(Some(&text));
                    self.ui(UiMsg::ReplyDelta(text));
                }
                self.feed_speech(None);
                self.finish("ok");
                let want_followup = should_followup(self.cfg.followup, self.turn_voice, &self.reply_text);
                if want_followup && self.speaking {
                    self.followup_pending = true;
                    let hide = Duration::from_millis(self.reply_chars as u64 * self.cfg.reply_ms_per_char)
                        .clamp(self.cfg.reply_hide_min, self.cfg.reply_hide_max);
                    self.show_done(String::new(), 2, hide);
                } else if want_followup {
                    self.show_done(String::new(), 2, self.cfg.reply_hide_min);
                    self.start_followup_listening();
                } else {
                    let hide = Duration::from_millis(self.reply_chars as u64 * self.cfg.reply_ms_per_char)
                        .clamp(self.cfg.reply_hide_min, self.cfg.reply_hide_max);
                    self.show_done(String::new(), 2, hide);
                }
            }
            AgentEvt::Error(e) if busy => {
                self.finish("agent_error");
                self.show_error(e.clone());
                self.speak(&spoken_error(&e));
            }
            _ => {}
        }
    }

    fn on_confirm_text(&mut self, text: String) {
        self.ui(UiMsg::Transcript { text: text.clone(), is_final: true });
        let m = self.p.nlu.recognize(&text, Some(&self.confirm_intents)).filter(|m| m.score >= self.cfg.min_score);
        match m.as_ref().and_then(|m| self.actions.builtin_of(&m.intent)) {
            Some(B_ALLOW) => self.resolve(true),
            Some(B_DENY | B_CANCEL) => self.resolve(false),
            _ => {
                // Không phải đồng ý/huỷ: nhắc lại, vẫn nghe tiếp.
                let st = self.st.clone();
                self.set_state(st, vec![("message", UiVal::Str("Nói “đồng ý” hoặc “huỷ”".into()))]);
            }
        }
    }

    fn on_barge_text(&mut self, text: String) {
        if self.is_cancel(&text) {
            self.cancel(true);
        }
    }

    fn is_cancel(&self, text: &str) -> bool {
        self.p.nlu.recognize(text, Some(&self.cancel_intents)).is_some_and(|m| m.score >= self.cfg.min_score)
    }

    fn resolve(&mut self, allow: bool) {
        let St::Confirm { pending, .. } = self.st.clone() else { return };
        match pending {
            Pending::Action { action } => {
                if allow {
                    self.execute(action);
                } else {
                    self.finish("declined");
                    self.show_done("Đã huỷ".into(), 1, self.cfg.cancel_hide);
                }
            }
            Pending::Permission { agent_id } => {
                self.p.agent.respond(agent_id, allow);
                let next = if self.reply_chars > 0 { St::Answering } else { St::Thinking };
                let msg = if allow { "Đã cho phép" } else { "Đã từ chối" };
                self.set_state(next, vec![("layer", UiVal::U32(2)), ("message", UiVal::Str(msg.into()))]);
            }
        }
    }

    /// Huỷ ở mọi trạng thái. `spoken`: huỷ bằng lời thì báo "Đã huỷ" một chút; bấm Esc thì thu lại ngay.
    fn cancel(&mut self, spoken: bool) {
        // Đang idle mà vẫn có lượt: câu "huỷ" gõ vào lúc rảnh. Vẫn kết thúc lượt đó cho gọn.
        if self.st == St::Idle && self.turn.is_none() {
            return;
        }
        self.abort_agent_work();
        self.followup_pending = false;
        self.stop_speaking();
        self.finish("cancelled");
        // Epoch mới để hẹn giờ và kết quả hành động của việc vừa huỷ không còn tác dụng.
        self.epoch += 1;
        if spoken {
            self.show_done("Đã huỷ".into(), 1, self.cfg.cancel_hide);
        } else {
            self.go_idle();
        }
    }

    /// Dừng phần việc của Claude đang dở (đang chạy hoặc đang chờ trả lời quyền).
    fn abort_agent_work(&mut self) {
        match &self.st {
            St::Thinking | St::Answering => self.p.agent.interrupt(),
            St::Confirm { pending: Pending::Permission { agent_id }, .. } => {
                let id = agent_id.clone();
                self.p.agent.respond(id, false);
                self.p.agent.interrupt();
            }
            _ => {}
        }
    }

    fn on_timer(&mut self, kind: TimerKind) {
        match kind {
            TimerKind::Hide => {
                if matches!(self.st, St::Done | St::Error) {
                    if self.speaking && !self.hide_pending {
                        // Còn đang đọc: thu khi đọc xong. Hẹn thêm một lần phòng bộ đọc treo không báo xong.
                        self.hide_pending = true;
                        self.arm(TimerKind::Hide, SPEECH_MAX_WAIT);
                    } else {
                        self.go_idle();
                    }
                }
            }
            TimerKind::AgentGrace => {
                if let St::Grace { text } = self.st.clone() {
                    self.p.agent.send(text.clone());
                    self.set_state(St::Thinking, vec![("transcript", UiVal::Str(text)), ("layer", UiVal::U32(2))]);
                }
            }
            TimerKind::ConfirmTimeout => {
                let St::Confirm { pending, .. } = &self.st else { return };
                if matches!(pending, Pending::Permission { .. }) {
                    // Không ai trả lời quyền: từ chối và dừng luôn lượt Claude.
                    self.abort_agent_work();
                    self.finish("permission_timeout");
                    self.show_done("Hết giờ, đã từ chối".into(), 2, self.cfg.done_hide);
                } else {
                    self.finish("confirm_timeout");
                    self.show_done("Hết giờ, đã huỷ".into(), 1, self.cfg.cancel_hide);
                }
            }
        }
    }

    // ---- tiện ích ----

    fn update_message(&mut self, message: String) {
        let st = self.st.clone();
        self.set_state(st, vec![("layer", UiVal::U32(2)), ("message", UiVal::Str(message))]);
    }

    fn show_done(&mut self, message: String, layer: u32, hide: Duration) {
        let mut data = vec![("layer", UiVal::U32(layer))];
        if !message.is_empty() {
            data.push(("message", UiVal::Str(message)));
        }
        self.set_state(St::Done, data);
        self.arm(TimerKind::Hide, hide);
    }

    fn show_error(&mut self, message: String) {
        if self.cfg.earcon {
            self.p.speech.earcon(islet_audio::Earcon::Error);
        }
        self.set_state(
            St::Error,
            vec![("message", UiVal::Str(message)), ("icon", UiVal::Str("dialog-error-symbolic".into()))],
        );
        self.arm(TimerKind::Hide, self.cfg.done_hide * 2);
    }

    fn go_idle(&mut self) {
        self.stop_speaking();
        self.turn = None;
        self.set_state(St::Idle, vec![]);
    }

    fn set_state(&mut self, st: St, mut data: Vec<(&'static str, UiVal)>) {
        match &st {
            St::Confirm { request_id, pending, message, detail } => {
                // Mỗi lần phát (kể cả lần nhắc lại) đều đủ khoá định danh, để hòn đảo không phải đoán.
                data.retain(|(k, _)| !matches!(*k, "layer" | "intent" | "transcript"));
                match pending {
                    Pending::Action { action } => {
                        data.push(("layer", UiVal::U32(1)));
                        data.push(("intent", UiVal::Str(action.intent.clone())));
                    }
                    Pending::Permission { .. } => data.push(("layer", UiVal::U32(2))),
                }
                if let Some(t) = self.turn.as_ref().and_then(|t| t.transcript.clone()) {
                    data.push(("transcript", UiVal::Str(t)));
                }
                data.push(("request_id", UiVal::Str(request_id.clone())));
                if !data.iter().any(|(k, _)| *k == "message") {
                    data.push(("message", UiVal::Str(message.clone())));
                }
                if !detail.is_empty() {
                    data.push(("detail", UiVal::Str(detail.clone())));
                }
            }
            St::Listening | St::Executing | St::Thinking | St::Answering => {
                if let Some(t) = self.turn.as_ref().and_then(|t| t.transcript.clone())
                    && !data.iter().any(|(k, _)| *k == "transcript")
                {
                    data.push(("transcript", UiVal::Str(t)));
                }
            }
            _ => {}
        }
        // Chữ "Đang hỏi …" / "… đang trả lời" trên hòn đảo theo agent đang dùng (Claude, omp, Antigravity…).
        if matches!(st, St::Grace { .. } | St::Thinking | St::Answering) && !data.iter().any(|(k, _)| *k == "agent") {
            data.push(("agent", UiVal::Str(self.p.agent.label())));
        }
        self.st = st;
        let name = self.st.name();
        if let Ok(mut s) = self.p.state_name.lock() {
            name.clone_into(&mut s);
        }
        // Mỗi lần đổi trạng thái đều đặt lại chế độ micro (vào lại `Listen` là bắt đầu nghe câu mới).
        self.audio_mode = self.wanted_audio_mode();
        self.p.audio.set_mode(self.audio_mode);
        self.ui(UiMsg::State { state: name, data });
    }

    /// Chế độ micro theo trạng thái. Đang đọc thì chỉ dò từ đánh thức: "hey neko" vẫn ngắt được lời đọc, còn câu
    /// đang đọc không bị nhận dạng thành lệnh (nhất là "đồng ý" lúc đang hỏi lại).
    fn wanted_audio_mode(&self) -> AudioMode {
        if self.st == St::Idle && self.mic_paused {
            return AudioMode::Paused;
        }
        if !self.cfg.wake_enabled && (self.speaking || matches!(self.st, St::Idle | St::Done | St::Error)) {
            return AudioMode::Paused;
        }
        if self.speaking {
            return AudioMode::WaitWake;
        }
        match self.st {
            St::Idle | St::Done | St::Error => AudioMode::WaitWake,
            St::Listening | St::Confirm { .. } => AudioMode::Listen,
            St::Executing | St::Grace { .. } | St::Thinking | St::Answering => AudioMode::Barge,
        }
    }

    /// Đặt lại chế độ micro khi việc đọc bắt đầu hay kết thúc (chỉ khi đổi).
    fn apply_audio(&mut self) {
        let mode = self.wanted_audio_mode();
        if mode != self.audio_mode {
            self.audio_mode = mode;
            self.p.audio.set_mode(mode);
        }
    }

    // ---- đọc thành tiếng ----

    /// Đọc `text` (đã bỏ markdown) nếu lượt này được đọc.
    fn speak(&mut self, text: &str) {
        if !self.turn_voice {
            return;
        }
        let t = speech::spoken(text);
        if !t.is_empty() {
            self.say_now(&t);
        }
    }

    fn say_now(&mut self, text: &str) {
        self.speech_seq += 1;
        self.speech_used = true;
        self.p.speech.say(self.speech_seq, text);
        if !self.speaking {
            self.speaking = true;
            self.ui(UiMsg::Speaking(true));
            self.apply_audio();
        }
    }

    /// Hiện kết quả lớp 1 và đọc nó.
    fn say_done(&mut self, message: &str, layer: u32) {
        self.show_done(message.into(), layer, self.cfg.done_hide);
        self.speak(message);
    }

    /// Chữ Claude trả về: nhả câu của đoạn đầu để đọc. `None`: câu trả lời đã hết.
    fn feed_speech(&mut self, delta: Option<&str>) {
        if !self.turn_voice {
            return;
        }
        let max = self.cfg.speak_max_chars;
        let feed = self.feed.get_or_insert_with(|| Feed::new(max));
        let sentences = match delta {
            Some(d) => feed.push(d),
            None => feed.finish(),
        };
        for s in sentences {
            self.say_now(&s);
        }
    }

    fn stop_speaking(&mut self) {
        self.feed = None;
        self.hide_pending = false;
        // Cờ `speaking` có thể lệch với bộ đọc (ví dụ bộ đọc báo lỗi khi còn tiếng trong bộ đệm), nên cắt tiếng
        // khi đã `say` kể từ lần dừng trước, không chỉ khi cờ bật.
        if self.speaking || self.speech_used {
            self.p.speech.stop();
            self.speech_used = false;
        }
        if self.speaking {
            self.speaking = false;
            self.ui(UiMsg::Speaking(false));
        }
    }

    fn on_speech(&mut self, evt: SpeechEvt) {
        match evt {
            SpeechEvt::Level(l) => {
                if self.speaking {
                    self.ui(UiMsg::Level(f64::from(l.clamp(0.0, 1.0))));
                }
            }
            SpeechEvt::Finished(id) => {
                if id == self.speech_seq && self.speaking {
                    self.speaking_ended();
                }
            }
            SpeechEvt::Error(e) => {
                tracing::warn!("đọc thành tiếng lỗi: {e}");
                if self.speaking {
                    self.speaking_ended();
                }
            }
        }
    }

    fn speaking_ended(&mut self) {
        self.speaking = false;
        self.ui(UiMsg::Speaking(false));
        if std::mem::take(&mut self.followup_pending) && matches!(self.st, St::Done) {
            self.start_followup_listening();
            return;
        }
        self.apply_audio();
        if std::mem::take(&mut self.hide_pending) {
            self.arm(TimerKind::Hide, self.cfg.speak_linger);
        }
    }

    fn arm(&self, kind: TimerKind, after: Duration) {
        let epoch = self.epoch;
        let tx = self.p.inputs.clone();
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            let _ = tx.send(Input::Timer { epoch, kind });
        });
    }

    fn ui(&self, msg: UiMsg) {
        let _ = self.p.ui.send(msg);
    }

    fn finish(&mut self, outcome: &str) {
        let Some(t) = self.turn.take() else { return };
        tracing::info!(source = t.source, layer = ?t.layer, intent = ?t.intent, outcome, "xong một lượt");
        if let Some(store) = &self.p.store {
            let rec = InteractionRecord {
                source: t.source.into(),
                transcript: t.transcript,
                layer: t.layer,
                intent: t.intent,
                score: t.score,
                outcome: outcome.into(),
                latency_ms: Some(t.started.elapsed().as_millis() as u64),
            };
            if let Err(e) = store.log_interaction(&rec) {
                tracing::warn!("ghi nhật ký lỗi: {e:#}");
            }
        }
    }
}

/// Đọc xong mà bộ đọc không báo (treo, lỗi âm thanh) thì sau chừng này vẫn thu hòn đảo.
const SPEECH_MAX_WAIT: Duration = Duration::from_secs(30);

fn should_followup(mode: FollowupMode, turn_voice: bool, reply_text: &str) -> bool {
    if !turn_voice {
        return false;
    }
    match mode {
        FollowupMode::Off => false,
        FollowupMode::Always => true,
        FollowupMode::Question => reply_text.trim_end().ends_with(['?', '？']),
    }
}

/// Câu đọc khi có lỗi: lỗi ngắn, dễ hiểu thì đọc nguyên; lỗi kỹ thuật thì chỉ báo chung, chi tiết xem trên màn hình.
fn spoken_error(message: &str) -> String {
    let technical = message.contains(['`', ':', '/', '{', '(']) || message.chars().count() > 80;
    if message.trim().is_empty() || technical {
        "Không làm được, xem chi tiết trên màn hình.".into()
    } else {
        message.to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PermKind {
    Execute,
    Edit,
    Read,
    Delete,
    Move,
    Fetch,
    Search,
    Other,
}

fn permission_kind(tool: &str, kind: &str) -> PermKind {
    match kind {
        "execute" => return PermKind::Execute,
        "edit" => return PermKind::Edit,
        "read" => return PermKind::Read,
        "delete" => return PermKind::Delete,
        "move" => return PermKind::Move,
        "fetch" => return PermKind::Fetch,
        "search" => return PermKind::Search,
        _ => {}
    }
    match tool {
        "Bash" => PermKind::Execute,
        "Edit" | "Write" | "NotebookEdit" => PermKind::Edit,
        "Read" => PermKind::Read,
        "WebFetch" => PermKind::Fetch,
        "WebSearch" | "Grep" | "Glob" => PermKind::Search,
        _ => PermKind::Other,
    }
}

fn is_clean_tool_name(tool: &str) -> bool {
    !tool.is_empty()
        && tool.chars().count() <= 32
        && !tool.chars().any(|c| {
            c.is_whitespace()
                || matches!(c, '/' | '\\' | '\'' | '"' | '{' | '}' | '(' | ')' | ';' | '|' | '$' | '=' | '?' | '&')
        })
}

/// Tiêu đề và chi tiết sạch khi agent xin quyền dùng tool.
fn permission_display(label: &str, tool: &str, kind: &str, detail: &str) -> (String, String) {
    let mut tool_in_title = false;
    let title = match permission_kind(tool, kind) {
        PermKind::Execute => format!("{label} muốn chạy lệnh"),
        PermKind::Edit => format!("{label} muốn sửa tệp"),
        PermKind::Read => format!("{label} muốn đọc tệp"),
        PermKind::Delete => format!("{label} muốn xoá tệp"),
        PermKind::Move => format!("{label} muốn di chuyển tệp"),
        PermKind::Fetch => format!("{label} muốn truy cập mạng"),
        PermKind::Search => format!("{label} muốn tìm kiếm"),
        PermKind::Other if is_clean_tool_name(tool) => {
            tool_in_title = true;
            format!("{label} muốn dùng {tool}")
        }
        PermKind::Other => format!("{label} cần xác nhận"),
    };
    let clean_detail = {
        let d = detail.trim();
        if !d.is_empty() {
            d.to_owned()
        } else if !tool_in_title {
            tool.trim().to_owned()
        } else {
            String::new()
        }
    };
    (title, clean_detail)
}

/// Câu đọc gọn khi agent xin quyền: không đọc lệnh thô/URL/JSON và không chứa từ "đồng ý".
fn permission_spoken(label: &str, tool: &str, kind: &str) -> String {
    match permission_kind(tool, kind) {
        PermKind::Execute => format!("{label} xin chạy lệnh."),
        PermKind::Edit => format!("{label} xin sửa tệp."),
        PermKind::Read => format!("{label} xin đọc tệp."),
        PermKind::Delete => format!("{label} xin xoá tệp."),
        PermKind::Move => format!("{label} xin di chuyển tệp."),
        PermKind::Fetch => format!("{label} xin truy cập mạng."),
        PermKind::Search => format!("{label} xin tìm kiếm."),
        PermKind::Other if is_clean_tool_name(tool) => format!("{label} xin dùng {tool}."),
        PermKind::Other => format!("{label} cần xác nhận, xem trên màn hình."),
    }
}

/// Dòng trạng thái ngắn trên viên thuốc khi chế độ YOLO tự động cho phép tool.
fn permission_running_label(tool: &str, kind: &str) -> String {
    match permission_kind(tool, kind) {
        PermKind::Execute => "Đang chạy lệnh…".into(),
        PermKind::Edit => "Đang sửa tệp…".into(),
        PermKind::Read => "Đang đọc tệp…".into(),
        PermKind::Delete => "Đang xoá tệp…".into(),
        PermKind::Move => "Đang di chuyển tệp…".into(),
        PermKind::Fetch => "Đang truy cập mạng…".into(),
        PermKind::Search => "Đang tìm kiếm…".into(),
        PermKind::Other if is_clean_tool_name(tool) => format!("Đang dùng {tool}…"),
        PermKind::Other => "Đang thực hiện…".into(),
    }
}

/// Tên icon (theme symbolic) cho hành động đang chạy.
fn icon_for(a: &RenderedAction) -> &'static str {
    match &a.kind {
        RenderedKind::Shell { action, .. } => match action.as_str() {
            "screenshot" => "camera-photo-symbolic",
            "switch-window" | "focus-app" | "window" => "focus-windows-symbolic",
            "launch-app" | "show-apps" => "view-app-grid-symbolic",
            "workspace" | "overview" => "view-grid-symbolic",
            _ => "emblem-ok-symbolic",
        },
        RenderedKind::Builtin { name, .. } => match name.as_str() {
            "time" | "date" => "preferences-system-time-symbolic",
            "media" => "media-playback-start-symbolic",
            "help" => "help-about-symbolic",
            _ => "emblem-ok-symbolic",
        },
        RenderedKind::Exec { argv } => match argv.first().map(String::as_str) {
            Some("wpctl") => "audio-volume-high-symbolic",
            Some("systemctl" | "gnome-session-quit") => "system-shutdown-symbolic",
            Some("gdbus") => "system-lock-screen-symbolic",
            Some("nmcli") => "network-wireless-symbolic",
            Some("bluetoothctl") => "bluetooth-active-symbolic",
            Some("xdg-open") => "folder-open-symbolic",
            _ => "emblem-ok-symbolic",
        },
    }
}

/// Bản giả của các cổng, dùng trong test của lõi.
#[cfg(test)]
pub(crate) mod fakes {
    use super::*;

    #[derive(Default, Clone)]
    pub struct Log(pub Arc<Mutex<Vec<String>>>);
    impl Log {
        pub fn push(&self, s: String) {
            self.0.lock().unwrap().push(s);
        }
        pub fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
    }

    pub struct FakeAudio(pub Log);
    impl AudioPort for FakeAudio {
        fn set_mode(&mut self, mode: AudioMode) {
            self.0.push(format!("audio:{mode:?}"));
        }
    }

    pub struct FakeAgent {
        pub log: Log,
        pub available: bool,
        pub label: &'static str,
    }
    impl AgentPort for FakeAgent {
        fn available(&self) -> bool {
            self.available
        }
        fn label(&self) -> String {
            self.label.into()
        }
        fn send(&mut self, text: String) {
            self.log.push(format!("agent:send:{text}"));
        }
        fn respond(&mut self, id: String, allow: bool) {
            self.log.push(format!("agent:respond:{id}:{allow}"));
        }
        fn interrupt(&mut self) {
            self.log.push("agent:interrupt".into());
        }
    }

    /// Một dòng bảng: (câu, intent, các slot (tên, giá trị)).
    pub type Row = (&'static str, &'static str, Vec<(&'static str, &'static str)>);

    /// Khớp đúng nguyên câu theo bảng.
    pub struct TableNlu(pub Vec<Row>);
    impl NluPort for TableNlu {
        fn recognize(&self, text: &str, only: Option<&[String]>) -> Option<Match> {
            self.0.iter().find(|(t, intent, _)| *t == text && only.is_none_or(|o| o.iter().any(|i| i == intent))).map(
                |(_, intent, slots)| Match {
                    intent: intent.to_string(),
                    score: 1.0,
                    slots: slots
                        .iter()
                        .map(|(k, v)| {
                            (k.to_string(), islet_nlu::SlotValue { value: v.to_string(), text: v.to_string() })
                        })
                        .collect(),
                    template: String::new(),
                },
            )
        }
    }

    pub struct FakeSpeech(pub Log, pub bool);
    impl SpeechPort for FakeSpeech {
        fn available(&self) -> bool {
            self.1
        }
        fn say(&mut self, id: u64, text: &str) {
            self.0.push(format!("speech:say:{id}:{text}"));
        }
        fn stop(&mut self) {
            self.0.push("speech:stop".into());
        }
        fn earcon(&mut self, kind: islet_audio::Earcon) {
            self.0.push(format!("speech:earcon:{kind:?}"));
        }
    }

    pub struct FakeExec(pub Log);
    impl Executor for FakeExec {
        fn run(&self, action: RenderedAction) -> crate::actions::BoxFuture<Outcome> {
            self.0.push(format!("exec:{:?}", action.kind));
            Box::pin(async { Outcome::ok("Xong") })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fakes::*;
    use super::*;
    use tokio::sync::mpsc;

    const ACTIONS: &str = r#"
Screenshot: { shell: screenshot, args: { mode: "{mode}" } }
PowerOff: { exec: [systemctl, poweroff], confirm: "Tắt máy nhé?" }
Cancel: { builtin: cancel }
Yes: { builtin: allow }
No: { builtin: deny }
Again: { builtin: repeat }
Recall: { builtin: recall }
"#;

    struct H {
        core: Core,
        log: Log,
        ui: mpsc::UnboundedReceiver<UiMsg>,
        inputs: mpsc::UnboundedReceiver<Input>,
    }

    impl H {
        fn new(agent_ok: bool) -> Self {
            Self::build(agent_ok, false, "Claude")
        }

        /// Có bộ đọc thành tiếng.
        fn speaking() -> Self {
            Self::build(true, true, "Claude")
        }

        fn build(agent_ok: bool, speak: bool, label: &'static str) -> Self {
            let log = Log::default();
            let (ui_tx, ui) = mpsc::unbounded_channel();
            let (in_tx, inputs) = mpsc::unbounded_channel();
            let nlu = TableNlu(vec![
                ("chụp màn hình", "Screenshot", vec![("mode", "screen")]),
                ("tắt máy", "PowerOff", vec![]),
                ("huỷ", "Cancel", vec![]),
                ("đồng ý", "Yes", vec![]),
                ("không", "No", vec![]),
                ("lặp lại", "Again", vec![]),
                ("hay neco", "Recall", vec![]),
            ]);
            let cfg = CoreConfig {
                min_score: 0.75,
                agent_enabled: true,
                grace: Duration::from_millis(5),
                permission_timeout: Duration::from_millis(50),
                confirm_timeout: Duration::from_millis(50),
                done_hide: Duration::from_millis(5),
                cancel_hide: Duration::from_millis(5),
                reply_hide_min: Duration::from_millis(5),
                reply_hide_max: Duration::from_millis(10),
                reply_ms_per_char: 1,
                speak,
                speak_typed: false,
                speak_max_chars: 300,
                speak_linger: Duration::from_millis(5),
                earcon: false,
                followup: FollowupMode::Question,
                yolo: Arc::new(AtomicBool::new(false)),
                wake_enabled: true,
                lang: crate::i18n::Lang::Vi,
            };
            let ports = Ports {
                audio: Box::new(FakeAudio(log.clone())),
                agent: Box::new(FakeAgent { log: log.clone(), available: agent_ok, label }),
                speech: Box::new(FakeSpeech(log.clone(), speak)),
                nlu: Arc::new(nlu),
                exec: Arc::new(FakeExec(log.clone())),
                ui: ui_tx,
                inputs: in_tx,
                store: Some(Arc::new(Store::open_in_memory().unwrap())),
                state_name: Arc::new(Mutex::new("idle".into())),
                mic_paused: Arc::new(AtomicBool::new(false)),
            };
            let core = Core::new(cfg, Arc::new(Actions::from_yaml(ACTIONS).unwrap()), ports);
            log.take();
            Self { core, log, ui, inputs }
        }

        fn say(&mut self, text: &str) {
            self.core.handle(Input::Audio(AudioEvt::Utterance { text: text.into() }));
        }

        fn take_ui(&mut self) -> Vec<UiMsg> {
            let mut out = Vec::new();
            while let Ok(msg) = self.ui.try_recv() {
                out.push(msg);
            }
            out
        }

        /// Chạy các input nội bộ (hẹn giờ, hành động xong) cho tới khi hết trong `ms`.
        async fn pump(&mut self, ms: u64) {
            let deadline = tokio::time::Instant::now() + Duration::from_millis(ms);
            while let Ok(Some(i)) = tokio::time::timeout_at(deadline, self.inputs.recv()).await {
                self.core.handle(i);
            }
        }

        /// Bộ đọc báo đã đọc xong lần `say` gần nhất.
        fn speech_done(&mut self) {
            let id = self.core.speech_seq;
            self.core.handle(Input::Speech(SpeechEvt::Finished(id)));
        }

        /// Các dòng log bắt đầu bằng `prefix`.
        fn logged(&self, prefix: &str) -> Vec<String> {
            self.log.0.lock().unwrap().iter().filter(|l| l.starts_with(prefix)).cloned().collect()
        }

        fn last_audio(&self) -> Option<String> {
            self.logged("audio:").last().cloned()
        }

        fn states(&mut self) -> Vec<String> {
            let mut v = vec![];
            while let Ok(m) = self.ui.try_recv() {
                if let UiMsg::State { state, .. } = m {
                    v.push(state.to_string());
                }
            }
            v
        }
    }

    #[tokio::test]
    async fn voice_turn_reads_the_result_and_hides_after_reading() {
        let mut h = H::speaking();
        h.core.handle(Input::Audio(AudioEvt::Wake));
        h.say("chụp màn hình");
        h.pump(40).await;
        // Giờ thu đã qua nhưng còn đang đọc: chưa thu, micro chỉ dò từ đánh thức.
        assert_eq!(h.core.state(), "done");
        assert_eq!(h.logged("speech:"), [format!("speech:say:{}:Xong", h.core.speech_seq)]);
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
        h.speech_done();
        h.pump(40).await;
        assert_eq!(h.core.state(), "idle");
        let ui: Vec<UiMsg> = std::iter::from_fn(|| h.ui.try_recv().ok()).collect();
        assert!(ui.contains(&UiMsg::Speaking(true)) && ui.contains(&UiMsg::Speaking(false)), "{ui:?}");
    }

    #[tokio::test]
    async fn typed_turn_is_not_read() {
        let mut h = H::speaking();
        h.core.handle(Input::SubmitText("chụp màn hình".into()));
        h.pump(40).await;
        assert_eq!(h.core.state(), "idle");
        assert!(h.logged("speech:say").is_empty());
    }

    #[tokio::test]
    async fn typing_into_an_open_voice_turn_is_not_read() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.core.handle(Input::SubmitText("tắt máy".into()));
        assert_eq!(h.core.state(), "confirm");
        assert!(h.logged("speech:say").is_empty());
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
    }

    #[tokio::test]
    async fn heard_wake_call_keeps_listening() {
        let mut h = H::new(true);
        h.core.handle(Input::Audio(AudioEvt::Wake));
        h.log.take();
        // Engine tự về WaitWake sau mỗi câu; lõi phải bật nghe lại.
        h.say("hay neco");
        h.pump(20).await;
        assert_eq!(h.core.state(), "listening");
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
        assert!(h.logged("agent:").is_empty(), "{:?}", h.logged("agent:"));
        let ui: Vec<UiMsg> = std::iter::from_fn(|| h.ui.try_recv().ok()).collect();
        assert!(!ui.iter().any(|m| matches!(m, UiMsg::Transcript { .. })), "{ui:?}");
        // Câu lệnh nói sau đó chạy bình thường.
        h.say("chụp màn hình");
        h.pump(20).await;
        assert!(!h.logged("exec:").is_empty(), "{:?}", h.log.take());
    }

    #[tokio::test]
    async fn typed_wake_call_is_not_a_recall() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("hay neco".into()));
        h.pump(20).await;
        assert!(h.logged("agent:send").iter().any(|l| l.ends_with("hay neco")), "{:?}", h.log.take());
    }

    #[tokio::test]
    async fn confirm_listens_only_after_the_question_is_read() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        assert_eq!(h.core.state(), "confirm");
        assert_eq!(h.logged("speech:say"), [format!("speech:say:{}:Tắt máy nhé?", h.core.speech_seq)]);
        // Trong lúc đọc câu hỏi micro không nghe câu trả lời, để không tự nghe thấy chính mình.
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
        h.speech_done();
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
        h.say("không");
        h.pump(20).await;
        assert!(h.logged("exec:").is_empty());
    }

    #[tokio::test]
    async fn cancel_and_wake_word_cut_the_reading() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        h.core.handle(Input::Cancel);
        assert_eq!(h.logged("speech:stop").len(), 1);
        assert_eq!(h.core.state(), "idle");

        h.core.handle(Input::Activate);
        h.say("tắt máy");
        h.core.handle(Input::Audio(AudioEvt::Wake));
        assert_eq!(h.logged("speech:stop").len(), 2);
        assert_eq!(h.core.state(), "listening");
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
    }

    #[tokio::test]
    async fn agent_reply_reads_the_first_paragraph_sentence_by_sentence() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("viết một bài thơ");
        h.pump(20).await;
        assert_eq!(h.core.state(), "thinking");
        h.core.handle(Input::Agent(AgentEvt::Delta("Đây là **bài thơ**. Nó".into())));
        let id = h.core.speech_seq;
        assert_eq!(h.logged("speech:say"), [format!("speech:say:{id}:Đây là bài thơ.")]);
        // Đang đọc thì không nghe chen "huỷ" bằng ASR (chỉ còn từ đánh thức).
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
        h.core.handle(Input::Agent(AgentEvt::Delta(" ngắn thôi.\n\n## Bài thơ\nTrăng sáng.".into())));
        h.core.handle(Input::Agent(AgentEvt::Done { text: String::new() }));
        assert_eq!(
            h.logged("speech:say"),
            [format!("speech:say:{id}:Đây là bài thơ."), format!("speech:say:{}:Nó ngắn thôi.", id + 1)]
        );
        h.speech_done();
        h.pump(40).await;
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn speech_without_a_finish_still_hides_eventually() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("chụp màn hình");
        h.pump(40).await;
        assert_eq!(h.core.state(), "done");
        // Giả bộ đọc treo: hẹn giờ dự phòng thu hòn đảo và cắt tiếng.
        h.core.handle(Input::Timer { epoch: h.core.epoch, kind: TimerKind::Hide });
        assert_eq!(h.core.state(), "idle");
        assert_eq!(h.logged("speech:stop").len(), 1);
    }

    #[tokio::test]
    async fn stale_finish_from_an_old_turn_is_ignored() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        let old = h.core.speech_seq;
        h.core.handle(Input::Audio(AudioEvt::Wake));
        h.say("tắt máy");
        h.core.handle(Input::Speech(SpeechEvt::Finished(old)));
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
    }

    #[tokio::test]
    async fn finish_of_an_earlier_sentence_does_not_end_a_later_one() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("viết một bài thơ");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Delta("Câu một. ".into())));
        let first = h.core.speech_seq;
        h.core.handle(Input::Agent(AgentEvt::Delta("Câu hai. ".into())));
        // Báo xong của câu A đến sau khi câu B đã vào hàng đọc: vẫn còn đang đọc, micro chỉ dò từ đánh thức.
        h.core.handle(Input::Speech(SpeechEvt::Finished(first)));
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
        // Báo xong của câu B mới hết đọc; micro về chế độ của trạng thái (đang trả lời: chen ngang).
        h.speech_done();
        assert_eq!(h.last_audio().as_deref(), Some("audio:Barge"));
    }

    #[tokio::test]
    async fn stop_cuts_sound_even_when_the_speaking_flag_is_off() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        assert_eq!(h.core.state(), "confirm");
        // Bộ đọc báo lỗi: lõi tắt cờ đọc, nhưng bộ đọc có thể còn tiếng trong bộ đệm.
        h.core.handle(Input::Speech(SpeechEvt::Error("lỗi".into())));
        h.core.handle(Input::Cancel);
        assert_eq!(h.logged("speech:stop").len(), 1);
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn layer1_command_runs_and_hides() {
        let mut h = H::new(true);
        h.core.handle(Input::Audio(AudioEvt::Wake));
        h.say("chụp màn hình");
        h.pump(40).await;
        assert_eq!(h.states(), ["listening", "executing", "done", "idle"]);
        let log = h.log.take();
        assert!(log.iter().any(|l| l.starts_with("exec:Shell") && l.contains("screen")), "{log:?}");
    }

    #[tokio::test]
    async fn unmatched_goes_to_claude_after_grace() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("viết một bài thơ");
        assert_eq!(h.core.state(), "thinking");
        h.pump(20).await;
        assert!(h.log.take().contains(&"agent:send:viết một bài thơ".to_string()));
        h.core.handle(Input::Agent(AgentEvt::Delta("Mây".into())));
        assert_eq!(h.core.state(), "answering");
        h.core.handle(Input::Agent(AgentEvt::Done { text: "Mây".into() }));
        h.pump(30).await;
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn cancel_during_grace_never_sends() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("viết một bài thơ");
        h.core.handle(Input::Cancel);
        h.pump(20).await;
        assert!(!h.log.take().iter().any(|l| l.starts_with("agent:send")));
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn new_question_after_grace_cancel_is_sent() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("viết một bài thơ".into()));
        h.core.handle(Input::Cancel);
        h.core.handle(Input::SubmitText("kể chuyện cười".into()));
        h.pump(30).await;
        let log = h.log.take();
        assert!(log.contains(&"agent:send:kể chuyện cười".to_string()), "{log:?}");
        assert!(!log.iter().any(|l| l.contains("bài thơ")), "{log:?}");
    }

    #[tokio::test]
    async fn typed_text_while_answering_replaces_the_turn() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("kể chuyện".into()));
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Delta("Ngày xưa".into())));
        h.log.take();
        h.core.handle(Input::SubmitText("chụp màn hình".into()));
        h.pump(20).await;
        let log = h.log.take();
        assert!(log.contains(&"agent:interrupt".to_string()), "{log:?}");
        assert!(log.iter().any(|l| l.starts_with("exec:Shell")), "{log:?}");
    }

    #[tokio::test]
    async fn typed_cancel_while_thinking_cancels() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("kể chuyện".into()));
        h.pump(20).await;
        h.log.take();
        h.core.handle(Input::SubmitText("huỷ".into()));
        assert!(h.log.take().contains(&"agent:interrupt".to_string()));
        assert_eq!(h.core.state(), "done");
    }

    #[tokio::test]
    async fn typed_cancel_while_idle_closes_the_turn() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("huỷ".into()));
        assert_eq!(h.states(), ["done"]);
        assert!(h.core.turn.is_none());
        h.pump(20).await;
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn confirm_data_is_complete_on_every_emit() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        h.say("cái gì");
        let confirms: Vec<Vec<&str>> = std::iter::from_fn(|| h.ui.try_recv().ok())
            .filter_map(|m| match m {
                UiMsg::State { state: "confirm", data } => Some(data.iter().map(|(k, _)| *k).collect()),
                _ => None,
            })
            .collect();
        assert_eq!(confirms.len(), 2);
        for keys in confirms {
            for k in ["layer", "intent", "transcript", "request_id", "message", "detail"] {
                assert!(keys.contains(&k), "thiếu {k} trong {keys:?}");
            }
        }
    }

    #[tokio::test]
    async fn spoken_cancel_interrupts_claude() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("giải thích lượng tử");
        h.pump(20).await;
        h.say("huỷ");
        assert!(h.log.take().contains(&"agent:interrupt".to_string()));
        h.pump(20).await;
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn speech_while_busy_only_cancels() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("giải thích lượng tử");
        h.pump(20).await;
        h.log.take();
        h.say("chụp màn hình");
        assert_eq!(h.core.state(), "thinking");
        assert!(h.log.take().iter().all(|l| !l.starts_with("exec") && l != "agent:interrupt"));
    }

    #[tokio::test]
    async fn confirm_yes_runs_no_declines_timeout_declines() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        assert_eq!(h.core.state(), "confirm");
        h.say("cái gì");
        assert_eq!(h.core.state(), "confirm");
        h.say("đồng ý");
        h.pump(20).await;
        assert!(h.log.take().iter().any(|l| l.contains("poweroff")));

        h.core.handle(Input::Activate);
        h.say("tắt máy");
        h.say("không");
        h.pump(20).await;
        assert!(!h.log.take().iter().any(|l| l.contains("poweroff")));

        h.core.handle(Input::Activate);
        h.say("tắt máy");
        h.pump(120).await;
        assert!(!h.log.take().iter().any(|l| l.contains("poweroff")));
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn dbus_respond_needs_matching_id() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("tắt máy");
        h.core.handle(Input::Respond { request_id: "wrong".into(), allow: true });
        assert_eq!(h.core.state(), "confirm");
        let id = format!("c{}", h.core.epoch);
        h.core.handle(Input::Respond { request_id: id, allow: true });
        assert_eq!(h.core.state(), "executing");
    }

    #[tokio::test]
    async fn permission_request_roundtrip_and_cancel_denies() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("dọn thư mục tải về");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t1".into(),
            tool: "Bash".into(),
            kind: String::new(),
            detail: "rm".into(),
        }));
        assert_eq!(h.core.state(), "confirm");
        h.say("đồng ý");
        assert!(h.log.take().contains(&"agent:respond:t1:true".to_string()));
        assert_eq!(h.core.state(), "thinking");
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t2".into(),
            tool: "Bash".into(),
            kind: String::new(),
            detail: "rm".into(),
        }));
        h.core.handle(Input::Cancel);
        let log = h.log.take();
        assert!(log.contains(&"agent:respond:t2:false".to_string()) && log.contains(&"agent:interrupt".to_string()));
        // Quyền đến khi lượt đã huỷ thì tự từ chối.
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t3".into(),
            tool: "Bash".into(),
            kind: String::new(),
            detail: String::new(),
        }));
        assert!(h.log.take().contains(&"agent:respond:t3:false".to_string()));
    }

    #[tokio::test]
    async fn waiting_states_carry_agent_label() {
        let mut h = H::build(true, false, "omp");
        h.core.handle(Input::Activate);
        h.say("dọn thư mục tải về");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Delta("Đã dọn.".into())));
        let agents: Vec<(&str, Option<UiVal>)> = std::iter::from_fn(|| h.ui.try_recv().ok())
            .filter_map(|m| match m {
                UiMsg::State { state, data } if matches!(state, "thinking" | "answering") => {
                    Some((state, data.iter().find(|(k, _)| *k == "agent").map(|(_, v)| v.clone())))
                }
                _ => None,
            })
            .collect();
        assert!(agents.iter().any(|(s, _)| *s == "thinking"), "{agents:?}");
        assert!(agents.iter().any(|(s, _)| *s == "answering"), "{agents:?}");
        assert!(agents.iter().all(|(_, a)| *a == Some(UiVal::Str("omp".into()))), "{agents:?}");
    }

    #[tokio::test]
    async fn permission_message_uses_agent_label() {
        let mut h = H::build(true, true, "omp");
        h.core.handle(Input::Activate);
        h.say("dọn thư mục tải về");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t1".into(),
            tool: "Bash".into(),
            kind: String::new(),
            detail: String::new(),
        }));
        assert_eq!(h.core.state(), "confirm");
        let confirm = std::iter::from_fn(|| h.ui.try_recv().ok())
            .find_map(|m| match m {
                UiMsg::State { state: "confirm", data } => Some(data),
                _ => None,
            })
            .unwrap();
        let message = confirm.iter().find(|(k, _)| *k == "message").map(|(_, v)| v.clone()).unwrap();
        assert_eq!(message, UiVal::Str("omp muốn chạy lệnh".into()));
        assert!(
            h.logged("speech:say").iter().any(|l| l.ends_with(":omp xin chạy lệnh.")),
            "{:?}",
            h.logged("speech:say")
        );
    }

    #[tokio::test]
    async fn acp_raw_command_permission_uses_clean_title_and_tts() {
        let mut h = H::build(true, true, "omp");
        h.core.handle(Input::Activate);
        h.say("thời tiết hôm nay");
        h.pump(20).await;
        let cmd = "curl -s --max-time 12 'https://wttr.in/?format=%l:+%c+%t' ; echo";
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t1".into(),
            tool: cmd.into(),
            kind: "execute".into(),
            detail: cmd.into(),
        }));
        assert_eq!(h.core.state(), "confirm");
        let confirm = std::iter::from_fn(|| h.ui.try_recv().ok())
            .find_map(|m| match m {
                UiMsg::State { state: "confirm", data } => Some(data),
                _ => None,
            })
            .unwrap();
        let message = confirm.iter().find(|(k, _)| *k == "message").map(|(_, v)| v.clone()).unwrap();
        let detail = confirm.iter().find(|(k, _)| *k == "detail").map(|(_, v)| v.clone()).unwrap();
        assert_eq!(message, UiVal::Str("omp muốn chạy lệnh".into()));
        assert_eq!(detail, UiVal::Str(cmd.into()));
        assert!(
            h.logged("speech:say").iter().any(|l| l.ends_with(":omp xin chạy lệnh.")),
            "{:?}",
            h.logged("speech:say")
        );
    }

    #[tokio::test]
    async fn yolo_auto_approves_agent_permission_without_prompt_or_tts() {
        let mut h = H::build(true, true, "omp");
        h.core.cfg.yolo.store(true, Ordering::Relaxed);
        h.core.handle(Input::Activate);
        h.say("thời tiết hôm nay");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t1".into(),
            tool: "curl -s 'https://wttr.in'".into(),
            kind: "execute".into(),
            detail: "curl -s 'https://wttr.in'".into(),
        }));
        assert_eq!(h.core.state(), "thinking");
        assert!(h.logged("agent:respond").contains(&"agent:respond:t1:true".to_string()));
        assert!(h.logged("speech:say").is_empty(), "{:?}", h.logged("speech:say"));
        h.core.handle(Input::Agent(AgentEvt::Delta("Trời mát.".into())));
        h.core.handle(Input::Agent(AgentEvt::Done { text: String::new() }));
        assert_eq!(h.core.state(), "done");

        // Tắt YOLO -> hỏi xác nhận lại như cũ.
        h.core.cfg.yolo.store(false, Ordering::Relaxed);
        h.core.handle(Input::Activate);
        h.say("thời tiết hôm nay");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t2".into(),
            tool: "Bash".into(),
            kind: "execute".into(),
            detail: "ls".into(),
        }));
        assert_eq!(h.core.state(), "confirm");
    }

    #[tokio::test]
    async fn permission_timeout_denies_and_interrupts() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("xoá file tạm".into()));
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t1".into(),
            tool: "Bash".into(),
            kind: String::new(),
            detail: String::new(),
        }));
        h.log.take();
        h.pump(120).await;
        let log = h.log.take();
        assert!(
            log.contains(&"agent:respond:t1:false".to_string()) && log.contains(&"agent:interrupt".to_string()),
            "{log:?}"
        );
        assert_eq!(h.core.state(), "idle");
    }

    #[tokio::test]
    async fn permission_cancelled_by_claude_returns_to_thinking() {
        let mut h = H::new(true);
        h.core.handle(Input::SubmitText("xoá file tạm".into()));
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Permission {
            id: "t1".into(),
            tool: "Bash".into(),
            kind: String::new(),
            detail: String::new(),
        }));
        h.core.handle(Input::Agent(AgentEvt::PermissionCancelled("t1".into())));
        assert_eq!(h.core.state(), "thinking");
    }

    #[tokio::test]
    async fn wake_during_answer_interrupts_and_listens() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("kể chuyện");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Delta("Ngày xưa".into())));
        h.core.handle(Input::Audio(AudioEvt::Wake));
        assert!(h.log.take().contains(&"agent:interrupt".to_string()));
        assert_eq!(h.core.state(), "listening");
        // Chữ đến muộn của lượt cũ không làm đổi trạng thái.
        h.core.handle(Input::Agent(AgentEvt::Delta("muộn".into())));
        assert_eq!(h.core.state(), "listening");
    }

    #[tokio::test]
    async fn no_agent_means_short_notice() {
        let mut h = H::new(false);
        h.core.cfg.agent_enabled = false;
        h.core.handle(Input::Activate);
        h.say("viết thơ");
        assert_eq!(h.core.state(), "done");
        let msgs = h.take_ui();
        assert!(msgs.iter().any(|m| matches!(m, UiMsg::State { data, .. } if data.iter().any(|(k, v)| *k == "message" && matches!(v, UiVal::Str(s) if s == "Chưa có lệnh này")))));
    }

    #[tokio::test]
    async fn missing_cli_agent_guides_user_to_install() {
        let mut h = H::new(false);
        h.core.handle(Input::Activate);
        h.say("viết thơ");
        assert_eq!(h.core.state(), "done");
        let msgs = h.take_ui();
        assert!(msgs.iter().any(|m| matches!(m, UiMsg::ReplyDelta(t) if t.contains("Claude Code") && t.contains("omp") && t.contains("Antigravity"))), "{msgs:?}");
        assert!(msgs.iter().any(|m| matches!(m, UiMsg::State { data, .. } if data.iter().any(|(k, v)| *k == "message" && matches!(v, UiVal::Str(s) if s == "Chưa cài trợ lý CLI lớp 2")))));
    }

    #[tokio::test]
    async fn wake_disabled_pauses_mic_when_idle_but_allows_hotkey() {
        let mut h = H::new(true);
        h.core.handle(Input::SetWakeEnabled(false));
        assert_eq!(h.last_audio().as_deref(), Some("audio:Paused"));
        h.core.handle(Input::Activate);
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
    }

    #[tokio::test]
    async fn speech_disabled_stops_and_mutes_tts() {
        let mut h = H::speaking();
        h.core.handle(Input::SetSpeechEnabled(false));
        h.core.handle(Input::Activate);
        h.say("chụp màn hình");
        h.pump(20).await;
        assert!(h.logged("speech:say").is_empty());
    }

    #[tokio::test]
    async fn english_locale_translates_missing_agent_notice() {
        let mut h = H::new(false);
        h.core.handle(Input::SetLanguage(crate::i18n::Lang::En));
        h.core.handle(Input::Activate);
        h.say("write a poem");
        let msgs = h.take_ui();
        assert!(
            msgs.iter().any(|m| matches!(m, UiMsg::ReplyDelta(t) if t.contains("Settings → Assistant"))),
            "{msgs:?}"
        );
    }

    #[tokio::test]
    async fn repeat_runs_last_action() {
        let mut h = H::new(true);
        h.core.handle(Input::Activate);
        h.say("chụp màn hình");
        h.pump(20).await;
        h.log.take();
        h.core.handle(Input::Activate);
        h.say("lặp lại");
        h.pump(20).await;
        assert!(h.log.take().iter().any(|l| l.starts_with("exec:Shell")));
    }

    #[tokio::test]
    async fn level_only_while_listening_and_audio_modes_follow_state() {
        let mut h = H::new(true);
        h.core.handle(Input::Audio(AudioEvt::Level(0.5)));
        h.core.handle(Input::Activate);
        h.core.handle(Input::Audio(AudioEvt::Level(0.5)));
        let levels = std::iter::from_fn(|| h.ui.try_recv().ok()).filter(|m| matches!(m, UiMsg::Level(_))).count();
        assert_eq!(levels, 1);
        assert_eq!(h.log.take(), ["audio:Listen"]);
        h.core.handle(Input::Audio(AudioEvt::NoSpeech));
        assert_eq!(h.log.take(), ["audio:WaitWake"]);
    }

    #[tokio::test]
    async fn stop_speaking_silences_tts_but_keeps_card_open() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("viết câu chào");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Delta("Chào bạn. Hôm nay trời mát.".into())));
        h.core.handle(Input::Agent(AgentEvt::Done { text: String::new() }));
        assert_eq!(h.core.state(), "done");
        assert!(h.core.speaking);
        h.core.handle(Input::StopSpeaking);
        assert!(!h.core.speaking);
        assert_eq!(h.core.state(), "done");
        assert_eq!(h.logged("speech:stop").len(), 1);
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
    }

    #[tokio::test]
    async fn mic_paused_uses_paused_audio_mode_when_idle() {
        let mut h = H::new(true);
        h.core.handle(Input::SetMicPaused(true));
        assert_eq!(h.last_audio().as_deref(), Some("audio:Paused"));
        assert!(h.core.p.mic_paused.load(Ordering::Relaxed));
        // Vẫn gọi thủ công được; xong lượt thì quay lại Paused.
        h.core.handle(Input::Activate);
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
        h.core.handle(Input::Audio(AudioEvt::NoSpeech));
        assert_eq!(h.last_audio().as_deref(), Some("audio:Paused"));
        h.core.handle(Input::SetMicPaused(false));
        assert_eq!(h.last_audio().as_deref(), Some("audio:WaitWake"));
    }

    #[tokio::test]
    async fn followup_question_reopens_listening_after_speech_finishes() {
        let mut h = H::speaking();
        h.core.handle(Input::Activate);
        h.say("hôm nay có gì");
        h.pump(20).await;
        h.core.handle(Input::Agent(AgentEvt::Delta("Có ba việc. Bạn muốn xem chi tiết không?".into())));
        h.core.handle(Input::Agent(AgentEvt::Done { text: String::new() }));
        assert_eq!(h.core.state(), "done");
        // Đọc xong câu hỏi thì tự chuyển sang nghe tiếp với cờ followup = true.
        h.speech_done();
        assert_eq!(h.core.state(), "listening");
        assert_eq!(h.last_audio().as_deref(), Some("audio:Listen"));
        let followup = std::iter::from_fn(|| h.ui.try_recv().ok()).any(|m| {
            matches!(
                m,
                UiMsg::State { state: "listening", data }
                    if data.iter().any(|(k, v)| *k == "followup" && *v == UiVal::Bool(true))
            )
        });
        assert!(followup, "thiếu cờ followup trong StateChanged(listening)");
    }

    #[tokio::test]
    async fn earcon_fires_on_wake_confirm_and_error() {
        let mut h = H::speaking();
        h.core.cfg.earcon = true;
        h.core.handle(Input::Audio(AudioEvt::Wake));
        h.say("tắt máy");
        assert_eq!(h.core.state(), "confirm");
        h.core.handle(Input::Cancel);
        h.core.handle(Input::Activate);
        h.core.handle(Input::Audio(AudioEvt::Error("mất micro".into())));
        assert_eq!(
            h.logged("speech:earcon:"),
            ["speech:earcon:Wake", "speech:earcon:Confirm", "speech:earcon:Wake", "speech:earcon:Error"]
        );
    }
}
