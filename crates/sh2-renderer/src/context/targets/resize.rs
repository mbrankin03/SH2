//! Window resize handling for [`RenderContext`], reallocating only active lazy targets (`SH2-295`).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::{post, shadow};

use super::{GtaoTargetResources, RenderContext};

impl RenderContext {
    /// Reconfigures offscreen intermediate targets (Depth, HDR, Fog, and LDR surfaces) when window
    /// resolution changes. Lazy `native-upgrade` targets (SMAA, GTAO, HDR output, water refraction)
    /// are reallocated **only** if currently allocated (`Some`), keeping disabled features at 0 VRAM.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);

        if self.config.width == width && self.config.height == height {
            return;
        }

        self.config.width = width;
        self.config.height = height;

        let (
            (depth_texture, depth_view, depth_sample_view),
            (hdr_color_texture, hdr_color_view),
            (fog_color_texture, fog_color_view),
            (ldr_output_texture, ldr_output_view),
            (prev_frame_texture, prev_frame_view),
        ) = Self::create_offscreen_targets(&self.device, width, height, self.depth_format);

        self.depth_texture = depth_texture;
        self.depth_view = depth_view;
        self.depth_sample_view = depth_sample_view;
        self.hdr_color_texture = hdr_color_texture;
        self.hdr_color_view = hdr_color_view;
        self.fog_color_texture = fog_color_texture;
        self.fog_color_view = fog_color_view;
        self.ldr_output_texture = ldr_output_texture;
        self.ldr_output_view = ldr_output_view;
        self.prev_frame_texture = prev_frame_texture;
        self.prev_frame_view = prev_frame_view;
        self.prev_frame_valid.store(false, Ordering::Relaxed);
        self.hdr_prev_frame_valid.store(false, Ordering::Relaxed);
        if self.filter_retain_frozen.load(Ordering::Relaxed) {
            self.prev_frame_retain_capture_pending
                .store(true, Ordering::Relaxed);
        }

        // Reallocate full-resolution Pass 1.5/1.5b screen-space shadow factor texture BEFORE
        // rebuilding GTAO, geometry, skeletal, and blood bind groups (`SH2-442`).
        let screen_shadow_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Pass 1.5/1.5b Screen-Space Shadow Factor Texture (SH2-442)"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: shadow::ShadowBlurPipeline::WORK_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        self.screen_shadow_view =
            screen_shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.screen_shadow_texture = screen_shadow_texture;
        self.screen_shadow_dirty.store(false, Ordering::Relaxed);

        // Reallocate lazy 4x MSAA targets only if currently allocated (`SH2-433`).
        self.resize_msaa_if_allocated(width, height);

        // Reallocate lazy GTAO target only if currently allocated.
        if let Ok(mut guard) = self.gtao_resources.write() {
            if guard.is_some() {
                let (color_texture, color_view) =
                    Self::create_gtao_target(&self.device, width, height);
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

        // Reallocate lazy SMAA resources only if currently allocated.
        if let Ok(mut guard) = self.smaa_resources.write() {
            if guard.is_some() {
                *guard = Some(post::smaa::SmaaResources::new(
                    &self.device,
                    &self.smaa_pipeline,
                    width,
                    height,
                    &self.fog_color_view,
                    &self.hdr_color_view,
                ));
            }
        }

        // Reallocate lazy HDR scRGB output resources only if currently allocated.
        if let Ok(mut guard) = self.hdr_output_resources.write() {
            if guard.is_some() {
                *guard = Some(post::HdrOutputResources::new(
                    &self.device,
                    &self.hdr_output_pipeline,
                    width,
                    height,
                    post::HdrOutputTargetInputs {
                        post_buffer: &self.post_buffer,
                        fog_color_view: &self.fog_color_view,
                        hdr_color_view: &self.hdr_color_view,
                        noise_view: &self.post_pipeline.ps2_noise_view,
                        noise_sampler: &self.post_pipeline.ps2_noise_sampler,
                        depth_view: &self.depth_sample_view,
                        camera_buffer: &self.camera_buffer,
                    },
                ));
            }
        }

        // Reallocate lazy water refraction target only if currently allocated, and always rebuild
        // the 3 water bind groups because `self.depth_view` changed on resize.
        if let Ok(mut guard) = self.water_refraction_target.write() {
            if guard.is_some() {
                let target = Self::create_water_refraction_target(&self.device, width, height);
                self.rebuild_water_bind_groups_with_view(&target.view);
                *guard = Some(target);
            } else {
                self.rebuild_water_bind_groups_with_view(&self.dummy_hdr_color_view);
            }
        }

        let stencil_depth_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PS2 Stencil Shadow Depth24PlusStencil8 Texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: shadow::StencilShadowPipeline::STENCIL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.stencil_depth_view =
            stencil_depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.stencil_depth_texture = stencil_depth_texture;

        let shadow_mask_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PS2 Soft Stencil Shadow Mask Texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: shadow::ShadowBlurPipeline::WORK_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_mask_view =
            shadow_mask_texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.shadow_mask_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PS2 Soft Stencil Shadow Mask Bind Group"),
            layout: &self.shadow_blur_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_mask_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(
                        &self.shadow_blur_pipeline.linear_sampler,
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.shadow_blur_pipeline.uniform_buffer.as_entire_binding(),
                },
            ],
        });
        self.shadow_mask_view = shadow_mask_view;
        self.shadow_mask_texture = shadow_mask_texture;
        self.shadow_blur_pipeline.invalidate_bilateral_temp();
        self.shadow_bilateral_bind_group = self.shadow_blur_pipeline.create_bilateral_bind_group(
            &self.device,
            &self.shadow_mask_view,
            &self.depth_sample_view,
            &self.camera_buffer,
        );

        // Rebuild geometry, skeletal, and blood bind groups referencing the resized `screen_shadow_view`.
        {
            let pcss_guard = self.pcss_shadow_target.read().ok();
            let pcss_view = pcss_guard
                .as_deref()
                .and_then(|g| g.as_ref())
                .map_or(&self.dummy_depth_view, |t| &t.view);
            let atlas_guard = self.shadow_atlas_target.read().ok();
            let atlas_view = atlas_guard
                .as_deref()
                .and_then(|g| g.as_ref())
                .map_or(&self.dummy_depth_view, |t| &t.view);
            self.rebuild_shadow_geometry_bind_groups_with_views(pcss_view, atlas_view);
        }
        self.blood_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Effect2 Blood Bind Group"),
            layout: &self.blood_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.camera_buffer.as_entire_binding(),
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
                    resource: wgpu::BindingResource::TextureView(&self.screen_shadow_view),
                },
            ],
        });

        let (fog_bind_group, post_bind_group_fog, post_bind_group_direct) = {
            let atlas_guard = self.shadow_atlas_target.read().ok();
            let atlas_view = atlas_guard
                .as_deref()
                .and_then(|g| g.as_ref())
                .map_or(&self.dummy_depth_view, |t| &t.view);
            Self::create_compute_bind_groups(
                &self.device,
                &self.fog_pipeline,
                &self.post_pipeline,
                &self.fog_buffer,
                &self.camera_buffer,
                &self.spotlight_buffer,
                &self.post_buffer,
                &self.depth_sample_view,
                &self.hdr_color_view,
                &self.fog_color_view,
                &self.shadow_depth_view,
                &self.fog_noise_view,
                &self.fog_noise_sampler,
                &self.ldr_output_view,
                &self.prev_frame_view,
                &self.cluster_uniform_buffer,
                &self.cluster_lights_buffer,
                &self.cluster_grid_buffer,
                &self.cluster_light_indices_buffer,
                &self.shadow_atlas_uniform_buffer,
                atlas_view,
            )
        };
        self.cluster_aabbs_dirty.store(true, Ordering::Relaxed);

        let make_fog_particle_bg = |label: &str, cam_buf: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.fog_particle_pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: cam_buf.as_entire_binding(),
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
                        resource: wgpu::BindingResource::TextureView(&self.depth_sample_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: self.fog_buffer.as_entire_binding(),
                    },
                ],
            })
        };
        self.fog_particle_bind_group =
            make_fog_particle_bg("Fog Particle Bind Group", &self.camera_buffer);
        self.mirror_fog_particle_bind_group =
            make_fog_particle_bg("Mirror Fog Particle Bind Group", &self.mirror_camera_buffer);

        // Rebuild `lens_flare_bind_group` so `LensFlarePipeline::fs_main` samples the new
        // resized `self.depth_view` for 1:1 `shLensFlareLightCenterIsVisible` (`SLUS_202.28`
        // `0x00187090`, `Lens/lens_flare.c:63`) GPU Z-buffer occlusion (`SH2-376`).
        self.rebuild_lens_flare_bind_group();
        self.rebuild_lighthouse_beacon_bind_group();

        if let Ok(mut g) = self.fog_bind_group.write() {
            *g = Arc::new(fog_bind_group);
        }
        self.post_bind_group_fog = post_bind_group_fog;
        self.post_bind_group_direct = post_bind_group_direct;
    }

    /// Rebuilds `self.lens_flare_bind_group` with the current `lens_flare_view` and
    /// `self.depth_view` (`SLUS_202.28` `shLensFlareLightCenterIsVisible` `0x00187090`, `SH2-376`).
    pub(crate) fn rebuild_lens_flare_bind_group(&mut self) {
        self.lens_flare_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Lens Flare Texture Bind Group"),
            layout: &self.lens_flare_pipeline.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.lens_flare_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.fog_noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.depth_sample_view),
                },
            ],
        });
    }
}
