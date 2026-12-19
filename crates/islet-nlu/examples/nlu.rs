//! Thử thư viện câu từ dòng lệnh, kèm đo tốc độ.
//!
//! ```sh
//! cargo run --release -p islet-nlu --example nlu -- "chụp màn hình giúp tôi" "tăng âm lượng lên 20%"
//! cargo run --release -p islet-nlu --example nlu -- --bench
//! ```

use std::path::PathBuf;
use std::time::Instant;

use islet_nlu::{ActionCatalog, ListValue, Nlu};

fn main() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let t = Instant::now();
    let mut nlu = match Nlu::from_dirs(&[data.join("intents/vi")]) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("lỗi nạp thư viện: {e}");
            std::process::exit(1);
        }
    };
    let catalog = ActionCatalog::from_file(&data.join("actions.yaml")).unwrap_or_else(|e| {
        eprintln!("lỗi nạp actions.yaml: {e}");
        std::process::exit(1);
    });
    eprintln!(
        "nạp {} intent, {} mẫu câu, {} trạng thái trong {:?}",
        nlu.intents().count(),
        nlu.template_count(),
        nlu.state_count(),
        t.elapsed()
    );

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--bench") {
        bench(&mut nlu);
        return;
    }
    for text in &args {
        let ranked = nlu.rank(text, None, 3);
        println!(
            "\"{text}\"  (chuẩn hoá: \"{}\")",
            islet_nlu::normalize(text)
        );
        if ranked.is_empty() {
            println!("  không khớp: rơi xuống lớp 2");
        }
        for m in ranked {
            let slots: Vec<String> = m
                .slots
                .iter()
                .map(|(k, v)| format!("{k}={}", v.value))
                .collect();
            println!(
                "  {:.2} {} [{}] mẫu \"{}\"",
                m.score,
                m.intent,
                slots.join(", "),
                m.template
            );
            match catalog.render(&m) {
                Ok(r) => println!("       -> {:?}", r.kind),
                Err(e) => println!("       -> lỗi: {e}"),
            }
        }
    }
}

fn bench(nlu: &mut Nlu) {
    let apps = (0..150).map(|i| ListValue {
        text: format!("ứng dụng thử số {i}"),
        value: format!("app{i}.desktop"),
    });
    let t = Instant::now();
    nlu.set_list_values("app", apps.collect()).expect("nạp app");
    eprintln!(
        "biên dịch lại với 150 app: {:?}, {} trạng thái",
        t.elapsed(),
        nlu.state_count()
    );
    let sentences = [
        "chụp màn hình",
        "làm ơn tăng âm lượng lên hai mươi phần trăm nhé",
        "chuyển sang workspace số hai",
        "hôm nay thời tiết thế nào",
        "mở file báo cáo hôm qua và tóm tắt giúp tôi",
        "huỷ",
        "bật chế độ không làm phiền",
    ];
    for s in sentences {
        let rounds = 2000;
        let t = Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(nlu.recognize(s));
        }
        println!(
            "{:>8.1} µs  \"{s}\"",
            t.elapsed().as_secs_f64() * 1e6 / rounds as f64
        );
    }
}
