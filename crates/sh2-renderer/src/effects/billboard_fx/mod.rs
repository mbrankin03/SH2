//! Unified instanced 3D billboard & oriented-quad GPU pipeline for `SH2-100` effects:
//! - Angela's staircase fire (`fire00.tbn2`, `flame003.tbn2`) & smoke (`ef_smoke.c`)
//! - Flooded corridor ripples (`water00.tbn2`..`water40.tbn2`), splashes (`sprash.tbn2`), rain streaks
//! - Brass shell casings (`ef_cartridge.c`), metallic impact sparks (`spark.tbn2`), glass shards (`glas03.tbn2`)

mod quads;

pub use quads::GpuFxQuad;

/// Maximum simultaneous `SH2-100` FX quads (additive + alpha) in the reusable GPU buffer
/// (`math-derived`: 2× headroom above `ru21`'s `1,546` total Effect2 flame+smoke quads plus active
/// combat/water/rain/insect FX so no emitter is ever silently truncated).
pub const MAX_GPU_FX_QUADS: usize = 4096;

/// Number of per-sheet texture bind-group slots for [`BillboardFxPipeline`] (`math-derived`:
/// cardinality of [`FxTextureSlot`], covering `SLUS_202.28` `_TextureInfomeation_Table`
/// `0x00371420` effect sheets plus `SolidWhite`).
pub const FX_TEXTURE_SLOT_COUNT: usize = 9;

/// Texture sheet slot for [`BillboardFxPipeline`] per-batch bind-group switching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum FxTextureSlot {
    Fire = 0,
    Smoke = 1,
    Water = 2,
    Splash = 3,
    Spark = 4,
    Glass = 5,
    /// `data/pic/effect/fly1.tbn2` 2×2 sprite sheet (`enEfctDrawInsect` `SLUS 0x0014f440`, `SH2-102`).
    Insect = 6,
    /// Untextured 1×1 opaque white texture for flat-shaded brass shell casings (`ef_cartridge.c`
    /// `PRIM = 0x24`) and solid quads.
    SolidWhite = 7,
    /// `data/pic/effect/msi00.tbn2` squashed Creeper 2D floor decal (`enEfctSetTYU2DTex`
    /// `SLUS_202.28` `0x00150b10` index `0x13`, `SH2-398`).
    SquashedCreeper = 8,
}

/// Recorded draw range `(slot, first_instance, instance_count)` for a single `.tbn2` sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FxDrawRange {
    pub slot: FxTextureSlot,
    pub start: u32,
    pub count: u32,
}

/// Per-frame additive & alpha-blended draw ranges grouped by [`FxTextureSlot`], plus a reusable
/// staging buffer for zero-allocation GPU uploads (`SH2-296`).
#[derive(Debug, Clone, Default)]
pub struct FxDrawBatches {
    pub additive: Vec<FxDrawRange>,
    pub alpha: Vec<FxDrawRange>,
    /// Depth-tested alpha-blended FX ranges rendered AFTER depth fog (`D3DRS_FOGENABLE = 0`,
    /// e.g. `ru73` Vanilla stairwell black pit cover quad `sh2pc.exe` `0x004413ad..0x0044159d`),
    /// sharing `billboard_fx_alpha_buffer` after [`Self::alpha`].
    pub post_fog_alpha: Vec<FxDrawRange>,
    pub staged_scratch: Vec<GpuFxQuad>,
}

impl FxDrawBatches {
    /// Packs `batches` into `out_ranges` and `staged` in place, reusing existing `Vec` capacities
    /// without per-frame heap allocations (`SH2-296`).
    pub fn pack_ranges_into(
        batches: &[(FxTextureSlot, &[GpuFxQuad])],
        out_ranges: &mut Vec<FxDrawRange>,
        staged: &mut Vec<GpuFxQuad>,
    ) {
        out_ranges.clear();
        staged.clear();
        Self::append_ranges_into(batches, out_ranges, staged);
    }

    /// Appends `batches` into `out_ranges` and `staged` without clearing `staged`, allowing
    /// multiple draw-phase range lists to share a single GPU instance buffer upload.
    pub fn append_ranges_into(
        batches: &[(FxTextureSlot, &[GpuFxQuad])],
        out_ranges: &mut Vec<FxDrawRange>,
        staged: &mut Vec<GpuFxQuad>,
    ) {
        out_ranges.clear();
        for &(slot, quads) in batches {
            let remaining = MAX_GPU_FX_QUADS.saturating_sub(staged.len());
            let count = quads.len().min(remaining);
            if count == 0 {
                continue;
            }
            let start = staged.len() as u32;
            staged.extend_from_slice(&quads[..count]);
            out_ranges.push(FxDrawRange {
                slot,
                start,
                count: count as u32,
            });
        }
    }
}

/// Depth-tested additive & alpha-blended 3D effect quad pipeline (`SH2-100`), including
/// stenciled planar-mirror variants (`Depth24PlusStencil8`, `stencil == 1`) so 3D brass shell
/// casings (`SLUS_202.28` `efCartridgeDrawCart` `0x002230e0:647-674,781-899`, `sh2pc.exe`
/// `FUN_004f0910` `0x004f0910:670-685,725-731`) and other FX reflect cleanly in mirror rooms
/// (`er01`, `ap84`, `th09`).
pub struct BillboardFxPipeline {
    pub pipeline_additive: wgpu::RenderPipeline,
    pub pipeline_alpha: wgpu::RenderPipeline,
    pub mirror_pipeline_additive: wgpu::RenderPipeline,
    pub mirror_pipeline_alpha: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl BillboardFxPipeline {
    pub(crate) const WGSL_SHADER: &'static str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var fx_tex: texture_2d<f32>;
@group(0) @binding(2) var fx_sampler: sampler;

struct InstanceInput {
    @location(0) pos_mode: vec4<f32>,
    @location(1) basis_x: vec4<f32>,
    @location(2) basis_y: vec4<f32>,
    @location(3) uv_rect: vec4<f32>,
    @location(4) color_alpha: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color_alpha: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceInput) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let c = corners[vid];

    var offset: vec3<f32>;
    if (inst.pos_mode.w < 0.5) {
        let raw_to_cam = camera.cam_pos.xyz - inst.pos_mode.xyz;
        let to_cam_len = length(raw_to_cam);
        let to_cam = select(vec3<f32>(0.0, 0.0, 1.0), raw_to_cam / to_cam_len, to_cam_len > 1e-4);
        let world_up = select(vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(to_cam.y) > 0.99);
        let raw_right = cross(world_up, to_cam);
        let right_len = length(raw_right);
        let right = select(vec3<f32>(1.0, 0.0, 0.0), raw_right / right_len, right_len > 1e-4);
        let up = cross(to_cam, right);
        offset = right * (c.x * inst.basis_x.x) + up * (c.y * inst.basis_x.y);
    } else {
        offset = inst.basis_x.xyz * c.x + inst.basis_y.xyz * c.y;
    }

    let world_pos = inst.pos_mode.xyz + offset;
    let u = mix(inst.uv_rect.x, inst.uv_rect.z, c.x * 0.5 + 0.5);
    let v = mix(inst.uv_rect.y, inst.uv_rect.w, c.y * 0.5 + 0.5);

    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(world_pos, 1.0);
    out.uv = vec2<f32>(u, v);
    out.color_alpha = inst.color_alpha;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(fx_tex, fx_sampler, in.uv);
    let alpha = tex.a * in.color_alpha.a;
    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(tex.rgb * in.color_alpha.rgb, alpha);
}
"#;

    /// Builds both additive and alpha-blended FX pipelines sharing the same shader and layout.
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Billboard FX Shader (SH2-100)"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Billboard FX Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Billboard FX Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let make_pipeline = |label: &str,
                             blend: wgpu::BlendState,
                             target_depth_format: wgpu::TextureFormat,
                             stencil: wgpu::StencilState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuFxQuad>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 0,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 16,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 32,
                                shader_location: 2,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 48,
                                shader_location: 3,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 64,
                                shader_location: 4,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                        ],
                    }],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_format,
                        blend: Some(blend),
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
                    format: target_depth_format,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::GreaterEqual,
                    stencil,
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };

        let mirror_stencil_face = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Equal,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: wgpu::StencilOperation::Keep,
        };
        let mirror_stencil = wgpu::StencilState {
            front: mirror_stencil_face,
            back: mirror_stencil_face,
            read_mask: 0xFF,
            write_mask: 0x00,
        };

        Self {
            pipeline_additive: make_pipeline(
                "Billboard FX Additive Pipeline",
                additive_blend,
                depth_format,
                wgpu::StencilState::default(),
            ),
            pipeline_alpha: make_pipeline(
                "Billboard FX Alpha Pipeline",
                wgpu::BlendState::ALPHA_BLENDING,
                depth_format,
                wgpu::StencilState::default(),
            ),
            mirror_pipeline_additive: make_pipeline(
                "Billboard FX Mirror Additive Pipeline",
                additive_blend,
                wgpu::TextureFormat::Depth24PlusStencil8,
                mirror_stencil.clone(),
            ),
            mirror_pipeline_alpha: make_pipeline(
                "Billboard FX Mirror Alpha Pipeline",
                wgpu::BlendState::ALPHA_BLENDING,
                wgpu::TextureFormat::Depth24PlusStencil8,
                mirror_stencil,
            ),
            bind_group_layout,
        }
    }
}

#[cfg(test)]
mod tests;
