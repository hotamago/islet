//! Nối `islet-nlu` vào lõi: nạp thư viện câu và danh mục hành động, nạp tên app từ extension lúc chạy.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context, Result};
use futures_util::StreamExt;
use islet_nlu::{ListValue, Match};

use crate::actions::Actions;
use crate::bus::{SHELL_BUS_NAME, ShellProxy};
use crate::config::{Config, config_home};
use crate::core::NluPort;

/// Tên list trong thư viện câu nhận tên app lúc chạy.
const APP_LIST: &str = "app";
/// Hỏi lại danh sách app định kỳ, phòng khi cài app mới mà extension không khởi động lại.
const APPS_REFRESH: Duration = Duration::from_secs(600);

/// Bộ khớp câu dùng chung giữa lõi và các tác vụ nền (nạp tên app).
pub struct Nlu {
    inner: RwLock<islet_nlu::Nlu>,
    /// Tăng mỗi lần thư viện đổi (nạp tên app), để ASR lấy hotword mới.
    version: tokio::sync::watch::Sender<u64>,
}

impl Nlu {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, islet_nlu::Nlu> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Xếp hạng các intent cho câu (lệnh `islet nlu`).
    pub fn rank(&self, text: &str, limit: usize) -> Vec<Match> {
        self.read().rank(text, None, limit)
    }

    /// Cụm từ cố định trong mẫu câu và giá trị list, làm hotword cho ASR.
    pub fn hotwords(&self) -> Vec<String> {
        self.read().hotwords().to_vec()
    }

    /// Báo mỗi khi thư viện đổi.
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.version.subscribe()
    }

    /// Intent không có hành động và ngược lại (rỗng là khớp).
    pub fn check_against(&self, catalog: &islet_nlu::ActionCatalog) -> Vec<String> {
        catalog.check_against(&self.read())
    }

    pub fn summary(&self) -> (usize, usize, usize) {
        let n = self.read();
        (n.intents().count(), n.template_count(), n.state_count())
    }

    /// Thay tên app nạp lúc chạy: (id desktop, tên hiển thị) từ `ListApps`.
    pub fn set_apps(&self, apps: &[(String, String)]) -> Result<()> {
        let values = apps
            .iter()
            .filter(|(id, name)| !id.is_empty() && !name.trim().is_empty())
            .map(|(id, name)| ListValue { text: name.trim().to_owned(), value: id.clone() })
            .collect();
        {
            let mut n = self.inner.write().unwrap_or_else(|e| e.into_inner());
            n.set_list_values(APP_LIST, values).context("không nạp được tên app vào thư viện câu")?;
        }
        self.version.send_modify(|v| *v += 1);
        Ok(())
    }
}

impl NluPort for Nlu {
    fn recognize(&self, text: &str, only: Option<&[String]>) -> Option<Match> {
        let n = self.read();
        match only {
            Some(only) => {
                let only: Vec<&str> = only.iter().map(String::as_str).collect();
                n.recognize_among(text, &only)
            }
            None => n.recognize(text),
        }
    }
}

/// Nạp thư viện câu: `data/intents/<ngôn ngữ>` rồi `~/.config/islet/intents` nếu có.
pub fn load_nlu(cfg: &Config) -> Result<Nlu> {
    let main = cfg.data_dir().join("intents").join(&cfg.nlu.language);
    let mut dirs = vec![main.clone()];
    let user = cfg.user_intents_dir();
    if user.is_dir() {
        dirs.push(user);
    }
    let nlu =
        islet_nlu::Nlu::from_dirs(&dirs).with_context(|| format!("không nạp được thư viện câu {}", main.display()))?;
    Ok(Nlu { inner: RwLock::new(nlu), version: tokio::sync::watch::Sender::new(0) })
}

/// Nạp danh mục hành động: `data/actions.yaml` rồi `~/.config/islet/actions.yaml` nếu có (intent trùng thì bản người
/// dùng thắng).
pub fn load_actions(cfg: &Config) -> Result<Actions> {
    let main = cfg.data_dir().join("actions.yaml");
    Actions::load(&main, Some(&config_home().join("actions.yaml")))
        .with_context(|| format!("không nạp được {}", main.display()))
}

/// Lấy tên app từ extension mỗi khi extension (khởi động lại) có mặt trên bus, và định kỳ.
pub fn watch_shell_apps(conn: zbus::Connection, nlu: Arc<Nlu>) {
    tokio::spawn(async move {
        if let Err(e) = watch(conn, nlu).await {
            tracing::warn!("không theo dõi được extension: {e:#}");
        }
    });
}

async fn watch(conn: zbus::Connection, nlu: Arc<Nlu>) -> Result<()> {
    let dbus = zbus::fdo::DBusProxy::new(&conn).await?;
    let mut owners = dbus.receive_name_owner_changed_with_args(&[(0, SHELL_BUS_NAME)]).await?;
    let shell = ShellProxy::builder(&conn).cache_properties(zbus::proxy::CacheProperties::No).build().await?;
    let mut last: Option<Vec<(String, String)>> = None;
    let mut tick = tokio::time::interval(APPS_REFRESH);
    loop {
        tokio::select! {
            // Lần đầu interval bắn ngay: extension có thể đã chạy trước daemon.
            _ = tick.tick() => {}
            Some(sig) = owners.next() => {
                let appeared = sig.args().is_ok_and(|a| a.new_owner().is_some());
                if !appeared {
                    continue;
                }
            }
            else => break,
        }
        match shell.list_apps().await {
            Ok(mut apps) => {
                apps.sort();
                if last.as_ref() != Some(&apps) {
                    match nlu.set_apps(&apps) {
                        Ok(()) => tracing::info!(count = apps.len(), "đã nạp tên app từ extension"),
                        Err(e) => tracing::warn!("{e:#}"),
                    }
                    last = Some(apps);
                }
            }
            Err(e) => tracing::debug!("chưa lấy được danh sách app: {e}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        let mut c = Config::default();
        c.nlu.data_dir = Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
        c
    }

    #[test]
    fn real_library_and_actions_agree() {
        let c = cfg();
        let nlu = load_nlu(&c).unwrap();
        let actions = load_actions(&c).unwrap();
        let problems = actions.catalog().check_against(&nlu.read());
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn layer1_examples_render() {
        let c = cfg();
        let nlu = load_nlu(&c).unwrap();
        let actions = load_actions(&c).unwrap();
        for text in ["chụp màn hình", "tăng âm lượng", "mấy giờ rồi", "huỷ"] {
            let m = nlu.recognize(text, None).unwrap_or_else(|| panic!("không khớp: {text}"));
            assert!(m.score >= c.nlu.min_score, "{text}: {m:?}");
            actions.render(&m).unwrap_or_else(|e| panic!("{text}: {e}"));
        }
        let only = actions.intents_with(&["cancel"]);
        assert!(nlu.recognize("huỷ", Some(&only)).is_some());
        assert!(nlu.recognize("chụp màn hình", Some(&only)).is_none_or(|m| m.score < c.nlu.min_score));
    }

    #[test]
    fn runtime_apps_become_slot_values() {
        let c = cfg();
        let nlu = load_nlu(&c).unwrap();
        nlu.set_apps(&[("org.gnome.Calculator.desktop".into(), "Máy tính".into())]).unwrap();
        let m = nlu.recognize("mở máy tính", None).expect("khớp");
        assert_eq!(m.slots.get("app").map(|s| s.value.as_str()), Some("org.gnome.Calculator.desktop"), "{m:?}");
    }
}
