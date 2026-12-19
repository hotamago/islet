//! Đọc thành tiếng trực tuyến qua Google Translate TTS miễn phí (MP3), giải mã bằng symphonia.

use std::io::{Cursor, Read};
use std::time::Duration;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::AudioError;
use crate::config::TtsConfig;

pub const DEFAULT_ONLINE_TTS_URL: &str = "https://translate.googleapis.com/translate_tts";
pub const DEFAULT_ELEVENLABS_URL: &str = "https://api.elevenlabs.io";
/// Ngưỡng an toàn dưới giới hạn ~200 ký tự mỗi request của Google Translate TTS.
pub const MAX_CHUNK_CHARS: usize = 180;
/// Giới hạn dung lượng body MP3 cho một đoạn.
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const USER_AGENT: &str = "Mozilla/5.0";

/// Bộ tổng hợp giọng nói trực tuyến dùng ElevenLabs REST API.
pub struct ElevenLabsTts {
    agent: ureq::Agent,
    base_url: String,
    api_key: String,
    voice_id: String,
    model_id: String,
}

impl ElevenLabsTts {
    pub fn new(cfg: &TtsConfig) -> Result<Self, AudioError> {
        let api_key = cfg
            .elevenlabs_api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AudioError::Output("chưa nhập API key ElevenLabs".into()))?
            .to_owned();
        let voice_id = cfg.elevenlabs_voice.trim();
        let voice_id = if voice_id.is_empty() { "EXAVITQu4vr4xnSDxMaL" } else { voice_id }.to_owned();
        let model_id = cfg.elevenlabs_model.trim();
        let model_id = if model_id.is_empty() { "eleven_flash_v2_5" } else { model_id }.to_owned();
        let base_url = cfg
            .elevenlabs_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_ELEVENLABS_URL)
            .trim_end_matches('/')
            .to_owned();
        let read_timeout = Duration::from_millis(cfg.online_timeout_ms.max(4000));
        let agent =
            ureq::AgentBuilder::new().timeout_connect(Duration::from_millis(2000)).timeout_read(read_timeout).build();
        Ok(Self { agent, base_url, api_key, voice_id, model_id })
    }

    pub fn synth(&self, text: &str) -> Result<(Vec<f32>, u32), AudioError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(AudioError::Output("câu đọc rỗng".into()));
        }
        let url = format!(
            "{}/v1/text-to-speech/{}?output_format=mp3_24000_48",
            self.base_url,
            percent_encode(&self.voice_id)
        );
        let body = serde_json::json!({
            "text": text,
            "model_id": self.model_id,
        });
        let payload =
            serde_json::to_string(&body).map_err(|e| AudioError::Output(format!("tạo JSON ElevenLabs lỗi: {e}")))?;
        let result = self
            .agent
            .post(&url)
            .set("xi-api-key", &self.api_key)
            .set("Accept", "audio/mpeg")
            .set("Content-Type", "application/json")
            .send_string(&payload);
        let resp = match result {
            Ok(r) => r,
            Err(ureq::Error::Status(code, resp)) => {
                let detail = resp.into_string().ok().and_then(|s| extract_elevenlabs_error(&s));
                return match (code, detail) {
                    (401 | 402 | 429, Some(msg)) => {
                        Err(AudioError::Output(format!("ElevenLabs lỗi (HTTP {code}): {msg}")))
                    }
                    (401 | 402 | 429, None) => {
                        Err(AudioError::Output(format!("ElevenLabs hết quota hoặc sai API key (HTTP {code})")))
                    }
                    (_, Some(msg)) => Err(AudioError::Output(format!("ElevenLabs trả HTTP {code}: {msg}"))),
                    (_, None) => Err(AudioError::Output(format!("ElevenLabs trả HTTP {code}"))),
                };
            }
            Err(e) => return Err(AudioError::Output(format!("ElevenLabs lỗi kết nối: {e}"))),
        };
        let mut bytes = Vec::new();
        resp.into_reader()
            .take((MAX_BODY_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| AudioError::Output(format!("đọc dữ liệu ElevenLabs lỗi: {e}")))?;
        if bytes.is_empty() {
            return Err(AudioError::Output("ElevenLabs trả về dữ liệu rỗng".into()));
        }
        if bytes.len() > MAX_BODY_BYTES {
            return Err(AudioError::Output("dữ liệu ElevenLabs vượt quá giới hạn".into()));
        }
        decode_mp3(&bytes)
    }
}

/// Bộ tổng hợp giọng nói trực tuyến dùng Google Translate TTS.
pub struct OnlineTts {
    agent: ureq::Agent,
    base_url: String,
    lang: String,
}

impl OnlineTts {
    pub fn new(cfg: &TtsConfig) -> Self {
        let read_timeout = Duration::from_millis(cfg.online_timeout_ms.max(1000));
        let agent =
            ureq::AgentBuilder::new().timeout_connect(Duration::from_millis(1500)).timeout_read(read_timeout).build();
        let base_url = cfg
            .online_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_ONLINE_TTS_URL)
            .to_owned();
        let lang = {
            let l = cfg.online_lang.trim();
            if l.is_empty() { "vi".to_owned() } else { l.to_owned() }
        };
        Self { agent, base_url, lang }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Tải và giải mã một đoạn ngắn (nên <= [`MAX_CHUNK_CHARS`]) thành mẫu mono `f32` và tần số mẫu.
    pub fn fetch_chunk(&self, chunk: &str) -> Result<(Vec<f32>, u32), AudioError> {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            return Err(AudioError::Output("đoạn đọc rỗng".into()));
        }
        let sep = if self.base_url.contains('?') { '&' } else { '?' };
        let url = format!(
            "{}{sep}ie=UTF-8&client=gtx&tl={}&q={}",
            self.base_url,
            percent_encode(&self.lang),
            percent_encode(chunk)
        );
        let resp = self
            .agent
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| AudioError::Output(format!("TTS online lỗi kết nối: {e}")))?;
        if resp.status() != 200 {
            return Err(AudioError::Output(format!("TTS online trả HTTP {}", resp.status())));
        }
        let content_type = resp.content_type().to_ascii_lowercase();
        if content_type.contains("text/html") {
            return Err(AudioError::Output(format!("TTS online trả nội dung không phải âm thanh ({content_type})")));
        }
        let mut bytes = Vec::new();
        resp.into_reader()
            .take((MAX_BODY_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| AudioError::Output(format!("đọc dữ liệu TTS online lỗi: {e}")))?;
        if bytes.is_empty() {
            return Err(AudioError::Output("TTS online trả về dữ liệu rỗng".into()));
        }
        if bytes.len() > MAX_BODY_BYTES {
            return Err(AudioError::Output("dữ liệu TTS online vượt quá giới hạn".into()));
        }
        decode_mp3(&bytes)
    }

    /// Tổng hợp toàn bộ văn bản (tự chia đoạn), trả PCM mono và tần số mẫu.
    pub fn synth(&self, text: &str) -> Result<(Vec<f32>, u32), AudioError> {
        let chunks = split_chunks(text, MAX_CHUNK_CHARS);
        if chunks.is_empty() {
            return Err(AudioError::Output("câu đọc rỗng".into()));
        }
        let mut out = Vec::new();
        let mut out_rate: Option<u32> = None;
        for chunk in chunks {
            let (samples, rate) = self.fetch_chunk(&chunk)?;
            let target = *out_rate.get_or_insert(rate);
            if rate == target {
                out.extend(samples);
            } else {
                let resampler = sherpa_onnx::LinearResampler::create(rate as i32, target as i32)
                    .ok_or_else(|| AudioError::Output(format!("không đổi được {rate} Hz sang {target} Hz")))?;
                out.extend(resampler.resample(&samples, true));
            }
        }
        Ok((out, out_rate.unwrap_or(24_000)))
    }
}

fn extract_elevenlabs_error(body: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    let detail = val.get("detail")?;
    let msg = detail.get("message").and_then(|v| v.as_str()).or_else(|| detail.as_str())?;
    let msg = msg.trim();
    (!msg.is_empty()).then(|| msg.to_owned())
}

/// Mã hoá URL chuẩn RFC 3986 cho UTF-8.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Tách văn bản dài thành các đoạn <= `max_chars` ký tự: ưu tiên hết câu, rồi phẩy/chấm phẩy, rồi khoảng trắng.
pub fn split_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let mut rest = text.trim();
    let mut out = Vec::new();
    while !rest.is_empty() {
        if rest.chars().count() <= max_chars {
            out.push(rest.to_owned());
            break;
        }
        let byte_limit = rest.char_indices().nth(max_chars).map(|(i, _)| i).unwrap_or(rest.len());
        let window = &rest[..byte_limit];
        let cut = find_last_break(window, |c, next| {
            matches!(c, '.' | '!' | '?' | '…') && next.is_some_and(char::is_whitespace)
        })
        .or_else(|| {
            find_last_break(window, |c, next| matches!(c, ',' | ';' | ':') && next.is_some_and(char::is_whitespace))
        })
        .or_else(|| find_last_whitespace(window))
        .unwrap_or(byte_limit);
        let piece = rest[..cut].trim();
        if !piece.is_empty() {
            out.push(piece.to_owned());
        }
        rest = rest[cut..].trim_start();
    }
    out
}

fn find_last_break(window: &str, pred: impl Fn(char, Option<char>) -> bool) -> Option<usize> {
    let chars: Vec<(usize, char)> = window.char_indices().collect();
    for k in (0..chars.len()).rev() {
        let (idx, c) = chars[k];
        let next = chars.get(k + 1).map(|&(_, n)| n);
        if pred(c, next) {
            return Some(idx + c.len_utf8());
        }
    }
    None
}

fn find_last_whitespace(window: &str) -> Option<usize> {
    window.char_indices().rev().find(|&(_, c)| c.is_whitespace()).map(|(i, _)| i)
}

/// Giải mã bytes MP3 thành mẫu mono `f32` và tần số mẫu.
pub(crate) fn decode_mp3(bytes: &[u8]) -> Result<(Vec<f32>, u32), AudioError> {
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| AudioError::Output(format!("không đọc được MP3 TTS online: {e}")))?;
    let mut format = probed.format;
    let track =
        format.default_track().ok_or_else(|| AudioError::Output("MP3 TTS online không có luồng âm thanh".into()))?;
    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| AudioError::Output(format!("không tạo được bộ giải mã MP3: {e}")))?;

    let mut samples = Vec::new();
    let mut sample_rate = codec_params.sample_rate.unwrap_or(24_000);
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(AudioError::Output(format!("đọc gói MP3 lỗi: {e}"))),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(AudioError::Output(format!("giải mã MP3 lỗi: {e}"))),
        };
        let spec = *decoded.spec();
        sample_rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.frames() * channels {
            *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let data = buf.samples();
        if channels == 1 {
            samples.extend_from_slice(data);
        } else {
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().copied().sum();
                samples.push(sum / channels as f32);
            }
        }
    }
    if samples.is_empty() {
        return Err(AudioError::Output("MP3 TTS online không giải mã được mẫu nào".into()));
    }
    Ok((samples, sample_rate))
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn percent_encodes_vietnamese_utf8() {
        assert_eq!(percent_encode("xin chào"), "xin%20ch%C3%A0o");
        assert_eq!(percent_encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn split_chunks_prefers_sentence_and_punctuation_breaks() {
        let text = "Hôm nay trời mát mẻ. Buổi tối có gió nhẹ, dễ chịu! Ngày mai trời nắng ráo? Chúc bạn ngủ ngon.";
        let chunks = split_chunks(text, 40);
        assert!(chunks.len() >= 3, "{chunks:?}");
        for c in &chunks {
            assert!(c.chars().count() <= 40, "quá dài: {c:?}");
        }
        assert_eq!(chunks.join(" "), text);
    }

    #[test]
    fn split_chunks_handles_long_text_and_single_long_word() {
        let long = vec!["Xin chào bạn rất nhiều."; 15].join(" ");
        let chunks = split_chunks(&long, MAX_CHUNK_CHARS);
        assert!(chunks.len() >= 2, "{chunks:?}");
        for c in &chunks {
            assert!(c.chars().count() <= MAX_CHUNK_CHARS, "quá dài: {}", c.chars().count());
        }
        let word = "a".repeat(250);
        let chunks = split_chunks(&word, 100);
        assert_eq!(chunks.iter().map(|c| c.len()).collect::<Vec<_>>(), vec![100, 100, 50]);
    }

    fn mock_server(response: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = std::io::Read::read(&mut stream, &mut buf);
                if !response.is_empty() {
                    let _ = stream.write_all(response);
                }
            }
        });
        format!("http://{addr}/translate_tts")
    }

    #[test]
    fn fetch_chunk_reports_error_on_http_500_html_and_drop() {
        let cfg = |url| TtsConfig { online_url: Some(url), online_timeout_ms: 1000, ..Default::default() };

        let url500 =
            mock_server(b"HTTP/1.1 500 Internal Server Error\r\nConnection: close\r\nContent-Length: 4\r\n\r\nfail");
        assert!(OnlineTts::new(&cfg(url500)).fetch_chunk("xin chào").is_err());

        let url_html = mock_server(
            b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 10\r\n\r\n<html>hi!>",
        );
        assert!(OnlineTts::new(&cfg(url_html)).fetch_chunk("xin chào").is_err());

        let url_drop = mock_server(b"");
        assert!(OnlineTts::new(&cfg(url_drop)).fetch_chunk("xin chào").is_err());
    }

    #[test]
    fn elevenlabs_sends_key_and_model_and_reports_quota_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let responses = [
                ("401 Unauthorized", "no"),
                (
                    "402 Payment Required",
                    r#"{"detail":{"message":"Free users cannot use library voices via the API."}}"#,
                ),
                ("429 Too Many Requests", "no"),
            ];
            for (status, body) in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut all = Vec::new();
                    let mut buf = [0u8; 4096];
                    // Đọc đầy đủ header lẫn body theo Content-Length (ureq gửi thành nhiều lần write).
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                    while let Ok(n) = std::io::Read::read(&mut stream, &mut buf) {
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
                    let _ = tx.send(String::from_utf8_lossy(&all).into_owned());
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            }
        });
        let cfg = TtsConfig {
            elevenlabs_url: Some(format!("http://{addr}")),
            elevenlabs_api_key: Some("secret-key-123".into()),
            elevenlabs_voice: "voice-abc".into(),
            elevenlabs_model: "eleven_flash_v2_5".into(),
            online_timeout_ms: 1000,
            ..Default::default()
        };
        let client = ElevenLabsTts::new(&cfg).unwrap();
        for code in ["401", "402", "429"] {
            let err = client.synth("xin chào").unwrap_err().to_string();
            if code == "402" {
                assert!(
                    err.contains("402") && err.contains("Free users cannot use library voices via the API."),
                    "{err}"
                );
            } else {
                assert!(err.contains(code) && err.contains("quota"), "{err}");
            }
            let req = rx.recv().unwrap();
            assert!(req.starts_with("POST /v1/text-to-speech/voice-abc?output_format=mp3_24000_48"), "{req}");
            assert!(req.to_ascii_lowercase().contains("xi-api-key: secret-key-123"), "{req}");
            assert!(req.contains("eleven_flash_v2_5"), "{req}");
        }
        // Thiếu API key thì báo lỗi ngay.
        let empty = TtsConfig::default();
        assert!(ElevenLabsTts::new(&empty).is_err());
    }
}
