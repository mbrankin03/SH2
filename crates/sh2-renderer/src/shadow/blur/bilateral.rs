//! Opt-in 2-pass separable (H+V) depth-aware bilateral Gaussian soft shadow composite pipeline
//! for `ShadowQualityMode::EnhancedEditionSoft` (`SH2-442`, `SH2-445`).
//!
//! Strictly inactive in `ShadowQualityMode::ClassicPs2Stencil` (`Ps2Authentic`), which executes
//! the exact 1:1 PS2 4-pass 256×256 GS ping-pong filter (`shdw_shadow_filter_main` `0x001767e0`).

use super::gs_math::ShadowCompositeMode;
use super::ShadowBlurPipeline;

/// Embedded WGSL source for 2-pass separable depth-aware bilateral soft shadow composite (`SH2-445`).
pub const WGSL_BILATERAL_SHADER: &str = include_str!("bilateral.wgsl");

/// Lazily allocated full-resolution intermediate texture & bind group for Pass 1 (H) -> Pass 2 (V).
pub(in crate::shadow) struct BilateralTempTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    vert_bind_group: wgpu::BindGroup,
}

/// Bundled GPU pipelines for the 2-pass separable bilateral soft shadow blur (`SH2-445`).
pub(super) struct BilateralPipelines {
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub horiz_pipeline: wgpu::RenderPipeline,
    pub composite_mul_pipeline: wgpu::RenderPipeline,
    pub composite_sub_pipeline: wgpu::RenderPipeline,
    pub composite_drop_pipeline: wgpu::RenderPipeline,
}

/// Builds the bilateral bind group layout, horizontal blur pass, and Multiplicative / Subtractive
/// / Drop-shadow vertical composite pipelines.
pub(super) fn create_bilateral_pipelines(
    device: &wgpu::Device,
    hdr_color_format: wgpu::TextureFormat,
    darken_bind_group_layout: &wgpu::BindGroupLayout,
    cache: Option<&wgpu::PipelineCache>,
) -> BilateralPipelines {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("2-Pass Separable Depth-Aware Bilateral Shadow Shader (SH2-445)"),
        source: wgpu::ShaderSource::Wgsl(WGSL_BILATERAL_SHADER.into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Depth-Aware Shadow Bilateral Bind Group Layout"),
        entries: &[
            // 0: full-res extracted stencil/drop mask or horizontal intermediate texture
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
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let drop_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Depth-Aware Bilateral Drop Shadow Pipeline Layout (SH2-445)"),
        bind_group_layouts: &[Some(&bind_group_layout), Some(darken_bind_group_layout)],
        immediate_size: 0,
    });

    let horiz_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Depth-Aware Bilateral Shadow Horizontal Pass (SH2-445)"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_fullscreen"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_bilateral_horiz"),
            targets: &[Some(wgpu::ColorTargetState {
                format: ShadowBlurPipeline::WORK_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache,
    });

    let make_vert_pipeline = |label: &str,
                              pipeline_layout: &wgpu::PipelineLayout,
                              entry: &str,
                              hdr_blend: wgpu::BlendState,
                              shadow_blend: wgpu::BlendState| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: hdr_color_format,
                        blend: Some(hdr_blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: ShadowBlurPipeline::WORK_FORMAT,
                        blend: Some(shadow_blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        })
    };

    let max_blend = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        },
    };

    BilateralPipelines {
        bind_group_layout,
        horiz_pipeline,
        composite_mul_pipeline: make_vert_pipeline(
            "Depth-Aware Bilateral Shadow Composite Multiplicative (SH2-445)",
            &layout,
            "fs_composite_bilateral",
            ShadowCompositeMode::Multiplicative.wgpu_blend_state(),
            wgpu::BlendState::REPLACE,
        ),
        composite_sub_pipeline: make_vert_pipeline(
            "Depth-Aware Bilateral Shadow Composite Subtractive (SH2-445)",
            &layout,
            "fs_composite_bilateral",
            ShadowCompositeMode::Subtractive.wgpu_blend_state(),
            wgpu::BlendState::REPLACE,
        ),
        composite_drop_pipeline: make_vert_pipeline(
            "Depth-Aware Bilateral Drop Shadow Composite (SH2-445)",
            &drop_layout,
            "fs_composite_bilateral_drop",
            wgpu::BlendState::ALPHA_BLENDING,
            max_blend,
        ),
    }
}

/// GPU inputs required to lazily maintain the full-resolution separable bilateral temp target.
pub struct BilateralSeparableCtx<'a> {
    pub device: &'a wgpu::Device,
    pub src_bind_group: &'a wgpu::BindGroup,
    pub depth_view: &'a wgpu::TextureView,
    pub camera_buffer: &'a wgpu::Buffer,
    pub width: u32,
    pub height: u32,
}

impl ShadowBlurPipeline {
    /// Drops the cached full-resolution bilateral intermediate texture (call on resize when
    /// `depth_sample_view` is recreated at the same or new dimensions, or when switching away from
    /// `ShadowQualityMode::EnhancedEditionSoft`; `SH2-445`, `SH2-510`).
    pub fn invalidate_bilateral_temp(&self) {
        if let Ok(mut guard) = self.bilateral_temp.lock() {
            *guard = None;
        }
    }

    /// Returns `true` if the full-resolution separable bilateral intermediate texture is currently
    /// allocated in VRAM (`SH2-445`, `SH2-510`).
    #[must_use]
    pub fn is_bilateral_temp_allocated(&self) -> bool {
        self.bilateral_temp.lock().is_ok_and(|g| g.is_some())
    }

    /// Creates a bind group wiring `mask_view`, `depth_view`, `camera_buffer`, and `uniform_buffer`
    /// for depth-aware bilateral soft shadow compositing (`EnhancedEditionSoft`, `SH2-442`, `SH2-445`).
    #[must_use]
    pub fn create_bilateral_bind_group(
        &self,
        device: &wgpu::Device,
        mask_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        camera_buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Depth-Aware Shadow Bilateral Bind Group (SH2-445)"),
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

    #[allow(clippy::too_many_arguments)]
    fn encode_bilateral_two_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        ctx: &BilateralSeparableCtx<'_>,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        shadow_load_op: wgpu::LoadOp<wgpu::Color>,
        vert_pipeline: &wgpu::RenderPipeline,
        darken_bind_group: Option<&wgpu::BindGroup>,
    ) {
        let w = ctx.width.max(1);
        let h = ctx.height.max(1);
        let mut guard = match self.bilateral_temp.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let needs_rebuild = guard.as_ref().is_none_or(|t| t.width != w || t.height != h);
        if needs_rebuild {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Bilateral Shadow H-Blur Intermediate Texture (SH2-445)"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: Self::WORK_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let vert_bind_group = self.create_bilateral_bind_group(
                ctx.device,
                &view,
                ctx.depth_view,
                ctx.camera_buffer,
            );
            *guard = Some(BilateralTempTarget {
                width: w,
                height: h,
                _texture: texture,
                view,
                vert_bind_group,
            });
        }
        let temp = guard.as_ref().expect("bilateral temp just initialized");

        // Pass 1: Horizontal bilateral Gaussian blur -> `temp.view`
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Depth-Aware Bilateral Shadow H-Pass (SH2-445)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &temp.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.bilateral_horiz_pipeline);
            rpass.set_bind_group(0, ctx.src_bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Pass 2: Vertical bilateral Gaussian blur -> `hdr_color_view` + `screen_shadow_view`
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Depth-Aware Bilateral Shadow V-Composite Pass (SH2-445)"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: hdr_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: screen_shadow_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: shadow_load_op,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(vert_pipeline);
            rpass.set_bind_group(0, &temp.vert_bind_group, &[]);
            if let Some(darken_bg) = darken_bind_group {
                rpass.set_bind_group(1, darken_bg, &[]);
            }
            rpass.draw(0..3, 0..1);
        }
    }

    /// Encodes the 2-pass separable (H+V) depth-aware bilateral soft stencil shadow composite
    /// onto `hdr_color_view` while populating `screen_shadow_view` (`EnhancedEditionSoft`, `SH2-445`).
    pub fn encode_bilateral_composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        ctx: &BilateralSeparableCtx<'_>,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        mode: ShadowCompositeMode,
    ) {
        let vert_pipeline = match mode {
            ShadowCompositeMode::Multiplicative => &self.composite_bilateral_mul_pipeline,
            ShadowCompositeMode::Subtractive => &self.composite_bilateral_sub_pipeline,
        };
        self.encode_bilateral_two_pass(
            encoder,
            ctx,
            hdr_color_view,
            screen_shadow_view,
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            vert_pipeline,
            None,
        );
    }

    /// Encodes the 2-pass separable (H+V) depth-aware bilateral soft floor drop-shadow composite
    /// when `DropShadowEnv.blur_or_mode != 0` under `EnhancedEditionSoft` (`SH2-445`), multiplying
    /// the blurred mask by `darken.color_opacity` identically to `drop_composite.wgsl`.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_bilateral_drop_composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        ctx: &BilateralSeparableCtx<'_>,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        darken_bind_group: &wgpu::BindGroup,
        preserve_screen_shadow: bool,
    ) {
        let load_op = if preserve_screen_shadow {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
        };
        self.encode_bilateral_two_pass(
            encoder,
            ctx,
            hdr_color_view,
            screen_shadow_view,
            load_op,
            &self.composite_bilateral_drop_pipeline,
            Some(darken_bind_group),
        );
    }
}
