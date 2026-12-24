//! Unified instanced 3D billboard & oriented-quad GPU pipeline for `SH2-100` effects:
//! - Angela's staircase fire (`fire00.tbn2`, `flame003.tbn2`) & smoke (`ef_smoke.c`)
//! - Flooded corridor ripples (`water00.tbn2`..`water40.tbn2`), splashes (`sprash.tbn2`), rain streaks
//! - Brass shell casings (`ef_cartridge.c`), metallic impact sparks (`spark.tbn2`), glass shards (`glas03.tbn2`)

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3};
use sh2_core::ai::creatures::insects::{
    insect_uv_quadrant, AmbientFlyController, RoomInsectController, INSECT_BILLBOARD_SIZE_MM,
};
use sh2_core::effects::{
    eval_glass_piece_rgba, BrokenGlassParticle, FireEmber, FlameParticle, GlassPieceShape,
    GlassShard, ImpactSpark, RainDrop, SmokeParticle, WaterPoolRipple, FLAME_UV_QUADRANTS,
    GLASS_PIECE_HALF_SIZE_MM, RAIN_STREAK_LEN_MM, WATER_POOL_UV_GRID,
};

/// Maximum simultaneous `SH2-100` FX quads (additive + alpha) in the reusable GPU buffer.
pub const MAX_GPU_FX_QUADS: usize = 2048;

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
    /// `PRIM = 0x24`) and native-upgrade fire embers (`SH2-283`).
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

/// Instanced 3D billboard / oriented-quad record for [`BillboardFxPipeline`] (`80` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuFxQuad {
    /// World-space center `(x, y, z)` in PS2 mm and mode in `w`:
    /// `0.0` = camera-facing billboard (`basis_x.xy` = `[half_w, half_h]`),
    /// `1.0` = explicit 3D oriented quad (`basis_x.xyz` = right * half_w, `basis_y.xyz` = up * half_h).
    pub pos_mode: [f32; 4],
    /// Billboard half-extents `[half_w, half_h, 0, 0]` (mode 0) or world right vector (mode 1).
    pub basis_x: [f32; 4],
    /// Unused (mode 0) or world up vector (mode 1).
    pub basis_y: [f32; 4],
    /// Sub-atlas UV rect `[u_min, v_min, u_max, v_max]`.
    pub uv_rect: [f32; 4],
    /// Linear RGBA color & opacity `[r, g, b, a]` in `[0.0, 1.0]`.
    pub color_alpha: [f32; 4],
}

impl GpuFxQuad {
    /// Converts a [`FlameParticle`] (`hh_class_flame_00..03.c`) into an additive billboard quad.
    #[must_use]
    pub fn from_flame(origin: Vec3, p: &FlameParticle) -> Self {
        let pos = origin + p.local_pos + p.world_offset;
        Self {
            pos_mode: [pos.x, pos.y, pos.z, 0.0],
            basis_x: [p.scale, p.scale, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: FLAME_UV_QUADRANTS[usize::from(p.quadrant & 3)],
            color_alpha: [
                (p.rgba[0] / 255.0).clamp(0.0, 1.0),
                (p.rgba[1] / 255.0).clamp(0.0, 1.0),
                (p.rgba[2] / 255.0).clamp(0.0, 1.0),
                (p.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a native-upgrade [`FireEmber`] into a glowing additive billboard quad.
    #[must_use]
    pub fn from_ember(e: &FireEmber) -> Self {
        let alpha = (1.0 - e.age / e.life.max(1e-4)).clamp(0.0, 1.0);
        Self {
            pos_mode: [e.pos.x, e.pos.y, e.pos.z, 0.0],
            basis_x: [e.size_mm, e.size_mm, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [1.0, 0.55, 0.12, alpha],
        }
    }

    /// Converts a [`SmokeParticle`] (`ef_smoke.c`) into an alpha-blended billboard quad.
    #[must_use]
    pub fn from_smoke(p: &SmokeParticle) -> Self {
        Self {
            pos_mode: [p.pos.x, p.pos.y, p.pos.z, 0.0],
            basis_x: [p.size_x * 0.5, p.size_y * 0.5, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: p.uv_rect,
            color_alpha: [
                (p.rgba[0] / 128.0).clamp(0.0, 1.0),
                (p.rgba[1] / 128.0).clamp(0.0, 1.0),
                (p.rgba[2] / 128.0).clamp(0.0, 1.0),
                (p.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`WaterPoolRipple`] (`hh_class_water_pool_00.c`) into a horizontal XZ floor quad.
    #[must_use]
    pub fn from_water_ripple(r: &WaterPoolRipple) -> Self {
        let (s, c) = r.yaw_rad.sin_cos();
        let hw = r.scale_mm[0] * 0.5;
        let hd = r.scale_mm[2] * 0.5;
        Self {
            pos_mode: [r.pos.x, r.pos.y - 4.0, r.pos.z, 1.0],
            basis_x: [c * hw, 0.0, s * hw, 0.0],
            basis_y: [-s * hd, 0.0, c * hd, 0.0],
            uv_rect: WATER_POOL_UV_GRID[usize::from(r.quadrant & 15)],
            color_alpha: [
                (r.rgba[0] / 255.0).clamp(0.0, 1.0),
                (r.rgba[1] / 255.0).clamp(0.0, 1.0),
                (r.rgba[2] / 255.0).clamp(0.0, 1.0),
                (r.rgba[3] / 255.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`RainDrop`] (`ef_rain.c`) into a thin vertical streak quad.
    #[must_use]
    pub fn from_rain_drop(d: &RainDrop) -> Self {
        Self {
            pos_mode: [d.pos.x, d.pos.y + RAIN_STREAK_LEN_MM * 0.5, d.pos.z, 0.0],
            basis_x: [2.5, RAIN_STREAK_LEN_MM * 0.5, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [0.55, 0.62, 0.72, 0.45],
        }
    }

    /// Converts an [`ImpactSpark`] (`ef_sparks.c`) into an additive spark billboard (`spark.tbn2`).
    #[must_use]
    pub fn from_spark(s: &ImpactSpark) -> Self {
        Self {
            pos_mode: [s.pos.x, s.pos.y, s.pos.z, 0.0],
            basis_x: [s.size_w * 0.5, s.size_h * 0.5, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [
                (s.rgba[0] / 128.0).clamp(0.0, 1.0),
                (s.rgba[1] / 128.0).clamp(0.0, 1.0),
                (s.rgba[2] / 128.0).clamp(0.0, 1.0),
                (s.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`GlassShard`] (`hh_class_glass_piece_00.c` `0x00258be0`) into a tumbling
    /// `±20.0 mm` dual-shape (`XY`/`XZ`) quad (`glas03.tbn2`) shaded by `SpecularRGBA_Calculator`
    /// (`0x002591b0`).
    #[must_use]
    pub fn from_glass_shard_lit(g: &GlassShard, light_dir: Vec3, view_dir: Vec3) -> Self {
        let t = g.age + g.total_spin_time;
        let rx = g.spin_x * t;
        let ry = g.spin_y * t;
        let rot = Mat3::from_rotation_y(ry) * Mat3::from_rotation_x(rx);
        let (local_x, local_y) = match g.shape {
            GlassPieceShape::Xy => (
                Vec3::new(GLASS_PIECE_HALF_SIZE_MM, 0.0, 0.0),
                Vec3::new(0.0, GLASS_PIECE_HALF_SIZE_MM, 0.0),
            ),
            GlassPieceShape::Xz => (
                Vec3::new(GLASS_PIECE_HALF_SIZE_MM, 0.0, 0.0),
                Vec3::new(0.0, 0.0, GLASS_PIECE_HALF_SIZE_MM),
            ),
        };
        let right = rot * local_x;
        let up = rot * local_y;
        let world_normal = (rot * g.shape.local_normal()).normalize_or_zero();
        let rgba = eval_glass_piece_rgba(light_dir, view_dir, world_normal);
        // `HH_Class_Prefix_GlassPiece_00` (`0x00259220`) binds `TEX0` via `sh2gfw_Get_RegTEX0(..., 1)`
        // (`0x0026b000`, `TFX=0 MODULATE`, `TCC=1 RGBA`) and `ALPHA_1 = 0x8000000044` (standard alpha).
        // Under PS2 GS `MODULATE` (`(T * F) >> 7`), neutral-white is `128.0` (`0x80`).
        Self {
            pos_mode: [g.pos.x, g.pos.y, g.pos.z, 1.0],
            basis_x: [right.x, right.y, right.z, 0.0],
            basis_y: [up.x, up.y, up.z, 0.0],
            uv_rect: g.uv_rect,
            color_alpha: [
                (rgba[0] / 128.0).clamp(0.0, 1.0),
                (rgba[1] / 128.0).clamp(0.0, 1.0),
                (rgba[2] / 128.0).clamp(0.0, 1.0),
                (rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`GlassShard`] (`hh_class_glass_piece_00.c`) using default overhead lighting.
    #[must_use]
    pub fn from_glass_shard(g: &GlassShard) -> Self {
        Self::from_glass_shard_lit(g, Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 0.0, 1.0))
    }

    /// Converts a [`BrokenGlassParticle`] (`Effect/ef_broken_glass.c` `0x0013a8f0..0x0013bc80`)
    /// into a tumbling 3D shard quad (`glas03.tbn2`) shaded by `CalcLightParam` (`0x0013bac0`,
    /// PS2 GS `MODULATE` neutral-white `0x80 = 128.0`).
    #[must_use]
    pub fn from_broken_glass_particle(p: &BrokenGlassParticle, dir_angle: Vec3) -> Self {
        let dir_rot = Mat3::from_rotation_y(dir_angle.y) * Mat3::from_rotation_x(dir_angle.x);
        let shard_rot = Mat3::from_rotation_z(p.rot_rad.z)
            * Mat3::from_rotation_y(p.rot_rad.y)
            * Mat3::from_rotation_x(p.rot_rad.x);
        let rot = dir_rot * shard_rot;
        let half_w = 0.5 * ((p.local_corners[1][0] - p.local_corners[0][0]).abs());
        let half_h = 0.5 * ((p.local_corners[2][1] - p.local_corners[0][1]).abs());
        let right = rot * Vec3::new(half_w, 0.0, 0.0);
        let up = rot * Vec3::new(0.0, half_h, 0.0);
        Self {
            pos_mode: [p.world_pos.x, p.world_pos.y, p.world_pos.z, 1.0],
            basis_x: [right.x, right.y, right.z, 0.0],
            basis_y: [up.x, up.y, up.z, 0.0],
            uv_rect: p.uv_rect,
            color_alpha: [
                (f32::from(p.rgba_u8[0]) / 128.0).clamp(0.0, 1.0),
                (f32::from(p.rgba_u8[1]) / 128.0).clamp(0.0, 1.0),
                (f32::from(p.rgba_u8[2]) / 128.0).clamp(0.0, 1.0),
                (f32::from(p.rgba_u8[3]) / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a single PS2/PC insect billboard (`enEfctDrawInsect` `SLUS_202.28 0x0014f440` /
    /// retail PC `sh2pc.exe` `FUN_004a4b80` `0x004a4b80:3159-3207`) into an alpha-blended
    /// `fly1.tbn2` camera-facing quad (`50.0` mm square in square-pixel `wgpu` matching retail PC
    /// `[-size, +size]` vertices without PS2's `512x448 -> 4:3` pixel-aspect stretch, neutral
    /// `0xffffffff` modulate color, and upright V orientation for `vs_main` `world_up = -Y`,
    /// `SH2-375`).
    #[must_use]
    pub fn from_insect(world_pos: Vec3, anim_frame: u8) -> Self {
        let half = INSECT_BILLBOARD_SIZE_MM * 0.5;
        let [u0, v0, u1, v1] = insect_uv_quadrant(anim_frame);
        Self {
            pos_mode: [world_pos.x, world_pos.y, world_pos.z, 0.0],
            basis_x: [half, half, 0.0, 0.0],
            basis_y: [0.0; 4],
            // `vs_main` maps `c.y = +1.0` (top of billboard along `world_up = (0,-1,0)`) to
            // `uv_rect.w` and `c.y = -1.0` (bottom) to `uv_rect.y`; swap `v0`/`v1` so the
            // moth's wings (`v0`) stay upright at the top of the quad (`SH2-375`).
            uv_rect: [u0, v1, u1, v0],
            color_alpha: [1.0, 1.0, 1.0, 1.0],
        }
    }

    /// Converts a [`RoomInsectController`] (`en_insect.c`) into its 1:1 PS2 dual billboard pair:
    /// primary insect at `ctrl.position` and orbiting companion at `ctrl.companion_position()`
    /// (`enEfctDrawInsect` `SLUS_202.28 0x0014f440`, lines 662–819).
    #[must_use]
    pub fn from_room_insect_pair(ctrl: &RoomInsectController) -> [Self; 2] {
        [
            Self::from_insect(ctrl.position, ctrl.anim_frame),
            Self::from_insect(ctrl.companion_position(), ctrl.anim_frame),
        ]
    }

    /// Converts a [`RoomInsectController`] into its dual billboard pair linearly interpolated
    /// between the previous and current fixed simulation tick by `alpha ∈ [0, 1]` (`SH2-362`).
    #[must_use]
    pub fn from_room_insect_pair_interpolated(
        ctrl: &RoomInsectController,
        alpha: f32,
    ) -> [Self; 2] {
        let (primary, companion) = ctrl.interpolated_positions(alpha);
        [
            Self::from_insect(primary, ctrl.anim_frame),
            Self::from_insect(companion, ctrl.anim_frame),
        ]
    }

    /// Converts an [`AmbientFlyController`] (`en_fly.c`) into a `fly1.tbn2` billboard quad.
    #[must_use]
    pub fn from_ambient_fly(fly: &AmbientFlyController) -> Self {
        Self::from_insect(fly.position, fly.anim_frame)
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
#[path = "billboard_fx_tests.rs"]
mod tests;
