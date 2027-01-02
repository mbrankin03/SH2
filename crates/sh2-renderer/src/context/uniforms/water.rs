//! Toluca Lake, Forest Pond, indoor water, and boatmask uniform uploads for [`RenderContext`].

use std::sync::atomic::Ordering;

use super::super::RenderContext;

impl RenderContext {
    fn store_water_plane_height_if_finite(&self, height_mm: f32) {
        if height_mm.is_finite() {
            self.water_plane_height_mm
                .store(height_mm.to_bits(), Ordering::Relaxed);
        } else {
            tracing::warn!(
                height_mm,
                "Ignoring non-finite water_plane_height_mm update; retaining previous plane height"
            );
        }
    }

    /// Enables and uploads 48×48 `WaterGridSim` Toluca Lake water uniforms, heightfield, and oar
    /// ripples (`Effect2/hh_class_water_00.c` `Object_Motion_00` `0x0025ba70` / `Object_Draw`
    /// `0x0025bd00`, `SH2-80`, `SH2-483`), populating `view_proj`, `inv_proj`, and `cam_pos` from
    /// `last_camera_uniforms`.
    pub fn update_lake_water(
        &self,
        mut uniforms: crate::water::WaterUniforms,
        heights_mm: &[f32],
        ripples: &crate::water::WaterRippleBuffer,
        enable_reflections: bool,
    ) {
        if let Ok(cam) = self.last_camera_uniforms.lock() {
            uniforms.view_proj = cam.view_proj;
            uniforms.inv_proj = cam.inv_proj;
            uniforms.cam_pos = cam.cam_pos;
        }
        uniforms.params[2] = if enable_reflections { 1.0 } else { 0.0 };
        // Dual atomic store: `water_pipeline.update` tracks `params[0]` for direct pipeline
        // callers, while `self.water_plane_height_mm` keeps the shared reflection pass height in
        // sync if another exterior water flag is concurrently enabled.
        self.water_pipeline.update(&self.queue, &uniforms, ripples);
        self.water_pipeline.update_grid(&self.queue, heights_mm);
        self.store_water_plane_height_if_finite(uniforms.params[0]);
        self.lake_water_enabled.store(true, Ordering::Relaxed);
        if uniforms.enhance_params[0] > 0.0 {
            self.ensure_water_refraction_allocated();
        }
        self.water_reflection_pass_enabled
            .store(enable_reflections, Ordering::Relaxed);
    }

    /// Enables and uploads Stage 4 Forest Pond water uniforms and heightfield (`HH_Class_Water_90`
    /// `0x00297230`, `SH2-199`), populating `view_proj` and `cam_pos` from `last_camera_uniforms`.
    pub fn update_forest_water(
        &self,
        mut uniforms: crate::water::ForestWaterUniforms,
        heights_mm: &[f32],
        enable_reflections: bool,
    ) {
        if let Ok(cam) = self.last_camera_uniforms.lock() {
            uniforms.view_proj = cam.view_proj;
            uniforms.inv_proj = cam.inv_proj;
            uniforms.cam_pos = cam.cam_pos;
        }
        uniforms.params[2] = if enable_reflections { 1.0 } else { 0.0 };
        self.forest_water_pipeline
            .update_uniforms(&self.queue, &uniforms);
        self.forest_water_pipeline
            .update_heights(&self.queue, heights_mm);
        self.store_water_plane_height_if_finite(uniforms.origin_spacing[1]);
        self.forest_water_enabled.store(true, Ordering::Relaxed);
        if uniforms.enhance_params[0] > 0.0 {
            self.ensure_water_refraction_allocated();
        }
        self.water_reflection_pass_enabled
            .store(enable_reflections, Ordering::Relaxed);
    }

    /// Disables the Stage 4 Forest Pond water pass when outside `R_FOREST_CEMETERY` or culled.
    pub fn disable_forest_water(&self) {
        self.forest_water_enabled.store(false, Ordering::Relaxed);
        self.release_water_refraction_if_unused();
    }

    /// Enables and uploads Stage 38 Toluca Lake water uniforms and 35×35 heightfield
    /// (`HH_Class_Water_80` `0x00296b90` / `sh2pc.exe` `FUN_004d56a0`, `SH2-394`), populating
    /// `view_proj`, `inv_proj`, and `cam_pos` from `last_camera_uniforms` and packing `(35, 35)`
    /// into `cam_pos.w` and `light_dir.w`.
    pub fn update_toluca_water(
        &self,
        mut uniforms: crate::water::ForestWaterUniforms,
        heights_mm: &[f32],
        enable_reflections: bool,
    ) {
        if let Ok(cam) = self.last_camera_uniforms.lock() {
            uniforms.view_proj = cam.view_proj;
            uniforms.inv_proj = cam.inv_proj;
            uniforms.cam_pos[0] = cam.cam_pos[0];
            uniforms.cam_pos[1] = cam.cam_pos[1];
            uniforms.cam_pos[2] = cam.cam_pos[2];
        }
        uniforms.cam_pos[3] = sh2_core::effects::LAKE_WATER_GRID_NX as f32;
        uniforms.light_dir[3] = sh2_core::effects::LAKE_WATER_GRID_NZ as f32;
        uniforms.params[2] = if enable_reflections { 1.0 } else { 0.0 };
        self.toluca_water_pipeline
            .update_uniforms(&self.queue, &uniforms);
        self.toluca_water_pipeline
            .update_heights(&self.queue, heights_mm);
        self.store_water_plane_height_if_finite(uniforms.origin_spacing[1]);
        self.toluca_water_enabled.store(true, Ordering::Relaxed);
        if uniforms.enhance_params[0] > 0.0 {
            self.ensure_water_refraction_allocated();
        }
        self.water_reflection_pass_enabled
            .store(enable_reflections, Ordering::Relaxed);
    }

    /// Disables the Stage 38 Toluca Lake water pass when outside `R_TOWN_LAKE` or culled.
    pub fn disable_toluca_water(&self) {
        self.toluca_water_enabled.store(false, Ordering::Relaxed);
        self.release_water_refraction_if_unused();
    }

    /// Enables and uploads Flooded Hotel Basement / indoor water uniforms (`HH_Class_Water_10..15`,
    /// `SH2-104`), populating `view_proj`, `inv_proj`, and camera position from `last_camera_uniforms`.
    pub fn update_indoor_water(&self, mut uniforms: crate::water::IndoorWaterUniforms) {
        if let Ok(cam) = self.last_camera_uniforms.lock() {
            uniforms.view_proj = cam.view_proj;
            uniforms.inv_proj = cam.inv_proj;
            uniforms.cam_pos_and_flash[0] = cam.cam_pos[0];
            uniforms.cam_pos_and_flash[1] = cam.cam_pos[1];
            uniforms.cam_pos_and_flash[2] = cam.cam_pos[2];
        }
        self.indoor_water_pipeline
            .update_uniforms(&self.queue, &uniforms);
        self.indoor_water_enabled.store(true, Ordering::Relaxed);
        if uniforms.enhance_params[0] > 0.0 {
            self.ensure_water_refraction_allocated();
        }
    }

    /// Disables the Flooded Hotel Basement / indoor water pass.
    pub fn disable_indoor_water(&self) {
        self.indoor_water_enabled.store(false, Ordering::Relaxed);
        self.release_water_refraction_if_unused();
    }

    /// Uploads a decoded retail `water02.tbn2` (or `water01.tbn2`) RGBA8 texture to the indoor water pipeline.
    pub fn upload_indoor_water_base_texture(&mut self, width: u32, height: u32, rgba: &[u8]) {
        let refract_guard = self.water_refraction_target.read().ok();
        let refract_view = refract_guard
            .as_deref()
            .and_then(|g| g.as_ref())
            .map_or(&self.dummy_hdr_color_view, |t| &t.view);
        self.indoor_water_pipeline.upload_base_texture(
            &self.device,
            &self.queue,
            width,
            height,
            rgba,
            refract_view,
            &self.depth_sample_view,
            &self.water_utility_textures,
        );
    }

    /// Rebuilds the indoor water GPU mesh for `spec` (`HH_Class_Water_10..15`).
    pub fn set_indoor_water_room_mesh(
        &mut self,
        spec: &sh2_core::effects::IndoorWaterRoomSpec,
        z_uv_stretch: f32,
    ) {
        self.indoor_water_pipeline
            .set_room_mesh(&self.device, spec, z_uv_stretch);
    }

    /// Enables and updates the Toluca Lake rowboat interior water occlusion mask
    /// (`Effect2/hh_class_boatmask.c` `Object_Draw` `0x002981c0`, `SH2-283`).
    pub fn update_boatmask(&self, model: glam::Mat4) {
        self.boatmask_pipeline
            .update_model_matrix(&self.queue, model);
        self.boatmask_enabled.store(true, Ordering::Relaxed);
    }

    /// Disables the Toluca Lake rowboat interior water occlusion mask pass.
    pub fn disable_boatmask(&self) {
        self.boatmask_enabled.store(false, Ordering::Relaxed);
    }

    /// Uploads decoded retail `data/pic/effect/boatmask.tbn2` (`0x14`) RGBA8 pixels to [`Self::boatmask_pipeline`].
    pub fn upload_boatmask_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        self.boatmask_pipeline.upload_mask_texture(
            &self.device,
            &self.queue,
            &self.camera_buffer,
            rgba,
            width,
            height,
        );
    }
}
