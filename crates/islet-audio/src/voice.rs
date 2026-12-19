//! Từ đánh thức theo mẫu giọng: người dùng nói từ đánh thức vài lần lúc đăng ký, rồi bộ dò so đặc trưng phổ (MFCC)
//! của âm thanh đang nghe với các mẫu đó, kéo giãn theo vài tốc độ nói. Không cần model, không phụ thuộc ngôn ngữ, và
//! nhận theo cách chính người đó phát âm nên giọng khác (video, người bên cạnh) khó làm nó bật.
//!
//! Đặc trưng: khung Hann 25 ms, bước 20 ms, FFT 512, 40 băng mel 80–7600 Hz, log năng lượng có sàn tương đối, DCT-II,
//! lấy hệ số 2–19 rồi chuẩn hoá L2 từng khung. Điểm khớp tại mỗi khung là trung bình tích vô hướng theo khung giữa mẫu
//! (đã nội suy về độ dài đó) và các khung vừa nghe, lấy cao nhất trên mọi mẫu và mọi độ dài. Số đo: `docs/audio.md`.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::wake::WakeHit;
use crate::{AudioError, SAMPLE_RATE};

/// Độ dài khung (25 ms).
const FRAME: usize = 400;
/// Bước khung (20 ms).
const HOP: usize = 320;
const NFFT: usize = 512;
const MELS: usize = 40;
/// Hệ số cepstrum dùng: 2..20 (bỏ năng lượng và độ nghiêng phổ, hai thứ đổi theo micro và âm lượng).
const COEF_FROM: usize = 2;
const DIM: usize = 18;
/// Độ dài thử so với độ dài trung bình của mẫu: nói nhanh hơn 25 % tới chậm hơn 18 %.
const SCALES: [f32; 5] = [0.75, 24.0 / 28.0, 27.0 / 28.0, 30.0 / 28.0, 33.0 / 28.0];
/// Vượt ngưỡng thì xét thêm chừng này khung để lấy đỉnh.
const PEAK_FRAMES: u64 = 3;
/// Sau một lần bắt, bỏ qua chừng này khung (0,9 s).
const LOCKOUT_FRAMES: u64 = 45;
/// Lùi điểm cuối từ đánh thức so với cuối khung đỉnh (40 ms), để câu lệnh nói liền sau không mất âm đầu.
const END_BACK: u64 = 640;

/// Ngưỡng mặc định của điểm khớp mẫu giọng.
pub const DEFAULT_VOICE_THRESHOLD: f32 = 0.80;
/// Nhãn từ khoá của lần bắt bằng mẫu giọng.
pub const VOICE_KEYWORD: &str = "VOICE";

type Feat = [f32; DIM];

/// Bộ tính MFCC.
struct Mfcc {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Mỗi băng mel: chỉ số bin đầu và trọng số các bin khác 0.
    mel: Vec<(usize, Vec<f32>)>,
    /// Hàng DCT-II của các hệ số dùng.
    dct: Vec<[f32; MELS]>,
    buf: Vec<Complex32>,
}

impl Mfcc {
    fn new() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(NFFT);
        // Hann đối xứng như numpy.hanning.
        let window =
            (0..FRAME).map(|n| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / (FRAME - 1) as f64).cos()) as f32);
        // 42 điểm cách đều trên thang mel từ 80 tới 7600 Hz; băng m là tam giác (điểm m, m+1, m+2).
        let lo = (1.0 + 80.0 / 700.0f64).ln();
        let hi = (1.0 + 7600.0 / 700.0f64).ln();
        let grid: Vec<f64> =
            (0..MELS + 2).map(|i| 700.0 * ((lo + (hi - lo) * i as f64 / (MELS + 1) as f64).exp() - 1.0)).collect();
        let mel = (0..MELS)
            .map(|m| {
                let (a, b, c) = (grid[m], grid[m + 1], grid[m + 2]);
                let w: Vec<(usize, f32)> = (0..=NFFT / 2)
                    .filter_map(|k| {
                        let f = k as f64 * f64::from(SAMPLE_RATE) / NFFT as f64;
                        let v = ((f - a) / (b - a)).min((c - f) / (c - b)).max(0.0) as f32;
                        (v > 0.0).then_some((k, v))
                    })
                    .collect();
                let first = w.first().map_or(0, |(k, _)| *k);
                (first, w.into_iter().map(|(_, v)| v).collect())
            })
            .collect();
        let dct = (COEF_FROM..COEF_FROM + DIM)
            .map(|k| {
                let mut row = [0f32; MELS];
                for (n, r) in row.iter_mut().enumerate() {
                    *r = ((2.0 / MELS as f64).sqrt()
                        * (std::f64::consts::PI * k as f64 * (2 * n + 1) as f64 / (2 * MELS) as f64).cos())
                        as f32;
                }
                row
            })
            .collect();
        Self { fft, window: window.collect(), mel, dct, buf: vec![Complex32::default(); NFFT] }
    }

    /// Đặc trưng của một khung `FRAME` mẫu.
    fn frame(&mut self, x: &[f32]) -> Feat {
        for (i, c) in self.buf.iter_mut().enumerate() {
            *c = Complex32::new(if i < FRAME { x[i] * self.window[i] } else { 0.0 }, 0.0);
        }
        self.fft.process(&mut self.buf);
        let mut p = [0f32; MELS];
        for (m, (first, w)) in self.mel.iter().enumerate() {
            p[m] = w.iter().enumerate().map(|(i, v)| v * self.buf[first + i].norm_sqr()).sum();
        }
        let floor = p.iter().copied().fold(0f32, f32::max) * 1e-5 + 1e-9;
        for v in &mut p {
            *v = v.max(floor).ln();
        }
        let mut c = [0f32; DIM];
        for (k, row) in self.dct.iter().enumerate() {
            c[k] = row.iter().zip(&p).map(|(a, b)| a * b).sum();
        }
        let norm = c.iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-5;
        c.map(|v| v / norm)
    }

    /// Đặc trưng của cả đoạn: khung bắt đầu ở 0, `HOP`, `2·HOP`… còn đủ `FRAME` mẫu.
    fn features(&mut self, x: &[f32]) -> Vec<Feat> {
        if x.len() < FRAME {
            return Vec::new();
        }
        (0..=(x.len() - FRAME) / HOP).map(|i| self.frame(&x[i * HOP..i * HOP + FRAME])).collect()
    }
}

/// Nội suy tuyến tính chuỗi khung về `len` khung, hai đầu khớp nhau (như `scipy.ndimage.zoom`, `order=1`).
fn stretch(src: &[Feat], len: usize) -> Vec<Feat> {
    let n = src.len();
    (0..len)
        .map(|i| {
            if n == 1 || len == 1 {
                return src[0];
            }
            let x = i as f64 * (n - 1) as f64 / (len - 1) as f64;
            let a = (x.floor() as usize).min(n - 1);
            let b = (a + 1).min(n - 1);
            let t = (x - a as f64) as f32;
            let mut out = [0f32; DIM];
            for d in 0..DIM {
                out[d] = src[a][d] * (1.0 - t) + src[b][d] * t;
            }
            out
        })
        .collect()
}

/// Các mẫu đã kéo giãn về từng độ dài thử.
#[derive(Clone)]
struct Bank {
    /// (độ dài, các mẫu ở độ dài đó).
    by_len: Vec<(usize, Vec<Vec<Feat>>)>,
    max_len: usize,
}

impl Bank {
    fn new(templates: &[Vec<Feat>]) -> Option<Self> {
        let templates: Vec<&Vec<Feat>> = templates.iter().filter(|t| t.len() >= 2).collect();
        if templates.is_empty() {
            return None;
        }
        let mean = templates.iter().map(|t| t.len()).sum::<usize>() as f32 / templates.len() as f32;
        let mut lens: Vec<usize> = SCALES.iter().map(|s| ((mean * s).round() as usize).max(2)).collect();
        lens.dedup();
        let by_len: Vec<(usize, Vec<Vec<Feat>>)> =
            lens.iter().map(|&l| (l, templates.iter().map(|t| stretch(t, l)).collect())).collect();
        let max_len = lens.iter().copied().max().unwrap_or(2);
        Some(Self { by_len, max_len })
    }

    /// Điểm khớp của các khung gần nhất (`hist`, khung cuối là mới nhất).
    fn score(&self, hist: &VecDeque<Feat>) -> f32 {
        let mut best = 0f32;
        for (len, temps) in &self.by_len {
            if hist.len() < *len {
                continue;
            }
            let start = hist.len() - len;
            for t in temps {
                let s: f32 = t
                    .iter()
                    .zip(hist.range(start..))
                    .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>())
                    .sum();
                best = best.max(s / *len as f32);
            }
        }
        best
    }

    /// Điểm cao nhất trên cả đoạn `x`.
    fn best_in(&self, mfcc: &mut Mfcc, x: &[f32]) -> f32 {
        let mut hist = VecDeque::with_capacity(self.max_len);
        let mut best = 0f32;
        for f in mfcc.features(x) {
            if hist.len() == self.max_len {
                hist.pop_front();
            }
            hist.push_back(f);
            best = best.max(self.score(&hist));
        }
        best
    }
}

/// Điểm từng khung của `x` với các mẫu đã cắt sẵn và độ dài cố định, không cắt tự động. Chỉ để đối chiếu với bản
/// Python khi đổi thuật toán (`examples/voice_eval.rs`).
#[doc(hidden)]
pub fn frame_scores(templates: &[Vec<f32>], lens: &[usize], x: &[f32]) -> Vec<f32> {
    let mut mfcc = Mfcc::new();
    let feats: Vec<Vec<Feat>> = templates.iter().map(|t| mfcc.features(t)).collect();
    let by_len = lens.iter().map(|&l| (l, feats.iter().map(|k| stretch(k, l)).collect())).collect();
    let bank = Bank { by_len, max_len: lens.iter().copied().max().unwrap_or(2) };
    let mut hist = VecDeque::with_capacity(bank.max_len);
    mfcc.features(x)
        .into_iter()
        .map(|f| {
            if hist.len() == bank.max_len {
                hist.pop_front();
            }
            hist.push_back(f);
            bank.score(&hist)
        })
        .collect()
}

/// Cắt phần có tiếng nói của một lần ghi mẫu: khối 10 ms có RMS từ 10 % khối to nhất trở lên, lùi đầu 20 ms.
pub fn trim_speech(x: &[f32]) -> &[f32] {
    const BLOCK: usize = 160;
    let rms: Vec<f32> =
        x.as_chunks::<BLOCK>().0.iter().map(|b| (b.iter().map(|v| v * v).sum::<f32>() / BLOCK as f32).sqrt()).collect();
    let max = rms.iter().copied().fold(0f32, f32::max);
    if max <= 0.0 {
        return &x[..0];
    }
    let loud = |r: &&f32| **r >= 0.1 * max;
    let first = rms.iter().position(|r| loud(&r)).unwrap_or(0);
    let last = rms.iter().rposition(|r| loud(&r)).unwrap_or(0);
    &x[first.saturating_sub(2) * BLOCK..(last + 1) * BLOCK]
}

/// Bộ dò từ đánh thức theo mẫu giọng, chạy liên tục trên luồng âm thanh.
pub struct VoiceSpotter {
    mfcc: Mfcc,
    bank: Bank,
    threshold: f32,
    /// Mẫu chưa đủ một khung.
    tail: Vec<f32>,
    /// Vị trí tuyệt đối của mẫu đầu tiên đưa vào từ lần reset trước.
    origin: Option<u64>,
    /// Số khung đã tính từ lần reset trước.
    frames: u64,
    hist: VecDeque<Feat>,
    /// Khung vượt ngưỡng đầu tiên đang xét đỉnh: (khung đỉnh, điểm đỉnh, khung xét cuối).
    candidate: Option<(u64, f32, u64)>,
    lock_until: u64,
    /// Điểm cao nhất từ lần [`VoiceSpotter::take_peak`] trước, cho chế độ nghe thử.
    peak: f32,
}

impl VoiceSpotter {
    /// Tạo từ các đoạn ghi mẫu (16 kHz mono, mỗi đoạn một lần nói từ đánh thức, có thể kèm im lặng hai đầu).
    pub fn new(samples: &[Vec<f32>], threshold: f32) -> Result<Self, AudioError> {
        let mut mfcc = Mfcc::new();
        let templates: Vec<Vec<Feat>> = samples.iter().map(|s| mfcc.features(trim_speech(s))).collect();
        let bank = Bank::new(&templates).ok_or_else(|| AudioError::Config("mẫu giọng rỗng hoặc quá ngắn".into()))?;
        Ok(Self {
            mfcc,
            hist: VecDeque::with_capacity(bank.max_len),
            bank,
            threshold,
            tail: Vec::with_capacity(FRAME + 1600),
            origin: None,
            frames: 0,
            candidate: None,
            lock_until: 0,
            peak: 0.0,
        })
    }

    /// Đọc các file wav mẫu giọng.
    pub fn from_files<P: AsRef<Path>>(paths: &[P], threshold: f32) -> Result<Self, AudioError> {
        let samples = paths.iter().map(|p| crate::source::read_wav(p.as_ref())).collect::<Result<Vec<_>, _>>()?;
        Self::new(&samples, threshold)
    }

    /// Đưa thêm mẫu; trả lần bắt nếu có. `pos_after` là vị trí tuyệt đối sau đoạn này.
    pub fn accept(&mut self, samples: &[f32], pos_after: u64) -> Option<WakeHit> {
        let origin = *self.origin.get_or_insert(pos_after.saturating_sub(samples.len() as u64));
        self.tail.extend_from_slice(samples);
        let mut hit = None;
        let mut used = 0;
        while self.tail.len() - used >= FRAME {
            let f = self.mfcc.frame(&self.tail[used..used + FRAME]);
            used += HOP;
            let j = self.frames;
            self.frames += 1;
            if self.hist.len() == self.bank.max_len {
                self.hist.pop_front();
            }
            self.hist.push_back(f);
            let s = self.bank.score(&self.hist);
            self.peak = self.peak.max(s);
            if hit.is_some() || j < self.lock_until {
                continue;
            }
            match &mut self.candidate {
                Some((best_j, best_s, last)) => {
                    if s > *best_s {
                        (*best_j, *best_s) = (j, s);
                    }
                    if j >= *last {
                        let p = *best_j;
                        tracing::debug!(score = *best_s, frame = p, "mẫu giọng khớp");
                        let end = origin + p * HOP as u64 + FRAME as u64;
                        hit = Some(WakeHit {
                            keyword: VOICE_KEYWORD.into(),
                            end_sample: end.saturating_sub(END_BACK).min(pos_after),
                        });
                        self.candidate = None;
                        self.lock_until = p + LOCKOUT_FRAMES;
                    }
                }
                None if s >= self.threshold => self.candidate = Some((j, s, j + PEAK_FRAMES)),
                None => {}
            }
        }
        self.tail.drain(..used);
        hit
    }

    /// Bỏ trạng thái (cổng VAD đóng, sau một lần bắt): lần sau tính lại từ đầu.
    pub fn reset(&mut self) {
        self.tail.clear();
        self.origin = None;
        self.frames = 0;
        self.hist.clear();
        self.candidate = None;
        self.lock_until = 0;
    }

    /// Điểm cao nhất kể từ lần gọi trước, rồi đặt lại.
    pub fn take_peak(&mut self) -> f32 {
        std::mem::take(&mut self.peak)
    }

    pub fn threshold(&self) -> f32 {
        self.threshold
    }
}

/// Kết quả một lần nói trong lúc ghi mẫu.
#[derive(Clone, Debug, PartialEq)]
pub enum EnrollStep {
    /// Nhận mẫu; `count` là số mẫu đã có.
    Accepted { count: usize },
    /// Không nhận, kèm lý do để hiện cho người dùng; `count` là số mẫu đã có.
    Rejected { count: usize, reason: String },
}

/// Gom các lần ghi mẫu, kiểm từng lần.
pub struct Enrollment {
    mfcc: Mfcc,
    /// Đoạn VAD cắt ra (giữ nguyên, để đổi thuật toán sau này không phải ghi lại).
    clips: Vec<Vec<f32>>,
    feats: Vec<Vec<Feat>>,
    needed: usize,
}

/// Mẫu ngắn hơn thế này (sau khi cắt) thì không đủ để so.
const MIN_SPEECH: usize = SAMPLE_RATE as usize / 4;
/// Mẫu dài hơn thế này thường là cả câu, không phải một lần gọi.
const MAX_SPEECH: usize = SAMPLE_RATE as usize * 8 / 5;
/// Đỉnh nhỏ hơn thế này thì quá nhỏ.
const MIN_PEAK: f32 = 0.03;
/// Mẫu mới khớp với các mẫu trước dưới mức này thì khác hẳn, từ chối ngay. Để thấp vì điểm giữa hai lần gọi thật đổi
/// theo đường micro: có khử vọng và lọc ồn thì 0,72 trở lên, micro thô chỉ 0,61–0,76. Câu khác nói lọt qua mức này thì
/// bị luật mẫu lạc loài ([`OUTLIER_GAP`]) bắt khi đủ mẫu.
const MIN_AGREEMENT: f32 = 0.55;
/// Khi đủ mẫu, mỗi mẫu được so với các mẫu còn lại. Mẫu thấp nhất kém trung vị của các mẫu kia từ mức này trở lên thì
/// là lần nói khác (câu khác, ho, tiếng người khác): bỏ nó, xin thêm một lần. Đo trên giọng thật: bộ toàn lần gọi thật
/// cách nhau tối đa 0,055; bộ có một câu khác ("chụp màn hình", câu nói thường) cách 0,089 trở lên, cả micro thô lẫn
/// nguồn khử vọng.
const OUTLIER_GAP: f32 = 0.07;

impl Enrollment {
    pub fn new(needed: usize) -> Self {
        Self { mfcc: Mfcc::new(), clips: Vec::new(), feats: Vec::new(), needed }
    }

    pub fn needed(&self) -> usize {
        self.needed
    }

    pub fn count(&self) -> usize {
        self.clips.len()
    }

    pub fn complete(&self) -> bool {
        self.clips.len() >= self.needed
    }

    /// Xét một đoạn VAD cắt ra.
    pub fn push(&mut self, clip: &[f32]) -> EnrollStep {
        let count = self.clips.len();
        let reject = |reason: &str| EnrollStep::Rejected { count, reason: reason.into() };
        if self.complete() {
            return reject("đã đủ mẫu");
        }
        let peak = clip.iter().fold(0f32, |m, v| m.max(v.abs()));
        if peak < MIN_PEAK {
            return reject("Nhỏ quá: nói to hơn hoặc lại gần micro");
        }
        let speech = trim_speech(clip);
        if speech.len() < MIN_SPEECH {
            return reject("Ngắn quá: nói đủ cả từ đánh thức");
        }
        if speech.len() > MAX_SPEECH {
            return reject("Dài quá: chỉ nói từ đánh thức rồi dừng");
        }
        let feats = self.mfcc.features(speech);
        if let Some(bank) = Bank::new(&self.feats) {
            let agree = bank.best_in(&mut self.mfcc, clip);
            tracing::debug!(agree, "mẫu giọng mới so với các mẫu trước");
            if agree < MIN_AGREEMENT {
                return reject("Khác các lần trước: nói lại giống lúc nãy, hoặc Huỷ rồi ghi lại từ đầu");
            }
        }
        self.clips.push(clip.to_vec());
        self.feats.push(feats);
        if self.complete()
            && let Some(i) = self.outlier()
        {
            self.clips.remove(i);
            self.feats.remove(i);
            return EnrollStep::Rejected {
                count: self.clips.len(),
                reason: "Một lần nói khác hẳn các lần còn lại nên đã bỏ: nói thêm một lần".into(),
            };
        }
        EnrollStep::Accepted { count: self.clips.len() }
    }

    /// Điểm của từng mẫu khi so với bộ dò dựng từ các mẫu còn lại.
    fn leave_one_out(&mut self) -> Vec<f32> {
        (0..self.clips.len())
            .map(|i| {
                let others: Vec<Vec<Feat>> =
                    self.feats.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f.clone()).collect();
                Bank::new(&others).map_or(0.0, |bank| bank.best_in(&mut self.mfcc, &self.clips[i]))
            })
            .collect()
    }

    /// Mẫu lạc loài (xem [`OUTLIER_GAP`]), nếu có.
    fn outlier(&mut self) -> Option<usize> {
        let loo = self.leave_one_out();
        if loo.len() < 3 {
            return None;
        }
        let (worst, &low) = loo.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1))?;
        let mut rest: Vec<f32> = loo.iter().enumerate().filter(|(i, _)| *i != worst).map(|(_, v)| *v).collect();
        rest.sort_by(f32::total_cmp);
        let n = rest.len();
        let median = if n % 2 == 1 { rest[n / 2] } else { (rest[n / 2 - 1] + rest[n / 2]) / 2.0 };
        tracing::debug!(?loo, median, "so từng mẫu giọng với các mẫu còn lại");
        (median - low >= OUTLIER_GAP).then_some(worst)
    }

    /// Độ đều của các mẫu: mỗi mẫu so với bộ dò dựng từ các mẫu còn lại, lấy điểm thấp nhất. Thấp hơn ngưỡng thì
    /// chính người đó nói cũng có lần không bắt.
    pub fn consistency(&mut self) -> f32 {
        self.leave_one_out().into_iter().reduce(f32::min).unwrap_or(0.0)
    }

    /// Các đoạn đã nhận.
    pub fn into_clips(self) -> Vec<Vec<f32>> {
        self.clips
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freqs: &[(f32, f32)], secs: f32) -> Vec<f32> {
        // Chuỗi các âm (tần số, thời lượng tương đối) để có phổ đổi theo thời gian như một từ.
        let n = (secs * SAMPLE_RATE as f32) as usize;
        let total: f32 = freqs.iter().map(|(_, d)| d).sum();
        let mut out = Vec::with_capacity(n);
        for (f, d) in freqs {
            let m = (n as f32 * d / total) as usize;
            for i in 0..m {
                let t = out.len() as f32 / SAMPLE_RATE as f32;
                let env = (std::f32::consts::PI * i as f32 / m as f32).sin();
                out.push(0.3 * env * ((2.0 * std::f32::consts::PI * f * t).sin() + 0.5 * (6.0 * f * t).sin()));
            }
        }
        out
    }

    fn padded(x: &[f32]) -> Vec<f32> {
        let mut v = vec![0f32; 4000];
        v.extend_from_slice(x);
        v.extend(std::iter::repeat_n(0f32, 8000));
        v
    }

    #[test]
    fn stretch_keeps_ends() {
        let mut a = [0f32; DIM];
        let mut b = [0f32; DIM];
        a[0] = 1.0;
        b[1] = 1.0;
        let s = stretch(&[a, b], 5);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], a);
        assert_eq!(s[4], b);
        assert!((s[2][0] - 0.5).abs() < 1e-6 && (s[2][1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn trim_keeps_the_loud_part() {
        let word = tone(&[(300.0, 1.0)], 0.5);
        let clip = padded(&word);
        let t = trim_speech(&clip);
        assert!(t.len() >= 6000 && t.len() <= 8400, "{}", t.len());
    }

    #[test]
    fn spots_the_enrolled_sound_not_another() {
        let word = |k: f32| tone(&[(300.0 * k, 1.0), (900.0 * k, 1.0), (500.0 * k, 1.5)], 0.6);
        let samples: Vec<Vec<f32>> = [1.0, 1.02, 0.98].iter().map(|k| padded(&word(*k))).collect();
        let mut spotter = VoiceSpotter::new(&samples, DEFAULT_VOICE_THRESHOLD).unwrap();
        let other = padded(&tone(&[(2000.0, 1.0), (150.0, 1.0)], 0.6));
        let feed = |s: &mut VoiceSpotter, pos: &mut u64, x: &[f32]| {
            let mut hits = Vec::new();
            for c in x.chunks(1600) {
                *pos += c.len() as u64;
                hits.extend(s.accept(c, *pos));
            }
            hits
        };
        let mut pos = 0u64;
        assert!(feed(&mut spotter, &mut pos, &other).is_empty(), "âm khác không được bắt");
        let start = pos;
        let hits = feed(&mut spotter, &mut pos, &padded(&word(1.01)));
        assert_eq!(hits.len(), 1, "{hits:?}");
        // Cuối từ ở 0,25 s đệm + 0,6 s từ = 13600 mẫu; đuôi âm nhỏ dần nên mẫu đã cắt ngắn hơn, đỉnh có thể sớm hơn.
        let end = hits[0].end_sample - start;
        assert!((11000..=14400).contains(&end), "{end}");
        assert_eq!(hits[0].keyword, VOICE_KEYWORD);
    }

    #[test]
    fn enrollment_rejects_bad_takes() {
        let word = |k: f32| padded(&tone(&[(300.0 * k, 1.0), (900.0 * k, 1.0), (500.0 * k, 1.5)], 0.6));
        let mut e = Enrollment::new(3);
        assert!(matches!(e.push(&vec![0.001; 16000]), EnrollStep::Rejected { count: 0, .. }), "nhỏ quá");
        assert!(matches!(e.push(&padded(&tone(&[(300.0, 1.0)], 0.1))), EnrollStep::Rejected { .. }), "ngắn quá");
        assert!(matches!(e.push(&padded(&tone(&[(300.0, 1.0)], 2.5))), EnrollStep::Rejected { .. }), "dài quá");
        assert_eq!(e.push(&word(1.0)), EnrollStep::Accepted { count: 1 });
        let other = padded(&tone(&[(2500.0, 1.0), (120.0, 1.0)], 0.6));
        assert!(matches!(e.push(&other), EnrollStep::Rejected { .. }), "khác các lần trước");
        assert_eq!(e.push(&word(1.02)), EnrollStep::Accepted { count: 2 });
        assert_eq!(e.push(&word(0.98)), EnrollStep::Accepted { count: 3 });
        assert!(e.complete());
        assert!(e.consistency() > DEFAULT_VOICE_THRESHOLD);
        assert_eq!(e.into_clips().len(), 3);
    }

    #[test]
    fn enrollment_drops_an_outlier_when_complete() {
        let word = |k: f32| padded(&tone(&[(300.0 * k, 1.0), (900.0 * k, 1.0), (500.0 * k, 1.5)], 0.6));
        // Gần giống (qua mức từ chối ngay) nhưng phần cuối khác: như nói một câu khác cùng độ dài.
        let near = padded(&tone(&[(300.0, 1.0), (900.0, 1.0), (700.0, 1.5)], 0.6));
        let mut e = Enrollment::new(4);
        for k in [1.0, 1.02, 0.98] {
            assert!(matches!(e.push(&word(k)), EnrollStep::Accepted { .. }));
        }
        assert!(matches!(e.push(&near), EnrollStep::Rejected { count: 3, .. }), "mẫu lạc loài bị bỏ khi đủ mẫu");
        assert!(!e.complete());
        assert_eq!(e.push(&word(1.01)), EnrollStep::Accepted { count: 4 });
        assert!(e.complete());
    }
}
