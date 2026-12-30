//! Water and particle/mirror pipeline bundle for [`super::RenderContext`].

use crate::{effects, mirror, water};

pub(super) struct WaterPipelines {
    pub water_utility_textures: water::WaterUtilityTextures,
    pub water_pipeline: water::LakeWaterPipeline,
    pub forest_water_pipeline: water::ForestPondWaterPipeline,
    pub toluca_water_pipeline: water::ForestPondWaterPipeline,
    pub indoor_water_pipeline: water::IndoorWaterPipeline,
    pub mirror_pipeline: mirror::PlanarMirrorPipeline,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_water_and_mirror_pipelines(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    hdr_format: wgpu::TextureFormat,
    scene_depth_format: wgpu::TextureFormat,
    dummy_hdr_color_view: &wgpu::TextureView,
    depth_sample_view: &wgpu::TextureView,
    geometry_bind_group_layout: &wgpu::BindGroupLayout,
    msaa4x_supported: bool,
    msaa8x_supported: bool,
    cache: Option<&wgpu::PipelineCache>,
) -> WaterPipelines {
    let water_utility_textures = water::WaterUtilityTextures::new(device, queue);
    let water_pipeline = water::LakeWaterPipeline::new(
        device,
        hdr_format,
        scene_depth_format,
        dummy_hdr_color_view,
        depth_sample_view,
        &water_utility_textures,
        cache,
    );
    let forest_water_pipeline = water::ForestPondWaterPipeline::new(
        device,
        hdr_format,
        scene_depth_format,
        &water_pipeline.reflection_view,
        dummy_hdr_color_view,
        depth_sample_view,
        &water_utility_textures,
        cache,
    );
    let toluca_water_pipeline = water::ForestPondWaterPipeline::new_with_grid(
        device,
        hdr_format,
        scene_depth_format,
        &water_pipeline.reflection_view,
        dummy_hdr_color_view,
        depth_sample_view,
        &water_utility_textures,
        sh2_core::effects::LAKE_WATER_GRID_NX,
        sh2_core::effects::LAKE_WATER_GRID_NZ,
        cache,
    );
    let indoor_water_pipeline = water::IndoorWaterPipeline::new(
        device,
        queue,
        hdr_format,
        scene_depth_format,
        dummy_hdr_color_view,
        depth_sample_view,
        &water_utility_textures,
        cache,
    );
    let mirror_pipeline = mirror::PlanarMirrorPipeline::new_with_msaa(
        device,
        queue,
        hdr_format,
        scene_depth_format,
        geometry_bind_group_layout,
        msaa4x_supported,
        msaa8x_supported,
        cache,
    );
    WaterPipelines {
        water_utility_textures,
        water_pipeline,
        forest_water_pipeline,
        toluca_water_pipeline,
        indoor_water_pipeline,
        mirror_pipeline,
    }
}

pub(super) struct FxPipelines {
    pub lens_flare_pipeline: effects::LensFlarePipeline,
    pub spray_mist_pipeline: effects::SprayMistPipeline,
    pub dust_pipeline: effects::DustParticlePipeline,
    pub billboard_fx_pipeline: effects::BillboardFxPipeline,
    pub rain_pipeline: effects::RainParticlePipeline,
    pub blood_pipeline: effects::BloodEffectPipeline,
}

pub(super) fn create_fx_pipelines(
    device: &wgpu::Device,
    hdr_format: wgpu::TextureFormat,
    scene_depth_format: wgpu::TextureFormat,
    cache: Option<&wgpu::PipelineCache>,
) -> FxPipelines {
    FxPipelines {
        lens_flare_pipeline: effects::LensFlarePipeline::new(device, hdr_format, cache),
        spray_mist_pipeline: effects::SprayMistPipeline::new(
            device,
            hdr_format,
            scene_depth_format,
            cache,
        ),
        dust_pipeline: effects::DustParticlePipeline::new(
            device,
            hdr_format,
            scene_depth_format,
            cache,
        ),
        billboard_fx_pipeline: effects::BillboardFxPipeline::new(
            device,
            hdr_format,
            scene_depth_format,
            cache,
        ),
        rain_pipeline: effects::RainParticlePipeline::new(
            device,
            hdr_format,
            scene_depth_format,
            cache,
        ),
        blood_pipeline: effects::BloodEffectPipeline::new(
            device,
            hdr_format,
            scene_depth_format,
            cache,
        ),
    }
}
