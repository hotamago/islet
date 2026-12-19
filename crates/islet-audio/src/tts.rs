//! Đọc thành tiếng: giọng Piper (VITS) qua sherpa-onnx, phát ra loa qua cpal.
//!
//! [`Voice`] chỉ tổng hợp, dùng riêng được cho kiểm thử và công cụ dòng lệnh. Daemon dùng [`Speaker`]: một luồng
//! nạp giọng khi cần, đọc lần lượt các đoạn được đưa vào (câu đầu phát ngay khi tổng hợp xong, không chờ cả đoạn),
//! và [`Speaker::stop`] cắt tiếng tức thì.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use sherpa_onnx::{
    GenerationConfig, LinearResampler, OfflineTts, OfflineTtsConfig, OfflineTtsModelConfig, OfflineTtsVitsModelConfig,
};

use crate::AudioError;
use crate::config::{OfflineTtsProvider, OnlineTtsProvider, TtsConfig, TtsMode};
use crate::models::{model_dir, path_str, pick_onnx, require, sherpa_debug};
use crate::online_tts::{ElevenLabsTts, MAX_CHUNK_CHARS, OnlineTts, split_chunks};
use crate::source::pick_host;
use crate::worker_tts::PyTtsWorker;

/// Các file của một giọng, tìm sẵn để kiểm lúc khởi động mà chưa nạp.
struct VoiceFiles {
    dir: PathBuf,
    model: PathBuf,
    tokens: PathBuf,
    /// Giọng espeak-ng dùng để lấy âm vị, ghi trong `<model>.onnx.json` của Piper.
    espeak_voice: String,
}

impl VoiceFiles {
    fn find(cfg: &TtsConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        let model = pick_onnx(&dir, "", None, true)?;
        let tokens = require(&dir, "tokens.txt")?;
        let espeak_voice = espeak_voice_of(&model)?;
        Ok(Self { model, tokens, espeak_voice, dir })
    }
}

/// Đọc `espeak.voice` trong file cấu hình Piper đi kèm model (`x.onnx.json`).
fn espeak_voice_of(model: &Path) -> Result<String, AudioError> {
    let mut json = model.as_os_str().to_owned();
    json.push(".json");
    let json = PathBuf::from(json);
    let text = std::fs::read_to_string(&json).map_err(|e| AudioError::io(&json, e))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| AudioError::Model(format!("{}: {e}", json.display())))?;
    v.pointer("/espeak/voice")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| AudioError::Model(format!("{}: thiếu espeak.voice (chỉ hỗ trợ giọng Piper)", json.display())))
}

/// Một giọng đã nạp.
pub struct Voice {
    tts: OfflineTts,
    rate: u32,
    params: GenerationConfig,
    espeak_voice: String,
}

impl Voice {
    /// Kiểm giọng có đủ file và espeak-ng dùng được, mà không nạp model.
    pub fn check(cfg: &TtsConfig, models_dir: &Path) -> Result<(), AudioError> {
        VoiceFiles::find(cfg, models_dir)?;
        crate::phonemize::check()
    }

    pub fn new(cfg: &TtsConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let f = VoiceFiles::find(cfg, models_dir)?;
        let config = OfflineTtsConfig {
            model: OfflineTtsModelConfig {
                vits: OfflineTtsVitsModelConfig {
                    model: path_str(&f.model),
                    tokens: path_str(&f.tokens),
                    ..Default::default()
                },
                num_threads: cfg.num_threads.max(1),
                debug: sherpa_debug(),
                ..Default::default()
            },
            // Mỗi câu một lần gọi lại, để câu đầu phát được ngay.
            max_num_sentences: 1,
            ..Default::default()
        };
        let tts = OfflineTts::create(&config)
            .ok_or_else(|| AudioError::Model(format!("không nạp được giọng {}", f.dir.display())))?;
        let rate = u32::try_from(tts.sample_rate()).ok().filter(|r| *r > 0).unwrap_or(22_050);
        let params = GenerationConfig { speed: cfg.speed.clamp(0.5, 2.0), sid: cfg.speaker, ..Default::default() };
        crate::phonemize::check()?;
        Ok(Self { tts, rate, params, espeak_voice: f.espeak_voice })
    }

    /// Tham số đọc cho `text`: âm vị lấy từ espeak-ng, mỗi câu một phần tử.
    fn params_for(&self, text: &str) -> Result<GenerationConfig, AudioError> {
        let sentences = crate::phonemize::phonemize(&self.espeak_voice, text)?;
        if sentences.is_empty() {
            return Err(AudioError::Model(format!("không lấy được âm vị của {text:?}")));
        }
        Ok(GenerationConfig { phoneme_codepoints: Some(sentences), ..self.params.clone() })
    }

    /// Tần số mẫu của giọng.
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Đọc `text`; `on_chunk` nhận mẫu của từng câu ngay khi xong, trả `false` để dừng giữa chừng.
    pub fn synth_streaming<F>(&self, text: &str, on_chunk: F) -> Result<(), AudioError>
    where
        F: FnMut(&[f32]) -> bool + 'static,
    {
        let mut on_chunk = on_chunk;
        let cb = move |samples: &[f32], _progress: f32| on_chunk(samples);
        let params = self.params_for(text)?;
        self.tts
            .generate_with_config(text, &params, Some(cb))
            .map(|_| ())
            .ok_or_else(|| AudioError::Model("tổng hợp giọng nói thất bại".into()))
    }

    /// Đọc `text`, trả toàn bộ mẫu (để ghi file, kiểm thử).
    pub fn synth(&self, text: &str) -> Result<Vec<f32>, AudioError> {
        let params = self.params_for(text)?;
        self.tts
            .generate_with_config::<fn(&[f32], f32) -> bool>(text, &params, None)
            .map(|a| a.samples().to_vec())
            .ok_or_else(|| AudioError::Model("tổng hợp giọng nói thất bại".into()))
    }
}

/// Âm báo ngắn tổng hợp bằng sóng sine mềm (không cần file âm thanh ngoài).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Earcon {
    /// Bắt được từ đánh thức / bắt đầu nghe.
    Wake,
    /// Bắt đầu hỏi xác nhận hoặc quyền dùng tool.
    Confirm,
    /// Báo lỗi.
    Error,
}

/// Tổng hợp âm báo hai nốt mượt có envelope cosine (không click/pop).
pub fn synthesize_earcon(kind: Earcon, rate: u32) -> Vec<f32> {
    let rate = rate.max(8_000);
    let notes: &[(f32, u32, f32)] = match kind {
        Earcon::Wake => &[(587.33, 65, 0.16), (880.0, 85, 0.14)],
        Earcon::Confirm => &[(659.25, 60, 0.14), (783.99, 70, 0.13)],
        Earcon::Error => &[(440.0, 80, 0.15), (329.63, 100, 0.14)],
    };
    let gap = (rate as f32 * 0.018) as usize;
    let mut out = Vec::new();
    for (idx, &(freq, ms, amp)) in notes.iter().enumerate() {
        if idx > 0 {
            out.extend(std::iter::repeat_n(0.0, gap));
        }
        let n = ((rate as u64 * u64::from(ms)) / 1000).max(1) as usize;
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let p = i as f32 / n as f32;
            let env = 0.5 * (1.0 - (std::f32::consts::TAU * p).cos());
            let sample = (std::f32::consts::TAU * freq * t).sin() * env * amp;
            out.push(sample);
        }
    }
    out
}

/// Sự kiện của [`Speaker`], gọi từ luồng riêng của nó.
#[derive(Debug, Clone, PartialEq)]
pub enum SpeakEvent {
    /// Mức âm đang phát (0..1), khoảng 20 lần mỗi giây khi đang đọc.
    Level(f32),
    /// Đã phát hết mọi đoạn đưa vào, kể cả lần [`Speaker::say`] cuối cùng; `id` là mã của lần `say` đó.
    /// Không có sự kiện này khi bị [`Speaker::stop`].
    Finished(u64),
    Error(String),
}

/// Rảnh bao lâu thì đóng luồng phát (để PipeWire không thấy Islet giữ loa).
const OUTPUT_IDLE: Duration = Duration::from_secs(3);
/// Đệm phát nhỏ để `stop` cắt tiếng ngay.
const OUTPUT_BUFFER_MS: u32 = 60;
/// Khi TTS online lỗi ở chế độ `auto`, tạm dùng offline trong khoảng này để khỏi chờ timeout mỗi câu.
const ONLINE_COOLDOWN: Duration = Duration::from_secs(30);
/// Hàng đợi cạn rồi chờ thêm chừng này mới báo xong. Phải dài hơn đệm phát (PipeWire còn giữ chừng
/// `OUTPUT_BUFFER_MS`) cộng `vad.pre_roll_ms` (200 ms): daemon chuyển sang nghe ngay khi nhận `Finished`, và engine lấy
/// lùi `pre_roll` âm thanh trước đó, nên đuôi câu vừa đọc không được lọt vào câu nghe tiếp theo.
const DRAIN_TAIL: Duration = Duration::from_millis(350);
const TICK: Duration = Duration::from_millis(50);

/// Trạng thái dùng chung giữa luồng gọi, luồng tổng hợp, luồng phát và luồng theo dõi.
struct Shared {
    ctl: Mutex<Ctl>,
    /// Bản sao `Ctl::epoch` để hàm gọi lại của bộ tổng hợp đọc nhanh, không khoá.
    epoch: AtomicU64,
    /// Mẫu chờ phát, mono, ở tần số của luồng phát.
    buf: Mutex<VecDeque<f32>>,
    /// Mức âm của khối vừa phát (bit của f32).
    level: AtomicU32,
    /// Lỗi TTS online gần nhất (xoá khi gọi online thành công hoặc đổi cấu hình).
    last_online_error: Mutex<Option<String>>,
}

struct Ctl {
    epoch: u64,
    /// Số đoạn đã đưa vào mà chưa tổng hợp xong.
    pending: usize,
    /// Đang có lượt đọc chưa báo xong.
    active: bool,
    /// Mã của lần `say` gần nhất, báo trong `Finished`.
    id: u64,
    drained_since: Option<Instant>,
    last_active: Instant,
}

enum SynthMsg {
    Speak(Job),
    Earcon(Earcon),
    Reconfigure(Box<TtsConfig>),
}

struct Job {
    epoch: u64,
    text: String,
}

/// Bộ đọc của daemon.
pub struct Speaker {
    shared: Arc<Shared>,
    tx: Mutex<Option<mpsc::Sender<SynthMsg>>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl Speaker {
    /// Kiểm giọng có đủ file rồi chạy luồng nền. Các engine online/offline nạp theo nhu cầu.
    pub fn start<F>(cfg: TtsConfig, models_dir: PathBuf, on_event: F) -> Result<Self, AudioError>
    where
        F: FnMut(SpeakEvent) + Send + 'static,
    {
        if cfg.mode == TtsMode::Offline && cfg.offline_provider == OfflineTtsProvider::Piper {
            Voice::check(&cfg, &models_dir)?;
        } else if cfg.mode != TtsMode::Online
            && let Err(e) = Voice::check(&cfg, &models_dir)
        {
            tracing::warn!("thiếu giọng đọc Piper dự phòng ({e})");
        }
        let shared = Arc::new(Shared {
            ctl: Mutex::new(Ctl {
                epoch: 0,
                pending: 0,
                active: false,
                id: 0,
                drained_since: None,
                last_active: Instant::now(),
            }),
            epoch: AtomicU64::new(0),
            buf: Mutex::new(VecDeque::new()),
            level: AtomicU32::new(0),
            last_online_error: Mutex::new(None),
        });
        let on_event = Arc::new(Mutex::new(on_event));
        let (tx, rx) = mpsc::channel::<SynthMsg>();

        let synth = {
            let shared = shared.clone();
            let on_event = on_event.clone();
            std::thread::Builder::new()
                .name("islet-tts".into())
                .spawn(move || {
                    let emit = move |e: SpeakEvent| {
                        if let Ok(mut f) = on_event.lock() {
                            f(e);
                        }
                    };
                    SynthLoop {
                        google: None,
                        elevenlabs: None,
                        edge_worker: None,
                        vieneu_worker: None,
                        online_failed_at: None,
                        cfg,
                        models_dir,
                        shared,
                        voice: None,
                        out: None,
                    }
                    .run(rx, emit);
                })
                .map_err(|e| AudioError::Output(e.to_string()))?
        };
        let monitor = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("islet-tts-mon".into())
                .spawn(move || monitor(&shared, |e| on_event.lock().map(|mut f| f(e)).unwrap_or(())))
                .map_err(|e| AudioError::Output(e.to_string()))?
        };
        Ok(Self { shared, tx: Mutex::new(Some(tx)), threads: Mutex::new(vec![synth, monitor]) })
    }

    /// Đưa một đoạn vào hàng đọc, gắn mã `id` (số thứ tự tăng dần do lõi đếm). Gọi nhiều lần để đọc nối tiếp (câu
    /// trả lời đang chảy về); `Finished` mang mã của lần gọi cuối cùng.
    pub fn say(&self, id: u64, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let epoch = {
            let mut c = lock(&self.shared.ctl);
            c.pending += 1;
            c.active = true;
            c.id = id;
            c.drained_since = None;
            c.epoch
        };
        if let Some(tx) = lock(&self.tx).as_ref() {
            let _ = tx.send(SynthMsg::Speak(Job { epoch, text: text.to_owned() }));
        }
    }

    /// Nạp giọng trước (khoảng 0,8 s), ví dụ lúc vừa nghe từ đánh thức, để câu đọc đầu tiên không phải chờ.
    pub fn warm(&self) {
        let epoch = lock(&self.shared.ctl).epoch;
        if let Some(tx) = lock(&self.tx).as_ref() {
            let _ = tx.send(SynthMsg::Speak(Job { epoch, text: String::new() }));
        }
    }

    /// Phát âm báo ngắn mà không đổi trạng thái đọc (`active`/`pending`) hay phát `Finished`.
    pub fn play_earcon(&self, earcon: Earcon) {
        if let Some(tx) = lock(&self.tx).as_ref() {
            let _ = tx.send(SynthMsg::Earcon(earcon));
        }
    }

    /// Đổi cấu hình giọng đọc ngay lúc chạy (reset cooldown, đóng worker/model cũ nếu cần).
    pub fn reconfigure(&self, cfg: TtsConfig) {
        if let Some(tx) = lock(&self.tx).as_ref() {
            let _ = tx.send(SynthMsg::Reconfigure(Box::new(cfg)));
        }
    }

    /// Dừng ngay: bỏ đoạn đang chờ, cắt phần đang phát. Không phát `Finished`.
    pub fn stop(&self) {
        {
            let mut c = lock(&self.shared.ctl);
            c.epoch += 1;
            c.pending = 0;
            c.active = false;
            c.drained_since = None;
            c.last_active = Instant::now();
            self.shared.epoch.store(c.epoch, Ordering::SeqCst);
        }
        lock(&self.shared.buf).clear();
        self.shared.level.store(0, Ordering::Relaxed);
    }

    /// Đang có lượt đọc chưa xong.
    pub fn is_speaking(&self) -> bool {
        lock(&self.shared.ctl).active
    }

    /// Lỗi TTS online gần nhất (nếu có).
    pub fn last_online_error(&self) -> Option<String> {
        lock(&self.shared.last_online_error).clone()
    }

    /// Dừng và chờ các luồng nền kết thúc.
    pub fn shutdown(&self) {
        self.stop();
        // Đóng kênh: luồng tổng hợp thoát; luồng theo dõi thấy kênh đóng qua `epoch` = u64::MAX.
        lock(&self.tx).take();
        self.shared.epoch.store(u64::MAX, Ordering::SeqCst);
        for t in lock(&self.threads).drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Báo mức âm khi đang đọc và báo xong khi mọi đoạn đã phát hết.
fn monitor(shared: &Shared, mut emit: impl FnMut(SpeakEvent)) {
    while shared.epoch.load(Ordering::SeqCst) != u64::MAX {
        std::thread::sleep(TICK);
        let finished = {
            let mut c = lock(&shared.ctl);
            if !c.active {
                continue;
            }
            let drained = c.pending == 0 && lock(&shared.buf).is_empty();
            if !drained {
                c.drained_since = None;
                None
            } else if c.drained_since.get_or_insert_with(Instant::now).elapsed() >= DRAIN_TAIL {
                c.active = false;
                c.drained_since = None;
                c.last_active = Instant::now();
                Some(c.id)
            } else {
                None
            }
        };
        match finished {
            Some(id) => {
                shared.level.store(0, Ordering::Relaxed);
                emit(SpeakEvent::Level(0.0));
                emit(SpeakEvent::Finished(id));
            }
            None => emit(SpeakEvent::Level(f32::from_bits(shared.level.load(Ordering::Relaxed)))),
        }
    }
}

/// Luồng phát đang mở. Giữ trong luồng đã tạo nó (cpal::Stream không chuyển luồng được ở mọi backend).
struct Output {
    _stream: cpal::Stream,
    rate: u32,
}

struct SynthLoop {
    cfg: TtsConfig,
    models_dir: PathBuf,
    shared: Arc<Shared>,
    voice: Option<Voice>,
    google: Option<OnlineTts>,
    elevenlabs: Option<ElevenLabsTts>,
    edge_worker: Option<PyTtsWorker>,
    vieneu_worker: Option<PyTtsWorker>,
    online_failed_at: Option<Instant>,
    out: Option<Output>,
}

impl SynthLoop {
    fn run(mut self, rx: mpsc::Receiver<SynthMsg>, mut emit: impl FnMut(SpeakEvent)) {
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(SynthMsg::Speak(job)) => {
                    if let Err(e) = self.speak(&job) {
                        tracing::warn!("đọc thành tiếng lỗi: {e}");
                        self.abandon(job.epoch);
                        emit(SpeakEvent::Error(e.to_string()));
                    }
                }
                Ok(SynthMsg::Earcon(kind)) => {
                    if let Err(e) = self.play_earcon(kind) {
                        tracing::debug!("phát âm báo lỗi: {e}");
                    }
                }
                Ok(SynthMsg::Reconfigure(cfg)) => self.apply_config(*cfg),
                Err(RecvTimeoutError::Timeout) => self.release_idle(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn apply_config(&mut self, cfg: TtsConfig) {
        let model_changed =
            cfg.model != self.cfg.model || cfg.speed != self.cfg.speed || cfg.speaker != self.cfg.speaker;
        if model_changed {
            self.voice = None;
        }
        if cfg.online_provider != self.cfg.online_provider
            || cfg.elevenlabs_api_key != self.cfg.elevenlabs_api_key
            || cfg.elevenlabs_model != self.cfg.elevenlabs_model
            || cfg.elevenlabs_voice != self.cfg.elevenlabs_voice
            || cfg.elevenlabs_url != self.cfg.elevenlabs_url
        {
            self.elevenlabs = None;
        }
        if cfg.online_url != self.cfg.online_url || cfg.online_lang != self.cfg.online_lang {
            self.google = None;
        }
        if (cfg.offline_provider != self.cfg.offline_provider
            || cfg.tts_python != self.cfg.tts_python
            || cfg.tts_worker != self.cfg.tts_worker)
            && let Some(w) = self.vieneu_worker.take()
        {
            w.shutdown();
        }
        if (cfg.online_provider != self.cfg.online_provider
            || cfg.tts_python != self.cfg.tts_python
            || cfg.tts_worker != self.cfg.tts_worker)
            && let Some(w) = self.edge_worker.take()
        {
            w.shutdown();
        }
        if cfg.device != self.cfg.device || cfg.host != self.cfg.host {
            self.out = None;
        }
        self.cfg = cfg;
        self.online_failed_at = None;
        *lock(&self.shared.last_online_error) = None;
    }

    fn play_earcon(&mut self, kind: Earcon) -> Result<(), AudioError> {
        let out_rate = self.ensure_output(24_000)?;
        let volume = self.cfg.volume.clamp(0.0, 2.0);
        let mut samples = synthesize_earcon(kind, out_rate);
        for s in &mut samples {
            *s = (*s * volume).clamp(-1.0, 1.0);
        }
        lock(&self.shared.buf).extend(samples);
        lock(&self.shared.ctl).last_active = Instant::now();
        Ok(())
    }

    fn online_in_cooldown(&self) -> bool {
        self.online_failed_at.is_some_and(|at| at.elapsed() < ONLINE_COOLDOWN)
    }

    fn use_online(&self) -> bool {
        match self.cfg.mode {
            TtsMode::Online => true,
            TtsMode::Auto => !self.online_in_cooldown(),
            TtsMode::Offline => false,
        }
    }

    fn ensure_voice(&mut self) -> Result<(), AudioError> {
        if self.voice.is_none() {
            let t0 = Instant::now();
            self.voice = Some(Voice::new(&self.cfg, &self.models_dir)?);
            tracing::info!(ms = t0.elapsed().as_millis() as u64, "đã nạp giọng đọc Piper");
        }
        Ok(())
    }

    fn ensure_output(&mut self, preferred_rate: u32) -> Result<u32, AudioError> {
        if self.out.is_none() {
            self.out = Some(open_output(&self.cfg, preferred_rate, self.shared.clone())?);
        }
        Ok(self.out.as_ref().expect("vừa mở").rate)
    }

    fn push_pcm(&mut self, samples: &[f32], src_rate: u32, epoch: u64) -> Result<bool, AudioError> {
        if epoch != self.shared.epoch.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let out_rate = self.ensure_output(src_rate)?;
        let mut chunk = if out_rate == src_rate {
            samples.to_vec()
        } else {
            let resampler = LinearResampler::create(src_rate as i32, out_rate as i32)
                .ok_or_else(|| AudioError::Output(format!("không đổi được {src_rate} Hz sang {out_rate} Hz")))?;
            resampler.resample(samples, false)
        };
        let volume = self.cfg.volume.clamp(0.0, 2.0);
        for s in &mut chunk {
            *s = (*s * volume).clamp(-1.0, 1.0);
        }
        lock(&self.shared.buf).extend(chunk);
        Ok(true)
    }

    fn fetch_online_chunk(&mut self, chunk: &str) -> Result<(Vec<f32>, u32), AudioError> {
        match self.cfg.online_provider {
            OnlineTtsProvider::Edge => {
                if self.edge_worker.is_none() {
                    self.edge_worker = Some(PyTtsWorker::spawn(&self.cfg, "edge")?);
                }
                let voice = self.cfg.edge_voice.clone();
                let res = self.edge_worker.as_mut().expect("vừa mở").synth(chunk, &voice);
                if res.is_err()
                    && let Some(w) = self.edge_worker.take()
                {
                    // Worker có thể lỗi kết nối/pipe; đóng để lần sau dựng lại sạch.
                    w.shutdown();
                }
                res
            }
            OnlineTtsProvider::Elevenlabs => {
                if self.elevenlabs.is_none() {
                    self.elevenlabs = Some(ElevenLabsTts::new(&self.cfg)?);
                }
                self.elevenlabs.as_ref().expect("vừa tạo").synth(chunk)
            }
            OnlineTtsProvider::Google => {
                if self.google.is_none() {
                    self.google = Some(OnlineTts::new(&self.cfg));
                }
                self.google.as_ref().expect("vừa tạo").fetch_chunk(chunk)
            }
        }
    }

    fn speak(&mut self, job: &Job) -> Result<(), AudioError> {
        if job.epoch != self.shared.epoch.load(Ordering::SeqCst) {
            return Ok(());
        }
        if job.text.is_empty() {
            // Chỉ nạp trước Piper khi dùng thẳng Piper offline; không nạp VieNeu sớm để giữ RAM nhẹ.
            if self.cfg.mode == TtsMode::Offline && self.cfg.offline_provider == OfflineTtsProvider::Piper {
                self.ensure_voice()?;
            }
            lock(&self.shared.ctl).last_active = Instant::now();
            return Ok(());
        }

        if self.use_online() {
            let chunks = split_chunks(&job.text, MAX_CHUNK_CHARS);
            let mut fallback_rest: Option<String> = None;
            for (idx, chunk) in chunks.iter().enumerate() {
                if job.epoch != self.shared.epoch.load(Ordering::SeqCst) {
                    return Ok(());
                }
                match self.fetch_online_chunk(chunk) {
                    Ok((samples, rate)) => {
                        self.online_failed_at = None;
                        *lock(&self.shared.last_online_error) = None;
                        if !self.push_pcm(&samples, rate, job.epoch)? {
                            return Ok(());
                        }
                    }
                    Err(e) if self.cfg.mode == TtsMode::Auto => {
                        self.online_failed_at = Some(Instant::now());
                        *lock(&self.shared.last_online_error) = Some(e.to_string());
                        tracing::info!("TTS online ({:?}) lỗi ({e}), chuyển sang offline", self.cfg.online_provider);
                        fallback_rest = Some(chunks[idx..].join(" "));
                        break;
                    }
                    Err(e) => {
                        *lock(&self.shared.last_online_error) = Some(e.to_string());
                        return Err(e);
                    }
                }
            }
            if let Some(rest) = fallback_rest {
                self.speak_offline(&rest, job.epoch)?;
            }
        } else {
            self.speak_offline(&job.text, job.epoch)?;
        }

        let mut c = lock(&self.shared.ctl);
        if c.epoch == job.epoch {
            c.pending = c.pending.saturating_sub(1);
        }
        Ok(())
    }

    fn speak_offline(&mut self, text: &str, epoch: u64) -> Result<(), AudioError> {
        if epoch != self.shared.epoch.load(Ordering::SeqCst) {
            return Ok(());
        }
        if self.cfg.offline_provider == OfflineTtsProvider::Vieneu {
            let voice = self.cfg.vieneu_voice.clone();
            let res = (|| -> Result<(Vec<f32>, u32), AudioError> {
                if self.vieneu_worker.is_none() {
                    self.vieneu_worker = Some(PyTtsWorker::spawn(&self.cfg, "vieneu")?);
                }
                self.vieneu_worker.as_mut().expect("vừa mở").synth(text, &voice)
            })();
            match res {
                Ok((samples, rate)) => {
                    let _ = self.push_pcm(&samples, rate, epoch)?;
                    return Ok(());
                }
                Err(e) => {
                    if let Some(w) = self.vieneu_worker.take() {
                        w.shutdown();
                    }
                    tracing::warn!("VieNeu-TTS lỗi ({e}), dự phòng Piper");
                }
            }
        }
        self.ensure_voice()?;
        let voice_rate = self.voice.as_ref().expect("vừa nạp").sample_rate();
        let out_rate = self.ensure_output(voice_rate)?;
        let resampler = if out_rate == voice_rate {
            None
        } else {
            Some(
                LinearResampler::create(voice_rate as i32, out_rate as i32)
                    .ok_or_else(|| AudioError::Output(format!("không đổi được {voice_rate} Hz sang {out_rate} Hz")))?,
            )
        };
        let voice = self.voice.as_ref().expect("vừa nạp");
        let shared = self.shared.clone();
        let volume = self.cfg.volume.clamp(0.0, 2.0);
        voice.synth_streaming(text, move |samples| {
            if shared.epoch.load(Ordering::SeqCst) != epoch {
                return false;
            }
            let mut chunk = match &resampler {
                Some(r) => r.resample(samples, false),
                None => samples.to_vec(),
            };
            for s in &mut chunk {
                *s = (*s * volume).clamp(-1.0, 1.0);
            }
            lock(&shared.buf).extend(chunk);
            true
        })
    }

    /// Đoạn lỗi: bỏ cả lượt để không treo ở trạng thái đang đọc.
    fn abandon(&self, epoch: u64) {
        let mut c = lock(&self.shared.ctl);
        if c.epoch == epoch {
            c.pending = 0;
        }
    }

    fn release_idle(&mut self) {
        let idle = {
            let c = lock(&self.shared.ctl);
            if c.active { None } else { Some(c.last_active.elapsed()) }
        };
        let Some(idle) = idle else { return };
        if self.out.is_some() && idle >= OUTPUT_IDLE {
            self.out = None;
            tracing::debug!("đóng luồng phát");
        }
        let unload = self.cfg.unload_after_s;
        if unload > 0 && idle >= Duration::from_secs(u64::from(unload)) {
            if self.voice.take().is_some() {
                tracing::info!("bỏ giọng đọc Piper khỏi RAM sau {unload} s rảnh");
            }
            if let Some(w) = self.vieneu_worker.take() {
                w.shutdown();
                tracing::info!("đóng worker VieNeu-TTS khỏi RAM sau {unload} s rảnh");
            }
            if let Some(w) = self.edge_worker.take() {
                w.shutdown();
                tracing::debug!("đóng worker Edge TTS sau {unload} s rảnh");
            }
        }
    }
}

/// Mở loa. Với Pulse (PipeWire) xin đúng tần số của giọng, mono; ALSA thì theo cấu hình mặc định của thiết bị.
fn open_output(cfg: &TtsConfig, voice_rate: u32, shared: Arc<Shared>) -> Result<Output, AudioError> {
    let host = pick_host(cfg.host).map_err(|e| AudioError::Output(e.to_string()))?;
    let device = match &cfg.device {
        None => host.default_output_device(),
        Some(want) => {
            let want = want.to_lowercase();
            host.output_devices()
                .map_err(|e| AudioError::Output(e.to_string()))?
                .find(|d| d.to_string().to_lowercase().contains(&want))
        }
    }
    .ok_or_else(|| AudioError::Output(format!("không thấy loa {:?}", cfg.device)))?;
    let name = device.to_string();
    let (config, channels, rate) = if host.id() == cpal::HostId::PulseAudio {
        let c = cpal::StreamConfig {
            channels: 1,
            sample_rate: voice_rate,
            buffer_size: cpal::BufferSize::Fixed(voice_rate * OUTPUT_BUFFER_MS / 1000),
        };
        (c, 1usize, voice_rate)
    } else {
        let d = device.default_output_config().map_err(|e| AudioError::Output(format!("{name}: {e}")))?;
        let c = d.config();
        (c, usize::from(c.channels.max(1)), c.sample_rate)
    };
    let stream = device
        .build_output_stream::<f32, _, _>(
            config,
            move |data: &mut [f32], _| {
                let mut buf = lock(&shared.buf);
                let mut sum = 0.0f32;
                for frame in data.chunks_mut(channels) {
                    let s = buf.pop_front().unwrap_or(0.0);
                    sum += s * s;
                    frame.fill(s);
                }
                drop(buf);
                let frames = (data.len() / channels).max(1) as f32;
                let level = ((sum / frames).sqrt() * 4.0).min(1.0);
                shared.level.store(level.to_bits(), Ordering::Relaxed);
            },
            |e| tracing::warn!("luồng phát lỗi: {e}"),
            Some(Duration::from_secs(5)),
        )
        .map_err(|e| AudioError::Output(format!("{name}: {e}")))?;
    stream.play().map_err(|e| AudioError::Output(format!("{name}: {e}")))?;
    tracing::debug!(device = %name, rate, "đã mở luồng phát");
    Ok(Output { _stream: stream, rate })
}

/// Ghi mẫu mono ra file wav.
pub fn write_wav(path: &Path, samples: &[f32], rate: u32) -> Result<(), AudioError> {
    let p = path.to_string_lossy();
    if sherpa_onnx::write(&p, samples, rate as i32) {
        Ok(())
    } else {
        Err(AudioError::Output(format!("không ghi được {p}")))
    }
}

/// Danh sách tên thiết bị phát có thể dùng cho `tts.device`.
pub fn list_output_devices(choice: crate::HostChoice) -> Result<Vec<String>, AudioError> {
    let host = pick_host(choice).map_err(|e| AudioError::Output(e.to_string()))?;
    let devices = host.output_devices().map_err(|e| AudioError::Output(e.to_string()))?;
    Ok(devices.map(|d| d.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earcons_are_short_finite_and_quiet() {
        for kind in [Earcon::Wake, Earcon::Confirm, Earcon::Error] {
            let pcm = synthesize_earcon(kind, 24_000);
            assert!(pcm.len() > 2_000 && pcm.len() < 12_000, "{kind:?}: len={}", pcm.len());
            assert!(pcm.iter().all(|s| s.is_finite() && s.abs() <= 0.3), "{kind:?}");
        }
    }
}
