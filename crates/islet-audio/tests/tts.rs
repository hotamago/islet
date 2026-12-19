//! Kiểm giọng đọc: tổng hợp rồi cho bộ nhận dạng của Islet nghe lại.
//!
//! Cần giọng `tts-vi-vais1000`, model ASR (trong `/data/ai/islet/models` hoặc `ISLET_MODELS`) và `libespeak-ng.so.1`;
//! thiếu thì in lý do và bỏ qua, trừ khi đặt `ISLET_REQUIRE_TTS=1` thì báo lỗi. Không phát gì ra loa.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use islet_audio::{AudioConfig, SAMPLE_RATE, Transcriber, Voice};

/// `ISLET_REQUIRE_TTS=1`: thiếu model hay thư viện là lỗi, không bỏ qua.
fn require_tts() -> bool {
    std::env::var("ISLET_REQUIRE_TTS").as_deref() == Ok("1")
}

fn skip_or_fail(reason: &str) {
    if require_tts() {
        panic!("ISLET_REQUIRE_TTS=1 nhưng {reason}");
    }
    eprintln!("bỏ qua: {reason}");
}

fn config() -> Option<AudioConfig> {
    let mut cfg = AudioConfig::default();
    if let Ok(dir) = std::env::var("ISLET_MODELS") {
        cfg.models_dir = PathBuf::from(dir);
    }
    for m in [&cfg.tts.model, &cfg.asr.model] {
        if !cfg.models_dir.join(m).join(".ok").is_file() {
            skip_or_fail(&format!("thiếu model {m} (chạy scripts/fetch-models.sh)"));
            return None;
        }
    }
    if let Err(e) = Voice::check(&cfg.tts, &cfg.models_dir) {
        skip_or_fail(&e.to_string());
        return None;
    }
    Some(cfg)
}

fn to_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    let r = sherpa_onnx::LinearResampler::create(rate as i32, SAMPLE_RATE as i32).unwrap();
    let mut pcm = r.resample(samples, true);
    pcm.extend(std::iter::repeat_n(0.0, SAMPLE_RATE as usize / 5));
    pcm
}

#[test]
fn speech_is_intelligible_to_our_asr() {
    let Some(cfg) = config() else { return };
    let voice = Voice::new(&cfg.tts, &cfg.models_dir).unwrap();
    let asr = Transcriber::new(&cfg.asr, &cfg.models_dir).unwrap();
    // Chữ số và ký hiệu được espeak-ng đọc thành chữ.
    let cases = [
        ("Đã chụp màn hình.", "đã chụp màn hình"),
        ("Bây giờ là 10 giờ 20.", "bây giờ là mười giờ hai mươi"),
        ("Hà Nội là thủ đô của Việt Nam.", "hà nội là thủ đô của việt nam"),
    ];
    // Piper có nhiễu ngẫu nhiên trong độ dài âm, nên cho phép lệch một câu.
    let mut ok = 0;
    for (text, want) in cases {
        let heard = asr.transcribe(&to_16k(&voice.synth(text).unwrap(), voice.sample_rate())).text;
        eprintln!("{text:?} -> {heard:?}");
        ok += usize::from(heard == want);
    }
    assert!(ok >= cases.len() - 1, "chỉ nghe đúng {ok}/{}", cases.len());
}

#[test]
fn streaming_gives_one_chunk_per_sentence() {
    let Some(cfg) = config() else { return };
    let voice = Voice::new(&cfg.tts, &cfg.models_dir).unwrap();
    let text = "Một hai ba. Bốn năm sáu, bảy tám chín? Xong rồi!";
    let chunks = Arc::new(Mutex::new(Vec::<usize>::new()));
    let c = chunks.clone();
    voice
        .synth_streaming(text, move |s| {
            c.lock().unwrap().push(s.len());
            true
        })
        .unwrap();
    let chunks = chunks.lock().unwrap().clone();
    let full = voice.synth(text).unwrap().len();
    let streamed: usize = chunks.iter().sum();
    assert_eq!(chunks.len(), 3, "{chunks:?}");
    // Mỗi lần gọi lại là một câu mới, không phải toàn bộ từ đầu (độ dài lệch chút vì nhiễu ngẫu nhiên).
    assert!(streamed < full * 13 / 10 && streamed > full * 7 / 10, "{streamed} so với {full}");
}

#[test]
fn stopping_mid_text_stops_synthesis() {
    let Some(cfg) = config() else { return };
    let voice = Voice::new(&cfg.tts, &cfg.models_dir).unwrap();
    let calls = Arc::new(Mutex::new(0));
    let c = calls.clone();
    let _ = voice.synth_streaming("Một. Hai. Ba. Bốn. Năm.", move |_| {
        *c.lock().unwrap() += 1;
        false
    });
    assert_eq!(*calls.lock().unwrap(), 1);
}
