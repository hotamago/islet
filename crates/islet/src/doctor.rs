//! `islet doctor`: kiểm cấu hình, thư viện câu, Claude, extension và các lệnh ngoài mà hành động cần.
//! Mỗi mục in một dòng: `ok`, `!` (chạy được nhưng thiếu một phần) hoặc `LỖI` (daemon không chạy đúng được).

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Result, bail};

use crate::bus::{BUS_NAME, SHELL_BUS_NAME};
use crate::config::{Config, config_home, data_home, default_config_path};
use crate::store::{Store, default_db_path};

const EXTENSION_UUID: &str = "islet@hotamago.github.io";

#[derive(Default)]
struct Report {
    errors: usize,
    warnings: usize,
}

impl Report {
    fn ok(&mut self, what: &str, detail: impl AsRef<str>) {
        println!("  ok    {what}: {}", detail.as_ref());
    }
    fn warn(&mut self, what: &str, detail: impl AsRef<str>) {
        self.warnings += 1;
        println!("  !     {what}: {}", detail.as_ref());
    }
    fn err(&mut self, what: &str, detail: impl AsRef<str>) {
        self.errors += 1;
        println!("  LỖI   {what}: {}", detail.as_ref());
    }
}

pub async fn run(cfg: &Config, config_path: Option<&Path>) -> Result<()> {
    let mut r = Report::default();

    println!("Cấu hình");
    let path = config_path.map(Path::to_path_buf).unwrap_or_else(default_config_path);
    if path.exists() {
        r.ok("file cấu hình", path.display().to_string());
    } else {
        r.warn("file cấu hình", format!("chưa có {}, đang dùng mặc định", path.display()));
    }

    println!("Lớp 1");
    let actions = check_layer1(cfg, &mut r);

    println!("Âm thanh");
    check_audio(cfg, &mut r);

    println!("Lớp 2 (agent)");
    check_agent(cfg, &mut r);

    println!("GNOME Shell");
    check_shell(&mut r).await;

    if let Some(actions) = actions {
        println!("Lệnh ngoài cho hành động");
        check_programs(&actions, &mut r);
    }

    println!();
    match (r.errors, r.warnings) {
        (0, 0) => println!("Mọi thứ sẵn sàng."),
        (0, w) => println!("{w} điểm cần xem, không có lỗi chặn."),
        (e, w) => bail!("{e} lỗi, {w} điểm cần xem"),
    }
    Ok(())
}

fn check_layer1(cfg: &Config, r: &mut Report) -> Option<crate::actions::Actions> {
    let data = cfg.data_dir();
    let installed = data_home().join("data");
    let where_ = if data.starts_with(&installed) { "bản đã cài" } else { "thư mục cấu hình hoặc repo" };
    r.ok("thư mục dữ liệu", format!("{} ({where_})", data.display()));
    let nlu = match crate::glue::load_nlu(cfg) {
        Ok(n) => {
            let (intents, templates, states) = n.summary();
            r.ok("thư viện câu", format!("{intents} intent, {templates} mẫu câu, {states} trạng thái"));
            Some(n)
        }
        Err(e) => {
            r.err("thư viện câu", format!("{e:#}"));
            None
        }
    };
    let user_intents = cfg.user_intents_dir();
    if user_intents.is_dir() {
        r.ok("câu riêng", user_intents.display().to_string());
    }
    let actions = match crate::glue::load_actions(cfg) {
        Ok(a) => {
            let user = config_home().join("actions.yaml");
            let extra = if user.exists() { format!(", có ghi đè {}", user.display()) } else { String::new() };
            r.ok("hành động", format!("{} mục{extra}", a.catalog().intents().count()));
            Some(a)
        }
        Err(e) => {
            r.err("hành động", format!("{e:#}"));
            None
        }
    };
    if let (Some(n), Some(a)) = (&nlu, &actions) {
        let problems = n.check_against(a.catalog());
        if problems.is_empty() {
            r.ok("câu và hành động", "khớp nhau");
        } else {
            for p in problems {
                r.warn("câu và hành động", p);
            }
        }
    }
    actions
}

fn check_audio(cfg: &Config, r: &mut Report) {
    let mut acfg = match crate::glue::audio::audio_config(cfg) {
        Ok(a) => a,
        Err(e) => return r.err("[audio]", format!("{e:#}")),
    };
    // Cài đặt trong cửa sổ cài đặt đè `[audio.wake]`; giá trị đã lưu bị bỏ vì lỗi thì báo ở đây.
    let store = Store::open(&default_db_path()).ok();
    let ws = crate::settings::wake_settings(cfg, store.as_ref());
    for warning in &ws.warnings {
        r.warn("từ đánh thức", warning);
    }
    acfg.wake = ws.effective.clone();
    let dir = crate::config::expand_tilde(&acfg.models_dir);
    if !dir.is_dir() {
        return r.err("model", format!("không có {}; chạy scripts/fetch-models.sh", dir.display()));
    }
    match islet_audio::WakeDetector::new(&acfg.wake, &dir) {
        Ok(_) => {
            let words: Vec<&str> = acfg.wake.keywords.iter().map(|k| k.phrase()).collect();
            let source = if ws.custom { "cửa sổ cài đặt" } else { "config.toml" };
            r.ok("từ đánh thức", format!("{} ({}) — cách viết của {source}", acfg.wake.model, words.join(", ")));
        }
        Err(e) => r.err("từ đánh thức", e.to_string()),
    }
    let vad = dir.join(&acfg.vad.model);
    if vad.exists() {
        r.ok("cắt câu (VAD)", acfg.vad.model.clone());
    } else {
        r.err("cắt câu (VAD)", format!("không có {}", vad.display()));
    }
    let wake_on = crate::settings::wake_enabled(store.as_ref());
    if !wake_on {
        r.warn("từ đánh thức", "đã tắt trong Cài đặt → Từ đánh thức (vẫn gọi được bằng phím tắt)");
    }
    let (asr, _) = crate::settings::asr_settings(cfg, store.as_ref());
    let asr_mode = match asr.mode {
        islet_audio::AsrMode::Auto => "auto (online, dự phòng offline)",
        islet_audio::AsrMode::Online => "online",
        islet_audio::AsrMode::Offline => "offline",
    };
    r.ok("chế độ nhận dạng (ASR)", asr_mode);
    if asr.mode != islet_audio::AsrMode::Offline {
        match asr.online_provider {
            islet_audio::OnlineAsrProvider::Groq => {
                if asr.groq_api_key.is_some() {
                    r.ok("ASR online", format!("Groq Whisper ({}, đã lưu API key)", asr.groq_model));
                } else {
                    r.warn("ASR online", "Groq Whisper (chưa lưu API key, tạm dùng offline)");
                }
            }
            islet_audio::OnlineAsrProvider::Elevenlabs => {
                if asr.elevenlabs_api_key.is_some() {
                    r.ok("ASR online", format!("ElevenLabs Scribe ({}, dùng chung API key)", asr.elevenlabs_model));
                } else {
                    r.warn("ASR online", "ElevenLabs Scribe (chưa lưu API key, tạm dùng offline)");
                }
            }
        }
    }
    match islet_audio::Transcriber::check(&asr, &dir) {
        Ok(()) => r.ok("nhận dạng offline (ASR)", asr.model.clone()),
        Err(e) => r.err("nhận dạng offline (ASR)", e.to_string()),
    }
    match islet_audio::list_input_devices(acfg.input.host) {
        Ok(devices) if devices.is_empty() => r.err("micro", "không thấy thiết bị thu nào"),
        Ok(devices) => match &acfg.input.device {
            Some(want) => match devices.iter().find(|d| d.to_lowercase().contains(&want.to_lowercase())) {
                Some(d) => r.ok("micro", d.clone()),
                None => r.err("micro", format!("không thấy \"{want}\"; có: {}", devices.join(", "))),
            },
            None if acfg.input.prefer_aec && devices.iter().any(|d| d == islet_audio::AEC_SOURCE) => {
                r.ok("micro", format!("{} (khử vọng của PipeWire)", islet_audio::AEC_SOURCE));
            }
            None => {
                r.ok("micro", format!("nguồn mặc định ({} thiết bị)", devices.len()));
                if acfg.input.prefer_aec {
                    r.warn(
                        "khử vọng",
                        format!(
                            "chưa có nguồn \"{}\": bật islet-echo-cancel.service (scripts/install.sh làm sẵn); \
                             thiếu nó thì tiếng loa dễ lọt vào micro",
                            islet_audio::AEC_SOURCE
                        ),
                    );
                }
            }
        },
        Err(e) => r.err("micro", e.to_string()),
    }
    // Bản cài cũ chép module khử vọng vào pipewire.conf.d nên nó chạy trong tiến trình pipewire chung, song song với
    // islet-echo-cancel.service: module nạp hai lần. Xoá file là đủ, nhưng phải khởi động lại pipewire mới hết.
    let legacy_aec = config_home()
        .parent()
        .map(|base| base.join("pipewire/pipewire.conf.d/islet-echo-cancel.conf"))
        .filter(|path| path.exists());
    if let Some(path) = legacy_aec {
        r.warn(
            "khử vọng",
            format!(
                "còn {} từ bản cài cũ: module chạy hai lần; xoá file đó rồi systemctl --user restart pipewire",
                path.display()
            ),
        );
    }
    check_speech(cfg, &acfg, &dir, r);
}

fn check_speech(cfg: &Config, acfg: &islet_audio::AudioConfig, dir: &std::path::Path, r: &mut Report) {
    let store = Store::open(&default_db_path()).ok();
    if !crate::settings::speech_enabled(cfg, store.as_ref()) {
        r.warn("giọng đọc", "đã tắt (trong Cài đặt → Giọng nói hoặc config.toml)");
        return;
    }
    let (tts, _) = crate::settings::speech_settings(cfg, store.as_ref());
    let mode = match tts.mode {
        islet_audio::TtsMode::Auto => "auto (online, dự phòng offline)",
        islet_audio::TtsMode::Online => "online",
        islet_audio::TtsMode::Offline => "offline",
    };
    r.ok("chế độ giọng đọc", mode);
    match tts.online_provider {
        islet_audio::OnlineTtsProvider::Edge => {
            if islet_audio::check_edge(&tts) {
                r.ok("giọng đọc online", format!("Edge Neural ({})", tts.edge_voice));
            } else {
                r.warn("giọng đọc online", "Edge Neural chưa cài venv (chạy scripts/setup-tts.sh)");
            }
        }
        islet_audio::OnlineTtsProvider::Elevenlabs => {
            if tts.elevenlabs_api_key.is_some() {
                r.ok("giọng đọc online", format!("ElevenLabs ({}, đã lưu API key)", tts.elevenlabs_model));
            } else {
                r.warn("giọng đọc online", "ElevenLabs chưa nhập API key trong Cài đặt → Giọng đọc");
            }
        }
        islet_audio::OnlineTtsProvider::Google => {
            r.ok("giọng đọc online", format!("Google Translate ({})", tts.online_lang));
        }
    }
    if tts.offline_provider == islet_audio::OfflineTtsProvider::Vieneu {
        if islet_audio::check_vieneu(&tts) {
            r.ok("giọng đọc offline", format!("VieNeu-TTS v3 Turbo ({})", tts.vieneu_voice));
        } else {
            r.warn("giọng đọc offline", "VieNeu-TTS chưa cài venv (chạy scripts/setup-tts.sh), sẽ dự phòng Piper");
        }
    }
    match islet_audio::Voice::check(&tts, dir) {
        Ok(()) => r.ok("giọng Piper", format!("{} (âm vị qua libespeak-ng)", tts.model)),
        Err(e) => {
            if tts.mode == islet_audio::TtsMode::Offline
                && tts.offline_provider == islet_audio::OfflineTtsProvider::Piper
            {
                r.err("giọng Piper", e.to_string());
            } else {
                r.warn("giọng Piper", format!("chưa sẵn sàng ({e})"));
            }
        }
    }
    match islet_audio::list_output_devices(acfg.tts.host) {
        Ok(devices) if devices.is_empty() => r.err("loa", "không thấy thiết bị phát nào"),
        Ok(devices) => match &acfg.tts.device {
            Some(want) => match devices.iter().find(|d| d.to_lowercase().contains(&want.to_lowercase())) {
                Some(d) => r.ok("loa", d.clone()),
                None => r.err("loa", format!("không thấy \"{want}\"; có: {}", devices.join(", "))),
            },
            None => r.ok("loa", format!("loa mặc định ({} thiết bị)", devices.len())),
        },
        Err(e) => r.err("loa", e.to_string()),
    }
}

fn check_agent(cfg: &Config, r: &mut Report) {
    let store = Store::open(&default_db_path()).ok();
    let current = store
        .as_ref()
        .and_then(|s| s.setting(crate::settings::AGENT).ok().flatten())
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| cfg.agent.default.clone());
    let catalog = crate::glue::agent::catalog(cfg, cfg.claude.enabled);
    match catalog.iter().find(|e| e.id == current) {
        Some(e) if e.usable => r.ok("agent", format!("{} ({}) — {}", e.label, e.id, e.detail)),
        Some(e) => r.warn("agent", format!("{} ({}) không dùng được: {}", e.label, e.id, e.detail)),
        None => r.err("agent", format!("{current} không có trong cấu hình")),
    }
    if current == crate::settings::AGENT_CLAUDE
        && let Ok(pc) = crate::glue::claude::proc_config(cfg)
    {
        if let Some(p) = pc.resolve_program() {
            let version = std::process::Command::new(&p)
                .arg("--version")
                .stdin(std::process::Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
            match version {
                Some(v) => r.ok("chương trình claude", format!("{} ({v})", p.display())),
                None => r.err("chương trình claude", format!("{} không chạy được --version", p.display())),
            }
        }
        for arg in pc.expanded_extra_args() {
            let p = PathBuf::from(&arg);
            if p.is_absolute() && !p.exists() {
                r.warn("extra_args", format!("không thấy file {}", p.display()));
            }
        }
    }
    match store.as_ref().map(|s| s.pinned_session(&current)) {
        Some(Ok(Some(p))) => {
            if current == crate::settings::AGENT_CLAUDE && !crate::glue::claude::exists(cfg, &p.id, &p.cwd) {
                r.warn("phiên ghim", format!("{} không còn; lần gọi lớp 2 tới sẽ tạo phiên mới và ghim", p.id));
            } else {
                r.ok("phiên ghim", format!("{} ({})", p.id, p.cwd.display()));
            }
        }
        Some(Ok(None)) => match &cfg.claude.initial_session {
            Some(s) if current == crate::settings::AGENT_CLAUDE => {
                r.ok("phiên ghim", format!("chưa ghim; lần đầu sẽ ghim {} từ cấu hình", s.id))
            }
            _ => r.ok("phiên ghim", "chưa ghim; lần đầu sẽ tạo phiên mới"),
        },
        Some(Err(e)) => r.err("cơ sở dữ liệu", format!("{}: {e:#}", default_db_path().display())),
        None => r.err("cơ sở dữ liệu", format!("{}: không mở được", default_db_path().display())),
    }
}

async fn check_shell(r: &mut Report) {
    let ext_dir = crate::config::home().join(".local/share/gnome-shell/extensions").join(EXTENSION_UUID);
    if ext_dir.is_dir() {
        r.ok("extension", format!("đã cài ở {}", ext_dir.display()));
    } else {
        r.err("extension", "chưa cài; chạy scripts/install-extension.sh");
    }
    let conn = match tokio::time::timeout(Duration::from_secs(3), zbus::Connection::session()).await {
        Ok(Ok(c)) => c,
        _ => return r.err("bus phiên", "không nối được (chạy ngoài phiên đồ hoạ?)"),
    };
    let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else {
        return r.err("bus phiên", "không hỏi được org.freedesktop.DBus");
    };
    let has = |name: &'static str| {
        let dbus = dbus.clone();
        async move {
            match zbus::names::BusName::try_from(name) {
                Ok(n) => dbus.name_has_owner(n).await.unwrap_or(false),
                Err(_) => false,
            }
        }
    };
    if has(SHELL_BUS_NAME).await {
        r.ok("extension đang chạy", SHELL_BUS_NAME);
    } else {
        r.warn("extension đang chạy", "chưa; bật bằng gnome-extensions enable, lần cài đầu cần đăng nhập lại");
    }
    if has(BUS_NAME).await {
        r.ok("daemon", "đang chạy");
    } else {
        r.warn("daemon", "chưa chạy; systemctl --user start islet");
    }
}

/// Lệnh mà các hành động `exec` cần phải có trong PATH.
fn check_programs(actions: &crate::actions::Actions, r: &mut Report) {
    let mut progs: Vec<&str> = actions
        .catalog()
        .intents()
        .filter_map(|i| actions.catalog().get(i)?.exec.as_ref()?.first().map(String::as_str))
        .collect();
    progs.sort_unstable();
    progs.dedup();
    let (found, missing): (Vec<&str>, Vec<&str>) = progs.into_iter().partition(|p| which(p).is_some());
    if !found.is_empty() {
        r.ok("có", found.join(", "));
    }
    for p in missing {
        let users: Vec<&str> = actions
            .catalog()
            .intents()
            .filter(|i| {
                actions.catalog().get(i).and_then(|s| s.exec.as_ref()).and_then(|e| e.first()).is_some_and(|f| f == p)
            })
            .collect();
        r.warn("thiếu", format!("{p} (lệnh {} sẽ báo lỗi)", users.join(", ")));
    }
}

fn which(prog: &str) -> Option<PathBuf> {
    if prog.contains('/') {
        let p = crate::config::expand_tilde(Path::new(prog));
        return p.exists().then_some(p);
    }
    std::env::var_os("PATH")?.to_str()?.split(':').map(|d| Path::new(d).join(prog)).find(|p| p.is_file())
}
