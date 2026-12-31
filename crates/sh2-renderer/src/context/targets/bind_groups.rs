//! Geometry, Fog, and Post-Processing bind group constructors for [`RenderContext`]
//! (`SH2-295`, `SH2-504`).

use crate::{fog, pipeline, post};

use super::RenderContext;

impl RenderContext {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_geometry_bind_group_with_views(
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
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: spotlight_buf,
                        offset: 0,
                        size: std::num::NonZeroU64::new(std::mem::size_of::<
                            crate::light::SpotlightUniforms,
                        >() as u64),
                    }),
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
    pub(crate) fn create_fog_bind_group(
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

    /// Creates a [`post::PostProcessPipeline`] bind group sampling `src_color_view` (`SH2-504`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_post_bind_group(
        device: &wgpu::Device,
        post_pipeline: &post::PostProcessPipeline,
        label: &str,
        post_buffer: &wgpu::Buffer,
        src_color_view: &wgpu::TextureView,
        ldr_output_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        camera_buffer: &wgpu::Buffer,
        prev_frame_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &post_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: post_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src_color_view),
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
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_compute_bind_groups(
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

        let post_bind_group_fog = Self::create_post_bind_group(
            device,
            post_pipeline,
            "Post Bind Group (With Fog)",
            post_buffer,
            fog_color_view,
            ldr_output_view,
            depth_view,
            camera_buffer,
            prev_frame_view,
        );

        let post_bind_group_direct = Self::create_post_bind_group(
            device,
            post_pipeline,
            "Post Bind Group (Direct HDR)",
            post_buffer,
            hdr_color_view,
            ldr_output_view,
            depth_view,
            camera_buffer,
            prev_frame_view,
        );

        (fog_bind_group, post_bind_group_fog, post_bind_group_direct)
    }
}
