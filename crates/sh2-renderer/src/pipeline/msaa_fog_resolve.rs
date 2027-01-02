//! Per-sample `ClassicPs2` depth-fog + Reverse-Z depth resolve pipelines for opt-in 4x/8x MSAA
//! (`SH2-529`).
//!
//! Strictly inactive when `sample_count == 1` (Vanilla PS2 / SH2:EE / SMAA).

/// WGSL source for [`MsaaFogResolvePipelines`] (`SH2-529`).
pub(crate) const MSAA_FOG_RESOLVE_WGSL: &str = include_str!("msaa_fog_resolve.wgsl");

/// Fullscreen 4x/8x MSAA per-sample depth-fog + Reverse-Z depth resolve pipelines (`SH2-529`).
pub(crate) struct MsaaFogResolvePipelines {
    /// 4x MSAA per-sample depth-fog color + nearest depth resolve pipeline.
    pub pipeline_4x: wgpu::RenderPipeline,
    /// 8x MSAA per-sample depth-fog color + nearest depth resolve pipeline (when supported).
    pub pipeline_8x: Option<wgpu::RenderPipeline>,
    /// Bind group layout: `(0: msaa_color, 1: msaa_depth, 2: fog, 3: camera, 4: spotlight)`.
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl MsaaFogResolvePipelines {
    /// Creates the 4x (and optional 8x) MSAA per-sample depth-fog resolve pipelines.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        msaa8x_supported: bool,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("MSAA Per-Sample Depth-Fog + Depth Resolve Shader (SH2-529)"),
            source: wgpu::ShaderSource::Wgsl(MSAA_FOG_RESOLVE_WGSL.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("MSAA Per-Sample Depth-Fog Resolve Bind Group Layout (SH2-529)"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: true,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: true,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("MSAA Per-Sample Depth-Fog Resolve Pipeline Layout (SH2-529)"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let build = |label: &str, entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fullscreen"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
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
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache,
            })
        };

        let pipeline_4x = build(
            "MSAA 4x Per-Sample Depth-Fog Resolve Pipeline (SH2-529)",
            "fs_resolve_color_fog_4x",
        );
        let pipeline_8x = msaa8x_supported.then(|| {
            build(
                "MSAA 8x Per-Sample Depth-Fog Resolve Pipeline (SH2-529)",
                "fs_resolve_color_fog_8x",
            )
        });

        Self {
            pipeline_4x,
            pipeline_8x,
            bind_group_layout,
        }
    }

    /// Creates the per-sample fog resolve bind group for `msaa_color_view` + `msaa_depth_view`.
    #[must_use]
    pub fn create_bind_group(
        &self,
        device: &wgpu::Device,
        msaa_color_view: &wgpu::TextureView,
        msaa_depth_view: &wgpu::TextureView,
        fog_buffer: &wgpu::Buffer,
        camera_buffer: &wgpu::Buffer,
        spotlight_buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MSAA Per-Sample Depth-Fog Resolve Bind Group (SH2-529)"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(msaa_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(msaa_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: fog_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: spotlight_buffer.as_entire_binding(),
                },
            ],
        })
    }

    /// Returns the pipeline matching `sample_count` (`4` or `8`).
    #[inline]
    #[must_use]
    pub fn pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => Some(&self.pipeline_4x),
            8 => self.pipeline_8x.as_ref(),
            _ => None,
        }
    }
}

/// Builds an opt-in 4x or 8x MSAA alpha-blended `.map` pipeline (`BatchGroup::Decal` or
/// `BatchGroup::Transparent`) for pre-resolve rendering (`SH2-529`).
///
/// Drawing `BatchGroup::Decal` and `BatchGroup::Transparent` inside Pass 1A (at Nx MSAA before
/// [`MsaaFogResolvePipelines`] resolves color + depth) ensures subsamples behind a foreground
/// character silhouette are covered by transparent curtains/overlays (e.g. `rr83` dark curtain
/// over bright opaque window) instead of being depth-rejected at 1x by the character's nearest
/// resolved depth (`max(d0..dN)`).
#[allow(clippy::too_many_arguments)]
pub(super) fn create_blended_msaa_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    vertex_buffer_layout: &[Option<wgpu::VertexBufferLayout<'_>>],
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    state: super::state::MapBatchRenderState,
    sample_count: u32,
    label_kind: &str,
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let label = format!("Geometry {label_kind} {sample_count}x MSAA Pipeline (SH2-529)");
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&label),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: vertex_buffer_layout,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: state.front_face,
            cull_mode: state.cull_mode,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(state.depth_write_enabled),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: state.depth_bias,
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache,
    })
}
