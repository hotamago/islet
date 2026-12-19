//! Gọi worker Python (`data/tts_worker.py`) cho Edge Neural (`edge-tts`) và VieNeu-TTS v3 Turbo (ONNX CPU).
//!
//! Mỗi engine là một tiến trình con giữ sống qua JSON-lines (stdin/stdout) để không phải nạp lại model ở từng câu.
//! Khi rảnh quá `unload_after_s`, `SynthLoop` đóng worker để trả toàn bộ RAM (nhất là ~925 MB của VieNeu).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::AudioError;
use crate::config::TtsConfig;
use crate::online_tts::decode_mp3;

static NEXT_TMP: AtomicU64 = AtomicU64::new(1);

const DEFAULT_VENV_PYTHON: &str = "/data/ai/islet/venv-tts/bin/python";
const DEFAULT_HF_HOME: &str = "/data/cache/huggingface";

/// Tìm python của venv TTS (cấu hình, `/data/ai/islet/venv-tts`, hoặc `~/.local/share/islet/venv-tts`).
pub fn resolve_tts_python(cfg: &TtsConfig) -> Option<PathBuf> {
    if let Some(p) = &cfg.tts_python {
        return p.is_file().then(|| p.clone());
    }
    let data_venv = PathBuf::from(DEFAULT_VENV_PYTHON);
    if data_venv.is_file() {
        return Some(data_venv);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let local = PathBuf::from(home).join(".local/share/islet/venv-tts/bin/python");
        if local.is_file() {
            return Some(local);
        }
    }
    None
}

/// Tìm script `tts_worker.py` (cấu hình, `ISLET_DATA_DIR`, bản đã cài cho user, `/usr/share/islet/data`, hoặc repo dev).
pub fn resolve_tts_worker(cfg: &TtsConfig) -> Option<PathBuf> {
    if let Some(p) = &cfg.tts_worker {
        return p.is_file().then(|| p.clone());
    }
    if let Some(d) = std::env::var_os("ISLET_DATA_DIR") {
        let env_p = PathBuf::from(d).join("tts_worker.py");
        if env_p.is_file() {
            return Some(env_p);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let installed = PathBuf::from(home).join(".local/share/islet/data/tts_worker.py");
        if installed.is_file() {
            return Some(installed);
        }
    }
    let system = PathBuf::from("/usr/share/islet/data/tts_worker.py");
    if system.is_file() {
        return Some(system);
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/tts_worker.py");
    dev.is_file().then_some(dev)
}

/// Kiểm tra venv TTS có sẵn cho Edge Neural không.
pub fn check_edge(cfg: &TtsConfig) -> bool {
    resolve_tts_python(cfg).is_some() && resolve_tts_worker(cfg).is_some()
}

/// Kiểm tra venv TTS có sẵn cho VieNeu-TTS không.
pub fn check_vieneu(cfg: &TtsConfig) -> bool {
    check_edge(cfg)
}

/// Liệt kê các thư mục model Piper (`tts-*`) hợp lệ trong `models_dir`.
pub fn list_piper_models(models_dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(models_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with("tts-") && path.join("tokens.txt").is_file() {
            out.push(name.to_owned());
        }
    }
    out.sort();
    out
}

/// Tiến trình worker Python đang chạy cho một engine (`"edge"` hoặc `"vieneu"`).
pub struct PyTtsWorker {
    engine: &'static str,
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl PyTtsWorker {
    pub fn spawn(cfg: &TtsConfig, engine: &'static str) -> Result<Self, AudioError> {
        let python = resolve_tts_python(cfg)
            .ok_or_else(|| AudioError::Output("chưa cài môi trường TTS (chạy scripts/setup-tts.sh)".into()))?;
        let worker = resolve_tts_worker(cfg)
            .ok_or_else(|| AudioError::Output("không tìm thấy script data/tts_worker.py".into()))?;
        let mut cmd = Command::new(&python);
        cmd.arg(&worker)
            .arg("--engine")
            .arg(engine)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if std::env::var_os("HF_HOME").is_none() {
            cmd.env("HF_HOME", DEFAULT_HF_HOME);
        }
        let mut child =
            cmd.spawn().map_err(|e| AudioError::Output(format!("không chạy được worker TTS {engine}: {e}")))?;
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().expect("stdout piped"));
        Ok(Self { engine, child, stdin, stdout })
    }

    pub fn synth(&mut self, text: &str, voice: &str) -> Result<(Vec<f32>, u32), AudioError> {
        let ext = if self.engine == "edge" { "mp3" } else { "wav" };
        let tmp_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
        let out_path = tmp_dir.join(format!("islet-tts-{}-{}-{seq}.{ext}", self.engine, std::process::id()));
        let req = serde_json::json!({
            "text": text,
            "voice": voice,
            "out": out_path.to_string_lossy(),
        });
        let stdin = self.stdin.as_mut().ok_or_else(|| AudioError::Output("worker TTS đã đóng".into()))?;
        let write_res = writeln!(stdin, "{req}").and_then(|_| stdin.flush());
        if let Err(e) = write_res {
            let _ = std::fs::remove_file(&out_path);
            return Err(AudioError::Output(format!("gửi yêu cầu worker TTS {} lỗi: {e}", self.engine)));
        }
        let mut line = String::new();
        let read_res = self.stdout.read_line(&mut line);
        let res = (|| -> Result<(Vec<f32>, u32), AudioError> {
            match read_res {
                Ok(0) => return Err(AudioError::Output(format!("worker TTS {} thoát đột ngột", self.engine))),
                Ok(_) => {}
                Err(e) => return Err(AudioError::Output(format!("đọc phản hồi worker TTS {} lỗi: {e}", self.engine))),
            }
            let val: serde_json::Value = serde_json::from_str(&line)
                .map_err(|e| AudioError::Output(format!("phản hồi worker TTS {} sai JSON: {e}", self.engine)))?;
            if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                let msg = val.get("error").and_then(|v| v.as_str()).unwrap_or("lỗi không rõ");
                return Err(AudioError::Output(format!("TTS {} lỗi: {msg}", self.engine)));
            }
            let bytes = std::fs::read(&out_path).map_err(|e| AudioError::io(&out_path, e))?;
            if ext == "mp3" { decode_mp3(&bytes) } else { decode_wav(&bytes) }
        })();
        let _ = std::fs::remove_file(&out_path);
        res
    }

    pub fn shutdown(mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for PyTtsWorker {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Đọc WAV mono/stereo PCM 16-bit hoặc float 32-bit (ví dụ 48 kHz do `soundfile` của VieNeu ghi).
pub(crate) fn decode_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32), AudioError> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AudioError::Output("file WAV không hợp lệ".into()));
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 24_000u32;
    let mut bits_per_sample = 16u16;
    let mut data: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(bytes.len());
        if id == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            channels = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]).max(1);
            sample_rate = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()).max(8_000);
            bits_per_sample = u16::from_le_bytes([bytes[pos + 14], bytes[pos + 15]]);
        } else if id == b"data" {
            data = Some(&bytes[pos..end]);
            break;
        }
        pos = end + (size & 1);
    }

    let raw = data.ok_or_else(|| AudioError::Output("file WAV thiếu chunk data".into()))?;
    let ch = usize::from(channels);
    let mut out = Vec::new();
    match (audio_format, bits_per_sample) {
        (1, 16) => {
            let frame_bytes = ch * 2;
            for frame in raw.chunks_exact(frame_bytes) {
                let mut sum = 0.0f32;
                for c in 0..ch {
                    sum += i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]) as f32 / 32768.0;
                }
                out.push(sum / ch as f32);
            }
        }
        (3, 32) => {
            let frame_bytes = ch * 4;
            for frame in raw.chunks_exact(frame_bytes) {
                let mut sum = 0.0f32;
                for c in 0..ch {
                    sum += f32::from_le_bytes(frame[c * 4..c * 4 + 4].try_into().unwrap());
                }
                out.push(sum / ch as f32);
            }
        }
        (f, b) => return Err(AudioError::Output(format!("định dạng WAV chưa hỗ trợ (format={f}, bits={b})"))),
    }
    if out.is_empty() {
        return Err(AudioError::Output("file WAV rỗng".into()));
    }
    Ok((out, sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_wav_reads_pcm16_mono_48k() {
        let mut buf = Vec::new();
        let samples: [i16; 4] = [0, 16384, -16384, 32767];
        let data_len = (samples.len() * 2) as u32;
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_len).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&48_000u32.to_le_bytes());
        buf.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        let (pcm, rate) = decode_wav(&buf).unwrap();
        assert_eq!(rate, 48_000);
        assert_eq!(pcm.len(), 4);
        assert!((pcm[1] - 0.5).abs() < 1e-3);
        assert!((pcm[2] + 0.5).abs() < 1e-3);
    }
}
