//! `islet`: daemon trợ lý giọng nói và CLI điều khiển nó. Xem docs/design.md.

mod actions;
mod bus;
mod config;
mod core;
mod doctor;
mod glue;
mod i18n;
mod settings;
mod speech;
mod store;
mod updater;
mod voice;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use tokio::sync::mpsc;

use crate::actions::RealExecutor;
use crate::bus::{BUS_NAME, IsletIface, IsletIfaceProxy, OBJECT_PATH, SettingsIface, ShellProxy};
use crate::config::Config;
use crate::core::{Core, CoreConfig, Ports};
use crate::settings::SettingsService;
use crate::store::Store;

#[derive(Parser)]
#[command(name = "islet", version, about = "Trợ lý giọng nói kiểu dynamic island cho GNOME")]
struct Cli {
    /// File cấu hình (mặc định ~/.config/islet/config.toml).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Chạy daemon (systemd --user gọi lệnh này).
    Run {
        /// Không mở micro; chỉ nhận lệnh qua D-Bus (SubmitText, Activate).
        #[arg(long)]
        no_audio: bool,
        /// Lấy âm thanh từ file wav thay cho micro (kiểm thử).
        #[arg(long, conflicts_with = "no_audio")]
        wav: Option<PathBuf>,
        /// Không mở phiên Claude (lớp 2 tắt).
        #[arg(long)]
        no_claude: bool,
        /// Không đọc thành tiếng.
        #[arg(long)]
        no_speech: bool,
    },
    /// Bắt đầu nghe như vừa gọi từ đánh thức.
    Activate,
    /// Huỷ việc đang làm.
    Cancel,
    /// In trạng thái hiện tại của daemon.
    State,
    /// Gửi một câu như vừa nói (bỏ qua micro).
    Say { text: Vec<String> },
    /// Trả lời câu hỏi xác nhận đang chờ.
    Respond { request_id: String, choice: String },
    /// Thử khớp câu ở lớp 1, không cần daemon.
    Nlu { text: Vec<String> },
    /// Đọc thử một câu bằng giọng đã cấu hình, không cần daemon.
    Speak {
        /// Ghi ra file wav thay vì phát ra loa.
        #[arg(long)]
        out: Option<PathBuf>,
        text: Vec<String>,
    },
    /// Phiên Claude đang ghim.
    Session {
        #[command(subcommand)]
        cmd: SessionCmd,
    },
    /// Nhật ký các lần gọi.
    Log {
        #[command(subcommand)]
        cmd: LogCmd,
    },
    /// Kiểm cấu hình, dữ liệu, model và kết nối.
    Doctor,
}

#[derive(Subcommand)]
enum SessionCmd {
    /// In phiên đang ghim.
    Show {
        /// Agent lớp 2 (mặc định claude).
        #[arg(long, default_value = "claude")]
        agent: String,
    },
    /// Ghim một phiên Claude Code có sẵn.
    Pin {
        id: String,
        /// Thư mục làm việc của phiên (mặc định: cwd ghi trong file phiên).
        #[arg(long)]
        cwd: Option<PathBuf>,
        /// Agent lớp 2 (mặc định claude).
        #[arg(long, default_value = "claude")]
        agent: String,
    },
    /// Bỏ ghim; lần gọi lớp 2 tiếp theo tạo phiên mới.
    New {
        /// Agent lớp 2 (mặc định claude).
        #[arg(long, default_value = "claude")]
        agent: String,
    },
}

#[derive(Subcommand)]
enum LogCmd {
    /// Các câu rơi xuống lớp 2, nhiều nhất trước: ứng viên để thêm câu mẫu.
    Unmatched {
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    // Daemon log mức info; lệnh CLI chỉ in cảnh báo để không lẫn vào kết quả.
    let default_level = if matches!(cli.cmd, Cmd::Run { .. }) { "info" } else { "warn" };
    // Client Pulse của cpal ghi ERROR "Client disconnected" mỗi lần đóng kết nối bình thường (đóng loa sau khi đọc).
    let default_level = format!("{default_level},pulseaudio::client::reactor=off");
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&default_level)),
        )
        .with_target(false)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .init();
    let cfg = Config::load(cli.config.as_deref())?;
    match cli.cmd {
        Cmd::Run { no_audio, wav, no_claude, no_speech } => run(cfg, no_audio, wav, no_claude, no_speech).await,
        Cmd::Speak { out, text } => speak(&cfg, &text.join(" "), out.as_deref()),
        Cmd::Activate => Ok(client().await?.activate().await?),
        Cmd::Cancel => Ok(client().await?.cancel().await?),
        Cmd::State => {
            println!("{}", client().await?.state().await?);
            Ok(())
        }
        Cmd::Say { text } => Ok(client().await?.submit_text(text.join(" ")).await?),
        Cmd::Respond { request_id, choice } => Ok(client().await?.respond(request_id, choice).await?),
        Cmd::Nlu { text } => nlu_try(&cfg, &text.join(" ")),
        Cmd::Session { cmd } => session(&cfg, cmd),
        Cmd::Log { cmd: LogCmd::Unmatched { limit } } => {
            for r in open_store()?.unmatched(limit)? {
                println!("{:>4}  {}  {}", r.count, &r.ts[..16.min(r.ts.len())], r.transcript);
            }
            Ok(())
        }
        Cmd::Doctor => doctor::run(&cfg, cli.config.as_deref()).await,
    }
}

async fn client() -> Result<IsletIfaceProxy<'static>> {
    let conn = zbus::Connection::session().await.context("không nối được bus phiên")?;
    IsletIfaceProxy::new(&conn).await.context("daemon islet chưa chạy?")
}

fn open_store() -> Result<Store> {
    Store::open(&store::default_db_path())
}

fn nlu_try(cfg: &Config, text: &str) -> Result<()> {
    let nlu = glue::load_nlu(cfg)?;
    let actions = glue::load_actions(cfg)?;
    let t0 = std::time::Instant::now();
    let ranked = nlu.rank(text, 3);
    let took = t0.elapsed();
    let (intents, templates, states) = nlu.summary();
    println!("thư viện: {intents} intent, {templates} mẫu câu, {states} trạng thái");
    println!("chuẩn hoá: {}", islet_nlu::normalize(text));
    let Some(best) = ranked.first() else {
        println!("không khớp: lớp 2 (agent)");
        println!("thời gian khớp: {took:?}");
        return Ok(());
    };
    let layer1 = best.score >= cfg.nlu.min_score && actions.has(&best.intent);
    for m in &ranked {
        let slots: Vec<String> = m.slots.iter().map(|(k, v)| format!("{k}={} ({})", v.value, v.text)).collect();
        println!("  {:.3}  {:<18} {}", m.score, m.intent, slots.join(", "));
    }
    if layer1 {
        match actions.render(best) {
            Ok(a) => {
                println!("lớp 1: {:?}{}", a.kind, a.confirm.map(|c| format!("  (hỏi lại: {c})")).unwrap_or_default())
            }
            Err(e) => println!("lớp 1 nhưng không điền được hành động: {e:#}"),
        }
    } else {
        println!("lớp 2 (agent): điểm dưới {} hoặc intent chưa có hành động", cfg.nlu.min_score);
    }
    println!("thời gian khớp: {took:?}");
    Ok(())
}

fn session(cfg: &Config, cmd: SessionCmd) -> Result<()> {
    let store = open_store()?;
    match cmd {
        SessionCmd::Show { agent } => match store.pinned_session(&agent)? {
            Some(p) => {
                let exists = glue::claude::exists(cfg, &p.id, &p.cwd);
                println!(
                    "agent:  {agent}\nid:     {}\ncwd:    {}\nghim:   {}\ncòn:    {}",
                    p.id,
                    p.cwd.display(),
                    p.pinned_at,
                    if exists { "có" } else { "không (lần sau sẽ tạo phiên mới)" }
                );
            }
            None => match &cfg.claude.initial_session {
                Some(s) => println!("chưa ghim; lần đầu sẽ ghim phiên trong cấu hình: {} ({})", s.id, s.cwd.display()),
                None => println!("chưa ghim; lần đầu sẽ tạo phiên mới trong {}", cfg.claude.default_cwd.display()),
            },
        },
        SessionCmd::Pin { id, cwd, agent } => {
            let Some(recorded) = glue::claude::find(cfg, &id) else {
                bail!("không thấy phiên {id} trong ~/.claude/projects");
            };
            // cwd: theo đối số, không thì theo cwd ghi trong file phiên, không nữa thì thư mục hiện tại.
            let cwd = match (cwd, recorded) {
                (Some(c), _) => config::expand_tilde(&c),
                (None, Some(c)) => c,
                (None, None) => std::env::current_dir()?,
            };
            store.pin_session(&agent, &id, &cwd)?;
            println!("đã ghim {id} cho {agent}; khởi động lại daemon để dùng: systemctl --user restart islet");
        }
        SessionCmd::New { agent } => {
            store.unpin_session(&agent)?;
            println!(
                "đã bỏ ghim {agent}; lần gọi lớp 2 tiếp theo tạo phiên mới trong {}",
                cfg.claude.default_cwd.display()
            );
        }
    }
    Ok(())
}

/// `islet speak`: đọc thử một câu (ra loa hoặc ra file) theo cấu hình giọng đọc hiệu lực.
fn speak(cfg: &Config, text: &str, out: Option<&std::path::Path>) -> Result<()> {
    anyhow::ensure!(!text.trim().is_empty(), "cần câu để đọc");
    let store = open_store().ok();
    let (tts, models_dir) = settings::speech_settings(cfg, store.as_ref());
    let text = speech::spoken(text);
    if let Some(path) = out {
        let offline = |tts: &islet_audio::TtsConfig| -> Result<(Vec<f32>, u32)> {
            if tts.offline_provider == islet_audio::OfflineTtsProvider::Vieneu {
                match islet_audio::PyTtsWorker::spawn(tts, "vieneu").and_then(|mut w| {
                    let res = w.synth(&text, &tts.vieneu_voice);
                    w.shutdown();
                    res
                }) {
                    Ok(r) => return Ok(r),
                    Err(e) => tracing::warn!("VieNeu-TTS lỗi ({e}), dự phòng Piper"),
                }
            }
            let voice = islet_audio::Voice::new(tts, &models_dir)?;
            Ok((voice.synth(&text)?, voice.sample_rate()))
        };
        let online = |tts: &islet_audio::TtsConfig| -> Result<(Vec<f32>, u32)> {
            match tts.online_provider {
                islet_audio::OnlineTtsProvider::Edge => {
                    let mut w = islet_audio::PyTtsWorker::spawn(tts, "edge")?;
                    let res = w.synth(&text, &tts.edge_voice);
                    w.shutdown();
                    Ok(res?)
                }
                islet_audio::OnlineTtsProvider::Elevenlabs => Ok(islet_audio::ElevenLabsTts::new(tts)?.synth(&text)?),
                islet_audio::OnlineTtsProvider::Google => Ok(islet_audio::OnlineTts::new(tts).synth(&text)?),
            }
        };
        let (samples, rate) = match tts.mode {
            islet_audio::TtsMode::Online => online(&tts)?,
            islet_audio::TtsMode::Auto => match online(&tts) {
                Ok(res) => res,
                Err(e) => {
                    tracing::warn!("TTS online lỗi ({e}), dùng offline");
                    offline(&tts)?
                }
            },
            islet_audio::TtsMode::Offline => offline(&tts)?,
        };
        islet_audio::write_wav(path, &samples, rate)?;
        println!("đã ghi {} ({rate} Hz)", path.display());
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let speaker = islet_audio::Speaker::start(tts, models_dir, move |e| {
        let _ = tx.send(e);
    })?;
    speaker.say(1, &text);
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(120)).context("đọc quá lâu")? {
            islet_audio::SpeakEvent::Finished(_) => break,
            islet_audio::SpeakEvent::Error(e) => anyhow::bail!(e),
            islet_audio::SpeakEvent::Level(_) => {}
        }
    }
    speaker.shutdown();
    Ok(())
}

async fn run(cfg: Config, no_audio: bool, wav: Option<PathBuf>, no_claude: bool, no_speech: bool) -> Result<()> {
    let actions = Arc::new(glue::load_actions(&cfg)?);
    let nlu = Arc::new(glue::load_nlu(&cfg)?);
    let store = Arc::new(open_store()?);
    let (in_tx, in_rx) = mpsc::unbounded_channel();
    let (ui_tx, ui_rx) = mpsc::unbounded_channel();
    let state_name = Arc::new(Mutex::new("idle".to_string()));
    let mic_paused = Arc::new(std::sync::atomic::AtomicBool::new(false));

    // Cấu hình từ đánh thức và nhận dạng giọng nói hiệu lực (cài đặt trong cửa sổ cài đặt đè config.toml).
    let wake_cfg = settings::wake_settings(&cfg, Some(&store));
    let (asr_cfg, _) = settings::asr_settings(&cfg, Some(&store));
    let (audio, wake) = if no_audio {
        (glue::no_audio(), Arc::new(glue::WakeControl::disabled(wake_cfg.base.clone(), wake_cfg.models_dir.clone())))
    } else {
        glue::start_audio(&cfg, wav, &nlu, in_tx.clone(), ui_tx.clone(), &wake_cfg.effective, &asr_cfg)
    };

    let (tts_cfg, tts_models_dir) = settings::speech_settings(&cfg, Some(&store));
    let (speech, speech_control) = if no_speech {
        (glue::no_speech(), Arc::new(glue::SpeechControl::disabled()))
    } else {
        // Luôn khởi động Speaker (kể cả khi speech.enabled = false trong SQLite) để bật lại nóng không cần restart.
        let mut speech_cfg = cfg.clone();
        speech_cfg.speech.enabled = true;
        glue::start_speech(&speech_cfg, tts_cfg, tts_models_dir, in_tx.clone())
    };
    let updater = Arc::new(updater::UpdateControl::new());
    updater.spawn_background(store.clone(), ui_tx.clone());
    let service = Arc::new(SettingsService::new(
        cfg.clone(),
        store.clone(),
        wake,
        speech_control,
        updater,
        Some(in_tx.clone()),
        state_name.clone(),
    ));
    let yolo = Arc::new(std::sync::atomic::AtomicBool::new(glue::initial_yolo(&cfg, &store)));
    let (agent, agent_control) =
        glue::start_agent(&cfg, &store, in_tx.clone(), ui_tx.clone(), !no_claude && cfg.claude.enabled, yolo.clone());
    let conn = zbus::connection::Builder::session()
        .name(BUS_NAME)
        .serve_at(OBJECT_PATH, IsletIface::new(in_tx.clone(), state_name.clone(), mic_paused.clone()))
        .serve_at(OBJECT_PATH, SettingsIface::new(service, agent_control))
        .build()
        .await
        .context("không giữ được tên D-Bus (daemon khác đang chạy?)")?;
    let iface = conn.object_server().interface::<_, IsletIface>(OBJECT_PATH).await?;
    let settings_iface = conn.object_server().interface::<_, SettingsIface>(OBJECT_PATH).await?;
    tokio::spawn(bus::run_emitter(iface, settings_iface, ui_rx));

    // Proxy tới extension; extension chưa chạy thì lời gọi báo lỗi lúc chạy hành động, không chặn khởi động.
    let shell = ShellProxy::builder(&conn).cache_properties(zbus::proxy::CacheProperties::No).build().await.ok();
    glue::watch_shell_apps(conn.clone(), nlu.clone());

    let mut core_cfg = CoreConfig::from_config(&cfg, yolo);
    core_cfg.speak = settings::speech_enabled(&cfg, Some(&store));
    core_cfg.wake_enabled = settings::wake_enabled(Some(&store));
    core_cfg.lang = i18n::resolve_lang(&settings::general_language(Some(&store)));
    let ports = Ports {
        audio,
        agent,
        speech,
        nlu,
        exec: Arc::new(RealExecutor { shell, conn: Some(conn.clone()), help: actions.titles() }),
        ui: ui_tx,
        inputs: in_tx,
        store: Some(store),
        state_name,
        mic_paused,
    };
    let core = Core::new(core_cfg, actions, ports);
    tracing::info!("islet sẵn sàng");
    tokio::select! {
        _ = core.run(in_rx) => {}
        _ = shutdown_signal() => tracing::info!("nhận tín hiệu tắt"),
    }
    Ok(())
}

async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("đăng ký SIGTERM");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}
