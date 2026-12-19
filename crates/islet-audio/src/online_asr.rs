//! Nhận dạng giọng nói trực tuyến qua Groq Whisper (free tier) và ElevenLabs Scribe.
//! Mã hoá PCM 16 kHz mono thành WAV 16-bit và gửi `multipart/form-data` thuần Rust bằng `ureq`.

use std::time::Duration;

use crate::asr::normalize;
use crate::config::AsrConfig;
use crate::{AudioError, SAMPLE_RATE};

pub const DEFAULT_GROQ_ASR_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
pub const DEFAULT_ELEVENLABS_BASE_URL: &str = "https://api.elevenlabs.io";
const BOUNDARY: &str = "----IsletAudioFormBoundary98f1a2";

/// Mã hoá mẫu PCM `f32` (-1..1) mono thành file WAV PCM 16-bit chuẩn.
pub fn encode_wav_pcm16(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM header size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let q = (clamped * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

fn build_multipart(fields: &[(&str, &str)], file_field: &str, filename: &str, wav: &[u8]) -> (String, Vec<u8>) {
    let mut body = Vec::with_capacity(wav.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{file_field}\"; filename=\"{filename}\"\r\n").as_bytes(),
    );
    body.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={BOUNDARY}"), body)
}

fn extract_json_error(body: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    let msg = val
        .get("detail")
        .and_then(|d| d.get("message").and_then(|v| v.as_str()).or_else(|| d.as_str()))
        .or_else(|| val.get("error").and_then(|e| e.get("message").and_then(|v| v.as_str()).or_else(|| e.as_str())))?;
    let msg = msg.trim();
    (!msg.is_empty()).then(|| msg.to_owned())
}

fn parse_text_response(body: &str) -> Result<String, AudioError> {
    let val: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| AudioError::Output(format!("phản hồi ASR online không phải JSON: {e}")))?;
    let raw = val
        .get("text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AudioError::Output("phản hồi ASR online thiếu trường text".into()))?;
    Ok(normalize(raw))
}

/// Bộ nhận dạng trực tuyến dùng Groq Whisper API (tương thích OpenAI Audio Transcriptions).
pub struct GroqAsr {
    agent: ureq::Agent,
    url: String,
    api_key: String,
    model: String,
    language: String,
}

impl GroqAsr {
    pub fn new(cfg: &AsrConfig) -> Result<Self, AudioError> {
        let api_key = cfg
            .groq_api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AudioError::Output("chưa nhập API key Groq".into()))?
            .to_owned();
        let url =
            cfg.groq_url.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(DEFAULT_GROQ_ASR_URL).to_owned();
        let model = cfg.groq_model.trim();
        let model = if model.is_empty() { "whisper-large-v3-turbo" } else { model }.to_owned();
        let read_timeout = Duration::from_millis(cfg.online_timeout_ms.max(4000));
        let agent =
            ureq::AgentBuilder::new().timeout_connect(Duration::from_millis(2000)).timeout_read(read_timeout).build();
        Ok(Self { agent, url, api_key, model, language: cfg.language.trim().to_owned() })
    }

    pub fn transcribe(&self, samples: &[f32]) -> Result<String, AudioError> {
        let wav = encode_wav_pcm16(samples, SAMPLE_RATE);
        let mut fields = vec![
            ("model", self.model.as_str()),
            ("response_format", "json"),
            ("prompt", "Tiếng Việt và English mixed speech."),
        ];
        if !self.language.is_empty() {
            fields.push(("language", self.language.as_str()));
        }
        let (ct, body) = build_multipart(&fields, "file", "audio.wav", &wav);
        let resp = match self
            .agent
            .post(&self.url)
            .set("Authorization", &format!("Bearer {}", self.api_key))
            .set("Content-Type", &ct)
            .send_bytes(&body)
        {
            Ok(r) => r,
            Err(ureq::Error::Status(code, resp)) => {
                let detail = resp.into_string().ok().and_then(|s| extract_json_error(&s));
                return match detail {
                    Some(msg) => Err(AudioError::Output(format!("Groq ASR lỗi (HTTP {code}): {msg}"))),
                    None => Err(AudioError::Output(format!("Groq ASR trả HTTP {code}"))),
                };
            }
            Err(e) => return Err(AudioError::Output(format!("Groq ASR lỗi kết nối: {e}"))),
        };
        let text = resp.into_string().map_err(|e| AudioError::Output(format!("đọc phản hồi Groq ASR lỗi: {e}")))?;
        parse_text_response(&text)
    }
}

/// Bộ nhận dạng trực tuyến dùng ElevenLabs Scribe (`POST /v1/speech-to-text`).
pub struct ElevenLabsAsr {
    agent: ureq::Agent,
    base_url: String,
    api_key: String,
    model: String,
    language: String,
}

impl ElevenLabsAsr {
    pub fn new(cfg: &AsrConfig) -> Result<Self, AudioError> {
        let api_key = cfg
            .elevenlabs_api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AudioError::Output("chưa nhập API key ElevenLabs".into()))?
            .to_owned();
        let base_url = cfg
            .elevenlabs_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_ELEVENLABS_BASE_URL)
            .trim_end_matches('/')
            .to_owned();
        let model = cfg.elevenlabs_model.trim();
        let model = if model.is_empty() { "scribe_v2" } else { model }.to_owned();
        let read_timeout = Duration::from_millis(cfg.online_timeout_ms.max(4000));
        let agent =
            ureq::AgentBuilder::new().timeout_connect(Duration::from_millis(2000)).timeout_read(read_timeout).build();
        Ok(Self { agent, base_url, api_key, model, language: cfg.language.trim().to_owned() })
    }

    pub fn transcribe(&self, samples: &[f32]) -> Result<String, AudioError> {
        let wav = encode_wav_pcm16(samples, SAMPLE_RATE);
        let mut fields = vec![("model_id", self.model.as_str())];
        if !self.language.is_empty() {
            fields.push(("language_code", self.language.as_str()));
        }
        let (ct, body) = build_multipart(&fields, "file", "audio.wav", &wav);
        let url = format!("{}/v1/speech-to-text", self.base_url);
        let resp =
            match self.agent.post(&url).set("xi-api-key", &self.api_key).set("Content-Type", &ct).send_bytes(&body) {
                Ok(r) => r,
                Err(ureq::Error::Status(code, resp)) => {
                    let detail = resp.into_string().ok().and_then(|s| extract_json_error(&s));
                    return match detail {
                        Some(msg) => Err(AudioError::Output(format!("ElevenLabs STT lỗi (HTTP {code}): {msg}"))),
                        None => Err(AudioError::Output(format!("ElevenLabs STT trả HTTP {code}"))),
                    };
                }
                Err(e) => return Err(AudioError::Output(format!("ElevenLabs STT lỗi kết nối: {e}"))),
            };
        let text =
            resp.into_string().map_err(|e| AudioError::Output(format!("đọc phản hồi ElevenLabs STT lỗi: {e}")))?;
        parse_text_response(&text)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn encode_wav_header_is_valid_pcm16_mono() {
        let wav = encode_wav_pcm16(&[0.0, 0.5, -0.5, 1.0], 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(wav.len(), 44 + 8);
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> Vec<u8> {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
        let mut all = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buf[..n]);
            if let Some(pos) = all.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&all[..pos]).to_ascii_lowercase();
                let want = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok());
                if let Some(len) = want
                    && all.len() >= pos + 4 + len
                {
                    break;
                }
            }
        }
        all
    }

    #[test]
    fn groq_and_elevenlabs_send_multipart_and_parse_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let responses = [
                ("200 OK", r#"{"text":"Mở Terminal giúp tôi"}"#),
                ("401 Unauthorized", r#"{"error":{"message":"Invalid API key"}}"#),
                ("200 OK", r#"{"text":"Check git status đi"}"#),
                ("401 Unauthorized", r#"{"detail":{"message":"missing speech_to_text permission"}}"#),
            ];
            for (status, body) in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let req = read_http_request(&mut stream);
                    let _ = tx.send(String::from_utf8_lossy(&req).into_owned());
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            }
        });

        let groq_cfg = AsrConfig {
            groq_url: Some(format!("http://{addr}/openai/v1/audio/transcriptions")),
            groq_api_key: Some("gsk-test".into()),
            groq_model: "whisper-large-v3-turbo".into(),
            online_timeout_ms: 2000,
            ..Default::default()
        };
        let groq = GroqAsr::new(&groq_cfg).unwrap();
        assert_eq!(groq.transcribe(&[0.0; 160]).unwrap(), "mở terminal giúp tôi");
        let req1 = rx.recv().unwrap();
        assert!(req1.to_ascii_lowercase().contains("authorization: bearer gsk-test"), "{req1}");
        assert!(req1.contains("whisper-large-v3-turbo"), "{req1}");
        assert!(req1.contains("audio.wav"), "{req1}");

        let err1 = groq.transcribe(&[0.0; 160]).unwrap_err().to_string();
        assert!(err1.contains("Invalid API key"), "{err1}");
        let _ = rx.recv().unwrap();

        let el_cfg = AsrConfig {
            elevenlabs_url: Some(format!("http://{addr}")),
            elevenlabs_api_key: Some("el-test".into()),
            elevenlabs_model: "scribe_v2".into(),
            online_timeout_ms: 2000,
            ..Default::default()
        };
        let el = ElevenLabsAsr::new(&el_cfg).unwrap();
        assert_eq!(el.transcribe(&[0.0; 160]).unwrap(), "check git status đi");
        let req3 = rx.recv().unwrap();
        assert!(req3.starts_with("POST /v1/speech-to-text "), "{req3}");
        assert!(req3.to_ascii_lowercase().contains("xi-api-key: el-test"), "{req3}");
        assert!(req3.contains("scribe_v2"), "{req3}");

        let err2 = el.transcribe(&[0.0; 160]).unwrap_err().to_string();
        assert!(err2.contains("missing speech_to_text permission"), "{err2}");
    }
}
