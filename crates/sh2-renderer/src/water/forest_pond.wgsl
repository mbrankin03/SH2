// Stage 4 Forest / Cemetery pond water surface shader (`SH2-199`, `SH2-104`).
//
// Ported 1:1 from `SLUS_202.28` `Effect2/hh_class_water_90.c` `Object_Draw` (`0x00297230`),
// `HH_Class_Prefix_Water_90` (`0x00297ad0`, `TME = 0`, `ALPHA_1 = 0x8000000044`),
// `sh2pc.exe` `FUN_004d3470` (`0x004d3470`), and `Silent-Hill-2-Enhancements/Patches/WaterEnhancement.cpp`
// (`g_WaterPondVSBytecode`, `g_WaterPondPSBytecode`).
//
// Strictly separated modes via `enhance_params.x`:
// - `0.0` (`ClassicPs2`): Strict 1:1 Vanilla PS2 untextured (`TME = 0`) Gouraud-shaded 52×34
//   wave-grid (`300.0` mm spacing) with exact PS2 `Ambient_Color` (`[50, 50, 50, 40]`) +
//   `dot(L, N) * (spotlight_rgb * Light_Base(18), 50)`, PS2 GS alpha (`alpha / 128.0`), and fog.
// - `1.0` (`EnhancedEdition`): SH2:EE `WaterEnhancement.cpp` DuDv screen refraction + scrolling
//   caustics (using `kWorldScale = 1.0/3000.0` world-space UVs and untextured vertex-color tint
//   fallback when `0x52F6`/`0x52F7` are absent on disk).
// - `2.0` (`NativeEnhanced`): SH2:EE DuDv + caustics + optional planar reflections + native
//   depth-buffer shoreline blending (`400.0` mm).

struct ForestWaterUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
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
    /// x = water_quality_mode (0=ClassicPs2, 1=EnhancedEdition, 2=NativeEnhanced),
    /// y = dudv_uv_add (`frac(timer_ms * 0.00005)`), z = dudv_scale (`0.005`), w = dudv_spec_scale (`0.04`).
    enhance_params: vec4<f32>,
    /// x = spec_mult (`0.1` / `0.05`), y = spec_uv_mult (`0.85`), z = shoreline_depth_mm (`400.0`), w = unused.
    caustics_and_shore: vec4<f32>,
    /// xy = `GetBaseUVOffset` (`WaterEnhancement.cpp:503`), z = `kWorldScale` (`1.0/3000.0`), w = unused.
    base_uv_offset: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_water: ForestWaterUniforms;
@group(0) @binding(1) var<storage, read> grid_heights: array<f32>;
@group(0) @binding(2) var reflection_tex: texture_2d<f32>;
@group(0) @binding(3) var reflection_samp: sampler;
@group(0) @binding(4) var refraction_tex: texture_2d<f32>;
@group(0) @binding(5) var dudv_tex: texture_2d<f32>;
@group(0) @binding(6) var caustics_tex: texture_2d<f32>;
@group(0) @binding(7) var depth_tex: texture_depth_2d;
@group(0) @binding(8) var wrap_samp: sampler;

struct VertexInput {
    @location(0) grid_xy: vec2<u32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) vert_rgba: vec4<f32>,
    @location(3) clip_ndc: vec4<f32>,
    @location(4) pond_uv: vec2<f32>,
};

// Default Stage 4 Forest Pond wave-grid dimensions (`52 x 34` vertices; `SLUS_202.28`
// `Effect2/hh_class_water_90.c` `Object_Draw` `0x00297230`, `sh2pc.exe` `FUN_004d3470` `0x004d3470`).
const DEFAULT_GRID_NX: u32 = 52u;
const DEFAULT_GRID_NZ: u32 = 34u;

fn active_grid_nx() -> u32 {
    return select(DEFAULT_GRID_NX, u32(u_water.cam_pos.w), u_water.cam_pos.w >= 2.0);
}

fn active_grid_nz() -> u32 {
    return select(DEFAULT_GRID_NZ, u32(u_water.light_dir.w), u_water.light_dir.w >= 2.0);
}

fn sample_height(gx: u32, gz: u32, grid_nx: u32, grid_nz: u32) -> f32 {
    let cx = min(gx, grid_nx - 1u);
    let cz = min(gz, grid_nz - 1u);
    return grid_heights[cx + cz * grid_nx];
}

fn linearize_view_z(ndc_xy: vec2<f32>, ndc_z: f32) -> f32 {
    let vp = u_water.inv_proj * vec4<f32>(ndc_xy, ndc_z, 1.0);
    return abs(vp.z / max(abs(vp.w), 1e-7));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let gx = in.grid_xy.x;
    let gz = in.grid_xy.y;
    let spacing = u_water.origin_spacing.w;

    let grid_nx = active_grid_nx();
    let grid_nz = active_grid_nz();
    let h00 = sample_height(gx, gz, grid_nx, grid_nz);
    // Exact `Object_Draw` (`0x00297230` lines 163-180) forward-difference tangent cross product.
    let gx1 = select(gx + 1u, gx - 1u, gx == grid_nx - 1u);
    let gz1 = select(gz + 1u, gz - 1u, gz == grid_nz - 1u);
    let dx_sign = select(1.0, -1.0, gx == grid_nx - 1u);
    let dz_sign = select(1.0, -1.0, gz == grid_nz - 1u);
    let h10 = sample_height(gx1, gz, grid_nx, grid_nz);
    let h01 = sample_height(gx, gz1, grid_nx, grid_nz);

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
    // `WaterEnhancement.cpp` `g_WaterPondVSBytecode` (lines 100-103): `r1 = v0.xz * kWorldScale + c94.xy`.
    out.pond_uv = world.xz * u_water.base_uv_offset.z + u_water.base_uv_offset.xy;
    return out;
}

// PS2 GS hyperbolic view-Z depth fog (`SLUS_202.28` `sh2gfw_Set_DepthFog` `0x00175df0`,
// `HH_ClassWrapper_FogParameter_A_Get`/`B_Get` `0x002696f0`/`0x00269740`, `hh_class_water_90.c`
// `Object_Draw` `0x00297230`; `sh2pc.exe` `FUN_00458b80` `0x00458b80`):
// evaluates `clamp(FA / view_z + FB, 0.0, 1.0)` for the `(fog_min = 0.0, fog_max = 1.0)`
// specialization (scaled by `clamp(u_water.fog_color.a, 0.0, 1.0)`).
fn ps2_hyperbolic_depth_fog(view_z: f32, fog_near: f32, fog_far: f32) -> f32 {
    let span = max(fog_far - fog_near, 1e-4);
    if (fog_near > 1e-4 && fog_far > fog_near + 1e-4) {
        let persp_fa = -(fog_far * fog_near) / span;
        let persp_fb = fog_far / span;
        return clamp(persp_fa / max(view_z, 1e-4) + persp_fb, 0.0, 1.0);
    }
    return clamp((view_z - fog_near) / span, 0.0, 1.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var color = in.vert_rgba.rgb;
    var out_alpha = in.vert_rgba.a;
    let view_vec = u_water.cam_pos.xyz - in.world_pos;
    let view_dir = normalize(view_vec);
    let view_z = abs(in.clip_ndc.w);
    let mode = u_water.enhance_params.x;

    var fog_t = 0.0;
    if (u_water.fog_color.a > 0.001 && u_water.params.y > u_water.params.x) {
        let fog_near = u_water.params.x;
        let fog_far = u_water.params.y;
        fog_t = ps2_hyperbolic_depth_fog(view_z, fog_near, fog_far)
            * clamp(u_water.fog_color.a, 0.0, 1.0);
    }

    // SH2:EE `WaterEnhancement.cpp` DuDv screen refraction + scrolling caustics (`mode >= 1.0`).
    // When `0x52F6`/`0x52F7` are absent on disk (`GetTexture == nullptr`), blends untextured
    // vertex-color tint over DuDv-refracted scene color and adds scrolling caustics.
    if (mode >= 0.5 && abs(in.clip_ndc.w) > 1e-4) {
        let ndc_xy = in.clip_ndc.xy / in.clip_ndc.w;
        let screen_uv = vec2<f32>(ndc_xy.x * 0.5 + 0.5, 0.5 - ndc_xy.y * 0.5);

        let dudv_uv = in.pond_uv + vec2<f32>(u_water.enhance_params.y, u_water.enhance_params.y);
        let dudv_raw = textureSample(dudv_tex, wrap_samp, dudv_uv).rg;
        let dudv_bx2 = dudv_raw * 2.0 - vec2<f32>(1.0, 1.0);
        // Dampen refraction offset in dense fog so distant fogged shoreline never smears.
        let dudv_offset = dudv_bx2 * u_water.enhance_params.z * (1.0 - fog_t * 0.75);

        let refr_uv = clamp(screen_uv + dudv_offset, vec2<f32>(0.002, 0.002), vec2<f32>(0.998, 0.998));
        let refr_rgb = textureSample(refraction_tex, reflection_samp, refr_uv).rgb;

        // Dual counter-scrolling caustic layers eliminate static tiling webs (`SH2-307`), and
        // `c * c` converts sRGB-authored caustic intensity into linear HDR space so `+spec_mult`
        // matches D3D8 sRGB subtlety instead of glowing pale white through the forest fog.
        let caustics_uv_a =
            in.pond_uv * u_water.caustics_and_shore.y + dudv_bx2 * u_water.enhance_params.w;
        let caustics_uv_b =
            in.pond_uv.yx * (u_water.caustics_and_shore.y * 0.73)
                - vec2<f32>(u_water.enhance_params.y * 0.85, -u_water.enhance_params.y * 0.65)
                - dudv_bx2 * (u_water.enhance_params.w * 0.6);
        let caustics_a = textureSample(caustics_tex, wrap_samp, caustics_uv_a).rgb;
        let caustics_b = textureSample(caustics_tex, wrap_samp, caustics_uv_b).rgb;
        let caustics_srgb = caustics_a * caustics_b * 1.4;
        let caustics_linear = caustics_srgb * caustics_srgb * u_water.caustics_and_shore.x;

        // Optional Native-Upgrade planar reflection applied to the water surface before fog.
        if (u_water.params.z > 0.5) {
            let normal = normalize(in.normal);
            let refl_uv = clamp(
                screen_uv + normal.xz * 0.045,
                vec2<f32>(0.002, 0.002),
                vec2<f32>(0.998, 0.998),
            );
            let refl_rgb = textureSample(reflection_tex, reflection_samp, refl_uv).rgb;
            let cos_theta = clamp(dot(view_dir, normal), 0.0, 1.0);
            let fresnel = pow(1.0 - cos_theta, 3.0);
            let blend = clamp(fresnel * u_water.params.w, 0.0, 0.85);
            color = mix(color, refl_rgb, blend);
        }

        // `refraction_tex` is copied from `fog_color_view` (already fogged); fog only the water's
        // own surface tint & caustics so refracted underwater terrain is never double-fogged.
        let fog_vis = 1.0 - fog_t;
        let surface_fogged = mix(color, u_water.fog_color.rgb, fog_t);
        var final_rgb = mix(refr_rgb, surface_fogged, clamp(in.vert_rgba.a, 0.0, 1.0));
        out_alpha = 1.0;

        // NativeEnhanced (`mode >= 1.5`): depth-buffer shoreline alpha blending (`400.0` mm exterior).
        if (mode >= 1.5) {
            let depth_dims = textureDimensions(depth_tex);
            let px = clamp(
                vec2<i32>(in.clip_pos.xy),
                vec2<i32>(0, 0),
                vec2<i32>(i32(depth_dims.x) - 1, i32(depth_dims.y) - 1),
            );
            let scene_ndc_z = textureLoad(depth_tex, px, 0);
            let scene_lin_z = linearize_view_z(ndc_xy, scene_ndc_z);
            let water_lin_z = linearize_view_z(ndc_xy, in.clip_pos.z);
            let shore_depth = max(u_water.caustics_and_shore.z, 1.0);
            out_alpha = smoothstep(0.0, shore_depth, max(scene_lin_z - water_lin_z, 0.0));
        }

        final_rgb = final_rgb + caustics_linear * (fog_vis * fog_vis) * out_alpha;
        return vec4<f32>(final_rgb, out_alpha);
    }

    // Strict 1:1 Vanilla PS2 path (`mode < 0.5`), plus optional planar reflection when toggled.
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
        let cos_theta = clamp(dot(view_dir, normal), 0.0, 1.0);
        let fresnel = pow(1.0 - cos_theta, 3.0);
        let blend = clamp(fresnel * u_water.params.w, 0.0, 0.85);
        color = mix(color, refl_rgb, blend);
    }

    let final_rgb = mix(color, u_water.fog_color.rgb, fog_t);
    return vec4<f32>(final_rgb, out_alpha);
}
