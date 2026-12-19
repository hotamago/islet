//! Thử giọng đọc.
//!
//! ```sh
//! cargo run -p islet-audio --release --example speak -- "Bây giờ là mười giờ"           # đọc ra loa
//! cargo run -p islet-audio --release --example speak -- --out a.wav "Xin chào"         # ghi file
//! cargo run -p islet-audio --release --example speak -- --asr "Đã chụp màn hình"       # tổng hợp rồi nhận dạng lại
//! cargo run -p islet-audio --release --example speak -- --devices                     # liệt kê loa
//!   --speed X      tốc độ đọc
//!   --model TÊN    thư mục giọng trong models_dir
//!   --device TÊN   chọn loa theo một phần tên
//! ```
//!
//! `--asr` cho bộ nhận dạng của Islet nghe lại câu vừa tổng hợp: cách kiểm độ rõ của giọng mà không cần nghe.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use islet_audio::{AudioConfig, SAMPLE_RATE, SpeakEvent, Speaker, Transcriber, Voice, list_output_devices};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "islet_audio=info".into()),
        )
        .init();
    let mut cfg = AudioConfig::default();
    if let Ok(dir) = std::env::var("ISLET_MODELS") {
        cfg.models_dir = dir.into();
    }
    let (mut out, mut asr) = (None::<String>, false);
    let mut words = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().context("thiếu giá trị");
        match a.as_str() {
            "--devices" => {
                for d in list_output_devices(cfg.tts.host)? {
                    println!("{d}");
                }
                return Ok(());
            }
            "--out" => out = Some(val()?),
            "--asr" => asr = true,
            "--speed" => cfg.tts.speed = val()?.parse()?,
            "--model" => cfg.tts.model = val()?,
            "--device" => cfg.tts.device = Some(val()?),
            s if s.starts_with("--") => anyhow::bail!("không hiểu {s}"),
            _ => words.push(a),
        }
    }
    let text = words.join(" ");
    anyhow::ensure!(!text.trim().is_empty(), "cần câu để đọc");

    if out.is_none() && !asr {
        return play(cfg, &text);
    }
    let t0 = Instant::now();
    let voice = Voice::new(&cfg.tts, &cfg.models_dir)?;
    let load_ms = t0.elapsed().as_millis();
    let t1 = Instant::now();
    let samples = voice.synth(&text)?;
    let secs = samples.len() as f32 / voice.sample_rate() as f32;
    println!(
        "nạp {load_ms} ms, tổng hợp {} ms cho {secs:.2} s âm thanh ({} Hz)",
        t1.elapsed().as_millis(),
        voice.sample_rate()
    );
    if let Some(path) = out {
        anyhow::ensure!(sherpa_onnx::write(&path, &samples, voice.sample_rate() as i32), "không ghi được {path}");
        println!("đã ghi {path}");
    }
    if asr {
        let r = sherpa_onnx::LinearResampler::create(voice.sample_rate() as i32, SAMPLE_RATE as i32)
            .context("không tạo được bộ đổi tần số")?;
        let mut pcm = r.resample(&samples, true);
        // Thêm chút im lặng thật ở đuôi như VAD vẫn lấy thêm.
        pcm.extend(std::iter::repeat_n(0.0, SAMPLE_RATE as usize / 5));
        let rec = Transcriber::new(&cfg.asr, &cfg.models_dir)?;
        println!("nghe lại: {}", rec.transcribe(&pcm).text);
    }
    Ok(())
}

fn play(cfg: AudioConfig, text: &str) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let t0 = Instant::now();
    let speaker = Speaker::start(cfg.tts, cfg.models_dir, move |e| {
        let _ = tx.send(e);
    })?;
    // Đọc từng câu như daemon đưa vào lúc câu trả lời đang chảy về.
    for sentence in text.split_inclusive(['.', '!', '?']) {
        speaker.say(1, sentence);
    }
    loop {
        match rx.recv_timeout(Duration::from_secs(60)).context("đọc quá lâu")? {
            SpeakEvent::Finished(_) => break,
            SpeakEvent::Error(e) => anyhow::bail!(e),
            SpeakEvent::Level(_) => {}
        }
    }
    println!("đọc xong sau {} ms", t0.elapsed().as_millis());
    speaker.shutdown();
    Ok(())
}
