//! Custom Adreno Vulkan driver loading (`libadrenotools` — Apex / Turnip) & boot-loop guard (`SH2-299`).
//!
//! Coordinates three layers:
//! - [`package`]: Pure-Rust `.zip` package validator/extractor (`meta.json` + zip-slip protection).
//! - [`boot_guard`]: Persistent `vulkan_driver_pending.flag` sentinel state machine protecting
//!   against native `SIGSEGV`/`SIGABRT`/`panic = "abort"` boot loops.
//! - [`adrenotools`]: Android `libadrenotools` FFI + `ash` / `wgpu-hal` Vulkan instance injection.

pub mod adrenotools;
pub mod boot_guard;
pub mod package;
#[cfg(test)]
mod package_tests;
mod zip_reader;

use std::path::{Path, PathBuf};

use boot_guard::{BootGuardDecision, DriverFallbackReason, VulkanBootGuard};

/// Result of [`create_vulkan_instance`], carrying the initialized [`wgpu::Instance`] together
/// with its boot-loop guard handle (`SH2-299`).
///
/// Callers **must** invoke [`Self::mark_device_ready`] immediately after `adapter.request_device`
/// succeeds so `vulkan_driver_pending.flag` is cleared on a healthy boot.
pub struct VulkanInstanceInit {
    /// Active Vulkan [`wgpu::Instance`] (either custom Adreno ICD or stock system Vulkan).
    pub instance: wgpu::Instance,
    /// `true` if a custom Adreno Vulkan ICD was loaded via `libadrenotools`.
    pub using_custom_driver: bool,
    /// Structured reason when stock Vulkan was selected instead of a custom driver.
    pub fallback_reason: Option<DriverFallbackReason>,
    guard: VulkanBootGuard,
}

impl VulkanInstanceInit {
    /// Clears `vulkan_driver_pending.flag` once `wgpu::Device` creation has succeeded on a boot
    /// that armed the custom-driver sentinel.
    pub fn mark_device_ready(&mut self) {
        self.guard.mark_device_ready();
    }
}

/// Resolves the application data directory used for `vulkan_drivers/` and
/// `vulkan_driver_pending.flag`.
///
/// On Android, uses `sh2_app::save_paths::android_files_dir()` (populated from
/// `AndroidApp::internal_data_path()`). On desktop platforms, falls back to the current working
/// directory.
#[must_use]
pub fn resolve_app_data_dir() -> PathBuf {
    if let Some(android_dir) = sh2_app::save_paths::android_files_dir() {
        return android_dir.to_path_buf();
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Creates the application's Vulkan [`wgpu::Instance`], consulting [`VulkanBootGuard`] and
/// attempting `libadrenotools` custom driver injection when configured on Android (`SH2-299`).
///
/// Always falls back cleanly to the stock system Vulkan driver (`wgpu::Instance::new`) on desktop
/// platforms, when no custom driver is configured, when a previous boot crashed with the sentinel
/// still armed, or when custom driver loading returns a recoverable error.
pub fn create_vulkan_instance(
    app_data_dir: &Path,
    custom_driver_path: Option<&str>,
) -> VulkanInstanceInit {
    let requested = custom_driver_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);

    let mut guard = VulkanBootGuard::new(app_data_dir);
    let decision = guard.begin_boot(requested);

    match decision {
        BootGuardDecision::AttemptCustomDriver { driver_path } => {
            tracing::info!(
                "[VulkanDriver] Attempting custom Adreno Vulkan ICD load: {:?}",
                driver_path
            );
            match adrenotools::load_custom_vulkan_instance(
                &driver_path,
                app_data_dir,
                wgpu::InstanceFlags::default(),
            ) {
                Ok(instance) => {
                    tracing::info!(
                        "[VulkanDriver] Loaded custom Adreno Vulkan ICD via libadrenotools: {:?}",
                        driver_path
                    );
                    VulkanInstanceInit {
                        instance,
                        using_custom_driver: true,
                        fallback_reason: None,
                        guard,
                    }
                }
                Err(err) => {
                    let reason = match err {
                        adrenotools::AdrenoToolsError::UnsupportedPlatform => {
                            DriverFallbackReason::UnsupportedPlatform
                        }
                        other => DriverFallbackReason::LoadFailed(other.to_string()),
                    };
                    tracing::warn!(
                        "[VulkanDriver] Custom driver load fell back to stock Vulkan ({:?}); clearing armed sentinel.",
                        reason
                    );
                    // Clean recoverable error (process did not crash): clear the armed sentinel.
                    guard.mark_device_ready();
                    VulkanInstanceInit {
                        instance: create_stock_vulkan_instance(),
                        using_custom_driver: false,
                        fallback_reason: Some(reason),
                        guard,
                    }
                }
            }
        }
        BootGuardDecision::FallbackToStock(reason) => {
            match &reason {
                DriverFallbackReason::PreviousBootCrash {
                    crashed_driver_path,
                } => {
                    tracing::warn!(
                        "[VulkanBootGuard] Previous boot crashed while initializing custom Vulkan driver ({:?}); automatically falling back to stock system Vulkan.",
                        crashed_driver_path
                    );
                }
                DriverFallbackReason::DriverFileMissing(path) => {
                    tracing::warn!(
                        "[VulkanDriver] Configured custom Vulkan driver not found at {:?}; falling back to stock system Vulkan.",
                        path
                    );
                }
                DriverFallbackReason::SentinelWriteFailed(err) => {
                    tracing::warn!(
                        "[VulkanBootGuard] Could not write sentinel file ({}); falling back to stock system Vulkan.",
                        err
                    );
                }
                DriverFallbackReason::StockConfigured
                | DriverFallbackReason::UnsupportedPlatform
                | DriverFallbackReason::LoadFailed(_) => {}
            }
            VulkanInstanceInit {
                instance: create_stock_vulkan_instance(),
                using_custom_driver: false,
                fallback_reason: Some(reason),
                guard,
            }
        }
    }
}

fn create_stock_vulkan_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    })
}
