//! Pure CPU `.kg1` / `.kg2` shadow volume extrusion (`sh2shd_shadow_model.c`, `sh2pc.exe`
//! `0x444b20` / `0x4449f0`, up to 4 casters @ `0x5aad70`) and lit-room drop shadow floor
//! flattening (`sh2pc.exe` `0x5a7c90`, `SLUS_202.28` `sh2shd_make_drop_shadow_plane` @ `0x001a5660`).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;
use std::collections::HashMap;

/// Maximum simultaneous character `.kg1` shadow casters per frame (`sh2pc.exe` `0x5aad70`).
pub const MAX_KG1_SHADOW_CASTERS: usize = 4;

/// Default spotlight shadow volume extrusion distance in PS2 world mm (`12.0 m`).
pub const DEFAULT_SHADOW_EXTRUDE_DIST_MM: f32 = 12_000.0;

/// Small Y-upward offset (in PS2 Y-down space: `-2.0` mm) to prevent drop-shadow Z-fighting on floors.
pub const DROP_SHADOW_FLOOR_BIAS_MM: f32 = 2.0;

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
    let dist = extrude_dist_mm.max(500.0);

    for part in &kg.parts {
        if excluded_parts.contains(&part.bone_or_object_id) {
            continue;
        }
        let bone_idx = part.bone_or_object_id as usize;
        let mat = bone_matrices
            .get(bone_idx)
            .map(Mat4::from_cols_array_2d)
            .unwrap_or(Mat4::IDENTITY);
        extrude_part_triangles(part, mat, light_pos, dist, &mut scratch.edge_counts, out);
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
    let dist = extrude_dist_mm.max(500.0);

    for part in &kg.parts {
        if excluded_objects.contains(&part.bone_or_object_id) {
            continue;
        }
        let mat = if part.has_embedded_matrix() {
            Mat4::from_cols_array_2d(&part.world_matrix)
        } else {
            Mat4::IDENTITY
        };
        extrude_part_triangles(part, mat, light_pos, dist, &mut scratch.edge_counts, out);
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
/// `0x0018da80`) and optional part suppression (`sh2shd_off_char_obj` `0x001a5bc0`, `SH2-268`).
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
    let mut out = Vec::new();
    let dir = light_dir.normalize_or(Vec3::Y);
    // Avoid grazing-angle infinity by clamping vertical slope
    let dy = if dir.y.abs() < 0.25 {
        0.25f32.copysign(if dir.y == 0.0 { 1.0 } else { dir.y })
    } else {
        dir.y
    };
    let target_y = floor_y - DROP_SHADOW_FLOOR_BIAS_MM;
    let height_range = chara_id.and_then(|id| {
        super::draw_order::compute_drop_shadow_height_range(id, bone_matrices, drama_demo_number)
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
                    let alpha = height_range.map_or(1.0, |(high_y, low_y)| {
                        super::draw_order::evaluate_drop_shadow_height_alpha(wp.y, high_y, low_y)
                    });
                    // Project along light_dir onto y = target_y
                    let t = ((floor_y - wp.y) / dy).clamp(-1500.0, 2500.0);
                    let px = wp.x + dir.x * t;
                    let pz = wp.z + dir.z * t;
                    out.push(ShadowVolumeVertex {
                        position: [px, target_y, pz],
                        alpha,
                    });
                }
            }
        }
    }

    out
}

fn extrude_part_triangles(
    part: &sh2_assets::formats::kg::KgPart,
    mat: Mat4,
    light_pos: Vec3,
    extrude_dist: f32,
    edge_counts: &mut HashMap<(QuantizedPos, QuantizedPos), (Vec3, Vec3, i32)>,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    // Collect light-facing triangles and count directed silhouette edges.
    // An edge (a -> b) cancelled by a neighbor's (b -> a) is interior; uncancelled edges form the silhouette!
    edge_counts.clear();

    for strip in &part.strips {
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

            // Front cap (original triangle, slightly pushed away from light to avoid self-shadowing)
            let e0 = extrude_point(v0, light_pos, extrude_dist);
            let e1 = extrude_point(v1, light_pos, extrude_dist);
            let e2 = extrude_point(v2, light_pos, extrude_dist);

            push_tri(out, v0, v1, v2);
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

    // Extrude every remaining silhouette edge into a quad (2 triangles)
    for &(a, b, count) in edge_counts.values() {
        if count == 0 {
            continue;
        }
        let (p0, p1) = if count > 0 { (a, b) } else { (b, a) };
        let e0 = extrude_point(p0, light_pos, extrude_dist);
        let e1 = extrude_point(p1, light_pos, extrude_dist);
        push_tri(out, p0, e0, p1);
        push_tri(out, p1, e0, e1);
    }
}

#[inline]
fn extrude_point(p: Vec3, light_pos: Vec3, dist: f32) -> Vec3 {
    let dir = (p - light_pos).normalize_or(Vec3::Y);
    p + dir * dist
}

#[inline]
fn push_tri(out: &mut Vec<ShadowVolumeVertex>, a: Vec3, b: Vec3, c: Vec3) {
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
mod tests {
    use super::*;
    use sh2_assets::formats::kg::{KgBoundingSphere, KgPart, KgStrip, KgStripGeometry};

    fn single_quad_kg() -> KgFile {
        KgFile {
            header_flags: 0,
            header_type: 0,
            parts: vec![KgPart {
                bone_or_object_id: 0,
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
                strips: vec![KgStrip {
                    vertex_count: 4,
                    strip_type: 4,
                    bounding_sphere: KgBoundingSphere::default(),
                    geometry: KgStripGeometry::PlanarPolygon {
                        normal: [0.0, 0.0, 1.0],
                        vertices: vec![
                            [-100, -100, 0],
                            [100, -100, 0],
                            [100, 100, 0],
                            [-100, 100, 0],
                        ],
                    },
                }],
            }],
        }
    }

    #[test]
    fn extrude_kg1_produces_closed_volume_with_caps_and_sides() {
        let kg = single_quad_kg();
        let mats = [Mat4::IDENTITY.to_cols_array_2d()];
        let verts = extrude_kg1_stencil_volume(&kg, &mats, Vec3::new(0.0, 0.0, 1000.0), 5000.0);
        // 2 front-cap tris + 2 back-cap tris + 4 silhouette edges * 2 tris = 12 tris = 36 verts
        assert_eq!(verts.len(), 36);
        assert!(verts.iter().all(|v| v.position[2] <= 1.0));
    }

    #[test]
    fn flatten_kg1_drop_shadow_projects_onto_floor_plane() {
        let kg = single_quad_kg();
        let mats = [Mat4::IDENTITY.to_cols_array_2d()];
        let verts = flatten_kg1_drop_shadow(&kg, &mats, 500.0, Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(verts.len(), 6);
        for v in &verts {
            assert!((v.position[1] - (500.0 - DROP_SHADOW_FLOOR_BIAS_MM)).abs() < 1e-3);
        }
    }
}
