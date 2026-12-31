//! Pure interpolation helper for [`FogUniforms`] indoor doorway cross-fading (`SH2-515`).
//!
//! Because retail `ap`, `hp`, and `ru` ship zero `.fcl` files on disk, indoor doorway cross-fades
//! interpolate [`FogUniforms`] directly and recompute `depth_fog_params` via
//! [`DepthFogCoeffs::from_ps2_params`] (`sh2gfw_Set_DepthFog` `0x00175df0`) so hyperbolic depth-fog
//! coefficients never suffer invalid linear-matrix ringing mid-transition.

use super::{DepthFogCoeffs, FogUniforms, FOG_CURVE_FLAG_RADIAL_DISTANCE, FOG_CURVE_KIND_MASK};

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_vec4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp_f32(a[0], b[0], t),
        lerp_f32(a[1], b[1], t),
        lerp_f32(a[2], b[2], t),
        lerp_f32(a[3], b[3], t),
    ]
}

/// Linearly interpolates two [`FogUniforms`] structs at `t` clamped to `[0.0, 1.0]`.
///
/// Exact endpoints return `*a` (`t <= 0.0`) or `*b` (`t >= 1.0`) bit-identically. Preserves
/// `b.time`, `b.shadow_view_proj`, `b.step_count`, and user video quality toggles
/// (`layer_transparencies[2..4]`) from `b` so live animation and Options never hitch.
#[must_use]
pub fn lerp_fog_uniforms(a: &FogUniforms, b: &FogUniforms, t: f32) -> FogUniforms {
    if !t.is_finite() || t <= 0.0 {
        return *a;
    }
    if t >= 1.0 {
        return *b;
    }

    let fog_near = lerp_f32(a.fog_near, b.fog_near, t);
    let fog_far = lerp_f32(a.fog_far, b.fog_far, t);
    let fog_min = lerp_f32(a.depth_fog_params[2], b.depth_fog_params[2], t);
    let fog_max = lerp_f32(a.depth_fog_params[3], b.depth_fog_params[3], t);
    let depth_fog_params =
        DepthFogCoeffs::from_ps2_params(fog_far, fog_near, fog_max, fog_min).to_gpu_vec4();

    let curve_kind = if t < 0.5 {
        a.curve_type & FOG_CURVE_KIND_MASK
    } else {
        b.curve_type & FOG_CURVE_KIND_MASK
    };
    let radial_flag = b.curve_type & FOG_CURVE_FLAG_RADIAL_DISTANCE;

    FogUniforms {
        fog_color: lerp_vec4(a.fog_color, b.fog_color, t),
        fog_near,
        fog_far,
        density: lerp_f32(a.density, b.density, t),
        time: b.time,
        step_count: b.step_count,
        curve_type: curve_kind | radial_flag,
        speed_mult: lerp_f32(a.speed_mult, b.speed_mult, t),
        ambient_fog_coupling: lerp_f32(a.ambient_fog_coupling, b.ambient_fog_coupling, t),
        layer1_uv_scale: lerp_vec4(a.layer1_uv_scale, b.layer1_uv_scale, t),
        layer2_params: [
            lerp_f32(a.layer2_params[0], b.layer2_params[0], t),
            lerp_f32(a.layer2_params[1], b.layer2_params[1], t),
            lerp_f32(a.layer2_params[2], b.layer2_params[2], t),
            lerp_f32(a.layer2_params[3], b.layer2_params[3], t),
        ],
        layer_transparencies: [
            lerp_f32(a.layer_transparencies[0], b.layer_transparencies[0], t),
            lerp_f32(a.layer_transparencies[1], b.layer_transparencies[1], t),
            b.layer_transparencies[2],
            b.layer_transparencies[3],
        ],
        shadow_view_proj: b.shadow_view_proj,
        depth_fog_params,
        screen_fog_uv: [
            b.screen_fog_uv[0],
            b.screen_fog_uv[1],
            lerp_f32(a.screen_fog_uv[2], b.screen_fog_uv[2], t),
            lerp_f32(a.screen_fog_uv[3], b.screen_fog_uv[3], t),
        ],
        wind_vec: b.wind_vec,
        particle_color: lerp_vec4(a.particle_color, b.particle_color, t),
        modern_fog_params: lerp_vec4(a.modern_fog_params, b.modern_fog_params, t),
    }
}
