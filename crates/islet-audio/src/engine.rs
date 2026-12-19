//! Engine âm thanh: một luồng riêng nhận âm thanh, chạy KWS / VAD / ASR theo chế độ và phát sự kiện.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, bounded, select, unbounded};

use std::path::{Path, PathBuf};

use crate::asr::Transcriber;
use crate::config::{AsrConfig, AsrMode, AudioConfig, OnlineAsrProvider, WakeConfig};
use crate::keywords::label;
use crate::level::LevelMeter;
use crate::online_asr::{ElevenLabsAsr, GroqAsr};
use crate::probe::WakeProbe;
use crate::source::{Chunk, Input, Mic, mic_channel, spawn_file};
use crate::vad::{Endpointer, GateChange, SpeechGate, VadEvent};
use crate::voice::{EnrollStep, Enrollment, VoiceSpotter};
use crate::wake::{WakeDetector, WakeHit};
use crate::{AudioError, SAMPLE_RATE};

/// Chế độ của engine. Engine tự chuyển `WaitWake -> Listen` khi nghe từ đánh thức và `Listen -> WaitWake`
/// khi xong một câu hoặc hết giờ; mọi lần đổi đều phát `AudioEvent::ModeChanged`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Không xử lý gì; với micro thì dừng luồng thu.
    Paused,
    /// Chỉ dò từ đánh thức.
    WaitWake,
    /// Nghe một câu: VAD cắt, ASR nhận dạng, phát mức âm.
    Listen,
    /// Nghe chen ngang trong lúc làm việc khác (Claude đang trả lời): mọi câu nói được nhận dạng và gửi lên
    /// để daemon xét có phải câu huỷ không. Vẫn dò từ đánh thức.
    Barge,
}

/// Một câu đã nhận dạng.
#[derive(Clone, Debug, PartialEq)]
pub struct Utterance {
    /// Chữ thường, có dấu. Có thể rỗng nếu chỉ là tiếng ồn.
    pub text: String,
    /// Chế độ lúc nghe câu này (`Listen` hoặc `Barge`).
    pub mode: Mode,
    pub audio_ms: u32,
    pub decode_ms: u32,
}

/// Sự kiện của chế độ nghe thử từ đánh thức.
#[derive(Clone, Debug, PartialEq)]
pub enum WakeTestEvent {
    /// Model KWS giải mã như bộ nhận dạng thường: chữ đổi trong lúc nói, rồi lần cuối khi hết câu.
    Heard { text: String, tokens: String, is_final: bool },
    /// Bắt được từ đánh thức: nhãn KWS (`HEY_NEKO`) và cách viết gốc (`HEY NEKO`). Với mẫu giọng: nhãn
    /// [`crate::VOICE_KEYWORD`], cách viết rỗng.
    Hit { keyword: String, phrase: String },
    /// Mức âm 0..1, khoảng `level_hz` lần mỗi giây.
    Level(f32),
    /// Chỉ khi dò theo mẫu giọng: điểm khớp cao nhất của câu vừa nói xong và ngưỡng đang thử.
    Score { score: f32, threshold: f32 },
}

/// Sự kiện của chế độ ghi mẫu giọng.
#[derive(Clone, Debug, PartialEq)]
pub enum EnrollEvent {
    /// Mức âm 0..1, khoảng `level_hz` lần mỗi giây.
    Level(f32),
    /// Một câu VAD cắt ra đã được xét: nhận hay không, kèm lý do.
    Step(EnrollStep),
    /// Đủ mẫu: các đoạn đã nhận (16 kHz mono) và độ đều giữa chúng (xem [`Enrollment::consistency`]). Engine đã tự
    /// về chế độ chờ từ đánh thức với bộ dò cũ; lưu và áp mẫu mới là việc của daemon.
    Done { clips: Vec<Vec<f32>>, consistency: f32 },
}

/// Sự kiện engine gửi cho daemon.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioEvent {
    /// Đã mở nguồn âm thanh (tên thiết bị hoặc file).
    Ready {
        input: String,
    },
    /// Nghe thấy từ đánh thức (nhãn như `HEY_X_BOT`). Engine đã tự sang `Listen`.
    Wake {
        keyword: String,
    },
    /// Mức âm 0..1, chỉ khi `Listen`.
    Level(f32),
    /// VAD thấy bắt đầu nói (chỉ khi `Listen`).
    SpeechStart,
    Utterance(Utterance),
    /// Vào `Listen` mà không nói gì trước `no_speech_timeout_ms`. Engine đã về `WaitWake`.
    NoSpeech,
    ModeChanged(Mode),
    /// Hết file (chỉ với `Input::File`).
    InputEnded,
    /// Lỗi không chặn engine (micro rút ra…); engine tự thử mở lại.
    Error(String),
    /// Sự kiện của chế độ nghe thử từ đánh thức.
    WakeTest(WakeTestEvent),
    /// Sự kiện của chế độ ghi mẫu giọng.
    Enroll(EnrollEvent),
}

enum Command {
    SetMode(Mode),
    SetHotwords(Vec<String>),
    SetWake(WakeConfig, Sender<Result<(), AudioError>>),
    SetAsr(Box<AsrConfig>, Sender<Result<(), AudioError>>),
    StartWakeTest(WakeConfig, Sender<Result<(), AudioError>>),
    StopWakeTest,
    StartEnroll(usize, Sender<Result<(), AudioError>>),
    StopEnroll,
    Shutdown,
}

/// Tay cầm engine. Thả (drop) thì engine dừng.
pub struct Engine {
    cmd: Sender<Command>,
    last_asr_online_error: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Nạp model (lỗi model báo ngay tại đây) rồi chạy engine ở luồng riêng, bắt đầu ở `WaitWake`.
    pub fn start<F>(config: AudioConfig, input: Input, on_event: F) -> Result<Self, AudioError>
    where
        F: FnMut(AudioEvent) + Send + 'static,
    {
        Self::start_with(config, input, Mode::WaitWake, on_event)
    }

    /// Như [`Engine::start`] nhưng chọn chế độ ban đầu (chạy file ở `Listen` để thử ASR không cần từ đánh thức).
    pub fn start_with<F>(config: AudioConfig, input: Input, mode: Mode, on_event: F) -> Result<Self, AudioError>
    where
        F: FnMut(AudioEvent) + Send + 'static,
    {
        let last_asr_online_error = Arc::new(Mutex::new(None));
        let mut core = Core::new(&config, Box::new(on_event), last_asr_online_error.clone())?;
        core.mode = mode;
        if matches!(mode, Mode::Listen | Mode::Barge) {
            core.ensure_asr();
        }
        let (cmd_tx, cmd_rx) = unbounded();
        let thread = thread::Builder::new()
            .name("islet-audio".into())
            .spawn(move || run(core, config, input, cmd_rx))
            .map_err(|e| AudioError::Input(e.to_string()))?;
        Ok(Self { cmd: cmd_tx, last_asr_online_error, thread: Some(thread) })
    }

    pub fn set_mode(&self, mode: Mode) {
        let _ = self.cmd.send(Command::SetMode(mode));
    }

    /// Cụm từ ưu tiên khi nhận dạng (từ vựng câu mẫu, tên app…).
    pub fn set_hotwords(&self, phrases: Vec<String>) {
        let _ = self.cmd.send(Command::SetHotwords(phrases));
    }

    /// Thay bộ dò từ đánh thức khi engine đang chạy. Lỗi thì giữ bộ dò cũ.
    pub fn set_wake(&self, wake: WakeConfig) -> Result<(), AudioError> {
        self.request(|reply| Command::SetWake(wake, reply))
    }

    /// Đổi cấu hình ASR ngay lúc chạy (hỗ trợ cả Zipformer/Whisper và Groq/ElevenLabs Scribe).
    pub fn set_asr(&self, asr: AsrConfig) -> Result<(), AudioError> {
        self.request(|reply| Command::SetAsr(Box::new(asr), reply))
    }

    /// Lỗi ASR online gần nhất (nếu có).
    pub fn last_asr_online_error(&self) -> Option<String> {
        self.last_asr_online_error.lock().ok().and_then(|g| g.clone())
    }

    /// Bắt đầu nghe thử bằng bộ dò tạo từ `wake` (để thử cách viết chưa lưu).
    pub fn start_wake_test(&self, wake: WakeConfig) -> Result<(), AudioError> {
        self.request(|reply| Command::StartWakeTest(wake, reply))
    }

    /// Dừng nghe thử, về chế độ chờ từ đánh thức với bộ dò thường.
    pub fn stop_wake_test(&self) {
        let _ = self.cmd.send(Command::StopWakeTest);
    }

    /// Bắt đầu ghi mẫu giọng: mỗi câu VAD cắt ra được xét như một lần nói từ đánh thức, đủ `needed` lần thì phát
    /// [`EnrollEvent::Done`] và tự về chế độ cũ. Trong lúc ghi không dò từ đánh thức; đang nghe thử thì dừng thử.
    pub fn start_enroll(&self, needed: usize) -> Result<(), AudioError> {
        self.request(|reply| Command::StartEnroll(needed, reply))
    }

    /// Dừng ghi mẫu giọng, bỏ các mẫu đã nhận.
    pub fn stop_enroll(&self) {
        let _ = self.cmd.send(Command::StopEnroll);
    }

    /// Gửi một lệnh cần engine trả lời, chờ tối đa 10 s.
    fn request(&self, cmd: impl FnOnce(Sender<Result<(), AudioError>>) -> Command) -> Result<(), AudioError> {
        let (tx, rx) = bounded(1);
        self.cmd.send(cmd(tx)).map_err(|_| AudioError::Config("engine đã dừng".into()))?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| AudioError::Config("engine không trả lời trong 10 s".into()))?
    }

    /// Dừng engine và chờ luồng kết thúc.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        let _ = self.cmd.send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

type Sink = Box<dyn FnMut(AudioEvent) + Send>;

/// Bộ dò từ đánh thức: KWS theo cách viết, hoặc mẫu giọng khi cấu hình có (không chạy cả hai).
enum Spotter {
    Kws(WakeDetector),
    Voice(Box<VoiceSpotter>),
}

impl Spotter {
    fn new(cfg: &WakeConfig, models_dir: &Path) -> Result<Self, AudioError> {
        if cfg.voice_samples.is_empty() {
            Ok(Self::Kws(WakeDetector::new(cfg, models_dir)?))
        } else {
            Ok(Self::Voice(Box::new(VoiceSpotter::from_files(&cfg.voice_samples, cfg.voice_threshold)?)))
        }
    }

    fn accept(&mut self, samples: &[f32], pos_after: u64) -> Option<WakeHit> {
        match self {
            Self::Kws(k) => k.accept(samples, pos_after),
            Self::Voice(v) => v.accept(samples, pos_after),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Kws(k) => k.reset(),
            Self::Voice(v) => v.reset(),
        }
    }
}

/// Trạng thái chế độ nghe thử: bộ dò tạo từ cấu hình đưa vào, probe giải mã (chỉ với KWS), và chế độ chờ áp lại khi
/// dừng.
struct TestState {
    wake: Spotter,
    probe: Option<WakeProbe>,
    /// Nhãn KWS -> cách viết gốc.
    phrases: HashMap<String, String>,
    /// `set_mode` đến trong lúc thử được lưu lại, áp khi dừng.
    pending_mode: Option<Mode>,
}

/// Trạng thái chế độ ghi mẫu giọng.
struct EnrollState {
    enroll: Enrollment,
    /// `set_mode` đến trong lúc ghi được lưu lại, áp khi xong hoặc dừng.
    pending_mode: Option<Mode>,
}

/// Phần xử lý không phụ thuộc nguồn âm thanh; thời gian tính bằng số mẫu nên chạy file nhanh vẫn đúng.
struct Core {
    wake: Spotter,
    models_dir: PathBuf,
    /// Chế độ nghe thử đang chạy, nếu có.
    test: Option<TestState>,
    /// Chế độ ghi mẫu giọng đang chạy, nếu có. Không chạy cùng lúc với nghe thử.
    enroll: Option<EnrollState>,
    /// Cổng VAD trước KWS; `None` thì KWS chạy liên tục.
    gate: Option<SpeechGate>,
    vad: Endpointer,
    asr: LazyAsr,
    asr_online_failed_at: Option<Instant>,
    last_asr_online_error: Arc<Mutex<Option<String>>>,
    level: LevelMeter,
    sink: Sink,
    mode: Mode,
    /// Số mẫu đã nhận từ lúc bắt đầu.
    pos: u64,
    /// Âm thanh gần nhất (để lấy phần sau từ đánh thức và phần đệm khi bắt đầu nghe).
    ring: VecDeque<f32>,
    ring_cap: usize,
    listen_from: u64,
    speech_seen: bool,
    no_speech_samples: u64,
    pre_roll: u64,
}

impl Core {
    fn new(
        cfg: &AudioConfig,
        sink: Sink,
        last_asr_online_error: Arc<Mutex<Option<String>>>,
    ) -> Result<Self, AudioError> {
        let t0 = Instant::now();
        let wake = match Spotter::new(&cfg.wake, &cfg.models_dir) {
            Ok(w) => w,
            // Mẫu giọng hỏng hay mất: vẫn chạy bằng KWS, không để mất từ đánh thức.
            Err(e) if !cfg.wake.voice_samples.is_empty() => {
                tracing::warn!("không dùng được mẫu giọng ({e}), dò bằng KWS");
                let mut kws = cfg.wake.clone();
                kws.voice_samples.clear();
                Spotter::new(&kws, &cfg.models_dir)?
            }
            Err(e) => return Err(e),
        };
        let gate = if cfg.wake.vad_gate { Some(SpeechGate::new(&cfg.vad, &cfg.models_dir)?) } else { None };
        let vad = Endpointer::new(&cfg.vad, &cfg.models_dir)?;
        let asr = LazyAsr::new(&cfg.asr, &cfg.models_dir)?;
        tracing::info!(ms = t0.elapsed().as_millis() as u64, "đã nạp model âm thanh");
        let ms = |v: u32| u64::from(SAMPLE_RATE) * u64::from(v) / 1000;
        Ok(Self {
            wake,
            models_dir: cfg.models_dir.clone(),
            test: None,
            enroll: None,
            gate,
            vad,
            asr,
            asr_online_failed_at: None,
            last_asr_online_error,
            level: LevelMeter::new(SAMPLE_RATE, cfg.level_hz),
            sink,
            mode: Mode::WaitWake,
            pos: 0,
            ring: VecDeque::with_capacity(SAMPLE_RATE as usize * 3),
            ring_cap: SAMPLE_RATE as usize * 3,
            listen_from: 0,
            speech_seen: false,
            no_speech_samples: ms(cfg.vad.no_speech_timeout_ms),
            pre_roll: ms(cfg.vad.pre_roll_ms),
        })
    }

    fn emit(&mut self, e: AudioEvent) {
        (self.sink)(e);
    }

    /// Nạp ASR nếu đang không có trong RAM; lỗi thì báo qua sự kiện.
    fn ensure_asr(&mut self) {
        if let Err(e) = self.asr.ensure(self.pos) {
            self.emit(AudioEvent::Error(format!("ASR: {e}")));
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        if self.test.is_some() || self.enroll.is_some() {
            // Dừng (Paused) thì dừng thử hay ghi luôn, chế độ đã lưu trước đó bị bỏ; chế độ khác thì lưu lại, áp khi xong.
            let pending = (mode != Mode::Paused).then_some(mode);
            if let Some(t) = &mut self.test {
                t.pending_mode = pending;
            }
            if let Some(e) = &mut self.enroll {
                e.pending_mode = pending;
            }
            if mode == Mode::Paused {
                self.stop_wake_test();
                self.stop_enroll();
                self.set_mode(mode);
            }
            return;
        }
        if mode == self.mode {
            return;
        }
        let prev = self.mode;
        self.mode = mode;
        match mode {
            Mode::Listen => self.begin_listen(None),
            Mode::Barge => {
                self.asr.prefetch(self.pos);
                self.vad.reset();
            }
            Mode::WaitWake | Mode::Paused => {}
        }
        if prev == Mode::Paused {
            self.wake.reset();
            if let Some(g) = &mut self.gate {
                g.reset();
            }
        }
        self.emit(AudioEvent::ModeChanged(mode));
    }

    /// Bắt đầu nghe một câu. `from`: vị trí mẫu bắt đầu lấy (cuối từ đánh thức); không có thì lùi `pre_roll`.
    fn begin_listen(&mut self, from: Option<u64>) {
        // ASR đã bỏ khỏi RAM thì nạp ở luồng riêng (khoảng 1,4 s): luồng này vẫn cắt câu và phát mức âm trong lúc đó,
        // tới cuối câu đầu tiên mới cần ASR.
        self.asr.prefetch(self.pos);
        self.vad.reset();
        self.level.reset();
        self.speech_seen = false;
        self.listen_from = self.pos;
        let oldest = self.pos - self.ring.len() as u64;
        let wake_end = from.is_some();
        let from = from.unwrap_or(self.pos.saturating_sub(self.pre_roll)).clamp(oldest, self.pos);
        let skip = (from - oldest) as usize;
        if wake_end {
            // Mồi VAD bằng cuối từ đánh thức, để câu lệnh nói liền sau nó (không ngắt hơi) vẫn được cắt ra.
            let warm = (WARM_UP as usize).min(skip);
            let warm: Vec<f32> = self.ring.iter().skip(skip - warm).take(warm).copied().collect();
            self.vad.warm_up(&warm);
        }
        let tail: Vec<f32> = self.ring.iter().skip(skip).copied().collect();
        if !tail.is_empty() {
            self.feed_vad(&tail);
        }
    }

    fn process(&mut self, chunk: &[f32]) {
        self.pos += chunk.len() as u64;
        self.ring.extend(chunk.iter().copied());
        let excess = self.ring.len().saturating_sub(self.ring_cap);
        self.ring.drain(..excess);
        if matches!(self.mode, Mode::Paused | Mode::WaitWake) {
            self.asr.maybe_unload(self.pos);
        }
        if self.mode == Mode::Paused {
            return;
        }
        if self.test.is_some() {
            self.process_test(chunk);
            return;
        }
        if self.enroll.is_some() {
            self.process_enroll(chunk);
            return;
        }
        if let Some(hit) = self.spot(chunk) {
            tracing::debug!(keyword = %hit.keyword, end = hit.end_sample, pos = self.pos, "từ đánh thức");
            self.emit(AudioEvent::Wake { keyword: hit.keyword });
            let was = self.mode;
            self.mode = Mode::Listen;
            let from = replay_from(hit.end_sample, self.pos);
            if from != hit.end_sample {
                tracing::warn!(
                    lag_ms = (self.pos - hit.end_sample) * 1000 / u64::from(SAMPLE_RATE),
                    "từ đánh thức báo trễ bất thường, không đổ lại âm thanh trước lúc báo"
                );
            }
            self.begin_listen(Some(from));
            if was != Mode::Listen {
                self.emit(AudioEvent::ModeChanged(Mode::Listen));
            }
            return;
        }
        if matches!(self.mode, Mode::Listen | Mode::Barge) {
            self.feed_vad(chunk);
        }
    }

    /// Đưa âm thanh qua cổng VAD (nếu bật) vào bộ dò từ đánh thức.
    fn spot(&mut self, chunk: &[f32]) -> Option<WakeHit> {
        let Some(gate) = &mut self.gate else {
            return self.wake.accept(chunk, self.pos);
        };
        match gate.accept(chunk) {
            GateChange::Opened => {
                tracing::trace!("cổng KWS mở");
                // Đưa cả 1 s trước lúc mở cổng: VAD báo trễ, âm đầu từ đánh thức nằm trong đó.
                let n = (GATE_BACKLOG as usize).min(self.ring.len());
                let backlog: Vec<f32> = self.ring.iter().skip(self.ring.len() - n).copied().collect();
                self.wake.accept(&backlog, self.pos)
            }
            GateChange::Closed => {
                tracing::trace!("cổng KWS đóng");
                self.wake.reset();
                None
            }
            GateChange::Same if gate.is_open() => self.wake.accept(chunk, self.pos),
            GateChange::Same => None,
        }
    }

    /// Thay bộ dò từ đánh thức; lỗi thì giữ bộ dò cũ.
    fn set_wake(&mut self, wake: WakeConfig) -> Result<(), AudioError> {
        let det = Spotter::new(&wake, &self.models_dir)?;
        self.wake = det;
        if let Some(g) = &mut self.gate {
            g.reset();
        }
        Ok(())
    }

    /// Bắt đầu nghe thử: tạo bộ dò (và probe nếu là KWS) từ `wake`, không đổi chế độ. Đang ghi mẫu giọng thì dừng ghi.
    fn start_wake_test(&mut self, wake: WakeConfig) -> Result<(), AudioError> {
        let det = Spotter::new(&wake, &self.models_dir)?;
        let probe = match det {
            Spotter::Kws(_) => Some(WakeProbe::new(&wake, &self.models_dir)?),
            Spotter::Voice(_) => None,
        };
        let phrases = wake.keywords.iter().map(|k| (label(k.phrase()), k.phrase().to_owned())).collect();
        let pending_mode = self.enroll.take().and_then(|e| e.pending_mode);
        // Thử lại khi đang thử thì giữ chế độ đã lưu của lần trước.
        let pending_mode = pending_mode.or_else(|| self.test.take().and_then(|t| t.pending_mode));
        self.test = Some(TestState { wake: det, probe, phrases, pending_mode });
        self.level.reset();
        if let Some(g) = &mut self.gate {
            g.reset();
        }
        Ok(())
    }

    /// Dừng nghe thử: bỏ bộ dò thử và probe, áp chế độ đã lưu, reset bộ dò thường.
    fn stop_wake_test(&mut self) {
        if let Some(t) = self.test.take() {
            self.end_session(t.pending_mode);
        }
    }

    /// Một đoạn âm thanh trong lúc nghe thử: mức âm, cổng VAD, bộ dò thử và probe.
    fn process_test(&mut self, chunk: &[f32]) {
        for l in self.level.push(chunk) {
            self.emit(AudioEvent::WakeTest(WakeTestEvent::Level(l)));
        }
        if self.gate.is_none() {
            self.test_feed(chunk);
            return;
        }
        let change = self.gate.as_mut().expect("vừa kiểm").accept(chunk);
        match change {
            GateChange::Opened => {
                // Đưa cả 1 s trước lúc mở cổng như `spot()`.
                let n = (GATE_BACKLOG as usize).min(self.ring.len());
                let backlog: Vec<f32> = self.ring.iter().skip(self.ring.len() - n).copied().collect();
                self.test_feed(&backlog);
            }
            GateChange::Closed => self.test_close(),
            GateChange::Same if self.gate.as_ref().is_some_and(|g| g.is_open()) => self.test_feed(chunk),
            GateChange::Same => {}
        }
    }

    fn test_feed(&mut self, samples: &[f32]) {
        let mut events = Vec::new();
        if let Some(t) = &mut self.test {
            if let Some(hit) = t.wake.accept(samples, self.pos) {
                let phrase = match &t.wake {
                    Spotter::Kws(_) => t.phrases.get(&hit.keyword).cloned().unwrap_or_else(|| hit.keyword.clone()),
                    Spotter::Voice(_) => String::new(),
                };
                events.push(WakeTestEvent::Hit { keyword: hit.keyword, phrase });
            }
            if let Some(p) = &mut t.probe {
                events.extend(p.accept(samples));
            }
        }
        for e in events {
            self.emit(AudioEvent::WakeTest(e));
        }
    }

    fn test_close(&mut self) {
        let mut events = Vec::new();
        if let Some(t) = &mut self.test {
            if let Spotter::Voice(v) = &mut t.wake {
                events.push(WakeTestEvent::Score { score: v.take_peak(), threshold: v.threshold() });
            }
            t.wake.reset();
            if let Some(p) = &mut t.probe {
                events.extend(p.finish());
            }
        }
        for e in events {
            self.emit(AudioEvent::WakeTest(e));
        }
    }

    /// Bắt đầu ghi mẫu giọng. Đang nghe thử thì dừng thử (giữ chế độ đã lưu).
    fn start_enroll(&mut self, needed: usize) -> Result<(), AudioError> {
        if needed == 0 {
            return Err(AudioError::Config("số mẫu giọng phải lớn hơn 0".into()));
        }
        let pending_mode = self.test.take().and_then(|t| t.pending_mode);
        let pending_mode = pending_mode.or_else(|| self.enroll.take().and_then(|e| e.pending_mode));
        self.enroll = Some(EnrollState { enroll: Enrollment::new(needed), pending_mode });
        self.vad.reset();
        self.level.reset();
        Ok(())
    }

    /// Dừng ghi mẫu giọng, bỏ phần đã nhận.
    fn stop_enroll(&mut self) {
        if let Some(e) = self.enroll.take() {
            self.end_session(e.pending_mode);
        }
    }

    /// Một đoạn âm thanh trong lúc ghi mẫu: mức âm, VAD cắt câu, xét từng câu.
    fn process_enroll(&mut self, chunk: &[f32]) {
        for l in self.level.push(chunk) {
            self.emit(AudioEvent::Enroll(EnrollEvent::Level(l)));
        }
        for ev in self.vad.accept(chunk) {
            if let VadEvent::Segment(seg) = ev {
                self.enroll_segment(&seg);
                if self.enroll.is_none() {
                    return;
                }
            }
        }
    }

    fn enroll_segment(&mut self, seg: &[f32]) {
        let Some(e) = &mut self.enroll else { return };
        let step = e.enroll.push(seg);
        let complete = e.enroll.complete();
        tracing::debug!(?step, "xét một lần ghi mẫu giọng");
        self.emit(AudioEvent::Enroll(EnrollEvent::Step(step)));
        if complete {
            let mut st = self.enroll.take().expect("vừa kiểm");
            let consistency = st.enroll.consistency();
            let pending = st.pending_mode;
            self.emit(AudioEvent::Enroll(EnrollEvent::Done { clips: st.enroll.into_clips(), consistency }));
            self.end_session(pending);
        }
    }

    /// Hết nghe thử hay ghi mẫu: reset bộ dò thường, cổng, VAD, rồi áp chế độ đã lưu.
    fn end_session(&mut self, pending: Option<Mode>) {
        self.wake.reset();
        if let Some(g) = &mut self.gate {
            g.reset();
        }
        self.vad.reset();
        self.level.reset();
        if let Some(m) = pending {
            self.set_mode(m);
        }
    }

    fn feed_vad(&mut self, samples: &[f32]) {
        if self.mode == Mode::Listen {
            for l in self.level.push(samples) {
                self.emit(AudioEvent::Level(l));
            }
        }
        for ev in self.vad.accept(samples) {
            match ev {
                VadEvent::SpeechStart => {
                    self.speech_seen = true;
                    if self.mode == Mode::Listen {
                        self.emit(AudioEvent::SpeechStart);
                    }
                }
                VadEvent::Segment(seg) => {
                    self.finish(&seg);
                    if self.mode != Mode::Listen && self.mode != Mode::Barge {
                        return;
                    }
                }
            }
        }
        if self.mode == Mode::Listen
            && !self.speech_seen
            && !self.vad.speaking()
            && self.pos - self.listen_from >= self.no_speech_samples
        {
            self.emit(AudioEvent::NoSpeech);
            self.set_mode(Mode::WaitWake);
        }
    }

    fn set_asr(&mut self, cfg: AsrConfig) -> Result<(), AudioError> {
        let hotwords = self.asr.hotwords.clone();
        let mut next = LazyAsr::new(&cfg, &self.models_dir)?;
        next.set_hotwords(hotwords);
        self.asr = next;
        self.asr_online_failed_at = None;
        if let Ok(mut g) = self.last_asr_online_error.lock() {
            *g = None;
        }
        Ok(())
    }

    fn set_asr_online_error(&mut self, err: Option<String>) {
        if let Ok(mut g) = self.last_asr_online_error.lock() {
            *g = err;
        }
    }

    fn try_online_asr(&self, seg: &[f32]) -> Result<String, AudioError> {
        match self.asr.cfg.online_provider {
            OnlineAsrProvider::Groq => GroqAsr::new(&self.asr.cfg)?.transcribe(seg),
            OnlineAsrProvider::Elevenlabs => ElevenLabsAsr::new(&self.asr.cfg)?.transcribe(seg),
        }
    }

    fn finish(&mut self, seg: &[f32]) {
        let mode = self.mode;
        let online_cooldown = self.asr_online_failed_at.is_some_and(|at| at.elapsed() < ASR_ONLINE_COOLDOWN);
        let try_online = mode == Mode::Listen
            && match self.asr.cfg.mode {
                AsrMode::Online => true,
                AsrMode::Auto => !online_cooldown,
                AsrMode::Offline => false,
            };
        let (text, decode_ms) = if try_online {
            let t0 = Instant::now();
            match self.try_online_asr(seg) {
                Ok(text) => {
                    self.asr_online_failed_at = None;
                    self.set_asr_online_error(None);
                    (text, u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX))
                }
                Err(e) if self.asr.cfg.mode == AsrMode::Auto => {
                    self.asr_online_failed_at = Some(Instant::now());
                    self.set_asr_online_error(Some(e.to_string()));
                    tracing::info!("ASR online ({:?}) lỗi ({e}), chuyển sang offline", self.asr.cfg.online_provider);
                    match self.asr.ensure(self.pos) {
                        Ok(asr) => {
                            let t = asr.transcribe(seg);
                            (t.text, t.decode_ms)
                        }
                        Err(off_err) => {
                            self.emit(AudioEvent::Error(format!("ASR: {off_err}")));
                            return;
                        }
                    }
                }
                Err(e) => {
                    self.set_asr_online_error(Some(e.to_string()));
                    self.emit(AudioEvent::Error(format!("ASR online: {e}")));
                    return;
                }
            }
        } else {
            match self.asr.ensure(self.pos) {
                Ok(asr) => {
                    let t = asr.transcribe(seg);
                    (t.text, t.decode_ms)
                }
                Err(e) => {
                    self.emit(AudioEvent::Error(format!("ASR: {e}")));
                    return;
                }
            }
        };
        let audio_ms = (seg.len() as u64 * 1000 / u64::from(SAMPLE_RATE)) as u32;
        tracing::debug!(audio_ms, decode_ms, empty = text.is_empty(), "xong một câu");
        if mode == Mode::Listen && text.is_empty() {
            // Chỉ là tiếng ồn: nghe tiếp, tính lại thời gian chờ.
            self.speech_seen = false;
            self.listen_from = self.pos;
            return;
        }
        self.emit(AudioEvent::Utterance(Utterance { text, mode, audio_ms, decode_ms }));
        if mode == Mode::Listen {
            self.set_mode(Mode::WaitWake);
        }
    }

    /// Hết file: câu đang nói dở thì kết thúc luôn.
    fn end_of_input(&mut self) {
        if self.test.is_some() {
            // Nghe thử: phát lần cuối của probe trước khi báo hết file.
            self.test_close();
        } else if self.enroll.is_some() {
            if let Some(seg) = self.vad.flush() {
                self.enroll_segment(&seg);
            }
        } else if matches!(self.mode, Mode::Listen | Mode::Barge)
            && let Some(seg) = self.vad.flush()
        {
            self.finish(&seg);
        }
        self.emit(AudioEvent::InputEnded);
    }
}

/// Trễ tối đa từ cuối từ đánh thức tới lúc KWS báo mà vẫn đổ lại phần nói sau từ khoá. Trễ thường 0,2–0,7 s.
const MAX_WAKE_LAG: u64 = SAMPLE_RATE as u64 * 3 / 2;

/// Vị trí bắt đầu nghe sau từ đánh thức. Thường là cuối từ khoá, để giữ câu lệnh nói liền sau nó. KWS báo trễ quá
/// `MAX_WAKE_LAG` thì mốc đó không đáng tin, và phần đổ lại thường là lần gọi lặp lại chứ không phải câu lệnh: bắt
/// đầu từ lúc báo.
fn replay_from(end_sample: u64, pos: u64) -> u64 {
    if pos.saturating_sub(end_sample) > MAX_WAKE_LAG { pos } else { end_sample }
}

/// Số mẫu trước cuối từ đánh thức dùng để mồi VAD (0,6 s).
const WARM_UP: u32 = SAMPLE_RATE * 3 / 5;

const ASR_ONLINE_COOLDOWN: Duration = Duration::from_secs(30);
const REOPEN_EVERY: Duration = Duration::from_secs(2);
/// Số mẫu đưa vào KWS khi cổng VAD vừa mở.
const GATE_BACKLOG: u32 = SAMPLE_RATE;

fn run(mut core: Core, cfg: AudioConfig, input: Input, cmd_rx: Receiver<Command>) {
    let mut mic: Option<Mic> = None;
    let mut reopen_at: Option<Instant> = None;
    let (mic_tx, mic_rx) = mic_channel();
    let audio_rx = match &input {
        Input::File { path, realtime } => match spawn_file(path, *realtime) {
            Ok(rx) => {
                core.emit(AudioEvent::Ready { input: path.display().to_string() });
                rx
            }
            Err(e) => {
                core.emit(AudioEvent::Error(e.to_string()));
                return;
            }
        },
        Input::Microphone => {
            reopen_at = Some(Instant::now());
            mic_rx
        }
    };

    loop {
        // Mở (lại) micro khi đến hạn.
        if let Some(at) = reopen_at
            && Instant::now() >= at
            && core.mode != Mode::Paused
        {
            match Mic::open(&cfg.input, mic_tx.clone()) {
                Ok(m) => {
                    core.emit(AudioEvent::Ready { input: m.name.clone() });
                    mic = Some(m);
                    reopen_at = None;
                }
                Err(e) => {
                    tracing::warn!("{e}");
                    core.emit(AudioEvent::Error(e.to_string()));
                    reopen_at = Some(Instant::now() + REOPEN_EVERY);
                }
            }
        }
        let timeout = reopen_at.map_or(Duration::from_secs(1), |at| {
            at.saturating_duration_since(Instant::now()).max(Duration::from_millis(50))
        });
        select! {
            recv(cmd_rx) -> cmd => match cmd {
                Ok(Command::SetMode(m)) => {
                    if let Some(mic) = &mic {
                        mic.set_running(m != Mode::Paused);
                    }
                    core.set_mode(m);
                }
                Ok(Command::SetHotwords(h)) => core.asr.set_hotwords(h),
                Ok(Command::SetWake(w, reply)) => {
                    let _ = reply.send(core.set_wake(w));
                }
                Ok(Command::SetAsr(a, reply)) => {
                    let _ = reply.send(core.set_asr(*a));
                }
                Ok(Command::StartWakeTest(w, reply)) => {
                    let _ = reply.send(core.start_wake_test(w));
                }
                Ok(Command::StopWakeTest) => core.stop_wake_test(),
                Ok(Command::StartEnroll(n, reply)) => {
                    let _ = reply.send(core.start_enroll(n));
                }
                Ok(Command::StopEnroll) => core.stop_enroll(),
                Ok(Command::Shutdown) | Err(_) => break,
            },
            recv(audio_rx) -> chunk => match chunk {
                Ok(Chunk::Samples(s)) => core.process(&s),
                Ok(Chunk::Error(e)) => {
                    tracing::warn!("luồng thu lỗi: {e}");
                    core.emit(AudioEvent::Error(format!("micro: {e}")));
                    mic = None;
                    // Bỏ các đoạn còn kẹt của luồng cũ.
                    while audio_rx.try_recv().is_ok() {}
                    reopen_at = Some(Instant::now() + REOPEN_EVERY);
                }
                Ok(Chunk::End) => {
                    core.end_of_input();
                    // Giữ engine sống để daemon còn ra lệnh; chỉ chờ lệnh.
                    while let Ok(cmd) = cmd_rx.recv() {
                        match cmd {
                            Command::SetMode(m) => core.set_mode(m),
                            Command::SetHotwords(h) => core.asr.set_hotwords(h),
                            Command::SetWake(w, reply) => {
                                let _ = reply.send(core.set_wake(w));
                            }
                            Command::SetAsr(a, reply) => {
                                let _ = reply.send(core.set_asr(*a));
                            }
                            Command::StartWakeTest(w, reply) => {
                                let _ = reply.send(core.start_wake_test(w));
                            }
                            Command::StopWakeTest => core.stop_wake_test(),
                            Command::StartEnroll(n, reply) => {
                                let _ = reply.send(core.start_enroll(n));
                            }
                            Command::StopEnroll => core.stop_enroll(),
                            Command::Shutdown => break,
                        }
                    }
                    break;
                }
                Err(_) => break,
            },
            default(timeout) => {}
        }
    }
    drop(mic);
}

/// ASR nạp khi cần và bỏ khỏi RAM khi lâu không dùng.
struct LazyAsr {
    cfg: AsrConfig,
    models_dir: PathBuf,
    inner: Option<Transcriber>,
    /// Lần nạp đang chạy ở luồng riêng (`prefetch`).
    loading: Option<std::sync::mpsc::Receiver<Result<Transcriber, AudioError>>>,
    hotwords: Vec<String>,
    last_use: u64,
    /// Số mẫu không dùng thì bỏ; `None` là giữ luôn.
    unload_after: Option<u64>,
}

impl LazyAsr {
    fn new(cfg: &AsrConfig, models_dir: &std::path::Path) -> Result<Self, AudioError> {
        let mut me = Self {
            cfg: cfg.clone(),
            models_dir: models_dir.to_path_buf(),
            inner: None,
            loading: None,
            hotwords: Vec::new(),
            last_use: 0,
            unload_after: (cfg.unload_after_s > 0).then(|| u64::from(cfg.unload_after_s) * u64::from(SAMPLE_RATE)),
        };
        if me.unload_after.is_none() {
            me.inner = Some(Transcriber::new(cfg, models_dir)?);
        } else {
            // Không nạp, nhưng báo lỗi thiếu file ngay lúc khởi động.
            Transcriber::check(cfg, models_dir)?;
        }
        Ok(me)
    }

    /// Bắt đầu nạp ở luồng riêng nếu chưa có; không chờ. Không tạo được luồng thì `ensure` nạp tại chỗ.
    fn prefetch(&mut self, pos: u64) {
        self.last_use = pos;
        if self.inner.is_some() || self.loading.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (cfg, dir) = (self.cfg.clone(), self.models_dir.clone());
        let spawned = thread::Builder::new().name("islet-asr-load".into()).spawn(move || {
            let t0 = Instant::now();
            let t = Transcriber::new(&cfg, &dir);
            tracing::debug!(ms = t0.elapsed().as_millis() as u64, ok = t.is_ok(), "đã nạp ASR ở luồng riêng");
            let _ = tx.send(t);
        });
        match spawned {
            Ok(_) => self.loading = Some(rx),
            Err(e) => tracing::warn!("không tạo được luồng nạp ASR: {e}"),
        }
    }

    /// Nhận bản đã nạp xong ở luồng riêng (không chờ).
    fn poll(&mut self) {
        let Some(rx) = &self.loading else { return };
        match rx.try_recv() {
            Ok(Ok(t)) => {
                self.loading = None;
                self.adopt(t);
            }
            Ok(Err(e)) => {
                // `ensure` sẽ nạp lại tại chỗ và báo lỗi cho lõi.
                tracing::debug!("nạp ASR ở luồng riêng lỗi: {e}");
                self.loading = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
        }
    }

    fn adopt(&mut self, mut t: Transcriber) {
        t.set_hotwords(&self.hotwords);
        self.inner = Some(t);
    }

    fn ensure(&mut self, pos: u64) -> Result<&Transcriber, AudioError> {
        self.last_use = pos;
        if self.inner.is_none() {
            // Đang nạp ở luồng riêng thì chờ nó xong; lỗi hay luồng chết thì nạp tại chỗ.
            let loaded = self.loading.take().and_then(|rx| rx.recv().ok()).and_then(Result::ok);
            let t = match loaded {
                Some(t) => t,
                None => {
                    let t0 = Instant::now();
                    let t = Transcriber::new(&self.cfg, &self.models_dir)?;
                    tracing::debug!(ms = t0.elapsed().as_millis() as u64, "đã nạp ASR");
                    t
                }
            };
            self.adopt(t);
        }
        Ok(self.inner.as_ref().expect("vừa nạp"))
    }

    fn set_hotwords(&mut self, phrases: Vec<String>) {
        if let Some(t) = &mut self.inner {
            t.set_hotwords(&phrases);
        }
        self.hotwords = phrases;
    }

    fn maybe_unload(&mut self, pos: u64) {
        // Bản nạp sẵn mà chưa dùng tới (không ai nói) vào `inner` để được bỏ theo hạn như thường.
        self.poll();
        if let Some(after) = self.unload_after
            && self.inner.is_some()
            && pos.saturating_sub(self.last_use) >= after
        {
            self.inner = None;
            // Trả bộ nhớ ONNX Runtime vừa giải phóng về cho hệ điều hành (glibc giữ lại nếu không gọi).
            // SAFETY: malloc_trim chỉ thu gọn heap của glibc, an toàn gọi bất cứ lúc nào.
            unsafe {
                libc::malloc_trim(0);
            }
            tracing::debug!("đã bỏ ASR khỏi RAM");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_starts_after_the_keyword_unless_the_hit_is_stale() {
        let s = u64::from(SAMPLE_RATE);
        // Trễ thường: giữ phần nói liền sau từ khoá.
        assert_eq!(replay_from(10 * s, 10 * s + s / 3), 10 * s);
        assert_eq!(replay_from(10 * s, 10 * s + MAX_WAKE_LAG), 10 * s);
        // Ca trong log 19/12: báo trễ 3,43 s, phần đổ lại là lần gọi lặp lại.
        assert_eq!(replay_from(6_996_319, 7_051_200), 7_051_200);
        // Mốc cuối từ khoá bị giới hạn bằng vị trí hiện tại.
        assert_eq!(replay_from(5 * s, 5 * s), 5 * s);
    }
}
