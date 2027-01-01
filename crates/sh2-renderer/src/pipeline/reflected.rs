//! Reflected geometry pipelines for stenciled planar mirrors (`SH2-101`, `SH2-397`) and planar
//! water reflections (`SH2-80`, `SH2-168`).

use super::state::MapBatchRenderState;

/// Bundle of reflected static-map pipelines constructed alongside [`super::GeometryPipeline`].
pub(super) struct ReflectedGeometryPipelines {
    pub mirror_reflected_pipeline: wgpu::RenderPipeline,
    pub mirror_decal_pipeline: wgpu::RenderPipeline,
    pub mirror_transparent_pipeline: wgpu::RenderPipeline,
    pub water_reflected_pipeline: wgpu::RenderPipeline,
}

/// Builds the stenciled planar mirror (`Opaque`, `Decal`, `Transparent`) and planar water
/// (`Opaque`) reflected geometry pipelines with `FrontFace::Cw` winding for negative-determinant
/// reflection matrices.
#[allow(clippy::too_many_arguments)]
pub(super) fn create_reflected_geometry_pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    vertex_buffer_layout: &[Option<wgpu::VertexBufferLayout<'_>>],
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    primitive_state: wgpu::PrimitiveState,
    decal_state: MapBatchRenderState,
    transparent_state: MapBatchRenderState,
    cache: Option<&wgpu::PipelineCache>,
) -> ReflectedGeometryPipelines {
    let stencil_equal_keep = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    let mirror_stencil = wgpu::StencilState {
        front: stencil_equal_keep,
        back: stencil_equal_keep,
        read_mask: 0xff,
        write_mask: 0x00,
    };
    let mut mirror_primitive = primitive_state;
    mirror_primitive.front_face = wgpu::FrontFace::Cw;

    let make_mirror = |label: &'static str,
                       entry_point: &'static str,
                       blend: wgpu::BlendState,
                       depth_write_enabled: bool,
                       bias: wgpu::DepthBiasState| {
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
            primitive: mirror_primitive,
            depth_stencil: Some(wgpu::DepthStencilState {
                format: crate::shadow::StencilShadowPipeline::STENCIL_FORMAT,
                depth_write_enabled: Some(depth_write_enabled),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: mirror_stencil.clone(),
                bias,
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        })
    };

    let mirror_reflected_pipeline = make_mirror(
        "Geometry Stenciled Mirror Reflected Opaque Pipeline",
        "fs_opaque",
        wgpu::BlendState::REPLACE,
        true,
        wgpu::DepthBiasState::default(),
    );
    let mirror_decal_pipeline = make_mirror(
        "Geometry Stenciled Mirror Reflected Decal Pipeline",
        "fs_main",
        wgpu::BlendState::ALPHA_BLENDING,
        decal_state.depth_write_enabled,
        decal_state.depth_bias,
    );
    let mirror_transparent_pipeline = make_mirror(
        "Geometry Stenciled Mirror Reflected Transparent Pipeline",
        "fs_main",
        wgpu::BlendState::ALPHA_BLENDING,
        transparent_state.depth_write_enabled,
        transparent_state.depth_bias,
    );

    let water_reflected_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Geometry Planar Water Reflected Pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: vertex_buffer_layout,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_opaque"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: mirror_primitive,
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache,
    });

    ReflectedGeometryPipelines {
        mirror_reflected_pipeline,
        mirror_decal_pipeline,
        mirror_transparent_pipeline,
        water_reflected_pipeline,
    }
}
