//! Opt-in depth-aware bilateral soft stencil shadow composite pipeline for
//! `ShadowQualityMode::EnhancedEditionSoft` (`SH2-442`).
//!
//! Strictly inactive in `ShadowQualityMode::ClassicPs2Stencil` (`Ps2Authentic`), which executes
//! the exact 1:1 PS2 4-pass 256×256 GS ping-pong filter (`shdw_shadow_filter_main` `0x001767e0`).

use super::gs_math::ShadowCompositeMode;
use super::ShadowBlurPipeline;

/// Embedded WGSL source for depth-aware bilateral soft shadow composite (`SH2-442`).
pub const WGSL_BILATERAL_SHADER: &str = include_str!("bilateral.wgsl");

/// Builds the bilateral bind group layout and Multiplicative/Subtractive composite pipelines.
pub(super) fn create_bilateral_pipelines(
    device: &wgpu::Device,
    hdr_color_format: wgpu::TextureFormat,
) -> (
    wgpu::BindGroupLayout,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Depth-Aware Bilateral Soft Shadow Composite Shader (SH2-442)"),
        source: wgpu::ShaderSource::Wgsl(WGSL_BILATERAL_SHADER.into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Depth-Aware Shadow Bilateral Bind Group Layout"),
        entries: &[
            // 0: full-res extracted stencil mask (`shadow_mask_view`)
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            // 1: full-res Reverse-Z scene depth (`depth_view`)
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            // 2: CameraUniforms (`inv_proj` for Reverse-Z -> linear view_z_mm)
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
            // 3: ShadowBlurUniforms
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
        ],
    });

    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Depth-Aware Shadow Bilateral Pipeline Layout"),
        bind_group_layouts: &[&bind_group_layout],
        push_constant_ranges: &[],
    });

    let make_pipeline = |label: &str, mode: ShadowCompositeMode| {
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
                entry_point: Some("fs_composite_bilateral"),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: hdr_color_format,
                        blend: Some(mode.wgpu_blend_state()),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: ShadowBlurPipeline::WORK_FORMAT,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    };

    let mul = make_pipeline(
        "Depth-Aware Bilateral Shadow Composite Multiplicative (SH2-442)",
        ShadowCompositeMode::Multiplicative,
    );
    let sub = make_pipeline(
        "Depth-Aware Bilateral Shadow Composite Subtractive (SH2-442)",
        ShadowCompositeMode::Subtractive,
    );

    (bind_group_layout, mul, sub)
}

impl ShadowBlurPipeline {
    /// Creates a bind group wiring `mask_view`, `depth_view`, `camera_buffer`, and `uniform_buffer`
    /// for depth-aware bilateral soft shadow compositing (`EnhancedEditionSoft`, `SH2-442`).
    #[must_use]
    pub fn create_bilateral_bind_group(
        &self,
        device: &wgpu::Device,
        mask_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        camera_buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Depth-Aware Shadow Bilateral Bind Group (SH2-442)"),
            layout: &self.bilateral_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(mask_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
            ],
        })
    }

    /// Encodes a single-pass depth-aware bilateral soft shadow composite onto `hdr_color_view`
    /// while populating `screen_shadow_view` for Pass 2b cohesion (`EnhancedEditionSoft`, `SH2-442`).
    pub fn encode_bilateral_composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bilateral_bind_group: &wgpu::BindGroup,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        mode: ShadowCompositeMode,
    ) {
        let composite_pipeline = match mode {
            ShadowCompositeMode::Multiplicative => &self.composite_bilateral_mul_pipeline,
            ShadowCompositeMode::Subtractive => &self.composite_bilateral_sub_pipeline,
        };
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Depth-Aware Bilateral Shadow Composite Pass (SH2-442)"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: hdr_color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                }),
                Some(wgpu::RenderPassColorAttachment {
                    view: screen_shadow_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                }),
            ],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rpass.set_pipeline(composite_pipeline);
        rpass.set_bind_group(0, bilateral_bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }
}
