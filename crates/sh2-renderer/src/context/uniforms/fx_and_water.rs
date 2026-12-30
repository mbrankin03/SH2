use sh2_assets::formats::mdls::ModelFile;

use crate::{effects, post, GpuSkeletalMesh};

use super::super::RenderContext;

impl RenderContext {
    /// Clears the per-frame `post_updated_this_frame` marker at the start of each frame (`SH2-225`).
    pub fn begin_frame_post_tracking(&self) {
        self.post_updated_this_frame
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// Returns `true` if [`Self::update_post`] has already been called during the current frame.
    #[must_use]
    pub fn was_post_updated_this_frame(&self) -> bool {
        self.post_updated_this_frame
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Enables or disables the pre-fog subtle grime Contact GTAO pass (`native-upgrade`, `SH2-102`).
    pub fn set_contact_gtao_enabled(&self, enabled: bool) {
        self.contact_gtao_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
        if enabled {
            self.ensure_gtao_allocated();
        } else {
            self.release_gtao_resources();
        }
    }

    /// Returns whether subtle grime Contact GTAO (`SH2-102`) is currently enabled.
    #[must_use]
    pub fn is_contact_gtao_enabled(&self) -> bool {
        self.contact_gtao_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Uploads custom [`post::ContactGtaoUniforms`] tuning parameters to the GPU (`SH2-102`).
    pub fn update_contact_gtao(&self, uniforms: &post::ContactGtaoUniforms) {
        self.gtao_pipeline.update_uniforms(&self.queue, uniforms);
    }

    /// Sets the runtime Pre-Grain SMAA 1x quality tier (`native-upgrade`, `SH2-86`).
    pub fn set_smaa_quality(&self, quality: post::SmaaQuality) {
        let prev = self
            .smaa_quality
            .swap(quality as u8, std::sync::atomic::Ordering::Relaxed);
        if quality != post::SmaaQuality::Off {
            self.ensure_smaa_allocated();
            if prev != quality as u8 {
                self.smaa_pipeline
                    .update_uniforms(&self.queue, &quality.uniforms());
            }
        } else {
            self.release_smaa_resources();
        }
    }

    /// Returns the active Pre-Grain SMAA 1x quality tier (`SH2-86`).
    #[must_use]
    pub fn smaa_quality(&self) -> post::SmaaQuality {
        post::SmaaQuality::from_u8(self.smaa_quality.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Enables or disables the 16-bit linear scRGB HDR output pass (`native-upgrade`, `SH2-97`).
    pub fn set_hdr_output_enabled(&self, enabled: bool) {
        self.hdr_output_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
        if enabled {
            self.ensure_hdr_output_allocated();
        } else {
            self.release_hdr_output_resources();
        }
    }

    /// Returns whether 16-bit linear scRGB HDR output (`SH2-97`) is enabled.
    #[must_use]
    pub fn is_hdr_output_enabled(&self) -> bool {
        self.hdr_output_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Uploads calibrated HDR peak and UI paper-white luminance parameters to the GPU (`SH2-97`).
    pub fn update_hdr_output(&self, uniforms: &post::HdrOutputUniforms) {
        self.hdr_output_pipeline
            .update_uniforms(&self.queue, uniforms);
    }

    /// Returns `true` iff `prev_frame_texture` currently holds a valid captured frame (`SH2-225`).
    #[must_use]
    pub fn is_prev_frame_valid(&self) -> bool {
        self.prev_frame_valid
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Update post-processing uniforms buffer and, when PS2 LCG film grain is active,
    /// step and upload the bit-exact `128x128` `R8Unorm` PS2 noise texture (`0x00177c50`)
    /// on the authentic 30 Hz PS2 cadence (framerate-independent at 120/240/unlimited Hz).
    pub fn update_post(&self, uniforms: &post::PostUniforms) {
        self.post_updated_this_frame
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let retain_frozen = (uniforms.flags & post::POST_FLAG_FILTER_RETAIN) != 0;
        let was_retain_frozen = self
            .filter_retain_frozen
            .swap(retain_frozen, std::sync::atomic::Ordering::Relaxed);
        let motion_blur_active = uniforms.motion_blur_strength > 0.001;
        self.prev_frame_motion_blur_active
            .store(motion_blur_active, std::sync::atomic::Ordering::Relaxed);
        let prev_valid = self
            .prev_frame_valid
            .load(std::sync::atomic::Ordering::Relaxed);
        if retain_frozen && (!was_retain_frozen || !prev_valid) {
            self.prev_frame_retain_capture_pending
                .store(true, std::sync::atomic::Ordering::Relaxed);
        } else if !retain_frozen {
            self.prev_frame_retain_capture_pending
                .store(false, std::sync::atomic::Ordering::Relaxed);
        }

        // When `prev_frame_texture` does not yet hold a fresh frame (e.g. first frame after idle
        // copy skip or swapchain resize), suppress reading `prev_frame_in` in `shader.wgsl` for
        // this capture frame so `ldr_output_texture` renders the live scene before
        // `compute_pass.rs` copies it into `prev_frame_texture` (`SH2-225`).
        let mut effective_uniforms = *uniforms;
        if !prev_valid {
            effective_uniforms.flags &= !post::POST_FLAG_FILTER_RETAIN;
            effective_uniforms.motion_blur_strength = 0.0;
        }
        let gpu_uniforms = post::PostUniformsGpu::from_uniforms(&effective_uniforms);
        self.queue
            .write_buffer(&self.post_buffer, 0, bytemuck::bytes_of(&gpu_uniforms));
        if !retain_frozen
            && (uniforms.flags & post::POST_FLAG_PS2_LCG_NOISE) != 0
            && uniforms.grain_intensity > 0.001
        {
            self.post_pipeline
                .step_ps2_noise_at_time(&self.queue, uniforms.time);
        }
    }

    /// Uploads `SH2-100` additive and alpha-blended 3D FX batches keyed by [`effects::FxTextureSlot`],
    /// enabling multiple distinct `.tbn2` effect sheets (fire, smoke, water, splash, spark, glass)
    /// to render in the same frame.
    pub fn update_billboard_fx_batches(
        &self,
        additive_batches: &[(effects::FxTextureSlot, &[effects::GpuFxQuad])],
        alpha_batches: &[(effects::FxTextureSlot, &[effects::GpuFxQuad])],
    ) {
        self.update_billboard_fx_batches_with_unfogged(additive_batches, alpha_batches, &[]);
    }

    /// Uploads additive, fogged alpha, and post-fog unfogged (`D3DRS_FOGENABLE = 0`) alpha 3D FX
    /// batches in a single buffer write (e.g. `ru73` Vanilla stairwell black pit cover quad
    /// `sh2pc.exe` `0x004413ad..0x0044159d`).
    pub fn update_billboard_fx_batches_with_unfogged(
        &self,
        additive_batches: &[(effects::FxTextureSlot, &[effects::GpuFxQuad])],
        alpha_batches: &[(effects::FxTextureSlot, &[effects::GpuFxQuad])],
        post_fog_alpha_batches: &[(effects::FxTextureSlot, &[effects::GpuFxQuad])],
    ) {
        let Ok(mut guard) = self.billboard_fx_batches.lock() else {
            return;
        };
        let effects::FxDrawBatches {
            ref mut additive,
            ref mut alpha,
            ref mut post_fog_alpha,
            ref mut staged_scratch,
        } = *guard;

        effects::FxDrawBatches::pack_ranges_into(additive_batches, additive, staged_scratch);
        if !staged_scratch.is_empty() {
            self.queue.write_buffer(
                &self.billboard_fx_additive_buffer,
                0,
                bytemuck::cast_slice(staged_scratch),
            );
        }

        effects::FxDrawBatches::pack_ranges_into(alpha_batches, alpha, staged_scratch);
        effects::FxDrawBatches::append_ranges_into(
            post_fog_alpha_batches,
            post_fog_alpha,
            staged_scratch,
        );
        if !staged_scratch.is_empty() {
            self.queue.write_buffer(
                &self.billboard_fx_alpha_buffer,
                0,
                bytemuck::cast_slice(staged_scratch),
            );
        }
    }

    /// Removes only `slot` from the active alpha-blended [`effects::BillboardFxPipeline`] draw
    /// list without clobbering other active `.tbn2` slots (e.g. smoke/water/fire).
    pub fn clear_billboard_fx_alpha_slot(&self, slot: effects::FxTextureSlot) {
        if let Ok(mut guard) = self.billboard_fx_batches.lock() {
            guard.alpha.retain(|r| r.slot != slot);
        }
    }

    /// Uploads per-frame rain uniforms (Vanilla PS2 vs SH2:EE teardrop mode, James position &
    /// flashlight direction) and rain streak/splash instances for [`effects::RainParticlePipeline`]
    /// (`SH2-119`).
    pub fn update_rain_particles(
        &self,
        uniforms: &effects::RainUniforms,
        segments: &[effects::GpuRainSegment],
    ) {
        self.queue
            .write_buffer(&self.rain_uniform_buffer, 0, bytemuck::bytes_of(uniforms));
        let count = segments.len().min(effects::MAX_GPU_RAIN_SEGMENTS);
        if count > 0 {
            self.queue.write_buffer(
                &self.rain_instance_buffer,
                0,
                bytemuck::cast_slice(&segments[..count]),
            );
        }
        self.rain_segment_count
            .store(count as u32, std::sync::atomic::Ordering::Relaxed);
    }

    /// Uploads a decoded retail `.tbn2` RGBA texture into `slot` for [`effects::BillboardFxPipeline`].
    pub fn upload_billboard_fx_texture(
        &mut self,
        slot: effects::FxTextureSlot,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("Billboard FX Retail Texture ({slot:?})")),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba[..(w * h * 4) as usize],
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let make_bg = |label: &str, cam_buf: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.billboard_fx_pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: cam_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: self.fog_buffer.as_entire_binding(),
                    },
                ],
            })
        };
        self.billboard_fx_bind_groups[slot as usize] = make_bg(
            &format!("Billboard FX Bind Group ({slot:?})"),
            &self.camera_buffer,
        );
        self.mirror_billboard_fx_bind_groups[slot as usize] = make_bg(
            &format!("Mirror Billboard FX Bind Group ({slot:?})"),
            &self.mirror_camera_buffer,
        );
    }

    /// Enables and uploads 48×48 `WaterGridSim` Toluca Lake water uniforms, heightfield, and oar
    /// ripples (`Effect2/hh_class_water_00.c` `Object_Motion_00` `0x0025ba70` / `Object_Draw`
    /// `0x0025bd00`, `SH2-80`, `SH2-483`), populating `view_proj`, `inv_proj`, and `cam_pos` from
    /// `last_camera_uniforms` and syncing [`Self::water_plane_height_mm`].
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
        self.water_pipeline.update(&self.queue, &uniforms, ripples);
        self.water_pipeline.update_grid(&self.queue, heights_mm);
        self.water_plane_height_mm.store(
            uniforms.params[0].to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.lake_water_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.ensure_water_refraction_allocated();
        self.water_reflection_pass_enabled
            .store(enable_reflections, std::sync::atomic::Ordering::Relaxed);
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
        self.water_plane_height_mm.store(
            uniforms.origin_spacing[1].to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.forest_water_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.ensure_water_refraction_allocated();
        self.water_reflection_pass_enabled
            .store(enable_reflections, std::sync::atomic::Ordering::Relaxed);
    }

    /// Disables the Stage 4 Forest Pond water pass when outside `R_FOREST_CEMETERY` or culled.
    pub fn disable_forest_water(&self) {
        self.forest_water_enabled
            .store(false, std::sync::atomic::Ordering::Relaxed);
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
        self.water_plane_height_mm.store(
            uniforms.origin_spacing[1].to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.toluca_water_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.ensure_water_refraction_allocated();
        self.water_reflection_pass_enabled
            .store(enable_reflections, std::sync::atomic::Ordering::Relaxed);
    }

    /// Disables the Stage 38 Toluca Lake water pass when outside `R_TOWN_LAKE` or culled.
    pub fn disable_toluca_water(&self) {
        self.toluca_water_enabled
            .store(false, std::sync::atomic::Ordering::Relaxed);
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
        self.indoor_water_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.ensure_water_refraction_allocated();
    }

    /// Disables the Flooded Hotel Basement / indoor water pass.
    pub fn disable_indoor_water(&self) {
        self.indoor_water_enabled
            .store(false, std::sync::atomic::Ordering::Relaxed);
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
        self.boatmask_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Disables the Toluca Lake rowboat interior water occlusion mask pass.
    pub fn disable_boatmask(&self) {
        self.boatmask_enabled
            .store(false, std::sync::atomic::Ordering::Relaxed);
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

    /// Compiles a ModelFile into a GpuSkeletalMesh.
    pub fn compile_skeletal_mesh(&self, model: &ModelFile) -> GpuSkeletalMesh {
        GpuSkeletalMesh::from_model(
            &self.device,
            &self.skeletal_pipeline.bone_bind_group_layout,
            &self.skeletal_pipeline.material_bind_group_layout,
            model,
        )
    }

    /// Compiles a [`ModelFile`] into a [`GpuSkeletalMesh`] tagged with its `.mdl` asset name so
    /// per-model/per-material SH2:EE `SpecularFix` (`Patches/Specular.cpp`) and James-only
    /// `sh2gfw_Get_JmsGunLight` (`0x0028e240`) apply accurately.
    pub fn compile_skeletal_mesh_named(
        &self,
        model: &ModelFile,
        model_name: &str,
    ) -> GpuSkeletalMesh {
        GpuSkeletalMesh::from_model_named(
            &self.device,
            &self.skeletal_pipeline.bone_bind_group_layout,
            &self.skeletal_pipeline.material_bind_group_layout,
            model,
            model_name,
        )
    }
}
