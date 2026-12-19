//! SQLite: phiên Claude đang ghim và nhật ký các lần gọi.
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
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("tạo {}", dir.display()))?;
        }
        let conn = Connection::open(path).with_context(|| format!("mở {}", path.display()))?;
        Self::init(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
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
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // Một thao tác lỗi giữa chừng không làm hỏng kết nối SQLite, nên dùng tiếp được.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn pinned_session(&self) -> Result<Option<PinnedSession>> {
        Ok(self
            .conn()
            .query_row("SELECT id, cwd, pinned_at FROM claude_session WHERE slot = 1", [], |r| {
                Ok(PinnedSession {
                    id: r.get(0)?,
                    cwd: PathBuf::from(r.get::<_, String>(1)?),
                    pinned_at: r.get(2)?,
                })
            })
            .optional()?)
    }

    pub fn pin_session(&self, id: &str, cwd: &Path) -> Result<()> {
        self.conn().execute(
            "INSERT INTO claude_session (slot, id, cwd, pinned_at) VALUES (1, ?1, ?2, ?3)
             ON CONFLICT (slot) DO UPDATE SET id = ?1, cwd = ?2, pinned_at = ?3",
            params![id, cwd.to_string_lossy(), now()],
        )?;
        Ok(())
    }

    pub fn unpin_session(&self) -> Result<()> {
        self.conn().execute("DELETE FROM claude_session", [])?;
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
        assert!(s.pinned_session().unwrap().is_none());
        s.pin_session("a", Path::new("/x")).unwrap();
        s.pin_session("b", Path::new("/y")).unwrap();
        let p = s.pinned_session().unwrap().unwrap();
        assert_eq!((p.id.as_str(), p.cwd.as_path()), ("b", Path::new("/y")));
        s.unpin_session().unwrap();
        assert!(s.pinned_session().unwrap().is_none());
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
        Store::open(&path).unwrap().pin_session("a", Path::new("/x")).unwrap();
        assert_eq!(Store::open(&path).unwrap().pinned_session().unwrap().unwrap().id, "a");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
