//! Cắt câu bằng Silero VAD của sherpa-onnx: báo lúc bắt đầu nói và trả cả đoạn khi nói xong.

use std::path::Path;

use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::config::VadConfig;
use crate::models::{model_dir, path_str, pick_onnx};
use crate::{AudioError, SAMPLE_RATE};

/// Cửa sổ của Silero ở 16 kHz.
const WINDOW: usize = 512;
/// Lấy thêm âm thanh thật sau câu (phần im lặng VAD đã nghe) cho ASR khỏi cụt âm cuối.
const POST_ROLL_MS: u32 = 300;
/// Đoạn nói liền từ phần mồi sang (không ngắt hơi sau từ đánh thức) mà phần sau mồi ngắn hơn thế này thì coi là đuôi
/// từ đánh thức, bỏ. Bộ dò hay báo cuối từ sớm vài trăm ms; câu lệnh nói liền thường dài hơn 0,5 s.
const WARM_TAIL_MIN_MS: u32 = 400;

#[derive(Debug, PartialEq)]
pub(crate) enum VadEvent {
    SpeechStart,
    /// Một câu đã xong (kèm phần đệm phía trước).
    Segment(Vec<f32>),
}

pub(crate) struct Endpointer {
    vad: VoiceActivityDetector,
    pending: Vec<f32>,
    /// Âm thanh đã đưa vào từ lần reset, để lấy phần đệm trước câu. `audio[0]` ứng với mẫu `offset`.
    audio: Vec<f32>,
    offset: usize,
    speaking: bool,
    pre_roll: usize,
    post_roll: usize,
    /// Đoạn trả về không bắt đầu trước vị trí này (cuối phần mồi của [`Endpointer::warm_up`]).
    floor: usize,
    /// Đoạn bị cắt ở `floor` mà phần nói còn lại ngắn hơn thế này thì bỏ (đuôi từ đánh thức).
    warm_tail: usize,
}

impl Endpointer {
    pub(crate) fn new(cfg: &VadConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        let ms = |v: u32| v as f32 / 1000.0;
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: path_str(&pick_onnx(&dir, "silero", None, false)?),
                threshold: cfg.threshold,
                min_silence_duration: ms(cfg.endpoint_silence_ms),
                min_speech_duration: ms(cfg.min_speech_ms),
                window_size: WINDOW as i32,
                max_speech_duration: ms(cfg.max_utterance_ms),
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        let buffer_sec = ms(cfg.max_utterance_ms) + 5.0;
        let vad = VoiceActivityDetector::create(&config, buffer_sec)
            .ok_or_else(|| AudioError::Model(format!("không tạo được VAD từ {}", dir.display())))?;
        Ok(Self {
            vad,
            pending: Vec::with_capacity(WINDOW * 4),
            audio: Vec::new(),
            offset: 0,
            speaking: false,
            pre_roll: (SAMPLE_RATE * cfg.pre_roll_ms / 1000) as usize,
            post_roll: (SAMPLE_RATE * POST_ROLL_MS / 1000) as usize,
            floor: 0,
            warm_tail: (SAMPLE_RATE * WARM_TAIL_MIN_MS / 1000) as usize,
        })
    }

    pub(crate) fn reset(&mut self) {
        self.vad.reset();
        self.pending.clear();
        self.audio.clear();
        self.offset = 0;
        self.speaking = false;
        self.floor = 0;
    }

    /// Mồi Silero bằng âm thanh ngay trước điểm bắt đầu nghe (gọi ngay sau `reset`). Câu nói liền sau từ đánh thức
    /// không có khoảng lặng, VAD bắt đầu giữa chừng thì không nhận ra; có phần mồi thì VAD đang ở trạng thái "đang nói"
    /// từ đầu. Đoạn trả về không lấy phần mồi, và phần nói sau mồi ngắn hơn `WARM_TAIL_MIN_MS` (đuôi từ đánh thức) thì bỏ.
    pub(crate) fn warm_up(&mut self, samples: &[f32]) {
        let _ = self.accept(samples);
        // Đang nói dở lúc hết mồi là từ đánh thức: giữ trạng thái "đang nói" nhưng không báo `SpeechStart`, để đuôi từ
        // đánh thức bị bỏ không tính là người dùng đã nói (vẫn báo `NoSpeech` khi im lặng sau đó).
        self.floor = self.offset + self.audio.len() - self.pending.len();
    }

    pub(crate) fn speaking(&self) -> bool {
        self.speaking
    }

    pub(crate) fn accept(&mut self, samples: &[f32]) -> Vec<VadEvent> {
        let mut events = Vec::new();
        self.audio.extend_from_slice(samples);
        self.pending.extend_from_slice(samples);
        let mut used = 0;
        while self.pending.len() - used >= WINDOW {
            self.vad.accept_waveform(&self.pending[used..used + WINDOW]);
            used += WINDOW;
            if !self.speaking && self.vad.detected() {
                self.speaking = true;
                events.push(VadEvent::SpeechStart);
            }
            self.drain_segments(&mut events);
        }
        self.pending.drain(..used);
        self.trim();
        events
    }

    /// Ép kết thúc câu đang nói dở (hết giờ, hết file).
    pub(crate) fn flush(&mut self) -> Option<Vec<f32>> {
        self.vad.flush();
        let mut events = Vec::new();
        self.drain_segments(&mut events);
        events.into_iter().find_map(|e| match e {
            VadEvent::Segment(s) => Some(s),
            VadEvent::SpeechStart => None,
        })
    }

    fn drain_segments(&mut self, events: &mut Vec<VadEvent>) {
        while let Some(seg) = self.vad.front() {
            let start = usize::try_from(seg.start()).unwrap_or(0);
            let end = start + seg.samples().len();
            if start < self.floor && end < self.floor + self.warm_tail {
                // Câu xong trong phần mồi, hoặc chỉ còn đuôi ngắn sau mồi.
                self.vad.pop();
                self.speaking = false;
                continue;
            }
            let from = start.saturating_sub(self.pre_roll).max(self.offset).max(self.floor);
            let mut out = Vec::with_capacity(seg.samples().len() + self.pre_roll);
            if from < start {
                out.extend_from_slice(&self.audio[from - self.offset..start - self.offset]);
            }
            out.extend_from_slice(&seg.samples()[from.saturating_sub(start)..]);
            let avail = (self.offset + self.audio.len()).saturating_sub(end.max(self.offset));
            if end >= self.offset && avail > 0 {
                let from = end - self.offset;
                out.extend_from_slice(&self.audio[from..from + avail.min(self.post_roll)]);
            }
            self.vad.pop();
            self.speaking = false;
            events.push(VadEvent::Segment(out));
        }
    }

    /// Không giữ âm thanh cũ khi đang im lặng (chế độ chen ngang có thể chạy rất lâu).
    fn trim(&mut self) {
        // VAD báo bắt đầu nói trễ hơn điểm bắt đầu thật (cần đủ min_speech), nên giữ dư 1 s.
        let keep = self.pre_roll + SAMPLE_RATE as usize;
        if !self.speaking && self.audio.len() > SAMPLE_RATE as usize * 2 + keep {
            let cut = self.audio.len() - keep;
            self.audio.drain(..cut);
            self.offset += cut;
        }
    }
}

/// Cổng tiếng nói cho KWS: Silero rẻ hơn KWS nhiều, nên chỉ chạy KWS khi có người nói.
/// Mở khi VAD thấy tiếng nói, đóng sau `HANGOVER_MS` không có tiếng nói.
pub(crate) struct SpeechGate {
    vad: VoiceActivityDetector,
    pending: Vec<f32>,
    open: bool,
    quiet: usize,
    hangover: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GateChange {
    Opened,
    Closed,
    Same,
}

/// Nhạy hơn ngưỡng cắt câu để không lỡ âm đầu của từ đánh thức.
const GATE_THRESHOLD: f32 = 0.3;
const GATE_MIN_SPEECH_MS: u32 = 100;
const HANGOVER_MS: u32 = 1500;

impl SpeechGate {
    pub(crate) fn new(cfg: &VadConfig, models_dir: &Path) -> Result<Self, AudioError> {
        let dir = model_dir(models_dir, &cfg.model)?;
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: path_str(&pick_onnx(&dir, "silero", None, false)?),
                threshold: GATE_THRESHOLD,
                min_silence_duration: 0.25,
                min_speech_duration: GATE_MIN_SPEECH_MS as f32 / 1000.0,
                window_size: WINDOW as i32,
                max_speech_duration: 20.0,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        let vad = VoiceActivityDetector::create(&config, 30.0)
            .ok_or_else(|| AudioError::Model(format!("không tạo được VAD từ {}", dir.display())))?;
        Ok(Self {
            vad,
            pending: Vec::with_capacity(WINDOW * 4),
            open: false,
            quiet: 0,
            hangover: (SAMPLE_RATE * HANGOVER_MS / 1000) as usize,
        })
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn reset(&mut self) {
        self.vad.reset();
        self.pending.clear();
        self.open = false;
        self.quiet = 0;
    }

    pub(crate) fn accept(&mut self, samples: &[f32]) -> GateChange {
        let was = self.open;
        self.pending.extend_from_slice(samples);
        let mut used = 0;
        while self.pending.len() - used >= WINDOW {
            self.vad.accept_waveform(&self.pending[used..used + WINDOW]);
            used += WINDOW;
            if self.vad.detected() {
                self.open = true;
                self.quiet = 0;
            } else if self.open {
                self.quiet += WINDOW;
                if self.quiet >= self.hangover {
                    self.open = false;
                }
            }
        }
        self.pending.drain(..used);
        // Cổng không cần các đoạn VAD cắt ra; bỏ để không đầy bộ nhớ.
        while !self.vad.is_empty() {
            self.vad.pop();
        }
        match (was, self.open) {
            (false, true) => GateChange::Opened,
            (true, false) => GateChange::Closed,
            _ => GateChange::Same,
        }
    }
}
