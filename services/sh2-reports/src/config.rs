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
    /// Public triage base URL used in Discord/Jira links (`PUBLIC_BASE_URL`).
    pub public_base_url: String,
    /// Optional Discord webhook URL for async new-report alerts (`DISCORD_WEBHOOK_URL`).
    pub discord_webhook_url: Option<Zeroizing<String>>,
    /// Whether to attach decrypted `screenshot.jpg` to Discord alerts (`DISCORD_ATTACH_SCREENSHOT`).
    pub discord_attach_screenshot: bool,
    /// Optional Jira Cloud base URL (`JIRA_BASE_URL`, e.g. `https://your-org.atlassian.net`).
    pub jira_base_url: Option<String>,
    /// Optional Jira Cloud account email (`JIRA_EMAIL`).
    pub jira_email: Option<String>,
    /// Optional Jira Cloud API token (`JIRA_API_TOKEN`).
    pub jira_api_token: Option<Zeroizing<String>>,
    /// Jira project key (`JIRA_PROJECT_KEY`, default `"SH2"`).
    pub jira_project_key: String,
    /// Jira parent epic key (`JIRA_EPIC_KEY`, default `"SH2-218"`).
    pub jira_epic_key: String,
    /// Jira issue type (`JIRA_ISSUE_TYPE`, default `"Task"`).
    pub jira_issue_type: String,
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
        let public_base_url = std::env::var("PUBLIC_BASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "https://sh2-reports.brankin.org".to_string());
        let discord_webhook_url = std::env::var("DISCORD_WEBHOOK_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref url) = discord_webhook_url {
            if !url.starts_with("https://") {
                return Err("DISCORD_WEBHOOK_URL must use https://".to_string());
            }
        }
        let discord_webhook_url = discord_webhook_url.map(Zeroizing::new);
        let discord_attach_screenshot = std::env::var("DISCORD_ATTACH_SCREENSHOT")
            .ok()
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(true);
        let jira_base_url = std::env::var("JIRA_BASE_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref url) = jira_base_url {
            if !url.starts_with("https://") {
                return Err("JIRA_BASE_URL must use https://".to_string());
            }
        }
        let jira_email = std::env::var("JIRA_EMAIL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let jira_api_token = std::env::var("JIRA_API_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(Zeroizing::new);
        let jira_project_key = std::env::var("JIRA_PROJECT_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "SH2".to_string());
        let jira_epic_key = std::env::var("JIRA_EPIC_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "SH2-218".to_string());
        let jira_issue_type = std::env::var("JIRA_ISSUE_TYPE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Task".to_string());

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
            public_base_url,
            discord_webhook_url,
            discord_attach_screenshot,
            jira_base_url,
            jira_email,
            jira_api_token,
            jira_project_key,
            jira_epic_key,
            jira_issue_type,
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
