//! Kiểm lớp âm thanh trên file wav tổng hợp trong `tests/fixtures` (sinh bằng `scripts/make-fixtures.py`).
//!
//! Cần model trong `/data/ai/islet/models` (hoặc `ISLET_MODELS`); thiếu thì test in lý do và bỏ qua.
//! Giọng là TTS nên chỉ chứng minh đường ống chạy đúng; độ chính xác với giọng thật phải đo riêng (docs/audio.md).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use islet_audio::{AudioConfig, AudioEvent, Engine, Input, Mode, SpmModel, Transcriber, WakeDetector, read_wav};

/// Câu lệnh dùng làm hotword, giống từ vựng daemon nạp từ thư viện câu mẫu.
const HOTWORDS: &[&str] = &[
    "chụp màn hình",
    "tắt âm thanh",
    "bật âm thanh",
    "hủy",
    "hủy bỏ",
    "dừng lại",
    "thôi",
    "chuyển cửa sổ",
    "đóng cửa sổ",
    "mở trình duyệt",
    "tăng âm lượng",
    "giảm âm lượng",
    "khóa màn hình",
    "đồng ý",
];

fn config() -> Option<AudioConfig> {
    let mut cfg = AudioConfig::default();
    if let Ok(dir) = std::env::var("ISLET_MODELS") {
        cfg.models_dir = PathBuf::from(dir);
    }
    for m in [&cfg.wake.model, &cfg.asr.model, &cfg.vad.model] {
        if !cfg.models_dir.join(m).join(".ok").is_file() {
            eprintln!("bỏ qua: thiếu model {m} (chạy scripts/fetch-models.sh)");
            return None;
        }
    }
    Some(cfg)
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// (file, kind, text) từ manifest.
fn manifest() -> Vec<(String, String, String)> {
    std::fs::read_to_string(fixtures().join("manifest.tsv"))
        .expect("thiếu tests/fixtures/manifest.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[0].to_string(), c[1].to_string(), c.get(3).unwrap_or(&"").to_string())
        })
        .collect()
}

#[test]
fn spm_matches_reference_sentencepiece() {
    let Some(cfg) = config() else { return };
    // Kết quả tham chiếu lấy từ thư viện sentencepiece gốc (Python).
    let kws = SpmModel::load(&cfg.models_dir.join(&cfg.wake.model).join("bpe.model")).unwrap();
    for (text, want) in
        [("HEY X BOT", "▁HE Y ▁ X ▁BO T"), ("HEY EX BOT", "▁HE Y ▁EX ▁BO T"), ("HEY XBOT", "▁HE Y ▁ X B O T")]
    {
        assert_eq!(kws.encode(text).join(" "), want, "{text}");
    }
    let asr = SpmModel::load(&cfg.models_dir.join(&cfg.asr.model).join("bpe.model")).unwrap();
    for (text, want) in [
        ("CHỤP MÀN HÌNH", "▁CHỤP ▁MÀ N ▁HÌNH"),
        ("TẮT ÂM THANH", "▁TẮT ▁ÂM ▁THANH"),
        ("HỦY BỎ", "▁HỦY ▁BỎ"),
        ("ĐỒNG Ý", "▁ĐỒNG ▁Ý"),
        ("MỞ TRÌNH DUYỆT CHROME", "▁MỞ ▁TRÌNH ▁DUYỆT ▁CH RO M E"),
    ] {
        assert_eq!(asr.encode(text).join(" "), want, "{text}");
    }
}

#[test]
fn wake_word_fires_only_on_wake_fixtures() {
    let Some(cfg) = config() else { return };
    let mut wrong = Vec::new();
    for (file, kind, _) in manifest() {
        let mut samples = read_wav(&fixtures().join(&file)).unwrap();
        samples.extend(std::iter::repeat_n(0.0, 16_000));
        let mut det = WakeDetector::new(&cfg.wake, &cfg.models_dir).unwrap();
        let mut pos = 0;
        let mut hit = false;
        for c in samples.chunks(320) {
            pos += c.len() as u64;
            hit |= det.accept(c, pos).is_some();
        }
        // "hey xbot" viết liền: TTS đọc thành "ksbot", không coi là bắt buộc.
        let must = matches!(kind.as_str(), "combo" | "silent") || file.starts_with("en_wake_hey_x_bot");
        let must_not = matches!(kind.as_str(), "neg" | "vi");
        if (must && !hit) || (must_not && hit) {
            wrong.push(format!("{file} ({kind}) bắt={hit}"));
        }
    }
    assert!(wrong.is_empty(), "KWS sai: {wrong:#?}");
}

#[test]
fn asr_recognizes_most_commands() {
    let Some(cfg) = config() else { return };
    let mut asr = Transcriber::new(&cfg.asr, &cfg.models_dir).unwrap();
    asr.set_hotwords(&HOTWORDS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let (mut ok, mut total) = (0, 0);
    for (file, kind, text) in manifest() {
        if kind != "vi" {
            continue;
        }
        let t = asr.transcribe(&read_wav(&fixtures().join(&file)).unwrap());
        total += 1;
        ok += usize::from(t.text == text);
        if text.split_whitespace().count() >= 5 {
            // Câu dài, đủ ngữ cảnh: phải đúng hẳn.
            assert_eq!(t.text, text, "{file}");
        }
        assert!(t.decode_ms < 500, "{file}: giải mã {} ms", t.decode_ms);
    }
    // Mốc đo ngày 2026-12-19: 27/45 khớp nguyên văn trên giọng TTS; phần sai là sai dấu ("tác âm thanh"),
    // lớp khớp câu mẫu xử lý tiếp. Test giữ mốc để phát hiện thụt lùi.
    assert!(ok * 100 >= total * 55, "ASR khớp nguyên văn {ok}/{total}");
}

fn run_engine(file: &str, mode: Mode) -> Vec<AudioEvent> {
    let cfg = config().unwrap();
    let (tx, rx) = mpsc::channel();
    let input = Input::File { path: fixtures().join(file), realtime: false };
    let engine = Engine::start_with(cfg, input, mode, move |e| {
        let _ = tx.send(e);
    })
    .unwrap();
    engine.set_hotwords(HOTWORDS.iter().map(|s| s.to_string()).collect());
    let mut events = Vec::new();
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(30)) {
        let end = e == AudioEvent::InputEnded;
        if !matches!(e, AudioEvent::Level(_)) {
            events.push(e);
        }
        if end {
            break;
        }
    }
    engine.shutdown();
    events
}

fn utterances(events: &[AudioEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            AudioEvent::Utterance(u) => Some(u.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn engine_wake_then_command_in_one_breath() {
    if config().is_none() {
        return;
    }
    let ev = run_engine("combo_amy_chup_man_hinh_vais.wav", Mode::WaitWake);
    let wake = ev.iter().position(|e| matches!(e, AudioEvent::Wake { .. }));
    let utt = ev.iter().position(|e| matches!(e, AudioEvent::Utterance(_)));
    assert!(wake.is_some() && utt > wake, "{ev:#?}");
    // Câu lệnh nguyên vẹn: không dính đuôi từ đánh thức, không mất chữ đầu.
    assert_eq!(utterances(&ev), vec!["chụp màn hình"], "{ev:#?}");
    assert!(ev.contains(&AudioEvent::ModeChanged(Mode::WaitWake)), "{ev:#?}");
}

#[test]
fn engine_wake_pause_then_command() {
    if config().is_none() {
        return;
    }
    let ev = run_engine("combo_pause_amy_tat_am_thanh_vais.wav", Mode::WaitWake);
    let u = utterances(&ev);
    assert_eq!(u.len(), 1, "{ev:#?}");
    assert!(u[0].ends_with("âm thanh") && !u[0].contains("bot") && !u[0].contains("bót"), "{u:?}");
}

#[test]
fn engine_reports_no_speech_after_wake() {
    if config().is_none() {
        return;
    }
    let ev = run_engine("combo_silent_amy.wav", Mode::WaitWake);
    assert!(ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. })), "{ev:#?}");
    assert!(ev.contains(&AudioEvent::NoSpeech), "{ev:#?}");
    assert!(utterances(&ev).is_empty(), "{ev:#?}");
}

#[test]
fn engine_listen_mode_without_wake_word() {
    if config().is_none() {
        return;
    }
    let ev = run_engine("vi_hoi_thoi_tiet_vais.wav", Mode::Listen);
    assert_eq!(utterances(&ev), vec!["hôm nay thời tiết ở hà nội thế nào"], "{ev:#?}");
    assert!(ev.contains(&AudioEvent::SpeechStart), "{ev:#?}");
}

#[test]
fn engine_barge_mode_keeps_listening() {
    if config().is_none() {
        return;
    }
    let ev = run_engine("vi_thoi_dung_lai_vais.wav", Mode::Barge);
    let u: Vec<_> = ev
        .iter()
        .filter_map(|e| match e {
            AudioEvent::Utterance(u) => Some(u.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(u.len(), 1, "{ev:#?}");
    assert_eq!(u[0].mode, Mode::Barge);
    assert_eq!(u[0].text, "thôi dừng lại");
    // Chen ngang không tự về WaitWake.
    assert!(!ev.iter().any(|e| matches!(e, AudioEvent::ModeChanged(_))), "{ev:#?}");
}

#[test]
fn engine_wake_while_paused_is_ignored() {
    if config().is_none() {
        return;
    }
    let ev = run_engine("combo_amy_chup_man_hinh_vais.wav", Mode::Paused);
    assert!(!ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. } | AudioEvent::Utterance(_))), "{ev:#?}");
}
