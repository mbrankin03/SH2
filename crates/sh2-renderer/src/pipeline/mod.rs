//! Geometry rendering pipeline for level meshes (.map) with Depth32Float & HDR (Rgba16Float).

mod builders;
mod debug_line;
mod layouts;
mod msaa;
mod msaa_fog_resolve;
mod reflected;
mod state;
pub(crate) use builders::{map_vertex_buffer_layout, primitive_state_for};
pub use debug_line::DebugLinePipeline;
pub use msaa::{supports_msaa4x, supports_msaa8x, MsaaResolvePipeline, MsaaTargetResources};
pub use state::{
    map_batch_render_state, CameraUniforms, MapBatchRenderState, MAP_ALPHA_TEST_THRESHOLD,
};

pub struct GeometryPipeline {
    /// Primary opaque + alpha-cutout level geometry pipeline (`depth_write_enabled: true`).
    pub pipeline: wgpu::RenderPipeline,
    /// Opt-in 4x MSAA + Alpha-to-Coverage opaque & alpha-cutout level geometry pipeline (`SH2-433`).
    pub pipeline_msaa4x_a2c: Option<wgpu::RenderPipeline>,
    /// Opt-in 8x MSAA + Alpha-to-Coverage opaque & alpha-cutout level geometry pipeline (`SH2-433`).
    pub pipeline_msaa8x_a2c: Option<wgpu::RenderPipeline>,
    /// Opt-in 4x MSAA coplanar decal pipeline drawn before per-sample depth-fog resolve (`SH2-529`).
    pub decal_msaa4x_pipeline: Option<wgpu::RenderPipeline>,
    /// Opt-in 8x MSAA coplanar decal pipeline drawn before per-sample depth-fog resolve (`SH2-529`).
    pub decal_msaa8x_pipeline: Option<wgpu::RenderPipeline>,
    /// Opt-in 4x MSAA semi-transparent pipeline drawn before per-sample depth-fog resolve (`SH2-529`).
    pub transparent_msaa4x_pipeline: Option<wgpu::RenderPipeline>,
    /// Opt-in 8x MSAA semi-transparent pipeline drawn before per-sample depth-fog resolve (`SH2-529`).
    pub transparent_msaa8x_pipeline: Option<wgpu::RenderPipeline>,
    /// Stenciled planar mirror reflected opaque pipeline (`FrontFace::Cw`, `Depth24PlusStencil8`, `stencil == 1`).
    pub mirror_reflected_pipeline: wgpu::RenderPipeline,
    /// Stenciled planar mirror reflected coplanar decal pipeline (`FrontFace::Cw`, `Depth24PlusStencil8`, `stencil == 1`, `SH2-397`).
    pub mirror_decal_pipeline: wgpu::RenderPipeline,
    /// Stenciled planar mirror reflected semi-transparent pipeline (`FrontFace::Cw`, `Depth24PlusStencil8`, `stencil == 1`, `SH2-397`).
    pub mirror_transparent_pipeline: wgpu::RenderPipeline,
    /// Planar water reflection opaque pipeline (`FrontFace::Cw`, `Depth32Float`, no stencil) for
    /// negative-determinant `mirrored_reflection_view_proj` (`SH2-80` / `SH2-168`).
    pub water_reflected_pipeline: wgpu::RenderPipeline,
    /// Coplanar decal pipeline (`ALPHA_BLENDING`, `depth_write_enabled: true`, constant positive Reverse-Z depth bias).
    pub decal_pipeline: wgpu::RenderPipeline,
    /// Post-depth-fog coplanar decal / chain-link fence pipeline (`fs_transparent_fogged`, `Decal`
    /// depth bias `+32` in Reverse-Z) drawn onto `fog_color_view` after `FogComputePipeline` so semi-transparent
    /// `BatchGroup::Decal` fences (`cb64` `batch[8]/[11]`) and foliage composite over already-fogged
    /// opaque backgrounds (`SH2-229`).
    pub decal_fogged_pipeline: wgpu::RenderPipeline,
    /// Semi-transparent glass/water/foliage/road-seam pipeline (`ALPHA_BLENDING`, `depth_write_enabled: true`).
    pub transparent_pipeline: wgpu::RenderPipeline,
    /// Post-depth-fog semi-transparent pipeline (`fs_transparent_fogged`) drawn onto `fog_color_view`
    /// after `FogComputePipeline` so background geometry behind fences/foliage is already fogged (`SH2-229`).
    pub transparent_fogged_pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub texture_bind_group_layout: wgpu::BindGroupLayout,
}

impl GeometryPipeline {
    pub const WGSL_PBR_WORLD_FUNCTIONS: &'static str = include_str!("pbr_world.wgsl");
    pub const WGSL_SHADER: &'static str = include_str!("geometry.wgsl");

    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        Self::new_with_msaa(device, color_format, depth_format, false, false, None)
    }

    /// Creates the level geometry pipelines, optionally building 4x/8x MSAA + Alpha-to-Coverage
    /// opaque pipelines when supported by the active adapter (`SH2-433`).
    pub fn new_with_msaa(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        msaa4x_supported: bool,
        msaa8x_supported: bool,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader_src = format!(
            "{}\n{}\n{}\n{}\n{}",
            crate::shadow::WGSL_PCSS_FUNCTIONS,
            crate::shadow::WGSL_SHADOW_ATLAS_FUNCTIONS,
            crate::light::WGSL_CLUSTERED_LIGHT_FUNCTIONS,
            Self::WGSL_PBR_WORLD_FUNCTIONS,
            Self::WGSL_SHADER
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Geometry Shader Module"),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        let layout_bundle = layouts::create_geometry_layouts(device);
        let pipeline_layout = &layout_bundle.pipeline_layout;
        let vertex_buffer_layout = builders::map_vertex_buffer_layout();

        let opaque_state = map_batch_render_state(sh2_assets::formats::map::BatchGroup::Opaque);
        let decal_state = map_batch_render_state(sh2_assets::formats::map::BatchGroup::Decal);
        let transparent_state =
            map_batch_render_state(sh2_assets::formats::map::BatchGroup::Transparent);

        // Hardware backface culling matching `sh2pc.exe` `D3DRS_CULLMODE (0x16) = 2 (D3DCULL_CW)`
        // inherited by `FUN_005b4cc0` (`0x005b4cc0`) and restored for decals (`0x005b1694`).
        let primitive_state = builders::primitive_state_for(opaque_state);

        let forward = builders::create_forward_geometry_pipelines(
            device,
            pipeline_layout,
            &shader,
            &vertex_buffer_layout,
            color_format,
            depth_format,
            opaque_state,
            decal_state,
            transparent_state,
            primitive_state,
            cache,
        );

        let pipeline_msaa4x_a2c = msaa4x_supported.then(|| {
            msaa::create_opaque_msaa_a2c_pipeline(
                device,
                pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                opaque_state,
                4,
                cache,
            )
        });
        let pipeline_msaa8x_a2c = msaa8x_supported.then(|| {
            msaa::create_opaque_msaa_a2c_pipeline(
                device,
                pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                opaque_state,
                8,
                cache,
            )
        });
        let decal_msaa4x_pipeline = msaa4x_supported.then(|| {
            msaa_fog_resolve::create_blended_msaa_pipeline(
                device,
                pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                decal_state,
                4,
                "Decal",
                cache,
            )
        });
        let decal_msaa8x_pipeline = msaa8x_supported.then(|| {
            msaa_fog_resolve::create_blended_msaa_pipeline(
                device,
                pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                decal_state,
                8,
                "Decal",
                cache,
            )
        });
        let transparent_msaa4x_pipeline = msaa4x_supported.then(|| {
            msaa_fog_resolve::create_blended_msaa_pipeline(
                device,
                pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                transparent_state,
                4,
                "Transparent",
                cache,
            )
        });
        let transparent_msaa8x_pipeline = msaa8x_supported.then(|| {
            msaa_fog_resolve::create_blended_msaa_pipeline(
                device,
                pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                transparent_state,
                8,
                "Transparent",
                cache,
            )
        });

        let reflected = reflected::create_reflected_geometry_pipelines(
            device,
            pipeline_layout,
            &shader,
            &vertex_buffer_layout,
            color_format,
            depth_format,
            primitive_state,
            decal_state,
            transparent_state,
            cache,
        );

        Self {
            pipeline: forward.pipeline,
            pipeline_msaa4x_a2c,
            pipeline_msaa8x_a2c,
            decal_msaa4x_pipeline,
            decal_msaa8x_pipeline,
            transparent_msaa4x_pipeline,
            transparent_msaa8x_pipeline,
            mirror_reflected_pipeline: reflected.mirror_reflected_pipeline,
            mirror_decal_pipeline: reflected.mirror_decal_pipeline,
            mirror_transparent_pipeline: reflected.mirror_transparent_pipeline,
            water_reflected_pipeline: reflected.water_reflected_pipeline,
            decal_pipeline: forward.decal_pipeline,
            decal_fogged_pipeline: forward.decal_fogged_pipeline,
            transparent_pipeline: forward.transparent_pipeline,
            transparent_fogged_pipeline: forward.transparent_fogged_pipeline,
            bind_group_layout: layout_bundle.bind_group_layout,
            texture_bind_group_layout: layout_bundle.texture_bind_group_layout,
        }
    }

    /// Returns the opaque MSAA + Alpha-to-Coverage pipeline matching `sample_count` (`4` or `8`).
    #[inline]
    #[must_use]
    pub fn opaque_msaa_a2c_pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => self.pipeline_msaa4x_a2c.as_ref(),
            8 => self.pipeline_msaa8x_a2c.as_ref(),
            _ => None,
        }
    }

    /// Returns the coplanar decal MSAA pipeline matching `sample_count` (`4` or `8`, `SH2-529`).
    #[inline]
    #[must_use]
    pub fn decal_msaa_pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => self.decal_msaa4x_pipeline.as_ref(),
            8 => self.decal_msaa8x_pipeline.as_ref(),
            _ => None,
        }
    }

    /// Returns the semi-transparent MSAA pipeline matching `sample_count` (`4` or `8`, `SH2-529`).
    #[inline]
    #[must_use]
    pub fn transparent_msaa_pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => self.transparent_msaa4x_pipeline.as_ref(),
            8 => self.transparent_msaa8x_pipeline.as_ref(),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "pbr_world_tests.rs"]
mod pbr_world_tests;

#[cfg(test)]
mod tests {
    use super::GeometryPipeline;

    #[test]
    fn map_shader_uses_slus_draw_env_base_ambient_002ad900() {
        let src = GeometryPipeline::WGSL_SHADER;
        assert!(src.contains("vec3<f32>(0.045, 0.045, 0.045)"));
        assert!(src.contains("vec3<f32>(0.18, 0.18, 0.18)"));
        assert!(src.contains("(aux_parallel_diffuse + point_diffuse) * 0.25"));
        assert!(!src.contains("0.07, 0.075, 0.085"));
        assert!(!src.contains("0.18, 0.19, 0.21"));
    }

    #[test]
    fn sh2_429_map_shader_scales_pbr_spec_omits_abyss_bypass_and_shifts_modern_fog() {
        let src = GeometryPipeline::WGSL_SHADER;
        assert!(
            src.contains("pbr_spec = spotlight.color_outer.xyz * (primary_bg_scale * spec_primary"),
            "pbr_spec must be scaled by primary_bg_scale (0.5/0.25) matching VS[5..8] diffuse scaling"
        );
        assert!(
            !src.contains("0x200u"),
            "synthetic cc74..cc77 abyss floor flat-fog bypass must be removed"
        );
        assert!(
            src.contains("modern_fog_params: vec4<f32>")
                && src.contains("+ max(0.0, fog.modern_fog_params.x)"),
            "fs_transparent_fogged must align with 240-byte FogUniforms and apply unwarped modern fog shift"
        );
    }
}
