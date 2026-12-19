//! Nghe thử từ đánh thức trên file wav bằng chính model KWS: in chữ model nghe được và các lần bắt được.
//!
//! ```sh
//! cargo run -p islet-audio --example wake_probe -- tests/fixtures/en_wake_hi_neko_ryan.wav \
//!     [--keyword "HEY NEKO"]... [--threshold 0.3]
//! ```
//! Chạy engine ở chế độ nghe thử trên file (phát theo nhịp thật để lệnh tới engine trước âm thanh), in mỗi dòng
//! nghe được khi VAD thấy hết câu (`final`) và mỗi lần bắt được từ đánh thức. Thêm 1 s im lặng ở cuối file như khi
//! micro chạy liên tục, để KWS kịp chốt từ khoá.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use islet_audio::{AudioConfig, AudioEvent, Engine, Input, Keyword, Mode, WakeTestEvent, read_wav, write_wav};

fn main() -> Result<()> {
    let mut cfg = AudioConfig::default();
    let mut file: Option<PathBuf> = None;
    let mut keywords: Vec<Keyword> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().context("thiếu giá trị");
        match a.as_str() {
            "--keyword" => keywords.push(Keyword::Phrase(val()?)),
            "--threshold" => cfg.wake.threshold = val()?.parse()?,
            other => file = Some(PathBuf::from(other)),
        }
    }
    let file = file.context("thiếu file wav")?;
    if !keywords.is_empty() {
        cfg.wake.keywords = keywords;
    }
    let wake = cfg.wake.clone();
    let mut samples = read_wav(&file)?;
    samples.extend(std::iter::repeat_n(0.0, 16_000));
    let padded = std::env::temp_dir().join(format!("islet-wake-probe-{}.wav", std::process::id()));
    write_wav(&padded, &samples, 16_000)?;
    let (tx, rx) = mpsc::channel();
    let engine =
        Engine::start_with(cfg, Input::File { path: padded.clone(), realtime: true }, Mode::WaitWake, move |e| {
            let _ = tx.send(e);
        })?;
    engine.start_wake_test(wake)?;
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(30)) {
        match e {
            AudioEvent::WakeTest(WakeTestEvent::Heard { text, tokens, is_final: true }) => {
                println!("nghe: {text}   ({tokens})");
            }
            AudioEvent::WakeTest(WakeTestEvent::Hit { keyword, phrase }) => {
                println!("bắt: {keyword} ({phrase})");
            }
            AudioEvent::Error(e) => eprintln!("lỗi: {e}"),
            AudioEvent::InputEnded => break,
            _ => {}
        }
    }
    engine.shutdown();
    let _ = std::fs::remove_file(&padded);
    Ok(())
}
