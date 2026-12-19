//! Mức âm 0..1 cho hiệu ứng sóng trên hòn đảo: RMS theo cửa sổ, đổi sang dBFS rồi co về 0..1.

/// dBFS ứng với mức 0 và 1.
const FLOOR_DB: f32 = -60.0;
const CEIL_DB: f32 = -10.0;

pub(crate) struct LevelMeter {
    window: usize,
    sum_sq: f64,
    count: usize,
}

impl LevelMeter {
    pub(crate) fn new(sample_rate: u32, hz: u32) -> Self {
        Self { window: (sample_rate / hz.max(1)) as usize, sum_sq: 0.0, count: 0 }
    }

    pub(crate) fn reset(&mut self) {
        self.sum_sq = 0.0;
        self.count = 0;
    }

    /// Trả các mức đã đủ cửa sổ trong đoạn này.
    pub(crate) fn push(&mut self, samples: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for &x in samples {
            self.sum_sq += f64::from(x) * f64::from(x);
            self.count += 1;
            if self.count == self.window {
                out.push(to_level((self.sum_sq / self.count as f64).sqrt() as f32));
                self.reset();
            }
        }
        out
    }
}

pub(crate) fn to_level(rms: f32) -> f32 {
    if rms <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * rms.log10();
    ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_zero_and_loud_is_one() {
        assert_eq!(to_level(0.0), 0.0);
        assert_eq!(to_level(0.5), 1.0);
        let mid = to_level(10f32.powf(-35.0 / 20.0));
        assert!((mid - 0.5).abs() < 1e-3, "{mid}");
    }

    #[test]
    fn emits_one_level_per_window() {
        let mut m = LevelMeter::new(16_000, 25);
        assert_eq!(m.push(&vec![0.1; 640 * 3 + 10]).len(), 3);
    }
}
