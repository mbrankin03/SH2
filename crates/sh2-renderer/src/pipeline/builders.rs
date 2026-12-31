//! Vertex buffer layout and forward (non-reflected) `.map` render pipeline builders for
//! [`super::GeometryPipeline`].

use super::state::MapBatchRenderState;

/// Vertex attributes matching `sh2_assets::formats::map::MapVertex`.
pub(super) const MAP_VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 5] = [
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

/// Returns the vertex buffer layout descriptor for `sh2_assets::formats::map::MapVertex`.
pub(crate) fn map_vertex_buffer_layout() -> [Option<wgpu::VertexBufferLayout<'static>>; 1] {
    [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<sh2_assets::formats::map::MapVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &MAP_VERTEX_ATTRIBUTES,
    })]
}

/// Converts a verified [`MapBatchRenderState`] into its `wgpu::PrimitiveState`.
pub(crate) fn primitive_state_for(state: MapBatchRenderState) -> wgpu::PrimitiveState {
    wgpu::PrimitiveState {
        topology: wgpu::PrimitiveTopology::TriangleList,
        strip_index_format: None,
        front_face: state.front_face,
        cull_mode: state.cull_mode,
        polygon_mode: wgpu::PolygonMode::Fill,
        unclipped_depth: false,
        conservative: false,
    }
}

/// Bundle of forward (non-reflected) static-map render pipelines built for
/// [`super::GeometryPipeline`].
pub(super) struct ForwardGeometryPipelines {
    pub pipeline: wgpu::RenderPipeline,
    pub decal_pipeline: wgpu::RenderPipeline,
    pub decal_fogged_pipeline: wgpu::RenderPipeline,
    pub transparent_pipeline: wgpu::RenderPipeline,
    pub transparent_fogged_pipeline: wgpu::RenderPipeline,
}

/// Builds the opaque/cutout, decal, post-fog decal, transparent, and post-fog transparent
/// forward geometry pipelines with Reverse-Z (`GreaterEqual`) depth testing.
#[allow(clippy::too_many_arguments)]
pub(super) fn create_forward_geometry_pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    vertex_buffer_layout: &[Option<wgpu::VertexBufferLayout<'_>>],
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    opaque_state: MapBatchRenderState,
    decal_state: MapBatchRenderState,
    transparent_state: MapBatchRenderState,
    primitive_state: wgpu::PrimitiveState,
    cache: Option<&wgpu::PipelineCache>,
) -> ForwardGeometryPipelines {
    let blend_for = |state: MapBatchRenderState| {
        if state.alpha_blending {
            wgpu::BlendState::ALPHA_BLENDING
        } else {
            wgpu::BlendState::REPLACE
        }
    };

    let make_pipeline = |label: &'static str,
                         entry_point: &'static str,
                         blend: wgpu::BlendState,
                         primitive: wgpu::PrimitiveState,
                         state: MapBatchRenderState| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: vertex_buffer_layout,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(entry_point),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive,
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(state.depth_write_enabled),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: state.depth_bias,
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        })
    };

    let pipeline = make_pipeline(
        "Geometry Opaque & Cutout Render Pipeline",
        "fs_opaque",
        blend_for(opaque_state),
        primitive_state_for(opaque_state),
        opaque_state,
    );
    let decal_pipeline = make_pipeline(
        "Geometry Coplanar Decal Render Pipeline",
        "fs_main",
        blend_for(decal_state),
        primitive_state_for(decal_state),
        decal_state,
    );
    let decal_fogged_pipeline = make_pipeline(
        "Geometry Coplanar Decal Post-Fog Render Pipeline",
        "fs_transparent_fogged",
        blend_for(decal_state),
        primitive_state_for(decal_state),
        decal_state,
    );
    let transparent_pipeline = make_pipeline(
        "Geometry Transparent Render Pipeline",
        "fs_main",
        blend_for(transparent_state),
        primitive_state_for(transparent_state),
        transparent_state,
    );
    let transparent_fogged_pipeline = make_pipeline(
        "Geometry Transparent Post-Depth-Fog Pipeline",
        "fs_transparent_fogged",
        wgpu::BlendState::ALPHA_BLENDING,
        primitive_state,
        transparent_state,
    );

    ForwardGeometryPipelines {
        pipeline,
        decal_pipeline,
        decal_fogged_pipeline,
        transparent_pipeline,
        transparent_fogged_pipeline,
    }
}
