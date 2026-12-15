//! Subtractive & alpha-blended 3D/floor-decal pipeline for `Effect2/hh_class_blood_*.c`
//! (`SLUS_202.28` `0x00253b00..0x00257750`, `data/pic/effect/bloodtex0.tbn2`).

use bytemuck::{Pod, Zeroable};
use sh2_core::effects::{BloodQuadKind, BloodQuadRenderItem};

/// Maximum simultaneous blood quads (billboards + floor decals) in the reusable GPU buffer.
pub const MAX_GPU_BLOOD_QUADS: usize = 512;

/// Evaluates the exact `SLUS_202.28` `sh2gfw_Set_DepthFog` (`0x00175df0`) / `sh2pc.exe`
/// `FUN_00458b80` (`0x00458b80`) visibility multiplier (`1.0 - fog_raw * density`) applied by
/// `Effect2/hh_class_blood_*.c` `Object_Draw` (`0x00253eb0`, `0x00254ea0`, `0x00255c20`).
///
/// Mirrors `BloodEffectPipeline::WGSL_SHADER` for deterministic CPU unit testing (`SH2-243`).
#[must_use]
pub fn blood_depth_fog_visibility(
    z_mm: f32,
    fog_near_mm: f32,
    fog_far_mm: f32,
    fog_min: f32,
    fog_max: f32,
    density: f32,
    curve_type: u32,
) -> f32 {
    if density <= 0.0001 || z_mm <= 0.001 {
        return 1.0;
    }
    let fmin = fog_min.min(fog_max);
    let fmax = fog_min.max(fog_max);
    let span = (fog_far_mm - fog_near_mm).max(1e-4);
    let curve_kind = curve_type & crate::fog::FOG_CURVE_KIND_MASK;
    let fog_raw = if curve_kind == 0 && fog_near_mm > 1e-4 && fog_far_mm > fog_near_mm + 1e-4 {
        let persp_fa = (fog_far_mm * fog_near_mm * (fmin - fmax)) / span;
        let persp_fb = (fog_far_mm * fmax - fog_near_mm * fmin) / span;
        (persp_fa / z_mm.max(1e-4) + persp_fb).clamp(0.0, 1.0)
    } else {
        let linear_t = ((z_mm - fog_near_mm) / span).clamp(0.0, 1.0);
        let curved = match curve_kind {
            1 => fmin + (fmax - fmin) * (1.0 - (-3.0 * linear_t).exp()),
            2 => fmin + (fmax - fmin) * (1.0 - (-4.0 * linear_t * linear_t).exp()),
            _ => fmin + (fmax - fmin) * linear_t,
        };
        curved.clamp(0.0, 1.0)
    };
    1.0 - fog_raw * density.clamp(0.0, 1.0)
}

/// Exact 8-spoke polar radius profiles extracted from `SLUS_202.28` `hh_class_blood_02.c`
/// `_vertex_info_list` (`0x0036de70`, `0x0036def0`, `0x0036e030`, `0x0036e0d0`) at angles
/// `0°, 45°, 90°, 135°, 180°, 225°, 270°, 315°` around `(0, 0)`.
pub const BLOOD_02_POOL_SPOKE_RADII: [[f32; 8]; 4] = [
    [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    [0.800, 1.425, 1.675, 1.550, 0.925, 1.300, 1.300, 0.800],
    [0.400, 1.025, 1.275, 1.150, 0.525, 0.900, 0.900, 0.400],
];

/// Evaluates the exact `SLUS_202.28` `mdl_SpecularMappingMakeTexture` (`0x0012f0c0`) radial pool
/// mask (`pow(sqrt(clamp(1 - r^2, 0, 1)), 8.0) = (1 - r^2)^4`) warped by the organic 8-spoke
/// `hh_class_blood_02.c` `_vertex_info_list` (`0x0036e170`) contour for `shape_variant` (`0..4`).
///
/// Mirrors `BloodEffectPipeline::WGSL_SHADER` for deterministic CPU unit testing (`SH2-307`).
#[must_use]
pub fn blood_pool_specular_mask(local_xz: [f32; 2], shape_variant: u8) -> f32 {
    let r = (local_xz[0] * local_xz[0] + local_xz[1] * local_xz[1]).sqrt();
    let v_idx = usize::from(shape_variant & 3);
    let radii = &BLOOD_02_POOL_SPOKE_RADII[v_idx];
    let spoke_r = if v_idx < 2 || r <= 1e-5 {
        1.0
    } else {
        let mut ang = local_xz[1].atan2(local_xz[0]);
        if ang < 0.0 {
            ang += std::f32::consts::TAU;
        }
        let sector_f = ang * (8.0 / std::f32::consts::TAU);
        let i0 = (sector_f.floor() as usize) & 7;
        let i1 = (i0 + 1) & 7;
        let frac = sector_f - sector_f.floor();
        radii[i0] * (1.0 - frac) + radii[i1] * frac
    };
    let rn = r / spoke_r.max(1e-4);
    let d = (1.0 - rn * rn).clamp(0.0, 1.0);
    let d2 = d * d;
    d2 * d2
}

/// Maps a normalized blood quad corner `corner = [cx, cy]` in `[-1.0, 1.0]`
/// (`cx = ±1` -> local `±X`; `cy = +1` -> local `+Z` toes / billboard top, `cy = -1` -> `-Z` heel)
/// to atlas coordinates `[u, v]` inside `uv_rect = [u_min, v_min, u_max, v_max]`.
///
/// Matches `BloodEffectPipeline::WGSL_SHADER` and `SLUS_202.28` `_vertex_info_list`
/// (`0x0036e620`) + `_square_0x_stq_list` (`0x0036e4c0..0x0036e5b0`).
#[must_use]
pub fn blood_quad_corner_uv(corner: [f32; 2], uv_rect: [f32; 4]) -> [f32; 2] {
    let tx = corner[0] * 0.5 + 0.5;
    let ty = 0.5 - corner[1] * 0.5;
    [
        uv_rect[0] + (uv_rect[2] - uv_rect[0]) * tx,
        uv_rect[1] + (uv_rect[3] - uv_rect[1]) * ty,
    ]
}

/// Instanced blood quad record for [`BloodEffectPipeline`] (`64` bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuBloodQuad {
    /// World-space center `(x, y, z)` in PS2 mm and Y-rotation `yaw_rad` in `w`.
    pub pos_yaw: [f32; 4],
    /// Half-extents `(hx, hz)` in PS2 mm, `kind_code` (`0.0`=FloorDecal, `1.0`=Billboard,
    /// `2.0`=ExpandingPool) in `z`, and `shape_variant` (`0..3`) in `w`.
    pub extents_kind: [f32; 4],
    /// Sub-atlas UV rect `[u_min, v_min, u_max, v_max]` in `bloodtex0.tbn2`.
    pub uv_rect: [f32; 4],
    /// Normalized RGB color and alpha `As` (`alpha_gs / 128.0`) in `w`.
    pub color_alpha: [f32; 4],
}

impl GpuBloodQuad {
    /// Converts a [`BloodQuadRenderItem`] from `sh2-core` into a GPU instance record.
    #[must_use]
    pub fn from_render_item(item: &BloodQuadRenderItem) -> Self {
        let (kind_code, shape_variant) = match item.kind {
            BloodQuadKind::FloorDecal => (0.0, 0.0),
            BloodQuadKind::Billboard => (1.0, 0.0),
            BloodQuadKind::ExpandingPool { shape_variant } => (2.0, f32::from(shape_variant & 3)),
        };
        Self {
            pos_yaw: [
                item.position_mm.x,
                item.position_mm.y,
                item.position_mm.z,
                item.yaw_rad,
            ],
            extents_kind: [
                item.half_extents_mm[0],
                item.half_extents_mm[1],
                kind_code,
                shape_variant,
            ],
            uv_rect: item.uv_rect,
            color_alpha: [
                item.color_rgb[0],
                item.color_rgb[1],
                item.color_rgb[2],
                item.alpha,
            ],
        }
    }
}

/// Subtractive (`Cd - Cs * As`, PS2 GS `ALPHA_1 = 0x8000000042`) and non-subtractive fallback
/// pipeline for `Effect2` blood pools, hit sprays, falling drops, and bloody footprints.
pub struct BloodEffectPipeline {
    pub subtractive_pipeline: wgpu::RenderPipeline,
    pub alpha_pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl BloodEffectPipeline {
    pub(crate) const WGSL_SHADER: &'static str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

struct FogUniforms {
    fog_color: vec4<f32>,
    fog_near: f32,
    fog_far: f32,
    density: f32,
    time: f32,
    step_count: u32,
    curve_type: u32,
    speed_mult: f32,
    ambient_fog_coupling: f32,
    layer1_uv_scale: vec4<f32>,
    layer2_params: vec4<f32>,
    layer_transparencies: vec4<f32>,
    shadow_view_proj: mat4x4<f32>,
    depth_fog_params: vec4<f32>,
    screen_fog_uv: vec4<f32>,
    wind_vec: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var blood_tex: texture_2d<f32>;
@group(0) @binding(2) var blood_sampler: sampler;
@group(0) @binding(3) var<uniform> fog: FogUniforms;

struct InstanceInput {
    @location(0) pos_yaw: vec4<f32>,
    @location(1) extents_kind: vec4<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color_alpha: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color_alpha: vec4<f32>,
    @location(2) pool_local_and_kind: vec4<f32>,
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
    let center = inst.pos_yaw.xyz;
    let yaw = inst.pos_yaw.w;
    let hx = inst.extents_kind.x;
    let hz = inst.extents_kind.y;
    let kind_code = inst.extents_kind.z;
    let is_billboard = kind_code > 0.5 && kind_code < 1.5;
    let is_pool = kind_code >= 1.5;
    // Variants 2 & 3 of `hh_class_blood_02.c` (`0x0036e030`) extend up to `1.675` along +Z.
    let pool_pad = select(1.0, 1.7, is_pool);

    var world_pos: vec3<f32>;
    if (is_billboard) {
        let raw_to_cam = camera.cam_pos.xyz - center;
        let to_cam_len = length(raw_to_cam);
        let to_cam = select(vec3<f32>(0.0, 0.0, 1.0), raw_to_cam / to_cam_len, to_cam_len > 1e-4);
        let world_up = select(vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(to_cam.y) > 0.99);
        let raw_right = cross(world_up, to_cam);
        let right_len = length(raw_right);
        let right = select(vec3<f32>(1.0, 0.0, 0.0), raw_right / right_len, right_len > 1e-4);
        let up = cross(to_cam, right);
        world_pos = center + right * (c.x * hx) + up * (c.y * hz);
    } else {
        let sin_y = sin(yaw);
        let cos_y = cos(yaw);
        let lx = c.x * hx * pool_pad;
        let lz = c.y * hz * pool_pad;
        let rx = lx * cos_y + lz * sin_y;
        let rz = -lx * sin_y + lz * cos_y;
        // Small -2.0 mm Y-down bias to prevent z-fighting with room floor polygons
        world_pos = vec3<f32>(center.x + rx, center.y - 2.0, center.z + rz);
    }

    // `SLUS_202.28` `_vertex_info_list` (`0x0036e620`) + `_square_0x_stq_list` (`0x0036e4c0..0x0036e5b0`):
    // `c.x = ±1` -> `u_min`/`u_max`; `c.y = +1` (+Z forward toes / billboard top) -> `v_min`,
    // `c.y = -1` (-Z heel / billboard bottom) -> `v_max`.
    let u = mix(inst.uv_rect.x, inst.uv_rect.z, c.x * 0.5 + 0.5);
    let v = mix(inst.uv_rect.y, inst.uv_rect.w, 0.5 - c.y * 0.5);

    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(world_pos, 1.0);
    out.uv = vec2<f32>(u, v);
    out.pool_local_and_kind = vec4<f32>(c.x * pool_pad, c.y * pool_pad, kind_code, inst.extents_kind.w);

    // PS2 `Object_Draw` (`hh_class_blood_00.c` `0x00253eb0`, `02.c` `0x00254ea0`, `footmark_00.c` `0x00255c20`):
    // scales RGBA by `clamp(FogParameter_A + (1/z) * FogParameter_B, 0, 255) / 255.0` using the
    // exact `sh2gfw_Set_DepthFog` (`0x00175df0`) / `sh2pc.exe` `FUN_00458b80` (`0x00458b80`) curve
    // clamped to `[0.0, 1.0]` (`SH2-194`, `SH2-243`), drawn post-`FogComputePipeline` onto
    // `fog_color_view` so blood is never double-fogged and renders above `BatchGroup::Decal`.
    var fog_vis = 1.0;
    let curve_kind = fog.curve_type & 0xFFu;
    let use_radial = (fog.curve_type & 0x100u) != 0u;
    let z = select(out.clip_position.w, length(world_pos - camera.cam_pos.xyz), use_radial);
    if (fog.density > 0.0001 && z > 0.001) {
        let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
        let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
        let span = max(1e-4, fog.fog_far - fog.fog_near);
        var fog_raw = 0.0;
        if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
            let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
            let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
            fog_raw = clamp(persp_fa / max(z, 1e-4) + persp_fb, 0.0, 1.0);
        } else {
            let linear_t = clamp((z - fog.fog_near) / span, 0.0, 1.0);
            if (curve_kind == 1u) {
                fog_raw = clamp(mix(fog_min, fog_max, 1.0 - exp(-3.0 * linear_t)), 0.0, 1.0);
            } else if (curve_kind == 2u) {
                fog_raw = clamp(mix(fog_min, fog_max, 1.0 - exp(-4.0 * linear_t * linear_t)), 0.0, 1.0);
            } else {
                fog_raw = clamp(mix(fog_min, fog_max, linear_t), 0.0, 1.0);
            }
        }
        fog_vis = 1.0 - fog_raw * clamp(fog.density, 0.0, 1.0);
    }
    out.color_alpha = inst.color_alpha * fog_vis;
    return out;
}

fn pool_spoke_radius(ang_rad: f32, variant: u32) -> f32 {
    if (variant < 2u) {
        return 1.0;
    }
    var r2 = array<f32, 8>(0.800, 1.425, 1.675, 1.550, 0.925, 1.300, 1.300, 0.800);
    var r3 = array<f32, 8>(0.400, 1.025, 1.275, 1.150, 0.525, 0.900, 0.900, 0.400);
    var a = ang_rad;
    if (a < 0.0) {
        a = a + 6.2831853;
    }
    let sector_f = a * (8.0 / 6.2831853);
    let i0 = u32(floor(sector_f)) & 7u;
    let i1 = (i0 + 1u) & 7u;
    let frac = sector_f - floor(sector_f);
    if (variant == 2u) {
        return mix(r2[i0], r2[i1], frac);
    }
    return mix(r3[i0], r3[i1], frac);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (in.pool_local_and_kind.z >= 1.5) {
        // `SLUS_202.28` `HH_Class_Prefix_Blood_02` (`0x00255130`) -> `sh2_SpecularMappingTEX0`
        // (`0x0012f0a0`) / `mdl_SpecularMappingMakeTexture` (`0x0012f0c0`): `pow(sqrt(1 - r^2), 8)`.
        let p = in.pool_local_and_kind.xy;
        let r = length(p);
        let variant = u32(round(in.pool_local_and_kind.w)) & 3u;
        let spoke_r = select(pool_spoke_radius(atan2(p.y, p.x), variant), 1.0, r <= 1e-5);
        let rn = r / max(spoke_r, 1e-4);
        let d = clamp(1.0 - rn * rn, 0.0, 1.0);
        let d2 = d * d;
        let mask = d2 * d2;
        let alpha = mask * in.color_alpha.a;
        if (alpha < 0.004) {
            discard;
        }
        return vec4<f32>(in.color_alpha.rgb, alpha);
    }
    let tex = textureSample(blood_tex, blood_sampler, in.uv);
    let alpha = tex.a * in.color_alpha.a;
    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(in.color_alpha.rgb * tex.rgb, alpha);
}
"#;

    /// Creates the subtractive and alpha-blended blood rendering pipelines.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Effect2 Blood Quad Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Effect2 Blood Bind Group Layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Effect2 Blood Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // Note: `blood_bind_group` binds `camera` (0), `blood_tex` (1), `blood_sampler` (2), `fog` (3).
        let vertex_buffers = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuBloodQuad>() as wgpu::BufferAddress,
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
            ],
        }];

        // PS2 GS `ALPHA_1 = 0x8000000042`: `Cd - Cs * As` (ReverseSubtract)
        let subtractive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::ReverseSubtract,
            },
            alpha: wgpu::BlendComponent::OVER,
        };

        let make_pipeline = |label: &'static str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &vertex_buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::GreaterEqual,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let subtractive_pipeline = make_pipeline(
            "Effect2 Blood Subtractive Pipeline (0x8000000042)",
            subtractive_blend,
        );
        let alpha_pipeline = make_pipeline(
            "Effect2 Blood Alpha Fallback Pipeline",
            wgpu::BlendState::ALPHA_BLENDING,
        );

        Self {
            subtractive_pipeline,
            alpha_pipeline,
            bind_group_layout,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::effects::blood::BLOOD_FOOTMARK_UV_RECTS;

    #[test]
    fn blood_quad_corner_uv_matches_slus_vertex_info_and_stq_tables() {
        // Verify WGSL shader uses the same V-flip formula (`0.5 - c.y * 0.5`) as the pure helper.
        assert!(
            BloodEffectPipeline::WGSL_SHADER
                .contains("let v = mix(inst.uv_rect.y, inst.uv_rect.w, 0.5 - c.y * 0.5);"),
            "WGSL_SHADER must match blood_quad_corner_uv V-flip mapping"
        );

        // SLUS_202.28 _vertex_info_list (0x0036e620) + _square_0x_stq_list (0x0036e4c0..0x0036e5b0):
        //   v0 (-110, 0, +120) -> corner (-1, +1) (+Z toes) -> (u_min, v_min)
        //   v1 (-110, 0, -120) -> corner (-1, -1) (-Z heel) -> (u_min, v_max)
        //   v2 (+110, 0, +120) -> corner (+1, +1) (+Z toes) -> (u_max, v_min)
        //   v3 (+110, 0, -120) -> corner (+1, -1) (-Z heel) -> (u_max, v_max)
        for side_rects in &BLOOD_FOOTMARK_UV_RECTS {
            for &uv_rect in side_rects {
                let [u_min, v_min, u_max, v_max] = uv_rect;
                assert_eq!(blood_quad_corner_uv([-1.0, 1.0], uv_rect), [u_min, v_min]);
                assert_eq!(blood_quad_corner_uv([-1.0, -1.0], uv_rect), [u_min, v_max]);
                assert_eq!(blood_quad_corner_uv([1.0, 1.0], uv_rect), [u_max, v_min]);
                assert_eq!(blood_quad_corner_uv([1.0, -1.0], uv_rect), [u_max, v_max]);
            }
        }
    }

    #[test]
    fn blood_depth_fog_visibility_matches_sh2gfw_set_depth_fog_cb54_bounds() {
        // `cb54` Vachss Rd tunnel: `fog_near = 3000 mm`, `fog_far = 5500 mm`, `curve_type = 0`
        // (PS2 hyperbolic `sh2gfw_Set_DepthFog` `0x00175df0`).
        let near_vis = blood_depth_fog_visibility(2500.0, 3000.0, 5500.0, 0.0, 1.0, 1.0, 0);
        assert!(
            (near_vis - 1.0).abs() < 1e-5,
            "closer than fog_near must have full visibility (got {near_vis})"
        );
        let mid_vis = blood_depth_fog_visibility(4000.0, 3000.0, 5500.0, 0.0, 1.0, 1.0, 0);
        assert!(
            mid_vis > 0.35 && mid_vis < 0.55,
            "mid-band hyperbolic visibility should decay smoothly (got {mid_vis})"
        );
        let far_vis = blood_depth_fog_visibility(5500.0, 3000.0, 5500.0, 0.0, 1.0, 1.0, 0);
        assert!(
            far_vis.abs() < 1e-5,
            "at fog_far visibility must reach 0.0 (got {far_vis})"
        );
        // Reversed (fog_min > fog_max) arguments must remain safely ordered & clamped to [0, 1].
        let rev_mid = blood_depth_fog_visibility(4000.0, 3000.0, 5500.0, 1.0, 0.0, 1.0, 0);
        assert!((rev_mid - mid_vis).abs() < 1e-5);
        // Disabled fog (`density == 0`) always returns 1.0.
        assert_eq!(
            blood_depth_fog_visibility(10_000.0, 3000.0, 5500.0, 0.0, 1.0, 0.0, 0),
            1.0
        );
    }

    #[test]
    fn blood_pool_spoke_radii_match_wgsl_shader_literals() {
        let fmt_arr = |arr: &[f32; 8]| {
            arr.iter()
                .map(|v| format!("{v:.3}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let r2 = fmt_arr(&BLOOD_02_POOL_SPOKE_RADII[2]);
        let r3 = fmt_arr(&BLOOD_02_POOL_SPOKE_RADII[3]);
        assert!(
            BloodEffectPipeline::WGSL_SHADER.contains(&r2),
            "WGSL r2 spoke array out of sync with BLOOD_02_POOL_SPOKE_RADII[2]: {r2}"
        );
        assert!(
            BloodEffectPipeline::WGSL_SHADER.contains(&r3),
            "WGSL r3 spoke array out of sync with BLOOD_02_POOL_SPOKE_RADII[3]: {r3}"
        );
    }
}
