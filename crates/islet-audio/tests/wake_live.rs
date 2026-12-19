//! Kiểm đổi từ đánh thức khi engine đang chạy và chế độ nghe thử, trên file wav trong `tests/fixtures`.
//!
//! Cần model trong `/data/ai/islet/models` (hoặc `ISLET_MODELS`); thiếu thì test in lý do và bỏ qua.
//! Mỗi lần chạy engine dùng một file tạm có 1 s im lặng ở đầu, phát theo nhịp thật, để lệnh tới engine trước âm thanh.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use islet_audio::{
    AudioConfig, AudioEvent, Engine, Input, Keyword, Mode, WakeConfig, WakeTestEvent, check_keywords, read_wav,
    write_wav,
};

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

/// File wav tạm: nội dung file mẫu rồi 1 s im lặng (như khi micro chạy liên tục, để KWS kịp chốt từ khoá);
/// tự xoá khi thả.
struct TempWav {
    path: PathBuf,
}

impl TempWav {
    fn new(file: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let mut samples = read_wav(&fixtures().join(file)).unwrap();
        samples.extend(std::iter::repeat_n(0.0, 16_000));
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("islet-wake-live-{}-{n}-{file}", std::process::id()));
        write_wav(&path, &samples, 16_000).unwrap();
        Self { path }
    }
}

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn wake_with(keywords: Vec<Keyword>) -> WakeConfig {
    WakeConfig { keywords, ..AudioConfig::default().wake }
}

/// Chạy engine trên file (nhịp thật), gọi `setup` ngay sau khi khởi động, gom sự kiện tới khi hết file.
fn run(file: &Path, mode: Mode, setup: impl FnOnce(&Engine)) -> Vec<AudioEvent> {
    let cfg = config().unwrap();
    let (tx, rx) = mpsc::channel();
    let engine = Engine::start_with(cfg, Input::File { path: file.to_path_buf(), realtime: true }, mode, move |e| {
        let _ = tx.send(e);
    })
    .unwrap();
    setup(&engine);
    let mut events = Vec::new();
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(30)) {
        let end = e == AudioEvent::InputEnded;
        events.push(e);
        if end {
            break;
        }
    }
    engine.shutdown();
    events
}

#[test]
fn check_keywords_reports_each_phrase() {
    let Some(cfg) = config() else { return };
    let kws = vec![
        Keyword::Phrase("HEY NEKO".into()),
        Keyword::Phrase("HEY NECK".into()),
        Keyword::Detailed {
            phrase: "HEY BAD".into(), tokens: Some("▁HE Y ▁BAD".into()), threshold: None, boost: None
        },
        // Chữ có dấu: BPE tách ra <unk>, model không bao giờ nghe ra nên phải báo lỗi.
        Keyword::Phrase("HÂY NEKO".into()),
    ];
    let checks = check_keywords(&cfg.wake, &cfg.models_dir, &kws).unwrap();
    assert_eq!(checks.len(), 4);
    let unk = checks[3].result.as_ref().unwrap_err();
    assert!(unk.contains("không biết"), "{unk}");
    assert_eq!(checks[0].phrase, "HEY NEKO");
    assert_eq!(checks[0].result.as_deref(), Ok("▁HE Y ▁NE K O"));
    assert_eq!(checks[1].phrase, "HEY NECK");
    assert_eq!(checks[1].result.as_deref(), Ok("▁HE Y ▁NE CK"));
    let err = checks[2].result.as_ref().unwrap_err();
    assert!(err.contains("▁BAD"), "{err}");
}

#[test]
fn set_wake_rejects_broken_phrase_and_keeps_old_detector() {
    if config().is_none() {
        return;
    }
    let file = TempWav::new("en_wake_hey_neko_amy.wav");
    let broken = wake_with(vec![
        Keyword::Phrase("HEY NEKO".into()),
        Keyword::Detailed {
            phrase: "HEY BAD".into(), tokens: Some("▁HE Y ▁BAD".into()), threshold: None, boost: None
        },
    ]);
    let ev = run(&file.path, Mode::WaitWake, |engine| assert!(engine.set_wake(broken).is_err()));
    assert!(ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. })), "{ev:#?}");
}

#[test]
fn set_wake_switches_detector_live() {
    if config().is_none() {
        return;
    }
    // Model KWS nghe "okay neko" của mẫu này thành `OKAY_NEGO`, nên danh sách chỉ còn lời gọi okay phải có
    // cách viết đó; chỉ "OKAY NEKO" thì model không khớp (đã đo).
    let okay_only = wake_with(vec![Keyword::Phrase("OKAY NEKO".into()), Keyword::Phrase("OKAY NEGO".into())]);
    let hey = TempWav::new("en_wake_hey_neko_amy.wav");
    let ev = run(&hey.path, Mode::WaitWake, |engine| engine.set_wake(okay_only.clone()).unwrap());
    assert!(!ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. })), "{ev:#?}");
    let okay = TempWav::new("en_wake_okay_neko_amy.wav");
    let ev = run(&okay.path, Mode::WaitWake, |engine| engine.set_wake(okay_only).unwrap());
    assert!(ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. })), "{ev:#?}");
}

#[test]
fn wake_test_hears_and_hits_without_waking() {
    let Some(cfg) = config() else { return };
    let file = TempWav::new("en_wake_hey_neko_amy.wav");
    let wake = cfg.wake.clone();
    let ev = run(&file.path, Mode::WaitWake, |engine| engine.start_wake_test(wake).unwrap());
    assert!(ev.iter().any(|e| matches!(e, AudioEvent::WakeTest(WakeTestEvent::Hit { .. }))), "{ev:#?}");
    let heard: Vec<&str> = ev
        .iter()
        .filter_map(|e| match e {
            AudioEvent::WakeTest(WakeTestEvent::Heard { text, is_final: true, .. }) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(heard.iter().any(|t| t.contains("NE") || t.contains("NI")), "{heard:?}");
    assert!(!ev.iter().any(|e| matches!(e, AudioEvent::Wake { .. })), "{ev:#?}");
    assert!(!ev.iter().any(|e| matches!(e, AudioEvent::ModeChanged(Mode::Listen))), "{ev:#?}");
}
