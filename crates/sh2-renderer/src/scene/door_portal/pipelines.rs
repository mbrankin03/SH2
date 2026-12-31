//! Lazy GPU pipelines and uniform buffers for Phase 3 stenciled doorway portal rendering (`SH2-515`).
//!
//! Uses `FrontFace::Ccw` (exact same winding as [`crate::pipeline::GeometryPipeline`]) because
//! rigid `Mat4` portal transforms (`T * R_y(yaw_delta) * T^-1`) have determinant **`+1`**, unlike
//! planar mirror reflections (`det = -1`). Zero pipelines or buffers are built until an active
//! verified portal opening is actually rendered.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::fog::FogUniforms;
use crate::light::SpotlightUniforms;
use crate::pipeline::{
    map_vertex_buffer_layout, primitive_state_for, CameraUniforms, GeometryPipeline,
};
use crate::shadow::{PcssShadowUniforms, StencilShadowPipeline};

const PORTAL_QUAD_WGSL: &str = include_str!("shader.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct PortalQuadVertex {
    pub position: [f32; 3],
}

/// Lazily constructed GPU pipelines, dynamic quad buffers, and uniform buffers for doorway
/// portal rendering (`SH2-515`).
pub(super) struct DoorPortalGpuPipelines {
    pub stencil_mask_pipeline: wgpu::RenderPipeline,
    pub depth_write_pipeline: wgpu::RenderPipeline,
    pub depth_write_msaa4x_pipeline: Option<wgpu::RenderPipeline>,
    pub depth_write_msaa8x_pipeline: Option<wgpu::RenderPipeline>,
    pub opaque_pipeline: wgpu::RenderPipeline,
    pub decal_pipeline: wgpu::RenderPipeline,
    pub transparent_pipeline: wgpu::RenderPipeline,
    pub quad_vertex_buffer: wgpu::Buffer,
    pub quad_index_buffer: wgpu::Buffer,
    pub camera_buffer: wgpu::Buffer,
    pub spotlight_buffer: wgpu::Buffer,
    pub pcss_shadow_buffer: wgpu::Buffer,
    pub fog_buffer: wgpu::Buffer,
}

impl DoorPortalGpuPipelines {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        device: &wgpu::Device,
        geometry_pipeline: &GeometryPipeline,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        msaa4x_supported: bool,
        msaa8x_supported: bool,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let quad_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Door Portal Quad WGSL Shader (SH2-515)"),
            source: wgpu::ShaderSource::Wgsl(PORTAL_QUAD_WGSL.into()),
        });
        let mask_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Door Portal Mask Pipeline Layout (SH2-515)"),
            bind_group_layouts: &[Some(&geometry_pipeline.bind_group_layout)],
            immediate_size: 0,
        });
        let quad_layout = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<PortalQuadVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            }],
        })];

        let stencil_replace = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Always,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: wgpu::StencilOperation::Replace,
        };
        let stencil_mask_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Door Portal Stencil Mask Pipeline (SH2-515)"),
                layout: Some(&mask_layout),
                vertex: wgpu::VertexState {
                    module: &quad_shader,
                    entry_point: Some("vs_quad"),
                    buffers: &quad_layout,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &quad_shader,
                    entry_point: Some("fs_mask"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: StencilShadowPipeline::STENCIL_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: wgpu::StencilState {
                        front: stencil_replace,
                        back: stencil_replace,
                        read_mask: 0xff,
                        write_mask: 0xff,
                    },
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache,
            });

        let build_depth_write = |label: &'static str, sample_count: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&mask_layout),
                vertex: wgpu::VertexState {
                    module: &quad_shader,
                    entry_point: Some("vs_quad"),
                    buffers: &quad_layout,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &quad_shader,
                    entry_point: Some("fs_mask"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState {
                        constant: -2,
                        slope_scale: -2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache,
            })
        };

        let depth_write_pipeline =
            build_depth_write("Door Portal Depth-Prime Pipeline (SH2-515)", 1);
        let depth_write_msaa4x_pipeline = msaa4x_supported
            .then(|| build_depth_write("Door Portal 4x MSAA Depth-Prime Pipeline (SH2-515)", 4));
        let depth_write_msaa8x_pipeline = msaa8x_supported
            .then(|| build_depth_write("Door Portal 8x MSAA Depth-Prime Pipeline (SH2-515)", 8));

        let geo_src = format!(
            "{}\n{}\n{}\n{}\n{}",
            crate::shadow::WGSL_PCSS_FUNCTIONS,
            crate::shadow::WGSL_SHADOW_ATLAS_FUNCTIONS,
            crate::light::WGSL_CLUSTERED_LIGHT_FUNCTIONS,
            GeometryPipeline::WGSL_PBR_WORLD_FUNCTIONS,
            GeometryPipeline::WGSL_SHADER
        );
        let geo_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Door Portal Geometry Shader (SH2-515)"),
            source: wgpu::ShaderSource::Wgsl(geo_src.into()),
        });
        let geo_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Door Portal Geometry Pipeline Layout (SH2-515)"),
            bind_group_layouts: &[
                Some(&geometry_pipeline.bind_group_layout),
                Some(&geometry_pipeline.texture_bind_group_layout),
            ],
            immediate_size: 0,
        });
        let vertex_buffer_layout = map_vertex_buffer_layout();
        let opaque_state =
            crate::pipeline::map_batch_render_state(sh2_assets::formats::map::BatchGroup::Opaque);
        let decal_state =
            crate::pipeline::map_batch_render_state(sh2_assets::formats::map::BatchGroup::Decal);
        let transparent_state = crate::pipeline::map_batch_render_state(
            sh2_assets::formats::map::BatchGroup::Transparent,
        );
        let primitive = primitive_state_for(opaque_state);

        let stencil_equal_keep = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Equal,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: wgpu::StencilOperation::Keep,
        };
        let portal_stencil = wgpu::StencilState {
            front: stencil_equal_keep,
            back: stencil_equal_keep,
            read_mask: 0xff,
            write_mask: 0x00,
        };

        let make_geo = |label: &'static str,
                        entry: &'static str,
                        blend: wgpu::BlendState,
                        depth_write_enabled: bool,
                        bias: wgpu::DepthBiasState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&geo_layout),
                vertex: wgpu::VertexState {
                    module: &geo_shader,
                    entry_point: Some("vs_main"),
                    buffers: &vertex_buffer_layout,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &geo_shader,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive,
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: StencilShadowPipeline::STENCIL_FORMAT,
                    depth_write_enabled: Some(depth_write_enabled),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: portal_stencil.clone(),
                    bias,
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache,
            })
        };

        let opaque_pipeline = make_geo(
            "Door Portal Opaque Pipeline (SH2-515)",
            "fs_opaque",
            wgpu::BlendState::REPLACE,
            true,
            wgpu::DepthBiasState::default(),
        );
        let decal_pipeline = make_geo(
            "Door Portal Decal Pipeline (SH2-515)",
            "fs_main",
            wgpu::BlendState::ALPHA_BLENDING,
            decal_state.depth_write_enabled,
            decal_state.depth_bias,
        );
        let transparent_pipeline = make_geo(
            "Door Portal Transparent Pipeline (SH2-515)",
            "fs_main",
            wgpu::BlendState::ALPHA_BLENDING,
            transparent_state.depth_write_enabled,
            transparent_state.depth_bias,
        );

        let default_quad = [PortalQuadVertex { position: [0.0; 3] }; 4];
        let quad_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Door Portal Quad Vertex Buffer (SH2-515)"),
            contents: bytemuck::cast_slice(&default_quad),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let quad_indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
        let quad_index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Door Portal Quad Index Buffer (SH2-515)"),
            contents: bytemuck::cast_slice(&quad_indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Door Portal Camera Uniform Buffer (SH2-515)"),
            contents: bytemuck::bytes_of(&CameraUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let spotlight_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Door Portal Spotlight Uniform Buffer (SH2-515)"),
            contents: bytemuck::bytes_of(&SpotlightUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let pcss_shadow_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Door Portal PCSS Uniform Buffer (SH2-515)"),
            contents: bytemuck::bytes_of(&PcssShadowUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let fog_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Door Portal Fog Uniform Buffer (SH2-515)"),
            contents: bytemuck::bytes_of(&FogUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            stencil_mask_pipeline,
            depth_write_pipeline,
            depth_write_msaa4x_pipeline,
            depth_write_msaa8x_pipeline,
            opaque_pipeline,
            decal_pipeline,
            transparent_pipeline,
            quad_vertex_buffer,
            quad_index_buffer,
            camera_buffer,
            spotlight_buffer,
            pcss_shadow_buffer,
            fog_buffer,
        }
    }

    #[inline]
    pub(super) fn depth_write_msaa_pipeline(
        &self,
        sample_count: u32,
    ) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => self.depth_write_msaa4x_pipeline.as_ref(),
            8 => self.depth_write_msaa8x_pipeline.as_ref(),
            _ => None,
        }
    }
}
