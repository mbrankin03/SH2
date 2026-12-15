//! Pluggable blob storage (`BlobStore`) and encrypted bundle envelope schema (`SH2-313`).
//!
//! Day 1 uses [`LocalFsStore`] (atomic write + rename into `/mnt/vault/sh2-reports/bundles/<uuidv7>/`).
//! Horizontal multi-node deployments can swap in an S3/Cloudflare R2 implementation behind the
//! same [`BlobStore`] trait without changing any HTTP or indexing logic.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Plaintext bundle archive serialized as JSON before `age` E2E encryption.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaintextBundle {
    /// Envelope schema version (`1`).
    pub schema_version: u32,
    /// `playtest_note` or `crash`.
    pub report_type: String,
    /// Subsystem category slug (e.g., `rendering`, `camera`, `crash`).
    pub category: String,
    /// Optional tester alias (blank/None = anonymous).
    #[serde(default)]
    pub tester_name: Option<String>,
    /// Git commit SHA or build tag.
    #[serde(default)]
    pub build_sha: Option<String>,
    /// Application crate version.
    #[serde(default)]
    pub app_version: Option<String>,
    /// Sanitized `telemetry.json` contents.
    pub telemetry_json: String,
    /// Sanitized `logs.txt` contents.
    pub logs_txt: String,
    /// Human-readable `note.txt` summary.
    pub note_txt: String,
    /// Optional base64-encoded JPEG or PNG screenshot bytes.
    #[serde(default)]
    pub screenshot_b64: Option<String>,
}

impl PlaintextBundle {
    /// Decodes and validates magic bytes of the optional screenshot (`JPEG` or `PNG` only).
    pub fn decode_screenshot(&self) -> Result<Option<(Vec<u8>, &'static str)>, StorageError> {
        let Some(ref b64) = self.screenshot_b64 else {
            return Ok(None);
        };
        if b64.is_empty() {
            return Ok(None);
        }
        let bytes = STANDARD
            .decode(b64)
            .map_err(|e| StorageError::InvalidPayload(format!("invalid screenshot base64: {e}")))?;
        let mime = detect_image_mime(&bytes).ok_or_else(|| {
            StorageError::InvalidPayload("screenshot failed JPEG/PNG magic check".into())
        })?;
        Ok(Some((bytes, mime)))
    }
}

/// Validates JPEG (`FF D8 FF`) or PNG (`89 50 4E 47 0D 0A 1A 0A`) magic bytes.
#[must_use]
pub fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some("image/jpeg")
    } else if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        Some("image/png")
    } else {
        None
    }
}

/// Errors produced by blob storage operations.
#[derive(Debug, Error)]
pub enum StorageError {
    /// Disk quota exceeded (`MAX_STORAGE_BYTES`).
    #[error("storage quota exceeded ({used_bytes} / {limit_bytes} bytes)")]
    QuotaExceeded { used_bytes: u64, limit_bytes: u64 },
    /// Payload validation failed.
    #[error("invalid payload: {0}")]
    InvalidPayload(String),
    /// Requested blob was not found.
    #[error("blob not found: {0}")]
    NotFound(String),
    /// Underlying filesystem I/O error.
    #[error("storage I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Pluggable object storage backend for encrypted report bundles (`LocalFsStore` or S3/R2).
pub trait BlobStore: Send + Sync {
    /// Atomically persists an encrypted bundle blob under `report_id`.
    fn put_encrypted_bundle(&self, report_id: &str, bytes: &[u8]) -> Result<u64, StorageError>;
    /// Reads the stored encrypted bundle blob for `report_id`.
    fn get_encrypted_bundle(&self, report_id: &str) -> Result<Vec<u8>, StorageError>;
    /// Deletes the stored bundle for `report_id` (used by retention/triage cleanup).
    fn delete_bundle(&self, report_id: &str) -> Result<(), StorageError>;
    /// Health/writability check for `/api/v1/ready`.
    fn check_ready(&self) -> Result<(), StorageError>;
}

/// Local filesystem [`BlobStore`] writing atomically to `<root>/<uuidv7>/bundle.enc`.
pub struct LocalFsStore {
    root: PathBuf,
    max_storage_bytes: u64,
    used_bytes: AtomicU64,
}

impl LocalFsStore {
    /// Creates a new [`LocalFsStore`], ensuring `root` exists and seeding the atomic usage counter.
    pub fn new(root: PathBuf, max_storage_bytes: u64) -> Result<Self, StorageError> {
        fs::create_dir_all(&root)?;
        let initial_used = Self::compute_dir_size(&root);
        Ok(Self {
            root,
            max_storage_bytes,
            used_bytes: AtomicU64::new(initial_used),
        })
    }

    fn safe_bundle_dir(&self, report_id: &str) -> Result<PathBuf, StorageError> {
        if report_id.is_empty()
            || !report_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(StorageError::InvalidPayload("invalid report_id".into()));
        }
        Ok(self.root.join(report_id))
    }

    fn compute_dir_size(path: &Path) -> u64 {
        let mut total = 0u64;
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(meta) = entry.metadata() {
                    if meta.is_dir() {
                        total = total.saturating_add(Self::compute_dir_size(&p));
                    } else {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
        total
    }
}

impl BlobStore for LocalFsStore {
    fn put_encrypted_bundle(&self, report_id: &str, bytes: &[u8]) -> Result<u64, StorageError> {
        let incoming = bytes.len() as u64;
        // Atomically reserve quota bytes (O(1), prevents TOCTOU race under concurrent uploads).
        let mut current = self.used_bytes.load(Ordering::Relaxed);
        loop {
            let next = current.saturating_add(incoming);
            if next > self.max_storage_bytes {
                return Err(StorageError::QuotaExceeded {
                    used_bytes: current,
                    limit_bytes: self.max_storage_bytes,
                });
            }
            match self.used_bytes.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }

        let dir = match self.safe_bundle_dir(report_id) {
            Ok(d) => d,
            Err(e) => {
                self.used_bytes.fetch_sub(incoming, Ordering::AcqRel);
                return Err(e);
            }
        };
        if let Err(e) = fs::create_dir_all(&dir) {
            self.used_bytes.fetch_sub(incoming, Ordering::AcqRel);
            return Err(e.into());
        }

        // Atomic write: write to temp file in same directory, then rename.
        let tmp_path = dir.join("bundle.enc.tmp");
        let final_path = dir.join("bundle.enc");
        if let Err(e) =
            fs::write(&tmp_path, bytes).and_then(|()| fs::rename(&tmp_path, &final_path))
        {
            let _ = fs::remove_file(&tmp_path);
            self.used_bytes.fetch_sub(incoming, Ordering::AcqRel);
            return Err(e.into());
        }
        Ok(incoming)
    }

    fn get_encrypted_bundle(&self, report_id: &str) -> Result<Vec<u8>, StorageError> {
        let path = self.safe_bundle_dir(report_id)?.join("bundle.enc");
        if !path.exists() {
            return Err(StorageError::NotFound(report_id.to_string()));
        }
        Ok(fs::read(path)?)
    }

    fn delete_bundle(&self, report_id: &str) -> Result<(), StorageError> {
        let dir = self.safe_bundle_dir(report_id)?;
        if dir.exists() {
            let freed = Self::compute_dir_size(&dir);
            fs::remove_dir_all(dir)?;
            self.used_bytes.fetch_sub(
                freed.min(self.used_bytes.load(Ordering::Relaxed)),
                Ordering::AcqRel,
            );
        }
        Ok(())
    }

    fn check_ready(&self) -> Result<(), StorageError> {
        if !self.root.exists() {
            fs::create_dir_all(&self.root)?;
        }
        Ok(())
    }
}
