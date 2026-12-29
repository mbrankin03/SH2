//! Geometry rendering pipeline for level meshes (.map) with Depth32Float & HDR (Rgba16Float).

mod debug_line;
mod msaa;
mod reflected;
mod state;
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
        Self::new_with_msaa(device, color_format, depth_format, false, false)
    }

    /// Creates the level geometry pipelines, optionally building 4x/8x MSAA + Alpha-to-Coverage
    /// opaque pipelines when supported by the active adapter (`SH2-433`).
    pub fn new_with_msaa(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        msaa4x_supported: bool,
        msaa8x_supported: bool,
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

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Geometry Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 7: Clustered Forward+ ClusterGridUniforms (SH2-11)
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 8: Clustered Forward+ GpuClusterLight storage array (SH2-11)
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 9: Clustered Forward+ ClusterGridCellGpu storage array (SH2-11)
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 10: Multi-Light ShadowAtlasUniforms (SH2-11)
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 11: Multi-Light 4096x4096 Shadow Atlas depth texture (SH2-11)
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // 12: Clustered Forward+ light index list storage array (SH2-11)
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 13: Pass 1.5/1.5b screen-space shadow darkening factor (`SH2-442`)
                wgpu::BindGroupLayoutEntry {
                    binding: 13,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Geometry Diffuse Texture Bind Group Layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Geometry Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout, &texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let vertex_attributes = [
            // position
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            // normal
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            // uv
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x2,
            },
            // color
            wgpu::VertexAttribute {
                offset: 32,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x4,
            },
            // shader_mode (`MapMaterial.mode & 0xff`)
            wgpu::VertexAttribute {
                offset: 48,
                shader_location: 4,
                format: wgpu::VertexFormat::Uint32,
            },
        ];

        let vertex_buffer_layout = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<sh2_assets::formats::map::MapVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &vertex_attributes,
        }];

        let opaque_state = map_batch_render_state(sh2_assets::formats::map::BatchGroup::Opaque);
        let decal_state = map_batch_render_state(sh2_assets::formats::map::BatchGroup::Decal);
        let transparent_state =
            map_batch_render_state(sh2_assets::formats::map::BatchGroup::Transparent);

        let primitive_for = |state: MapBatchRenderState| wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: state.front_face,
            cull_mode: state.cull_mode,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        };
        let blend_for = |state: MapBatchRenderState| {
            if state.alpha_blending {
                wgpu::BlendState::ALPHA_BLENDING
            } else {
                wgpu::BlendState::REPLACE
            }
        };

        // Hardware backface culling matching `sh2pc.exe` `D3DRS_CULLMODE (0x16) = 2 (D3DCULL_CW)`
        // inherited by `FUN_005b4cc0` (`0x005b4cc0`) and restored for decals (`0x005b1694`).
        let primitive_state = primitive_for(opaque_state);

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Geometry Opaque & Cutout Render Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &vertex_buffer_layout,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_opaque"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(blend_for(opaque_state)),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: primitive_for(opaque_state),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: opaque_state.depth_write_enabled,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: wgpu::StencilState::default(),
                bias: opaque_state.depth_bias,
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let decal_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Geometry Coplanar Decal Render Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &vertex_buffer_layout,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(blend_for(decal_state)),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: primitive_for(decal_state),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: decal_state.depth_write_enabled,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: wgpu::StencilState::default(),
                bias: decal_state.depth_bias,
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let decal_fogged_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Geometry Coplanar Decal Post-Fog Render Pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &vertex_buffer_layout,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_transparent_fogged"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(blend_for(decal_state)),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: primitive_for(decal_state),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: decal_state.depth_write_enabled,
                    depth_compare: wgpu::CompareFunction::GreaterEqual,
                    stencil: wgpu::StencilState::default(),
                    bias: decal_state.depth_bias,
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        let transparent_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Geometry Transparent Render Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &vertex_buffer_layout,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(blend_for(transparent_state)),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: primitive_for(transparent_state),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: transparent_state.depth_write_enabled,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: wgpu::StencilState::default(),
                bias: transparent_state.depth_bias,
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let transparent_fogged_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Geometry Transparent Post-Depth-Fog Pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &vertex_buffer_layout,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_transparent_fogged"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: primitive_state,
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: transparent_state.depth_write_enabled,
                    depth_compare: wgpu::CompareFunction::GreaterEqual,
                    stencil: wgpu::StencilState::default(),
                    bias: transparent_state.depth_bias,
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        let pipeline_msaa4x_a2c = msaa4x_supported.then(|| {
            msaa::create_opaque_msaa_a2c_pipeline(
                device,
                &pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                opaque_state,
                4,
            )
        });
        let pipeline_msaa8x_a2c = msaa8x_supported.then(|| {
            msaa::create_opaque_msaa_a2c_pipeline(
                device,
                &pipeline_layout,
                &shader,
                &vertex_buffer_layout,
                color_format,
                depth_format,
                opaque_state,
                8,
            )
        });

        let reflected = reflected::create_reflected_geometry_pipelines(
            device,
            &pipeline_layout,
            &shader,
            &vertex_buffer_layout,
            color_format,
            depth_format,
            primitive_state,
            decal_state,
            transparent_state,
        );

        Self {
            pipeline,
            pipeline_msaa4x_a2c,
            pipeline_msaa8x_a2c,
            mirror_reflected_pipeline: reflected.mirror_reflected_pipeline,
            mirror_decal_pipeline: reflected.mirror_decal_pipeline,
            mirror_transparent_pipeline: reflected.mirror_transparent_pipeline,
            water_reflected_pipeline: reflected.water_reflected_pipeline,
            decal_pipeline,
            decal_fogged_pipeline,
            transparent_pipeline,
            transparent_fogged_pipeline,
            bind_group_layout,
            texture_bind_group_layout,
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
