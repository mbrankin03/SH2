//! Lazy allocation, immediate VRAM reclamation, and bind-group rebinding for disabled
//! `native-upgrade` render targets (`SH2-295`).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::post;

use super::{GtaoTargetResources, RenderContext};

impl RenderContext {
    // ── Bind-group accessors (RwLock<Arc<wgpu::BindGroup>>) ─────────────────────────────────────

    /// Returns a cloned `Arc` handle to the main geometry bind group.
    #[must_use]
    pub fn geometry_bind_group(&self) -> Arc<wgpu::BindGroup> {
        self.geometry_bind_group
            .read()
            .expect("geometry_bind_group lock poisoned")
            .clone()
    }

    /// Returns a cloned `Arc` handle to the water-reflection geometry bind group.
    #[must_use]
    pub fn water_geometry_bind_group(&self) -> Arc<wgpu::BindGroup> {
        self.water_geometry_bind_group
            .read()
            .expect("water_geometry_bind_group lock poisoned")
            .clone()
    }

    /// Returns a cloned `Arc` handle to the planar-mirror geometry bind group.
    #[must_use]
    pub fn mirror_geometry_bind_group(&self) -> Arc<wgpu::BindGroup> {
        self.mirror_geometry_bind_group
            .read()
            .expect("mirror_geometry_bind_group lock poisoned")
            .clone()
    }

    /// Returns a cloned `Arc` handle to the planar-mirror decal-clip geometry bind group.
    #[must_use]
    pub fn mirror_decal_geometry_bind_group(&self) -> Arc<wgpu::BindGroup> {
        self.mirror_decal_geometry_bind_group
            .read()
            .expect("mirror_decal_geometry_bind_group lock poisoned")
            .clone()
    }

    /// Returns a cloned `Arc` handle to the shifted companion-map geometry bind group (`FUN_0047d260`).
    #[must_use]
    pub fn shifted_map_geometry_bind_group(&self) -> Arc<wgpu::BindGroup> {
        self.shifted_map_geometry_bind_group
            .read()
            .expect("shifted_map_geometry_bind_group lock poisoned")
            .clone()
    }

    /// Returns a cloned `Arc` handle to the fog compute bind group.
    #[must_use]
    pub fn fog_bind_group(&self) -> Arc<wgpu::BindGroup> {
        self.fog_bind_group
            .read()
            .expect("fog_bind_group lock poisoned")
            .clone()
    }

    /// Returns a cloned `Arc` handle to per-character skeletal light bind group `slot`.
    #[must_use]
    pub(crate) fn skeletal_light_bind_group(&self, slot: usize) -> Option<Arc<wgpu::BindGroup>> {
        self.skeletal_light_bind_groups
            .read()
            .ok()
            .and_then(|g| g.get(slot).cloned())
    }

    // ── Allocation inspection helpers (tests & telemetry) ───────────────────────────────────────

    /// Returns `true` if Pre-Grain SMAA 1x intermediate render targets are currently allocated in VRAM.
    #[must_use]
    pub fn is_smaa_allocated(&self) -> bool {
        self.smaa_resources.read().is_ok_and(|g| g.is_some())
    }

    /// Returns `true` if the Contact GTAO intermediate HDR render target is currently allocated in VRAM.
    #[must_use]
    pub fn is_gtao_allocated(&self) -> bool {
        self.gtao_resources.read().is_ok_and(|g| g.is_some())
    }

    /// Returns `true` if the 16-bit linear scRGB HDR output target is currently allocated in VRAM.
    #[must_use]
    pub fn is_hdr_output_allocated(&self) -> bool {
        self.hdr_output_resources.read().is_ok_and(|g| g.is_some())
    }

    /// Returns `true` if the pre-water HDR refraction copy target is currently allocated in VRAM.
    #[must_use]
    pub fn is_water_refraction_allocated(&self) -> bool {
        self.water_refraction_target
            .read()
            .is_ok_and(|g| g.is_some())
    }

    /// Returns `true` if the 2048x2048 Native PCSS shadow depth target is currently allocated in VRAM.
    #[must_use]
    pub fn is_pcss_shadow_allocated(&self) -> bool {
        self.pcss_shadow_target.read().is_ok_and(|g| g.is_some())
    }

    /// Returns `true` if the 4096x4096 Clustered Forward+ shadow atlas depth target is currently allocated in VRAM.
    #[must_use]
    pub fn is_shadow_atlas_allocated(&self) -> bool {
        self.shadow_atlas_target.read().is_ok_and(|g| g.is_some())
    }

    // ── 1. SMAA 1x lazy resources ───────────────────────────────────────────────────────────────

    pub(crate) fn ensure_smaa_allocated(&self) {
        if self.is_smaa_allocated() {
            return;
        }
        if let Ok(mut guard) = self.smaa_resources.write() {
            if guard.is_none() {
                *guard = Some(post::smaa::SmaaResources::new(
                    &self.device,
                    &self.smaa_pipeline,
                    self.config.width,
                    self.config.height,
                    &self.fog_color_view,
                    &self.hdr_color_view,
                ));
            }
        }
    }

    pub(crate) fn release_smaa_resources(&self) {
        if let Ok(mut guard) = self.smaa_resources.write() {
            *guard = None;
        }
    }

    // ── 2. Contact GTAO lazy resources ──────────────────────────────────────────────────────────

    pub(crate) fn ensure_gtao_allocated(&self) {
        if self.is_gtao_allocated() {
            return;
        }
        if let Ok(mut guard) = self.gtao_resources.write() {
            if guard.is_none() {
                let (color_texture, color_view) =
                    Self::create_gtao_target(&self.device, self.config.width, self.config.height);
                let bind_group = self.gtao_pipeline.create_bind_group(
                    &self.device,
                    &self.camera_buffer,
                    &self.depth_sample_view,
                    &self.hdr_color_view,
                    &color_view,
                    &self.screen_shadow_view,
                );
                let bind_group_pre_shadow = self.gtao_pipeline.create_bind_group(
                    &self.device,
                    &self.camera_buffer,
                    &self.depth_sample_view,
                    &self.hdr_color_view,
                    &color_view,
                    &self.dummy_shadow_mask_view,
                );
                *guard = Some(GtaoTargetResources {
                    color_texture,
                    color_view,
                    bind_group,
                    bind_group_pre_shadow,
                });
            }
        }
    }

    pub(crate) fn release_gtao_resources(&self) {
        if let Ok(mut guard) = self.gtao_resources.write() {
            *guard = None;
        }
    }

    // ── 3. HDR scRGB output lazy resources ──────────────────────────────────────────────────────

    pub(crate) fn ensure_hdr_output_allocated(&self) {
        if self.is_hdr_output_allocated() {
            return;
        }
        if let Ok(mut guard) = self.hdr_output_resources.write() {
            if guard.is_none() {
                *guard = Some(post::HdrOutputResources::new(
                    &self.device,
                    &self.hdr_output_pipeline,
                    self.config.width,
                    self.config.height,
                    &self.post_buffer,
                    &self.fog_color_view,
                    &self.hdr_color_view,
                    &self.post_pipeline.ps2_noise_view,
                    &self.post_pipeline.ps2_noise_sampler,
                    &self.depth_sample_view,
                    &self.camera_buffer,
                ));
                // Force one fresh capture frame before HDR shaders read `hdr.prev_frame_texture`
                // so toggling HDR ON mid-session never samples uninitialized VRAM (`SH2-469`).
                self.prev_frame_valid.store(false, Ordering::Relaxed);
                if self.filter_retain_frozen.load(Ordering::Relaxed) {
                    self.prev_frame_retain_capture_pending
                        .store(true, Ordering::Relaxed);
                }
            }
        }
    }

    pub(crate) fn release_hdr_output_resources(&self) {
        if let Ok(mut guard) = self.hdr_output_resources.write() {
            *guard = None;
        }
    }

    /// Creates a swapchain present [`wgpu::BindGroup`] for `blitter` targeting either the active
    /// 16-bit scRGB HDR output view (allocating it lazily if needed) or [`Self::ldr_output_view`]
    /// when SDR is active (`SH2-97`, `SH2-295`).
    #[must_use]
    pub fn create_present_blit_bind_group(
        &self,
        blitter: &crate::SurfaceBlitter,
    ) -> wgpu::BindGroup {
        if self.is_hdr_output_enabled() {
            self.ensure_hdr_output_allocated();
            if let Ok(guard) = self.hdr_output_resources.read() {
                if let Some(ref hdr) = *guard {
                    return blitter.create_bind_group(&self.device, &hdr.output_view);
                }
            }
        }
        blitter.create_bind_group(&self.device, &self.ldr_output_view)
    }

    /// Invokes `f` with a shared reference to the currently allocated [`post::HdrOutputResources`],
    /// returning `None` if HDR output is disabled and unallocated (`SH2-295`).
    pub fn with_hdr_output_resources<R>(
        &self,
        f: impl FnOnce(&post::HdrOutputResources) -> R,
    ) -> Option<R> {
        let guard = self.hdr_output_resources.read().ok()?;
        guard.as_ref().map(f)
    }

    // ── 4. Water refraction lazy target ─────────────────────────────────────────────────────────

    pub(crate) fn rebuild_water_bind_groups_with_view(&self, refraction_view: &wgpu::TextureView) {
        self.water_pipeline.rebuild_bind_group(
            &self.device,
            refraction_view,
            &self.depth_sample_view,
            &self.water_utility_textures,
        );
        self.forest_water_pipeline.rebuild_bind_group(
            &self.device,
            &self.water_pipeline.reflection_view,
            refraction_view,
            &self.depth_sample_view,
            &self.water_utility_textures,
        );
        self.toluca_water_pipeline.rebuild_bind_group(
            &self.device,
            &self.water_pipeline.reflection_view,
            refraction_view,
            &self.depth_sample_view,
            &self.water_utility_textures,
        );
        self.indoor_water_pipeline.rebuild_bind_group(
            &self.device,
            refraction_view,
            &self.depth_sample_view,
            &self.water_utility_textures,
        );
    }

    pub(crate) fn ensure_water_refraction_allocated(&self) {
        if self.is_water_refraction_allocated() {
            return;
        }
        if let Ok(mut guard) = self.water_refraction_target.write() {
            if guard.is_none() {
                let target = Self::create_water_refraction_target(
                    &self.device,
                    self.config.width,
                    self.config.height,
                );
                self.rebuild_water_bind_groups_with_view(&target.view);
                *guard = Some(target);
            }
        }
    }

    pub(crate) fn release_water_refraction_if_unused(&self) {
        if self.lake_water_enabled.load(Ordering::Relaxed)
            || self.forest_water_enabled.load(Ordering::Relaxed)
            || self.toluca_water_enabled.load(Ordering::Relaxed)
            || self.indoor_water_enabled.load(Ordering::Relaxed)
        {
            return;
        }
        if let Ok(mut guard) = self.water_refraction_target.write() {
            if guard.take().is_some() {
                self.rebuild_water_bind_groups_with_view(&self.dummy_hdr_color_view);
            }
        }
    }

    /// Enables or disables the Toluca Lake water surface pass, lazily allocating or reclaiming
    /// the full-resolution water refraction target (`SH2-80`, `SH2-295`).
    pub fn set_lake_water_enabled(&self, enabled: bool) {
        self.lake_water_enabled.store(enabled, Ordering::Relaxed);
        if enabled {
            self.ensure_water_refraction_allocated();
        } else {
            self.release_water_refraction_if_unused();
        }
    }

    // ── 5 & 6. PCSS 2048x2048 & Shadow Atlas 4096x4096 lazy depth targets ───────────────────────

    pub(crate) fn rebuild_shadow_geometry_bind_groups_with_views(
        &self,
        pcss_view: &wgpu::TextureView,
        atlas_view: &wgpu::TextureView,
    ) {
        let make_bg = |label: &str,
                       cam_buf: &wgpu::Buffer,
                       spot_buf: &wgpu::Buffer,
                       screen_shadow_view: &wgpu::TextureView| {
            Arc::new(Self::create_geometry_bind_group_with_views(
                &self.device,
                &self.geometry_pipeline,
                label,
                cam_buf,
                spot_buf,
                &self.pcss_shadow_buffer,
                pcss_view,
                &self.specular_sphere_view,
                &self.specular_sphere_sampler,
                &self.fog_buffer,
                &self.cluster_uniform_buffer,
                &self.cluster_lights_buffer,
                &self.cluster_grid_buffer,
                &self.shadow_atlas_uniform_buffer,
                atlas_view,
                &self.cluster_light_indices_buffer,
                screen_shadow_view,
            ))
        };

        if let Ok(mut g) = self.geometry_bind_group.write() {
            *g = make_bg(
                "Geometry Bind Group",
                &self.camera_buffer,
                &self.spotlight_buffer,
                &self.screen_shadow_view,
            );
        }
        if let Ok(mut g) = self.water_geometry_bind_group.write() {
            *g = make_bg(
                "Water Reflection Geometry Bind Group",
                &self.water_camera_buffer,
                &self.spotlight_buffer,
                &self.dummy_shadow_mask_view,
            );
        }
        if let Ok(mut g) = self.mirror_geometry_bind_group.write() {
            *g = make_bg(
                "Planar Mirror Geometry Bind Group",
                &self.mirror_camera_buffer,
                &self.spotlight_buffer,
                &self.dummy_shadow_mask_view,
            );
        }
        if let Ok(mut g) = self.mirror_decal_geometry_bind_group.write() {
            *g = make_bg(
                "Planar Mirror Decal Clip Geometry Bind Group",
                &self.mirror_decal_camera_buffer,
                &self.spotlight_buffer,
                &self.screen_shadow_view,
            );
        }
        if let Ok(mut g) = self.shifted_map_geometry_bind_group.write() {
            *g = Arc::new(Self::create_geometry_bind_group_with_views(
                &self.device,
                &self.geometry_pipeline,
                "Shifted Companion Map Geometry Bind Group",
                &self.shifted_map_camera_buffer,
                &self.shifted_map_spotlight_buffer,
                &self.shifted_map_pcss_shadow_buffer,
                &self.shadow_depth_view,
                &self.specular_sphere_view,
                &self.specular_sphere_sampler,
                &self.fog_buffer,
                &self.cluster_uniform_buffer,
                &self.cluster_lights_buffer,
                &self.cluster_grid_buffer,
                &self.shadow_atlas_uniform_buffer,
                atlas_view,
                &self.cluster_light_indices_buffer,
                &self.screen_shadow_view,
            ));
        }
        if let Ok(mut extra) = self.shifted_map_extra_slots.write() {
            extra.clear();
        }
        if let Ok(mut active) = self.active_shifted_map_bgs.write() {
            active.clear();
        }
        if let Ok(mut skel) = self.skeletal_light_bind_groups.write() {
            skel.clear();
            for (slot, buf) in self.skeletal_light_buffers.iter().enumerate() {
                skel.push(make_bg(
                    &format!("Skeletal CharacterLightPool Slot {slot} Bind Group"),
                    &self.camera_buffer,
                    buf,
                    &self.screen_shadow_view,
                ));
            }
        }
    }

    fn rebuild_fog_bind_group_with_atlas_view(&self, atlas_view: &wgpu::TextureView) {
        let bg = Arc::new(Self::create_fog_bind_group(
            &self.device,
            &self.fog_pipeline,
            &self.fog_buffer,
            &self.camera_buffer,
            &self.spotlight_buffer,
            &self.depth_sample_view,
            &self.hdr_color_view,
            &self.fog_color_view,
            &self.shadow_depth_view,
            &self.fog_noise_view,
            &self.fog_noise_sampler,
            &self.cluster_uniform_buffer,
            &self.cluster_lights_buffer,
            &self.cluster_grid_buffer,
            &self.cluster_light_indices_buffer,
            &self.shadow_atlas_uniform_buffer,
            atlas_view,
        ));
        if let Ok(mut g) = self.fog_bind_group.write() {
            *g = bg;
        }
    }

    pub(crate) fn ensure_pcss_shadow_allocated(&self) {
        if self.is_pcss_shadow_allocated() {
            return;
        }
        if let Ok(mut pcss_guard) = self.pcss_shadow_target.write() {
            if pcss_guard.is_none() {
                let target = Self::create_pcss_shadow_target(&self.device);
                let atlas_guard = self.shadow_atlas_target.read().ok();
                let atlas_view = atlas_guard
                    .as_deref()
                    .and_then(|g| g.as_ref())
                    .map_or(&self.dummy_depth_view, |t| &t.view);
                self.rebuild_shadow_geometry_bind_groups_with_views(&target.view, atlas_view);
                *pcss_guard = Some(target);
            }
        }
    }

    pub(crate) fn release_pcss_shadow(&self) {
        if let Ok(mut pcss_guard) = self.pcss_shadow_target.write() {
            if pcss_guard.take().is_some() {
                let atlas_guard = self.shadow_atlas_target.read().ok();
                let atlas_view = atlas_guard
                    .as_deref()
                    .and_then(|g| g.as_ref())
                    .map_or(&self.dummy_depth_view, |t| &t.view);
                self.rebuild_shadow_geometry_bind_groups_with_views(
                    &self.dummy_depth_view,
                    atlas_view,
                );
            }
        }
    }

    /// Enables or disables the 2048x2048 Native PCSS shadow depth pass, lazily allocating or
    /// reclaiming the shadow depth texture (`SH2-81`, `SH2-295`).
    pub fn set_pcss_enabled(&self, enabled: bool) {
        self.pcss_enabled.store(enabled, Ordering::Relaxed);
        if enabled {
            self.ensure_pcss_shadow_allocated();
        } else {
            self.release_pcss_shadow();
        }
    }

    pub(crate) fn ensure_shadow_atlas_allocated(&self) {
        if self.is_shadow_atlas_allocated() {
            return;
        }
        // Acquire in consistent order (pcss read -> atlas write) to prevent lock-order inversion.
        let pcss_guard = self.pcss_shadow_target.read().ok();
        if let Ok(mut atlas_guard) = self.shadow_atlas_target.write() {
            if atlas_guard.is_none() {
                let target = Self::create_shadow_atlas_target(&self.device);
                let pcss_view = pcss_guard
                    .as_deref()
                    .and_then(|g| g.as_ref())
                    .map_or(&self.dummy_depth_view, |t| &t.view);
                self.rebuild_shadow_geometry_bind_groups_with_views(pcss_view, &target.view);
                self.rebuild_fog_bind_group_with_atlas_view(&target.view);
                *atlas_guard = Some(target);
            }
        }
    }

    pub(crate) fn release_shadow_atlas(&self) {
        let pcss_guard = self.pcss_shadow_target.read().ok();
        if let Ok(mut atlas_guard) = self.shadow_atlas_target.write() {
            if atlas_guard.take().is_some() {
                let pcss_view = pcss_guard
                    .as_deref()
                    .and_then(|g| g.as_ref())
                    .map_or(&self.dummy_depth_view, |t| &t.view);
                self.rebuild_shadow_geometry_bind_groups_with_views(
                    pcss_view,
                    &self.dummy_depth_view,
                );
                self.rebuild_fog_bind_group_with_atlas_view(&self.dummy_depth_view);
            }
        }
    }
}
