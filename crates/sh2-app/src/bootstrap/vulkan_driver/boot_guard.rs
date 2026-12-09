//! Persistent sentinel-file boot-loop guard for custom Adreno Vulkan drivers (`SH2-299`).
//!
//! Because incompatible custom Vulkan ICDs frequently crash via native `SIGSEGV`, `SIGABRT`, or
//! `panic = "abort"` during `vkCreateInstance` / `vkCreateDevice` (bypassing Rust unwind handlers),
//! this guard writes `<app_data_dir>/vulkan_driver_pending.flag` and `sync_all()`s it **before**
//! attempting custom driver load + `adapter.request_device()`. The sentinel is removed **only**
//! after `wgpu::Device` creation succeeds.
//!
//! On the next launch, if `vulkan_driver_pending.flag` is still present, custom driver loading is
//! automatically bypassed in favor of the stock system Vulkan driver (`/system/lib64/libvulkan.so`)
//! until the user explicitly resets the guard or selects a different driver.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Filename of the persistent boot-loop sentinel inside `<app_data_dir>`.
pub const SENTINEL_FILENAME: &str = "vulkan_driver_pending.flag";

/// Structured reason why custom Adreno Vulkan driver loading fell back to stock Vulkan (`SH2-299`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverFallbackReason {
    /// No custom Vulkan driver path is configured (`video.custom_vulkan_driver_path == None`).
    StockConfigured,
    /// Current target OS does not use Android `libadrenotools` custom Vulkan loading.
    UnsupportedPlatform,
    /// `vulkan_driver_pending.flag` was already present on startup, indicating the previous boot
    /// terminated abnormally during custom driver load or `request_device`.
    PreviousBootCrash {
        /// Driver path recorded inside the stale sentinel file, if readable.
        crashed_driver_path: Option<String>,
    },
    /// The configured custom driver `.so` path does not exist on disk.
    DriverFileMissing(PathBuf),
    /// Writing the sentinel file before loading failed; refused to risk an unguarded boot loop.
    SentinelWriteFailed(String),
    /// Custom driver loading returned a recoverable error before `wgpu::Instance` creation.
    LoadFailed(String),
}

/// Decision produced by [`VulkanBootGuard::begin_boot`] before initializing Vulkan (`SH2-299`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootGuardDecision {
    /// Sentinel file was written and synced; safe to attempt loading `driver_path`.
    AttemptCustomDriver {
        /// Validated path to the custom Vulkan ICD `.so` file.
        driver_path: PathBuf,
    },
    /// Bypass custom driver loading and initialize the stock system Vulkan driver.
    FallbackToStock(DriverFallbackReason),
}

/// Persistent sentinel-file state machine protecting against custom Vulkan driver boot loops.
#[derive(Debug, Clone)]
pub struct VulkanBootGuard {
    sentinel_path: PathBuf,
    armed_this_boot: bool,
}

impl VulkanBootGuard {
    /// Creates a boot guard backed by `<app_data_dir>/vulkan_driver_pending.flag`.
    #[must_use]
    pub fn new(app_data_dir: impl Into<PathBuf>) -> Self {
        Self {
            sentinel_path: app_data_dir.into().join(SENTINEL_FILENAME),
            armed_this_boot: false,
        }
    }

    /// Returns the full filesystem path to `vulkan_driver_pending.flag`.
    #[must_use]
    pub fn sentinel_path(&self) -> &Path {
        &self.sentinel_path
    }

    /// Returns `true` if `vulkan_driver_pending.flag` currently exists on disk.
    #[must_use]
    pub fn has_pending_sentinel(&self) -> bool {
        self.sentinel_path.exists()
    }

    /// Returns `true` if this boot instance wrote the sentinel and is awaiting
    /// [`Self::mark_device_ready`].
    #[must_use]
    pub const fn is_armed_this_boot(&self) -> bool {
        self.armed_this_boot
    }

    /// Evaluates startup state and, when safe, writes and flushes `vulkan_driver_pending.flag`
    /// before custom Vulkan driver loading begins.
    ///
    /// If `vulkan_driver_pending.flag` already exists on disk (left behind by a native crash on
    /// the previous launch), returns [`BootGuardDecision::FallbackToStock`] with
    /// [`DriverFallbackReason::PreviousBootCrash`] and keeps the sentinel on disk so subsequent
    /// launches stay safely on the stock driver until [`Self::reset`] is called.
    pub fn begin_boot(&mut self, requested_driver: Option<&Path>) -> BootGuardDecision {
        self.armed_this_boot = false;

        let Some(driver_path) = requested_driver else {
            return BootGuardDecision::FallbackToStock(DriverFallbackReason::StockConfigured);
        };

        if self.sentinel_path.exists() {
            let crashed_driver_path = fs::read_to_string(&self.sentinel_path)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            return BootGuardDecision::FallbackToStock(DriverFallbackReason::PreviousBootCrash {
                crashed_driver_path,
            });
        }

        if !driver_path.is_file() {
            return BootGuardDecision::FallbackToStock(DriverFallbackReason::DriverFileMissing(
                driver_path.to_path_buf(),
            ));
        }

        if let Err(err) = self.write_sentinel(driver_path) {
            return BootGuardDecision::FallbackToStock(DriverFallbackReason::SentinelWriteFailed(
                err.to_string(),
            ));
        }

        self.armed_this_boot = true;
        BootGuardDecision::AttemptCustomDriver {
            driver_path: driver_path.to_path_buf(),
        }
    }

    /// Clears `vulkan_driver_pending.flag` after `wgpu::Device` creation succeeds on a boot that
    /// armed the sentinel.
    ///
    /// No-op if the sentinel was left over from a previous crash (not armed during this boot),
    /// ensuring crash-loop protection persists until an explicit [`Self::reset`].
    pub fn mark_device_ready(&mut self) {
        if !self.armed_this_boot {
            return;
        }
        self.armed_this_boot = false;
        if let Err(err) = fs::remove_file(&self.sentinel_path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(
                    "[VulkanBootGuard] Failed to clear sentinel {:?}: {}",
                    self.sentinel_path,
                    err
                );
            }
        }
    }

    /// Explicitly removes `vulkan_driver_pending.flag` (e.g., when the user clears the crash-guard
    /// warning or selects a newly installed driver in Options).
    pub fn reset(&mut self) -> std::io::Result<()> {
        self.armed_this_boot = false;
        match fs::remove_file(&self.sentinel_path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        }
    }

    fn write_sentinel(&self, driver_path: &Path) -> std::io::Result<()> {
        if let Some(parent) = self.sentinel_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(&self.sentinel_path)?;
        writeln!(file, "{}", driver_path.display())?;
        file.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sh2_299_guard_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn normal_boot_writes_sentinel_and_clears_after_device_ready() {
        let root = temp_test_dir("normal_boot");
        let driver = root.join("vulkan.ad07xx.so");
        fs::write(&driver, b"\x7fELF").expect("write dummy driver");

        let mut guard = VulkanBootGuard::new(&root);
        assert!(!guard.has_pending_sentinel());

        let decision = guard.begin_boot(Some(&driver));
        assert_eq!(
            decision,
            BootGuardDecision::AttemptCustomDriver {
                driver_path: driver.clone()
            }
        );
        assert!(guard.is_armed_this_boot());
        assert!(guard.has_pending_sentinel());

        guard.mark_device_ready();
        assert!(!guard.is_armed_this_boot());
        assert!(!guard.has_pending_sentinel());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crash_loop_detection_falls_back_to_stock_until_manual_reset() {
        let root = temp_test_dir("crash_loop");
        let driver = root.join("vulkan.broken.so");
        fs::write(&driver, b"\x7fELF").expect("write dummy driver");

        // Boot 1: sentinel is written, then process crashes before `mark_device_ready`.
        {
            let mut boot1 = VulkanBootGuard::new(&root);
            assert_eq!(
                boot1.begin_boot(Some(&driver)),
                BootGuardDecision::AttemptCustomDriver {
                    driver_path: driver.clone()
                }
            );
            assert!(boot1.has_pending_sentinel());
        }

        // Boot 2: detects stale sentinel -> falls back to stock with PreviousBootCrash.
        let mut boot2 = VulkanBootGuard::new(&root);
        assert_eq!(
            boot2.begin_boot(Some(&driver)),
            BootGuardDecision::FallbackToStock(DriverFallbackReason::PreviousBootCrash {
                crashed_driver_path: Some(driver.display().to_string()),
            })
        );
        assert!(!boot2.is_armed_this_boot());

        // Succeeding on stock Vulkan must NOT clear the crash sentinel automatically.
        boot2.mark_device_ready();
        assert!(boot2.has_pending_sentinel());

        // Boot 3: remains protected on stock Vulkan until manual reset.
        let mut boot3 = VulkanBootGuard::new(&root);
        assert!(matches!(
            boot3.begin_boot(Some(&driver)),
            BootGuardDecision::FallbackToStock(DriverFallbackReason::PreviousBootCrash { .. })
        ));

        // Manual reset clears the sentinel so a newly chosen driver can be tried.
        boot3.reset().expect("manual reset");
        assert!(!boot3.has_pending_sentinel());
        assert_eq!(
            boot3.begin_boot(Some(&driver)),
            BootGuardDecision::AttemptCustomDriver {
                driver_path: driver.clone()
            }
        );
        boot3.mark_device_ready();
        assert!(!boot3.has_pending_sentinel());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stock_and_missing_driver_paths_fallback_without_writing_sentinel() {
        let root = temp_test_dir("stock_and_missing");
        let mut guard = VulkanBootGuard::new(&root);

        assert_eq!(
            guard.begin_boot(None),
            BootGuardDecision::FallbackToStock(DriverFallbackReason::StockConfigured)
        );
        assert!(!guard.has_pending_sentinel());

        let missing = root.join("does_not_exist.so");
        assert_eq!(
            guard.begin_boot(Some(&missing)),
            BootGuardDecision::FallbackToStock(DriverFallbackReason::DriverFileMissing(missing))
        );
        assert!(!guard.has_pending_sentinel());

        let _ = fs::remove_dir_all(&root);
    }
}
