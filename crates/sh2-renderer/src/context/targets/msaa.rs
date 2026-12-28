//! Lazy 4x MSAA target lifecycle, runtime toggle, and resize reallocation for [`RenderContext`]
//! (`native-upgrade`, `SH2-433`).
//!
//! When `sample_count == 1` (default, strict Vanilla PS2 / SH2:EE / SMAA), zero MSAA textures are
//! allocated in VRAM.

use std::sync::atomic::Ordering;

use super::RenderContext;

impl RenderContext {
    /// Returns `true` if the active GPU adapter supports 4x MSAA + resolve on HDR color & depth.
    #[must_use]
    pub const fn is_msaa4x_supported(&self) -> bool {
        self.msaa4x_supported
    }

    /// Returns the active hardware MSAA sample count (`1` for Vanilla PS2 / Off, `4` for 4x MSAA).
    #[must_use]
    pub fn msaa_sample_count(&self) -> u32 {
        self.msaa_sample_count.load(Ordering::Relaxed)
    }

    /// Returns `true` if 4x MSAA color & depth targets are currently allocated in VRAM.
    #[must_use]
    pub fn is_msaa_allocated(&self) -> bool {
        self.msaa_resources.read().is_ok_and(|g| g.is_some())
    }

    /// Sets the runtime hardware MSAA sample count (`1` or `4`, `SH2-433`).
    ///
    /// Safely falls back to `1` if `sample_count != 4` or if the active GPU adapter does not
    /// support 4x MSAA on `Rgba16Float` + `Depth32Float`. Lazily allocates MSAA targets when
    /// enabled and immediately reclaims their VRAM when disabled.
    pub fn set_msaa_sample_count(&self, sample_count: u32) {
        let effective = if sample_count == 4 && self.msaa4x_supported {
            4
        } else {
            if sample_count > 1 && !self.msaa4x_supported {
                tracing::warn!(
                    requested = sample_count,
                    "4x MSAA not supported on active GPU adapter; falling back to 1x"
                );
            }
            1
        };
        self.msaa_sample_count.store(effective, Ordering::Relaxed);
        if effective == 4 {
            self.ensure_msaa_allocated();
        } else {
            self.release_msaa_resources();
        }
    }

    pub(crate) fn ensure_msaa_allocated(&self) {
        if !self.msaa4x_supported || self.is_msaa_allocated() {
            return;
        }
        let Some(ref resolve_pipeline) = self.msaa_resolve_pipeline else {
            return;
        };
        if let Ok(mut guard) = self.msaa_resources.write() {
            if guard.is_none() {
                *guard = Some(resolve_pipeline.create_targets(
                    &self.device,
                    self.config.width,
                    self.config.height,
                    Self::HDR_FORMAT,
                    Self::DEPTH_FORMAT,
                    &self.hdr_color_view,
                ));
            }
        }
    }

    pub(crate) fn release_msaa_resources(&self) {
        if let Ok(mut guard) = self.msaa_resources.write() {
            *guard = None;
        }
    }

    pub(super) fn resize_msaa_if_allocated(&self, width: u32, height: u32) {
        let Some(ref resolve_pipeline) = self.msaa_resolve_pipeline else {
            return;
        };
        if let Ok(mut guard) = self.msaa_resources.write() {
            if guard.is_some() {
                *guard = Some(resolve_pipeline.create_targets(
                    &self.device,
                    width,
                    height,
                    Self::HDR_FORMAT,
                    Self::DEPTH_FORMAT,
                    &self.hdr_color_view,
                ));
            }
        }
    }
}
