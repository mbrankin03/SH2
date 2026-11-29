// Stage 4 Forest / Cemetery pond water surface shader (`SH2-199`).
//
// Ported 1:1 from `SLUS_202.28` `Effect2/hh_class_water_90.c` `Object_Draw` (`0x00297230`),
// `HH_Class_Prefix_Water_90` (`0x00297ad0`, `TME = 0`, `ALPHA_1 = 0x8000000044`), and
// `sh2pc.exe` `FUN_004d3470` (`0x004d3470`).
//
// Strictly separated modes:
// - `enable_water_reflections == 0.0` (Strict 1:1 Vanilla PS2):
//   Untextured (`TME = 0`) Gouraud-shaded 52×34 wave-grid (`300.0` mm spacing) with exact PS2
//   `Ambient_Color` (`[50, 50, 50, 40]`) + `dot(L, N) * (spotlight_rgb * Light_Base(18) , 50)`,
//   PS2 GS alpha normalization (`alpha / 128.0`), and room distance fog.
// - `enable_water_reflections > 0.5` (Native-Upgrade):
//   Blends mirrored planar reflection from `reflection_tex` perturbed by wave normals.

struct ForestWaterUniforms {
    view_proj: mat4x4<f32>,
    /// xyz = world-space grid origin (`[-16800.0, 3500.0, 2100.0]` mm), w = grid spacing (`300.0` mm).
    origin_spacing: vec4<f32>,
    /// xyz = camera eye world position in PS2 mm, w = unused.
    cam_pos: vec4<f32>,
    /// xyz = negated PS2 light direction (`[-0.7768225, -0.2888876, -0.559206]`), w = unused.
    light_dir: vec4<f32>,
    /// rgb = `spotlight_rgb * Light_Base(18.0)` (0..255 units), a = `light_alpha_110` (`50.0`).
    light_rgba: vec4<f32>,
    /// rgb = `Ambient_Color` (`[50.0, 50.0, 50.0]`), a = `amb_alpha_109` (`40.0`).
    ambient_rgba: vec4<f32>,
    /// rgb = active room fog color, a = fog density/strength (`0.0` disables inline fog).
    fog_color: vec4<f32>,
    /// x = fog_near_mm, y = fog_far_mm, z = enable_water_reflections (0/1), w = reflection_strength.
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_water: ForestWaterUniforms;
@group(0) @binding(1) var<storage, read> grid_heights: array<f32, 1768>;
@group(0) @binding(2) var reflection_tex: texture_2d<f32>;
@group(0) @binding(3) var reflection_samp: sampler;

struct VertexInput {
    @location(0) grid_xy: vec2<u32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) vert_rgba: vec4<f32>,
    @location(3) clip_ndc: vec4<f32>,
};

const GRID_NX: u32 = 52u;
const GRID_NZ: u32 = 34u;

fn sample_height(gx: u32, gz: u32) -> f32 {
    let cx = min(gx, GRID_NX - 1u);
    let cz = min(gz, GRID_NZ - 1u);
    return grid_heights[cx + cz * GRID_NX];
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let gx = in.grid_xy.x;
    let gz = in.grid_xy.y;
    let spacing = u_water.origin_spacing.w;

    let h00 = sample_height(gx, gz);
    // Exact `Object_Draw` (`0x00297230` lines 163-180) forward-difference tangent cross product.
    // Clamp the far boundary edge (`gx == 51` or `gz == 33`) to backward difference to avoid a wrap spike.
    let gx1 = select(gx + 1u, gx - 1u, gx == GRID_NX - 1u);
    let gz1 = select(gz + 1u, gz - 1u, gz == GRID_NZ - 1u);
    let dx_sign = select(1.0, -1.0, gx == GRID_NX - 1u);
    let dz_sign = select(1.0, -1.0, gz == GRID_NZ - 1u);
    let h10 = sample_height(gx1, gz);
    let h01 = sample_height(gx, gz1);

    let e1 = normalize(vec3<f32>(spacing * dx_sign, h10 - h00, 0.0)) * dx_sign;
    let e2 = normalize(vec3<f32>(0.0, h01 - h00, spacing * dz_sign)) * dz_sign;
    // In PS2 Y-down: cross((+1,0,0), (0,0,+1)) = (0, -1, 0) (upward normal).
    let n = normalize(cross(e1, e2));

    let world = vec3<f32>(
        u_water.origin_spacing.x + f32(gx) * spacing,
        u_water.origin_spacing.y + h00,
        u_water.origin_spacing.z + f32(gz) * spacing,
    );

    // Exact `Object_Draw` (`0x00297230` lines 184-194) & `sh2pc.exe` `FUN_004d3470` (`0x004d3470`).
    let ndl = clamp(dot(u_water.light_dir.xyz, n), 0.0, 1.0);
    let rgba_255 = clamp(
        u_water.ambient_rgba + u_water.light_rgba * ndl,
        vec4<f32>(0.0),
        vec4<f32>(255.0),
    );
    // PS2 GS `ALPHA_1 = 0x8000000044`: vertex alpha `128.0` = opaque `1.0`.
    let alpha = clamp(rgba_255.a / 128.0, 0.0, 1.0);

    let clip = u_water.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.normal = n;
    out.vert_rgba = vec4<f32>(rgba_255.rgb / 255.0, alpha);
    out.clip_pos = clip;
    out.clip_ndc = clip;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var color = in.vert_rgba.rgb;
    let view_vec = u_water.cam_pos.xyz - in.world_pos;
    let dist = length(view_vec);
    let view_dir = normalize(view_vec);

    // Optional Native-Upgrade planar reflection (disabled in strict 1:1 Vanilla PS2 mode).
    if (u_water.params.z > 0.5 && abs(in.clip_ndc.w) > 1e-4) {
        let normal = normalize(in.normal);
        let ndc_xy = in.clip_ndc.xy / in.clip_ndc.w;
        let screen_uv = vec2<f32>(ndc_xy.x * 0.5 + 0.5, 0.5 - ndc_xy.y * 0.5);
        let refl_uv = clamp(
            screen_uv + normal.xz * 0.045,
            vec2<f32>(0.002, 0.002),
            vec2<f32>(0.998, 0.998),
        );
        let refl_rgb = textureSample(reflection_tex, reflection_samp, refl_uv).rgb;
        // `normal` points along -Y (upward in PS2 Y-down), `view_dir` points from water to camera (-Y).
        let cos_theta = clamp(dot(view_dir, normal), 0.0, 1.0);
        let fresnel = pow(1.0 - cos_theta, 3.0);
        let blend = clamp(fresnel * u_water.params.w, 0.0, 0.85);
        color = mix(color, refl_rgb, blend);
    }

    var final_rgb = color;
    if (u_water.fog_color.a > 0.001 && u_water.params.y > u_water.params.x) {
        let fog_near = u_water.params.x;
        let fog_far = u_water.params.y;
        let fog_t = clamp((dist - fog_near) / (fog_far - fog_near), 0.0, 1.0)
            * clamp(u_water.fog_color.a, 0.0, 1.0);
        final_rgb = mix(color, u_water.fog_color.rgb, fog_t);
    }

    return vec4<f32>(final_rgb, in.vert_rgba.a);
}
