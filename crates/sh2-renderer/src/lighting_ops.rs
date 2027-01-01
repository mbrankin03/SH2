//! Shadow configuration, `.kg1`/`.kg2` shadow volume upload, lens flare quad upload, and
//! Hyper Spray mist upload helpers for [`RenderContext`] (`SH2-81`).

use crate::{effects, shadow, RenderContext};

/// Returns `true` when `pcss_params` (`PcssShadowUniforms::params`) indicates strict Vanilla PS2
/// (`Ps2Authentic`, `params[3] > 0.99`) or a zero-initialized buffer (`params[3] <= 0.01`), where
/// character transparent hair uses single-pass `ATST = GREATER, AREF = 0` (`SLUS_202.28` `InitEnv1`
/// `0x002a9780` / `sh2pc.exe` `FUN_00503800` `0x00503800`) instead of the Enhanced two-pass `0.5`
/// core/fringe split (`SH2-348`).
#[inline]
#[must_use]
pub(crate) fn is_vanilla_ps2_pcss_params(params: [f32; 4]) -> bool {
    params[3] > 0.99 || params[3] <= 0.01
}

impl RenderContext {
    /// Configures Native PCSS vs Classic PS2 / SH2:EE Stencil shadow mode, shadow opacity,
    /// and SH2:EE `SpecularFix` scaling (`SH2-81`).
    ///
    /// Note (`SH2-348`): `specular_scale` (`params[3]`) also discriminates strict Vanilla PS2
    /// (`Ps2Authentic` = `1.0`, single-pass `alpha > 0` hair) from Enhanced/4K
    /// (`EnhancedEdition` / `NativeEnhanced` = `0.5`, two-pass `0.5` hair core/fringe split).
    pub fn update_shadow_config(
        &self,
        shadow_mode: sh2_core::config::ShadowQualityMode,
        opacity: f32,
        specular_scale: f32,
    ) {
        let pcss_on = matches!(shadow_mode, sh2_core::config::ShadowQualityMode::NativePcss);
        self.set_pcss_enabled(pcss_on);
        let bilateral_on = matches!(
            shadow_mode,
            sh2_core::config::ShadowQualityMode::EnhancedEditionSoft
        );
        self.depth_aware_shadow_blur
            .store(bilateral_on, std::sync::atomic::Ordering::Relaxed);
        if !bilateral_on {
            self.shadow_blur_pipeline.invalidate_bilateral_temp();
        }
        let params = [
            if pcss_on { 1.0 } else { 0.0 },
            opacity.clamp(0.0, 1.0),
            0.024,
            specular_scale.clamp(0.1, 2.0),
        ];
        if let Ok(mut guard) = self.last_pcss_params.lock() {
            *guard = params;
        }
        let params_offset = std::mem::offset_of!(shadow::PcssShadowUniforms, params) as u64;
        self.queue.write_buffer(
            &self.pcss_shadow_buffer,
            params_offset,
            bytemuck::bytes_of(&params),
        );
        self.write_shadow_darken_uniforms(opacity);
    }

    /// Writes `ShadowDarkenUniforms` keeping `update_shadow_config` and `update_shadow_volumes`
    /// in lockstep (`SH2-442`).
    pub(crate) fn write_shadow_darken_uniforms(&self, opacity: f32) {
        let apply_to_skeletal =
            if self.shadow_draw_order() == shadow::ShadowDrawOrder::ShadowBeforeCharacter {
                0.0
            } else {
                1.0
            };
        let darken_u = shadow::ShadowDarkenUniforms {
            color_opacity: [0.0, 0.0, 0.0, opacity.clamp(0.0, 1.0)],
            flags: [apply_to_skeletal, 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.shadow_darken_buffer, 0, bytemuck::bytes_of(&darken_u));
    }

    /// Returns `true` when the active lighting profile is strict Vanilla PS2 (`Ps2Authentic`,
    /// `params[3] > 0.99`) or zero-initialized (`params[3] <= 0.01`), where character transparent
    /// hair uses single-pass `ATST = GREATER, AREF = 0` (`SLUS_202.28` `InitEnv1` `0x002a9780` /
    /// `sh2pc.exe` `FUN_00503800` `0x00503800`) instead of the Enhanced two-pass `0.5` core/fringe
    /// split (`SH2-348`).
    pub(crate) fn is_vanilla_ps2_lighting(&self) -> bool {
        self.last_pcss_params
            .lock()
            .map(|p| is_vanilla_ps2_pcss_params(*p))
            .unwrap_or(true)
    }

    /// Uploads extruded `.kg1`/`.kg2` stencil shadow volume vertices and/or flattened floor
    /// drop-shadow vertices (`0x445540` / `0x5a7c90`) for the next frame (`SH2-81`).
    pub fn update_shadow_volumes(
        &self,
        stencil_verts: &[shadow::ShadowVolumeVertex],
        drop_verts: &[shadow::ShadowVolumeVertex],
        opacity: f32,
    ) {
        let sv_count = stencil_verts.len().min(shadow::MAX_SHADOW_VOLUME_VERTICES);
        if sv_count > 0 {
            self.queue.write_buffer(
                &self.shadow_volume_buffer,
                0,
                bytemuck::cast_slice(&stencil_verts[..sv_count]),
            );
        }
        self.shadow_volume_vertex_count
            .store(sv_count as u32, std::sync::atomic::Ordering::Relaxed);

        let dv_count = drop_verts.len().min(shadow::MAX_SHADOW_VOLUME_VERTICES);
        if dv_count > 0 {
            self.queue.write_buffer(
                &self.drop_shadow_buffer,
                0,
                bytemuck::cast_slice(&drop_verts[..dv_count]),
            );
        }
        self.drop_shadow_vertex_count
            .store(dv_count as u32, std::sync::atomic::Ordering::Relaxed);

        self.write_shadow_darken_uniforms(opacity);
    }

    /// Uploads evaluated 7-sprite lens flare quads (`Lens/lens_flare.c`) for the next frame (`SH2-81`).
    pub fn update_lens_flares(&self, quads: &[effects::GpuLensFlareQuad]) {
        let count = quads.len().min(effects::MAX_GPU_LENS_FLARE_QUADS);
        if count > 0 {
            self.queue.write_buffer(
                &self.lens_flare_buffer,
                0,
                bytemuck::cast_slice(&quads[..count]),
            );
        }
        self.lens_flare_quad_count
            .store(count as u32, std::sync::atomic::Ordering::Relaxed);
    }

    /// Uploads Hyper Spray / Lying Figure mist billboard instances (`enEfctDrawSpray`) for the next frame (`SH2-81`).
    pub fn update_spray_particles(&self, particles: &[effects::GpuSprayParticle]) {
        let count = particles.len().min(effects::MAX_GPU_SPRAY_PARTICLES);
        if count > 0 {
            self.queue.write_buffer(
                &self.spray_mist_buffer,
                0,
                bytemuck::cast_slice(&particles[..count]),
            );
        }
        self.spray_mist_particle_count
            .store(count as u32, std::sync::atomic::Ordering::Relaxed);
    }

    /// Uploads `Effect2/hh_class_dust_00.c` airborne dust mote billboard instances for the next frame (`SH2-98`).
    pub fn update_dust_particles(&self, particles: &[effects::GpuDustParticle]) {
        let count = particles.len().min(effects::MAX_GPU_DUST_PARTICLES);
        if count > 0 {
            self.queue.write_buffer(
                &self.dust_buffer,
                0,
                bytemuck::cast_slice(&particles[..count]),
            );
        }
        self.dust_particle_count
            .store(count as u32, std::sync::atomic::Ordering::Relaxed);
    }

    /// Uploads `Effect2/hh_class_blood_*.c` blood quads (pools, stains, footprints, sprays) (`SH2-79`).
    pub fn update_blood_quads(&self, quads: &[effects::GpuBloodQuad], subtractive: bool) {
        let count = quads.len().min(effects::MAX_GPU_BLOOD_QUADS);
        if count > 0 {
            self.queue
                .write_buffer(&self.blood_buffer, 0, bytemuck::cast_slice(&quads[..count]));
        }
        self.blood_quad_count
            .store(count as u32, std::sync::atomic::Ordering::Relaxed);
        self.blood_subtractive_mode
            .store(subtractive, std::sync::atomic::Ordering::Relaxed);
    }

    /// Replaces the `Effect2` blood atlas texture with decoded RGBA8 data from retail `bloodtex0.tbn2`.
    pub fn upload_blood_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Retail Effect2 Blood Atlas (bloodtex0.tbn2)"),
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
        self.blood_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.blood_texture = tex;
        let make_blood_bg =
            |label: &str, cam_buf: &wgpu::Buffer, screen_shadow_view: &wgpu::TextureView| {
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout: &self.blood_pipeline.bind_group_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: cam_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&self.blood_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: self.fog_buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::TextureView(screen_shadow_view),
                        },
                    ],
                })
            };
        self.blood_bind_group = make_blood_bg(
            "Effect2 Blood Bind Group",
            &self.camera_buffer,
            &self.screen_shadow_view,
        );
        self.mirror_blood_bind_group = make_blood_bg(
            "Mirror Effect2 Blood Bind Group",
            &self.mirror_camera_buffer,
            &self.dummy_shadow_mask_view,
        );
    }

    /// Replaces the lens flare atlas texture with decoded RGBA8 data from retail `lens_flare.tbn2`.
    pub fn upload_lens_flare_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Retail Lens Flare Atlas (lens_flare.tbn2)"),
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
        self.lens_flare_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.lens_flare_texture = tex;
        self.rebuild_lens_flare_bind_group();
    }

    /// Replaces the Hyper Spray mist texture with decoded RGBA8 data from retail `poison.tbn2` / `fog.tex`.
    pub fn upload_spray_mist_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Retail Hyper Spray Mist Texture"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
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
        self.spray_mist_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.spray_mist_texture = tex;
        self.spray_mist_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Hyper Spray Mist Bind Group"),
            layout: &self.spray_mist_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.spray_mist_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                },
            ],
        });
    }

    /// Replaces the airborne dust mote atlas texture with decoded RGBA8 data from retail `playable0.tbn2`.
    pub fn upload_dust_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Retail Effect2 Dust Texture (playable0.tbn2)"),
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
        self.dust_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.dust_texture = tex;
        let make_dust_bg = |label: &str, cam_buf: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.dust_pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: cam_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.dust_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                    },
                ],
            })
        };
        self.dust_bind_group = make_dust_bg("Airborne Dust Mote Bind Group", &self.camera_buffer);
        self.mirror_dust_bind_group = make_dust_bg(
            "Mirror Airborne Dust Mote Bind Group",
            &self.mirror_camera_buffer,
        );
    }

    /// Enables or disables Clustered Forward+ multi-light shading, `4096x4096` shadow atlas,
    /// and multi-light volumetric god rays (`native-upgrade`, `SH2-11`).
    ///
    /// When disabled (strict 1:1 Vanilla PS2 / SH2:EE), zeros out the GPU cluster/atlas enable
    /// flags so shaders execute the exact legacy single-spotlight path with zero overhead.
    pub fn set_clustered_lighting_enabled(&self, enabled: bool) {
        let prev = self
            .clustered_lighting_enabled
            .swap(enabled, std::sync::atomic::Ordering::Relaxed);
        if prev != enabled {
            if let Ok(last_spot) = self.last_spotlight_uniforms.lock() {
                self.write_spotlight_buffer(&last_spot);
            }
        }
        if enabled {
            self.ensure_shadow_atlas_allocated();
            if !prev {
                self.cluster_aabbs_dirty
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        } else {
            self.release_shadow_atlas();
            if prev {
                self.clustered_light_count
                    .store(0, std::sync::atomic::Ordering::Relaxed);
                self.atlas_hero_slot_is_primary
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut items) = self.last_atlas_pass_items.lock() {
                    items.clear();
                }
                let disabled_cluster = crate::light::ClusterGridUniforms::default();
                self.queue.write_buffer(
                    &self.cluster_uniform_buffer,
                    0,
                    bytemuck::bytes_of(&disabled_cluster),
                );
                let disabled_atlas = shadow::ShadowAtlasUniforms::default();
                self.queue.write_buffer(
                    &self.shadow_atlas_uniform_buffer,
                    0,
                    bytemuck::bytes_of(&disabled_atlas),
                );
            }
        }
    }

    /// Returns `true` when Clustered Forward+ & `4096x4096` shadow atlas (`SH2-11`) is active.
    #[must_use]
    pub fn is_clustered_lighting_enabled(&self) -> bool {
        self.clustered_lighting_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Packs and uploads active dynamic/room lights into the Clustered Forward+ GPU buffer and
    /// allocates `4096x4096` shadow atlas tiles for shadow-casting spotlights (`SH2-11`, `SH2-296`).
    ///
    /// Short-circuits before allocating or uploading the 1,552-byte `shadow_atlas_uniform_buffer`
    /// whenever Clustered Forward+ is disabled (`set_clustered_lighting_enabled(false)` already
    /// zeroed GPU state on the `true -> false` transition).
    pub fn update_clustered_lights(&self, lights: &[crate::light::ClusteredLightInput]) {
        if !self.is_clustered_lighting_enabled() {
            return;
        }
        let Ok(mut gpu_lights) = self.clustered_lights_scratch.lock() else {
            return;
        };
        let Ok(mut atlas_pass_items) = self.last_atlas_pass_items.lock() else {
            return;
        };
        let (atlas_uniforms, hero_slot_is_primary) =
            crate::light::pack_clustered_lights_and_atlas_into(
                lights,
                true,
                &mut gpu_lights,
                &mut atlas_pass_items,
            );
        if !gpu_lights.is_empty() {
            self.queue.write_buffer(
                &self.cluster_lights_buffer,
                0,
                bytemuck::cast_slice(&gpu_lights),
            );
        }
        self.clustered_light_count.store(
            gpu_lights.len() as u32,
            std::sync::atomic::Ordering::Relaxed,
        );
        self.atlas_hero_slot_is_primary
            .store(hero_slot_is_primary, std::sync::atomic::Ordering::Relaxed);
        self.queue.write_buffer(
            &self.shadow_atlas_uniform_buffer,
            0,
            bytemuck::bytes_of(&atlas_uniforms),
        );
        for (slot_idx, item) in atlas_pass_items
            .iter()
            .take(shadow::MAX_SHADOW_ATLAS_SLOTS)
            .enumerate()
        {
            let pass_u = shadow::PcssShadowUniforms {
                light_view_proj: item.light_view_proj.to_cols_array_2d(),
                ..shadow::PcssShadowUniforms::default()
            };
            let offset = (slot_idx as u64) * shadow::SHADOW_ATLAS_PASS_UNIFORM_STRIDE;
            self.queue.write_buffer(
                &self.shadow_atlas_pass_buffer,
                offset,
                bytemuck::bytes_of(&pass_u),
            );
        }
    }
}
