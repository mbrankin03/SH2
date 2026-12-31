//! CPU mipmap/BC texture preparation and GPU texture bind group creation for [`RenderContext`].

mod cpu_prep;
mod layout;
pub(super) use cpu_prep::MAP_CUTOUT_NATIVE_MIP_FLOOR;
pub use cpu_prep::{
    generate_normal_roughness_mipmap_chain_rgba, prepare_map_texture_cpu,
    prepare_map_texture_cpu_owned, prepare_map_texture_cpu_with_atlas_mode,
    prepare_map_texture_cpu_with_policy, prepare_mipmapped_texture_cpu,
    prepare_mipmapped_texture_cpu_owned, prepare_normal_roughness_texture_cpu,
    prepare_normal_roughness_texture_cpu_owned,
    prepare_normal_roughness_texture_cpu_with_atlas_mode, MapCutoutMipPolicy,
};
pub use layout::{
    downsample_rgba8_to_max_dim, prepare_astc_texture_cpu, PreparedGpuTexture,
    TextureCompressionLayout, RGBA8_FALLBACK_MAX_DIM,
};

use std::sync::Arc;

use crate::SurfaceBlitter;

use super::RenderContext;

/// Returns whether the active `wgpu::Device` supports hardware BC1/BC3 texture compression.
impl RenderContext {
    /// Returns the 16x anisotropic sampler matching the requested `(wrap_u, wrap_v)` UV addressing.
    #[must_use]
    pub fn sampler_for_wrap(&self, wrap_u: bool, wrap_v: bool) -> &wgpu::Sampler {
        match (wrap_u, wrap_v) {
            (true, true) => &self.default_sampler,
            (false, false) => &self.clamp_sampler,
            (true, false) => &self.repeat_u_clamp_v_sampler,
            (false, true) => &self.clamp_u_repeat_v_sampler,
        }
    }

    /// Returns the 1x bilinear sampler (`anisotropy_clamp = 1`) matching the requested
    /// `(wrap_u, wrap_v)` UV addressing for single-level cutout `.map` atlases (`SH2-161`).
    #[must_use]
    pub fn bilinear_sampler_for_wrap(&self, wrap_u: bool, wrap_v: bool) -> &wgpu::Sampler {
        match (wrap_u, wrap_v) {
            (true, true) => &self.bilinear_repeat_sampler,
            (false, false) => &self.bilinear_clamp_sampler,
            (true, false) => &self.bilinear_repeat_u_clamp_v_sampler,
            (false, true) => &self.bilinear_clamp_u_repeat_v_sampler,
        }
    }

    /// Creates a GPU diffuse + optional PBR normal/roughness texture bind group using explicit views and sampler.
    pub fn create_texture_bind_group_from_views_with_sampler(
        &self,
        diffuse_view: &wgpu::TextureView,
        normal_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        Arc::new(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &self.geometry_pipeline.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(diffuse_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(normal_view),
                },
            ],
        }))
    }

    /// Creates a GPU diffuse texture bind group with bilinear filtering using a specific texture view
    /// and explicit sampler (binding the flat neutral normal texture at `@binding(2)`).
    pub fn create_texture_bind_group_from_view_with_sampler(
        &self,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        self.create_texture_bind_group_from_views_with_sampler(
            view,
            &self.default_normal_view,
            sampler,
            label,
        )
    }

    /// Creates a GPU diffuse texture bind group with bilinear filtering using a specific texture view.
    pub fn create_texture_bind_group_from_view(
        &self,
        view: &wgpu::TextureView,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        self.create_texture_bind_group_from_view_with_sampler(view, &self.default_sampler, label)
    }

    /// Creates a GPU diffuse texture bind group with full mipmap chain and 16x anisotropic filtering from raw RGBA8 pixels.
    pub fn create_texture_bind_group(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        self.create_mipmapped_texture_bind_group(width, height, rgba, label)
    }

    /// Returns `true` when hardware BC1/BC3 (`DXT1`/`DXT5`) block compression is enabled on the GPU device.
    #[must_use]
    pub fn supports_bc_compression(&self) -> bool {
        self.device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    }

    /// Returns `true` when hardware ASTC (`4x4`/`6x6`/`8x8`) block compression is enabled on the
    /// GPU device (`SH2-298`).
    #[must_use]
    pub fn supports_astc_compression(&self) -> bool {
        self.device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC)
    }

    /// Uploads a CPU-prepared [`PreparedGpuTexture`] directly to VRAM and returns its bind group
    /// using [`Self::default_sampler`] (`AddressMode::Repeat`).
    #[must_use]
    pub fn upload_prepared_texture_bind_group(
        &self,
        prepared: &PreparedGpuTexture,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        self.upload_prepared_texture_bind_group_with_wrap(prepared, true, true, label)
    }

    /// Uploads a CPU-prepared [`PreparedGpuTexture`] to VRAM and returns its `TextureView`.
    pub(crate) fn upload_prepared_texture_view(
        &self,
        prepared: &PreparedGpuTexture,
        label: Option<&str>,
    ) -> wgpu::TextureView {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label,
            size: wgpu::Extent3d {
                width: prepared.width,
                height: prepared.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: (prepared.mip_levels.len() as u32).max(1),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: prepared.format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });

        for (level, (mip_w, mip_h, bytes)) in prepared.mip_levels.iter().enumerate() {
            let (bytes_per_row, rows_per_image) =
                prepared.compression.upload_layout(*mip_w, *mip_h);
            let (copy_w, copy_h) = prepared.compression.upload_extent(*mip_w, *mip_h);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(rows_per_image),
                },
                wgpu::Extent3d {
                    width: copy_w,
                    height: copy_h,
                    depth_or_array_layers: 1,
                },
            );
        }

        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Uploads a CPU-prepared [`PreparedGpuTexture`] directly to VRAM and returns its bind group
    /// with per-axis UV addressing (`wrap_u`, `wrap_v`).
    #[must_use]
    pub fn upload_prepared_texture_bind_group_with_wrap(
        &self,
        prepared: &PreparedGpuTexture,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        self.upload_prepared_texture_bind_group_with_normal(prepared, None, wrap_u, wrap_v, label)
    }

    /// Creates a geometry texture bind group from already-uploaded diffuse (and optional PBR
    /// normal+roughness) [`wgpu::TextureView`]s using the sampler selected by `(use_bilinear_1x,
    /// wrap_u, wrap_v)` (`SH2-295`).
    #[must_use]
    pub(crate) fn create_texture_bind_group_from_cached_views(
        &self,
        diffuse_view: &wgpu::TextureView,
        normal_view: Option<&wgpu::TextureView>,
        use_bilinear_1x: bool,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        let sampler = if use_bilinear_1x {
            self.bilinear_sampler_for_wrap(wrap_u, wrap_v)
        } else {
            self.sampler_for_wrap(wrap_u, wrap_v)
        };
        if let Some(norm_view) = normal_view {
            self.create_texture_bind_group_from_views_with_sampler(
                diffuse_view,
                norm_view,
                sampler,
                label,
            )
        } else {
            self.create_texture_bind_group_from_view_with_sampler(diffuse_view, sampler, label)
        }
    }

    /// Uploads a CPU-prepared diffuse [`PreparedGpuTexture`] and optional PBR normal+roughness
    /// [`PreparedGpuTexture`] directly to VRAM and returns their combined bind group (`@binding(0)`
    /// diffuse, `@binding(1)` sampler, `@binding(2)` normal+roughness).
    #[must_use]
    pub fn upload_prepared_texture_bind_group_with_normal(
        &self,
        prepared: &PreparedGpuTexture,
        normal_prepared: Option<&PreparedGpuTexture>,
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        let view = self.upload_prepared_texture_view(prepared, label);
        let use_bilinear_1x = prepared.use_bilinear_1x
            || normal_prepared.is_some_and(|n| n.use_bilinear_1x)
            || prepared.mip_levels.len() <= 1;
        let norm_view = normal_prepared.map(|norm_prep| {
            let norm_label = label.map(|l| format!("{l} [Normal+Roughness]"));
            self.upload_prepared_texture_view(norm_prep, norm_label.as_deref())
        });
        self.create_texture_bind_group_from_cached_views(
            &view,
            norm_view.as_ref(),
            use_bilinear_1x,
            wrap_u,
            wrap_v,
            label,
        )
    }

    /// Creates a GPU diffuse + optional PBR normal/roughness texture bind group with full mipmaps
    /// and 16x anisotropic filtering from raw RGBA8 pixels.
    pub fn create_mipmapped_texture_bind_group_with_normal(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        normal: Option<(u32, u32, &[u8])>,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        let supports_bc = self.supports_bc_compression();
        let prepared = prepare_mipmapped_texture_cpu(width, height, rgba, supports_bc);
        let norm_prepared = normal.map(|(nw, nh, nrgba)| {
            prepare_normal_roughness_texture_cpu(nw, nh, nrgba, supports_bc)
        });
        self.upload_prepared_texture_bind_group_with_normal(
            &prepared,
            norm_prepared.as_ref(),
            true,
            true,
            label,
        )
    }

    /// Creates a GPU diffuse texture bind group generating a full alpha-coverage-preserving mipmap chain
    /// and 16x anisotropic sampler with explicit per-axis UV addressing (`wrap_u`, `wrap_v`).
    ///
    /// Character/enemy uploads pass `(false, false)` (`AddressMode::ClampToEdge`) to match
    /// `2,040 / 2,042` retail `.mdl` primitives (`sh2pc.exe` `FUN_00501540` `0x005016ea..0x00501741`,
    /// `SH2-415`).
    pub fn create_mipmapped_texture_bind_group_with_wrap(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        wrap_u: bool,
        wrap_v: bool,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        let prepared =
            prepare_mipmapped_texture_cpu(width, height, rgba, self.supports_bc_compression());
        self.upload_prepared_texture_bind_group_with_wrap(&prepared, wrap_u, wrap_v, label)
    }

    /// Creates a GPU diffuse texture bind group generating a full alpha-coverage-preserving mipmap chain
    /// and 16x anisotropic sampler. Uses hardware BC1/BC3 (`DXT1`/`DXT5`) block compression when
    /// `wgpu::Features::TEXTURE_COMPRESSION_BC` is enabled and the dimensions are multiples of 4
    /// (`>= 16x16`), reducing GPU VRAM usage by 4x–8x (`SH2-92`).
    pub fn create_mipmapped_texture_bind_group(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        self.create_mipmapped_texture_bind_group_with_wrap(width, height, rgba, true, true, label)
    }

    /// Creates a 2D UI presentation texture bind group from raw RGBA8 pixels using the SurfaceBlitter bind group layout.
    pub fn create_blitter_bind_group(
        &self,
        blitter: &SurfaceBlitter,
        width: u32,
        height: u32,
        rgba: &[u8],
        uniform_buffer: &wgpu::Buffer,
        label: Option<&str>,
    ) -> Arc<wgpu::BindGroup> {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // 2D splash/UI textures are sRGB-encoded; uploading as Rgba8UnormSrgb prevents
            // double-gamma encoding when blitted onto the sRGB swapchain (`SurfaceBlitter`).
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Arc::new(blitter.create_bind_group_with_uniform_buffer(&self.device, &view, uniform_buffer))
    }
}
