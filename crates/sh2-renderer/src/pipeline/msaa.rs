//! Opt-in 4x/8x MSAA + Alpha-to-Coverage pipeline helpers, adapter capability checks, and
//! single-sample Reverse-Z depth resolve / mirror color-seed passes (`native-upgrade`, `SH2-433`).
//!
//! Strictly inactive when `sample_count == 1` (Vanilla PS2 / SH2:EE / SMAA modes): zero MSAA
//! textures are allocated and zero resolve passes are encoded.

use super::state::MapBatchRenderState;

/// Fullscreen-triangle Reverse-Z 4x/8x MSAA depth resolve shader (`SH2-433`).
const MSAA_DEPTH_RESOLVE_WGSL: &str = r#"
@group(0) @binding(0) var msaa_depth: texture_depth_multisampled_2d;

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = 1.0 - f32(idx & 2u) * 2.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_resolve_depth_4x(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {
    let coord = vec2<i32>(pos.xy);
    let d0 = textureLoad(msaa_depth, coord, 0);
    let d1 = textureLoad(msaa_depth, coord, 1);
    let d2 = textureLoad(msaa_depth, coord, 2);
    let d3 = textureLoad(msaa_depth, coord, 3);
    // Reverse-Z (`near = 1.0`, `far = 0.0`): `max` selects the closest covered sample depth so
    // `FogComputePipeline` and downstream depth-tested passes keep foreground foliage/character
    // edges crisp instead of painting distant background fog over them.
    return max(max(d0, d1), max(d2, d3));
}

@fragment
fn fs_resolve_depth_8x(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {
    let coord = vec2<i32>(pos.xy);
    let d0 = max(textureLoad(msaa_depth, coord, 0), textureLoad(msaa_depth, coord, 1));
    let d1 = max(textureLoad(msaa_depth, coord, 2), textureLoad(msaa_depth, coord, 3));
    let d2 = max(textureLoad(msaa_depth, coord, 4), textureLoad(msaa_depth, coord, 5));
    let d3 = max(textureLoad(msaa_depth, coord, 6), textureLoad(msaa_depth, coord, 7));
    return max(max(d0, d1), max(d2, d3));
}
"#;

/// Fullscreen-triangle 1x -> 4x/8x MSAA HDR color seed shader for rooms with an active stenciled
/// planar mirror (`SH2-433`). Copies Pass 0d's single-sample mirror reflection into the MSAA
/// color target before Pass 1A draws opaque room geometry with `LoadOp::Load`.
const MSAA_COLOR_SEED_WGSL: &str = r#"
@group(0) @binding(0) var src_color: texture_2d<f32>;

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = 1.0 - f32(idx & 2u) * 2.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_seed_color(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(src_color, vec2<i32>(pos.xy), 0);
}
"#;

/// Returns `true` when `adapter` supports 4x MSAA rendering and hardware resolve on `color_format`
/// and 4x MSAA depth attachment + multisampled texture binding on `depth_format` (`SH2-433`).
#[must_use]
pub fn supports_msaa4x(
    adapter: &wgpu::Adapter,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
) -> bool {
    let color_flags = adapter.get_texture_format_features(color_format).flags;
    let depth_flags = adapter.get_texture_format_features(depth_format).flags;
    color_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
        && color_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
        && depth_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
}

/// Returns `true` when `device` has [`wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`]
/// and `adapter` supports 8x MSAA + resolve on `color_format` and 8x MSAA on `depth_format` (`SH2-433`).
#[must_use]
pub fn supports_msaa8x(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
) -> bool {
    if !device
        .features()
        .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    {
        return false;
    }
    let color_flags = adapter.get_texture_format_features(color_format).flags;
    let depth_flags = adapter.get_texture_format_features(depth_format).flags;
    color_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X8)
        && color_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
        && depth_flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X8)
}

/// Builds an opt-in 4x or 8x MSAA + Alpha-to-Coverage opaque `.map` geometry pipeline (`SH2-433`).
///
/// Strictly enables `alpha_to_coverage_enabled: true` on `BatchGroup::Opaque` (where binary
/// `0/255` alpha-cutout foliage, hedges, fences, and grates draw with `BlendState::REPLACE`),
/// using `fs_opaque_a2c` so sharpened texture alpha drives hardware MSAA coverage.
#[allow(clippy::too_many_arguments)]
pub(super) fn create_opaque_msaa_a2c_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    vertex_buffer_layout: &[Option<wgpu::VertexBufferLayout<'_>>],
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    opaque_state: MapBatchRenderState,
    sample_count: u32,
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let label = format!("Geometry Opaque & Cutout {sample_count}x MSAA + A2C Pipeline (SH2-433)");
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
            entry_point: Some("fs_opaque_a2c"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: opaque_state.front_face,
            cull_mode: opaque_state.cull_mode,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(opaque_state.depth_write_enabled),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: opaque_state.depth_bias,
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: true,
        },
        multiview_mask: None,
        cache,
    })
}

/// Lazily allocated 4x or 8x MSAA color/depth attachments and resolve/seed bind groups (`SH2-433`).
pub struct MsaaTargetResources {
    /// Sample count (`4` or `8`) these textures were allocated with.
    pub sample_count: u32,
    /// MSAA HDR scene color texture (`Rgba16Float`).
    pub color_texture: wgpu::Texture,
    /// View of [`Self::color_texture`].
    pub color_view: wgpu::TextureView,
    /// MSAA Reverse-Z scene depth texture (`Depth32Float`, `RENDER_ATTACHMENT | TEXTURE_BINDING`).
    pub depth_texture: wgpu::Texture,
    /// View of [`Self::depth_texture`].
    pub depth_view: wgpu::TextureView,
    /// Bind group sampling [`Self::depth_view`] for the Reverse-Z depth resolve pass.
    pub depth_resolve_bind_group: wgpu::BindGroup,
    /// Bind group sampling [`Self::color_view`] + [`Self::depth_view`] + `fog`/`camera`/`spotlight`
    /// for per-sample `ClassicPs2` depth-fog + Reverse-Z depth resolve (`SH2-529`).
    pub color_fog_resolve_bind_group: wgpu::BindGroup,
    /// Bind group sampling single-sample `hdr_color_view` to seed [`Self::color_view`] in mirror rooms.
    pub color_seed_bind_group: wgpu::BindGroup,
}

/// Fullscreen resolve & mirror-seed pipelines for opt-in 4x and 8x MSAA (`SH2-433`).
pub struct MsaaResolvePipeline {
    /// Resolves 4x MSAA `Depth32Float` into single-sample `Depth32Float` (Reverse-Z nearest `max`).
    pub depth_resolve_4x_pipeline: wgpu::RenderPipeline,
    /// Resolves 8x MSAA `Depth32Float` into single-sample `Depth32Float` (when `msaa8x_supported`).
    pub depth_resolve_8x_pipeline: Option<wgpu::RenderPipeline>,
    /// Copies single-sample `hdr_color_view` into 4x MSAA `color_view` when a planar mirror is active.
    pub color_seed_4x_pipeline: wgpu::RenderPipeline,
    /// Copies single-sample `hdr_color_view` into 8x MSAA `color_view` (when `msaa8x_supported`).
    pub color_seed_8x_pipeline: Option<wgpu::RenderPipeline>,
    /// Bind group layout for depth-resolve passes.
    pub depth_resolve_bind_group_layout: wgpu::BindGroupLayout,
    /// Bind group layout for mirror color-seed passes.
    pub color_seed_bind_group_layout: wgpu::BindGroupLayout,
    /// Per-sample `ClassicPs2` depth-fog + Reverse-Z depth resolve pipelines (`SH2-529`).
    pub(crate) color_fog_resolve: super::msaa_fog_resolve::MsaaFogResolvePipelines,
}

impl MsaaResolvePipeline {
    /// Creates the 4x (and optionally 8x) MSAA depth-resolve and mirror color-seed pipelines.
    /// Must only be called when [`supports_msaa4x`] returns `true`.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        msaa8x_supported: bool,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let depth_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("MSAA Reverse-Z Depth Resolve Shader (SH2-433)"),
            source: wgpu::ShaderSource::Wgsl(MSAA_DEPTH_RESOLVE_WGSL.into()),
        });
        let color_seed_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("MSAA Mirror Color Seed Shader (SH2-433)"),
            source: wgpu::ShaderSource::Wgsl(MSAA_COLOR_SEED_WGSL.into()),
        });

        let depth_resolve_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("MSAA Depth Resolve Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: true,
                    },
                    count: None,
                }],
            });

        let color_seed_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("MSAA Mirror Color Seed Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });

        let depth_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("MSAA Depth Resolve Pipeline Layout"),
            bind_group_layouts: &[Some(&depth_resolve_bind_group_layout)],
            immediate_size: 0,
        });
        let color_seed_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("MSAA Mirror Color Seed Pipeline Layout"),
            bind_group_layouts: &[Some(&color_seed_bind_group_layout)],
            immediate_size: 0,
        });

        let build_depth_resolve = |label: &str, fs_entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&depth_layout),
                vertex: wgpu::VertexState {
                    module: &depth_shader,
                    entry_point: Some("vs_fullscreen"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &depth_shader,
                    entry_point: Some(fs_entry),
                    targets: &[],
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

        let build_color_seed = |sample_count: u32| {
            let label = format!("MSAA {sample_count}x Mirror Color Seed Pipeline (SH2-433)");
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&label),
                layout: Some(&color_seed_layout),
                vertex: wgpu::VertexState {
                    module: &color_seed_shader,
                    entry_point: Some("vs_fullscreen"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &color_seed_shader,
                    entry_point: Some("fs_seed_color"),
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
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache,
            })
        };

        let depth_resolve_4x_pipeline = build_depth_resolve(
            "MSAA 4x Reverse-Z Depth Resolve Pipeline (SH2-433)",
            "fs_resolve_depth_4x",
        );
        let depth_resolve_8x_pipeline = msaa8x_supported.then(|| {
            build_depth_resolve(
                "MSAA 8x Reverse-Z Depth Resolve Pipeline (SH2-433)",
                "fs_resolve_depth_8x",
            )
        });
        let color_seed_4x_pipeline = build_color_seed(4);
        let color_seed_8x_pipeline = msaa8x_supported.then(|| build_color_seed(8));
        let color_fog_resolve = super::msaa_fog_resolve::MsaaFogResolvePipelines::new(
            device,
            color_format,
            depth_format,
            msaa8x_supported,
            cache,
        );

        Self {
            depth_resolve_4x_pipeline,
            depth_resolve_8x_pipeline,
            color_seed_4x_pipeline,
            color_seed_8x_pipeline,
            depth_resolve_bind_group_layout,
            color_seed_bind_group_layout,
            color_fog_resolve,
        }
    }

    /// Returns the depth-resolve pipeline matching `sample_count` (`4` or `8`).
    #[inline]
    #[must_use]
    pub fn depth_resolve_pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => Some(&self.depth_resolve_4x_pipeline),
            8 => self.depth_resolve_8x_pipeline.as_ref(),
            _ => None,
        }
    }

    /// Returns the planar-mirror color-seed pipeline matching `sample_count` (`4` or `8`).
    #[inline]
    #[must_use]
    pub fn color_seed_pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        match sample_count {
            4 => Some(&self.color_seed_4x_pipeline),
            8 => self.color_seed_8x_pipeline.as_ref(),
            _ => None,
        }
    }

    /// Returns the per-sample depth-fog + depth resolve pipeline matching `sample_count` (`4` or `8`).
    #[inline]
    #[must_use]
    pub fn color_fog_resolve_pipeline(&self, sample_count: u32) -> Option<&wgpu::RenderPipeline> {
        self.color_fog_resolve.pipeline(sample_count)
    }

    /// Allocates 4x or 8x MSAA HDR color and Reverse-Z depth targets plus resolve/seed bind groups.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn create_targets(
        &self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        single_sample_hdr_view: &wgpu::TextureView,
        fog_buffer: &wgpu::Buffer,
        camera_buffer: &wgpu::Buffer,
        spotlight_buffer: &wgpu::Buffer,
        sample_count: u32,
    ) -> MsaaTargetResources {
        let extent = wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        };
        let color_label = format!("MSAA {sample_count}x HDR Color Texture (SH2-433)");
        let color_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&color_label),
            size: extent,
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_label = format!("MSAA {sample_count}x 32-bit Float Depth Texture (SH2-433)");
        let depth_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&depth_label),
            size: extent,
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: depth_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_sample_view = depth_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("MSAA Depth-Only Sample View (SH2-444)"),
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        });

        let depth_resolve_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MSAA Depth Resolve Bind Group (SH2-433)"),
            layout: &self.depth_resolve_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&depth_sample_view),
            }],
        });

        let color_fog_resolve_bind_group = self.color_fog_resolve.create_bind_group(
            device,
            &color_view,
            &depth_sample_view,
            fog_buffer,
            camera_buffer,
            spotlight_buffer,
        );

        let color_seed_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MSAA Mirror Color Seed Bind Group (SH2-433)"),
            layout: &self.color_seed_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(single_sample_hdr_view),
            }],
        });

        MsaaTargetResources {
            sample_count,
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            depth_resolve_bind_group,
            color_fog_resolve_bind_group,
            color_seed_bind_group,
        }
    }
}
