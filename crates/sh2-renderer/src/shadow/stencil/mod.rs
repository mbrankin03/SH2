//! Classic PS2 / SH2:EE `.kg1`/`.kg2` shadow volume & floor drop-shadow GPU pipeline (`0x445540`, `0x5a7c90`).
//!
//! Renders:
//! 1. Extruded `.kg1`/`.kg2` shadow volumes with two-pass Z-fail stencil counting
//!    (`IncrementWrap` on back faces, `DecrementWrap` on front faces) followed by a full-screen
//!    darkening quad where `stencil != 0`, matching `sh2pc.exe` `0x445540` and SH2:EE
//!    `EnableSoftShadows` (`170/255` default opacity + `~33`-frame fade-in).
//! 2. Flattened `.kg1` floor drop shadows (`0x5a7c90`) directly onto the scene HDR target in
//!    lit rooms or dark rooms with `shadow_darkness == 0`.

use bytemuck::{Pod, Zeroable};

use super::volume::ShadowVolumeVertex;

/// Maximum vertices reserved in the reusable GPU shadow volume / drop shadow vertex buffer.
pub const MAX_SHADOW_VOLUME_VERTICES: usize = 65_536;

/// Uniform buffer controlling shadow darkening opacity, tint, and Pass 2b cohesion flags (`32` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ShadowDarkenUniforms {
    /// Shadow tint RGB (`[0.0, 0.0, 0.0]` for pure dark shadow) and alpha opacity (`w`, e.g. `170/255`).
    pub color_opacity: [f32; 4],
    /// `[apply_to_skeletal, 0.0, 0.0, 0.0]` (`1.0` when `Check_DrawOrder == CharacterBeforeShadow`,
    /// `0.0` when `ShadowBeforeCharacter`, `0x001a08a0`, `SH2-442`).
    pub flags: [f32; 4],
}

impl Default for ShadowDarkenUniforms {
    fn default() -> Self {
        Self {
            color_opacity: [0.0, 0.0, 0.0, 170.0 / 255.0],
            flags: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

/// GPU pipelines for authentic PS2 `.kg1`/`.kg2` two-pass stencil shadow volumes (`0x445540`)
/// and lit-room floor drop shadows (`0x5a7c90`).
pub struct StencilShadowPipeline {
    /// Depth pre-pass into the `Depth24PlusStencil8` buffer from static map geometry.
    pub depth_prepass_pipeline: wgpu::RenderPipeline,
    /// Depth pre-pass into `Depth24PlusStencil8` from skinned opaque skeletal meshes (`SH2-406`),
    /// matching PS2/PC hardware Z-buffer participation (`Draw_Character_And_Shadow` `0x001a0500`
    /// when `Check_DrawOrder == CharacterBeforeShadow`) so shadows behind characters/FPS hands
    /// never bleed onto foreground skeletal geometry.
    pub skeletal_depth_prepass_pipeline: wgpu::RenderPipeline,
    /// Two-pass Z-fail stencil volume counting pipeline (`Back: IncrementWrap`, `Front: DecrementWrap`).
    pub volume_stencil_pipeline: wgpu::RenderPipeline,
    /// Full-screen darkening quad (`CompareFunction::NotEqual` ref `0`, `ALPHA_BLENDING`).
    pub darken_quad_pipeline: wgpu::RenderPipeline,
    /// Single-hit floor drop-shadow mask pipeline writing `max(alpha)` into `shadow_mask_view`
    /// (`Depth24PlusStencil8`, `BlendOperation::Max`, `SH2-423`) so overlapping `.kg1` triangles
    /// never compound `1 - (1 - a)^N` to pitch black (`SLUS_202.28` `0x001a4890` GS `DATE=1,
    /// DATM=0`; SH2:EE `IDirect3DDevice8.cpp:2031-2052`).
    pub drop_mask_pipeline: wgpu::RenderPipeline,
    /// Full-screen single-hit floor drop-shadow composite pipeline (`ALPHA_BLENDING`, `SH2-423`).
    pub drop_composite_pipeline: wgpu::RenderPipeline,
    /// Bind group layout for `ShadowDarkenUniforms` (`@group(1) @binding(0)`).
    pub darken_bind_group_layout: wgpu::BindGroupLayout,
}

impl StencilShadowPipeline {
    /// Depth+stencil format used for authentic two-pass stencil shadow volume counting.
    pub const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

    pub(crate) const WGSL_VOLUME_SHADER: &'static str = include_str!("volume.wgsl");

    pub(crate) const WGSL_SKELETAL_DEPTH_SHADER: &'static str = include_str!("skeletal_depth.wgsl");

    pub(crate) const WGSL_DROP_COMPOSITE_SHADER: &'static str = include_str!("drop_composite.wgsl");

    /// Dedicated MRT fullscreen darkening shader for hard stencil shadows (`soft_shadow_blur_enabled == false`)
    /// binding only `ShadowDarkenUniforms` at `@group(0)` so `geometry_bind_group` (which reads
    /// `screen_shadow_view`) is never bound while writing MRT `@location(1) screen_shadow` (`SH2-442`).
    pub(crate) const WGSL_DARKEN_QUAD_SHADER: &'static str = r#"
struct ShadowDarkenUniforms {
    color_opacity: vec4<f32>,
    flags: vec4<f32>,
};
@group(0) @binding(0) var<uniform> darken: ShadowDarkenUniforms;
struct DarkenOut {
    @location(0) hdr: vec4<f32>,
    @location(1) screen_shadow: vec4<f32>,
};
@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}
@fragment
fn fs_darken_mrt() -> DarkenOut {
    let a = clamp(darken.color_opacity.a, 0.0, 1.0);
    var out: DarkenOut;
    out.hdr = vec4<f32>(darken.color_opacity.rgb, a);
    out.screen_shadow = vec4<f32>(a, 0.0, darken.flags.x, 1.0);
    return out;
}
"#;

    /// Creates the two-pass stencil shadow volume and single-hit floor drop-shadow GPU pipelines.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        hdr_color_format: wgpu::TextureFormat,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        bone_bind_group_layout: &wgpu::BindGroupLayout,
        mask_bind_group_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PS2 Stencil & Drop Shadow Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_VOLUME_SHADER.into()),
        });
        let skeletal_depth_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PS2 Stencil Shadow Skeletal Depth Prepass Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SKELETAL_DEPTH_SHADER.into()),
        });
        let drop_composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PS2 Single-Hit Drop Shadow Composite Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_DROP_COMPOSITE_SHADER.into()),
        });
        let darken_quad_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PS2 Stencil Darken Quad MRT Shader (SH2-442)"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_DARKEN_QUAD_SHADER.into()),
        });

        let darken_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Shadow Darken Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Stencil Shadow Pipeline Layout"),
            bind_group_layouts: &[camera_bind_group_layout, &darken_bind_group_layout],
            push_constant_ranges: &[],
        });

        let skeletal_depth_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Stencil Shadow Skeletal Depth Prepass Layout"),
                bind_group_layouts: &[camera_bind_group_layout, bone_bind_group_layout],
                push_constant_ranges: &[],
            });

        let map_pos_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<sh2_assets::formats::map::MapVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            }],
        }];

        let vol_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ShadowVolumeVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            }],
        }];

        // 1. Depth prepass into Depth24PlusStencil8
        let depth_prepass_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Stencil Shadow Depth Prepass Pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_volume"),
                    buffers: &map_pos_vb,
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: Self::STENCIL_FORMAT,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        // 1b. Skinned skeletal depth prepass into Depth24PlusStencil8 (`SH2-406`)
        let skeletal_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<crate::skeletal::SkeletalVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: std::mem::offset_of!(crate::skeletal::SkeletalVertex, position) as u64,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::offset_of!(crate::skeletal::SkeletalVertex, bone_indices)
                        as u64,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Uint32x4,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::offset_of!(crate::skeletal::SkeletalVertex, weights) as u64,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }];

        let skeletal_depth_prepass_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Stencil Shadow Skeletal Depth Prepass Pipeline"),
                layout: Some(&skeletal_depth_layout),
                vertex: wgpu::VertexState {
                    module: &skeletal_depth_shader,
                    entry_point: Some("vs_skeletal_depth"),
                    buffers: &skeletal_vb,
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: Self::STENCIL_FORMAT,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        // 2. Z-fail two-sided stencil counting (back faces increment on depth fail, front faces decrement).
        // Enable `unclipped_depth` when `DEPTH_CLIP_CONTROL` is present so beyond-far back caps
        // depth-clamp to `0.0` instead of clipping; otherwise fall back to `vs_volume_far_clamped`.
        // `CompareFunction::GreaterEqual` matches `sh2pc.exe` `FUN_00442530` (`D3DRS_ZFUNC = D3DCMP_LESSEQUAL`)
        // in Reverse-Z and keeps clamped far caps on sky pixels (`0.0 >= 0.0 -> Keep`) while Z-failing
        // on geometry (`0.0 >= z_buf > 0.0 -> IncrementWrap`).
        // GPU Z-fail numerical-precision bias (no PS2/PC binary counterpart): negative Reverse-Z
        // `DepthBiasState { constant: -2, slope_scale: -2.0, clamp: 0.0 }` nudges volume faces
        // slightly away from the camera in both `ClassicPs2Stencil` and Enhanced modes (`SH2-420`).
        let has_depth_clip_control = device
            .features()
            .contains(wgpu::Features::DEPTH_CLIP_CONTROL);
        let volume_entry = if has_depth_clip_control {
            "vs_volume"
        } else {
            "vs_volume_far_clamped"
        };
        let volume_stencil_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("PS2 Two-Pass Stencil Shadow Volume Pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(volume_entry),
                    buffers: &vol_vb,
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: has_depth_clip_control,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: Self::STENCIL_FORMAT,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::GreaterEqual,
                    stencil: wgpu::StencilState {
                        front: wgpu::StencilFaceState {
                            compare: wgpu::CompareFunction::Always,
                            fail_op: wgpu::StencilOperation::Keep,
                            depth_fail_op: wgpu::StencilOperation::DecrementWrap,
                            pass_op: wgpu::StencilOperation::Keep,
                        },
                        back: wgpu::StencilFaceState {
                            compare: wgpu::CompareFunction::Always,
                            fail_op: wgpu::StencilOperation::Keep,
                            depth_fail_op: wgpu::StencilOperation::IncrementWrap,
                            pass_op: wgpu::StencilOperation::Keep,
                        },
                        read_mask: 0xFF,
                        write_mask: 0xFF,
                    },
                    bias: wgpu::DepthBiasState {
                        constant: -2,
                        slope_scale: -2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        // 3. Fullscreen darkening quad where stencil != 0 (`0x445540`) + MRT `screen_shadow` (`SH2-442`)
        let darken_quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PS2 Stencil Shadow Darkening Quad Layout"),
            bind_group_layouts: &[&darken_bind_group_layout],
            push_constant_ranges: &[],
        });
        let darken_quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PS2 Stencil Shadow Darkening Quad Pipeline"),
            layout: Some(&darken_quad_layout),
            vertex: wgpu::VertexState {
                module: &darken_quad_shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &darken_quad_shader,
                entry_point: Some("fs_darken_mrt"),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: hdr_color_format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: super::blur::ShadowBlurPipeline::WORK_FORMAT,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: Self::STENCIL_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState {
                    front: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::NotEqual,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::Keep,
                    },
                    back: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::NotEqual,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::Keep,
                    },
                    read_mask: 0xFF,
                    write_mask: 0x00,
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let drop_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ShadowVolumeVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32,
                },
            ],
        }];

        // 4a. Single-hit floor drop-shadow mask pipeline (`0x5a7c90`, `SH2-423`) writing
        //     order-independent `max(alpha)` into `shadow_mask_view` (`Rgba8Unorm`) tested against
        //     `Depth24PlusStencil8` so overlapping `.kg1` triangles never compound to pitch black.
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
        let drop_mask_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PS2 Floor Drop Shadow Max-Alpha Mask Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_drop"),
                buffers: &drop_vb,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_drop_mask"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: super::blur::ShadowBlurPipeline::WORK_FORMAT,
                    blend: Some(max_blend),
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
                format: Self::STENCIL_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: wgpu::StencilState::default(),
                // Exact PS2/PC Z-buffer behavior (`SLUS_202.28` `0x001a4890` / `sh2pc.exe`
                // `FUN_004421b0`): zero depth bias so the drop-shadow plane at `floor_y - 10.0 mm`
                // never pushes closer to the camera over prone hands (`ap84_f2273` Angela, `SH2-440`).
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // 4b. Full-screen single-hit drop-shadow composite onto HDR scene target (`SH2-423`).
        let drop_composite_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("PS2 Single-Hit Drop Shadow Composite Layout"),
                bind_group_layouts: &[mask_bind_group_layout, &darken_bind_group_layout],
                push_constant_ranges: &[],
            });
        let drop_composite_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("PS2 Floor Drop Shadow Single-Hit Composite Pipeline"),
                layout: Some(&drop_composite_layout),
                vertex: wgpu::VertexState {
                    module: &drop_composite_shader,
                    entry_point: Some("vs_fullscreen"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &drop_composite_shader,
                    entry_point: Some("fs_drop_composite"),
                    targets: &[
                        Some(wgpu::ColorTargetState {
                            format: hdr_color_format,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: super::blur::ShadowBlurPipeline::WORK_FORMAT,
                            blend: Some(max_blend),
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                    ],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        Self {
            depth_prepass_pipeline,
            skeletal_depth_prepass_pipeline,
            volume_stencil_pipeline,
            darken_quad_pipeline,
            drop_mask_pipeline,
            drop_composite_pipeline,
            darken_bind_group_layout,
        }
    }
}

mod passes;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_darken_uniforms_alignment() {
        assert_eq!(std::mem::size_of::<ShadowDarkenUniforms>(), 32);
        assert_eq!(std::mem::align_of::<ShadowDarkenUniforms>(), 4);
    }
}
