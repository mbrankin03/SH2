//! Lazy allocation, immediate VRAM reclamation, and bind-group rebinding for the 2048x2048
//! Native PCSS and 4096x4096 Clustered Forward+ shadow atlas depth targets (`SH2-295`, `SH2-469`).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::RenderContext;

impl RenderContext {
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
        // Global lock order: `pcss_shadow_target` -> `shadow_atlas_target` ->
        // `skeletal_light_buffer` -> `skeletal_light_bind_group` (`SH2-513`).
        if let (Ok(buf), Ok(mut skel)) = (
            self.skeletal_light_buffer.read(),
            self.skeletal_light_bind_group.write(),
        ) {
            *skel = make_bg(
                "Skeletal CharacterLightPool Dynamic Bind Group (SH2-513)",
                &self.camera_buffer,
                &buf,
                &self.screen_shadow_view,
            );
        }
    }

    /// Grows [`Self::skeletal_light_buffer`] geometrically when `needed` exceeds current capacity
    /// and rebuilds the single Group-0 [`Self::skeletal_light_bind_group`] (`SH2-513`).
    ///
    /// Returns the active slot capacity after ensuring growth (clamped to `max_buffer_size`).
    pub(crate) fn ensure_skeletal_light_capacity(&self, needed: usize) -> usize {
        let cur = self.skeletal_light_capacity.load(Ordering::Acquire);
        if needed <= cur {
            return cur;
        }
        // Clamp to `u32::MAX` because `RenderPass::set_bind_group` takes `u32` dynamic offsets.
        let max_bytes = self
            .device
            .limits()
            .max_buffer_size
            .min(u64::from(u32::MAX));
        let max_slots = (max_bytes / u64::from(self.skeletal_light_stride.max(1))) as usize;
        let target = needed
            .next_power_of_two()
            .max(Self::INITIAL_SKELETAL_LIGHT_SLOTS)
            .min(max_slots);
        if target <= cur {
            return cur;
        }
        // Global lock order: `pcss_shadow_target` -> `shadow_atlas_target` ->
        // `skeletal_light_buffer` -> `skeletal_light_bind_group`.
        let pcss_guard = self.pcss_shadow_target.read().ok();
        let atlas_guard = self.shadow_atlas_target.read().ok();
        let (Ok(mut buf_guard), Ok(mut bg_guard)) = (
            self.skeletal_light_buffer.write(),
            self.skeletal_light_bind_group.write(),
        ) else {
            return cur;
        };
        let recheck = self.skeletal_light_capacity.load(Ordering::Acquire);
        if target <= recheck {
            return recheck;
        }
        let new_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Skeletal CharacterLightPool Dynamic Buffer (SH2-513)"),
            size: (target as u64) * u64::from(self.skeletal_light_stride),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pcss_view = pcss_guard
            .as_deref()
            .and_then(|g| g.as_ref())
            .map_or(&self.dummy_depth_view, |t| &t.view);
        let atlas_view = atlas_guard
            .as_deref()
            .and_then(|g| g.as_ref())
            .map_or(&self.dummy_depth_view, |t| &t.view);
        let new_bg = Arc::new(Self::create_geometry_bind_group_with_views(
            &self.device,
            &self.geometry_pipeline,
            "Skeletal CharacterLightPool Dynamic Bind Group (SH2-513)",
            &self.camera_buffer,
            &new_buf,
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
            &self.screen_shadow_view,
        ));
        *buf_guard = new_buf;
        *bg_guard = new_bg;
        self.skeletal_light_capacity
            .store(target, Ordering::Release);
        target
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
        if let Ok(mut gtao_guard) = self.gtao_resources.write() {
            if let Some(ref mut gtao) = *gtao_guard {
                gtao.fog_bind_group = Arc::new(Self::create_fog_bind_group(
                    &self.device,
                    &self.fog_pipeline,
                    &self.fog_buffer,
                    &self.camera_buffer,
                    &self.spotlight_buffer,
                    &self.depth_sample_view,
                    &gtao.color_view,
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
            }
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
        self.invalidate_door_portal_geo_bg();
    }
}
