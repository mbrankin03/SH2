//! Pure-Rust Adreno custom Vulkan driver `.zip` package parser, validator, and safe extractor (`SH2-299`).
//!
//! Supports standard AdrenoTools driver archives (e.g., Mesa Turnip, Qualcomm Apex) containing a
//! root `meta.json` descriptor and one or more `.so` shared libraries. Compiles and unit-tests on
//! all platforms with zero external native dependencies.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::zip_reader::read_zip_entries;

/// Subdirectory under `<app_data_dir>` storing extracted custom Vulkan driver packages.
pub const VULKAN_DRIVERS_SUBDIR: &str = "vulkan_drivers";

/// Metadata filename expected at the root of an AdrenoTools custom driver `.zip` archive.
pub const DRIVER_META_FILENAME: &str = "meta.json";

/// Metadata parsed from an Adreno custom Vulkan driver package's `meta.json` (`SH2-299`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverMeta {
    /// Human-readable driver package name (e.g., `"Mesa Turnip Driver v24.3.0"`).
    pub name: String,
    /// Optional human-readable description of GPU targets and changes.
    #[serde(default)]
    pub description: String,
    /// Optional driver package author or maintainer.
    #[serde(default)]
    pub author: String,
    /// Version string of the packaged Vulkan ICD.
    pub driver_version: String,
    /// Filename of the primary Vulkan ICD `.so` inside the archive (e.g., `"vulkan.ad07xx.so"`).
    pub library_name: String,
    /// Minimum Android API level required by this driver package (e.g., `28` or `30`).
    #[serde(default)]
    pub min_api: u32,
}

impl DriverMeta {
    /// Validates required metadata fields and ensures `library_name` is a single safe `.so` name.
    pub fn validate(&self) -> Result<(), DriverPackageError> {
        if self.name.trim().is_empty() {
            return Err(DriverPackageError::InvalidMetadata(
                "meta.json `name` must not be empty".to_string(),
            ));
        }
        if self.driver_version.trim().is_empty() {
            return Err(DriverPackageError::InvalidMetadata(
                "meta.json `driverVersion` must not be empty".to_string(),
            ));
        }
        let lib = self.library_name.trim();
        if lib.is_empty()
            || !lib.ends_with(".so")
            || lib.contains('/')
            || lib.contains('\\')
            || lib.contains('\0')
            || lib == "."
            || lib == ".."
            || lib.contains("..")
        {
            return Err(DriverPackageError::InvalidMetadata(format!(
                "meta.json `libraryName` is not a safe `.so` filename: `{}`",
                self.library_name
            )));
        }
        Ok(())
    }
}

/// A validated custom Adreno Vulkan driver extracted under `<app_data_dir>/vulkan_drivers/<slug>/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledDriver {
    /// Deterministic filesystem-safe directory slug for this driver package.
    pub slug: String,
    /// Parsed `meta.json` descriptor.
    pub meta: DriverMeta,
    /// Extraction directory (`<app_data_dir>/vulkan_drivers/<slug>`).
    pub install_dir: PathBuf,
    /// Full path to the primary Vulkan ICD `.so` (`install_dir.join(&meta.library_name)`).
    pub library_path: PathBuf,
}

/// Typed error returned while parsing, validating, extracting, or listing custom Vulkan drivers.
#[derive(Debug, thiserror::Error)]
pub enum DriverPackageError {
    /// Underlying filesystem I/O failure.
    #[error("driver package I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Malformed or truncated `.zip` container structure.
    #[error("invalid ZIP archive: {0}")]
    InvalidZip(String),
    /// ZIP entry uses a compression method other than Store (`0`) or Deflate (`8`).
    #[error("unsupported ZIP compression method: {0}")]
    UnsupportedCompression(u16),
    /// Decompressed entry bytes failed IEEE CRC-32 verification.
    #[error("CRC-32 mismatch for `{entry}`: expected 0x{expected:08x}, got 0x{actual:08x}")]
    CrcMismatch {
        /// Archive entry name.
        entry: String,
        /// Expected CRC-32 from the Central Directory.
        expected: u32,
        /// Actual CRC-32 computed over decompressed bytes.
        actual: u32,
    },
    /// Archive entry attempted zip-slip path traversal or used an absolute/unsafe path.
    #[error("rejected unsafe ZIP entry path (zip-slip protection): `{0}`")]
    ZipSlipPath(String),
    /// Archive did not contain a root `meta.json` file.
    #[error("driver archive is missing required `meta.json`")]
    MissingMetaJson,
    /// `meta.json` failed JSON deserialization.
    #[error("invalid `meta.json`: {0}")]
    InvalidMetaJson(#[from] serde_json::Error),
    /// `meta.json` parsed as JSON but violated semantic validation rules.
    #[error("invalid driver metadata: {0}")]
    InvalidMetadata(String),
    /// Primary ICD library declared in `meta.json` was not found in the archive.
    #[error("driver archive is missing declared library `{expected}`")]
    MissingLibrary {
        /// Expected library filename from `meta.json`.
        expected: String,
    },
}

/// Computes a deterministic lowercase ASCII slug from a driver's `name` and `driver_version`.
#[must_use]
pub fn driver_slug(meta: &DriverMeta) -> String {
    let combined = format!("{}-{}", meta.name.trim(), meta.driver_version.trim());
    let mut slug = String::with_capacity(combined.len());
    let mut prev_dash = false;
    for ch in combined.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "custom-driver".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Validates a raw ZIP entry path against zip-slip traversal, absolute paths, and unsafe segments.
pub fn validate_zip_entry_path(raw: &str) -> Result<PathBuf, DriverPackageError> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') || raw.starts_with('/') {
        return Err(DriverPackageError::ZipSlipPath(raw.to_string()));
    }
    // Reject Windows drive-letter prefixes (e.g., `C:foo`) even on Unix hosts.
    if raw.as_bytes().get(1) == Some(&b':') {
        return Err(DriverPackageError::ZipSlipPath(raw.to_string()));
    }
    let mut clean = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(DriverPackageError::ZipSlipPath(raw.to_string()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(DriverPackageError::ZipSlipPath(raw.to_string()));
    }
    Ok(clean)
}

/// Installs an Adreno custom Vulkan driver `.zip` file from `zip_path` into
/// `<app_data_dir>/vulkan_drivers/<slug>/`.
pub fn install_driver_zip(
    app_data_dir: &Path,
    zip_path: &Path,
) -> Result<InstalledDriver, DriverPackageError> {
    let bytes = fs::read(zip_path)?;
    install_driver_zip_bytes(app_data_dir, &bytes)
}

/// Parses, validates, and extracts an in-memory Adreno custom Vulkan driver `.zip` archive into
/// `<app_data_dir>/vulkan_drivers/<slug>/`.
pub fn install_driver_zip_bytes(
    app_data_dir: &Path,
    zip_bytes: &[u8],
) -> Result<InstalledDriver, DriverPackageError> {
    let entries = read_zip_entries(zip_bytes)?;

    let meta_entry = entries
        .iter()
        .find(|e| e.rel_path == Path::new(DRIVER_META_FILENAME))
        .ok_or(DriverPackageError::MissingMetaJson)?;
    let meta: DriverMeta = serde_json::from_slice(&meta_entry.data)?;
    meta.validate()?;

    let expected_lib = Path::new(&meta.library_name);
    let has_primary_lib = entries.iter().any(|e| {
        e.rel_path == expected_lib || e.rel_path.file_name() == Some(expected_lib.as_os_str())
    });
    if !has_primary_lib {
        return Err(DriverPackageError::MissingLibrary {
            expected: meta.library_name.clone(),
        });
    }

    let slug = driver_slug(&meta);
    let install_dir = app_data_dir.join(VULKAN_DRIVERS_SUBDIR).join(&slug);
    fs::create_dir_all(&install_dir)?;

    // Write validated `meta.json` and every `.so` shared library flattened into `install_dir`
    // root so `install_driver_zip_bytes` and `list_installed_drivers` always resolve
    // `install_dir.join(&meta.library_name)` consistently (even if archived under e.g. `lib/`).
    for entry in &entries {
        let is_meta = entry.rel_path == Path::new(DRIVER_META_FILENAME);
        let is_so = entry
            .rel_path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("so"));
        if !is_meta && !is_so {
            continue;
        }
        let target_path = if is_meta {
            install_dir.join(DRIVER_META_FILENAME)
        } else {
            let Some(file_name) = entry.rel_path.file_name() else {
                return Err(DriverPackageError::ZipSlipPath(entry.raw_name.clone()));
            };
            install_dir.join(file_name)
        };
        if !target_path.starts_with(&install_dir) {
            return Err(DriverPackageError::ZipSlipPath(entry.raw_name.clone()));
        }
        fs::write(&target_path, &entry.data)?;
        #[cfg(unix)]
        if is_so {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target_path, fs::Permissions::from_mode(0o755));
        }
    }

    let library_path = install_dir.join(&meta.library_name);
    if !library_path.is_file() {
        return Err(DriverPackageError::MissingLibrary {
            expected: meta.library_name.clone(),
        });
    }

    Ok(InstalledDriver {
        slug,
        meta,
        install_dir,
        library_path,
    })
}

/// Lists all valid custom Vulkan drivers installed under `<app_data_dir>/vulkan_drivers/`.
///
/// Malformed or incomplete subdirectories are logged and skipped rather than failing the scan.
pub fn list_installed_drivers(
    app_data_dir: &Path,
) -> Result<Vec<InstalledDriver>, DriverPackageError> {
    let drivers_root = app_data_dir.join(VULKAN_DRIVERS_SUBDIR);
    if !drivers_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut drivers = Vec::new();
    for entry in fs::read_dir(&drivers_root)? {
        let entry = entry?;
        let install_dir = entry.path();
        if !install_dir.is_dir() {
            continue;
        }
        let Some(slug) = install_dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let meta_path = install_dir.join(DRIVER_META_FILENAME);
        let Ok(meta_bytes) = fs::read(&meta_path) else {
            continue;
        };
        let Ok(meta) = serde_json::from_slice::<DriverMeta>(&meta_bytes) else {
            tracing::warn!(
                "[VulkanDriver] Skipping malformed driver metadata at {:?}",
                meta_path
            );
            continue;
        };
        if meta.validate().is_err() {
            tracing::warn!(
                "[VulkanDriver] Skipping driver with invalid metadata at {:?}",
                meta_path
            );
            continue;
        }
        let library_path = install_dir.join(&meta.library_name);
        if !library_path.is_file() {
            tracing::warn!(
                "[VulkanDriver] Skipping driver `{}`: missing library {:?}",
                slug,
                library_path
            );
            continue;
        }
        drivers.push(InstalledDriver {
            slug,
            meta,
            install_dir,
            library_path,
        });
    }
    drivers.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(drivers)
}
