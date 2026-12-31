// 1:1 PS2-accurate multi-layered UV-scrolling + 3D raymarched volumetric fog compute shader (`SH2-32`).
//
// Ground-truth citations:
// - Depth fog curve: `sh2gfw_Set_DepthFog` (0x00175df0) & `dbg_fogparm_ctl` / `dbg_ambifog_ctl`
// - Dual-layer UV-scrolling noise planes: `fog_view_screen_fog` (0x0016c1c0), `fog_asm_data2` (0x002ab470),
//   `sh2pc.exe` (0x0048734C / 0x0048893D), `FogFix.cpp`, `Settings.h:183-219`
// - Volumetric raymarching & flashlight shadow-tested god rays: `VideoOptions::fog_quality` / `volumetric_light`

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
    // [fog_layer1_x1, fog_layer1_y1, fog_layer1_x2, fog_layer1_y2]
    layer1_uv_scale: vec4<f32>,
    // [fog_layer2_complexity, fog_layer2_density_mult, fog_layer2_density_add, outdoor_layers_enabled]
    layer2_params: vec4<f32>,
    // [layer1_alpha, layer2_alpha, volumetric_mode (0=ClassicPs2, 1=ModernVolumetric), volumetric_light_enabled]
    layer_transparencies: vec4<f32>,
    shadow_view_proj: mat4x4<f32>,
    // Exact PS2 depth-fog coefficients [persp_fa, persp_fb, fog_min, fog_max] (`sh2gfw_Set_DepthFog` 0x00175df0)
    depth_fog_params: vec4<f32>,
    // `fog_view_screen_fog` (0x0016c1c0) UV window [u_center, v_center, half_span (0.125), gs_alpha_norm]
    screen_fog_uv: vec4<f32>,
    // Live PS2 wind vector [wx, wy, wz, 0.0] (`_DAT_005814b0` in `fogChangeWind` 0x00169380, unscaled)
    wind_vec: vec4<f32>,
    // `fogSetColor` (`0x0016c410`, `_DAT_0058153c`) particle/screen-fog tint RGB (`SH2-389`)
    particle_color: vec4<f32>,
    // Modern camera depth-fog distance shift [depth_shift_mm, 0, 0, 0] (`SH2-429`)
    modern_fog_params: vec4<f32>,
};

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

struct SpotlightUniforms {
    position: vec4<f32>,
    direction_inner: vec4<f32>,
    color_outer: vec4<f32>,
    ambient_tint: vec4<f32>,
    fill_and_range: vec4<f32>,
    parallel_dirs: array<vec4<f32>, 3>,
    parallel_colors: array<vec4<f32>, 3>,
    point_positions: array<vec4<f32>, 3>,
    point_colors: array<vec4<f32>, 3>,
    ps2_falloff_params: vec4<f32>,
    gun_and_dark_trim: vec4<f32>,
    reflection_dir: vec4<f32>,
    reflection_color: vec4<f32>,
    map_ambient_c19: vec4<f32>,
    map_base_color_c20: vec4<f32>,
    map_base_ambient_c21: vec4<f32>,
    map_vertex_ambient_c22: vec4<f32>,
    char_global_ambient: vec4<f32>,
    flashlight_reflection: vec4<f32>,
    parallel_matrix1: array<vec4<f32>, 4>,
    char_light_flags: vec4<f32>,
};

struct ClusterGridUniforms {
    view: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    screen_and_z: vec4<f32>,
    counts: vec4<u32>,
};

struct GpuClusterLight {
    position_near: vec4<f32>,
    direction_inner: vec4<f32>,
    color_far: vec4<f32>,
    spot_outer_and_falloff: vec4<f32>,
    info: vec4<u32>,
};

struct ClusterGridCellGpu {
    offset: u32,
    count: u32,
};

struct ShadowAtlasSlotGpu {
    light_view_proj: mat4x4<f32>,
    uv_rect: vec4<f32>,
    params: vec4<f32>,
};

struct ShadowAtlasUniforms {
    slots: array<ShadowAtlasSlotGpu, 16>,
    info: vec4<u32>,
};

@group(0) @binding(0) var<uniform> fog: FogUniforms;
@group(0) @binding(1) var<uniform> camera: CameraUniforms;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;
@group(0) @binding(3) var color_in: texture_2d<f32>;
@group(0) @binding(4) var color_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var<uniform> spotlight: SpotlightUniforms;
@group(0) @binding(6) var shadow_depth_tex: texture_2d<f32>;
@group(0) @binding(7) var fog_noise_tex: texture_2d<f32>;
@group(0) @binding(8) var fog_noise_sampler: sampler;
@group(0) @binding(9) var<uniform> cluster_u: ClusterGridUniforms;
@group(0) @binding(10) var<storage, read> cluster_lights: array<GpuClusterLight>;
@group(0) @binding(11) var<storage, read> cluster_grid: array<ClusterGridCellGpu>;
@group(0) @binding(12) var<storage, read> cluster_light_indices: array<u32>;
@group(0) @binding(13) var<uniform> shadow_atlas_u: ShadowAtlasUniforms;
@group(0) @binding(14) var shadow_atlas_tex: texture_2d<f32>;

// Interleaved gradient noise for banding-free raymarch jitter
fn interleaved_gradient_noise(pixel: vec2<f32>) -> f32 {
    let magic = vec3<f32>(0.06711056, 0.00583715, 52.9829189);
    return fract(magic.z * fract(dot(pixel, magic.xy)));
}

// Evaluate PS2/PC depth-fog curve (`SLUS_202.28` `sh2gfw_Set_DepthFog` @ 0x00175df0,
// `sh2pc.exe` `FUN_00458b80` @ 0x00458b80): `fog_min` and `fog_max` are the two control points
// at `fog_near` and `fog_far` used to solve `FA / z + FB`, which PS2 GS (`[0, 255]`) and D3D8
// `oFog.x` (`[0.0, 1.0]`) hardware clamp to `[0.0, 1.0]` (`SH2-194`).
fn eval_depth_curve(dist_mm: f32) -> f32 {
    let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let span = max(1e-4, fog.fog_far - fog.fog_near);
    let curve_kind = fog.curve_type & 0xFFu;
    if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
        // Exact `sh2gfw_Set_DepthFog` (`SLUS_202.28` `0x00175df0`) / `FUN_00458b80` (`sh2pc.exe` `0x00458b80`)
        // computed from `(fog_near, fog_far, fog_min, fog_max)` so direct uniform updates stay in lockstep.
        let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
        let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
        let hyp = persp_fa / max(dist_mm, 1e-4) + persp_fb;
        return clamp(hyp, 0.0, 1.0);
    }
    let linear_t = clamp((dist_mm - fog.fog_near) / span, 0.0, 1.0);
    if (curve_kind == 1u) {
        return clamp(mix(fog_min, fog_max, 1.0 - exp(-3.0 * linear_t)), 0.0, 1.0);
    } else if (curve_kind == 2u) {
        return clamp(mix(fog_min, fog_max, 1.0 - exp(-4.0 * linear_t * linear_t)), 0.0, 1.0);
    }
    return clamp(mix(fog_min, fog_max, linear_t), 0.0, 1.0);
}

// Sample the spotlight shadow depth texture at a world-space point (returns 1.0 if lit, 0.0 if occluded)
fn sample_spotlight_shadow(world_pos: vec3<f32>) -> f32 {
    let light_clip = fog.shadow_view_proj * vec4<f32>(world_pos, 1.0);
    if (light_clip.w <= 1e-4) {
        return 1.0;
    }
    let ndc = light_clip.xyz / light_clip.w;
    let shadow_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (shadow_uv.x < 0.0 || shadow_uv.x > 1.0 || shadow_uv.y < 0.0 || shadow_uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let s_dims = textureDimensions(shadow_depth_tex);
    let texel = vec2<i32>(
        clamp(i32(shadow_uv.x * f32(s_dims.x)), 0, i32(s_dims.x) - 1),
        clamp(i32(shadow_uv.y * f32(s_dims.y)), 0, i32(s_dims.y) - 1),
    );
    let stored_depth = textureLoad(shadow_depth_tex, texel, 0).r;
    // Small depth bias to avoid shadow acne inside volumetric steps
    return select(0.0, 1.0, ndc.z <= stored_depth + 0.0025);
}

// Henyey-Greenstein forward scattering phase function for flashlight mist shafts
fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1e-4, 1.0 + g2 - 2.0 * g * cos_theta);
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

// Evaluate flashlight spotlight volumetric inscattering at a single world-space raymarch sample
fn eval_spotlight_scatter(sample_world: vec3<f32>, ray_dir: vec3<f32>) -> vec3<f32> {
    let spot_intensity_sum = spotlight.color_outer.x + spotlight.color_outer.y + spotlight.color_outer.z;
    // Only raymarch volumetric flashlight god rays for an actual forward spotlight cone (`outer_cos > 0.0`),
    // never for omnidirectional fills or parallel directional lights (`sh2gfw_setparal3LGT_blk`).
    if (spot_intensity_sum <= 1e-4 || spotlight.color_outer.w <= 0.0) {
        return vec3<f32>(0.0);
    }
    let light_to_sample = sample_world - spotlight.position.xyz;
    let dist = length(light_to_sample);
    if (dist < 25.0 || dist > fog.fog_far) {
        return vec3<f32>(0.0);
    }
    let l_dir = light_to_sample / dist;
    let spot_dir = normalize(spotlight.direction_inner.xyz);
    let cos_angle = dot(l_dir, spot_dir);
    let inner_cos = spotlight.direction_inner.w;
    let outer_cos = spotlight.color_outer.w;
    let cone = clamp((cos_angle - outer_cos) / max(1e-4, inner_cos - outer_cos), 0.0, 1.0);
    if (cone <= 0.0) {
        return vec3<f32>(0.0);
    }

    let shadow_vis = sample_spotlight_shadow(sample_world);
    if (shadow_vis <= 0.0) {
        return vec3<f32>(0.0);
    }

    // Distance attenuation normalized by `DrawEnvData::flashlight_range` (`spotlight.fill_and_range.y`,
    // `SLUS_202.28` `0x00251370` default `6000.0` mm, SH2:EE `8500.0` mm).
    let spot_range = max(1000.0, spotlight.fill_and_range.y);
    let norm_d = dist / spot_range;
    let near_fade = smoothstep(80.0, 450.0, dist);
    let atten = near_fade / (1.0 + norm_d * norm_d);
    // Forward Mie scattering phase (Henyey-Greenstein g = 0.5) with subtle mist albedo (`0.14`)
    // so volumetric shafts illuminate fog without blowing out dark interiors.
    let phase = hg_phase(dot(ray_dir, l_dir), 0.5);
    return spotlight.color_outer.xyz * (cone * cone * atten * shadow_vis * 0.14 * (0.5 + phase * 3.14159265));
}

// Fast 1-tap shadow atlas occlusion test for secondary volumetric god rays (`SH2-11`).
fn sample_atlas_shadow_fog(slot_idx: u32, world_pos: vec3<f32>) -> f32 {
    if (shadow_atlas_u.info.z == 0u || slot_idx >= shadow_atlas_u.info.x || slot_idx >= 16u) {
        return 1.0;
    }
    let slot = shadow_atlas_u.slots[slot_idx];
    if (slot.params.w < 0.5) {
        return 1.0;
    }
    let light_clip = slot.light_view_proj * vec4<f32>(world_pos, 1.0);
    if (light_clip.w <= 1e-4) {
        return 1.0;
    }
    let ndc = light_clip.xyz / light_clip.w;
    let tile_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (tile_uv.x < 0.0 || tile_uv.x > 1.0 || tile_uv.y < 0.0 || tile_uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let atlas_uv = slot.uv_rect.xy + clamp(tile_uv, vec2<f32>(0.001), vec2<f32>(0.999)) * slot.uv_rect.zw;
    let dims = vec2<i32>(textureDimensions(shadow_atlas_tex));
    let min_px = vec2<i32>(floor(slot.uv_rect.xy * vec2<f32>(dims)));
    let max_px = clamp(
        vec2<i32>(floor((slot.uv_rect.xy + slot.uv_rect.zw) * vec2<f32>(dims))) - vec2<i32>(1, 1),
        min_px,
        dims - vec2<i32>(1, 1),
    );
    let texel = clamp(vec2<i32>(floor(atlas_uv * vec2<f32>(dims))), min_px, max_px);
    let stored_depth = textureLoad(shadow_atlas_tex, texel, 0).r;
    return select(0.0, 1.0, ndc.z <= stored_depth + 0.0025);
}

// Evaluates cluster-indexed secondary spotlight volumetric shafts (`SH2-11`) in addition to the
// primary flashlight's dedicated 512x512 near-field god-ray cone.
fn eval_clustered_volumetric_scatter(
    screen_uv: vec2<f32>,
    z_sample: f32,
    sample_world: vec3<f32>,
    ray_dir: vec3<f32>,
) -> vec3<f32> {
    var accum = eval_spotlight_scatter(sample_world, ray_dir);
    if (cluster_u.counts.y == 0u || cluster_u.counts.x == 0u) {
        return accum;
    }
    let cx = clamp(u32(floor(screen_uv.x * 16.0)), 0u, 15u);
    let cy = clamp(u32(floor(screen_uv.y * 9.0)), 0u, 8u);
    let zn = max(cluster_u.screen_and_z.z, 1.0);
    let zf = max(cluster_u.screen_and_z.w, zn + 1.0);
    let z_t = log(clamp(z_sample, zn, zf) / zn) / max(log(zf / zn), 1e-4);
    let cz = clamp(u32(floor(z_t * 24.0)), 0u, 23u);
    let c_idx = cx + cy * 16u + cz * 144u;
    let cell = cluster_grid[c_idx];
    let count = min(cell.count, 32u);

    for (var i = 0u; i < count; i = i + 1u) {
        let li = cluster_light_indices[cell.offset + i];
        let l = cluster_lights[li];
        // Secondary volumetric spotlights only (skip primary flashlight handled above, character-only lights `2u`, and point lights).
        if (l.info.x != 1u || l.info.z == 0u || (l.info.w & 3u) != 0u) {
            continue;
        }
        let light_to_sample = sample_world - l.position_near.xyz;
        let dist = length(light_to_sample);
        if (dist < 25.0 || dist >= l.color_far.w) {
            continue;
        }
        let l_dir = light_to_sample / dist;
        let spot_dir = normalize(l.direction_inner.xyz);
        let cos_angle = dot(l_dir, spot_dir);
        let cone = clamp(
            (cos_angle - l.spot_outer_and_falloff.x)
                / max(1e-4, l.direction_inner.w - l.spot_outer_and_falloff.x),
            0.0,
            1.0,
        );
        if (cone <= 0.0) {
            continue;
        }
        var shadow_vis = 1.0;
        if (l.info.y < 16u) {
            shadow_vis = sample_atlas_shadow_fog(l.info.y, sample_world);
            if (shadow_vis <= 0.0) {
                continue;
            }
        }
        let near_fade = smoothstep(80.0, 450.0, dist);
        let atten = near_fade * clamp(l.spot_outer_and_falloff.y * dist + l.spot_outer_and_falloff.z, 0.0, 1.0);
        let phase = hg_phase(dot(ray_dir, l_dir), 0.5);
        let gain = l.spot_outer_and_falloff.w * 0.08;
        accum = accum + l.color_far.xyz * (cone * cone * atten * shadow_vis * gain * (0.5 + phase * 3.14159265));
    }
    return accum;
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(color_in);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }
    let pixel_coords = vec2<i32>(global_id.xy);
    let original_color = textureLoad(color_in, pixel_coords, 0);
    let depth_val = textureLoad(depth_tex, pixel_coords, 0).r;

    // Reconstruct view-space Z depth (`r1.w = clip.w = |view_pos.z|`, matching `sh2pc.exe`
    // `VS[1..4]` `0x008ef700..0x008ef940` `oFog.x` & `SLUS_202.28` `sh2gfw_Set_DepthFog` `FA / z + FB`)
    // and Euclidean view distance for optional ModernVolumetric raymarching.
    let uv = (vec2<f32>(pixel_coords) + 0.5) / vec2<f32>(dims);
    let clip_pos = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, depth_val, 1.0);

    let view_pos_h = camera.inv_proj * clip_pos;
    let view_pos = view_pos_h.xyz / max(1e-7, abs(view_pos_h.w));
    let view_z = abs(view_pos.z);
    let view_dist = length(view_pos);

    let world_pos_h = camera.inv_view_proj * clip_pos;
    let world_pos = world_pos_h.xyz / select(1e-5, world_pos_h.w, abs(world_pos_h.w) > 1e-5);
    let cam_pos = camera.cam_pos.xyz;
    let cam_to_world = world_pos - cam_pos;
    let world_dist = length(cam_to_world);
    let ray_dir = cam_to_world / max(1e-4, world_dist);

    let outdoor_enabled = fog.layer2_params.w > 0.5;
    let volumetric_mode = fog.layer_transparencies.z > 0.5;
    let volumetric_light_enabled = fog.layer_transparencies.w > 0.5;

    // Effective fog color coupled with ambient tint (`dbg_ambifog_ctl`)
    let env_tint = select(vec3<f32>(1.0), spotlight.ambient_tint.xyz, spotlight.ambient_tint.w > 0.001);
    let coupled_fog_rgb = mix(fog.fog_color.rgb, fog.fog_color.rgb * env_tint, clamp(fog.ambient_fog_coupling, 0.0, 1.0));
    let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);

    var fog_factor: f32 = 0.0;
    var inscatter_rgb = vec3<f32>(0.0);

    let is_classic_ps2 = !volumetric_mode || fog.step_count <= 1u;
    let curve_kind = fog.curve_type & 0xFFu;
    let use_radial = (fog.curve_type & 0x100u) != 0u;
    let fog_depth = select(view_z, world_dist, use_radial);
    let fog_shift = max(0.0, fog.modern_fog_params.x);

    if (is_classic_ps2) {
        // 1:1 Classic PS2/PC analytical depth-fog (`sh2gfw_Set_DepthFog` `FA/z + FB` @ `0x00175df0`,
        // `sh2pc.exe` `VS[1..4]` `0x008ef700..0x008ef940` using view-space `z = clip.w`; optional
        // radial Euclidean `world_dist` and unwarped `fog_shift` for modern OTS/FPS cameras,
        // `SH2-339`, `SH2-429`).
        let base_curve = eval_depth_curve(fog_depth + fog_shift);
        fog_factor = clamp(base_curve * effective_density, 0.0, 1.0);
    } else {
        // ModernVolumetric (`VideoOptions::fog_quality = ModernVolumetric`, `SH2-153`):
        // Exact Beer-Lambert raymarching whose differential optical depth `d_tau = -ln((1 - f1)/(1 - f0))`
        // telescopes identically to Classic PS2 `eval_depth_curve(fog_depth + fog_shift) * effective_density`
        // when noise modulation is unity, preventing white fog-wall blowout on `ca11`/`wp01` and all rooms.
        let steps = clamp(fog.step_count, 4u, 64u);
        let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
        let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
        let span = max(1e-4, fog.fog_far - fog.fog_near);
        var z_zero = fog.fog_near;
        var z_full = fog.fog_far;
        if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
            let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
            let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
            if (persp_fa < -1e-4 && persp_fb > 1e-4) {
                z_zero = max(0.0, -persp_fa / persp_fb);
            }
            if (persp_fa < -1e-4 && persp_fb > 1.0 + 1e-4) {
                z_full = persp_fa / (1.0 - persp_fb);
            } else {
                z_full = max(fog.fog_far, fog_depth + fog_shift);
            }
        }
        let z_end = min(fog_depth, max(0.0, z_full - fog_shift));
        let z_start = min(max(0.0, z_zero - fog_shift), z_end);
        let z_span = max(0.0, z_end - z_start);
        let dz = z_span / f32(steps);
        let jitter = interleaved_gradient_noise(vec2<f32>(pixel_coords));
        let ray_per_z = select(world_dist / max(view_z, 1e-4), 1.0, use_radial);
        let view_z_per_step = select(1.0, view_z / max(world_dist, 1e-4), use_radial);

        // Initialize transmittance at `z_start` (`eval_depth_curve(z_start + fog_shift)`, `SH2-194`, `SH2-429`).
        let f_start = clamp(eval_depth_curve(z_start + fog_shift) * effective_density, 0.0, 0.9999);
        var transmittance: f32 = 1.0 - f_start;

        // World-space UV frequency derived from `fog_layer2_complexity` (`0.055`, `FogFix.cpp:89`)
        // and `PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM` (`2000.0` mm, `fog_defset_data +0x02`).
        // When `fog.wind_vec.w > 0.5`, use smoothly integrated `fog.wind_vec.xy` (zero UV snap on
        // `fogChangeWind` rotations); otherwise fall back to `fog.wind_vec.xz * (fog.time * 60.0 * 0.005 * 0.25)`.
        let noise_freq = max(0.005, fog.layer2_params.x) / 2000.0;
        let wind_drift = select(
            fog.wind_vec.xz * (fog.time * 60.0 * 0.005 * 0.25),
            fog.wind_vec.xy,
            fog.wind_vec.w > 0.5,
        );

        // Hoist loop-invariant volumetric mist weighting (`coupled_fog_rgb` luminance) outside
        // the raymarch loop so outdoor grey fog gets full shafts while dark indoor hallways
        // (`coupled_fog_rgb ≈ 0`) stay pitch black at the far end (`SH2-11`).
        let fog_luma = dot(coupled_fog_rgb, vec3<f32>(0.299, 0.587, 0.114));
        let mist_scatter_weight = clamp(fog_luma * 1.5, 0.04, 1.0);
        let allow_volumetric_scatter =
            volumetric_light_enabled && (outdoor_enabled || depth_val > 1e-7);

        for (var i: u32 = 0u; i < steps; i = i + 1u) {
            let z0 = z_start + f32(i) * dz;
            let z1 = z0 + dz;
            let z_sample = z0 + jitter * dz;
            let sample_world = cam_pos + ray_dir * (z_sample * ray_per_z);

            // Exact Beer-Lambert differential optical depth matching Classic PS2 curve on `[z0, z1]`.
            let f0 = clamp(eval_depth_curve(z0 + fog_shift) * effective_density, 0.0, 0.9999);
            let f1 = clamp(eval_depth_curve(z1 + fog_shift) * effective_density, 0.0, 0.9999);
            let d_tau = max(0.0, log((1.0 - f0) / max(1e-4, 1.0 - f1)));

            // Mean-preserving 3D mist density modulation around 1.0 using `fog.tex` and
            // `fog_transparency_layer2 / 255.0` (`112/255`, `FogFix.cpp` / `Settings.h:184`).
            // Taper modulation amplitude by `(1.0 - f1)` as depth approaches `fog_far` so
            // transmittance monotonically saturates to `0.0` (`fog_factor -> 1.0`), eliminating
            // the hard cutoff seam at 2-tile outdoor edges (e.g. `cb62`/`cb64`) against sky
            // `depth == 1.0` (`SH2-223`).
            let sample_uv = sample_world.xz * noise_freq + wind_drift;
            let local_n = textureSampleLevel(fog_noise_tex, fog_noise_sampler, sample_uv, 0.0).r;
            let far_taper = 1.0 - f1;
            let noise_mod = select(
                1.0,
                1.0 + (local_n - 0.5) * fog.layer_transparencies.y * far_taper,
                outdoor_enabled,
            );
            let step_tau = d_tau * noise_mod;

            // Flashlight & clustered secondary spotlight volumetric god rays weighted by physical `step_tau`
            // and the room's hoisted mist luminance (`mist_scatter_weight`).
            if (allow_volumetric_scatter) {
                let scatter = eval_clustered_volumetric_scatter(
                    uv,
                    z_sample * view_z_per_step,
                    sample_world,
                    ray_dir,
                );
                inscatter_rgb = inscatter_rgb + transmittance * scatter * (step_tau * mist_scatter_weight);
            }

            transmittance = transmittance * exp(-step_tau);
        }

        fog_factor = clamp(1.0 - transmittance, 0.0, 1.0);
    }

    // Outdoor sky/horizon pixels at far depth (depth == 1.0) blend fully into mist color.
    // All `.map` batches (`stride == 0x14..0x24`, including `ob01.map` Toluca Lake & hills)
    // receive depth fog per `sh2pc.exe` `VS[1..4]` (`0x008ef700..0x008ef940` `oFog.x`)
    // and `FUN_005b4cc0` (`0x005b4cc0`, `D3DRS_FOGENABLE = 1`).
    if (depth_val <= 1e-7 && effective_density > 0.5 && outdoor_enabled) {
        fog_factor = 1.0;
    }

    // Screen-space `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0` / `sh2pc.exe` `FUN_00487210`
    // `0x00487210`) runs in `ScreenFogPipeline` AFTER Toluca Lake water, `TransparentFringeFogged`,
    // and 3D fog particles (`Fog/fog.c:2635-2637`, `sh2pc_00480000.c:5817-5819`, `SH2-197`).
    let fogged_rgb = mix(original_color.rgb, coupled_fog_rgb, fog_factor) + inscatter_rgb;
    textureStore(color_out, pixel_coords, vec4<f32>(fogged_rgb, 1.0));
}
