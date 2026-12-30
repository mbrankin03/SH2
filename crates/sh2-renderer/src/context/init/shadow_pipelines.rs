//! Fog, shadow, and clustered-lighting pipeline bundle for [`super::RenderContext`].

use crate::{fog, light, shadow};

pub(super) struct ShadowAndFogPipelines {
    pub fog_pipeline: fog::FogComputePipeline,
    pub screen_fog_pipeline: fog::ScreenFogPipeline,
    pub fog_particle_pipeline: fog::FogParticlePipeline,
    pub spotlight_shadow_pipeline: fog::SpotlightShadowPipeline,
    pub pcss_shadow_pipeline: shadow::PcssShadowPipeline,
    pub shadow_atlas_pipeline: shadow::ShadowAtlasPipeline,
    pub clustered_light_pipeline: light::ClusteredLightPipeline,
    pub shadow_blur_pipeline: shadow::ShadowBlurPipeline,
    pub stencil_shadow_pipeline: shadow::StencilShadowPipeline,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_shadow_and_fog_pipelines(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    hdr_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    scene_depth_format: wgpu::TextureFormat,
    geometry_bind_group_layout: &wgpu::BindGroupLayout,
    skeletal_bone_bind_group_layout: &wgpu::BindGroupLayout,
    cache: Option<&wgpu::PipelineCache>,
) -> ShadowAndFogPipelines {
    let fog_pipeline = fog::FogComputePipeline::new(device, cache);
    let screen_fog_pipeline = fog::ScreenFogPipeline::new(device, hdr_format, cache);
    let fog_particle_pipeline =
        fog::FogParticlePipeline::new(device, hdr_format, scene_depth_format, cache);
    let spotlight_shadow_pipeline = fog::SpotlightShadowPipeline::new(device, depth_format, cache);
    let pcss_shadow_pipeline = shadow::PcssShadowPipeline::new(
        device,
        depth_format,
        skeletal_bone_bind_group_layout,
        cache,
    );
    let shadow_atlas_pipeline = shadow::ShadowAtlasPipeline::new(
        device,
        depth_format,
        skeletal_bone_bind_group_layout,
        cache,
    );
    let clustered_light_pipeline = light::ClusteredLightPipeline::new(device, cache);
    let shadow_darken_bind_group_layout =
        shadow::StencilShadowPipeline::create_darken_bind_group_layout(device);
    let shadow_blur_pipeline = shadow::ShadowBlurPipeline::new(
        device,
        hdr_format,
        scene_depth_format,
        &shadow_darken_bind_group_layout,
        cache,
    );
    shadow_blur_pipeline.update_uniforms(
        queue,
        (shadow::PS2_DEFAULT_ROOM_SHADOW_COLOR as f32) / 128.0,
    );
    let stencil_shadow_pipeline = shadow::StencilShadowPipeline::new(
        device,
        hdr_format,
        scene_depth_format,
        geometry_bind_group_layout,
        &shadow_blur_pipeline.bind_group_layout,
        shadow_darken_bind_group_layout,
        cache,
    );
    ShadowAndFogPipelines {
        fog_pipeline,
        screen_fog_pipeline,
        fog_particle_pipeline,
        spotlight_shadow_pipeline,
        pcss_shadow_pipeline,
        shadow_atlas_pipeline,
        clustered_light_pipeline,
        shadow_blur_pipeline,
        stencil_shadow_pipeline,
    }
}
