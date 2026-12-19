//! Kiểm lớp âm thanh trên file wav tổng hợp trong `tests/fixtures` (sinh bằng `scripts/make-fixtures.py`).
//!
//! Cần model trong `/data/ai/islet/models` (hoặc `ISLET_MODELS`); thiếu thì test in lý do và bỏ qua.
//! Giọng là TTS nên chỉ chứng minh đường ống chạy đúng; độ chính xác với giọng thật phải đo riêng (docs/audio.md).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use islet_audio::{
    AudioConfig, AudioEvent, Engine, EnrollEvent, EnrollStep, Input, Mode, SpmModel, Transcriber, VOICE_KEYWORD,
    VoiceSpotter, WakeDetector, read_wav, write_wav,
};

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
    for (text, want) in [
        ("HEY NEKO", "▁HE Y ▁NE K O"),
        ("OKAY NEKO", "▁OKAY ▁NE K O"),
        ("HIGH NEGO", "▁HIGH ▁NE G O"),
        ("HEY NECK", "▁HE Y ▁NE CK"),
    ] {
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
        let must = matches!(kind.as_str(), "combo" | "silent") || file.starts_with("en_wake_");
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
    run_engine_with(config().unwrap(), file, mode)
}

fn run_engine_with(cfg: AudioConfig, file: &str, mode: Mode) -> Vec<AudioEvent> {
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

/// Bốn lần "ghi mẫu giọng" tổng hợp (giọng amy nói "hey neko", đổi tốc độ và độ ngẫu nhiên).
fn voice_samples() -> Vec<PathBuf> {
    (1..=4).map(|i| fixtures().join(format!("voice_enroll_amy_{i}.wav"))).collect()
}

/// Số lần bắt khi đưa cả file vào bộ dò mẫu giọng theo từng đoạn 100 ms.
fn voice_hits(spotter: &mut VoiceSpotter, file: &str) -> usize {
    let mut x = read_wav(&fixtures().join(file)).unwrap();
    x.extend(std::iter::repeat_n(0.0, 8000));
    spotter.reset();
    let mut pos = 0u64;
    let mut hits = 0;
    for c in x.chunks(1600) {
        pos += c.len() as u64;
        hits += usize::from(spotter.accept(c, pos).is_some());
    }
    hits
}

#[test]
fn voice_spotter_only_wakes_on_the_enrolled_voice() {
    // Không cần model: bộ dò mẫu giọng là Rust thuần.
    let mut spotter = VoiceSpotter::from_files(&voice_samples(), islet_audio::DEFAULT_VOICE_THRESHOLD).unwrap();
    let mut wrong = Vec::new();
    for (file, kind, _) in manifest() {
        let hits = voice_hits(&mut spotter, &file);
        // Cùng giọng amy nói "hey neko" (cả khi kèm câu lệnh) thì bắt đúng một lần. Giọng khác nói đúng câu đó, câu
        // tiếng Anh khác và câu tiếng Việt thì không bắt. "hi neko", "okay neko" của amy gần mẫu nên không xét.
        let want = if file == "en_wake_hey_neko_amy.wav" || file.starts_with("combo_") {
            Some(1)
        } else if matches!(kind.as_str(), "neg" | "vi") || file.ends_with("_ryan.wav") {
            Some(0)
        } else {
            None
        };
        if want.is_some_and(|w| w != hits) {
            wrong.push(format!("{file}: bắt {hits} lần, cần {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn engine_voice_wake_then_command() {
    let Some(mut cfg) = config() else { return };
    cfg.wake.voice_samples = voice_samples();
    let ev = run_engine_with(cfg, "combo_amy_chup_man_hinh_vais.wav", Mode::WaitWake);
    let wake = ev.iter().position(|e| *e == AudioEvent::Wake { keyword: VOICE_KEYWORD.into() });
    let utt = ev.iter().position(|e| matches!(e, AudioEvent::Utterance(_)));
    assert!(wake.is_some() && utt > wake, "{ev:#?}");
    assert_eq!(utterances(&ev), vec!["chụp màn hình"], "{ev:#?}");
}

#[test]
fn engine_voice_wake_ignores_another_speaker() {
    let Some(mut cfg) = config() else { return };
    cfg.wake.voice_samples = voice_samples();
    let ev = run_engine_with(cfg, "en_wake_hey_neko_ryan.wav", Mode::WaitWake);
    assert!(!ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. })), "{ev:#?}");
}

#[test]
fn engine_records_voice_samples() {
    let Some(cfg) = config() else { return };
    // Ghép: mẫu 1, một câu dài (phải bị từ chối), rồi mẫu 2–4; giữa các lần nói 1 s im lặng.
    let gap = vec![0f32; 16_000];
    let mut audio = gap.clone();
    let samples = voice_samples();
    let long = read_wav(&fixtures().join("vi_hoi_thoi_tiet_vais.wav")).unwrap();
    for (i, f) in samples.iter().enumerate() {
        audio.extend(read_wav(f).unwrap());
        audio.extend(&gap);
        if i == 0 {
            audio.extend(&long);
            audio.extend(&gap);
        }
    }
    let path = std::env::temp_dir().join(format!("islet-enroll-test-{}.wav", std::process::id()));
    write_wav(&path, &audio, 16_000).unwrap();
    let (tx, rx) = mpsc::channel();
    // Phát theo nhịp thật để lệnh ghi mẫu tới engine trước âm thanh (file bắt đầu bằng 1 s im lặng).
    let engine =
        Engine::start_with(cfg, Input::File { path: path.clone(), realtime: true }, Mode::WaitWake, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
    engine.start_enroll(4).unwrap();
    let mut steps = Vec::new();
    let mut done = None;
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(30)) {
        match e {
            AudioEvent::Enroll(EnrollEvent::Step(s)) => steps.push(s),
            AudioEvent::Enroll(EnrollEvent::Done { clips, consistency }) => done = Some((clips.len(), consistency)),
            AudioEvent::Wake { .. } => panic!("đang ghi mẫu thì không dò từ đánh thức"),
            AudioEvent::InputEnded => break,
            _ => {}
        }
    }
    engine.shutdown();
    let _ = std::fs::remove_file(&path);
    let accepted: Vec<usize> = steps
        .iter()
        .filter_map(|s| match s {
            EnrollStep::Accepted { count } => Some(*count),
            EnrollStep::Rejected { .. } => None,
        })
        .collect();
    assert_eq!(accepted, vec![1, 2, 3, 4], "{steps:#?}");
    assert!(matches!(steps[1], EnrollStep::Rejected { count: 1, .. }), "câu dài bị từ chối: {steps:#?}");
    let (clips, consistency) = done.expect("phải xong khi đủ 4 mẫu");
    assert_eq!(clips, 4);
    assert!(consistency > islet_audio::DEFAULT_VOICE_THRESHOLD, "{consistency}");
}
