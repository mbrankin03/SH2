//! Lazy 4x/8x MSAA target lifecycle, runtime toggle, and resize reallocation for [`RenderContext`]
//! (`native-upgrade`, `SH2-433`).
//!
//! When `sample_count == 1` (default, strict Vanilla PS2 / SH2:EE / SMAA), zero MSAA textures are
//! allocated in VRAM and the per-frame `set_msaa_sample_count(1)` hot path is lock-free.

use std::sync::atomic::Ordering;

use super::RenderContext;

impl RenderContext {
    /// Returns `true` if the active GPU adapter supports 4x MSAA + resolve on HDR color & depth.
    #[must_use]
    pub const fn is_msaa4x_supported(&self) -> bool {
        self.msaa4x_supported
    }

    /// Returns `true` if the active device & adapter support 8x MSAA + resolve on HDR color & depth.
    #[must_use]
    pub const fn is_msaa8x_supported(&self) -> bool {
        self.msaa8x_supported
    }

    /// Returns the active hardware MSAA sample count (`1`, `4`, or `8`).
    #[must_use]
    pub fn msaa_sample_count(&self) -> u32 {
        self.msaa_sample_count.load(Ordering::Relaxed)
    }

    /// Returns `true` if 4x or 8x MSAA color & depth targets are currently allocated in VRAM.
    #[must_use]
    pub fn is_msaa_allocated(&self) -> bool {
        self.msaa_resources.read().is_ok_and(|g| g.is_some())
    }

    /// Resolves a requested sample count against adapter capabilities (`8 -> 4 -> 1` safe fallback).
    #[must_use]
    pub(crate) fn resolve_effective_msaa_sample_count(&self, requested: u32) -> u32 {
        match requested {
            8 if self.msaa8x_supported => 8,
            8 if self.msaa4x_supported => {
                tracing::warn!(
                    "8x MSAA not supported on active GPU adapter/device; falling back to 4x MSAA"
                );
                4
            }
            4 if self.msaa4x_supported => 4,
            s if s > 1 => {
                if s == 4 || s == 8 {
                    tracing::warn!(
                        requested = s,
                        "Hardware MSAA not supported on active GPU adapter; falling back to 1x"
                    );
                }
                1
            }
            _ => 1,
        }
    }

    /// Sets the runtime hardware MSAA sample count (`1`, `4`, or `8`, `SH2-433`).
    ///
    /// Safely falls back (`8 -> 4 -> 1`) when unsupported on the active adapter/device. Short-
    /// circuits without acquiring `RwLock::write()` when the effective sample count is unchanged
    /// (`1x` hot path is completely lock-free). Lazily allocates MSAA targets when enabled,
    /// reallocates on `4 <-> 8` transitions, and immediately reclaims VRAM when disabled.
    pub fn set_msaa_sample_count(&self, sample_count: u32) {
        let effective = self.resolve_effective_msaa_sample_count(sample_count);
        let prev = self.msaa_sample_count.swap(effective, Ordering::Relaxed);
        if prev == effective {
            if effective > 1 {
                self.ensure_msaa_allocated(effective);
            }
            return;
        }
        if effective > 1 {
            self.ensure_msaa_allocated(effective);
        } else {
            self.release_msaa_resources();
        }
    }

    pub(crate) fn ensure_msaa_allocated(&self, sample_count: u32) {
        if sample_count <= 1 {
            return;
        }
        if let Ok(guard) = self.msaa_resources.read() {
            if guard
                .as_ref()
                .is_some_and(|r| r.sample_count == sample_count)
            {
                return;
            }
        }
        let Some(ref resolve_pipeline) = self.msaa_resolve_pipeline else {
            return;
        };
        if let Ok(mut guard) = self.msaa_resources.write() {
            if guard
                .as_ref()
                .is_none_or(|r| r.sample_count != sample_count)
            {
                *guard = Some(resolve_pipeline.create_targets(
                    &self.device,
                    self.config.width,
                    self.config.height,
                    Self::HDR_FORMAT,
                    self.depth_format,
                    &self.hdr_color_view,
                    &self.fog_buffer,
                    &self.camera_buffer,
                    &self.spotlight_buffer,
                    sample_count,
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
            if let Some(ref existing) = *guard {
                let samples = existing.sample_count;
                *guard = Some(resolve_pipeline.create_targets(
                    &self.device,
                    width,
                    height,
                    Self::HDR_FORMAT,
                    self.depth_format,
                    &self.hdr_color_view,
                    &self.fog_buffer,
                    &self.camera_buffer,
                    &self.spotlight_buffer,
                    samples,
                ));
            }
        }
    }
}
