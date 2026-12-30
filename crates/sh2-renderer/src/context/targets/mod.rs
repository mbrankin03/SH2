//! Offscreen render targets, lazy target constructors, and compute/geometry bind group builders
//! for [`RenderContext`] (`SH2-295`).

mod lazy;
mod lazy_shadows;
mod msaa;
mod resize;

use crate::{fog, pipeline, post, shadow};

use super::RenderContext;

/// Pair of an owned GPU texture and its default 2D view, used for lazy `native-upgrade` targets
/// (water refraction, 2048x2048 PCSS shadow map, 4096x4096 clustered shadow atlas; `SH2-295`).
pub struct TextureTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Lazily allocated Contact GTAO intermediate HDR target and compute bind groups (`SH2-102`, `SH2-295`).
pub struct GtaoTargetResources {
    pub color_texture: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    /// Bind group sampling live `screen_shadow_view` (used when Pass 1.5/1.5b ran pre-fog).
    pub bind_group: wgpu::BindGroup,
    /// Bind group sampling 1x1 zero `dummy_shadow_mask_view` (used when `shadow_after_fog`
    /// runs Pass 1.5/1.5b after `FogComputePipeline` so GTAO never reads 1-frame stale shadows).
    pub bind_group_pre_shadow: wgpu::BindGroup,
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
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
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
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        TextureTarget { texture, view }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_geometry_bind_group_with_views(
        device: &wgpu::Device,
        geometry_pipeline: &pipeline::GeometryPipeline,
        label: &str,
        cam_buf: &wgpu::Buffer,
        spotlight_buf: &wgpu::Buffer,
        pcss_shadow_buf: &wgpu::Buffer,
        pcss_shadow_depth_view: &wgpu::TextureView,
        specular_sphere_view: &wgpu::TextureView,
        specular_sphere_sampler: &wgpu::Sampler,
        fog_buf: &wgpu::Buffer,
        cluster_uniform_buf: &wgpu::Buffer,
        cluster_lights_buf: &wgpu::Buffer,
        cluster_grid_buf: &wgpu::Buffer,
        shadow_atlas_uniform_buf: &wgpu::Buffer,
        shadow_atlas_depth_view: &wgpu::TextureView,
        cluster_light_indices_buf: &wgpu::Buffer,
        screen_shadow_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &geometry_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cam_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: spotlight_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: pcss_shadow_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(pcss_shadow_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(specular_sphere_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(specular_sphere_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: fog_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: cluster_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: cluster_lights_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: cluster_grid_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: shadow_atlas_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(shadow_atlas_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: cluster_light_indices_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: wgpu::BindingResource::TextureView(screen_shadow_view),
                },
            ],
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_fog_bind_group(
        device: &wgpu::Device,
        fog_pipeline: &fog::FogComputePipeline,
        fog_buffer: &wgpu::Buffer,
        camera_buffer: &wgpu::Buffer,
        spotlight_buffer: &wgpu::Buffer,
        depth_view: &wgpu::TextureView,
        hdr_color_view: &wgpu::TextureView,
        fog_color_view: &wgpu::TextureView,
        shadow_depth_view: &wgpu::TextureView,
        fog_noise_view: &wgpu::TextureView,
        fog_noise_sampler: &wgpu::Sampler,
        cluster_uniform_buffer: &wgpu::Buffer,
        cluster_lights_buffer: &wgpu::Buffer,
        cluster_grid_buffer: &wgpu::Buffer,
        cluster_light_indices_buffer: &wgpu::Buffer,
        shadow_atlas_uniform_buffer: &wgpu::Buffer,
        shadow_atlas_depth_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Fog Bind Group"),
            layout: &fog_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: fog_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(hdr_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(fog_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: spotlight_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(shadow_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(fog_noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(fog_noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: cluster_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: cluster_lights_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: cluster_grid_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: cluster_light_indices_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: shadow_atlas_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: wgpu::BindingResource::TextureView(shadow_atlas_depth_view),
                },
            ],
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_compute_bind_groups(
        device: &wgpu::Device,
        fog_pipeline: &fog::FogComputePipeline,
        post_pipeline: &post::PostProcessPipeline,
        fog_buffer: &wgpu::Buffer,
        camera_buffer: &wgpu::Buffer,
        spotlight_buffer: &wgpu::Buffer,
        post_buffer: &wgpu::Buffer,
        depth_view: &wgpu::TextureView,
        hdr_color_view: &wgpu::TextureView,
        fog_color_view: &wgpu::TextureView,
        shadow_depth_view: &wgpu::TextureView,
        fog_noise_view: &wgpu::TextureView,
        fog_noise_sampler: &wgpu::Sampler,
        ldr_output_view: &wgpu::TextureView,
        prev_frame_view: &wgpu::TextureView,
        cluster_uniform_buffer: &wgpu::Buffer,
        cluster_lights_buffer: &wgpu::Buffer,
        cluster_grid_buffer: &wgpu::Buffer,
        cluster_light_indices_buffer: &wgpu::Buffer,
        shadow_atlas_uniform_buffer: &wgpu::Buffer,
        shadow_atlas_depth_view: &wgpu::TextureView,
    ) -> (wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup) {
        let fog_bind_group = Self::create_fog_bind_group(
            device,
            fog_pipeline,
            fog_buffer,
            camera_buffer,
            spotlight_buffer,
            depth_view,
            hdr_color_view,
            fog_color_view,
            shadow_depth_view,
            fog_noise_view,
            fog_noise_sampler,
            cluster_uniform_buffer,
            cluster_lights_buffer,
            cluster_grid_buffer,
            cluster_light_indices_buffer,
            shadow_atlas_uniform_buffer,
            shadow_atlas_depth_view,
        );

        let post_bind_group_fog = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Post Bind Group (With Fog)"),
            layout: &post_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: post_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(fog_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(ldr_output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&post_pipeline.ps2_noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&post_pipeline.ps2_noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(prev_frame_view),
                },
            ],
        });

        let post_bind_group_direct = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Post Bind Group (Direct HDR)"),
            layout: &post_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: post_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(ldr_output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&post_pipeline.ps2_noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&post_pipeline.ps2_noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(prev_frame_view),
                },
            ],
        });

        (fog_bind_group, post_bind_group_fog, post_bind_group_direct)
    }
}
