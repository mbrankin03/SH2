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

/// Uniform buffer controlling shadow darkening opacity & tint (`16` bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ShadowDarkenUniforms {
    /// Shadow tint RGB (`[0.0, 0.0, 0.0]` for pure dark shadow) and alpha opacity (`w`, e.g. `170/255`).
    pub color_opacity: [f32; 4],
}

impl Default for ShadowDarkenUniforms {
    fn default() -> Self {
        Self {
            color_opacity: [0.0, 0.0, 0.0, 170.0 / 255.0],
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
    /// Direct floor drop-shadow pipeline (depth-tested against `Depth32Float`, `ALPHA_BLENDING`).
    pub drop_shadow_pipeline: wgpu::RenderPipeline,
    /// Bind group layout for `ShadowDarkenUniforms` (`@group(1) @binding(0)`).
    pub darken_bind_group_layout: wgpu::BindGroupLayout,
}

impl StencilShadowPipeline {
    /// Depth+stencil format used for authentic two-pass stencil shadow volume counting.
    pub const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

    pub(crate) const WGSL_VOLUME_SHADER: &'static str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

struct ShadowDarkenUniforms {
    color_opacity: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(1) @binding(0) var<uniform> darken: ShadowDarkenUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
};

struct DropVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) alpha: f32,
};

struct DropVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) alpha: f32,
};

@vertex
fn vs_volume(in: VertexInput) -> @builtin(position) vec4<f32> {
    return camera.view_proj * vec4<f32>(in.position, 1.0);
}

@vertex
fn vs_drop(in: DropVertexInput) -> DropVertexOutput {
    var out: DropVertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.alpha = in.alpha;
    return out;
}

@fragment
fn fs_drop(in: DropVertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(darken.color_opacity.rgb, darken.color_opacity.a * in.alpha);
}

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_darken() -> @location(0) vec4<f32> {
    return darken.color_opacity;
}
"#;

    pub(crate) const WGSL_SKELETAL_DEPTH_SHADER: &'static str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

struct SkeletonBones {
    matrices: array<mat4x4<f32>, 128>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(1) @binding(0) var<uniform> skeleton: SkeletonBones;

struct SkeletalDepthInput {
    @location(0) position: vec3<f32>,
    @location(3) bone_indices: vec4<u32>,
    @location(4) weights: vec4<f32>,
};

@vertex
fn vs_skeletal_depth(in: SkeletalDepthInput) -> @builtin(position) vec4<f32> {
    let w = in.weights;
    let b = in.bone_indices;
    let skin = skeleton.matrices[b.x] * w.x
             + skeleton.matrices[b.y] * w.y
             + skeleton.matrices[b.z] * w.z
             + skeleton.matrices[b.w] * w.w;
    let skinned_pos = skin * vec4<f32>(in.position, 1.0);
    return camera.view_proj * vec4<f32>(skinned_pos.xyz, 1.0);
}
"#;

    /// Creates the two-pass stencil shadow volume and floor drop-shadow GPU pipelines.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        hdr_color_format: wgpu::TextureFormat,
        scene_depth_format: wgpu::TextureFormat,
        camera_bind_group_layout: &wgpu::BindGroupLayout,
        bone_bind_group_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PS2 Stencil & Drop Shadow Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_VOLUME_SHADER.into()),
        });
        let skeletal_depth_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PS2 Stencil Shadow Skeletal Depth Prepass Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SKELETAL_DEPTH_SHADER.into()),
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

        // 2. Z-fail two-sided stencil counting (back faces increment on depth fail, front faces decrement)
        let volume_stencil_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("PS2 Two-Pass Stencil Shadow Volume Pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_volume"),
                    buffers: &vol_vb,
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
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::Greater,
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
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

        // 3. Fullscreen darkening quad where stencil != 0 (`0x445540`)
        let darken_quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PS2 Stencil Shadow Darkening Quad Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_darken"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_color_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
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

        // 4. Floor drop-shadow pipeline (`0x5a7c90`) targeting main HDR color + Depth32Float
        let drop_shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PS2 Floor Drop Shadow Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_drop"),
                buffers: &drop_vb,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_drop"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_color_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
                format: scene_depth_format,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            depth_prepass_pipeline,
            skeletal_depth_prepass_pipeline,
            volume_stencil_pipeline,
            darken_quad_pipeline,
            drop_shadow_pipeline,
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
        assert_eq!(std::mem::size_of::<ShadowDarkenUniforms>(), 16);
        assert_eq!(std::mem::align_of::<ShadowDarkenUniforms>(), 4);
    }
}
