//! Nguồn âm thanh: micro qua cpal (host Pulse của PipeWire, dự phòng ALSA) hoặc file wav.
//! Mọi nguồn đưa ra các đoạn mẫu 16 kHz mono f32 qua một kênh.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use sherpa_onnx::{LinearResampler, Wave};

use crate::config::{HostChoice, InputConfig};
use crate::{AudioError, SAMPLE_RATE};

/// Nguồn vào của engine.
#[derive(Clone, Debug)]
pub enum Input {
    /// Micro theo `AudioConfig::input`.
    Microphone,
    /// File wav (mọi tần số, mono hoặc nhiều kênh). `realtime` thì phát theo nhịp thật, không thì nhanh nhất có thể.
    File { path: PathBuf, realtime: bool },
}

pub(crate) enum Chunk {
    Samples(Vec<f32>),
    /// Luồng thu báo lỗi (rút micro…); engine sẽ mở lại.
    Error(String),
    /// Hết file.
    End,
}

/// Số đoạn chờ tối đa trong kênh: với đoạn 100 ms là khoảng 25 s, đủ cho lúc nạp và chạy ASR.
const QUEUE: usize = 256;
/// Đoạn khi phát file.
const FILE_CHUNK_MS: u32 = 20;

/// Danh sách tên thiết bị thu có thể dùng cho `input.device`.
pub fn list_input_devices(choice: HostChoice) -> Result<Vec<String>, AudioError> {
    let host = pick_host(choice)?;
    let devices = host.input_devices().map_err(|e| AudioError::Input(e.to_string()))?;
    Ok(devices.map(|d| d.to_string()).collect())
}

pub(crate) fn pick_host(choice: HostChoice) -> Result<cpal::Host, AudioError> {
    let pulse = || cpal::host_from_id(cpal::HostId::PulseAudio);
    let alsa = || cpal::host_from_id(cpal::HostId::Alsa);
    let r = match choice {
        HostChoice::Pulseaudio => pulse(),
        HostChoice::Alsa => alsa(),
        HostChoice::Auto => pulse().or_else(|_| alsa()),
    };
    r.map_err(|e| AudioError::Input(format!("không mở được host âm thanh: {e}")))
}

/// Tên nguồn ảo của module khử vọng PipeWire mà `packaging/pipewire/islet-echo-cancel.conf` tạo ra.
pub const AEC_SOURCE: &str = "Islet echo-cancel";

fn find_input(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    host.input_devices().ok()?.find(|d| d.to_string() == name)
}

/// Micro đang mở. Phải giữ trong luồng đã tạo nó (cpal::Stream không chuyển luồng được ở mọi backend).
pub(crate) struct Mic {
    stream: cpal::Stream,
    pub(crate) name: String,
}

impl Mic {
    pub(crate) fn open(cfg: &InputConfig, tx: Sender<Chunk>) -> Result<Self, AudioError> {
        let host = pick_host(cfg.host)?;
        let device = match &cfg.device {
            None => {
                let aec = if cfg.prefer_aec { find_input(&host, AEC_SOURCE) } else { None };
                aec.or_else(|| host.default_input_device())
            }
            Some(want) => {
                let want = want.to_lowercase();
                host.input_devices()
                    .map_err(|e| AudioError::Input(e.to_string()))?
                    .find(|d| d.to_string().to_lowercase().contains(&want))
            }
        }
        .ok_or_else(|| AudioError::Input(format!("không thấy micro {:?}", cfg.device)))?;
        let name = device.to_string();
        let is_pulse = host.id() == cpal::HostId::PulseAudio;

        // Pulse nhận đúng 16 kHz mono và tự đổi; ALSA thì dùng cấu hình mặc định rồi tự đổi ở đây.
        let (config, channels, rate) = if is_pulse {
            let c = cpal::StreamConfig {
                channels: 1,
                sample_rate: SAMPLE_RATE,
                buffer_size: cpal::BufferSize::Fixed(SAMPLE_RATE * cfg.buffer_ms.clamp(10, 500) / 1000),
            };
            (c, 1u16, SAMPLE_RATE)
        } else {
            let d = device.default_input_config().map_err(|e| AudioError::Input(format!("{name}: {e}")))?;
            let c = d.config();
            (c, c.channels, c.sample_rate)
        };
        let mut conv = Converter::new(channels, rate)?;
        let data_tx = tx.clone();
        let err_tx = tx;
        let stream = device
            .build_input_stream::<f32, _, _>(
                config,
                move |data: &[f32], _| {
                    let out = conv.push(data);
                    if !out.is_empty()
                        && let Err(TrySendError::Full(_)) = data_tx.try_send(Chunk::Samples(out))
                    {
                        tracing::warn!("hàng đợi âm thanh đầy, bỏ một đoạn");
                    }
                },
                move |e| {
                    let _ = err_tx.try_send(Chunk::Error(e.to_string()));
                },
                Some(Duration::from_secs(5)),
            )
            .map_err(|e| AudioError::Input(format!("{name}: {e}")))?;
        stream.play().map_err(|e| AudioError::Input(format!("{name}: {e}")))?;
        tracing::info!(device = %name, pulse = is_pulse, "đã mở micro");
        Ok(Self { stream, name })
    }

    /// Dừng hoặc chạy lại luồng thu (khi tạm dừng thì GNOME tắt biểu tượng micro).
    pub(crate) fn set_running(&self, running: bool) {
        let r = if running { self.stream.play() } else { self.stream.pause() };
        if let Err(e) = r {
            tracing::warn!("không đổi trạng thái micro: {e}");
        }
    }
}

/// Gộp kênh và đổi tần số về 16 kHz.
struct Converter {
    channels: usize,
    resampler: Option<LinearResampler>,
}

impl Converter {
    fn new(channels: u16, rate: u32) -> Result<Self, AudioError> {
        let resampler = if rate == SAMPLE_RATE {
            None
        } else {
            Some(
                LinearResampler::create(rate as i32, SAMPLE_RATE as i32)
                    .ok_or_else(|| AudioError::Input(format!("không đổi được {rate} Hz sang {SAMPLE_RATE} Hz")))?,
            )
        };
        Ok(Self { channels: usize::from(channels.max(1)), resampler })
    }

    fn push(&mut self, data: &[f32]) -> Vec<f32> {
        let mono: Vec<f32> = if self.channels == 1 {
            data.to_vec()
        } else {
            data.chunks(self.channels).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect()
        };
        match &self.resampler {
            None => mono,
            Some(r) => r.resample(&mono, false),
        }
    }
}

/// Đọc file wav, đổi về 16 kHz mono.
pub fn read_wav(path: &Path) -> Result<Vec<f32>, AudioError> {
    let wave = Wave::read(&path.to_string_lossy())
        .ok_or_else(|| AudioError::Input(format!("không đọc được wav {}", path.display())))?;
    let rate = wave.sample_rate() as u32;
    let samples = wave.samples().to_vec();
    Ok(if rate == SAMPLE_RATE {
        samples
    } else {
        let r = LinearResampler::create(rate as i32, SAMPLE_RATE as i32)
            .ok_or_else(|| AudioError::Input(format!("không đổi được {rate} Hz")))?;
        r.resample(&samples, true)
    })
}

/// Phát file thành các đoạn `FILE_CHUNK_MS` trên một luồng riêng.
pub(crate) fn spawn_file(path: &Path, realtime: bool) -> Result<Receiver<Chunk>, AudioError> {
    let samples = read_wav(path)?;
    let (tx, rx) = bounded(QUEUE);
    thread::Builder::new()
        .name("islet-audio-file".into())
        .spawn(move || {
            let step = (SAMPLE_RATE * FILE_CHUNK_MS / 1000) as usize;
            let t0 = Instant::now();
            for (i, c) in samples.chunks(step).enumerate() {
                if realtime {
                    let due = t0 + Duration::from_millis(u64::from(FILE_CHUNK_MS) * i as u64);
                    if let Some(wait) = due.checked_duration_since(Instant::now()) {
                        thread::sleep(wait);
                    }
                }
                if tx.send(Chunk::Samples(c.to_vec())).is_err() {
                    return;
                }
            }
            let _ = tx.send(Chunk::End);
        })
        .map_err(|e| AudioError::Input(e.to_string()))?;
    Ok(rx)
}

pub(crate) fn mic_channel() -> (Sender<Chunk>, Receiver<Chunk>) {
    bounded(QUEUE)
}
