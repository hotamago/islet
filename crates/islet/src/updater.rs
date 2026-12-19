//! Kiểm tra bản phát hành mới trên GitHub Releases (`hotamago/islet`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use crate::bus::UiMsg;
use crate::store::Store;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE: &str = "https://github.com/hotamago/islet/releases";
pub const RELEASES_API: &str = "https://api.github.com/repos/hotamago/islet/releases/latest";

const INITIAL_DELAY: Duration = Duration::from_secs(15);
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateState {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub error: String,
    notified_version: String,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            current_version: CURRENT_VERSION.to_owned(),
            latest_version: String::new(),
            update_available: false,
            release_url: RELEASES_PAGE.to_owned(),
            error: String::new(),
            notified_version: String::new(),
        }
    }
}

fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let base = clean.split(['-', '+']).next()?;
    let mut parts = base.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// So sánh hai chuỗi semver (bỏ qua tiền tố `v` và hậu tố `-pre`/`+build`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn fetch_latest_release(api_url: &str) -> Result<(String, String), String> {
    let agent =
        ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout_read(Duration::from_secs(5)).build();
    let resp = agent
        .get(api_url)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", &format!("islet/{CURRENT_VERSION}"))
        .call()
        .map_err(|e| format!("không kiểm tra được cập nhật: {e}"))?;
    let body = resp.into_string().map_err(|e| format!("đọc phản hồi cập nhật lỗi: {e}"))?;
    let val: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("phản hồi cập nhật không phải JSON: {e}"))?;
    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "phản hồi cập nhật thiếu tag_name".to_owned())?;
    let url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(RELEASES_PAGE)
        .to_owned();
    Ok((tag.trim_start_matches(['v', 'V']).to_owned(), url))
}

/// Tay cầm kiểm tra cập nhật dùng chung giữa dịch vụ cài đặt và tác vụ nền.
pub struct UpdateControl {
    api_url: String,
    state: Mutex<UpdateState>,
}

impl UpdateControl {
    pub fn new() -> Self {
        Self::with_url(RELEASES_API.to_owned())
    }

    pub fn with_url(api_url: String) -> Self {
        Self { api_url, state: Mutex::new(UpdateState::default()) }
    }

    pub fn snapshot(&self) -> UpdateState {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub async fn check_now(&self) -> UpdateState {
        let url = self.api_url.clone();
        let res = tokio::task::spawn_blocking(move || fetch_latest_release(&url))
            .await
            .unwrap_or_else(|e| Err(format!("lỗi tác vụ kiểm tra cập nhật: {e}")));
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match res {
            Ok((latest, release_url)) => {
                g.update_available = is_newer(&latest, &g.current_version);
                g.latest_version = latest;
                g.release_url = release_url;
                g.error.clear();
            }
            Err(e) => {
                g.error = e;
            }
        }
        g.clone()
    }

    /// Chạy nền kiểm tra định kỳ khi `general.check_updates` đang bật; chỉ phát tín hiệu một lần mỗi phiên bản mới.
    pub fn spawn_background(self: &Arc<Self>, store: Arc<Store>, ui: UnboundedSender<UiMsg>) {
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(INITIAL_DELAY).await;
            let mut interval = tokio::time::interval(CHECK_INTERVAL);
            loop {
                interval.tick().await;
                if !crate::settings::general_check_updates(Some(&store)) {
                    continue;
                }
                let snap = me.check_now().await;
                if snap.update_available && !snap.latest_version.is_empty() {
                    let should_notify = {
                        let mut g = me.state.lock().unwrap_or_else(|e| e.into_inner());
                        if g.notified_version != snap.latest_version {
                            g.notified_version = snap.latest_version.clone();
                            true
                        } else {
                            false
                        }
                    };
                    if should_notify {
                        tracing::info!(latest = %snap.latest_version, "đã có phiên bản Islet mới");
                        let _ = ui.send(UiMsg::UpdateAvailable { version: snap.latest_version, url: snap.release_url });
                    }
                }
            }
        });
    }
}

impl Default for UpdateControl {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn semver_comparison_handles_prefixes_and_prereleases() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(is_newer("v0.2.0-rc1", "0.1.0"));
        assert!(!is_newer("bad", "0.1.0"));
    }

    #[tokio::test]
    async fn check_now_parses_release_json_and_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let responses = [
                ("200 OK", r#"{"tag_name":"v9.9.9","html_url":"https://example.test/v9.9.9"}"#),
                ("500 Internal Server Error", "boom"),
            ];
            for (status, body) in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                    let mut all = Vec::new();
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = stream.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        all.extend_from_slice(&buf[..n]);
                        if all.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            }
        });

        let ctrl = UpdateControl::with_url(format!("http://{addr}/latest"));
        let s1 = ctrl.check_now().await;
        assert!(s1.update_available, "{s1:?}");
        assert_eq!(s1.latest_version, "9.9.9");
        assert_eq!(s1.release_url, "https://example.test/v9.9.9");
        assert!(s1.error.is_empty());

        let s2 = ctrl.check_now().await;
        assert!(!s2.error.is_empty());
    }
}
