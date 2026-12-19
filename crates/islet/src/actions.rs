//! Chạy hành động của lệnh lớp 1.
//!
//! Đọc và điền slot do `islet_nlu::ActionCatalog` lo (định dạng ở docs/intents.md). Ở đây chỉ thực thi:
//! `shell` gọi extension qua D-Bus, `exec` chạy lệnh không qua shell, builtin `time`/`date`/`help`/`media`.
//! Builtin `cancel`, `allow`, `deny`, `repeat` đổi trạng thái nên lõi tự xử lý.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use islet_nlu::{ActionCatalog, ArgValue, Match, RenderedAction, RenderedKind};
use zbus::Variant;

use crate::bus::{ShellProxy, result_bool, result_str};

/// Thời gian tối đa cho một hành động.
const ACTION_TIMEOUT: Duration = Duration::from_secs(15);

/// Danh mục hành động: thư viện chính, ghi đè bằng file của người dùng nếu có.
#[derive(Debug, Clone, Default)]
pub struct Actions {
    catalog: ActionCatalog,
}

impl Actions {
    pub fn load(main: &Path, user: Option<&Path>) -> Result<Self> {
        let mut catalog = ActionCatalog::from_file(main)?;
        if let Some(u) = user.filter(|u| u.exists()) {
            catalog.merge(ActionCatalog::from_file(u)?);
        }
        Ok(Self { catalog })
    }

    #[cfg(test)]
    pub fn from_yaml(yaml: &str) -> Result<Self> {
        Ok(Self { catalog: ActionCatalog::from_yaml("test", yaml)? })
    }

    pub fn has(&self, intent: &str) -> bool {
        self.catalog.get(intent).is_some()
    }

    pub fn render(&self, m: &Match) -> Result<RenderedAction> {
        Ok(self.catalog.render(m)?)
    }

    /// Tên builtin của intent, nếu hành động là builtin.
    pub fn builtin_of(&self, intent: &str) -> Option<&str> {
        self.catalog.get(intent).and_then(|s| s.builtin.as_deref())
    }

    /// Các intent có builtin thuộc nhóm cho trước, để khớp giới hạn (chen ngang, xác nhận).
    pub fn intents_with(&self, builtins: &[&str]) -> Vec<String> {
        self.catalog
            .intents()
            .filter(|i| self.builtin_of(i).is_some_and(|b| builtins.contains(&b)))
            .map(str::to_owned)
            .collect()
    }

    /// Mô tả các lệnh, cho builtin `help`.
    pub fn titles(&self) -> Vec<String> {
        self.catalog.intents().filter_map(|i| self.catalog.get(i)?.title.clone()).collect()
    }

    pub fn catalog(&self) -> &ActionCatalog {
        &self.catalog
    }
}

/// Kết quả chạy một hành động.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    pub message: String,
}

impl Outcome {
    pub fn ok(message: impl Into<String>) -> Self {
        Self { ok: true, message: message.into() }
    }
    pub fn err(message: impl Into<String>) -> Self {
        Self { ok: false, message: message.into() }
    }
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Chạy hành động. Tách thành trait để lõi test được bằng bản giả.
pub trait Executor: Send + Sync + 'static {
    fn run(&self, action: RenderedAction) -> BoxFuture<Outcome>;
}

/// Bản thật.
pub struct RealExecutor {
    pub shell: Option<ShellProxy<'static>>,
    pub conn: Option<zbus::Connection>,
    pub help: Vec<String>,
}

impl Executor for RealExecutor {
    fn run(&self, action: RenderedAction) -> BoxFuture<Outcome> {
        let shell = self.shell.clone();
        let conn = self.conn.clone();
        let help = self.help.clone();
        Box::pin(async move {
            match tokio::time::timeout(ACTION_TIMEOUT, run_action(&action, shell.as_ref(), conn.as_ref(), &help)).await
            {
                Ok(Ok(o)) => o,
                Ok(Err(e)) => Outcome::err(format!("{e:#}")),
                Err(_) => Outcome::err(format!("Quá {} giây chưa xong", ACTION_TIMEOUT.as_secs())),
            }
        })
    }
}

async fn run_action(
    action: &RenderedAction,
    shell: Option<&ShellProxy<'static>>,
    conn: Option<&zbus::Connection>,
    help: &[String],
) -> Result<Outcome> {
    // Chữ mặc định khi actions.yaml không có `reply`.
    let fallback = match &action.kind {
        RenderedKind::Exec { argv } => run_exec(argv).await?,
        RenderedKind::Shell { action: name, args } => {
            let shell = shell.context("extension Islet chưa chạy trong GNOME Shell")?;
            let map: HashMap<&str, Variant<'_>> = args.iter().map(|(k, v)| (k.as_str(), to_variant(v))).collect();
            let res = shell.run(name, map).await.with_context(|| format!("extension không làm được `{name}`"))?;
            let message = result_str(&res, "message").unwrap_or_default();
            if !result_bool(&res, "ok").unwrap_or(false) {
                bail!("{}", if message.is_empty() { format!("`{name}` không làm được") } else { message });
            }
            message
        }
        RenderedKind::Builtin { name, args } => match name.as_str() {
            "time" => vi_time(&chrono::Local::now()),
            "date" => vi_date(&chrono::Local::now()),
            "help" => help_text(help),
            "media" => {
                let op = match args.get("op") {
                    Some(ArgValue::Str(s)) => s.as_str(),
                    _ => "toggle",
                };
                media(conn.context("không có kết nối D-Bus")?, op).await?
            }
            other => bail!("builtin `{other}` do lõi xử lý, không chạy ở đây"),
        },
    };
    let message = match &action.reply {
        Some(r) => r.clone(),
        None if !fallback.is_empty() => fallback,
        None => "Xong".into(),
    };
    Ok(Outcome::ok(message))
}

fn to_variant(v: &ArgValue) -> Variant<'_> {
    match v {
        ArgValue::Bool(b) => Variant::from(*b),
        ArgValue::Int(i) => Variant::from(*i),
        ArgValue::Str(s) => Variant::from(s.as_str()),
    }
}

/// Chạy argv, trả dòng stdout đầu tiên (rút gọn) để làm chữ mặc định.
async fn run_exec(argv: &[String]) -> Result<String> {
    let (prog, rest) = argv.split_first().context("exec rỗng")?;
    let out = tokio::process::Command::new(prog)
        .args(rest)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .with_context(|| format!("không chạy được {prog}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        bail!("{prog} lỗi ({}): {line}", out.status);
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    Ok(stdout.lines().next().unwrap_or("").trim().chars().take(200).collect())
}

fn help_text(titles: &[String]) -> String {
    let mut t: Vec<&str> = titles.iter().map(String::as_str).collect();
    t.sort_unstable();
    t.dedup();
    format!("Lệnh nhanh: {}", t.join(", "))
}

/// Điều khiển trình phát qua MPRIS. Ưu tiên trình đang phát, rồi đang tạm dừng.
async fn media(conn: &zbus::Connection, op: &str) -> Result<String> {
    let (method, done) = match op {
        "play" => ("Play", "Đã phát"),
        "pause" => ("Pause", "Đã tạm dừng"),
        "toggle" | "play_pause" | "play-pause" => ("PlayPause", "Xong"),
        "next" => ("Next", "Bài tiếp"),
        "previous" | "prev" => ("Previous", "Bài trước"),
        "stop" => ("Stop", "Đã dừng"),
        other => bail!("không biết lệnh phát nhạc `{other}`"),
    };
    let dbus = zbus::fdo::DBusProxy::new(conn).await?;
    let players: Vec<String> = dbus
        .list_names()
        .await?
        .into_iter()
        .map(|n| n.to_string())
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .collect();
    if players.is_empty() {
        bail!("Không có trình phát nào đang mở");
    }
    let mut best: Option<(u8, zbus::Proxy<'static>)> = None;
    for name in players {
        let proxy = zbus::Proxy::new(conn, name, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player").await?;
        let status: String = proxy.get_property("PlaybackStatus").await.unwrap_or_default();
        let rank = match status.as_str() {
            "Playing" => 2,
            "Paused" => 1,
            _ => 0,
        };
        if best.as_ref().is_none_or(|(r, _)| rank > *r) {
            best = Some((rank, proxy));
        }
    }
    let (_, proxy) = best.expect("đã kiểm danh sách khác rỗng");
    proxy.call_method(method, &()).await.with_context(|| format!("trình phát không nhận lệnh {method}"))?;
    Ok(done.into())
}

pub fn vi_time<T: chrono::Timelike>(t: &T) -> String {
    match t.minute() {
        0 => format!("{} giờ đúng", t.hour()),
        m => format!("{} giờ {} phút", t.hour(), m),
    }
}

pub fn vi_date<T: chrono::Datelike>(d: &T) -> String {
    use chrono::Weekday::*;
    let wd = match d.weekday() {
        Mon => "Thứ hai",
        Tue => "Thứ ba",
        Wed => "Thứ tư",
        Thu => "Thứ năm",
        Fri => "Thứ sáu",
        Sat => "Thứ bảy",
        Sun => "Chủ nhật",
    };
    format!("{wd}, ngày {} tháng {} năm {}", d.day(), d.month(), d.year())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn act(kind: RenderedKind, reply: Option<&str>) -> RenderedAction {
        RenderedAction { intent: "T".into(), kind, confirm: None, reply: reply.map(Into::into), title: None }
    }

    fn ex() -> RealExecutor {
        RealExecutor { shell: None, conn: None, help: vec!["Chụp màn hình".into(), "Tắt máy".into()] }
    }

    #[tokio::test]
    async fn exec_uses_reply_or_stdout() {
        let o = ex().run(act(RenderedKind::Exec { argv: vec!["echo".into(), "hi".into()] }, None)).await;
        assert_eq!(o, Outcome::ok("hi"));
        let o = ex().run(act(RenderedKind::Exec { argv: vec!["true".into()] }, Some("Đã xong"))).await;
        assert_eq!(o, Outcome::ok("Đã xong"));
        let o = ex().run(act(RenderedKind::Exec { argv: vec!["true".into()] }, None)).await;
        assert_eq!(o, Outcome::ok("Xong"));
    }

    #[tokio::test]
    async fn exec_failure_reports_stderr() {
        let argv = vec!["sh".into(), "-c".into(), "echo boom >&2; exit 3".into()];
        let o = ex().run(act(RenderedKind::Exec { argv }, None)).await;
        assert!(!o.ok && o.message.contains("boom"), "{o:?}");
    }

    #[tokio::test]
    async fn shell_without_extension_fails_cleanly() {
        let kind = RenderedKind::Shell { action: "screenshot".into(), args: BTreeMap::new() };
        let o = ex().run(act(kind, None)).await;
        assert!(!o.ok && o.message.contains("extension"));
    }

    #[tokio::test]
    async fn builtins_time_help_and_core_only() {
        let b = |name: &str| RenderedKind::Builtin { name: name.into(), args: BTreeMap::new() };
        assert!(ex().run(act(b("time"), None)).await.message.contains("giờ"));
        assert!(ex().run(act(b("help"), None)).await.message.contains("Chụp màn hình"));
        assert!(!ex().run(act(b("cancel"), None)).await.ok);
    }

    #[test]
    fn vietnamese_time_and_date() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap().and_hms_opt(9, 5, 0).unwrap();
        assert_eq!(vi_time(&t), "9 giờ 5 phút");
        assert_eq!(vi_date(&t), "Thứ bảy, ngày 19 tháng 12 năm 2026");
    }

    #[test]
    fn real_catalog_loads_and_builtin_groups() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let a = Actions::load(&dir.join("actions.yaml"), None).unwrap();
        assert!(!a.intents_with(&["cancel"]).is_empty());
        assert!(a.intents_with(&["allow", "deny", "cancel"]).len() >= 3);
        assert!(!a.titles().is_empty());
    }
}
