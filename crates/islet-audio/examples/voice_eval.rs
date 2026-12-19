//! Đo bộ dò mẫu giọng trên file wav, không cần micro.
//!
//! ```sh
//! # Điểm từng khung với mẫu đã cắt sẵn và độ dài cố định (đối chiếu với bản Python):
//! cargo run -p islet-audio --example voice_eval -- scores a.wav,b.wav 21,24,27,30,33 x.wav
//! # Dò liên tục như engine (không cổng VAD): in từng lần bắt, rồi tổng thời lượng và số lần bắt mỗi giờ.
//! cargo run -p islet-audio --example voice_eval -- spot mau1.wav,mau2.wav,mau3.wav [--threshold 0.8] [--peaks] x.wav thu_muc/...
//! # --peaks: in thêm điểm cao nhất của từng file.
//! # Ghi mẫu qua engine (VAD cắt từng lần nói) như cửa sổ cài đặt, lưu các mẫu nhận được vào THU_MUC:
//! cargo run -p islet-audio --example voice_eval -- enroll x.wav THU_MUC [--count 4]
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use islet_audio::{
    AudioConfig, AudioEvent, DEFAULT_VOICE_THRESHOLD, Engine, EnrollEvent, Input, Mode, VoiceSpotter, frame_scores,
    read_wav, write_wav,
};

fn list(arg: &str) -> Vec<PathBuf> {
    arg.split(',').map(PathBuf::from).collect()
}

/// File wav trong các đường dẫn (thư mục thì lấy mọi `*.wav` bên trong, xếp theo tên).
fn wavs(paths: &[String]) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in paths {
        let p = Path::new(p);
        if p.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(p)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|f| f.extension().is_some_and(|x| x == "wav"))
                .collect();
            v.sort();
            out.extend(v);
        } else {
            out.push(p.to_path_buf());
        }
    }
    Ok(out)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scores") => {
            let [_, tmpl, lens, file] = args.as_slice() else { bail!("scores <mẫu,…> <độ dài,…> <wav>") };
            let tmpl = list(tmpl).iter().map(|p| read_wav(p)).collect::<Result<Vec<_>, _>>()?;
            let lens = lens.split(',').map(str::parse).collect::<Result<Vec<usize>, _>>()?;
            let x = read_wav(Path::new(file))?;
            let s: Vec<String> = frame_scores(&tmpl, &lens, &x).iter().map(|v| format!("{v:.6}")).collect();
            println!("{}", s.join(" "));
        }
        Some("spot") => {
            let enroll = list(args.get(1).context("thiếu mẫu giọng")?);
            let mut threshold = DEFAULT_VOICE_THRESHOLD;
            let mut files = Vec::new();
            let mut peaks = false;
            let mut it = args[2..].iter();
            while let Some(a) = it.next() {
                if a == "--threshold" {
                    threshold = it.next().context("thiếu ngưỡng")?.parse()?;
                } else if a == "--peaks" {
                    peaks = true;
                } else {
                    files.push(a.clone());
                }
            }
            let mut spotter = VoiceSpotter::from_files(&enroll, threshold)?;
            let (mut total, mut hits) = (0u64, 0usize);
            for f in wavs(&files)? {
                let mut x = read_wav(&f)?;
                x.extend(std::iter::repeat_n(0.0, 8000));
                spotter.reset();
                let mut pos = 0u64;
                for c in x.chunks(1600) {
                    pos += c.len() as u64;
                    if let Some(h) = spotter.accept(c, pos) {
                        hits += 1;
                        println!("{}\t{:.3}", f.display(), h.end_sample as f64 / 16000.0);
                    }
                }
                total += x.len() as u64;
                let peak = spotter.take_peak();
                if peaks {
                    println!("{}\tđỉnh {peak:.4}", f.display());
                } else if peak >= threshold - 0.03 {
                    eprintln!("gần ngưỡng: {} {peak:.4}", f.display());
                }
            }
            let hours = total as f64 / 16000.0 / 3600.0;
            println!("tổng {hours:.3} h, {hits} lần bắt, {:.2} lần/h", hits as f64 / hours);
        }
        Some("enroll") => {
            let file = PathBuf::from(args.get(1).context("thiếu wav")?);
            let out = PathBuf::from(args.get(2).context("thiếu thư mục ra")?);
            let count: usize = match args.get(3).map(String::as_str) {
                Some("--count") => args.get(4).context("thiếu số")?.parse()?,
                _ => 4,
            };
            std::fs::create_dir_all(&out)?;
            let (tx, rx) = std::sync::mpsc::channel();
            // Nhịp thật để lệnh ghi tới engine trước âm thanh.
            let engine = Engine::start_with(
                AudioConfig::default(),
                Input::File { path: file, realtime: true },
                Mode::WaitWake,
                move |e| {
                    let _ = tx.send(e);
                },
            )?;
            engine.start_enroll(count)?;
            while let Ok(e) = rx.recv_timeout(std::time::Duration::from_secs(30)) {
                match e {
                    AudioEvent::Enroll(EnrollEvent::Step(s)) => println!("{s:?}"),
                    AudioEvent::Enroll(EnrollEvent::Done { clips, consistency }) => {
                        for (i, c) in clips.iter().enumerate() {
                            write_wav(&out.join(format!("sample-{}.wav", i + 1)), c, 16_000)?;
                        }
                        println!("xong: {} mẫu, độ đều {consistency:.4}", clips.len());
                        break;
                    }
                    AudioEvent::InputEnded => {
                        println!("hết file trước khi đủ mẫu");
                        break;
                    }
                    _ => {}
                }
            }
            engine.shutdown();
        }
        _ => bail!("dùng: voice_eval scores … | voice_eval spot … | voice_eval enroll …"),
    }
    Ok(())
}
