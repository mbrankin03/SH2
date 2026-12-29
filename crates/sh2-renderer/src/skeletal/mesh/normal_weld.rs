//! Pure opaque co-located strip- & UV-seam normal welder for skeletal character meshes (`SH2-415`, `SH2-445`).
//!
//! Team Silent's triangle-strip exporter splits opaque character surfaces (for example
//! `hhh_jms.mdl` `prim#8` along the back centerline of James's hair, and `hll_jms.mdl` across
//! the 27 cross-primitive `prim[2]` head / `prim[27]` neck UV-seam pairs plus 126 intra-`prim[2]`
//! UV-seam pairs) into duplicate co-located vertices sharing position and primary bone while
//! keeping slightly quantized/divergent `i16` compressed normals. Averaging those matching opaque
//! smooth seam normals across UV seams removes visible lighting/TBN discontinuities across both
//! Vanilla and Enhanced render modes while preserving:
//! - Hard architectural/armor creases (`>= 45°`, e.g. Pyramid Head `red.mdl` helmet `>= 49.8°`),
//! - Hair part creases, shoes, and flashlight brackets,
//! - All transparent `tprim` hair/eyelash cards (`pr.is_transparent == true`).
//!
//! Lives in `sh2-renderer` so `sh2-assets` remains a strictly pure binary format parser.

use std::collections::HashMap;

use sh2_assets::formats::mdls::ModelFile;

/// Maximum squared Euclidean distance (`(0.1 mm)^2`) between co-located opaque seam vertices
/// (`math-derived` / `native-upgrade` strip-seam weld tolerance; no PS2/PC binary counterpart).
pub const SEAM_WELD_MAX_POS_DIST_SQ_MM2: f32 = 0.01;

/// Maximum squared UV distance (`(0.001)^2`) between co-located opaque seam vertices
/// (`math-derived` / `native-upgrade` strip-seam weld tolerance; no PS2/PC binary counterpart).
pub const SEAM_WELD_MAX_UV_DIST_SQ: f32 = 1e-6;

/// Minimum cosine between unit normals to weld (`cos(45°) = 1 / sqrt(2)`, `math-derived` /
/// `native-upgrade` strip-seam weld threshold; no PS2/PC binary counterpart).
/// Welds smooth strip-restart seams while preserving hard creases (`>= 49.8°` PH helmet edges).
pub const SEAM_WELD_MIN_NORMAL_DOT: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Spatial hash cell size in PS2 mm (`>= sqrt(SEAM_WELD_MAX_POS_DIST_SQ_MM2)` so 3x3x3 neighbor
/// queries find every vertex pair within the distance threshold).
const GRID_CELL_MM: f32 = 0.25;

#[inline]
fn normalize_or_zero(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1e-12 && len_sq.is_finite() {
        let inv = 1.0 / len_sq.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 0.0, 0.0]
    }
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn dist_sq3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

#[inline]
fn cell_key(pos: [f32; 3]) -> (i32, i32, i32) {
    (
        (pos[0] / GRID_CELL_MM).floor() as i32,
        (pos[1] / GRID_CELL_MM).floor() as i32,
        (pos[2] / GRID_CELL_MM).floor() as i32,
    )
}

/// Computes order-independent welded bind-space normals for opaque strip & UV seams in `model`.
///
/// Only vertices referenced by at least one non-degenerate triangle in an opaque primitive
/// (`!pr.is_transparent`) sharing primary bone (`bone_indices[0]`), co-located within
/// `sqrt(SEAM_WELD_MAX_POS_DIST_SQ_MM2)` (`0.1 mm`), and with normal dot product
/// `>= SEAM_WELD_MIN_NORMAL_DOT` (`cos(45°)`) are eligible for welding — allowing smooth
/// cross-primitive UV-seam normals (e.g. `hll_jms.mdl` `prim[2]` <-> `prim[27]` neck seam,
/// `SH2-445`) to weld while preserving hard creases (`>= 45°`) and all transparent `tprim` cards.
///
/// Units: positions in PS2 world mm (`hll_jms.mdl` / `hhh_jms.mdl` bind space), normals unit length.
#[must_use]
pub fn compute_welded_opaque_normals(model: &ModelFile) -> Vec<[f32; 3]> {
    let v_count = model.vertices.positions.len();
    let orig = &model.vertices.normals;
    let mut out = orig.clone();
    if v_count == 0
        || orig.len() != v_count
        || model.vertices.uvs.len() != v_count
        || model.vertices.bone_indices.len() != v_count
    {
        return out;
    }

    let mut is_opaque_vert = vec![false; v_count];
    for (prim_idx, pr) in model.primitives.iter().enumerate() {
        if pr.is_transparent {
            continue;
        }
        for tri in model.primitive_triangles(prim_idx) {
            for &vi in &tri {
                let idx = vi as usize;
                if idx < v_count {
                    is_opaque_vert[idx] = true;
                }
            }
        }
    }

    let mut unit_normals = Vec::with_capacity(v_count);
    for &n in orig {
        unit_normals.push(normalize_or_zero(n));
    }

    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    let mut opaque_indices = Vec::new();
    for (idx, &opaque) in is_opaque_vert.iter().enumerate() {
        if !opaque {
            continue;
        }
        let pos = model.vertices.positions[idx];
        if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
            continue;
        }
        opaque_indices.push(idx);
        grid.entry(cell_key(pos)).or_default().push(idx);
    }

    for &i in &opaque_indices {
        let ni = unit_normals[i];
        if ni == [0.0, 0.0, 0.0] {
            continue;
        }
        let pi = model.vertices.positions[i];
        let bi = model.vertices.bone_indices[i][0];
        let (cx, cy, cz) = cell_key(pi);

        let mut acc = ni;
        let mut merged_any = false;

        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) else {
                        continue;
                    };
                    for &j in bucket {
                        if j == i {
                            continue;
                        }
                        if model.vertices.bone_indices[j][0] != bi {
                            continue;
                        }
                        if dist_sq3(pi, model.vertices.positions[j]) > SEAM_WELD_MAX_POS_DIST_SQ_MM2
                        {
                            continue;
                        }
                        let nj = unit_normals[j];
                        if nj == [0.0, 0.0, 0.0] || dot3(ni, nj) < SEAM_WELD_MIN_NORMAL_DOT {
                            continue;
                        }
                        acc[0] += nj[0];
                        acc[1] += nj[1];
                        acc[2] += nj[2];
                        merged_any = true;
                    }
                }
            }
        }

        if merged_any {
            let welded = normalize_or_zero(acc);
            if welded != [0.0, 0.0, 0.0] {
                out[i] = welded;
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::mdls::{ModelPrimitive, ModelVertices};

    fn make_single_prim_model(
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        uvs: Vec<[f32; 2]>,
        bones: Vec<[u16; 4]>,
        is_transparent: bool,
    ) -> ModelFile {
        let mut strip_indices = Vec::new();
        for i in 0..(positions.len() as u16) {
            strip_indices.push(i);
        }
        ModelFile {
            chara_id: 0,
            bone_count: 1,
            parents: vec![255],
            initial_matrices: vec![[
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]],
            inv_initial_matrices: vec![[
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]],
            pairs: Vec::new(),
            pair_matrices: Vec::new(),
            primitives: vec![ModelPrimitive {
                bone_indices: vec![0],
                pair_indices: Vec::new(),
                texture_index: 0,
                start: 0,
                length: strip_indices.len(),
                pose_index: 0,
                material_type: 2,
                backface_culling: 1,
                diffuse: [1.0; 3],
                ambient: [1.0; 3],
                specular: [0.0; 3],
                specular_scale: 0.0,
                envmap_coeff: 0,
                is_transparent,
            }],
            strip_indices,
            vertices: ModelVertices {
                positions,
                uvs,
                normals,
                bone_indices: bones,
                weights: vec![[1.0, 0.0, 0.0, 0.0]; 6],
            },
            clusters: Vec::new(),
            textures: HashMap::new(),
            dxt4_texture_ids: Default::default(),
        }
    }

    #[test]
    fn welds_co_located_opaque_seam_under_45_deg_and_preserves_sharp_creases() {
        let angle_30 = 30.0_f32.to_radians();
        let n_a = [0.0, 0.0, 1.0];
        let n_b = [angle_30.sin(), 0.0, angle_30.cos()];
        let model = make_single_prim_model(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.05, 0.0, 0.0], // 0.05 mm away -> dist_sq = 0.0025 <= 0.01
                [1.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
            ],
            vec![n_a, n_a, n_a, n_b, n_b, n_b],
            vec![[0.5, 0.5]; 6],
            vec![[0, 0, 0, 0]; 6],
            false,
        );
        let welded = compute_welded_opaque_normals(&model);
        let expected = normalize_or_zero([n_a[0] + n_b[0], n_a[1] + n_b[1], n_a[2] + n_b[2]]);
        assert!(dist_sq3(welded[0], expected) < 1e-10);
        assert!(dist_sq3(welded[3], expected) < 1e-10);

        // Crease >= 49.8 deg (e.g. PH helmet) must stay sharp and unwelded
        let angle_50 = 50.0_f32.to_radians();
        let n_sharp = [angle_50.sin(), 0.0, angle_50.cos()];
        let sharp_model = make_single_prim_model(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
            ],
            vec![n_a, n_a, n_a, n_sharp, n_sharp, n_sharp],
            vec![[0.5, 0.5]; 6],
            vec![[0, 0, 0, 0]; 6],
            false,
        );
        let sharp_welded = compute_welded_opaque_normals(&sharp_model);
        assert_eq!(sharp_welded[0], n_a);
        assert_eq!(sharp_welded[3], n_sharp);
    }

    #[test]
    fn welds_across_uv_seam_while_preserving_tprim_and_mismatched_bone() {
        let angle_20 = 20.0_f32.to_radians();
        let n_a = [0.0, 0.0, 1.0];
        let n_b = [angle_20.sin(), 0.0, angle_20.cos()];
        let expected = normalize_or_zero([n_a[0] + n_b[0], n_a[1] + n_b[1], n_a[2] + n_b[2]]);

        // Cross-UV-seam opaque vertices sharing position & bone must weld (`SH2-445`).
        let uv_seam = make_single_prim_model(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
            ],
            vec![n_a, n_a, n_a, n_b, n_b, n_b],
            vec![
                [0.1, 0.1],
                [0.2, 0.1],
                [0.1, 0.2],
                [0.85, 0.75],
                [0.95, 0.75],
                [0.85, 0.85],
            ],
            vec![[0, 0, 0, 0]; 6],
            false,
        );
        let welded_uv = compute_welded_opaque_normals(&uv_seam);
        assert!(dist_sq3(welded_uv[0], expected) < 1e-10);
        assert!(dist_sq3(welded_uv[3], expected) < 1e-10);

        let tprim_model = make_single_prim_model(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
            ],
            vec![n_a, n_a, n_a, n_b, n_b, n_b],
            vec![[0.5, 0.5]; 6],
            vec![[0, 0, 0, 0]; 6],
            true,
        );
        let welded_tp = compute_welded_opaque_normals(&tprim_model);
        assert_eq!(welded_tp[0], n_a);
        assert_eq!(welded_tp[3], n_b);

        let diff_bone = make_single_prim_model(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
            ],
            vec![n_a, n_a, n_a, n_b, n_b, n_b],
            vec![[0.5, 0.5]; 6],
            vec![
                [0, 0, 0, 0],
                [0, 0, 0, 0],
                [0, 0, 0, 0],
                [1, 0, 0, 0],
                [1, 0, 0, 0],
                [1, 0, 0, 0],
            ],
            false,
        );
        let welded_bone = compute_welded_opaque_normals(&diff_bone);
        assert_eq!(welded_bone[0], n_a);
        assert_eq!(welded_bone[3], n_b);
    }
}
