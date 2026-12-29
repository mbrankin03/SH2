//! PS2 / retail PC floor drop-shadow planar projection & `DropShadowEnv` vertex alpha (`SH2-268`,
//! `SH2-440`).
//!
//! Ground truth:
//! - `SLUS_202.28` `sh2shd_renew_drop_shadow_man` (`0x001a4eb0`, `sh2shd_shadow_model.c:1525`):
//!   canonical `10.0` mm floor upward bias (`ground_y - 10.0`).
//! - `SLUS_202.28` `sh2shd_make_drop_shadow_plane` (`0x001a5660`) + `sceVu0DropShadowMatrix`
//!   (`0x00208d08`) / `sh2pc.exe` `FUN_005a6900` (`0x005a6900`) + `FUN_005a4b50` (`0x005a4b50`):
//!   tilted ground-normal planar projection `Q = P + D * dot(n, p0 - P) / dot(n, D)`.
//! - `sh2pc.exe` `FUN_004445c0` (`0x004445c0:0x4445f0..0x44479a`): per-vertex `DropShadowEnv`
//!   alpha interpolation `clamp(2*param1 + (wp.y - high_y) * 2*(radius_or_alpha - param1)/(low_y - high_y), 0, 128) / 255`.

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;

use super::shadow_env::DropShadowEnv;
use super::volume::ShadowVolumeVertex;

/// PS2 drop-shadow floor Y-upward offset (`10.0` mm in PS2 Y-down space: `floor_y - 10.0`,
/// `SLUS_202.28` `sh2shd_renew_drop_shadow_man` `0x001a4eb0`, `sh2shd_shadow_model.c:1525`).
///
/// Prototype-vs-retail drift: retail PC `sh2pc.exe` `FUN_005a7560` (`0x005a7560`,
/// `sh2pc_005a0000.c:2193`) increases this bias to `16.0` mm ([`PC_DROP_SHADOW_FLOOR_BIAS_MM`]).
pub const DROP_SHADOW_FLOOR_BIAS_MM: f32 = 10.0;

/// Retail PC drop-shadow floor Y-upward offset (`16.0` mm, `sh2pc.exe` `FUN_005a7560`
/// `0x005a7560`, `sh2pc_005a0000.c:2193`: `local_6c = local_9c - 16.0`).
pub const PC_DROP_SHADOW_FLOOR_BIAS_MM: f32 = 16.0;

/// Default parallel drop-shadow light direction pointing from overhead light toward the floor in
/// PS2 Y-down space (`-_1871` from `SLUS_202.28` `0x002b96c0` = `-(1000.0, -10000.0, 1000.0)` =
/// `(-1000.0, 10000.0, -1000.0)`), matching `sceVu0DropShadowMatrix` (`0x00208d08`) / `sh2pc.exe`
/// `FUN_005a4b50` (`0x005a4b50`) where `L_x / L_y = -0.1` and `L_z / L_y = -0.1`.
pub const PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR: [f32; 3] = [-1_000.0, 10_000.0, -1_000.0];

/// Camera distance (PS2 world mm) where drop shadows begin fading
/// (`SLUS_202.28` `sh2shd_renew_drop_shadow_man` `0x001a4eb0:1559`, `sh2pc.exe` `FUN_005a7560:2204`).
pub const DROP_SHADOW_FADE_NEAR_MM: f32 = 4_000.0;

/// Camera distance (PS2 world mm) switching to the far fade branch
/// (`SLUS_202.28` `0x001a4eb0:1553`, `sh2pc.exe` `FUN_005a7560:2202`).
pub const DROP_SHADOW_FADE_FAR_MM: f32 = 10_000.0;

/// Minimum drop-shadow fade multiplier (`0.3`, `SLUS_202.28` `0x001a4eb0:1569`, `sh2pc.exe`
/// `FUN_005a7560:2218`).
pub const DROP_SHADOW_FADE_MIN: f32 = 0.3;

/// Maximum D3D8 vertex alpha byte clamp in `sh2pc.exe` `FUN_004445c0` (`0x0044476e`, `ds:0x6315f4`
/// = `128.0` out of `255.0`).
pub const DROP_SHADOW_ALPHA_MAX_BYTE: f32 = 128.0;

/// Evaluates the exact camera-distance drop-shadow alpha fade factor in `[0.3, 1.0]`
/// (`SLUS_202.28` `sh2shd_renew_drop_shadow_man` `0x001a4eb0:1553-1571`, `sh2pc.exe`
/// `FUN_005a7560:2202-2220`).
#[must_use]
pub fn evaluate_drop_shadow_distance_fade(dist_mm: f32) -> f32 {
    if !dist_mm.is_finite() {
        return DROP_SHADOW_FADE_MIN;
    }
    let alpha = if dist_mm > DROP_SHADOW_FADE_FAR_MM {
        (0.1 - (dist_mm - 5_000.0) * 2e-5).max(0.0)
    } else if dist_mm > DROP_SHADOW_FADE_NEAR_MM {
        (1.0 - (dist_mm - DROP_SHADOW_FADE_NEAR_MM) * 0.001).max(0.1)
    } else {
        1.0
    };
    alpha.max(DROP_SHADOW_FADE_MIN)
}

/// Projects world-space vertex `wp` along parallel light travel direction `light_dir` onto the
/// tilted ground plane passing through `plane_origin` with normal `plane_normal`, matching
/// `SLUS_202.28` `sh2shd_make_drop_shadow_plane` (`0x001a5660`) + `sceVu0DropShadowMatrix`
/// (`0x00208d08`) and `sh2pc.exe` `FUN_005a6900` (`0x005a6900`) + `FUN_005a4b50` (`0x005a4b50`).
///
/// Exact equation: `Q = wp + D * dot(n, plane_origin - wp) / dot(n, D)` where `n` is the
/// normalized floor normal (falling back to `(0, -1, 0)` when zero) and `D` falls back to
/// [`PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR`] if parallel to the plane.
#[inline]
#[must_use]
pub fn evaluate_drop_shadow_plane_projection(
    wp: Vec3,
    plane_origin: Vec3,
    plane_normal: Vec3,
    light_dir: Vec3,
) -> Vec3 {
    let default_dir = Vec3::from_array(PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR).normalize();
    let n = plane_normal.normalize_or(Vec3::NEG_Y);
    let mut dir = light_dir.normalize_or(default_dir);
    let mut denom = n.dot(dir);
    if denom.abs() <= 1e-6 {
        dir = default_dir;
        denom = n.dot(dir);
        if denom.abs() <= 1e-6 {
            // Degenerate vertical floor normal: fall back to horizontal plane `n = (0, -1, 0)`.
            let t = (plane_origin.y - wp.y) / dir.y;
            return Vec3::new(wp.x + dir.x * t, plane_origin.y, wp.z + dir.z * t);
        }
    }
    let t = n.dot(plane_origin - wp) / denom;
    if t < 0.0 {
        // Vertex sits below the biased floor plane (e.g., planted shoe sole inside the 16 mm
        // retail PC bias `FUN_005a7560:2193` or over a recessed grate lip in `cc77`, `SH2-445`).
        // Clamp orthogonally onto the plane instead of projecting backward/upward along `-dir`.
        return wp + n * n.dot(plane_origin - wp);
    }
    wp + dir * t
}

/// Evaluates the exact `sh2pc.exe` `FUN_004445c0` (`0x004445c0:0x4445f0..0x44479a`) per-vertex
/// drop-shadow alpha in `[0.0, 1.0]` using [`DropShadowEnv::param1`] (head/high PS2 `[0..128]`
/// alpha) and [`DropShadowEnv::radius_or_alpha`] (foot/low PS2 `[0..128]` alpha):
/// - If `(low_y - high_y).abs() <= 1e-4` (e.g. `demo_id == 3`): `raw = 128.0` (`0x444620`).
/// - Else: `raw = (2.0 * param1 + (wp_y - high_y) * 2.0 * (radius_or_alpha - param1) / (low_y - high_y)).clamp(0.0, 128.0)`.
/// - Returns `(raw / 255.0) * alpha_scale.clamp(0.0, 1.0)`.
///
/// Examples:
/// - `ap84` (`param1 = 32.0, radius_or_alpha = 32.0`): uniform `64.0 / 255.0 ≈ 0.251` (`32/128`).
/// - `default_drop_env` (`param1 = 0.0, radius_or_alpha = 32.0`): `0.0` at head -> `0.251` at feet.
/// - `demo_id == 3` (`high_y == low_y`): uniform `128.0 / 255.0 ≈ 0.502`.
#[inline]
#[must_use]
pub fn evaluate_drop_shadow_env_alpha(
    wp_y: f32,
    high_y: f32,
    low_y: f32,
    drop_env: DropShadowEnv,
    alpha_scale: f32,
) -> f32 {
    let span = low_y - high_y;
    let raw = if span.abs() <= 1e-4 {
        DROP_SHADOW_ALPHA_MAX_BYTE
    } else {
        let base = 2.0 * drop_env.param1;
        let slope = 2.0 * (drop_env.radius_or_alpha - drop_env.param1) / span;
        (base + (wp_y - high_y) * slope).clamp(0.0, DROP_SHADOW_ALPHA_MAX_BYTE)
    };
    (raw / 255.0) * alpha_scale.clamp(0.0, 1.0)
}

/// Flattens a character `.kg1` shadow model onto a horizontal floor plane `y = floor_y - 10.0`
/// (`SLUS_202.28` `sh2shd_make_drop_shadow_plane` @ `0x001a5660`).
#[must_use]
pub fn flatten_kg1_drop_shadow(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    floor_y: f32,
    light_dir: Vec3,
) -> Vec<ShadowVolumeVertex> {
    flatten_kg1_drop_shadow_with_height_alpha(kg, bone_matrices, floor_y, light_dir, None, 0, &[])
}

/// Flattens a character `.kg1` shadow model onto `y = floor_y - 10.0` with PS2 per-vertex height
/// alpha attenuation (`sh2shd_get_height_for_alpha` `0x0018dc50`) and optional part suppression.
#[must_use]
pub fn flatten_kg1_drop_shadow_with_height_alpha(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    floor_y: f32,
    light_dir: Vec3,
    chara_id: Option<u16>,
    drama_demo_number: u32,
    excluded_parts: &[u16],
) -> Vec<ShadowVolumeVertex> {
    flatten_kg1_drop_shadow_with_bias(
        kg,
        bone_matrices,
        floor_y,
        light_dir,
        chara_id,
        drama_demo_number,
        excluded_parts,
        DROP_SHADOW_FLOOR_BIAS_MM,
    )
}

/// Flattens a character `.kg1` shadow model onto `y = floor_y - floor_bias_mm` with per-vertex
/// height alpha attenuation (`sh2shd_get_height_for_alpha` `0x0018dc50`).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn flatten_kg1_drop_shadow_with_bias(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    floor_y: f32,
    light_dir: Vec3,
    chara_id: Option<u16>,
    drama_demo_number: u32,
    excluded_parts: &[u16],
    floor_bias_mm: f32,
) -> Vec<ShadowVolumeVertex> {
    flatten_kg1_drop_shadow_with_options(
        kg,
        bone_matrices,
        floor_y,
        light_dir,
        chara_id,
        drama_demo_number,
        excluded_parts,
        floor_bias_mm,
        1.0,
        None,
    )
}

/// Horizontal-floor variant of [`flatten_kg1_drop_shadow_with_plane`] preserving backwards
/// compatibility with callers that pass `floor_y` without a tilted ground normal or
/// [`DropShadowEnv`].
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn flatten_kg1_drop_shadow_with_options(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    floor_y: f32,
    light_dir: Vec3,
    chara_id: Option<u16>,
    drama_demo_number: u32,
    excluded_parts: &[u16],
    floor_bias_mm: f32,
    alpha_scale: f32,
    height_range_override: Option<(f32, f32)>,
) -> Vec<ShadowVolumeVertex> {
    flatten_kg1_drop_shadow_with_plane(
        kg,
        bone_matrices,
        Vec3::new(0.0, floor_y, 0.0),
        Vec3::NEG_Y,
        light_dir,
        chara_id,
        drama_demo_number,
        excluded_parts,
        floor_bias_mm,
        alpha_scale,
        height_range_override,
        None,
    )
}

/// Full 1:1 PS2/PC drop-shadow flattener (`SLUS_202.28` `sh2shd_make_drop_shadow_plane`
/// `0x001a5660` + `sceVu0DropShadowMatrix` `0x00208d08` + `sh2pc.exe` `FUN_004445c0` `0x004445c0`):
/// - Projects every `.kg1` vertex onto the tilted ground plane passing through
///   `(ground_pos_mm.x, ground_pos_mm.y - floor_bias_mm, ground_pos_mm.z)` with normal
///   `ground_normal`.
/// - When `drop_env` is `Some(env)`, computes exact `FUN_004445c0` per-vertex alpha from
///   `(env.param1, env.radius_or_alpha)` scaled by `alpha_scale`; when `None`, falls back to
///   normalized `[0.0, 1.0]` height alpha scaled by `alpha_scale`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn flatten_kg1_drop_shadow_with_plane(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    ground_pos_mm: Vec3,
    ground_normal: Vec3,
    light_dir: Vec3,
    chara_id: Option<u16>,
    drama_demo_number: u32,
    excluded_parts: &[u16],
    floor_bias_mm: f32,
    alpha_scale: f32,
    height_range_override: Option<(f32, f32)>,
    drop_env: Option<DropShadowEnv>,
) -> Vec<ShadowVolumeVertex> {
    let mut out = Vec::new();
    let plane_origin = Vec3::new(
        ground_pos_mm.x,
        ground_pos_mm.y - floor_bias_mm,
        ground_pos_mm.z,
    );
    let clamped_scale = alpha_scale.clamp(0.0, 1.0);
    let height_range = height_range_override.or_else(|| {
        chara_id.map(|id| {
            super::draw_order::compute_drop_shadow_height_range(
                id,
                bone_matrices,
                drama_demo_number,
            )
            .unwrap_or_else(|| {
                let low = 0.0;
                let high = if drama_demo_number == 3 {
                    low
                } else {
                    low - super::draw_order::DROP_SHADOW_HEIGHT_WINDOW_MM
                };
                (high, low)
            })
        })
    });

    for part in &kg.parts {
        if excluded_parts.contains(&part.bone_or_object_id) {
            continue;
        }
        let bone_idx = part.bone_or_object_id as usize;
        let mat = bone_matrices
            .get(bone_idx)
            .map(Mat4::from_cols_array_2d)
            .unwrap_or(Mat4::IDENTITY);

        for strip in &part.strips {
            for tri in strip.to_triangles() {
                for v in tri.vertices {
                    let wp = mat.transform_point3(Vec3::from_array(v));
                    let alpha = match (drop_env, height_range) {
                        (Some(env), Some((high_y, low_y))) => {
                            evaluate_drop_shadow_env_alpha(wp.y, high_y, low_y, env, clamped_scale)
                        }
                        (Some(env), None) => {
                            evaluate_drop_shadow_env_alpha(wp.y, 0.0, 0.0, env, clamped_scale)
                        }
                        (None, Some((high_y, low_y))) => {
                            super::draw_order::evaluate_drop_shadow_height_alpha(
                                wp.y, high_y, low_y,
                            ) * clamped_scale
                        }
                        (None, None) => clamped_scale,
                    };
                    let proj = evaluate_drop_shadow_plane_projection(
                        wp,
                        plane_origin,
                        ground_normal,
                        light_dir,
                    );
                    out.push(ShadowVolumeVertex {
                        position: proj.to_array(),
                        alpha,
                    });
                }
            }
        }
    }

    out
}
