//! Cài đặt chỉnh trong cửa sổ cài đặt: khoá trong bảng `setting` của SQLite đè lên `config.toml`, cấu hình từ
//! đánh thức hiệu lực, và dịch vụ phục vụ interface `io.github.hotamago.Islet1.Settings` (phần từ đánh thức; phần
//! agent là việc sau).
//!
//! Hợp đồng ở docs/design.md mục "Giao diện D-Bus" và "Cài đặt và thứ tự ưu tiên".

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use islet_audio::{AudioConfig, Keyword, KeywordCheck, WakeConfig};
use zbus::fdo;
use zbus::{OwnedVariant, Variant};

use crate::config::Config;
use crate::glue::audio::WakeControl;
use crate::store::Store;

/// Khoá trong bảng `setting`.
pub const WAKE_KEYWORDS: &str = "wake.keywords";
pub const WAKE_THRESHOLD: &str = "wake.threshold";
/// Agent lớp 2 đang dùng.
pub const AGENT: &str = "agent";
/// Agent Claude Code.
pub const AGENT_CLAUDE: &str = "claude";

/// Khoá model của một agent.
pub fn agent_model(id: &str) -> String {
    format!("agent.{id}.model")
}

/// Khoá effort của một agent.
pub fn agent_effort(id: &str) -> String {
    format!("agent.{id}.effort")
}

/// Ngưỡng từ đánh thức dùng được.
pub const THRESHOLD_MIN: f64 = 0.05;
pub const THRESHOLD_MAX: f64 = 0.95;

/// Cấu hình từ đánh thức: `base` là `[audio.wake]` của `config.toml`, `effective` là bản đã đè giá trị lưu trong
/// bảng `setting`.
pub struct WakeSettings {
    pub base: WakeConfig,
    pub effective: WakeConfig,
    /// Đã chỉnh trong cửa sổ cài đặt (có ít nhất một giá trị lưu được dùng).
    pub custom: bool,
    pub models_dir: PathBuf,
    /// Giá trị đã lưu bị bỏ vì lỗi, để `islet doctor` báo.
    pub warnings: Vec<String>,
}

/// Tính cấu hình từ đánh thức hiệu lực. Giá trị đã lưu mà `check_keywords` báo lỗi hoặc ngưỡng ngoài khoảng dùng
/// được thì ghi `warn` và dùng giá trị của `config.toml`, không dừng daemon.
pub fn wake_settings(cfg: &Config, store: Option<&Store>) -> WakeSettings {
    let acfg = match crate::glue::audio::audio_config(cfg) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("mục [audio] sai, dùng mặc định cho từ đánh thức: {e:#}");
            AudioConfig::default()
        }
    };
    let base = acfg.wake.clone();
    let models_dir = acfg.models_dir.clone();
    let mut effective = base.clone();
    let mut custom = false;
    let mut warnings = Vec::new();

    let Some(store) = store else {
        return WakeSettings { base, effective, custom, models_dir, warnings };
    };

    let stored = |key: &str| match store.setting(key) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("đọc cài đặt {key} lỗi: {e:#}");
            None
        }
    };

    if let Some(value) = stored(WAKE_KEYWORDS) {
        match keyword_list(&value) {
            Some(keywords) if !keywords.is_empty() => {
                match islet_audio::check_keywords(&base, &models_dir, &keywords) {
                    Ok(checks) => {
                        let bad: Vec<&KeywordCheck> = checks.iter().filter(|c| c.result.is_err()).collect();
                        if bad.is_empty() {
                            effective.keywords = keywords;
                            custom = true;
                        } else {
                            for c in bad {
                                let reason = c.result.as_ref().err().map(String::as_str).unwrap_or("");
                                let msg = format!("cách viết \"{}\" đã lưu không dùng được: {reason}", c.phrase);
                                tracing::warn!("{msg}");
                                warnings.push(msg);
                            }
                        }
                    }
                    Err(e) => {
                        // Không kiểm được (thiếu model…): giữ nguyên giá trị đã lưu, lớp âm thanh sẽ báo lỗi riêng.
                        let msg = format!("không kiểm được cách viết đã lưu ({e}), dùng nguyên");
                        tracing::warn!("{msg}");
                        effective.keywords = keywords;
                        custom = true;
                        warnings.push(msg);
                    }
                }
            }
            Some(_) => {
                let msg = "wake.keywords đã lưu rỗng, dùng config.toml".to_string();
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
            None => {
                let msg = "wake.keywords đã lưu không phải mảng chuỗi, dùng config.toml".to_string();
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
        }
    }

    if let Some(value) = stored(WAKE_THRESHOLD) {
        match value.as_f64() {
            Some(t) if (THRESHOLD_MIN..=THRESHOLD_MAX).contains(&t) => {
                effective.threshold = t as f32;
                custom = true;
            }
            _ => {
                let msg =
                    format!("wake.threshold đã lưu ({value}) ngoài {THRESHOLD_MIN}–{THRESHOLD_MAX}, dùng config.toml");
                tracing::warn!("{msg}");
                warnings.push(msg);
            }
        }
    }

    WakeSettings { base, effective, custom, models_dir, warnings }
}

fn keyword_list(value: &serde_json::Value) -> Option<Vec<Keyword>> {
    value.as_array()?.iter().map(|v| v.as_str().map(|s| Keyword::Phrase(s.to_owned()))).collect()
}

/// Những gì `GetWake` trả về.
#[derive(Debug, Clone, PartialEq)]
pub struct WakeInfo {
    pub keywords: Vec<String>,
    pub threshold: f64,
    pub default_keywords: Vec<String>,
    pub default_threshold: f64,
    pub custom: bool,
}

/// Lỗi D-Bus của interface cài đặt. `Busy` có tên riêng; lỗi còn lại giữ tên chuẩn của D-Bus.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.hotamago.Islet.Error")]
pub enum SettingsError {
    /// Đang có lượt chạy.
    Busy(String),
    #[zbus(error)]
    Zbus(zbus::Error),
}

impl SettingsError {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::Zbus(zbus::Error::from(fdo::Error::InvalidArgs(message.into())))
    }

    pub(crate) fn failed(message: impl Into<String>) -> Self {
        Self::Zbus(zbus::Error::from(fdo::Error::Failed(message.into())))
    }
}

impl From<crate::glue::agent::AgentError> for SettingsError {
    fn from(e: crate::glue::agent::AgentError) -> Self {
        match e {
            crate::glue::agent::AgentError::Busy(message) => SettingsError::Busy(message),
            crate::glue::agent::AgentError::Invalid(message) => SettingsError::invalid(message),
            crate::glue::agent::AgentError::Failed(message) => SettingsError::failed(message),
        }
    }
}

/// Logic của interface `io.github.hotamago.Islet1.Settings`, tách khỏi lớp zbus để test được không cần bus.
pub struct SettingsService {
    cfg: Config,
    store: Arc<Store>,
    wake: Arc<WakeControl>,
    /// Trạng thái lõi, để `StartWakeTest` báo `Busy` khi không phải `idle`.
    state: Arc<Mutex<String>>,
}

impl SettingsService {
    pub fn new(cfg: Config, store: Arc<Store>, wake: Arc<WakeControl>, state: Arc<Mutex<String>>) -> Self {
        Self { cfg, store, wake, state }
    }

    pub fn wake_control(&self) -> Arc<WakeControl> {
        self.wake.clone()
    }

    pub fn get_wake(&self) -> Result<WakeInfo, SettingsError> {
        let ws = wake_settings(&self.cfg, Some(&self.store));
        Ok(WakeInfo {
            keywords: ws.effective.keywords.iter().map(|k| k.phrase().to_owned()).collect(),
            threshold: f64::from(ws.effective.threshold),
            default_keywords: ws.base.keywords.iter().map(|k| k.phrase().to_owned()).collect(),
            default_threshold: f64::from(ws.base.threshold),
            custom: ws.custom,
        })
    }

    pub fn check_keywords(&self, keywords: &[String]) -> Result<Vec<KeywordCheck>, SettingsError> {
        self.wake.check_keywords(keywords).map_err(SettingsError::failed)
    }

    /// Kiểm hết rồi mới lưu và áp. `reset` xoá phần đã chỉnh, về `config.toml`.
    pub fn set_wake(&self, changes: &HashMap<String, OwnedVariant>) -> Result<WakeInfo, SettingsError> {
        let mut keywords: Option<Vec<String>> = None;
        let mut threshold: Option<f64> = None;
        let mut reset = false;
        for (key, value) in changes {
            match key.as_str() {
                "keywords" => {
                    keywords = Some(
                        Vec::<String>::try_from(value.clone())
                            .map_err(|_| SettingsError::invalid("keywords phải là mảng chuỗi"))?,
                    );
                }
                "threshold" => {
                    threshold =
                        Some(f64::try_from(value.clone()).map_err(|_| SettingsError::invalid("threshold phải là số"))?);
                }
                "reset" => {
                    reset = bool::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("reset phải là true hoặc false"))?;
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong changes: {other}"))),
            }
        }

        if reset {
            self.store.delete_setting(WAKE_KEYWORDS).map_err(db_error)?;
            self.store.delete_setting(WAKE_THRESHOLD).map_err(db_error)?;
        } else {
            if let Some(keywords) = &keywords {
                self.validate_keywords(keywords)?;
            }
            if let Some(t) = threshold {
                validate_threshold(t)?;
            }
            if let Some(keywords) = keywords {
                self.store.set_setting(WAKE_KEYWORDS, &serde_json::json!(keywords)).map_err(db_error)?;
            }
            if let Some(t) = threshold {
                self.store.set_setting(WAKE_THRESHOLD, &serde_json::json!(t)).map_err(db_error)?;
            }
        }

        let ws = wake_settings(&self.cfg, Some(&self.store));
        self.wake.apply(&ws.effective).map_err(SettingsError::failed)?;
        self.get_wake()
    }

    /// Bắt đầu nghe thử; trả số thế hệ của lần thử để lớp bus theo dõi người gọi rời bus.
    pub fn start_wake_test(&self, options: &HashMap<String, OwnedVariant>) -> Result<u64, SettingsError> {
        let state = self.state.lock().map(|s| s.clone()).unwrap_or_default();
        if state != "idle" {
            return Err(SettingsError::Busy(format!("Đang có lượt chạy ({state}), thử từ đánh thức sau khi xong")));
        }
        let ws = wake_settings(&self.cfg, Some(&self.store));
        let mut wake = ws.effective.clone();
        for (key, value) in options {
            match key.as_str() {
                "keywords" => {
                    let keywords = Vec::<String>::try_from(value.clone())
                        .map_err(|_| SettingsError::invalid("keywords phải là mảng chuỗi"))?;
                    self.validate_keywords(&keywords)?;
                    wake.keywords = keywords.into_iter().map(Keyword::Phrase).collect();
                }
                "threshold" => {
                    let t = f64::try_from(value.clone()).map_err(|_| SettingsError::invalid("threshold phải là số"))?;
                    validate_threshold(t)?;
                    wake.threshold = t as f32;
                }
                other => return Err(SettingsError::invalid(format!("khoá lạ trong options: {other}"))),
            }
        }
        self.wake.start_test(&wake).map_err(SettingsError::failed)
    }

    pub fn stop_wake_test(&self) {
        self.wake.stop("");
    }

    fn validate_keywords(&self, keywords: &[String]) -> Result<(), SettingsError> {
        if keywords.is_empty() {
            return Err(SettingsError::invalid("Cần ít nhất một cách viết từ đánh thức"));
        }
        let checks = self.wake.check_keywords(keywords).map_err(SettingsError::failed)?;
        let bad: Vec<String> =
            checks.iter().filter_map(|c| c.result.as_ref().err().map(|e| format!("\"{}\": {e}", c.phrase))).collect();
        if bad.is_empty() {
            Ok(())
        } else {
            Err(SettingsError::invalid(format!("Cách viết không dùng được: {}", bad.join("; "))))
        }
    }
}

fn validate_threshold(t: f64) -> Result<(), SettingsError> {
    if (THRESHOLD_MIN..=THRESHOLD_MAX).contains(&t) {
        Ok(())
    } else {
        Err(SettingsError::invalid(format!("Ngưỡng phải trong khoảng {THRESHOLD_MIN}–{THRESHOLD_MAX}, không phải {t}")))
    }
}

fn db_error(e: anyhow::Error) -> SettingsError {
    SettingsError::failed(format!("cơ sở dữ liệu: {e:#}"))
}

/// `a{sv}` của `GetWake`/`SetWake`.
pub fn wake_map(info: &WakeInfo) -> Result<HashMap<String, OwnedVariant>, SettingsError> {
    let mut map = HashMap::new();
    map.insert("keywords".to_owned(), owned(info.keywords.clone())?);
    map.insert("threshold".to_owned(), OwnedVariant::from(info.threshold));
    map.insert("default_keywords".to_owned(), owned(info.default_keywords.clone())?);
    map.insert("default_threshold".to_owned(), OwnedVariant::from(info.default_threshold));
    map.insert("custom".to_owned(), OwnedVariant::from(info.custom));
    Ok(map)
}

fn owned<T: Into<Variant<'static>>>(value: T) -> Result<OwnedVariant, SettingsError> {
    OwnedVariant::try_from(value.into()).map_err(|e| SettingsError::failed(format!("giá trị D-Bus: {e}")))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Thư mục model tối thiểu cho `check_keywords`: từ điển âm vị và `tokens.txt`.
    struct ModelDir(PathBuf);

    impl ModelDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "islet-settings-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let model = dir.join("kws-test");
            std::fs::create_dir_all(&model).unwrap();
            std::fs::write(model.join("en.phone"), "HEY HH EY1\nNEKO N EY K O\nBOT B AO1 T\n").unwrap();
            std::fs::write(model.join("tokens.txt"), "HH\nEY1\nN\nEY\nK\nO\nB\nAO1\nT\n").unwrap();
            Self(dir)
        }

        fn config(&self) -> Config {
            toml::from_str(&format!(
                r#"
                [audio]
                models_dir = "{}"
                [audio.wake]
                model = "kws-test"
                keywords = ["HEY NEKO"]
                threshold = 0.3
                "#,
                self.0.display()
            ))
            .unwrap()
        }
    }

    impl Drop for ModelDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn service(cfg: &Config, store: &Arc<Store>) -> SettingsService {
        let ws = wake_settings(cfg, Some(store));
        let wake = Arc::new(WakeControl::disabled(ws.base, ws.models_dir));
        SettingsService::new(cfg.clone(), store.clone(), wake, Arc::new(Mutex::new("idle".into())))
    }

    fn changes(pairs: &[(&str, OwnedVariant)]) -> HashMap<String, OwnedVariant> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
    }

    #[test]
    fn no_stored_values_uses_config() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, ws.base.keywords);
        assert_eq!(ws.effective.threshold, ws.base.threshold);
        assert!(!ws.custom);
        assert!(ws.warnings.is_empty());
    }

    #[test]
    fn stored_values_override_config() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_KEYWORDS, &serde_json::json!(["HEY BOT"])).unwrap();
        store.set_setting(WAKE_THRESHOLD, &serde_json::json!(0.5)).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, vec![Keyword::Phrase("HEY BOT".into())]);
        assert_eq!(ws.effective.threshold, 0.5);
        assert!(ws.custom);
        assert!(ws.warnings.is_empty());
    }

    #[test]
    fn broken_stored_keyword_falls_back_to_config() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_KEYWORDS, &serde_json::json!(["HEY XYZ"])).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, ws.base.keywords);
        assert!(!ws.custom);
        assert_eq!(ws.warnings.len(), 1);
        assert!(ws.warnings[0].contains("HEY XYZ"), "{:?}", ws.warnings);
    }

    #[test]
    fn stored_threshold_out_of_range_falls_back() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_THRESHOLD, &serde_json::json!(0.99)).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.threshold, ws.base.threshold);
        assert!(!ws.custom);
        assert_eq!(ws.warnings.len(), 1);
    }

    #[test]
    fn valid_threshold_survives_broken_keywords() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        store.set_setting(WAKE_KEYWORDS, &serde_json::json!(["HEY XYZ"])).unwrap();
        store.set_setting(WAKE_THRESHOLD, &serde_json::json!(0.7)).unwrap();
        let ws = wake_settings(&cfg, Some(&store));
        assert_eq!(ws.effective.keywords, ws.base.keywords);
        assert_eq!(ws.effective.threshold, 0.7);
        assert!(ws.custom);
    }

    #[test]
    fn set_wake_saves_and_resets() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        let info = svc.set_wake(&changes(&[("threshold", OwnedVariant::from(0.6))])).unwrap();
        assert!((info.threshold - 0.6).abs() < 1e-6, "{}", info.threshold);
        assert!(info.custom);
        assert_eq!(store.setting(WAKE_THRESHOLD).unwrap().unwrap(), serde_json::json!(0.6));

        let info = svc.set_wake(&changes(&[("keywords", owned(vec!["HEY BOT".to_owned()]).unwrap())])).unwrap();
        assert_eq!(info.keywords, vec!["HEY BOT".to_owned()]);
        assert!((info.threshold - 0.6).abs() < 1e-6, "{}", info.threshold);

        let info = svc.set_wake(&changes(&[("reset", OwnedVariant::from(true))])).unwrap();
        assert!(!info.custom);
        assert_eq!(info.keywords, info.default_keywords);
        assert_eq!(info.threshold, info.default_threshold);
        assert!(store.setting(WAKE_KEYWORDS).unwrap().is_none());
        assert!(store.setting(WAKE_THRESHOLD).unwrap().is_none());
    }

    #[test]
    fn set_wake_rejects_bad_values() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        let err = svc.set_wake(&changes(&[("threshold", OwnedVariant::from(2.0))])).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.InvalidArgs");

        let err = svc.set_wake(&changes(&[("keywords", owned(vec!["HEY XYZ".to_owned()]).unwrap())])).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.InvalidArgs");
        assert!(format!("{err}").contains("HEY XYZ"), "{err}");

        let err = svc.set_wake(&changes(&[("keywords", owned(Vec::<String>::new()).unwrap())])).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.InvalidArgs");
    }

    #[test]
    fn start_wake_test_busy_or_no_audio() {
        let model = ModelDir::new();
        let cfg = model.config();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let svc = service(&cfg, &store);

        // Không có lớp âm thanh: Failed.
        let err = svc.start_wake_test(&HashMap::new()).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "org.freedesktop.DBus.Error.Failed");

        // Đang có lượt: Busy.
        *svc.state.lock().unwrap() = "listening".into();
        let err = svc.start_wake_test(&HashMap::new()).unwrap_err();
        assert_eq!(zbus::DBusError::name(&err).as_str(), "io.github.hotamago.Islet.Error.Busy");
    }

    #[test]
    fn key_names() {
        assert_eq!(agent_model("omp"), "agent.omp.model");
        assert_eq!(agent_effort("omp"), "agent.omp.effort");
        assert_eq!(AGENT, "agent");
    }
}
