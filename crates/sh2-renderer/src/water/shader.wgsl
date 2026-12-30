// Toluca Lake water surface shader (`SH2-80`, `SH2-104`).
//
// Strictly separated modes:
// - `enhance_params.x == 0.0` (`ClassicPs2`), `enable_water_reflections == 0.0`, `enable_oar_ripples == 0.0`:
//   Strict 1:1 Vanilla PS2 `WaterGridSim` (`hh_class_water_00.c` `Object_Motion_00` `0x0025ba70`,
//   48x48 grid @ 500 mm) finite-difference heights & normals + `Specular_Calculator` (`0x0025bb80`,
//   cos_cutoff = 0.939692) + fog.
// - `enhance_params.x >= 0.5` (`EnhancedEdition`):
//   SH2:EE `WaterEnhancement.cpp` DuDv screen refraction + scrolling caustics (`dudv_scale = 0.005`,
//   `spec_mult = 0.07`, `spec_uv_mult = 1.0`, `kWorldScale = 1/3000`).
// - `enhance_params.x >= 1.5` (`NativeEnhanced`):
//   SH2:EE DuDv + caustics + native depth-buffer shoreline blending (`400.0` mm) + planar reflections / oar ripples.

struct WaterUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    light_dir: vec4<f32>,
    water_tint: vec4<f32>,
    fog_color: vec4<f32>,
    /// x = water_height_mm, y = grid_origin_x_mm, z = enable_water_reflections (0/1), w = enable_oar_ripples (0/1)
    params: vec4<f32>,
    /// x = fog_start, y = fog_end, z = reflection_strength, w = specular_strength
    fog_and_spec: vec4<f32>,
    /// x = water_quality_mode (0/1/2), y = dudv_uv_add, z = dudv_scale (`0.005`), w = dudv_spec_scale (`0.04`)
    enhance_params: vec4<f32>,
    /// x = spec_mult (`0.07`), y = spec_uv_mult (`1.0`), z = shoreline_depth_mm (`400.0`), w = unused
    caustics_and_shore: vec4<f32>,
    /// xy = `GetBaseUVOffset`, z = `kWorldScale` (`1.0/3000.0`), w = unused
    base_uv_offset: vec4<f32>,
};

struct OarRipple {
    /// xyz = world_pos_mm, w = age_secs (negative = inactive)
    pos_age: vec4<f32>,
    /// x = radius_mm, y = amplitude, z = wavelength_mm, w = max_age_secs
    params: vec4<f32>,
};

struct RippleBuffer {
    ripples: array<OarRipple, 8>,
};

@group(0) @binding(0) var<uniform> u_water: WaterUniforms;
@group(0) @binding(1) var<uniform> u_ripples: RippleBuffer;
@group(0) @binding(2) var reflection_tex: texture_2d<f32>;
@group(0) @binding(3) var reflection_samp: sampler;
@group(0) @binding(4) var<storage, read> grid_heights: array<f32, 2304>;
@group(0) @binding(5) var refraction_tex: texture_2d<f32>;
@group(0) @binding(6) var dudv_tex: texture_2d<f32>;
@group(0) @binding(7) var caustics_tex: texture_2d<f32>;
@group(0) @binding(8) var depth_tex: texture_depth_2d;
@group(0) @binding(9) var wrap_samp: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) grid_xy: vec2<u32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) clip_ndc: vec4<f32>,
    @location(3) lake_uv: vec2<f32>,
};

fn sample_grid_height(gx: u32, gz: u32) -> f32 {
    let cx = min(gx, 47u);
    let cz = min(gz, 47u);
    return grid_heights[cx + cz * 48u];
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
    let h00 = sample_grid_height(gx, gz);
    // `SLUS_202.28` `Effect2/hh_class_water_00.c` `Object_Draw` (`0x0025bd00`, lines 368-385):
    // forward-difference tangents at `500.0` mm spacing crossed via `sceVu0OuterProduct(e1, e2)`
    // (note: `Object_Draw` passes the unnormalized cross product to `Specular_Calculator`
    // `0x0025bb80`, whereas WGSL normalizes it for Fresnel & reflection perturbation).
    // Both `hh_class_water_00.c` (`0x0025bd00`, line 369) and `hh_class_water_90.c` (`0x00297230`,
    // line 161) wrap `(x + 1) % width`; at border `47u`, use a defensive backward difference
    // (matching `forest_pond.wgsl`) so `gx == 47` retains upward `(0, -1, 0)` orientation instead
    // of flipping to `(0, +1, 0)` under planar Fresnel reflections.
    let gx1 = select(gx + 1u, gx - 1u, gx == 47u);
    let gz1 = select(gz + 1u, gz - 1u, gz == 47u);
    let dx_sign = select(1.0, -1.0, gx == 47u);
    let dz_sign = select(1.0, -1.0, gz == 47u);
    let h10 = sample_grid_height(gx1, gz);
    let h01 = sample_grid_height(gx, gz1);

    let e1 = normalize(vec3<f32>(500.0 * dx_sign, h10 - h00, 0.0)) * dx_sign;
    let e2 = normalize(vec3<f32>(0.0, h01 - h00, 500.0 * dz_sign)) * dz_sign;
    // PS2 Y-down (`+Y` = down): `cross((+1, 0, 0), (0, 0, +1)) = (0, -1, 0)` (upward normal).
    let world = vec3<f32>(in.position.x, u_water.params.x + h00, in.position.z);
    let clip = u_water.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.normal = normalize(cross(e1, e2));
    out.clip_pos = clip;
    out.clip_ndc = clip;
    out.lake_uv = world.xz * u_water.base_uv_offset.z + u_water.base_uv_offset.xy;
    return out;
}

fn eval_ripple_normal(world_xz: vec2<f32>) -> vec3<f32> {
    var d_xz = vec2<f32>(0.0, 0.0);
    if (u_water.params.w > 0.5) {
        for (var i = 0u; i < 8u; i = i + 1u) {
            let r = u_ripples.ripples[i];
            if (r.pos_age.w >= 0.0 && r.pos_age.w < r.params.w) {
                let delta = world_xz - r.pos_age.xz;
                let dist = length(delta);
                let ring_r = r.params.x;
                let band = r.params.z;
                let diff = dist - ring_r;
                if (abs(diff) < band && dist > 1.0) {
                    let fade = (1.0 - r.pos_age.w / r.params.w) * (1.0 - abs(diff) / band);
                    let phase = (diff / band) * 6.2831853;
                    let slope = cos(phase) * r.params.y * fade;
                    d_xz = d_xz + (delta / dist) * slope;
                }
            }
        }
    }
    // PS2 Y-down: `cross((1, d_xz.x, 0), (0, d_xz.y, 1)) = (d_xz.x, -1.0, d_xz.y)`.
    return normalize(vec3<f32>(d_xz.x, -1.0, d_xz.y));
}

// `Effect2/hh_class_water_00.c` Specular_Calculator (`0x0025bb80`): cos_cutoff = 0.939692
fn ps2_specular(view_dir: vec3<f32>, light_dir: vec3<f32>, normal: vec3<f32>) -> f32 {
    let n_dot_l = abs(dot(light_dir, normal));
    let reflected = normalize(normal * (2.0 * n_dot_l) - light_dir);
    let cos_v = abs(dot(reflected, view_dir));
    if (cos_v < 0.939692) {
        return 0.0;
    }
    return 1.0 - (1.0 - cos_v) / 0.06030798;
}

// PS2 GS hyperbolic view-Z depth fog (`SLUS_202.28` `sh2gfw_Set_DepthFog` `0x00175df0`,
// `HH_ClassWrapper_FogParameter_A_Get`/`B_Get` `0x002696f0`/`0x00269740`, `hh_class_water_80.c`
// `Object_Draw` `0x002961c0`; `sh2pc.exe` `FUN_00458b80` `0x00458b80`):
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

fn apply_planar_reflection(
    color: vec3<f32>,
    screen_uv: vec2<f32>,
    normal: vec3<f32>,
    view_dir: vec3<f32>,
) -> vec3<f32> {
    let refl_uv = clamp(
        screen_uv + normal.xz * 0.045,
        vec2<f32>(0.002, 0.002),
        vec2<f32>(0.998, 0.998),
    );
    let refl_rgb = textureSample(reflection_tex, reflection_samp, refl_uv).rgb;
    let fresnel = pow(1.0 - clamp(dot(view_dir, normal), 0.0, 1.0), 3.0);
    let blend = clamp(fresnel * u_water.fog_and_spec.z, 0.0, 0.85);
    return mix(color, refl_rgb, blend);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let view_vec = u_water.cam_pos.xyz - in.world_pos;
    let view_dir = normalize(view_vec);
    let view_z = abs(in.clip_ndc.w);
    let light_dir = normalize(u_water.light_dir.xyz);
    let mode = u_water.enhance_params.x;

    var normal = normalize(in.normal);
    if (u_water.params.w > 0.5) {
        let ripple_n = eval_ripple_normal(in.world_pos.xz);
        normal = normalize(normal + ripple_n - vec3<f32>(0.0, -1.0, 0.0));
    }

    var color = u_water.water_tint.rgb;
    var out_alpha = u_water.water_tint.a;
    let spec = ps2_specular(view_dir, light_dir, normal) * u_water.fog_and_spec.w;
    color = color + vec3<f32>(spec, spec, spec);

    var fog_t = 0.0;
    if (u_water.fog_color.a > 0.001 && u_water.fog_and_spec.y > u_water.fog_and_spec.x) {
        let fog_start = u_water.fog_and_spec.x;
        let fog_end = u_water.fog_and_spec.y;
        fog_t = ps2_hyperbolic_depth_fog(view_z, fog_start, fog_end)
            * clamp(u_water.fog_color.a, 0.0, 1.0);
    }

    // SH2:EE `WaterEnhancement.cpp` DuDv refraction + scrolling caustics (`mode >= 1.0`).
    if (mode >= 0.5 && abs(in.clip_ndc.w) > 1e-4) {
        let ndc_xy = in.clip_ndc.xy / in.clip_ndc.w;
        let screen_uv = vec2<f32>(ndc_xy.x * 0.5 + 0.5, 0.5 - ndc_xy.y * 0.5);

        let dudv_uv = in.lake_uv + vec2<f32>(u_water.enhance_params.y, u_water.enhance_params.y);
        let dudv_raw = textureSample(dudv_tex, wrap_samp, dudv_uv).rg;
        let dudv_bx2 = dudv_raw * 2.0 - vec2<f32>(1.0, 1.0);
        // Dampen refraction offset in dense fog so distant fogged shoreline never smears (`forest_pond.wgsl`).
        let dudv_offset = dudv_bx2 * u_water.enhance_params.z * (1.0 - fog_t * 0.75);

        let refr_uv = clamp(screen_uv + dudv_offset, vec2<f32>(0.002, 0.002), vec2<f32>(0.998, 0.998));
        let refr_rgb = textureSample(refraction_tex, reflection_samp, refr_uv).rgb;

        // Dual counter-scrolling caustic layers (matching `forest_pond.wgsl` `SH2-307` — SH2:EE
        // `WaterEnhancement.cpp:562` uses the same `g_WaterPondPSHandle` for both `R_FOREST_CEMETERY`
        // and `R_TOWN_LAKE`) eliminate static Voronoi honeycomb webs and convert sRGB-authored
        // caustics into subtle linear HDR highlights.
        let caustics_uv_a =
            in.lake_uv * u_water.caustics_and_shore.y + dudv_bx2 * u_water.enhance_params.w;
        let caustics_uv_b =
            in.lake_uv.yx * (u_water.caustics_and_shore.y * 0.73)
                - vec2<f32>(u_water.enhance_params.y * 0.85, -u_water.enhance_params.y * 0.65)
                - dudv_bx2 * (u_water.enhance_params.w * 0.6);
        let caustics_a = textureSample(caustics_tex, wrap_samp, caustics_uv_a).rgb;
        let caustics_b = textureSample(caustics_tex, wrap_samp, caustics_uv_b).rgb;
        let caustics_srgb = caustics_a * caustics_b * 1.4;
        let caustics_linear = caustics_srgb * caustics_srgb * u_water.caustics_and_shore.x;

        // Planar reflection projected from clip-space NDC (matching `forest_pond.wgsl`, independent
        // of the 512x512 reflection target dimensions) and applied before fog/refraction mixing.
        if (u_water.params.z > 0.5) {
            color = apply_planar_reflection(color, screen_uv, normal, view_dir);
        }

        // `refraction_tex` is copied from `fog_color_view` (already fogged); fog only the water's
        // own surface tint & caustics so refracted underwater terrain is never double-fogged.
        let fog_vis = 1.0 - fog_t;
        let surface_fogged = mix(color, u_water.fog_color.rgb, fog_t);
        var final_rgb = mix(refr_rgb, surface_fogged, clamp(u_water.water_tint.a, 0.0, 1.0));
        out_alpha = 1.0;

        // NativeEnhanced (`mode >= 1.5`): depth-buffer shoreline blending (`400.0` mm exterior).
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
        let ndc_xy = in.clip_ndc.xy / in.clip_ndc.w;
        let screen_uv = vec2<f32>(ndc_xy.x * 0.5 + 0.5, 0.5 - ndc_xy.y * 0.5);
        color = apply_planar_reflection(color, screen_uv, normal, view_dir);
    }

    let final_rgb = mix(color, u_water.fog_color.rgb, fog_t);
    return vec4<f32>(final_rgb, out_alpha);
}
