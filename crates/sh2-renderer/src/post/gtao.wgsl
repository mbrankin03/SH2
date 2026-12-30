// Subtle Grime Contact GTAO Compute Shader (`native-upgrade`, `SH2-102`).
//
// Runs immediately BEFORE `FogComputePipeline` on the HDR color buffer + reverse-Z depth buffer
// so tight crevice darkening naturally fades into distance fog and sits beneath PS2 film grain.
// Disabled (`false`) in `Ps2Authentic` and `Sh2ee`; enabled (`true`) in `NativeEnhanced` and
// toggleable live in Options -> Video -> Contact GTAO.
//
// Algorithm: Jimenez et al. (2016) Ground-Truth Ambient Occlusion (GTAO) horizon-angle integration
// with silhouette-aware depth normal reconstruction and Interleaved Gradient Noise slice rotation.
// All tuning parameters are explicitly documented `native-upgrade` constants (no PS2 counterpart).

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

struct ContactGtaoUniforms {
    // [radius_mm, strength, power, normal_bias]
    params: vec4<f32>,
    // [fade_start_mm, fade_end_mm, min_screen_px, max_screen_px]
    distance_and_clamp: vec4<f32>,
};

@group(0) @binding(0) var<uniform> gtao: ContactGtaoUniforms;
@group(0) @binding(1) var<uniform> camera: CameraUniforms;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;
@group(0) @binding(3) var color_in: texture_2d<f32>;
@group(0) @binding(4) var color_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var screen_shadow_tex: texture_2d<f32>;

// Mathematical constants (`math-derived`) and Jimenez et al. (2016) Contact GTAO horizon
// integration sampling budget (`native-upgrade`, `SH2-102`; no PS2/PC binary counterpart).
const PI: f32 = 3.14159265;
const HALF_PI: f32 = 1.57079633;
const SLICE_COUNT: i32 = 4;
const STEPS_PER_SIDE: i32 = 4;

fn interleaved_gradient_noise(pixel: vec2<f32>) -> f32 {
    let magic = vec3<f32>(0.06711056, 0.00583715, 52.9829189);
    return fract(magic.z * fract(dot(pixel, magic.xy)));
}

fn reconstruct_view_pos(pixel: vec2<i32>, dims: vec2<u32>, depth_val: f32) -> vec3<f32> {
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(dims);
    let clip_pos = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, depth_val, 1.0);
    let view_h = camera.inv_proj * clip_pos;
    let inv_w = 1.0 / select(1e-7, view_h.w, abs(view_h.w) > 1e-7);
    return view_h.xyz * inv_w;
}

fn sample_view_pos(pixel: vec2<i32>, dims: vec2<u32>) -> vec4<f32> {
    let max_coord = vec2<i32>(dims) - vec2<i32>(1);
    let clamped = clamp(pixel, vec2<i32>(0), max_coord);
    let d = textureLoad(depth_tex, clamped, 0).r;
    return vec4<f32>(reconstruct_view_pos(clamped, dims, d), d);
}

fn reconstruct_view_normal(pixel: vec2<i32>, dims: vec2<u32>, p_c: vec3<f32>, view_dir: vec3<f32>) -> vec3<f32> {
    let p_l = sample_view_pos(pixel + vec2<i32>(-1, 0), dims).xyz;
    let p_r = sample_view_pos(pixel + vec2<i32>( 1, 0), dims).xyz;
    let p_u = sample_view_pos(pixel + vec2<i32>( 0,-1), dims).xyz;
    let p_d = sample_view_pos(pixel + vec2<i32>( 0, 1), dims).xyz;

    // Pick minimum-depth-difference derivatives to avoid silhouette halos across edges.
    let dx = select(p_c - p_l, p_r - p_c, abs(p_r.z - p_c.z) < abs(p_c.z - p_l.z));
    let dy = select(p_c - p_u, p_d - p_c, abs(p_d.z - p_c.z) < abs(p_c.z - p_u.z));

    let raw_n = cross(dx, dy);
    let len_sq = dot(raw_n, raw_n);
    if (len_sq < 1e-10) {
        return view_dir;
    }
    var n = raw_n * inverseSqrt(len_sq);
    // Guarantee normal always faces the camera regardless of Y-axis convention.
    if (dot(n, view_dir) < 0.0) {
        n = -n;
    }
    return n;
}

// Jimenez et al. (2016) GTAO inner-arc visibility integral for a single horizon side.
fn integrate_arc(h: f32, n: f32, cos_n: f32, sin_n: f32) -> f32 {
    return 0.25 * (-cos(2.0 * h - n) + cos_n + 2.0 * h * sin_n);
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(color_in);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }
    let pixel = vec2<i32>(global_id.xy);
    let original_color = textureLoad(color_in, pixel, 0);
    let center_depth = textureLoad(depth_tex, pixel, 0).r;

    // Reverse-Z sky / background (`depth <= 1e-6`) passes through untouched.
    if (center_depth <= 1e-6) {
        textureStore(color_out, pixel, original_color);
        return;
    }

    let radius_mm = gtao.params.x;
    let strength = gtao.params.y;
    let power = gtao.params.z;
    let normal_bias = gtao.params.w;
    let fade_start_mm = gtao.distance_and_clamp.x;
    let fade_end_mm = gtao.distance_and_clamp.y;
    let min_screen_px = gtao.distance_and_clamp.z;
    let max_screen_px = gtao.distance_and_clamp.w;

    let p_c = reconstruct_view_pos(pixel, dims, center_depth);
    let view_z = abs(p_c.z);
    if (strength <= 0.001 || view_z >= fade_end_mm) {
        textureStore(color_out, pixel, original_color);
        return;
    }

    let dist_fade = 1.0 - smoothstep(fade_start_mm, fade_end_mm, view_z);
    let view_dir = normalize(-p_c);
    let normal = reconstruct_view_normal(pixel, dims, p_c, view_dir);

    // Project world-space contact radius (mm) to screen pixels using `inv_proj[1][1] = tan(fov_y / 2)`.
    let proj_scale = 0.5 * f32(dims.y) / max(1e-4, abs(camera.inv_proj[1][1]));
    let screen_radius = clamp((radius_mm * proj_scale) / max(view_z, 50.0), min_screen_px, max_screen_px);
    if (screen_radius < 1.5) {
        textureStore(color_out, pixel, original_color);
        return;
    }

    let noise_angle = interleaved_gradient_noise(vec2<f32>(pixel)) * PI;
    let noise_jitter = interleaved_gradient_noise(vec2<f32>(pixel) + vec2<f32>(17.0, 31.0));
    let inv_radius_sq = 1.0 / max(1.0, radius_mm * radius_mm);

    var visibility_sum = 0.0;
    var weight_sum = 0.0;

    for (var slice = 0; slice < SLICE_COUNT; slice = slice + 1) {
        let phi = noise_angle + (f32(slice) / f32(SLICE_COUNT)) * PI;
        let dir_2d = vec2<f32>(cos(phi), sin(phi));

        // Construct slice plane normal in view space (screen +Y maps to view -Y).
        let slice_dir = vec3<f32>(dir_2d.x, -dir_2d.y, 0.0);
        let ortho_dir = slice_dir - dot(slice_dir, view_dir) * view_dir;
        let axis = normalize(cross(slice_dir, view_dir));
        let proj_n = normal - axis * dot(normal, axis);
        let proj_n_len = max(1e-4, length(proj_n));
        let cos_n = clamp(dot(proj_n, view_dir) / proj_n_len, -1.0, 1.0);
        let sign_n = select(-1.0, 1.0, dot(ortho_dir, proj_n) >= 0.0);
        let n_angle = sign_n * acos(cos_n);
        let sin_n = sin(n_angle);

        var max_h1 = -1.0;
        var max_h2 = -1.0;

        for (var step = 1; step <= STEPS_PER_SIDE; step = step + 1) {
            let frac = (f32(step) - 0.5 + 0.5 * noise_jitter) / f32(STEPS_PER_SIDE);
            // Quadratic step distribution concentrates samples tightly near the contact crevice.
            let step_px = max(1.0, frac * frac * screen_radius);
            let offset_px = vec2<i32>(round(dir_2d * step_px));

            // Positive side (+dir)
            let s1 = sample_view_pos(pixel + offset_px, dims);
            if (s1.w > 1e-6) {
                let v1 = s1.xyz - p_c;
                let d1_sq = dot(v1, v1);
                if (d1_sq > 1e-4) {
                    let falloff1 = clamp(1.0 - d1_sq * inv_radius_sq, 0.0, 1.0);
                    let h1_cos = dot(v1 * inverseSqrt(d1_sq), view_dir) - normal_bias;
                    max_h1 = max(max_h1, mix(-1.0, h1_cos, falloff1));
                }
            }

            // Negative side (-dir)
            let s2 = sample_view_pos(pixel - offset_px, dims);
            if (s2.w > 1e-6) {
                let v2 = s2.xyz - p_c;
                let d2_sq = dot(v2, v2);
                if (d2_sq > 1e-4) {
                    let falloff2 = clamp(1.0 - d2_sq * inv_radius_sq, 0.0, 1.0);
                    let h2_cos = dot(v2 * inverseSqrt(d2_sq), view_dir) - normal_bias;
                    max_h2 = max(max_h2, mix(-1.0, h2_cos, falloff2));
                }
            }
        }

        // `slice_dir` points toward `+offset_px` (`max_h1`), and `sign_n` sets `n_angle > 0` when
        // the normal tilts toward `+offset_px`. Therefore `-offset_px` (`max_h2`) maps to the
        // negative horizon `h1` (`-acos`), and `+offset_px` (`max_h1`) maps to the positive
        // horizon `h2` (`+acos`) so flat angled walls integrate to ~1.0 without false self-occlusion.
        let h1 = n_angle + max(-acos(clamp(max_h2, -1.0, 1.0)) - n_angle, -HALF_PI);
        let h2 = n_angle + min( acos(clamp(max_h1, -1.0, 1.0)) - n_angle,  HALF_PI);

        let arc = integrate_arc(h1, n_angle, cos_n, sin_n) + integrate_arc(h2, n_angle, cos_n, sin_n);
        visibility_sum = visibility_sum + proj_n_len * clamp(arc, 0.0, 1.0);
        weight_sum = weight_sum + proj_n_len;
    }

    // Normalize by accumulated projected-normal weight `weight_sum` (Jimenez et al. 2016 GTAO
    // `native-upgrade`), preventing unoccluded grazing character silhouettes (`proj_n_len < 1`)
    // from falsely darkening into a black rim/halo against bright fog (`SH2-405`).
    // Attenuate GTAO strength by `(1.0 - shadow_alpha)` so Contact GTAO never double-darkens
    // crevices already darkened by Pass 1.5/1.5b stencil or drop shadows (`SH2-442`).
    // When `shadow_after_fog` runs Pass 1.5/1.5b after `FogComputePipeline`, the 1x1 zero
    // fallback texture is bound (`s_dims <= 1`) so GTAO skips stale previous-frame shadows.
    let visibility = clamp(visibility_sum / max(1e-4, weight_sum), 0.0, 1.0);
    let s_dims = textureDimensions(screen_shadow_tex);
    var shadow_alpha = 0.0;
    if (s_dims.x > 1u && s_dims.y > 1u) {
        shadow_alpha = textureLoad(screen_shadow_tex, pixel, 0).r;
    }
    let shadow_attenuation = clamp(1.0 - shadow_alpha, 0.0, 1.0);
    let ao_factor = mix(1.0, pow(visibility, power), strength * dist_fade * shadow_attenuation);
    textureStore(color_out, pixel, vec4<f32>(original_color.rgb * ao_factor, original_color.a));
}
