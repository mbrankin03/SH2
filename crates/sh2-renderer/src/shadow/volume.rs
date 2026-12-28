//! Pure CPU `.kg1` / `.kg2` shadow volume extrusion (`sh2shd_shadow_model.c`, `sh2pc.exe`
//! `0x444b20` / `0x4449f0`, up to 4 casters @ `0x5aad70`) and lit-room drop shadow floor
//! flattening (`sh2pc.exe` `0x5a7c90`, `SLUS_202.28` `sh2shd_make_drop_shadow_plane` @ `0x001a5660`).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;
use std::collections::HashMap;

/// Maximum simultaneous character `.kg1` shadow casters per frame (`sh2pc.exe` `0x5aad70`).
pub const MAX_KG1_SHADOW_CASTERS: usize = 4;

/// Default background `.kg2` shadow volume extrusion distance in PS2 world mm (`6000.0` mm),
/// derived directly from [`super::shadow_env::DEFAULT_ENV_BG`] (`SLUS_202.28` `default_env_bg`
/// `0x00375bc8` / `sh2shd_get_shadow_env_bg` `0x0027e310`).
pub const DEFAULT_BG_SHADOW_EXTRUDE_DIST_MM: f32 = super::shadow_env::DEFAULT_ENV_BG.dist_mm;

/// Default character `.kg1` shadow volume extrusion distance in PS2 world mm (`4000.0` mm),
/// derived directly from [`super::shadow_env::DEFAULT_ENV_CHR`] (`SLUS_202.28` `default_env_chr`
/// `0x00375bd0` / `sh2shd_get_shadow_env_chr` `0x0027e7c0`; `sh2pc.exe` `FUN_005aaf60`
/// `0x005aaf60`, `sh2pc_005a0000.c:4784` `0x457a0000`).
pub const DEFAULT_CHR_SHADOW_EXTRUDE_DIST_MM: f32 = super::shadow_env::DEFAULT_ENV_CHR.dist_mm;

/// Default shadow volume extrusion distance in PS2 world mm (`6000.0` mm, alias of
/// [`DEFAULT_BG_SHADOW_EXTRUDE_DIST_MM`] from `SLUS_202.28` `default_env_bg` `0x00375bc8`).
pub const DEFAULT_SHADOW_EXTRUDE_DIST_MM: f32 = DEFAULT_BG_SHADOW_EXTRUDE_DIST_MM;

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

/// GPU Z-fail numerical-precision bias (no PS2/PC binary counterpart): front-cap offset along the
/// extrusion ray in PS2 world mm (`4.0` mm) for triangle strips (`strip_type 5 | 6 | 8 | 9` and
/// `.kg1`) and billboards (`3 | 4 | 10`), pushing front caps and side-quad near edges slightly
/// behind coplanar surface depth in both `ClassicPs2Stencil` and Enhanced modes while keeping
/// volumes watertight (`SH2-420`).
pub const FRONT_CAP_RAY_BIAS_MM: f32 = 4.0;

/// GPU Z-fail numerical-precision bias (no PS2/PC binary counterpart): maximum fraction of
/// `extrude_dist` allowed for [`FRONT_CAP_RAY_BIAS_MM`] so short shadow volumes never invert front
/// and back caps (`SH2-420`).
pub const FRONT_CAP_MAX_BIAS_FRACTION: f32 = 0.25;

/// Compact 16-byte vertex for shadow volume and drop-shadow GPU buffers.
///
/// `alpha` is `1.0` for stencil shadow volumes and evaluates `sh2shd_get_height_for_alpha`
/// (`SLUS_202.28` `0x0018dc50`) for floor drop shadows (`SH2-268`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct ShadowVolumeVertex {
    /// World-space position in PS2 mm (Y-down).
    pub position: [f32; 3],
    /// Normalized per-vertex alpha multiplier in `[0.0, 1.0]` (`1.0` for stencil volumes).
    pub alpha: f32,
}

/// Quantized vertex key (0.5 mm precision) for silhouette edge adjacency matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct QuantizedPos([i32; 3]);

impl QuantizedPos {
    #[inline]
    fn from_vec3(v: Vec3) -> Self {
        Self([
            (v.x * 2.0).round() as i32,
            (v.y * 2.0).round() as i32,
            (v.z * 2.0).round() as i32,
        ])
    }
}

/// Reusable CPU scratch storage for [`extrude_kg1_stencil_volume_filtered_into`] and
/// [`extrude_kg2_stencil_volume_into`], avoiding per-part `HashMap` allocations (`SH2-182`).
#[derive(Default)]
pub struct ShadowVolumeScratch {
    edge_counts: HashMap<(QuantizedPos, QuantizedPos), (Vec3, Vec3, i32)>,
}

/// Extrudes a closed Z-fail stencil shadow volume from a character `.kg1` shadow model
/// (`sh2pc.exe` `0x444b20` / `0x4449f0`) away from `light_pos` (PS2 world mm).
///
/// Each `.kg1` part is transformed by `bone_matrices[part.bone_or_object_id]`.
#[must_use]
pub fn extrude_kg1_stencil_volume(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    light_pos: Vec3,
    extrude_dist_mm: f32,
) -> Vec<ShadowVolumeVertex> {
    extrude_kg1_stencil_volume_filtered(kg, bone_matrices, light_pos, extrude_dist_mm, &[])
}

/// Extrudes a closed Z-fail stencil shadow volume from a character `.kg1` shadow model while
/// skipping any part whose `bone_or_object_id` is listed in `excluded_parts`
/// (`SLUS_202.28` `sh2shd_del_jms_upper_body` `0x001a5e60` / `sh2shd_del_jms_head` `0x001a5f60`).
#[must_use]
pub fn extrude_kg1_stencil_volume_filtered(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    light_pos: Vec3,
    extrude_dist_mm: f32,
    excluded_parts: &[u16],
) -> Vec<ShadowVolumeVertex> {
    let mut out = Vec::new();
    let mut scratch = ShadowVolumeScratch::default();
    extrude_kg1_stencil_volume_filtered_into(
        kg,
        bone_matrices,
        light_pos,
        extrude_dist_mm,
        excluded_parts,
        &mut scratch,
        &mut out,
    );
    out
}

/// Reusable-buffer variant of [`extrude_kg1_stencil_volume_filtered`], appending extruded vertices
/// into `out` while reusing `scratch`'s silhouette edge map across all `.kg1` parts (`SH2-182`).
pub fn extrude_kg1_stencil_volume_filtered_into(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    light_pos: Vec3,
    extrude_dist_mm: f32,
    excluded_parts: &[u16],
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    if !extrude_dist_mm.is_finite() || extrude_dist_mm <= 0.0 {
        return;
    }
    let dist = extrude_dist_mm;

    for part in &kg.parts {
        if excluded_parts.contains(&part.bone_or_object_id) {
            continue;
        }
        let bone_idx = part.bone_or_object_id as usize;
        let mat = bone_matrices
            .get(bone_idx)
            .map(Mat4::from_cols_array_2d)
            .unwrap_or(Mat4::IDENTITY);
        extrude_part_triangles(part, mat, light_pos, dist, |_| true, scratch, out);
    }
}

/// Extrudes a closed Z-fail stencil shadow volume from a static room `.kg2` shadow model
/// (`LoadBg/loadbg_kg2.c`, `SLUS_202.28` `sh2shd_init_outdoor_man2` @ `0x001a0920`) away from
/// `light_pos` (PS2 world mm), using each part's embedded 4x4 `world_matrix`.
#[must_use]
pub fn extrude_kg2_stencil_volume(
    kg: &KgFile,
    light_pos: Vec3,
    extrude_dist_mm: f32,
) -> Vec<ShadowVolumeVertex> {
    let mut out = Vec::new();
    let mut scratch = ShadowVolumeScratch::default();
    extrude_kg2_stencil_volume_into(kg, light_pos, extrude_dist_mm, &mut scratch, &mut out);
    out
}

/// Reusable-buffer variant of [`extrude_kg2_stencil_volume`], appending extruded vertices into
/// `out` while reusing `scratch`'s silhouette edge map across all `.kg2` parts (`SH2-182`).
pub fn extrude_kg2_stencil_volume_into(
    kg: &KgFile,
    light_pos: Vec3,
    extrude_dist_mm: f32,
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    extrude_kg2_stencil_volume_filtered_into(kg, light_pos, extrude_dist_mm, &[], scratch, out);
}

/// Filtered variant of [`extrude_kg2_stencil_volume_into`] skipping any `.kg2` object whose
/// `bone_or_object_id` is suppressed by `sh2shd_off_obj` (`SLUS_202.28` `0x001a5960`, `SH2-268`).
pub fn extrude_kg2_stencil_volume_filtered_into(
    kg: &KgFile,
    light_pos: Vec3,
    extrude_dist_mm: f32,
    excluded_objects: &[u16],
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    if !extrude_dist_mm.is_finite() || extrude_dist_mm <= 0.0 {
        return;
    }
    let dist = extrude_dist_mm;

    for part in &kg.parts {
        if excluded_objects.contains(&part.bone_or_object_id) {
            continue;
        }
        let mat = if part.has_embedded_matrix() {
            Mat4::from_cols_array_2d(&part.world_matrix)
        } else {
            Mat4::IDENTITY
        };
        extrude_part_triangles(part, mat, light_pos, dist, |_| true, scratch, out);
    }
}

/// Flattens a character `.kg1` shadow model onto a horizontal floor plane `y = floor_y`
/// (`sh2pc.exe` `0x5a7c90`, `SLUS_202.28` `sh2shd_make_drop_shadow_plane` @ `0x001a5660`)
/// for lit rooms or dark rooms with `shadow_darkness == 0`.
///
/// `light_dir` points from the overhead light toward the floor (in PS2 Y-down space, `light_dir.y > 0.0`).
#[must_use]
pub fn flatten_kg1_drop_shadow(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    floor_y: f32,
    light_dir: Vec3,
) -> Vec<ShadowVolumeVertex> {
    flatten_kg1_drop_shadow_with_height_alpha(kg, bone_matrices, floor_y, light_dir, None, 0, &[])
}

/// Flattens a character `.kg1` shadow model onto `y = floor_y` with PS2 per-vertex height alpha
/// attenuation (`sh2shd_get_height_for_alpha` `0x0018dc50` + `sh2shd_renew_char_man_for_drop`
/// `0x0018da80`) and optional part suppression (`sh2shd_off_char_obj` `0x001a5bc0`, `SH2-268`),
/// using the PS2 prototype floor offset ([`DROP_SHADOW_FLOOR_BIAS_MM`] = `10.0` mm).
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
/// height alpha attenuation (`sh2shd_get_height_for_alpha` `0x0018dc50`), supporting both PS2
/// prototype (`DROP_SHADOW_FLOOR_BIAS_MM` = `10.0` mm) and retail PC
/// (`PC_DROP_SHADOW_FLOOR_BIAS_MM` = `16.0` mm, `sh2pc.exe` `FUN_005a7560:2193`) floor offsets.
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

/// Extended variant of [`flatten_kg1_drop_shadow_with_bias`] applying camera-distance fade
/// (`alpha_scale`, [`evaluate_drop_shadow_distance_fade`], `sh2pc.exe` `FUN_005a7560:2202-2220`),
/// optional parent-character `(high_y, low_y)` inheritance for held weapons (`0x800..=0x80a`,
/// `FUN_005aa620:4195-4203`), and `FUN_005a9740:3594` default `(-700.0, 0.0)` range for unlisted
/// `chara_id` values.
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
    let mut out = Vec::new();
    let default_dir = Vec3::from_array(PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR).normalize();
    let raw_dir = light_dir.normalize_or(default_dir);
    // Exact `SLUS_202.28` `sceVu0DropShadowMatrix` (`0x00208d08`) / `sh2shd_make_drop_shadow_plane`
    // (`0x001a5660`) & `sh2pc.exe` `FUN_005a4b50` (`0x005a4b50`) planar projection: no `0.25`
    // slope floor and no `[-1500, 2500]` clamp; only fall back to `_1871` (`0x002b96c0`) if the
    // light ray is mathematically parallel to the horizontal floor (`|dir.y| <= 1e-6`).
    let dir = if raw_dir.y.abs() <= 1e-6 {
        default_dir
    } else {
        raw_dir
    };
    let target_y = floor_y - floor_bias_mm;
    let clamped_scale = alpha_scale.clamp(0.0, 1.0);
    let height_range = height_range_override.or_else(|| {
        chara_id.map(|id| {
            super::draw_order::compute_drop_shadow_height_range(
                id,
                bone_matrices,
                drama_demo_number,
            )
            .unwrap_or_else(|| {
                // `sh2pc.exe` `FUN_005a9740:3594` + `FUN_005aa620:4193`: unlisted IDs default
                // `low = 0.0`, `high = low - 700.0` (or `high = low` when `demo == 3`).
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
                    let height_alpha = height_range.map_or(1.0, |(high_y, low_y)| {
                        super::draw_order::evaluate_drop_shadow_height_alpha(wp.y, high_y, low_y)
                    });
                    // Exact parallel planar projection onto `y = target_y` (`sceVu0DropShadowMatrix` `0x00208d08`)
                    let t = (target_y - wp.y) / dir.y;
                    let px = wp.x + dir.x * t;
                    let pz = wp.z + dir.z * t;
                    out.push(ShadowVolumeVertex {
                        position: [px, target_y, pz],
                        alpha: height_alpha * clamped_scale,
                    });
                }
            }
        }
    }

    out
}

pub(super) fn extrude_part_triangles(
    part: &sh2_assets::formats::kg::KgPart,
    mat: Mat4,
    light_pos: Vec3,
    extrude_dist: f32,
    strip_filter: impl Fn(&sh2_assets::formats::kg::KgStrip) -> bool,
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    // Collect light-facing triangles and count directed silhouette edges.
    // An edge (a -> b) cancelled by a neighbor's (b -> a) is interior; uncancelled edges form the silhouette!
    let edge_counts = &mut scratch.edge_counts;
    edge_counts.clear();

    for strip in &part.strips {
        if !strip_filter(strip) {
            continue;
        }
        for tri in strip.to_triangles() {
            let v0 = mat.transform_point3(Vec3::from_array(tri.vertices[0]));
            let v1 = mat.transform_point3(Vec3::from_array(tri.vertices[1]));
            let v2 = mat.transform_point3(Vec3::from_array(tri.vertices[2]));

            let face_n = (v1 - v0).cross(v2 - v0);
            let centroid = (v0 + v1 + v2) * (1.0 / 3.0);
            let to_light = light_pos - centroid;

            // Only triangles facing the light cast the shadow volume caps and silhouette
            if face_n.dot(to_light) <= 0.0 {
                continue;
            }

            // Front cap pushed along the extrusion ray (clamped to `0.25 * extrude_dist`) to
            // avoid coplanar Z-fail self-shadowing while matching side-quad near edges (`SH2-420`).
            let f0 = bias_front_cap_point(v0, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
            let f1 = bias_front_cap_point(v1, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
            let f2 = bias_front_cap_point(v2, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
            let e0 = extrude_point(v0, light_pos, extrude_dist);
            let e1 = extrude_point(v1, light_pos, extrude_dist);
            let e2 = extrude_point(v2, light_pos, extrude_dist);

            push_tri(out, f0, f1, f2);
            // Far extruded back cap (reversed winding to close the volume)
            push_tri(out, e0, e2, e1);

            for (a, b) in [(v0, v1), (v1, v2), (v2, v0)] {
                let qa = QuantizedPos::from_vec3(a);
                let qb = QuantizedPos::from_vec3(b);
                if let Some(entry) = edge_counts.get_mut(&(qb, qa)) {
                    entry.2 -= 1;
                } else {
                    edge_counts
                        .entry((qa, qb))
                        .and_modify(|e| e.2 += 1)
                        .or_insert((a, b, 1));
                }
            }
        }
    }

    // Extrude every remaining silhouette edge into a quad (2 triangles) sharing the exact
    // biased front-cap vertices `(f0, f1)` so the closed volume stays watertight.
    for &(a, b, count) in edge_counts.values() {
        if count == 0 {
            continue;
        }
        let (p0, p1) = if count > 0 { (a, b) } else { (b, a) };
        let f0 = bias_front_cap_point(p0, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
        let f1 = bias_front_cap_point(p1, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
        let e0 = extrude_point(p0, light_pos, extrude_dist);
        let e1 = extrude_point(p1, light_pos, extrude_dist);
        push_tri(out, f0, e0, f1);
        push_tri(out, f1, e0, e1);
    }
}

#[inline]
pub(super) fn bias_front_cap_point(
    p: Vec3,
    light_pos: Vec3,
    extrude_dist: f32,
    bias_mm: f32,
) -> Vec3 {
    let clamped = bias_mm
        .min(FRONT_CAP_MAX_BIAS_FRACTION * extrude_dist)
        .max(0.0);
    if clamped <= 0.0 {
        return p;
    }
    extrude_point(p, light_pos, clamped)
}

#[inline]
pub(super) fn extrude_point(p: Vec3, light_pos: Vec3, dist: f32) -> Vec3 {
    let dir = (p - light_pos).normalize_or(Vec3::Y);
    p + dir * dist
}

#[inline]
pub(super) fn push_tri(out: &mut Vec<ShadowVolumeVertex>, a: Vec3, b: Vec3, c: Vec3) {
    out.push(ShadowVolumeVertex {
        position: a.to_array(),
        alpha: 1.0,
    });
    out.push(ShadowVolumeVertex {
        position: b.to_array(),
        alpha: 1.0,
    });
    out.push(ShadowVolumeVertex {
        position: c.to_array(),
        alpha: 1.0,
    });
}

#[cfg(test)]
#[path = "volume_tests.rs"]
mod tests;
