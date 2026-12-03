//! Runtime uniform updates, render-state setters, fog noise upload, and skeletal mesh compilation.

use sh2_assets::formats::mdls::ModelFile;

use crate::{effects, fog, light, pipeline, post, shadow, GpuSkeletalMesh};

use super::RenderContext;

/// Builds a right-handed Reverse-Z `[0, 1]` perspective projection matrix for `wgpu` `Depth32Float`.
///
/// Maps `z_view = -z_near` to `z_ndc = 1.0` and `z_view = -z_far` to `z_ndc = 0.0` so floating-point
/// mantissa precision stays concentrated across mid/far room distances (`SH2-234`, preventing
/// sub-millimeter z-fighting in coplanar `ca25` tunnel batches at FPS `near = 8.0 mm`, `far = 11000.0 mm`).
#[inline]
pub fn perspective_rh_reverse_z(
    fov_y_radians: f32,
    aspect_ratio: f32,
    z_near: f32,
    z_far: f32,
) -> glam::Mat4 {
    let (sin_fov, cos_fov) = (0.5 * fov_y_radians).sin_cos();
    debug_assert!(z_near > 0.0 && z_far > z_near && sin_fov > 0.0 && aspect_ratio > 0.0);
    let h = cos_fov / sin_fov;
    let w = h / aspect_ratio;
    let inv_range = 1.0 / (z_far - z_near);
    glam::Mat4::from_cols(
        glam::Vec4::new(w, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, h, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, z_near * inv_range, -1.0),
        glam::Vec4::new(0.0, 0.0, z_near * z_far * inv_range, 0.0),
    )
}

impl RenderContext {
    pub fn update_camera(&self, view_proj: glam::Mat4, inv_proj: glam::Mat4, cam_pos: glam::Vec3) {
        self.update_camera_with_mode(view_proj, inv_proj, cam_pos, 0.0);
    }

    /// Sets the dynamic PS2 room clear color (`SLUS_202.28` `kari_sh2setGS_clearcolor` `0x00175930`).
    pub fn set_room_clear_color(&self, is_night: bool, room_clear_rgba: Option<[u8; 4]>) {
        let rgba = post::resolve_ps2_room_clear_rgba(is_night, room_clear_rgba);
        self.clear_color_rgba.store(
            u32::from_le_bytes(rgba),
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    /// Returns the active `wgpu::Color` for the main scene render pass (`kari_sh2setGS_clearcolor`).
    #[must_use]
    pub fn room_clear_color(&self) -> wgpu::Color {
        let rgba = self
            .clear_color_rgba
            .load(std::sync::atomic::Ordering::Relaxed)
            .to_le_bytes();
        post::ps2_clear_rgba_to_wgpu(rgba)
    }

    /// Enables or disables the 4-pass PS2 ping-pong soft stencil shadow blur (`0x001767e0`).
    pub fn set_soft_shadow_blur_enabled(&self, enabled: bool) {
        self.soft_shadow_blur_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    /// Sets the PS2 GS stencil shadow composite blend mode (`0x00175f90`: `0x8000000052` vs `0x8000000046`).
    pub fn set_shadow_composite_mode(&self, mode: shadow::ShadowCompositeMode) {
        let val = match mode {
            shadow::ShadowCompositeMode::Subtractive => 0u8,
            shadow::ShadowCompositeMode::Multiplicative => 1u8,
        };
        self.shadow_composite_mode
            .store(val, std::sync::atomic::Ordering::Relaxed);
    }

    /// Returns the active PS2 GS stencil shadow composite blend mode (`0x00175f90`).
    #[must_use]
    pub fn shadow_composite_mode(&self) -> shadow::ShadowCompositeMode {
        let val = self
            .shadow_composite_mode
            .load(std::sync::atomic::Ordering::Relaxed);
        shadow::ShadowCompositeMode::from_filter_param(val as i32)
    }

    /// Updates the room shadow blur composite opacity (`Get_ShadowColor` `0x00176040`).
    pub fn set_shadow_blur_opacity(&self, opacity: f32) {
        self.shadow_blur_pipeline
            .update_uniforms(&self.queue, opacity);
    }

    /// Sets the PS2 character vs. shadow draw order (`Check_DrawOrder` `0x001a08a0`).
    pub fn set_shadow_draw_order(&self, order: shadow::ShadowDrawOrder) {
        self.shadow_draw_order
            .store(order as u8, std::sync::atomic::Ordering::Relaxed);
    }

    /// Installs or clears the active stenciled planar mirror specification (`SH2-101`).
    ///
    /// Dirty-checked so identical per-frame calls skip redundant quad vertex uploads (`SH2-182`).
    pub fn set_planar_mirror(&self, spec: Option<crate::mirror::PlanarMirrorSpec>) {
        if let Ok(mut guard) = self.planar_mirror.lock() {
            if *guard == spec {
                return;
            }
            if let Some(ref s) = spec {
                self.mirror_pipeline.update_quad(&self.queue, s);
            }
            *guard = spec;
        }
    }

    /// Installs or clears the active `.map` `geo_id` visibility filter (`EvDispControlModelExec`
    /// `SLUS_202.28` `0x001ad5e0` / `sh2pc.exe` `0x004a2f60`, `SetDispOnOffMask` `0x005b4760`).
    pub fn set_map_visibility_filter(
        &self,
        filter: Option<sh2_core::events::stageparts::MapPartVisibilityFilter>,
    ) {
        if let Ok(mut guard) = self.map_visibility_filter.lock() {
            *guard = filter;
        }
    }

    /// Converts `(group_id, variant_state)` display-control overrides (such as
    /// [`sh2_core::events::stages_act1::Act1LifecycleSnapshot::door_overrides`] from `EvRoomInit`
    /// `sh2pc.exe` `0x005a1350`) into a [`sh2_core::events::stageparts::MapPartVisibilityFilter`]
    /// via `EvDispControlModelEntry` (`0x004a2f10`) and `EvDispControlModelExec` (`0x004a2f60`).
    ///
    /// When `overrides` is empty, clears the context visibility filter (`None`) so all batches render.
    pub fn set_map_geo_overrides(&self, stage_id: u16, overrides: &[(u8, i8)]) {
        if overrides.is_empty() {
            self.set_map_visibility_filter(None);
            return;
        }
        let mut list = sh2_core::events::stageparts::DisplayControlList::new();
        for &(group_id, variant_state) in overrides {
            list.entry(stage_id, u16::from(group_id), i32::from(variant_state));
        }
        self.set_map_visibility_filter(Some(list.exec()));
    }

    /// Returns a snapshot of the active `.map` `geo_id` visibility filter, if any.
    #[must_use]
    pub fn map_visibility_filter(
        &self,
    ) -> Option<sh2_core::events::stageparts::MapPartVisibilityFilter> {
        self.map_visibility_filter
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    /// Uploads a decoded `glas03.tbn2` RGBA8 texture to the planar mirror glass overlay pipeline.
    pub fn upload_mirror_glass_texture(&mut self, width: u32, height: u32, rgba: &[u8]) {
        self.mirror_pipeline
            .upload_glass_texture(&self.device, &self.queue, width, height, rgba);
    }

    /// Enables or disables drawing the `glas03.tbn2` dirty glass overlay over the mirror quad.
    pub fn set_mirror_glass_overlay_enabled(&self, enabled: bool) {
        self.mirror_glass_overlay_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    /// Returns the active PS2 character vs. shadow draw order (`Check_DrawOrder` `0x001a08a0`).
    #[must_use]
    pub fn shadow_draw_order(&self) -> shadow::ShadowDrawOrder {
        if self
            .shadow_draw_order
            .load(std::sync::atomic::Ordering::Relaxed)
            == shadow::ShadowDrawOrder::ShadowBeforeCharacter as u8
        {
            shadow::ShadowDrawOrder::ShadowBeforeCharacter
        } else {
            shadow::ShadowDrawOrder::CharacterBeforeShadow
        }
    }

    /// Steps the stateful PS2 [`effects::LensFlareSmoother`] (`kari_shLensFlareDraw` `0x00184ef0`,
    /// `shLensFlareLightCenterIsVisible` `0x00187090`, `shLensFlareDrawCommon` `0x00184bf0`),
    /// applies `(rate + 3.0) / 4.0` size and `512.0 / 448.0` Y-aspect scaling to `quads`, and
    /// uploads the smoothed quads to the GPU lens-flare buffer.
    pub fn update_lens_flares_smoothed(
        &self,
        quads: &mut [effects::GpuLensFlareQuad],
        center_visible: bool,
        target_rate: f32,
        camera_is_smooth: bool,
    ) -> f32 {
        let rate = self
            .lens_flare_smoother
            .lock()
            .map(|mut s| s.step(center_visible, target_rate, camera_is_smooth))
            .unwrap_or(0.0);
        effects::apply_ps2_lens_flare_smoothing(quads, rate);
        self.update_lens_flares(quads);
        rate
    }

    /// Advances the internal [`effects::LensFlareSmoother`] by `dt_secs` and returns the smoothed
    /// rate without mutating quad geometry (used by the 1:1 4-layer PS2 lens flare evaluator).
    pub fn step_lens_flare_smoother_dt(
        &self,
        center_visible: bool,
        target_rate: f32,
        camera_is_smooth: bool,
        dt_secs: f32,
    ) -> f32 {
        self.lens_flare_smoother
            .lock()
            .map(|mut s| s.step_dt(center_visible, target_rate, camera_is_smooth, dt_secs))
            .unwrap_or(0.0)
    }

    /// Framerate-independent variant of [`Self::update_lens_flares_smoothed`] for 60/120/240/unlimited Hz
    /// rendering (`LensFlareSmoother::step_dt`).
    pub fn update_lens_flares_smoothed_dt(
        &self,
        quads: &mut [effects::GpuLensFlareQuad],
        center_visible: bool,
        target_rate: f32,
        camera_is_smooth: bool,
        dt_secs: f32,
    ) -> f32 {
        let rate = self
            .lens_flare_smoother
            .lock()
            .map(|mut s| s.step_dt(center_visible, target_rate, camera_is_smooth, dt_secs))
            .unwrap_or(0.0);
        effects::apply_ps2_lens_flare_smoothing(quads, rate);
        self.update_lens_flares(quads);
        rate
    }

    /// Builds a right-handed `Depth32Float` Reverse-Z perspective `(proj, inv_proj)` pair honoring a
    /// custom `near_clip` in SH2 world units (e.g. `8.0` in First-Person vs `25.0` in Third-Person/Rail)
    /// (`SH2-93`, `SH2-234`), mapping `z_view = -near -> z_ndc = 1.0` and `z_view = -far -> z_ndc = 0.0`.
    #[inline]
    pub fn perspective_projection(
        &self,
        fov_y_radians: f32,
        near_clip: f32,
        far_clip: f32,
    ) -> (glam::Mat4, glam::Mat4) {
        let aspect = (self.config.width.max(1) as f32) / (self.config.height.max(1) as f32);
        let z_near = near_clip.max(1.0);
        let z_far = far_clip.max(z_near + 100.0);
        let proj = perspective_rh_reverse_z(fov_y_radians, aspect, z_near, z_far);
        (proj, proj.inverse())
    }

    pub fn update_camera_with_mode(
        &self,
        view_proj: glam::Mat4,
        inv_proj: glam::Mat4,
        cam_pos: glam::Vec3,
        shade_mode: f32,
    ) {
        let inv_vp = if view_proj.determinant().abs() > 1e-12 {
            view_proj.inverse()
        } else {
            glam::Mat4::IDENTITY
        };
        let uniforms = pipeline::CameraUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            inv_proj: inv_proj.to_cols_array_2d(),
            cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, shade_mode],
            inv_view_proj: inv_vp.to_cols_array_2d(),
            clip_plane: [0.0; 4],
        };
        if let Ok(mut guard) = self.last_camera_uniforms.lock() {
            *guard = uniforms;
        }
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniforms));
    }

    pub fn update_fog(&self, uniforms: &fog::FogUniforms) {
        let mut effective = *uniforms;
        if let Ok(guard) = self.last_shadow_view_proj.lock() {
            effective.shadow_view_proj = *guard;
        }
        let god_rays_active = effective.layer_transparencies[2] > 0.5
            && effective.layer_transparencies[3] > 0.5
            && effective.density > 0.0;
        self.volumetric_god_rays_enabled
            .store(god_rays_active, std::sync::atomic::Ordering::Relaxed);
        let screen_fog_active = effective.screen_fog_uv[3] > 0.001
            && (effective.density * effective.fog_color[3]) > 1e-4;
        self.screen_fog_active
            .store(screen_fog_active, std::sync::atomic::Ordering::Relaxed);
        self.queue
            .write_buffer(&self.fog_buffer, 0, bytemuck::bytes_of(&effective));
    }

    pub fn update_spotlight(&self, uniforms: &light::SpotlightUniforms) {
        if let Ok(mut guard) = self.last_spotlight_uniforms.lock() {
            *guard = *uniforms;
        }
        self.queue
            .write_buffer(&self.spotlight_buffer, 0, bytemuck::bytes_of(uniforms));
        let shadow_vp = fog::compute_spotlight_view_proj(uniforms).to_cols_array_2d();
        let shadow_u = fog::SpotlightShadowUniforms {
            light_view_proj: shadow_vp,
        };
        self.queue.write_buffer(
            &self.spotlight_shadow_buffer,
            0,
            bytemuck::bytes_of(&shadow_u),
        );
        if let Ok(mut guard) = self.last_shadow_view_proj.lock() {
            *guard = shadow_vp;
        }
        let pcss_vp = shadow::compute_pcss_spotlight_view_proj(uniforms).to_cols_array_2d();
        if let Ok(mut guard) = self.last_pcss_view_proj.lock() {
            *guard = pcss_vp;
        }
        let pcss_params = self
            .last_pcss_params
            .lock()
            .map(|g| *g)
            .unwrap_or(shadow::PcssShadowUniforms::default().params);
        let pcss_u = shadow::PcssShadowUniforms {
            light_view_proj: pcss_vp,
            params: pcss_params,
        };
        self.queue
            .write_buffer(&self.pcss_shadow_buffer, 0, bytemuck::bytes_of(&pcss_u));
        let vp_offset = std::mem::offset_of!(fog::FogUniforms, shadow_view_proj) as u64;
        self.queue
            .write_buffer(&self.fog_buffer, vp_offset, bytemuck::bytes_of(&shadow_vp));
    }

    /// Uploads localized 3D proximity fog sprite instances (`fogMakePacket` @ `0x0016bb70`)
    /// for rendering in the next scene pass (`SH2-32`).
    pub fn update_fog_particles(&self, particles: &[fog::GpuFogParticle]) {
        let count = particles.len().min(fog::MAX_GPU_FOG_PARTICLES);
        if count > 0 {
            self.queue.write_buffer(
                &self.fog_particle_buffer,
                0,
                bytemuck::cast_slice(&particles[..count]),
            );
        }
        self.fog_particle_count
            .store(count as u32, std::sync::atomic::Ordering::Relaxed);
    }

    /// Replaces the tileable fog noise texture with decoded RGBA8 data (e.g. retail `data/pic/effect/fog.tex`).
    pub fn upload_fog_noise_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Retail Fog Noise Texture (fog.tex)"),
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
        self.fog_noise_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.fog_noise_texture = tex;

        self.fog_particle_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Fog Particle Bind Group"),
            layout: &self.fog_particle_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.fog_noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: self.fog_buffer.as_entire_binding(),
                },
            ],
        });

        self.screen_fog_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Screen Fog Bind Group"),
            layout: &self.screen_fog_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.fog_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.fog_noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                },
            ],
        });

        let (fog_bind_group, post_bind_group_fog, post_bind_group_direct) =
            Self::create_compute_bind_groups(
                &self.device,
                &self.fog_pipeline,
                &self.post_pipeline,
                &self.fog_buffer,
                &self.camera_buffer,
                &self.spotlight_buffer,
                &self.post_buffer,
                &self.depth_view,
                &self.hdr_color_view,
                &self.fog_color_view,
                &self.shadow_depth_view,
                &self.fog_noise_view,
                &self.fog_noise_sampler,
                &self.ldr_output_view,
                &self.prev_frame_view,
            );
        self.fog_bind_group = fog_bind_group;
        self.post_bind_group_fog = post_bind_group_fog;
        self.post_bind_group_direct = post_bind_group_direct;
    }

    /// Installs or clears the active gameplay [`light::CharacterLightPool`] (`Chacter_Draw/light_n.c`
    /// `0x001260b0..0x00127360`, `Model3UpdateLightEnv` `0x00128e00`) evaluated per skeletal mesh in
    /// `skeletal_pass.rs`.
    pub fn update_gameplay_character_light_pool(
        &self,
        pool: Option<(light::CharacterLightPool, bool, bool)>,
    ) {
        if let Ok(mut guard) = self.gameplay_char_light_pool.lock() {
            *guard = pool;
        }
    }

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
        let pack = |batches: &[(effects::FxTextureSlot, &[effects::GpuFxQuad])],
                    buf: &wgpu::Buffer|
         -> Vec<effects::FxDrawRange> {
            let mut staged = Vec::new();
            let mut ranges = Vec::with_capacity(batches.len());
            for &(slot, quads) in batches {
                let remaining = effects::MAX_GPU_FX_QUADS.saturating_sub(staged.len());
                let count = quads.len().min(remaining);
                if count == 0 {
                    continue;
                }
                let start = staged.len() as u32;
                staged.extend_from_slice(&quads[..count]);
                ranges.push(effects::FxDrawRange {
                    slot,
                    start,
                    count: count as u32,
                });
            }
            if !staged.is_empty() {
                self.queue
                    .write_buffer(buf, 0, bytemuck::cast_slice(&staged));
            }
            ranges
        };

        let add_ranges = pack(additive_batches, &self.billboard_fx_additive_buffer);
        let alpha_ranges = pack(alpha_batches, &self.billboard_fx_alpha_buffer);
        if let Ok(mut guard) = self.billboard_fx_batches.lock() {
            guard.additive = add_ranges;
            guard.alpha = alpha_ranges;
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
        self.billboard_fx_bind_groups[slot as usize] =
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("Billboard FX Bind Group ({slot:?})")),
                layout: &self.billboard_fx_pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.camera_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                    },
                ],
            });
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
        self.water_reflection_pass_enabled
            .store(enable_reflections, std::sync::atomic::Ordering::Relaxed);
    }

    /// Disables the Stage 4 Forest Pond water pass when outside `R_FOREST_CEMETERY` or culled.
    pub fn disable_forest_water(&self) {
        self.forest_water_enabled
            .store(false, std::sync::atomic::Ordering::Relaxed);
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
    }

    /// Disables the Flooded Hotel Basement / indoor water pass.
    pub fn disable_indoor_water(&self) {
        self.indoor_water_enabled
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// Uploads a decoded retail `water02.tbn2` (or `water01.tbn2`) RGBA8 texture to the indoor water pipeline.
    pub fn upload_indoor_water_base_texture(&mut self, width: u32, height: u32, rgba: &[u8]) {
        self.indoor_water_pipeline.upload_base_texture(
            &self.device,
            &self.queue,
            width,
            height,
            rgba,
            &self.water_refraction_view,
            &self.depth_view,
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

    /// Compiles a ModelFile into a GpuSkeletalMesh.
    pub fn compile_skeletal_mesh(&self, model: &ModelFile) -> GpuSkeletalMesh {
        GpuSkeletalMesh::from_model(
            &self.device,
            &self.skeletal_pipeline.bone_bind_group_layout,
            &self.skeletal_pipeline.material_bind_group_layout,
            model,
        )
    }
}

#[cfg(test)]
mod reverse_z_tests {
    use super::perspective_rh_reverse_z;

    #[test]
    fn reverse_z_projection_maps_near_to_one_far_to_zero_and_recovers_view_z() {
        let near = 8.0_f32;
        let far = 11_000.0_f32;
        let proj = perspective_rh_reverse_z(75.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let inv_proj = proj.inverse();

        let clip_near = proj * glam::Vec4::new(0.0, 0.0, -near, 1.0);
        let ndc_near = clip_near.z / clip_near.w;
        assert!(
            (ndc_near - 1.0).abs() < 1e-6,
            "near plane must map to 1.0 in Reverse-Z, got {ndc_near}"
        );

        let clip_far = proj * glam::Vec4::new(0.0, 0.0, -far, 1.0);
        let ndc_far = clip_far.z / clip_far.w;
        assert!(
            ndc_far.abs() < 1e-6,
            "far plane must map to 0.0 in Reverse-Z, got {ndc_far}"
        );

        for &d in &[8.0_f32, 25.0, 500.0, 2_800.0, 5_500.0, 11_000.0] {
            let clip = proj * glam::Vec4::new(0.0, 0.0, -d, 1.0);
            let ndc_z = clip.z / clip.w;
            let rec_h = inv_proj * glam::Vec4::new(0.0, 0.0, ndc_z, 1.0);
            let rec_z = (rec_h.z / rec_h.w).abs();
            assert!(
                (rec_z - d).abs() < 0.05,
                "inv_proj must reconstruct view depth {d} mm from Reverse-Z ndc={ndc_z}, got {rec_z}"
            );
        }
    }

    #[test]
    fn reverse_z_projection_preserves_high_ulp_density_at_ca25_distances() {
        let near = 8.0_f32;
        let far = 11_000.0_f32;
        let rev = perspective_rh_reverse_z(75.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let std_z = glam::Mat4::perspective_rh(75.0_f32.to_radians(), 16.0 / 9.0, near, far);

        let project_ndc_z = |m: glam::Mat4, d: f32| -> f32 {
            let c = m * glam::Vec4::new(0.0, 0.0, -d, 1.0);
            c.z / c.w
        };

        for d in [2_800.0_f32, 5_500.0_f32] {
            let rz0 = project_ndc_z(rev, d);
            let rz1 = project_ndc_z(rev, d + 1.0);
            let rev_ulps_per_mm = (rz0.to_bits() as i64 - rz1.to_bits() as i64).abs();

            let sz0 = project_ndc_z(std_z, d);
            let sz1 = project_ndc_z(std_z, d + 1.0);
            let std_ulps_per_mm = (sz0.to_bits() as i64 - sz1.to_bits() as i64).abs();

            assert!(
                rev_ulps_per_mm > 4_000,
                "Reverse-Z at d={d} mm must have >4000 ULPs/mm, got {rev_ulps_per_mm} (vs std-Z {std_ulps_per_mm})"
            );
            assert!(
                rev_ulps_per_mm > std_ulps_per_mm * 200,
                "Reverse-Z must beat std-Z by >200x at d={d} mm (rev={rev_ulps_per_mm}, std={std_ulps_per_mm})"
            );
        }
    }
}
