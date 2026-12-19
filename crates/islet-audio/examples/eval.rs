//! Đánh giá KWS và ASR trên một thư mục wav có `manifest.tsv` (mặc định `tests/fixtures`).
//!
//! ```sh
//! cargo run -p islet-audio --release --example eval -- [--asr MODEL] [--kws MODEL] [--keyword "HEY X BOT"]...
//!     [--threshold 0.25] [--hotwords "chụp màn hình,tắt âm thanh"] [THƯ_MỤC]
//! ```
//! Cột `kind` của manifest: `wake` (phải bắt), `neg` (không được bắt), `vi` (câu tiếng Việt: chấm ASR, không được
//! bắt từ khoá). Ghi âm giọng thật để đánh giá thì đặt wav 16 kHz cùng manifest theo đúng định dạng đó.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use islet_audio::{AsrConfig, AudioConfig, Keyword, Transcriber, WakeConfig, WakeDetector, read_wav};

fn main() -> Result<()> {
    let mut cfg = AudioConfig::default();
    let mut keywords: Vec<Keyword> = Vec::new();
    let mut hotwords: Vec<String> = Vec::new();
    let mut only: Option<String> = None;
    let mut dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().context("thiếu giá trị");
        match a.as_str() {
            "--asr" => cfg.asr = AsrConfig { model: val()?, ..cfg.asr },
            "--kws" => cfg.wake = WakeConfig { model: val()?, ..cfg.wake },
            "--variant" => cfg.wake.variant = Some(val()?),
            "--keyword" => keywords.push(Keyword::Phrase(val()?)),
            "--threshold" => cfg.wake.threshold = val()?.parse()?,
            "--boost" => cfg.wake.boost = val()?.parse()?,
            "--hotwords" => hotwords = val()?.split(',').map(str::to_owned).collect(),
            "--no-hotwords" => cfg.asr.hotwords_score = 0.0,
            "--only" => only = Some(val()?),
            _ => dir = PathBuf::from(a),
        }
    }
    if !keywords.is_empty() {
        cfg.wake.keywords = keywords;
    }
    if cfg.wake.model.contains("gigaspeech") {
        cfg.wake.variant = None;
    }

    let manifest = std::fs::read_to_string(dir.join("manifest.tsv")).context("thiếu manifest.tsv")?;
    let rows: Vec<Vec<&str>> = manifest
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
        .collect();

    if only.as_deref() != Some("asr") {
        eval_kws(&cfg, &dir, &rows)?;
    }
    if only.as_deref() != Some("kws") {
        eval_asr(&cfg, &dir, &rows, &hotwords)?;
    }
    Ok(())
}

fn eval_kws(cfg: &AudioConfig, dir: &Path, rows: &[Vec<&str>]) -> Result<()> {
    println!("== KWS {} ngưỡng {} từ khoá {:?}", cfg.wake.model, cfg.wake.threshold, cfg.wake.keywords);
    let (mut tp, mut fneg, mut fpos, mut tneg) = (0, 0, 0, 0);
    for r in rows {
        let (file, kind) = (r[0], r[1]);
        let mut samples = read_wav(&dir.join(file))?;
        // Thêm 1 s im lặng: KWS cần vài khung sau từ khoá mới chốt, như khi micro chạy liên tục.
        samples.extend(std::iter::repeat_n(0.0, 16_000));
        let mut det = WakeDetector::new(&cfg.wake, &cfg.models_dir)?;
        let mut hits = Vec::new();
        let mut pos = 0u64;
        for c in samples.chunks(320) {
            pos += c.len() as u64;
            if let Some(h) = det.accept(c, pos) {
                hits.push(format!("{}@{:.2}s", h.keyword, h.end_sample as f32 / 16000.0));
            }
        }
        let expect = matches!(kind, "wake" | "combo" | "silent");
        match (expect, hits.is_empty()) {
            (true, false) => tp += 1,
            (true, true) => {
                fneg += 1;
                println!("  BỎ SÓT  {file}");
            }
            (false, false) => {
                fpos += 1;
                println!("  BẮT NHẦM {file} {hits:?}");
            }
            (false, true) => tneg += 1,
        }
        if expect && !hits.is_empty() {
            println!("  bắt     {file} {hits:?}");
        }
    }
    println!("KWS: bắt đúng {tp}, bỏ sót {fneg}, bắt nhầm {fpos}, im đúng {tneg}");
    Ok(())
}

fn eval_asr(cfg: &AudioConfig, dir: &Path, rows: &[Vec<&str>], hotwords: &[String]) -> Result<()> {

    println!("== ASR {} hotword {}", cfg.asr.model, if cfg.asr.hotwords_score > 0.0 { hotwords.len() } else { 0 });
    let t0 = Instant::now();
    let mut asr = Transcriber::new(&cfg.asr, &cfg.models_dir)?;
    println!("nạp model {} ms", t0.elapsed().as_millis());
    asr.set_hotwords(hotwords);
    let (mut ok, mut total, mut ms, mut audio_ms) = (0, 0, 0u64, 0u64);
    for r in rows.iter().filter(|r| r[1] == "vi") {
        let samples = read_wav(&dir.join(r[0]))?;
        let t = asr.transcribe(&samples);
        let want = r[3].to_lowercase();
        let hit = norm(&t.text) == norm(&want);
        total += 1;
        ok += usize::from(hit);
        ms += u64::from(t.decode_ms);
        audio_ms += samples.len() as u64 / 16;
        println!("  {} {:<40} -> {:<40} {} ms", if hit { "ĐÚNG" } else { "SAI " }, r[0], t.text, t.decode_ms);
    }
    println!(
        "ASR: đúng {ok}/{total}; giải mã tổng {ms} ms cho {:.1} s âm thanh (RTF {:.3})",
        audio_ms as f32 / 1000.0,
        ms as f32 / audio_ms.max(1) as f32
    );
    Ok(())
}

/// So khớp bỏ qua khác biệt vị trí dấu thanh kiểu cũ/mới ("hủy" và "huỷ").
fn norm(s: &str) -> String {
    s.replace("uỷ", "ủy").replace("oà", "òa").replace("oá", "óa").replace("uý", "úy")
}
