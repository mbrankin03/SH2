//! Post-processing (`GTAO`, `SMAA`, `HDR`, `update_post`) and FX (`billboard`, `rain`) uniform
//! uploads for [`RenderContext`].

use crate::{effects, post};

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
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba[..(w * h * 4) as usize],
            wgpu::TexelCopyBufferLayout {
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
}
