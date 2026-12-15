//! 12-factor environment configuration for `sh2-reports` (`SH2-313`).

use std::net::SocketAddr;
use std::path::PathBuf;
use zeroize::Zeroizing;

/// Default maximum HTTP request body size (6 MiB: 5 MiB screenshot + 256 KiB telemetry/logs + overhead).
pub const DEFAULT_MAX_BODY_BYTES: usize = 6 * 1024 * 1024;

/// Default maximum screenshot payload size (5 MiB).
pub const DEFAULT_MAX_SCREENSHOT_BYTES: usize = 5 * 1024 * 1024;

/// Default maximum telemetry/log text payload size (256 KiB).
pub const DEFAULT_MAX_TEXT_BYTES: usize = 256 * 1024;

/// Default disk quota circuit breaker (5 GiB).
pub const DEFAULT_MAX_STORAGE_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// Default per-key/per-IP ingest rate limit per minute.
pub const DEFAULT_RATE_LIMIT_PER_MIN: u32 = 20;

/// Runtime configuration loaded exclusively from environment variables so the same container
/// image runs identically in Docker Compose, multi-node Docker, and Kubernetes.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Socket address to bind (`BIND_ADDR`, default `0.0.0.0:8097`).
    pub bind_addr: SocketAddr,
    /// Path to SQLite WAL database (`DB_PATH`, default `/data/cache/reports.db`).
    pub db_path: PathBuf,
    /// Directory for encrypted bundle blobs (`BLOBS_DIR`, default `/data/vault/bundles`).
    pub blobs_dir: PathBuf,
    /// Optional path to `age` X25519 private key file (`PRIVATE_KEY_FILE`).
    pub private_key_file: Option<PathBuf>,
    /// Optional inline `age` X25519 private key (`SH2_PRIVATE_KEY`), wrapped in `Zeroizing`.
    pub private_key_inline: Option<Zeroizing<String>>,
    /// Runtime-only 32+ byte HMAC pepper for token hashing (`SH2_TOKEN_PEPPER`).
    pub token_pepper: Zeroizing<String>,
    /// Hard streaming HTTP body cap in bytes (`MAX_BODY_BYTES`).
    pub max_body_bytes: usize,
    /// Hard disk quota cap in bytes (`MAX_STORAGE_BYTES`, returns `507` when exceeded).
    pub max_storage_bytes: u64,
    /// Per-token and per-IP sliding-window ingest limit per minute (`RATE_LIMIT_PER_MIN`).
    pub rate_limit_per_min: u32,
    /// Optional auto-prune age in days for triaged/old blobs (`REPORT_RETENTION_DAYS`).
    pub retention_days: Option<u32>,
    /// Optional key ID label advertised in `/api/v1/health` (`SH2_KEY_ID`, default `"2026-12"`).
    pub key_id: String,
}

impl ServerConfig {
    /// Loads server configuration from process environment variables.
    pub fn from_env() -> Result<Self, String> {
        let bind_raw = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8097".to_string());
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .map_err(|e| format!("invalid BIND_ADDR '{bind_raw}': {e}"))?;

        let db_path = PathBuf::from(
            std::env::var("DB_PATH").unwrap_or_else(|_| "/data/cache/reports.db".to_string()),
        );
        let blobs_dir = PathBuf::from(
            std::env::var("BLOBS_DIR").unwrap_or_else(|_| "/data/vault/bundles".to_string()),
        );
        let private_key_file = std::env::var("PRIVATE_KEY_FILE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let private_key_inline = std::env::var("SH2_PRIVATE_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(Zeroizing::new);

        let token_pepper = Zeroizing::new(
            std::env::var("SH2_TOKEN_PEPPER")
                .ok()
                .filter(|s| s.len() >= 16)
                .ok_or_else(|| {
                    "SH2_TOKEN_PEPPER must be set and at least 16 characters (refusing insecure default)"
                        .to_string()
                })?,
        );

        let max_body_bytes = parse_env_usize("MAX_BODY_BYTES", DEFAULT_MAX_BODY_BYTES);
        let max_storage_bytes = parse_env_u64("MAX_STORAGE_BYTES", DEFAULT_MAX_STORAGE_BYTES);
        let rate_limit_per_min = parse_env_u32("RATE_LIMIT_PER_MIN", DEFAULT_RATE_LIMIT_PER_MIN);
        let retention_days = std::env::var("REPORT_RETENTION_DAYS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&d| d > 0);
        let key_id = std::env::var("SH2_KEY_ID").unwrap_or_else(|_| "2026-12".to_string());

        Ok(Self {
            bind_addr,
            db_path,
            blobs_dir,
            private_key_file,
            private_key_inline,
            token_pepper,
            max_body_bytes,
            max_storage_bytes,
            rate_limit_per_min,
            retention_days,
            key_id,
        })
    }
}

fn parse_env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(default)
}

fn parse_env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(default)
}

fn parse_env_u32(key: &str, default: u32) -> u32 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(default)
}
