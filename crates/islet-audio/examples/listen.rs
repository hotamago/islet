//! Chạy engine âm thanh và in sự kiện, để thử bằng giọng thật hoặc file.
//!
//! ```sh
//! cargo run -p islet-audio --release --example listen                    # micro mặc định, chờ "hey neko"
//! cargo run -p islet-audio --release --example listen -- --listen        # nghe câu ngay, không cần gọi
//! cargo run -p islet-audio --release --example listen -- --file a.wav    # chạy trên file
//! cargo run -p islet-audio --release --example listen -- --devices       # liệt kê micro
//!   --seconds N    dừng sau N giây và in CPU, RAM đã dùng
//!   --device TÊN   chọn micro theo một phần tên
//!   --threshold X  ngưỡng từ đánh thức
//!   --voice a.wav,b.wav,…   dò theo mẫu giọng (các lần ghi từ đánh thức) thay KWS
//!   --voice-threshold X     ngưỡng mẫu giọng
//!   --fast         chạy file nhanh nhất có thể thay vì theo nhịp thật
//!   --host alsa    dùng ALSA thay cho Pulse
//! ```

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use islet_audio::{AudioConfig, AudioEvent, Engine, HostChoice, Input, Mode, list_input_devices};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "islet_audio=info".into()),
        )
        .init();
    let mut cfg = AudioConfig::default();
    let mut input = Input::Microphone;
    let mut mode = Mode::WaitWake;
    let mut seconds: Option<u64> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().context("thiếu giá trị");
        match a.as_str() {
            "--devices" => {
                for d in list_input_devices(cfg.input.host)? {
                    println!("{d}");
                }
                return Ok(());
            }
            "--file" => input = Input::File { path: PathBuf::from(val()?), realtime: true },
            "--fast" => {
                if let Input::File { realtime, .. } = &mut input {
                    *realtime = false;
                }
            }
            "--voice" => cfg.wake.voice_samples = val()?.split(',').map(PathBuf::from).collect(),
            "--voice-threshold" => cfg.wake.voice_threshold = val()?.parse()?,
            "--listen" => mode = Mode::Listen,
            "--paused" => mode = Mode::Paused,
            "--seconds" => seconds = Some(val()?.parse()?),
            "--device" => cfg.input.device = Some(val()?),
            "--host" => {
                cfg.input.host = match val()?.as_str() {
                    "alsa" => HostChoice::Alsa,
                    "pulseaudio" => HostChoice::Pulseaudio,
                    _ => HostChoice::Auto,
                }
            }
            "--threshold" => cfg.wake.threshold = val()?.parse()?,
            other => anyhow::bail!("không hiểu {other}"),
        }
    }

    let (tx, rx) = mpsc::channel();
    let t0 = Instant::now();
    let engine = Engine::start_with(cfg, input, mode, move |e| {
        let _ = tx.send(e);
    })?;
    println!("đã nạp model sau {} ms; nói \"hey neko\" rồi câu lệnh", t0.elapsed().as_millis());
    let start = Instant::now();
    let deadline = seconds.map(|s| start + Duration::from_secs(s));
    let mut last_level = Instant::now();
    loop {
        let wait = deadline.map_or(Duration::from_secs(3600), |d| d.saturating_duration_since(Instant::now()));
        let Ok(e) = rx.recv_timeout(wait) else { break };
        let at = start.elapsed().as_secs_f32();
        match e {
            AudioEvent::Level(l) => {
                if last_level.elapsed() > Duration::from_millis(200) {
                    println!("{at:7.2}  mức {}", "█".repeat((l * 30.0) as usize));
                    last_level = Instant::now();
                }
            }
            AudioEvent::Utterance(u) => println!(
                "{at:7.2}  CÂU ({:?}, {} ms âm thanh, giải mã {} ms): {}",
                u.mode, u.audio_ms, u.decode_ms, u.text
            ),
            AudioEvent::InputEnded => {
                println!("{at:7.2}  hết file");
                break;
            }
            other => println!("{at:7.2}  {other:?}"),
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
    }
    engine.shutdown();
    if let Some(s) = seconds {
        report_usage(s);
    }
    Ok(())
}

/// In thời gian CPU (user+sys) và RSS đỉnh của tiến trình.
fn report_usage(seconds: u64) {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after = stat.rsplit(')').next().unwrap_or("");
    let f: Vec<&str> = after.split_whitespace().collect();
    // Sau ")" là trường 3 trở đi: utime là trường 14, stime 15 (đơn vị tick, 100 Hz).
    let ticks = |i: usize| f.get(i - 3).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let cpu = (ticks(14) + ticks(15)) / 100.0;
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let get = |k: &str| status.lines().find(|l| l.starts_with(k)).unwrap_or("").to_string();
    println!(
        "CPU {cpu:.2} s trong {seconds} s ({:.1} % một nhân, tính cả lúc nạp model); {}; {}",
        cpu / seconds as f64 * 100.0,
        get("VmHWM"),
        get("VmRSS")
    );
}
