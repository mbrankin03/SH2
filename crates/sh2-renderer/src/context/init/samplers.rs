//! Default fallback textures and anisotropic/bilinear samplers for [`RenderContext`].

use std::sync::Arc;

use crate::pipeline;

pub(super) struct DefaultSamplersAndTextures {
    pub(super) default_sampler: wgpu::Sampler,
    pub(super) clamp_sampler: wgpu::Sampler,
    pub(super) repeat_u_clamp_v_sampler: wgpu::Sampler,
    pub(super) clamp_u_repeat_v_sampler: wgpu::Sampler,
    pub(super) bilinear_repeat_sampler: wgpu::Sampler,
    pub(super) bilinear_clamp_sampler: wgpu::Sampler,
    pub(super) bilinear_repeat_u_clamp_v_sampler: wgpu::Sampler,
    pub(super) bilinear_clamp_u_repeat_v_sampler: wgpu::Sampler,
    pub(super) default_view: wgpu::TextureView,
    pub(super) default_normal_view: wgpu::TextureView,
    pub(super) default_texture_bind_group: Arc<wgpu::BindGroup>,
}

pub(super) fn create_default_samplers_and_textures(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    geometry_pipeline: &pipeline::GeometryPipeline,
) -> DefaultSamplersAndTextures {
    // Default 1x1 white texture for untextured geometry fallback
    let default_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Default 1x1 White Texture"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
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
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &default_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let default_view = default_texture.create_view(&wgpu::TextureViewDescriptor::default());

    // 1x1 neutral tangent-space normal `(0, 0, 1)` + matte roughness `1.0` (`[128, 128, 255, 255]`)
    // so Vanilla PS2 / SH2:EE draws bypass PBR perturbation with zero shader overhead.
    let default_normal_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Default Flat Normal+Roughness Texture"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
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
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &default_normal_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[128, 128, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let default_normal_view =
        default_normal_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let create_anisotropic_sampler =
        |label: &'static str,
         address_mode_u: wgpu::AddressMode,
         address_mode_v: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u,
                address_mode_v,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 16,
                ..Default::default()
            })
        };

    let default_sampler = create_anisotropic_sampler(
        "Default Anisotropic 16x Sampler",
        wgpu::AddressMode::Repeat,
        wgpu::AddressMode::Repeat,
    );
    let clamp_sampler = create_anisotropic_sampler(
        "Clamp Anisotropic 16x Sampler",
        wgpu::AddressMode::ClampToEdge,
        wgpu::AddressMode::ClampToEdge,
    );
    let repeat_u_clamp_v_sampler = create_anisotropic_sampler(
        "Repeat-U Clamp-V Anisotropic 16x Sampler",
        wgpu::AddressMode::Repeat,
        wgpu::AddressMode::ClampToEdge,
    );
    let create_bilinear_sampler =
        |label: &'static str,
         address_mode_u: wgpu::AddressMode,
         address_mode_v: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u,
                address_mode_v,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 1,
                ..Default::default()
            })
        };

    let clamp_u_repeat_v_sampler = create_anisotropic_sampler(
        "Clamp-U Repeat-V Anisotropic 16x Sampler",
        wgpu::AddressMode::ClampToEdge,
        wgpu::AddressMode::Repeat,
    );
    let bilinear_repeat_sampler = create_bilinear_sampler(
        "Bilinear Repeat 1x Sampler",
        wgpu::AddressMode::Repeat,
        wgpu::AddressMode::Repeat,
    );
    let bilinear_clamp_sampler = create_bilinear_sampler(
        "Bilinear Clamp 1x Sampler",
        wgpu::AddressMode::ClampToEdge,
        wgpu::AddressMode::ClampToEdge,
    );
    let bilinear_repeat_u_clamp_v_sampler = create_bilinear_sampler(
        "Bilinear Repeat-U Clamp-V 1x Sampler",
        wgpu::AddressMode::Repeat,
        wgpu::AddressMode::ClampToEdge,
    );
    let bilinear_clamp_u_repeat_v_sampler = create_bilinear_sampler(
        "Bilinear Clamp-U Repeat-V 1x Sampler",
        wgpu::AddressMode::ClampToEdge,
        wgpu::AddressMode::Repeat,
    );

    let default_texture_bind_group =
        Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Default Diffuse Texture Bind Group"),
            layout: &geometry_pipeline.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&default_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&default_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&default_normal_view),
                },
            ],
        }));

    DefaultSamplersAndTextures {
        default_sampler,
        clamp_sampler,
        repeat_u_clamp_v_sampler,
        clamp_u_repeat_v_sampler,
        bilinear_repeat_sampler,
        bilinear_clamp_sampler,
        bilinear_repeat_u_clamp_v_sampler,
        bilinear_clamp_u_repeat_v_sampler,
        default_view,
        default_normal_view,
        default_texture_bind_group,
    }
}
