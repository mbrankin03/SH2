//! Offscreen render targets, lazy target constructors, and compute/geometry bind group builders
//! for [`RenderContext`] (`SH2-295`).

mod bind_groups;
mod lazy;
mod lazy_shadows;
mod msaa;
mod resize;

use std::sync::Arc;

use crate::{post, shadow};

use super::RenderContext;

/// Pair of an owned GPU texture and its default 2D view, used for lazy `native-upgrade` targets
/// (water refraction, 2048x2048 PCSS shadow map, 4096x4096 clustered shadow atlas; `SH2-295`).
pub struct TextureTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Lazily allocated `Depth24PlusStencil8` depth-stencil target used exclusively by Pass 0d
/// (Stenciled Planar Mirror Pass in `er01`/`ap84`/`th09`; `native-upgrade`, `SH2-510`).
pub struct MirrorStencilDepthTarget {
    pub width: u32,
    pub height: u32,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Lazily allocated Contact GTAO intermediate HDR target and compute bind groups
/// (`SH2-102`, `SH2-295`, `SH2-504`).
pub struct GtaoTargetResources {
    pub color_texture: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    /// Bind group sampling live `screen_shadow_view` (used when Pass 1.5/1.5b ran pre-fog).
    pub bind_group: wgpu::BindGroup,
    /// Bind group sampling 1x1 zero `dummy_shadow_mask_view` (used when `shadow_after_fog`
    /// runs Pass 1.5/1.5b after `FogComputePipeline` so GTAO never reads 1-frame stale shadows).
    pub bind_group_pre_shadow: wgpu::BindGroup,
    /// Cached zero-copy [`fog::FogComputePipeline`] bind group reading `color_view` directly as
    /// binding 3 instead of copying `color_texture` back into `hdr_color_texture` (`SH2-504`).
    pub fog_bind_group: Arc<wgpu::BindGroup>,
}

/// Lazily allocated Pre-Grain SMAA 1x targets plus cached zero-copy post-processing bind group
/// (`SH2-86`, `SH2-295`, `SH2-504`).
pub struct SmaaTargetResources {
    pub smaa: post::smaa::SmaaResources,
    /// Cached [`post::PostProcessPipeline`] bind group reading `smaa.output_view` directly
    /// instead of copying `smaa.output_texture` back into `fog_color_texture` / `hdr_color_texture`.
    pub post_bind_group: Arc<wgpu::BindGroup>,
}

impl RenderContext {
    #[allow(clippy::type_complexity)]
    pub(super) fn create_offscreen_targets(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        scene_depth_format: wgpu::TextureFormat,
    ) -> (
        (wgpu::Texture, wgpu::TextureView, wgpu::TextureView),
        (wgpu::Texture, wgpu::TextureView),
        (wgpu::Texture, wgpu::TextureView),
        (wgpu::Texture, wgpu::TextureView),
        (wgpu::Texture, wgpu::TextureView),
    ) {
        let extent = wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        };

        let depth_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Unified Scene Depth-Stencil Texture (SH2-444)"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: scene_depth_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_sample_view = depth_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Unified Scene Depth-Only Sample View (SH2-444)"),
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        });

        let hdr_color_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HDR Color Texture"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let hdr_color_view = hdr_color_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let fog_color_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Fog Output Color Texture"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::HDR_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let fog_color_view = fog_color_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let ldr_output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("LDR Output Color Texture"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::OUTPUT_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let ldr_output_view =
            ldr_output_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let prev_frame_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PS2 Filter_Retain Previous Frame Feedback Texture (0x00179b10)"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::OUTPUT_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let prev_frame_view =
            prev_frame_texture.create_view(&wgpu::TextureViewDescriptor::default());

        (
            (depth_texture, depth_view, depth_sample_view),
            (hdr_color_texture, hdr_color_view),
            (fog_color_texture, fog_color_view),
            (ldr_output_texture, ldr_output_view),
            (prev_frame_texture, prev_frame_view),
        )
    }

    pub(super) fn create_water_refraction_target(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> TextureTarget {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SH2:EE Water DuDv Refraction Scene Copy Texture"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        TextureTarget { texture, view }
    }

    pub(super) fn create_gtao_target(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let gtao_color_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Contact GTAO Intermediate HDR Texture (SH2-102)"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::HDR_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let gtao_color_view =
            gtao_color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        (gtao_color_texture, gtao_color_view)
    }

    pub(super) fn create_pcss_shadow_target(device: &wgpu::Device) -> TextureTarget {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PCSS 2048x2048 Spotlight Shadow Depth Texture"),
            size: wgpu::Extent3d {
                width: shadow::PCSS_SHADOW_MAP_SIZE,
                height: shadow::PCSS_SHADOW_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        TextureTarget { texture, view }
    }

    pub(super) fn create_shadow_atlas_target(device: &wgpu::Device) -> TextureTarget {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Multi-Light 4096x4096 Shadow Atlas Depth Texture (SH2-11)"),
            size: wgpu::Extent3d {
                width: shadow::SHADOW_ATLAS_SIZE,
                height: shadow::SHADOW_ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        TextureTarget { texture, view }
    }

    /// Creates the Pass 0d planar mirror `Depth24PlusStencil8` depth-stencil target at `(width, height)`
    /// on demand (`native-upgrade`, `SH2-510`).
    pub(crate) fn create_mirror_stencil_depth_target(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> MirrorStencilDepthTarget {
        let width = width.max(1);
        let height = height.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Planar Mirror Depth24PlusStencil8 Texture (SH2-510)"),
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
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        MirrorStencilDepthTarget {
            width,
            height,
            texture,
            view,
        }
    }
}
