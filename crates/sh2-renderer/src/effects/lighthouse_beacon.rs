//! Toluca Lake Lighthouse Beacon (`sh2pc.exe` Effect2 Class `56` / `0x38`, `flear.tbn2`)
//! GPU texture upload, bind-group management, and per-frame quad update helpers.
//!
//! Reuses [`crate::effects::LensFlarePipeline`] (`One, One` additive blending, `depth_stencil: None`,
//! no fog, no Z-write) with a dedicated `flear.tbn2` texture bind group and 1-quad instance buffer
//! so zero new WGSL shaders are needed and `geometry.wgsl`/`particles.rs`/`screen_fog.rs` stay untouched.

use std::sync::atomic::Ordering;

use crate::effects::GpuLensFlareQuad;
use crate::RenderContext;

impl RenderContext {
    /// Uploads decoded RGBA8 data from retail `data/pic/effect/flear.tbn2` (`0x006bc0e8[0x16] = 4319`)
    /// into [`Self::lighthouse_beacon_texture`] and rebuilds [`Self::lighthouse_beacon_bind_group`].
    pub fn upload_lighthouse_beacon_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Toluca Lake Lighthouse Beacon Texture (flear.tbn2)"),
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
        self.lighthouse_beacon_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.lighthouse_beacon_texture = tex;
        self.rebuild_lighthouse_beacon_bind_group();
    }

    /// Rebuilds [`Self::lighthouse_beacon_bind_group`] with the current `lighthouse_beacon_view`
    /// and `depth_view` (matching `LensFlarePipeline::texture_bind_group_layout`).
    pub(crate) fn rebuild_lighthouse_beacon_bind_group(&mut self) {
        self.lighthouse_beacon_bind_group =
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Lighthouse Beacon Texture Bind Group (flear.tbn2)"),
                layout: &self.lens_flare_pipeline.texture_bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.lighthouse_beacon_view),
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

    /// Returns the most recently uploaded `view_proj` matrix from `last_camera_uniforms`.
    #[must_use]
    pub fn last_camera_view_proj(&self) -> glam::Mat4 {
        self.last_camera_uniforms
            .lock()
            .map(|u| glam::Mat4::from_cols_array_2d(&u.view_proj))
            .unwrap_or(glam::Mat4::IDENTITY)
    }

    /// Uploads the single projected screen-space lighthouse beacon quad (`sh2pc.exe` Class `56`
    /// `0x004dbb60`) into [`Self::lighthouse_beacon_buffer`] and marks it active for this frame.
    pub fn update_lighthouse_beacon(
        &self,
        corners_top: [f32; 4],
        corners_bot: [f32; 4],
        rgba: [f32; 4],
    ) {
        let quad = GpuLensFlareQuad {
            corners_top,
            corners_bot,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color: rgba,
            // `sh2pc.exe` `0x004dbe1e`: forces `z = 0.01f` near camera with `ZWRITEENABLE = FALSE`,
            // so skip `LensFlarePipeline` Reverse-Z center-pixel occlusion (`w = 0.0`).
            center_depth: [0.5, 0.5, 1.0, 0.0],
            prism_verts: [[0.0; 4]; 4],
        };
        self.queue
            .write_buffer(&self.lighthouse_beacon_buffer, 0, bytemuck::bytes_of(&quad));
        self.lighthouse_beacon_active.store(true, Ordering::Relaxed);
    }

    /// Disables the Toluca Lake lighthouse beacon overlay for the current frame.
    pub fn disable_lighthouse_beacon(&self) {
        self.lighthouse_beacon_active
            .store(false, Ordering::Relaxed);
    }
}
