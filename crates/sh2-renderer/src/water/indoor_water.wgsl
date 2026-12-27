// Flooded Lakeview Hotel Basement & Indoor Water shader (`SH2-104`).
//
// Ported 1:1 from:
// - `SLUS_202.28` `Effect2/hh_class_water_10..15.c` `Object_Draw` (`0x0025efb0`, `0x002601f0`,
//   `0x002616b0`, `0x00262ba0`, `0x00263df0`, `0x00265190`) and `Specular_Calculator`
//   (`0x00260080`, `cos_beta_min = 0.991444`).
// - `SLUS_202.28` `Effect2/hh_class_wrapper.c` `HH_ClassWrapper_SpotLight_ColorRatio_Calculator`
//   (`0x00269840`, lines 536-547).
// - `Silent-Hill-2-Enhancements/Patches/WaterEnhancement.cpp` (`g_WaterVSBytecode`, `g_WaterPSBytecode`).
// - `Silent-Hill-2-Enhancements/Patches/HotelWater.cpp` (`RunHotelWater`).
//
// Strictly separated modes via `enhance_params.x`:
// - `0.0` (`ClassicPs2`): Strict 1:1 Vanilla PS2 `water02.tbn2` textured water with flashlight cone,
//   PS2 `Specular_Calculator` (`cos_beta_min = 0.991444`), and room distance fog.
// - `1.0` (`EnhancedEdition`): SH2:EE DuDv screen refraction + scrolling caustics + `HotelWater.cpp`
//   flashlight-off RGB/alpha/specular overrides.
// - `2.0` (`NativeEnhanced`): SH2:EE DuDv + caustics + `HotelWater.cpp` + native depth-buffer
//   shoreline alpha blending (`shoreline_depth_mm = 150.0` mm).

struct IndoorWaterUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    /// xyz = camera eye world position in PS2 mm, w = flashlight_enabled (0.0 or 1.0).
    cam_pos_and_flash: vec4<f32>,
    /// xyz = flashlight / spotlight world position in PS2 mm, w = outer cone cos angle (`param_1`).
    spot_pos_and_cos: vec4<f32>,
    /// xyz = normalized spotlight direction, w = spotlight max range in PS2 mm (`param_2`).
    spot_dir_and_range: vec4<f32>,
    /// rgb = `spotlight_rgb * Light_Base(16.0)` in PS2 0..255 units, a = `light_alpha` (`128.0`).
    light_rgba: vec4<f32>,
    /// rgb = `ambient_rgb * Amb_Base(64.0)` in PS2 0..255 units, a = `amb_alpha` (`32.0` or `128.0`).
    ambient_rgba: vec4<f32>,
    /// rgb = flashlight-off `Ambient_Color2` (`[19,19,19]` PS2 or `HotelWater.cpp` override), a = alpha (`255.0` or `128.0`).
    ambient_off_rgba: vec4<f32>,
    /// rgb = `SpecularRgba` (`[255,255,255]` PS2 or `HotelWater.cpp` override), a = `64.0`.
    specular_rgba: vec4<f32>,
    /// rgb = room fog color, a = fog strength (`0.0` disables inline fog).
    fog_color: vec4<f32>,
    /// x = fog_near_mm, y = fog_far_mm, z = uv_scroll_u, w = uv_scroll_v.
    fog_and_uv: vec4<f32>,
    /// x = water_quality_mode (0=ClassicPs2, 1=EnhancedEdition, 2=NativeEnhanced),
    /// y = dudv_uv_add (`frac(timer_ms * 0.00005)`), z = dudv_scale (`0.01`), w = dudv_spec_scale (`0.009` / `0.04`).
    enhance_params: vec4<f32>,
    /// x = spec_mult (`0.05` Hotel), y = spec_uv_mult (`0.45` Hotel), z = shoreline_depth_mm (`150.0`), w = cos_beta_min.
    caustics_and_shore: vec4<f32>,
    /// xyz = dynamic surface translation in PS2 mm (e.g. `HH_Class_Water_30` `ap88` drain descent),
    /// w = `unconditional_specular` (1.0 evaluates `SpecularRGBA_Calculator` `0x00266ef0` even at flat wave height).
    surface_offset_mm: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_water: IndoorWaterUniforms;
@group(0) @binding(1) var base_tex: texture_2d<f32>;
@group(0) @binding(2) var refraction_tex: texture_2d<f32>;
@group(0) @binding(3) var dudv_tex: texture_2d<f32>;
@group(0) @binding(4) var caustics_tex: texture_2d<f32>;
@group(0) @binding(5) var depth_tex: texture_depth_2d;
@group(0) @binding(6) var wrap_samp: sampler;
@group(0) @binding(7) var clamp_samp: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) wave_height_mm: f32,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) vert_rgba: vec4<f32>,
    @location(3) clip_ndc: vec4<f32>,
};

// `SLUS_202.28` `hh_class_water_01..15.c` `Specular_Calculator` (`0x0025c990..0x00265020`).
fn ps2_indoor_specular(view_dir: vec3<f32>, light_dir: vec3<f32>, normal: vec3<f32>, cos_beta_min: f32) -> f32 {
    let cutoff = select(0.991444, cos_beta_min, cos_beta_min > 0.0 && cos_beta_min < 1.0);
    let n_dot_l = abs(dot(light_dir, normal));
    let reflected = normalize(normal * (2.0 * n_dot_l) - light_dir);
    let cos_v = abs(dot(reflected, view_dir));
    if (cos_v < cutoff) {
        return 0.0;
    }
    return clamp(1.0 - (1.0 - cos_v) / max(1.0 - cutoff, 1e-6), 0.0, 1.0);
}

fn linearize_view_z(ndc_xy: vec2<f32>, ndc_z: f32) -> f32 {
    let vp = u_water.inv_proj * vec4<f32>(ndc_xy, ndc_z, 1.0);
    return abs(vp.z / max(abs(vp.w), 1e-7));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world = vec3<f32>(
        in.position.x + u_water.surface_offset_mm.x,
        in.position.y + in.wave_height_mm + u_water.surface_offset_mm.y,
        in.position.z + u_water.surface_offset_mm.z,
    );
    let clip = u_water.view_proj * vec4<f32>(world, 1.0);

    // Exact `SLUS_202.28` `HH_ClassWrapper_SpotLight_ColorRatio_Calculator` (`0x00269840`, lines 536-547):
    // `if (dist <= spot_range && cone_cos > outer_cos) { ratio = (1 - dist/spot_range) * ((cone_cos - outer_cos) / (1 - outer_cos)); }`
    var spot_ratio = 0.0;
    let spot_range = u_water.spot_dir_and_range.w;
    if (u_water.cam_pos_and_flash.w > 0.5 && spot_range > 0.0) {
        let to_vert = world - u_water.spot_pos_and_cos.xyz;
        let dist = length(to_vert);
        if (dist <= spot_range && dist > 1e-4) {
            let dir = to_vert / dist;
            let cone_cos = dot(dir, normalize(u_water.spot_dir_and_range.xyz));
            let outer_cos = u_water.spot_pos_and_cos.w;
            if (cone_cos > outer_cos) {
                let denom = max(1.0 - outer_cos, 1e-4);
                spot_ratio = clamp((1.0 - dist / spot_range) * ((cone_cos - outer_cos) / denom), 0.0, 1.0);
            }
        }
    }

    var rgba_255: vec4<f32>;
    if (spot_ratio <= 0.0) {
        if (u_water.surface_offset_mm.w > 0.5 && u_water.enhance_params.x < 0.5) {
            // Strict 1:1 `SLUS_202.28` `Effect2/hh_class_water_30.c` `Object_Draw`
            // (`0x00266f30:205-207, 278-286`): PS2 has no `ambient_off_rgba` override branch —
            // at `spot_ratio == 0.0` it evaluates `amb_base_rgb * ambient_rgb` (`a = 64.0`) and
            // unconditionally adds `SpecularRGBA_Calculator` (`0x00266ef0`).
            // Note: retail PC `sh2pc.exe` (`0x004e2799..0x004e27d5`) drifted to write
            // `ambient_off_rgba = [19, 19, 19, 192]` and skip `0x4d1d80` when `|spot_ratio| <= 5e-6`.
            rgba_255 = clamp(u_water.ambient_rgba, vec4<f32>(0.0), vec4<f32>(255.0));
            let view_dir = normalize(u_water.cam_pos_and_flash.xyz - world);
            let light_dir = normalize(u_water.spot_dir_and_range.xyz);
            let spec_ratio = ps2_indoor_specular(view_dir, light_dir, vec3<f32>(0.0, -1.0, 0.0), u_water.caustics_and_shore.w);
            rgba_255 = clamp(rgba_255 + u_water.specular_rgba * spec_ratio, vec4<f32>(0.0), vec4<f32>(255.0));
        } else {
            rgba_255 = clamp(u_water.ambient_off_rgba, vec4<f32>(0.0), vec4<f32>(255.0));
        }
    } else {
        let lit = vec4<f32>(
            u_water.light_rgba.rgb * spot_ratio + u_water.ambient_rgba.rgb,
            u_water.light_rgba.a * spot_ratio + u_water.ambient_rgba.a,
        );
        rgba_255 = clamp(lit, vec4<f32>(0.0), vec4<f32>(255.0));
        if (u_water.surface_offset_mm.w > 0.5 || abs(in.wave_height_mm) > 0.001) {
            let view_dir = normalize(u_water.cam_pos_and_flash.xyz - world);
            let light_dir = normalize(u_water.spot_dir_and_range.xyz);
            let spec_ratio = ps2_indoor_specular(view_dir, light_dir, vec3<f32>(0.0, -1.0, 0.0), u_water.caustics_and_shore.w);
            rgba_255 = clamp(rgba_255 + u_water.specular_rgba * spec_ratio, vec4<f32>(0.0), vec4<f32>(255.0));
        }
    }

    // PS2 GS `ALPHA_1 = 0x8000000044`: vertex alpha `128.0` = `1.0`.
    let alpha = clamp(rgba_255.a / 128.0, 0.0, 1.0);
    out.clip_pos = clip;
    out.clip_ndc = clip;
    out.world_pos = world;
    out.uv = in.uv + u_water.fog_and_uv.zw;
    out.vert_rgba = vec4<f32>(rgba_255.rgb / 255.0, alpha);
    return out;
}

// PS2 GS hyperbolic view-Z depth fog (`SLUS_202.28` `sh2gfw_Set_DepthFog` `0x00175df0`,
// `HH_ClassWrapper_FogParameter_A_Get`/`B_Get` `0x002696f0`/`0x00269740`, `hh_class_water_00..30.c`
// `Object_Draw` `0x0025bd00..0x00266f30`; `sh2pc.exe` `FUN_00458b80` `0x00458b80`):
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
    let mode = u_water.enhance_params.x;
    let base_uv = in.uv;
    let view_z = abs(in.clip_ndc.w);

    var color: vec3<f32>;
    var out_alpha: f32;

    if (mode < 0.5) {
        // Strict 1:1 Vanilla PS2 (`HH_Class_Water_11..15` `water02.tbn2` modulate).
        let tex = textureSample(base_tex, wrap_samp, base_uv);
        color = tex.rgb * in.vert_rgba.rgb * 2.0;
        out_alpha = clamp(tex.a * in.vert_rgba.a, 0.0, 1.0);
    } else {
        // SH2:EE `WaterEnhancement.cpp` (`g_WaterPSBytecode` lines 131-173):
        // DuDv refraction + scrolling caustics.
        let dudv_uv = base_uv + vec2<f32>(u_water.enhance_params.y, u_water.enhance_params.y);
        let dudv_raw = textureSample(dudv_tex, wrap_samp, dudv_uv).rg;
        let dudv_bx2 = dudv_raw * 2.0 - vec2<f32>(1.0, 1.0);
        let dudv_offset = dudv_bx2 * u_water.enhance_params.z;

        let ndc_xy = in.clip_ndc.xy / max(abs(in.clip_ndc.w), 1e-5);
        let screen_uv = vec2<f32>(ndc_xy.x * 0.5 + 0.5, 0.5 - ndc_xy.y * 0.5);
        let refr_uv = clamp(screen_uv + dudv_offset, vec2<f32>(0.002, 0.002), vec2<f32>(0.998, 0.998));

        let disturbed_base_uv = base_uv + dudv_offset;
        let caustics_uv = base_uv * u_water.caustics_and_shore.y + dudv_bx2 * u_water.enhance_params.w;

        let base_sample = textureSample(base_tex, wrap_samp, disturbed_base_uv);
        let refr_sample = textureSample(refraction_tex, clamp_samp, refr_uv).rgb;
        let caustics_sample = textureSample(caustics_tex, wrap_samp, caustics_uv).rgb;

        let tinted = base_sample * in.vert_rgba;
        let blend_alpha = clamp(tinted.a, 0.0, 1.0);
        color = clamp(mix(refr_sample, tinted.rgb, blend_alpha), vec3<f32>(0.0), vec3<f32>(10.0));
        // SH2:EE `WaterEnhancement.cpp` (`g_WaterPSBytecode`) adds subtle caustics scaled by
        // `spec_mult`; attenuate by local water illumination so dark unlit corners do not glow.
        let light_atten = clamp(dot(in.vert_rgba.rgb, vec3<f32>(0.299, 0.587, 0.114)) * 2.0, 0.0, 1.0);
        let caustics_lin = pow(max(caustics_sample, vec3<f32>(0.0)), vec3<f32>(2.2));
        color = color + caustics_lin * (u_water.caustics_and_shore.x * 0.35 * light_atten);
        out_alpha = 1.0;

        // NativeEnhanced (`mode >= 1.5`): depth-buffer shoreline alpha blending (`150.0` mm indoor).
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
            let shore_fade = smoothstep(0.0, shore_depth, max(scene_lin_z - water_lin_z, 0.0));
            out_alpha = shore_fade;
        }
    }

    var final_rgb = color;
    if (u_water.fog_color.a > 0.001 && u_water.fog_and_uv.y > u_water.fog_and_uv.x) {
        let fog_t = ps2_hyperbolic_depth_fog(view_z, u_water.fog_and_uv.x, u_water.fog_and_uv.y)
            * clamp(u_water.fog_color.a, 0.0, 1.0);
        final_rgb = mix(color, u_water.fog_color.rgb, fog_t);
    }

    return vec4<f32>(final_rgb, out_alpha);
}
