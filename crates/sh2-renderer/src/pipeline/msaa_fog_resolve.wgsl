// Opt-in 4x/8x MSAA Per-Sample ClassicPs2 Depth-Fog + Reverse-Z Depth Resolve (`SH2-529`).
//
// Evaluates exact 1:1 `sh2gfw_Set_DepthFog` (`0x00175df0`) / `fog/shader.wgsl` depth fog on EACH
// MSAA subsample BEFORE averaging into `fog_color_view`, while writing the nearest Reverse-Z depth
// (`max(d_0..d_{N-1})`) to single-sample `depth_view`. Eliminates silhouette outline halos (e.g.
// `rr83` bright doorway behind James under `Msaa8x`) caused by post-resolve depth fog using only
// the nearest foreground depth for mixed foreground/background edge pixels.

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
    particle_color: vec4<f32>,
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

@group(0) @binding(0) var msaa_color: texture_multisampled_2d<f32>;
@group(0) @binding(1) var msaa_depth: texture_depth_multisampled_2d;
@group(0) @binding(2) var<uniform> fog: FogUniforms;
@group(0) @binding(3) var<uniform> camera: CameraUniforms;
@group(0) @binding(4) var<uniform> spotlight: SpotlightUniforms;

struct ResolveOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = 1.0 - f32(idx & 2u) * 2.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn eval_depth_curve(dist_mm: f32) -> f32 {
    let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let span = max(1e-4, fog.fog_far - fog.fog_near);
    let curve_kind = fog.curve_type & 0xFFu;
    if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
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

fn fog_sample_rgb(
    sample_rgb: vec3<f32>,
    depth_val: f32,
    ndc_xy: vec2<f32>,
    coupled_fog_rgb: vec3<f32>,
    effective_density: f32,
    outdoor_enabled: bool,
    use_radial: bool,
    fog_shift: f32,
) -> vec3<f32> {
    let clip_pos = vec4<f32>(ndc_xy, depth_val, 1.0);
    var fog_depth: f32;
    if (use_radial) {
        let world_pos_h = camera.inv_view_proj * clip_pos;
        let world_pos = world_pos_h.xyz / select(1e-5, world_pos_h.w, abs(world_pos_h.w) > 1e-5);
        fog_depth = length(world_pos - camera.cam_pos.xyz);
    } else {
        let view_pos_h = camera.inv_proj * clip_pos;
        fog_depth = abs(view_pos_h.z / max(1e-7, abs(view_pos_h.w)));
    }
    var fog_factor = clamp(eval_depth_curve(fog_depth + fog_shift) * effective_density, 0.0, 1.0);
    if (depth_val <= 1e-7 && effective_density > 0.5 && outdoor_enabled) {
        fog_factor = 1.0;
    }
    return mix(sample_rgb, coupled_fog_rgb, fog_factor);
}

fn resolve_n(pos_xy: vec2<f32>, sample_count: i32) -> ResolveOut {
    let dims = vec2<f32>(textureDimensions(msaa_color));
    let coord = vec2<i32>(pos_xy);
    let uv = (vec2<f32>(coord) + 0.5) / max(dims, vec2<f32>(1.0));
    let ndc_xy = vec2<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0);

    let outdoor_enabled = fog.layer2_params.w > 0.5;
    let env_tint = select(vec3<f32>(1.0), spotlight.ambient_tint.xyz, spotlight.ambient_tint.w > 0.001);
    let coupled_fog_rgb = mix(
        fog.fog_color.rgb,
        fog.fog_color.rgb * env_tint,
        clamp(fog.ambient_fog_coupling, 0.0, 1.0),
    );
    let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);
    let use_radial = (fog.curve_type & 0x100u) != 0u;
    let fog_shift = max(0.0, fog.modern_fog_params.x);

    var acc_rgb = vec3<f32>(0.0);
    var nearest_d: f32 = 0.0;
    for (var s: i32 = 0; s < sample_count; s = s + 1) {
        let c = textureLoad(msaa_color, coord, s);
        let d = textureLoad(msaa_depth, coord, s);
        nearest_d = max(nearest_d, d);
        acc_rgb = acc_rgb + fog_sample_rgb(
            c.rgb,
            d,
            ndc_xy,
            coupled_fog_rgb,
            effective_density,
            outdoor_enabled,
            use_radial,
            fog_shift,
        );
    }
    var out: ResolveOut;
    out.color = vec4<f32>(acc_rgb / f32(sample_count), 1.0);
    out.depth = nearest_d;
    return out;
}

@fragment
fn fs_resolve_color_fog_4x(@builtin(position) pos: vec4<f32>) -> ResolveOut {
    return resolve_n(pos.xy, 4);
}

@fragment
fn fs_resolve_color_fog_8x(@builtin(position) pos: vec4<f32>) -> ResolveOut {
    return resolve_n(pos.xy, 8);
}
