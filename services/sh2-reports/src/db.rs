//! Pluggable metadata index (`ReportIndex`) with SQLite WAL implementation (`SH2-313`).
//!
//! Stores only non-PII report metadata and `HMAC-SHA-256`-hashed revocable ingest tokens.
//! Raw client IP addresses are **never** stored.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::crypto::verify_token_hmac;

/// Metadata record persisted for each ingested bug or crash report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRecord {
    /// Server-assigned UUIDv7.
    pub report_id: String,
    /// UTC ISO-8601 receipt timestamp.
    pub received_at: String,
    /// `playtest_note` or `crash`.
    pub report_type: String,
    /// Subsystem category (`rendering`, `camera`, `crash`, etc.).
    pub category: String,
    /// Optional tester alias (blank/None = anonymous).
    pub tester_name: Option<String>,
    /// Concise device summary (`<os>/<arch> • <gpu_adapter>`, e.g. `linux/x86_64 • RTX 4080`).
    #[serde(default)]
    pub device: Option<String>,
    /// Stage/room ID extracted from telemetry (if decrypted at ingest).
    pub room_id: Option<String>,
    /// Stage name extracted from telemetry (if decrypted at ingest).
    pub stage_name: Option<String>,
    /// Git SHA / build identifier.
    pub build_sha: Option<String>,
    /// Application version.
    pub app_version: Option<String>,
    /// Short note preview (truncated to 240 chars).
    pub note_preview: String,
    /// Whether the report included a screenshot.
    pub has_screenshot: bool,
    /// Encrypted blob size in bytes.
    pub blob_bytes: u64,
    /// Encryption key ID (`kid`).
    pub key_id: String,
    /// Triage status (`new`, `triaged`, `promoted`, `closed`).
    pub status: String,
    /// Token prefix that submitted the report (for abuse auditing, never the secret).
    pub token_prefix: String,
    /// Jira issue key created via one-click promotion (e.g., `SH2-325`), if promoted.
    #[serde(default)]
    pub jira_key: Option<String>,
}

/// Filter parameters for `GET /api/v1/reports`.
#[derive(Debug, Default, Deserialize)]
pub struct ReportQuery {
    pub report_type: Option<String>,
    pub category: Option<String>,
    pub room_id: Option<String>,
    pub tester_name: Option<String>,
    pub device: Option<String>,
    pub build_sha: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
}

/// Metadata row for a revocable ingest token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenRecord {
    pub id: i64,
    pub label: String,
    pub prefix: String,
    pub created_at: String,
    pub revoked_at: Option<String>,
}

/// Errors produced by index queries.
#[derive(Debug, Error)]
pub enum DbError {
    /// Underlying SQLite error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Filesystem error creating parent DB directory.
    #[error("database I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Pluggable metadata index trait (`SqliteIndex` on Day 1, PostgreSQL for multi-node scale).
pub trait ReportIndex: Send + Sync {
    fn insert_report(&self, rec: &ReportRecord) -> Result<(), DbError>;
    fn list_reports(&self, q: &ReportQuery) -> Result<Vec<ReportRecord>, DbError>;
    fn get_report(&self, report_id: &str) -> Result<Option<ReportRecord>, DbError>;
    fn delete_report(&self, report_id: &str) -> Result<bool, DbError>;
    fn mark_report_promoted(&self, report_id: &str, jira_key: &str) -> Result<bool, DbError>;
    fn insert_token(
        &self,
        label: &str,
        prefix: &str,
        token_hmac: &str,
        created_at: &str,
    ) -> Result<i64, DbError>;
    fn revoke_token_by_prefix(&self, prefix: &str, revoked_at: &str) -> Result<bool, DbError>;
    fn list_tokens(&self) -> Result<Vec<TokenRecord>, DbError>;
    /// Validates `candidate_token` using constant-time `HMAC-SHA-256(pepper, token)` comparison.
    /// Returns the matching token's `prefix` if active and valid.
    fn authenticate_token(
        &self,
        pepper: &str,
        candidate_token: &str,
    ) -> Result<Option<String>, DbError>;
    fn check_ready(&self) -> Result<(), DbError>;
}

/// SQLite WAL-mode implementation of [`ReportIndex`].
pub struct SqliteIndex {
    conn: Mutex<Connection>,
}

impl SqliteIndex {
    /// Opens or creates the SQLite database at `path` in WAL mode with `busy_timeout = 5000ms`.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS reports (
                report_id TEXT PRIMARY KEY,
                received_at TEXT NOT NULL,
                report_type TEXT NOT NULL,
                category TEXT NOT NULL,
                tester_name TEXT,
                room_id TEXT,
                stage_name TEXT,
                build_sha TEXT,
                app_version TEXT,
                note_preview TEXT NOT NULL,
                has_screenshot INTEGER NOT NULL DEFAULT 0,
                blob_bytes INTEGER NOT NULL DEFAULT 0,
                key_id TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'new',
                token_prefix TEXT NOT NULL,
                jira_key TEXT,
                device TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_reports_received_at ON reports(received_at DESC);
            CREATE INDEX IF NOT EXISTS idx_reports_category ON reports(category);
            CREATE INDEX IF NOT EXISTS idx_reports_room_id ON reports(room_id);

            CREATE TABLE IF NOT EXISTS ingest_tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                label TEXT NOT NULL,
                prefix TEXT NOT NULL UNIQUE,
                token_hmac TEXT NOT NULL,
                created_at TEXT NOT NULL,
                revoked_at TEXT
            );
            ",
        )?;
        // Safe migrations for existing databases created before `jira_key` / `device` were added.
        let _ = conn.execute("ALTER TABLE reports ADD COLUMN jira_key TEXT", []);
        let _ = conn.execute("ALTER TABLE reports ADD COLUMN device TEXT", []);
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }
}

impl ReportIndex for SqliteIndex {
    fn insert_report(&self, rec: &ReportRecord) -> Result<(), DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO reports (
                report_id, received_at, report_type, category, tester_name,
                room_id, stage_name, build_sha, app_version, note_preview,
                has_screenshot, blob_bytes, key_id, status, token_prefix, jira_key, device
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                rec.report_id,
                rec.received_at,
                rec.report_type,
                rec.category,
                rec.tester_name,
                rec.room_id,
                rec.stage_name,
                rec.build_sha,
                rec.app_version,
                rec.note_preview,
                i64::from(rec.has_screenshot),
                rec.blob_bytes as i64,
                rec.key_id,
                rec.status,
                rec.token_prefix,
                rec.jira_key,
                rec.device,
            ],
        )?;
        Ok(())
    }

    fn list_reports(&self, q: &ReportQuery) -> Result<Vec<ReportRecord>, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let limit = q.limit.unwrap_or(100).min(500) as i64;
        let device_like = q
            .device
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_ascii_lowercase()));
        let mut stmt = conn.prepare(
            "SELECT report_id, received_at, report_type, category, tester_name,
                    room_id, stage_name, build_sha, app_version, note_preview,
                    has_screenshot, blob_bytes, key_id, status, token_prefix, jira_key, device
             FROM reports
             WHERE (?1 IS NULL OR report_type = ?1)
               AND (?2 IS NULL OR category = ?2)
               AND (?3 IS NULL OR room_id = ?3)
               AND (?4 IS NULL OR tester_name = ?4)
               AND (?5 IS NULL OR build_sha = ?5)
               AND (?6 IS NULL OR status = ?6)
               AND (?7 IS NULL OR LOWER(COALESCE(device, '')) LIKE ?7)
             ORDER BY received_at DESC
             LIMIT ?8",
        )?;
        let rows = stmt.query_map(
            params![
                q.report_type,
                q.category,
                q.room_id,
                q.tester_name,
                q.build_sha,
                q.status,
                device_like,
                limit
            ],
            row_to_report,
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn get_report(&self, report_id: &str) -> Result<Option<ReportRecord>, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT report_id, received_at, report_type, category, tester_name,
                    room_id, stage_name, build_sha, app_version, note_preview,
                    has_screenshot, blob_bytes, key_id, status, token_prefix, jira_key, device
             FROM reports WHERE report_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![report_id], row_to_report)?;
        match rows.next() {
            Some(r) => Ok(Some(r?)),
            None => Ok(None),
        }
    }

    fn delete_report(&self, report_id: &str) -> Result<bool, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let affected = conn.execute(
            "DELETE FROM reports WHERE report_id = ?1",
            params![report_id],
        )?;
        Ok(affected > 0)
    }

    fn mark_report_promoted(&self, report_id: &str, jira_key: &str) -> Result<bool, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let affected = conn.execute(
            "UPDATE reports SET jira_key = ?1, status = 'promoted' WHERE report_id = ?2",
            params![jira_key, report_id],
        )?;
        Ok(affected > 0)
    }

    fn insert_token(
        &self,
        label: &str,
        prefix: &str,
        token_hmac: &str,
        created_at: &str,
    ) -> Result<i64, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO ingest_tokens (label, prefix, token_hmac, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![label, prefix, token_hmac, created_at],
        )?;
        Ok(conn.last_insert_rowid())
    }

    fn revoke_token_by_prefix(&self, prefix: &str, revoked_at: &str) -> Result<bool, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let affected = conn.execute(
            "UPDATE ingest_tokens SET revoked_at = ?1 WHERE prefix = ?2 AND revoked_at IS NULL",
            params![revoked_at, prefix],
        )?;
        Ok(affected > 0)
    }

    fn list_tokens(&self) -> Result<Vec<TokenRecord>, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, label, prefix, created_at, revoked_at FROM ingest_tokens ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TokenRecord {
                id: r.get(0)?,
                label: r.get(1)?,
                prefix: r.get(2)?,
                created_at: r.get(3)?,
                revoked_at: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn authenticate_token(
        &self,
        pepper: &str,
        candidate_token: &str,
    ) -> Result<Option<String>, DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT prefix, token_hmac FROM ingest_tokens WHERE revoked_at IS NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut matched = None;
        for row in rows {
            let (prefix, stored_hmac) = row?;
            if verify_token_hmac(pepper, candidate_token, &stored_hmac) {
                matched = Some(prefix);
            }
        }
        Ok(matched)
    }

    fn check_ready(&self) -> Result<(), DbError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let _: i64 = conn.query_row("SELECT 1", [], |r| r.get(0))?;
        Ok(())
    }
}

fn row_to_report(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReportRecord> {
    Ok(ReportRecord {
        report_id: r.get(0)?,
        received_at: r.get(1)?,
        report_type: r.get(2)?,
        category: r.get(3)?,
        tester_name: r.get(4)?,
        room_id: r.get(5)?,
        stage_name: r.get(6)?,
        build_sha: r.get(7)?,
        app_version: r.get(8)?,
        note_preview: r.get(9)?,
        has_screenshot: r.get::<_, i64>(10)? != 0,
        blob_bytes: r.get::<_, i64>(11)? as u64,
        key_id: r.get(12)?,
        status: r.get(13)?,
        token_prefix: r.get(14)?,
        jira_key: r.get(15)?,
        device: r.get(16)?,
    })
}
