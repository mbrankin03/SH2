//! Pure interpolation helpers for indoor `DrawEnvData` lighting and `RoomFogEvaluation` (`SH2-515`).
//!
//! Retail `ap`, `hp`, and `ru` areas ship **zero** `.fcl` files on disk (only `psGB.fcl`,
//! `rrGB.fcl`, and `bg2/ma/maGB.fcl` exist indoors). Interpolating [`DrawEnvData`] and
//! [`RoomFogEvaluation`] (plus `FogUniforms` in `sh2-renderer::fog::blend`) guarantees smooth
//! lighting/fog cross-fades across **every** indoor area without relying on `.fcl` records.

use crate::fog::{Ps2FogLayerParams, RoomFogEvaluation};
use crate::lighting::{
    DrawEnvBgSpotlight, DrawEnvData, DrawEnvDirectionalLight, DrawEnvPointLight,
};

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp_f32(a[0], b[0], t),
        lerp_f32(a[1], b[1], t),
        lerp_f32(a[2], b[2], t),
    ]
}

#[inline]
fn lerp_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp_f32(a[0], b[0], t),
        lerp_f32(a[1], b[1], t),
        lerp_f32(a[2], b[2], t),
        lerp_f32(a[3], b[3], t),
    ]
}

fn lerp_dir_or_fallback(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let raw = lerp_rgb(a, b, t);
    let len_sq = raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2];
    if len_sq > 1e-8 {
        let inv = len_sq.sqrt().recip();
        [raw[0] * inv, raw[1] * inv, raw[2] * inv]
    } else if t < 0.5 {
        a
    } else {
        b
    }
}

fn lerp_point_light(
    a: DrawEnvPointLight,
    a_active: bool,
    b: DrawEnvPointLight,
    b_active: bool,
    t: f32,
) -> DrawEnvPointLight {
    match (a_active, b_active) {
        (true, true) => DrawEnvPointLight {
            color: lerp_rgb(a.color, b.color, t),
            near_dist: lerp_f32(a.near_dist, b.near_dist, t),
            far_dist: lerp_f32(a.far_dist, b.far_dist, t),
            position: lerp_rgb(a.position, b.position, t),
        },
        (true, false) => DrawEnvPointLight {
            color: lerp_rgb(a.color, [0.0; 3], t),
            near_dist: a.near_dist,
            far_dist: a.far_dist,
            position: a.position,
        },
        (false, true) => DrawEnvPointLight {
            color: lerp_rgb([0.0; 3], b.color, t),
            near_dist: b.near_dist,
            far_dist: b.far_dist,
            position: b.position,
        },
        (false, false) => DrawEnvPointLight::default(),
    }
}

fn lerp_bg_spotlight(
    a: Option<DrawEnvBgSpotlight>,
    b: Option<DrawEnvBgSpotlight>,
    t: f32,
) -> Option<DrawEnvBgSpotlight> {
    match (a, b) {
        (Some(sa), Some(sb)) => Some(DrawEnvBgSpotlight {
            color: lerp_rgb(sa.color, sb.color, t),
            inner_dist: lerp_f32(sa.inner_dist, sb.inner_dist, t),
            cos_outer: lerp_f32(sa.cos_outer, sb.cos_outer, t),
            near_dist: lerp_f32(sa.near_dist, sb.near_dist, t),
            far_dist: lerp_f32(sa.far_dist, sb.far_dist, t),
            position: lerp_rgb(sa.position, sb.position, t),
            direction: lerp_dir_or_fallback(sa.direction, sb.direction, t),
        }),
        (Some(sa), None) => Some(DrawEnvBgSpotlight {
            color: lerp_rgb(sa.color, [0.0; 3], t),
            ..sa
        }),
        (None, Some(sb)) => Some(DrawEnvBgSpotlight {
            color: lerp_rgb([0.0; 3], sb.color, t),
            ..sb
        }),
        (None, None) => None,
    }
}

/// Linearly interpolates two PS2 `DrawEnvData` lighting/atmosphere tables at `t` clamped to `[0.0, 1.0]`.
///
/// Exact endpoints return `*a` (`t <= 0.0`) or `*b` (`t >= 1.0`) bit-identically.
/// Inactive point/fake/BG lights fade smoothly toward/from zero RGB so lights never pop mid-doorway.
/// Directional light colors respect `DrawEnvData +0x04` (`para_num`) suppression via
/// [`DrawEnvData::effective_directional_light_color`].
#[must_use]
pub fn lerp_draw_env_data(a: &DrawEnvData, b: &DrawEnvData, t: f32) -> DrawEnvData {
    if !t.is_finite() || t <= 0.0 {
        return *a;
    }
    if t >= 1.0 {
        return *b;
    }
    let discrete = if t < 0.5 { a } else { b };
    let mut directional_lights = [DrawEnvDirectionalLight {
        direction: [0.0, 1.0, 0.0],
        color: [0.0; 3],
    }; 3];
    for (slot, out_light) in directional_lights.iter_mut().enumerate() {
        let ca = a.effective_directional_light_color(slot);
        let cb = b.effective_directional_light_color(slot);
        *out_light = DrawEnvDirectionalLight {
            direction: lerp_dir_or_fallback(
                a.directional_lights[slot].direction,
                b.directional_lights[slot].direction,
                t,
            ),
            color: lerp_rgb(ca, cb, t),
        };
    }

    let mut point_lights = [DrawEnvPointLight::default(); 5];
    let pt_count = a.point_light_count.max(b.point_light_count).min(5);
    for (i, slot) in point_lights.iter_mut().enumerate() {
        *slot = lerp_point_light(
            a.point_lights[i],
            i < usize::from(a.point_light_count),
            b.point_lights[i],
            i < usize::from(b.point_light_count),
            t,
        );
    }

    let mut fake_point_lights = [DrawEnvPointLight::default(); 2];
    let fake_count = a
        .fake_point_light_count
        .max(b.fake_point_light_count)
        .min(2);
    for (i, slot) in fake_point_lights.iter_mut().enumerate() {
        *slot = lerp_point_light(
            a.fake_point_lights[i],
            i < usize::from(a.fake_point_light_count),
            b.fake_point_lights[i],
            i < usize::from(b.fake_point_light_count),
            t,
        );
    }

    let clear_color_rgb = [
        lerp_f32(
            f32::from(a.clear_color_rgb[0]),
            f32::from(b.clear_color_rgb[0]),
            t,
        )
        .round()
        .clamp(0.0, 255.0) as u8,
        lerp_f32(
            f32::from(a.clear_color_rgb[1]),
            f32::from(b.clear_color_rgb[1]),
            t,
        )
        .round()
        .clamp(0.0, 255.0) as u8,
        lerp_f32(
            f32::from(a.clear_color_rgb[2]),
            f32::from(b.clear_color_rgb[2]),
            t,
        )
        .round()
        .clamp(0.0, 255.0) as u8,
    ];

    let bg_spotlight = lerp_bg_spotlight(a.bg_spotlight, b.bg_spotlight, t);
    let bg_spot_mode = if bg_spotlight.is_some() {
        if a.bg_spot_mode != 0xff {
            a.bg_spot_mode
        } else {
            b.bg_spot_mode
        }
    } else {
        0xff
    };

    DrawEnvData {
        room_no: discrete.room_no,
        stage_id: discrete.stage_id,
        flags: discrete.flags,
        // All 3 directional colors already had `para_num` applied above; zero prevents double-suppressing.
        para_num: 0,
        fake_point_light_count: fake_count,
        point_light_count: pt_count,
        bg_spot_mode,
        shadow_darkness: discrete.shadow_darkness,
        shadow_color: discrete.shadow_color,
        shadow_force_light: discrete.shadow_force_light,
        shadow_dense: discrete.shadow_dense,
        clear_color_rgb,
        fog_color_scale: lerp_f32(a.fog_color_scale, b.fog_color_scale, t),
        fog_color_rgba: lerp_rgba(a.fog_color_rgba, b.fog_color_rgba, t),
        directional_lights,
        flashlight_color: lerp_rgb(a.flashlight_color, b.flashlight_color, t),
        flashlight_inner_dist: lerp_f32(a.flashlight_inner_dist, b.flashlight_inner_dist, t),
        flashlight_start_dist: lerp_f32(a.flashlight_start_dist, b.flashlight_start_dist, t),
        flashlight_range: lerp_f32(a.flashlight_range, b.flashlight_range, t),
        flashlight_outer_rad: lerp_f32(a.flashlight_outer_rad, b.flashlight_outer_rad, t),
        clip_near: lerp_f32(a.clip_near, b.clip_near, t),
        clip_far: lerp_f32(a.clip_far, b.clip_far, t),
        fog_near: lerp_f32(a.fog_near, b.fog_near, t),
        fog_far: lerp_f32(a.fog_far, b.fog_far, t),
        fog_max: lerp_f32(a.fog_max, b.fog_max, t),
        fog_min: lerp_f32(a.fog_min, b.fog_min, t),
        point_lights,
        fake_point_lights,
        bg_spotlight,
        ambient: lerp_rgb(a.ambient, b.ambient, t),
        ambient_scale: lerp_f32(a.ambient_scale, b.ambient_scale, t),
        base_ambient: lerp_rgb(a.base_ambient, b.base_ambient, t),
        base_color: lerp_rgb(a.base_color, b.base_color, t),
        vertex_ambient: lerp_rgb(a.vertex_ambient, b.vertex_ambient, t),
        vertex_ambient_w: lerp_f32(a.vertex_ambient_w, b.vertex_ambient_w, t),
    }
}

/// Linearly interpolates two evaluated [`RoomFogEvaluation`] records at `t` clamped to `[0.0, 1.0]`.
///
/// Works for indoor areas without `.fcl` files (`ap`, `hp`, `ru`) because it blends the output of
/// [`crate::fog::evaluate_stage_fog_with_fixes`]. Exact endpoints return `*a` / `*b` bit-identically.
#[must_use]
pub fn lerp_room_fog_evaluation(
    a: &RoomFogEvaluation,
    b: &RoomFogEvaluation,
    t: f32,
) -> RoomFogEvaluation {
    if !t.is_finite() || t <= 0.0 {
        return *a;
    }
    if t >= 1.0 {
        return *b;
    }
    let discrete = if t < 0.5 { a } else { b };
    let layers = Ps2FogLayerParams {
        layer1_x1: lerp_f32(a.layers.layer1_x1, b.layers.layer1_x1, t),
        layer1_x2: lerp_f32(a.layers.layer1_x2, b.layers.layer1_x2, t),
        layer1_y1: lerp_f32(a.layers.layer1_y1, b.layers.layer1_y1, t),
        layer1_y2: lerp_f32(a.layers.layer1_y2, b.layers.layer1_y2, t),
        layer2_complexity: lerp_f32(a.layers.layer2_complexity, b.layers.layer2_complexity, t),
        layer2_density_add: lerp_f32(a.layers.layer2_density_add, b.layers.layer2_density_add, t),
        layer2_density_mult: lerp_f32(
            a.layers.layer2_density_mult,
            b.layers.layer2_density_mult,
            t,
        ),
        transparency_layer1: lerp_f32(
            f32::from(a.layers.transparency_layer1),
            f32::from(b.layers.transparency_layer1),
            t,
        )
        .round()
        .clamp(0.0, 255.0) as u8,
        transparency_layer2: lerp_f32(
            f32::from(a.layers.transparency_layer2),
            f32::from(b.layers.transparency_layer2),
            t,
        )
        .round()
        .clamp(0.0, 255.0) as u8,
    };

    RoomFogEvaluation {
        fog_color: lerp_rgba(a.fog_color, b.fog_color, t),
        fog_near_mm: lerp_f32(a.fog_near_mm, b.fog_near_mm, t),
        fog_far_mm: lerp_f32(a.fog_far_mm, b.fog_far_mm, t),
        fog_min: lerp_f32(a.fog_min, b.fog_min, t),
        fog_max: lerp_f32(a.fog_max, b.fog_max, t),
        density: lerp_f32(a.density, b.density, t),
        curve: discrete.curve,
        speed_mult: lerp_f32(a.speed_mult, b.speed_mult, t),
        grid_repulsion_override: discrete.grid_repulsion_override,
        layers,
        particle_count: discrete.particle_count,
        particle_range_x_mm: lerp_f32(a.particle_range_x_mm, b.particle_range_x_mm, t),
        particle_range_z_mm: lerp_f32(a.particle_range_z_mm, b.particle_range_z_mm, t),
        particle_fixed_y_mm: discrete.particle_fixed_y_mm,
        particle_size_mm: lerp_f32(a.particle_size_mm, b.particle_size_mm, t),
        particle_subdiv: discrete.particle_subdiv,
        particle_alpha_u8: lerp_f32(
            f32::from(a.particle_alpha_u8),
            f32::from(b.particle_alpha_u8),
            t,
        )
        .round()
        .clamp(0.0, 255.0) as u8,
        particle_floor_follow: discrete.particle_floor_follow,
        particle_color_rgb: lerp_rgb(a.particle_color_rgb, b.particle_color_rgb, t),
        james_fog_influence_mm: lerp_f32(a.james_fog_influence_mm, b.james_fog_influence_mm, t),
        outdoor_layers_enabled: discrete.outdoor_layers_enabled,
        final_boss_upper_override: discrete.final_boss_upper_override,
    }
}
