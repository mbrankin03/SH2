//! Strictly opt-in, E2E-encrypted asynchronous bug & crash report uploader (`SH2-313`).
//!
//! - Zero gameplay/frame-time impact: encrypts in RAM (`age` X25519 + HKDF-SHA256 + ChaCha20-Poly1305)
//!   and streams over HTTPS (`ureq` + `rustls` + `webpki-roots`) on a one-shot detached thread.
//! - Cross-platform: Linux, macOS, Windows, and Android (`NativeActivity`, zero OpenSSL).
//! - Crash safe (`panic = "abort"`): writes `.pending_upload` markers locally and sweeps on next launch.
//! - Space-safe: honors `keep_local_reports_after_upload` by deleting the local bundle folder **only**
//!   after a confirmed `201 Created` + `report_id` from the server.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::bundle::{SavedBugReport, DEFAULT_REPORTS_DIR, SH2_REPORTS_DIR_ENV};
use super::sanitize::{sanitize_logs, sanitize_telemetry, sanitize_text};
use super::telemetry::{BugReportKind, BugReportTelemetry};

/// Default HTTPS ingest endpoint on Matthew's homelab (via Cloudflare Tunnel).
pub const DEFAULT_REPORT_ENDPOINT_URL: &str = "https://sh2-reports.brankin.org/api/v1/ingest";

/// Environment variable overriding the ingest endpoint URL.
pub const SH2_REPORT_ENDPOINT_ENV: &str = "SH2_REPORT_ENDPOINT";

/// Environment variable supplying the revocable per-tester ingest Bearer token.
pub const SH2_REPORT_TOKEN_ENV: &str = "SH2_REPORT_TOKEN";

/// Environment variable supplying the server's `age` X25519 public key (`age1...`).
pub const SH2_REPORT_PUBKEY_ENV: &str = "SH2_REPORT_PUBKEY";

/// Optional filename next to `config.json` holding the ingest token (Android/Windows friendly).
pub const REPORT_TOKEN_FILENAME: &str = "report_token.txt";

/// 0-byte marker file written inside a crash bundle dir when `crash_upload_enabled` is `true`.
pub const PENDING_UPLOAD_MARKER: &str = ".pending_upload";

/// Result delivered back to the main loop over a non-blocking [`mpsc::Receiver`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadOutcome {
    /// Server accepted the encrypted bundle and returned its UUIDv7 `report_id`.
    Uploaded {
        /// Server-assigned UUIDv7 report ID.
        report_id: String,
        /// `true` if the local bundle folder was deleted (`keep_local_reports_after_upload == false`).
        local_deleted: bool,
    },
    /// Upload failed (offline, invalid token, timeout, etc.); local bundle was preserved.
    Failed(String),
}

/// Errors produced when validating or uploading a report.
#[derive(Debug, Error)]
pub enum UploadError {
    /// Non-HTTPS endpoint rejected (except `http://127.0.0.1` / `http://localhost` for local dev).
    #[error("insecure endpoint URL (HTTPS required): {0}")]
    InsecureEndpoint(String),
    /// Missing ingest Bearer token.
    #[error("missing ingest token (set SH2_REPORT_TOKEN or report_token.txt)")]
    MissingToken,
    /// Missing or invalid `age` X25519 public key.
    #[error("missing or invalid age public key: {0}")]
    InvalidPublicKey(String),
    /// Client-side E2E encryption failed.
    #[error("E2E encryption failed: {0}")]
    Encrypt(String),
    /// HTTP/network or server error.
    #[error("HTTP upload failed: {0}")]
    Http(String),
    /// Compiled without the `report-upload` Cargo feature.
    #[error("report-upload Cargo feature is disabled in this build")]
    FeatureDisabled,
}

/// Resolved upload parameters for a single report submission.
#[derive(Debug, Clone)]
pub struct ReportUploadConfig {
    /// Target HTTPS ingest URL.
    pub endpoint_url: String,
    /// Revocable Bearer ingest token (never written to `telemetry.json`).
    pub token: String,
    /// Server `age` X25519 public key (`age1...`).
    pub public_key: String,
    /// Optional tester alias (`None` = anonymous).
    pub tester_name: Option<String>,
    /// Whether to keep the local `reports/<date>/<id>/` directory after `201 Created`.
    pub keep_local_after_upload: bool,
    /// Application version string (e.g., `env!("CARGO_PKG_VERSION")`).
    pub app_version: String,
    /// Optional Git SHA / build identifier.
    pub build_sha: Option<String>,
}

/// Plaintext archive serialized to JSON in RAM and sealed with `age` before transmission.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedBundlePayload {
    /// Schema version (`1`).
    pub schema_version: u32,
    /// `"playtest_note"` or `"crash"`.
    pub report_type: String,
    /// Category slug.
    pub category: String,
    /// Optional tester alias.
    #[serde(default)]
    pub tester_name: Option<String>,
    /// Optional git build SHA.
    #[serde(default)]
    pub build_sha: Option<String>,
    /// Application version.
    #[serde(default)]
    pub app_version: Option<String>,
    /// Sanitized `telemetry.json`.
    pub telemetry_json: String,
    /// Sanitized `logs.txt`.
    pub logs_txt: String,
    /// Sanitized `note.txt`.
    pub note_txt: String,
    /// Optional base64-encoded JPEG/PNG screenshot.
    #[serde(default)]
    pub screenshot_b64: Option<String>,
}

/// Resolves a writable `reports/` root across **Linux, macOS, Windows, and Android**.
///
/// Honors `SH2_REPORTS_DIR` first; on Android uses `<android_dir>/reports` (since CWD is read-only);
/// on desktop falls back to `./reports`.
#[must_use]
pub fn resolve_reports_root_cross_platform(android_writable_dir: Option<&Path>) -> PathBuf {
    if let Ok(raw) = std::env::var(SH2_REPORTS_DIR_ENV) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(dir) = android_writable_dir {
        return dir.join(DEFAULT_REPORTS_DIR);
    }
    PathBuf::from(DEFAULT_REPORTS_DIR)
}

/// Resolves the ingest Bearer token from `SH2_REPORT_TOKEN` env var or `<config_dir>/report_token.txt`.
#[must_use]
pub fn resolve_ingest_token(config_dir: Option<&Path>) -> Option<String> {
    if let Ok(raw) = std::env::var(SH2_REPORT_TOKEN_ENV) {
        let t = raw.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    let candidate = config_dir
        .map(|d| d.join(REPORT_TOKEN_FILENAME))
        .unwrap_or_else(|| PathBuf::from(REPORT_TOKEN_FILENAME));
    if let Ok(raw) = fs::read_to_string(candidate) {
        let t = raw.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

/// Resolves the target ingest endpoint URL (`config_override` -> `SH2_REPORT_ENDPOINT` -> default).
#[must_use]
pub fn resolve_endpoint_url(config_override: Option<&str>) -> String {
    if let Some(url) = config_override.map(str::trim).filter(|s| !s.is_empty()) {
        return url.to_string();
    }
    if let Ok(env_url) = std::env::var(SH2_REPORT_ENDPOINT_ENV) {
        let t = env_url.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    DEFAULT_REPORT_ENDPOINT_URL.to_string()
}

/// Resolves the server's `age` X25519 public key (`config_override` -> `SH2_REPORT_PUBKEY`).
#[must_use]
pub fn resolve_public_key(config_override: Option<&str>) -> Option<String> {
    if let Some(pk) = config_override.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(pk.to_string());
    }
    std::env::var(SH2_REPORT_PUBKEY_ENV)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Enforces `https://` for all remote endpoints; permits `http://127.0.0.1` / `http://localhost`
/// solely for local development and automated integration tests (rejecting prefix-bypass hosts
/// like `http://localhost.evil.com` or `@` userinfo smuggling).
pub fn validate_endpoint_url(url: &str) -> Result<(), UploadError> {
    let trimmed = url.trim();
    if let Some(rest) = trimmed.strip_prefix("https://") {
        let authority = rest.split('/').next().unwrap_or("");
        if !authority.is_empty() && !authority.contains('@') {
            return Ok(());
        }
        return Err(UploadError::InsecureEndpoint(trimmed.to_string()));
    }
    if let Some(rest) = trimmed.strip_prefix("http://") {
        let authority = rest.split('/').next().unwrap_or("");
        if authority.contains('@') {
            return Err(UploadError::InsecureEndpoint(trimmed.to_string()));
        }
        let host = authority.split(':').next().unwrap_or("");
        if host == "127.0.0.1" || host == "localhost" {
            return Ok(());
        }
    }
    Err(UploadError::InsecureEndpoint(trimmed.to_string()))
}

/// Drops a 0-byte `.pending_upload` marker inside `bundle_dir` so next launch uploads it.
pub fn mark_pending_crash_upload(bundle_dir: &Path) -> std::io::Result<()> {
    fs::write(bundle_dir.join(PENDING_UPLOAD_MARKER), b"")
}

/// Builds a sanitized [`EncryptedBundlePayload`] from telemetry, logs, and optional screenshot.
#[must_use]
pub fn build_sanitized_payload(
    telemetry: &BugReportTelemetry,
    logs: &[String],
    screenshot_bytes: Option<&[u8]>,
    cfg: &ReportUploadConfig,
) -> EncryptedBundlePayload {
    let clean_telemetry = sanitize_telemetry(telemetry);
    let clean_logs = sanitize_logs(logs);
    let telemetry_json = serde_json::to_string(&clean_telemetry).unwrap_or_else(|_| "{}".into());
    let logs_txt = clean_logs.join("\n");
    let note_txt = sanitize_text(&clean_telemetry.note);

    #[cfg(feature = "report-upload")]
    let screenshot_b64 = screenshot_bytes.map(|b| {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(b)
    });
    #[cfg(not(feature = "report-upload"))]
    let screenshot_b64 = {
        let _ = screenshot_bytes;
        None
    };

    let report_type = match clean_telemetry.kind {
        BugReportKind::PlaytestNote => "playtest_note",
        BugReportKind::Crash => "crash",
    };

    EncryptedBundlePayload {
        schema_version: 1,
        report_type: report_type.to_string(),
        category: clean_telemetry.category.slug().to_string(),
        tester_name: cfg.tester_name.clone().filter(|s| !s.trim().is_empty()),
        build_sha: cfg.build_sha.clone(),
        app_version: Some(cfg.app_version.clone()),
        telemetry_json,
        logs_txt,
        note_txt,
        screenshot_b64,
    }
}

/// Encrypts `payload` in RAM using `age` (`X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305`).
#[cfg(feature = "report-upload")]
pub fn encrypt_payload_age(
    public_key: &str,
    payload: &EncryptedBundlePayload,
) -> Result<Vec<u8>, UploadError> {
    use std::io::Write as _;
    // Keep existing `age1...` X25519 recipient compatibility with deployed `sh2-reports` servers.
    #[allow(deprecated)]
    let recipient: age::x25519::Recipient = public_key
        .trim()
        .parse()
        .map_err(|e: &str| UploadError::InvalidPublicKey(e.to_string()))?;
    let plaintext = serde_json::to_vec(payload).map_err(|e| UploadError::Encrypt(e.to_string()))?;
    let encryptor =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(|e| UploadError::Encrypt(e.to_string()))?;
    let mut out = Vec::with_capacity(plaintext.len() + 256);
    let mut writer = encryptor
        .wrap_output(&mut out)
        .map_err(|e| UploadError::Encrypt(e.to_string()))?;
    writer
        .write_all(&plaintext)
        .map_err(|e| UploadError::Encrypt(e.to_string()))?;
    writer
        .finish()
        .map_err(|e| UploadError::Encrypt(e.to_string()))?;
    Ok(out)
}

/// Synchronously encrypts and uploads one report bundle via `ureq` (5s connect / 15s total).
#[cfg(feature = "report-upload")]
pub fn upload_bundle_blocking(
    payload: &EncryptedBundlePayload,
    cfg: &ReportUploadConfig,
) -> Result<String, UploadError> {
    use std::time::Duration;

    validate_endpoint_url(&cfg.endpoint_url)?;
    if cfg.token.trim().is_empty() {
        return Err(UploadError::MissingToken);
    }

    let ciphertext = encrypt_payload_age(&cfg.public_key, payload)?;
    let (content_type, body) = super::multipart::encode_multipart_form(
        "----SH2ReportUploadBoundary",
        &[
            ("report_type", payload.report_type.as_str()),
            ("category", payload.category.as_str()),
        ],
        "bundle_enc",
        "bundle.enc",
        "application/octet-stream",
        &ciphertext,
    );

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build();

    let resp = agent
        .post(&cfg.endpoint_url)
        .set("Authorization", &format!("Bearer {}", cfg.token.trim()))
        .set("Content-Type", &content_type)
        .send_bytes(&body)
        .map_err(|e| UploadError::Http(e.to_string()))?;

    let status = resp.status();
    let resp_text = resp
        .into_string()
        .map_err(|e| UploadError::Http(e.to_string()))?;
    if status != 200 && status != 201 {
        return Err(UploadError::Http(format!("HTTP {status}: {resp_text}")));
    }

    let parsed: serde_json::Value =
        serde_json::from_str(&resp_text).map_err(|e| UploadError::Http(e.to_string()))?;
    let report_id = parsed
        .get("report_id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| UploadError::Http("missing report_id in server response".to_string()))?;
    Ok(report_id.to_string())
}

/// Spawns a one-shot detached background thread to encrypt and upload a saved report bundle.
///
/// Zero impact on the 60 Hz main loop: caller polls the returned [`mpsc::Receiver`] non-blockingly.
/// If `cfg.keep_local_after_upload` is `false`, deletes `saved.bundle_dir` **only** after `201 Created`.
pub fn spawn_async_report_upload(
    saved: SavedBugReport,
    telemetry: BugReportTelemetry,
    logs: Vec<String>,
    screenshot_bytes: Option<Vec<u8>>,
    cfg: ReportUploadConfig,
) -> mpsc::Receiver<UploadOutcome> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let payload = build_sanitized_payload(&telemetry, &logs, screenshot_bytes.as_deref(), &cfg);
        #[cfg(feature = "report-upload")]
        let outcome = match upload_bundle_blocking(&payload, &cfg) {
            Ok(report_id) => {
                let local_deleted = if !cfg.keep_local_after_upload {
                    fs::remove_dir_all(&saved.bundle_dir).is_ok()
                } else {
                    false
                };
                UploadOutcome::Uploaded {
                    report_id,
                    local_deleted,
                }
            }
            Err(e) => UploadOutcome::Failed(e.to_string()),
        };
        #[cfg(not(feature = "report-upload"))]
        let outcome = {
            let _ = (&saved, &payload);
            UploadOutcome::Failed(UploadError::FeatureDisabled.to_string())
        };
        let _ = tx.send(outcome);
    });
    rx
}

/// Sweeps `<reports_root>/*/*/.pending_upload` crash bundles asynchronously on startup (`panic = "abort"` safe).
pub fn spawn_pending_crash_sweep(reports_root: PathBuf, cfg: ReportUploadConfig) {
    #[cfg(not(feature = "report-upload"))]
    {
        let _ = (reports_root, cfg);
    }
    #[cfg(feature = "report-upload")]
    std::thread::spawn(move || {
        let Ok(days) = fs::read_dir(&reports_root) else {
            return;
        };
        for day_entry in days.flatten() {
            let Ok(bundles) = fs::read_dir(day_entry.path()) else {
                continue;
            };
            for bundle_entry in bundles.flatten() {
                let dir = bundle_entry.path();
                let marker = dir.join(PENDING_UPLOAD_MARKER);
                if !marker.is_file() {
                    continue;
                }
                let Ok(telem_str) = fs::read_to_string(dir.join("telemetry.json")) else {
                    continue;
                };
                let Ok(telemetry) = serde_json::from_str::<BugReportTelemetry>(&telem_str) else {
                    continue;
                };
                let logs: Vec<String> = fs::read_to_string(dir.join("logs.txt"))
                    .unwrap_or_default()
                    .lines()
                    .map(String::from)
                    .collect();
                let payload = build_sanitized_payload(&telemetry, &logs, None, &cfg);
                if upload_bundle_blocking(&payload, &cfg).is_ok() {
                    let _ = fs::remove_file(&marker);
                    if !cfg.keep_local_after_upload {
                        let _ = fs::remove_dir_all(&dir);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_https_except_localhost() {
        assert!(validate_endpoint_url("https://sh2-reports.brankin.org/api/v1/ingest").is_ok());
        assert!(validate_endpoint_url("http://127.0.0.1:8097/api/v1/ingest").is_ok());
        assert!(validate_endpoint_url("http://localhost:8097/api/v1/ingest").is_ok());
        assert!(validate_endpoint_url("http://localhost/api/v1/ingest").is_ok());
        // Prefix-bypass & userinfo smuggling must be rejected:
        assert!(validate_endpoint_url("http://localhost.evil.com/api/v1/ingest").is_err());
        assert!(validate_endpoint_url("http://127.0.0.1.nip.io/api/v1/ingest").is_err());
        assert!(validate_endpoint_url("http://localhost@evil.com/api/v1/ingest").is_err());
        assert!(validate_endpoint_url("http://192.168.1.147:8097/api/v1/ingest").is_err());
        assert!(validate_endpoint_url("http://example.com/ingest").is_err());
    }

    #[test]
    fn failed_upload_preserves_local_bundle_even_when_keep_local_is_false() {
        let dir = std::env::temp_dir().join("sh2_313_offline_preserve_test");
        let _ = fs::remove_dir_all(&dir);
        let saved = super::super::bundle::write_bug_report_bundle(
            &dir,
            &BugReportTelemetry::default(),
            &["test log".to_string()],
            None,
        )
        .expect("write local bundle");
        assert!(saved.bundle_dir.exists());

        let cfg = ReportUploadConfig {
            endpoint_url: "http://example.invalid/ingest".to_string(),
            token: "sh2_ingest_test".to_string(),
            public_key: "age1invalid".to_string(),
            tester_name: None,
            keep_local_after_upload: false,
            app_version: "0.1.0".to_string(),
            build_sha: None,
        };
        let rx = spawn_async_report_upload(
            saved.clone(),
            BugReportTelemetry::default(),
            vec!["test log".to_string()],
            None,
            cfg,
        );
        let outcome = rx.recv().expect("outcome");
        assert!(matches!(outcome, UploadOutcome::Failed(_)));
        assert!(
            saved.bundle_dir.exists(),
            "local bundle must never be deleted on failed/offline upload"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn android_reports_root_uses_writable_app_dir() {
        let android_dir = Path::new("/sdcard/Android/data/org.sh2.port/files");
        let resolved = resolve_reports_root_cross_platform(Some(android_dir));
        assert_eq!(resolved, android_dir.join("reports"));
    }

    #[cfg(feature = "report-upload")]
    #[test]
    fn encrypt_payload_age_succeeds_with_valid_x25519_key() {
        #[allow(deprecated)]
        let id = age::x25519::Identity::generate();
        let pubkey = id.to_public().to_string();
        let cfg = ReportUploadConfig {
            endpoint_url: DEFAULT_REPORT_ENDPOINT_URL.to_string(),
            token: "sh2_ingest_test".to_string(),
            public_key: pubkey.clone(),
            tester_name: Some("tester".to_string()),
            keep_local_after_upload: true,
            app_version: "0.1.0".to_string(),
            build_sha: None,
        };
        let payload = build_sanitized_payload(
            &BugReportTelemetry::default(),
            &[concat!("/", "home", "/alice/log line").to_string()],
            None,
            &cfg,
        );
        assert!(payload.logs_txt.contains("<HOME>/log line"));
        let ct = encrypt_payload_age(&pubkey, &payload).expect("encrypt");
        assert!(ct.len() > 64);
    }
}
