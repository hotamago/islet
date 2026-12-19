//! SQLite: phiên ghim theo agent, cài đặt chỉnh trong cửa sổ cài đặt, và nhật ký các lần gọi.
//!
//! Nhật ký là nguồn để bổ sung câu mẫu: câu nào rơi xuống lớp 2 nhiều thì nên thành lệnh lớp 1.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

const MIGRATIONS: &[&str] = &[
    // 1: bảng đầu tiên
    "CREATE TABLE claude_session (
         slot      INTEGER PRIMARY KEY CHECK (slot = 1),
         id        TEXT NOT NULL,
         cwd       TEXT NOT NULL,
         pinned_at TEXT NOT NULL
     );
     CREATE TABLE interaction (
         id         INTEGER PRIMARY KEY,
         ts         TEXT NOT NULL,
         source     TEXT NOT NULL,
         transcript TEXT,
         layer      INTEGER,
         intent     TEXT,
         score      REAL,
         outcome    TEXT NOT NULL,
         latency_ms INTEGER
     );
     CREATE INDEX interaction_ts ON interaction (ts);",
    // 2: phiên ghim theo từng agent, cài đặt (giá trị JSON) đè lên config.toml
    "CREATE TABLE agent_session (
         agent     TEXT PRIMARY KEY,
         id        TEXT NOT NULL,
         cwd       TEXT NOT NULL,
         pinned_at TEXT NOT NULL
     );
     INSERT INTO agent_session (agent, id, cwd, pinned_at)
         SELECT 'claude', id, cwd, pinned_at FROM claude_session;
     DROP TABLE claude_session;
     CREATE TABLE setting (
         key   TEXT PRIMARY KEY,
         value TEXT NOT NULL
     );",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedSession {
    pub id: String,
    pub cwd: PathBuf,
    pub pinned_at: String,
}

/// Một lần gọi đã xong, để ghi nhật ký.
#[derive(Debug, Clone, Default)]
pub struct InteractionRecord {
    pub source: String,
    pub transcript: Option<String>,
    pub layer: Option<u8>,
    pub intent: Option<String>,
    pub score: Option<f32>,
    pub outcome: String,
    pub latency_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct UnmatchedRow {
    pub ts: String,
    pub transcript: String,
    pub count: u64,
}

pub struct Store {
    conn: Mutex<Connection>,
    /// Thư mục chứa file cơ sở dữ liệu; `None` khi chạy trong RAM.
    dir: Option<PathBuf>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("tạo {}", dir.display()))?;
        }
        let conn = Connection::open(path).with_context(|| format!("mở {}", path.display()))?;
        let mut store = Self::init(conn)?;
        store.dir = path.parent().map(Path::to_path_buf);
        Ok(store)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    /// Thư mục giữ các lần ghi mẫu giọng, cạnh file cơ sở dữ liệu. `None` khi chạy trong RAM.
    pub fn voice_dir(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join("voice"))
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", 2000)?;
        let version = conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        if version < MIGRATIONS.len() {
            let tx = conn.transaction()?;
            for sql in &MIGRATIONS[version..] {
                tx.execute_batch(sql)?;
            }
            tx.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
            tx.commit()?;
        }
        Ok(Self { conn: Mutex::new(conn), dir: None })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // Một thao tác lỗi giữa chừng không làm hỏng kết nối SQLite, nên dùng tiếp được.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn pinned_session(&self, agent: &str) -> Result<Option<PinnedSession>> {
        Ok(self
            .conn()
            .query_row("SELECT id, cwd, pinned_at FROM agent_session WHERE agent = ?1", [agent], |r| {
                Ok(PinnedSession { id: r.get(0)?, cwd: PathBuf::from(r.get::<_, String>(1)?), pinned_at: r.get(2)? })
            })
            .optional()?)
    }

    pub fn pin_session(&self, agent: &str, id: &str, cwd: &Path) -> Result<()> {
        self.conn().execute(
            "INSERT INTO agent_session (agent, id, cwd, pinned_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (agent) DO UPDATE SET id = ?2, cwd = ?3, pinned_at = ?4",
            params![agent, id, cwd.to_string_lossy(), now()],
        )?;
        Ok(())
    }

    pub fn unpin_session(&self, agent: &str) -> Result<()> {
        self.conn().execute("DELETE FROM agent_session WHERE agent = ?1", [agent])?;
        Ok(())
    }

    /// Một giá trị cài đặt đã lưu (JSON), `None` nếu chưa có.
    pub fn setting(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let text: Option<String> =
            self.conn().query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        match text {
            Some(t) => Ok(Some(serde_json::from_str(&t).with_context(|| format!("cài đặt {key} không phải JSON"))?)),
            None => Ok(None),
        }
    }

    pub fn set_setting(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        let text = serde_json::to_string(value)?;
        self.conn().execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2",
            params![key, text],
        )?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<()> {
        self.conn().execute("DELETE FROM setting WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn log_interaction(&self, rec: &InteractionRecord) -> Result<()> {
        self.conn().execute(
            "INSERT INTO interaction (ts, source, transcript, layer, intent, score, outcome, latency_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                now(),
                rec.source,
                rec.transcript,
                rec.layer,
                rec.intent,
                rec.score,
                rec.outcome,
                rec.latency_ms.map(|v| v as i64),
            ],
        )?;
        Ok(())
    }

    /// Các câu rơi xuống lớp 2, gộp theo chữ, nhiều nhất trước.
    pub fn unmatched(&self, limit: usize) -> Result<Vec<UnmatchedRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT max(ts), transcript, count(*) FROM interaction
             WHERE layer = 2 AND transcript IS NOT NULL AND transcript <> ''
             GROUP BY lower(transcript) ORDER BY count(*) DESC, max(ts) DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([limit as i64], |r| {
                Ok(UnmatchedRow { ts: r.get(0)?, transcript: r.get(1)?, count: r.get::<_, i64>(2)? as u64 })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

pub fn default_db_path() -> PathBuf {
    crate::config::data_home().join("islet.db")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_replace_unpin() {
        let s = Store::open_in_memory().unwrap();
        assert!(s.pinned_session("claude").unwrap().is_none());
        s.pin_session("claude", "a", Path::new("/x")).unwrap();
        s.pin_session("claude", "b", Path::new("/y")).unwrap();
        let p = s.pinned_session("claude").unwrap().unwrap();
        assert_eq!((p.id.as_str(), p.cwd.as_path()), ("b", Path::new("/y")));
        s.unpin_session("claude").unwrap();
        assert!(s.pinned_session("claude").unwrap().is_none());
    }

    #[test]
    fn agents_pin_separately() {
        let s = Store::open_in_memory().unwrap();
        s.pin_session("claude", "a", Path::new("/x")).unwrap();
        s.pin_session("omp", "b", Path::new("/y")).unwrap();
        assert_eq!(s.pinned_session("claude").unwrap().unwrap().id, "a");
        assert_eq!(s.pinned_session("omp").unwrap().unwrap().id, "b");
        s.unpin_session("omp").unwrap();
        assert!(s.pinned_session("omp").unwrap().is_none());
        assert_eq!(s.pinned_session("claude").unwrap().unwrap().id, "a");
    }

    #[test]
    fn migration_moves_claude_session_to_agent_session() {
        let dir = std::env::temp_dir().join(format!("islet-store-migrate-{}", std::process::id()));
        let path = dir.join("t.db");
        std::fs::create_dir_all(&dir).unwrap();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute(
                "INSERT INTO claude_session (slot, id, cwd, pinned_at) VALUES (1, 'abc', '/x', '2026-01-01')",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let p = s.pinned_session("claude").unwrap().unwrap();
        assert_eq!((p.id.as_str(), p.cwd.as_path(), p.pinned_at.as_str()), ("abc", Path::new("/x"), "2026-01-01"));
        assert!(s.pinned_session("omp").unwrap().is_none());
        let has_old: bool = s
            .conn()
            .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'claude_session'", [], |r| r.get::<_, i64>(0))
            .unwrap()
            > 0;
        assert!(!has_old);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn setting_roundtrip() {
        let s = Store::open_in_memory().unwrap();
        assert!(s.setting("wake.threshold").unwrap().is_none());
        s.set_setting("wake.threshold", &serde_json::json!(0.4)).unwrap();
        assert_eq!(s.setting("wake.threshold").unwrap().unwrap(), serde_json::json!(0.4));
        s.set_setting("wake.threshold", &serde_json::json!(0.5)).unwrap();
        assert_eq!(s.setting("wake.threshold").unwrap().unwrap(), serde_json::json!(0.5));
        s.set_setting("wake.keywords", &serde_json::json!(["HEY NEKO"])).unwrap();
        assert_eq!(s.setting("wake.keywords").unwrap().unwrap(), serde_json::json!(["HEY NEKO"]));
        s.delete_setting("wake.threshold").unwrap();
        assert!(s.setting("wake.threshold").unwrap().is_none());
    }

    #[test]
    fn unmatched_groups_layer2_only() {
        let s = Store::open_in_memory().unwrap();
        for (t, layer) in [("Thời tiết", 2), ("thời tiết", 2), ("chụp màn hình", 1), ("viết thơ", 2)] {
            s.log_interaction(&InteractionRecord {
                source: "test".into(),
                transcript: Some(t.into()),
                layer: Some(layer),
                outcome: "ok".into(),
                ..Default::default()
            })
            .unwrap();
        }
        let rows = s.unmatched(10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].count, 2);
    }

    #[test]
    fn reopen_keeps_schema() {
        let dir = std::env::temp_dir().join(format!("islet-store-{}", std::process::id()));
        let path = dir.join("t.db");
        Store::open(&path).unwrap().pin_session("claude", "a", Path::new("/x")).unwrap();
        assert_eq!(Store::open(&path).unwrap().pinned_session("claude").unwrap().unwrap().id, "a");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
