//! Pure CPU `.kg1` / `.kg2` shadow volume extrusion (`sh2shd_shadow_model.c`, `sh2pc.exe`
//! `0x444b20` / `0x4449f0`, up to 4 casters @ `0x5aad70`) and lit-room drop shadow floor
//! flattening (`sh2pc.exe` `0x5a7c90`, `SLUS_202.28` `sh2shd_make_drop_shadow_plane` @ `0x001a5660`).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;
use std::collections::HashMap;

pub use super::drop_plane::{
    evaluate_drop_shadow_distance_fade, evaluate_drop_shadow_env_alpha,
    evaluate_drop_shadow_plane_projection, flatten_kg1_drop_shadow,
    flatten_kg1_drop_shadow_with_bias, flatten_kg1_drop_shadow_with_height_alpha,
    flatten_kg1_drop_shadow_with_options, flatten_kg1_drop_shadow_with_plane,
    DROP_SHADOW_ALPHA_MAX_BYTE, DROP_SHADOW_FADE_FAR_MM, DROP_SHADOW_FADE_MIN,
    DROP_SHADOW_FADE_NEAR_MM, DROP_SHADOW_FLOOR_BIAS_MM, PC_DROP_SHADOW_FLOOR_BIAS_MM,
    PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR,
};

use super::bg_extrude::{
    part_passes_bg_spot_cull, strip_passes_bg_spot_cull, BG_SPOT_CULL_PULLBACK_MM,
    SHADOW_ENV_FLAG_FORCE_DRAW, SHADOW_ENV_FLAG_SUPPRESS,
};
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
/// (`SLUS_202.28` `0x0018dc50`) + `FUN_004445c0` (`0x004445c0`) for floor drop shadows.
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

/// Spotlight frustum/hemisphere culling context for character `.kg1` stencil extrusion,
/// matching `sh2pc.exe` `FUN_00444960` (`0x00444960`, `sh2pc_00440000.c:2008-2146`) (`SH2-445`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChrSpotCullContext {
    /// Active spotlight forward direction (normalized).
    pub light_dir: Vec3,
    /// Spotlight outer cone cosine (`spot_uniforms.color_outer[3]`, clamped to `[0.05, 0.999]`).
    pub spot_outer_cos: f32,
    /// Active `ShadowEnvEntry.flag` (`0`, `666`, or `999` from `FUN_005aaf60`).
    pub env_flag: i16,
    /// When `true` (`NativeEnhanced` only; strictly `false` in `Ps2Authentic`/`EnhancedEdition`),
    /// still rejects bounding spheres/triangles strictly behind the spotlight plane
    /// (`delta.dot(light_dir) + radius < 0.0`) even when `env_flag == 999` (e.g. `ps97` `0xb:0x61`,
    /// where Abstract Daddy sits behind James while he faces away; `SH2-445`).
    pub cull_behind_hemisphere_when_forced: bool,
}

/// Maximum simultaneous character `.kg1` shadow casters per frame (`sh2pc.exe` `0x5aad70`).
/// [`extrude_kg2_stencil_volume_into`], avoiding per-part `HashMap` allocations (`SH2-182`).
/// Reusable CPU scratch storage for [`extrude_kg1_stencil_volume_filtered_into`] and
/// [`extrude_kg2_stencil_volume_into`], avoiding per-part `HashMap` allocations (`SH2-182`).
#[derive(Default)]
pub struct ShadowVolumeScratch {
    edge_counts: HashMap<(QuantizedPos, QuantizedPos), (Vec3, Vec3, i32)>,
}

/// Extrudes a closed Z-fail stencil shadow volume from a character `.kg1` shadow model
/// (`sh2pc.exe` `0x444b20` / `0x4449f0`) away from `light_pos` (PS2 world mm).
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
    extrude_kg1_stencil_volume_with_spot_cull_into(
        kg,
        bone_matrices,
        light_pos,
        extrude_dist_mm,
        excluded_parts,
        None,
        scratch,
        out,
    );
}

/// Spotlight-culled variant of [`extrude_kg1_stencil_volume_filtered_into`] implementing
/// `sh2pc.exe` `FUN_00444960` (`0x00444960`, `sh2pc_00440000.c:2008-2146`) per-part (2D XZ
/// range `5000 + R` + expanded cone) and per-strip (front hemisphere `proj >= 0`, 3D range
/// `5000 + R`, expanded cone) culling for `.kg1` characters in spotlight mode (`type == 0`).
///
/// When `env_flag == 999` (`SHADOW_ENV_FLAG_FORCE_DRAW`), strict retail `FUN_00444960:2109`
/// bypasses culling; only when `cull_behind_hemisphere_when_forced` is `true` (`NativeEnhanced`
/// only) are parts/strips strictly behind the spotlight plane (`proj < -radius`) rejected (`SH2-445`).
#[allow(clippy::too_many_arguments)]
pub fn extrude_kg1_stencil_volume_with_spot_cull_into(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    light_pos: Vec3,
    extrude_dist_mm: f32,
    excluded_parts: &[u16],
    spot_cull: Option<ChrSpotCullContext>,
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    if !extrude_dist_mm.is_finite() || extrude_dist_mm <= 0.0 {
        return;
    }
    let dist = extrude_dist_mm;
    let cull_setup = spot_cull.and_then(|ctx| {
        if ctx.env_flag == SHADOW_ENV_FLAG_SUPPRESS {
            return None;
        }
        let light_dir = ctx.light_dir.normalize_or(Vec3::Z);
        let pullback_xz = Vec3::new(light_dir.x, 0.0, light_dir.z).normalize_or_zero();
        let cull_light_pos = light_pos - pullback_xz * BG_SPOT_CULL_PULLBACK_MM;
        let cos_outer = ctx.spot_outer_cos.clamp(0.05, 0.999);
        let sin_outer = (1.0 - cos_outer * cos_outer).max(1e-4).sqrt();
        Some((ctx, light_dir, cull_light_pos, cos_outer, sin_outer))
    });
    if spot_cull.is_some_and(|c| c.env_flag == SHADOW_ENV_FLAG_SUPPRESS) {
        return;
    }

    for part in &kg.parts {
        if excluded_parts.contains(&part.bone_or_object_id) {
            continue;
        }
        let bone_idx = part.bone_or_object_id as usize;
        let mat = bone_matrices
            .get(bone_idx)
            .map(Mat4::from_cols_array_2d)
            .unwrap_or(Mat4::IDENTITY);
        if let Some((ctx, light_dir, cull_light_pos, cos_outer, sin_outer)) = cull_setup {
            let force_draw = ctx.env_flag == SHADOW_ENV_FLAG_FORCE_DRAW;
            if !force_draw {
                if !part_passes_bg_spot_cull(
                    part.bounding_sphere,
                    mat,
                    cull_light_pos,
                    light_dir,
                    cos_outer,
                    sin_outer,
                ) {
                    continue;
                }
            } else if ctx.cull_behind_hemisphere_when_forced && part.bounding_sphere.radius > 0 {
                let c = mat.transform_point3(Vec3::new(
                    part.bounding_sphere.cx as f32,
                    part.bounding_sphere.cy as f32,
                    part.bounding_sphere.cz as f32,
                ));
                if (c - cull_light_pos).dot(light_dir) < -(part.bounding_sphere.radius as f32) {
                    continue;
                }
            }
        }
        extrude_part_triangles(
            part,
            mat,
            light_pos,
            dist,
            |strip| {
                let Some((ctx, light_dir, cull_light_pos, cos_outer, sin_outer)) = cull_setup
                else {
                    return true;
                };
                if ctx.env_flag == SHADOW_ENV_FLAG_FORCE_DRAW {
                    if ctx.cull_behind_hemisphere_when_forced && strip.bounding_sphere.radius > 0 {
                        let c = mat.transform_point3(Vec3::new(
                            strip.bounding_sphere.cx as f32,
                            strip.bounding_sphere.cy as f32,
                            strip.bounding_sphere.cz as f32,
                        ));
                        return (c - cull_light_pos).dot(light_dir)
                            >= -(strip.bounding_sphere.radius as f32);
                    }
                    return true;
                }
                strip_passes_bg_spot_cull(
                    strip.bounding_sphere,
                    mat,
                    cull_light_pos,
                    light_dir,
                    cos_outer,
                    sin_outer,
                )
            },
            scratch,
            out,
        );
    }
}

/// Extrudes a closed Z-fail stencil shadow volume for James's self-parallel shadow modes
/// (`effective_type in 1..=3`) using exact `SLUS_202.28` `sh2shd_renew_shadow_man`
/// (`0x001a3020:804-847`) / `sh2pc.exe` `FUN_005a69f0` (`0x005a69f0:1966-2002`) planar projection
/// onto the horizontal plane `y = ground_y_mm + 100.0` (100 mm below the floor in PS2 Y-down space)
/// along parallel light direction `light_offset` (`sh2shd_calc_light_position_for_self`, with
/// `light_offset.y <= 0.0` enforced as in `0x001a3020:825`).
#[allow(clippy::too_many_arguments)]
pub fn extrude_kg1_self_parallel_planar_volume_into(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    light_offset: Vec3,
    plane_y_mm: f32,
    excluded_parts: &[u16],
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    // `sh2shd_renew_shadow_man` (`0x001a3020:824-826`): if `light_offset.y > 0.0`, negate Y so the
    // light sits above the character (`y < 0` in PS2 Y-down) and travel dir points downward (`y > 0`).
    let mut l_vec = light_offset;
    if l_vec.y > 0.0 {
        l_vec.y = -l_vec.y;
    }
    let travel_dir = (-l_vec).normalize_or(Vec3::Y);
    if travel_dir.y.abs() <= 1e-6 {
        return;
    }
    let to_light = -travel_dir;
    let project_to_plane = |p: Vec3| -> Vec3 {
        let t = ((plane_y_mm - p.y) / travel_dir.y).max(FRONT_CAP_RAY_BIAS_MM);
        p + travel_dir * t
    };
    let bias_front = |p: Vec3| -> Vec3 { p + travel_dir * FRONT_CAP_RAY_BIAS_MM };

    for part in &kg.parts {
        if excluded_parts.contains(&part.bone_or_object_id) {
            continue;
        }
        let bone_idx = part.bone_or_object_id as usize;
        let mat = bone_matrices
            .get(bone_idx)
            .map(Mat4::from_cols_array_2d)
            .unwrap_or(Mat4::IDENTITY);

        let edge_counts = &mut scratch.edge_counts;
        edge_counts.clear();

        for strip in &part.strips {
            for tri in strip.to_triangles() {
                let v0 = mat.transform_point3(Vec3::from_array(tri.vertices[0]));
                let v1 = mat.transform_point3(Vec3::from_array(tri.vertices[1]));
                let v2 = mat.transform_point3(Vec3::from_array(tri.vertices[2]));

                let face_n = (v1 - v0).cross(v2 - v0);
                if face_n.dot(to_light) <= 0.0 {
                    continue;
                }

                let f0 = bias_front(v0);
                let f1 = bias_front(v1);
                let f2 = bias_front(v2);
                let e0 = project_to_plane(v0);
                let e1 = project_to_plane(v1);
                let e2 = project_to_plane(v2);

                push_tri(out, f0, f1, f2);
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

        for &(a, b, count) in edge_counts.values() {
            if count == 0 {
                continue;
            }
            let (p0, p1) = if count > 0 { (a, b) } else { (b, a) };
            let f0 = bias_front(p0);
            let f1 = bias_front(p1);
            let e0 = project_to_plane(p0);
            let e1 = project_to_plane(p1);
            push_tri(out, f0, e0, f1);
            push_tri(out, f1, e0, e1);
        }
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

pub(super) fn extrude_part_triangles(
    part: &sh2_assets::formats::kg::KgPart,
    mat: Mat4,
    light_pos: Vec3,
    extrude_dist: f32,
    strip_filter: impl Fn(&sh2_assets::formats::kg::KgStrip) -> bool,
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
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

            if face_n.dot(to_light) <= 0.0 {
                continue;
            }

            let f0 = bias_front_cap_point(v0, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
            let f1 = bias_front_cap_point(v1, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
            let f2 = bias_front_cap_point(v2, light_pos, extrude_dist, FRONT_CAP_RAY_BIAS_MM);
            let e0 = extrude_point(v0, light_pos, extrude_dist);
            let e1 = extrude_point(v1, light_pos, extrude_dist);
            let e2 = extrude_point(v2, light_pos, extrude_dist);

            push_tri(out, f0, f1, f2);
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
