//! Per-triangle 4096-bucket back-to-front Ordering Table (OT) sorter for transparent skeletal
//! character primitives (`tprim` hair, eyelashes, and promoted low-LOD cutout hair cards)
//! (`SH2-206`).
//!
//! # Ground-Truth 1:1 Parity Citations
//! - `SLUS_202.28` `Model3DrawVu0Parts` (`0x0012bd50`), `SortTriangleNormal` (`0x0012a790`),
//!   `SortEnvPrim` (`0x00128550` / `envpacketdata$970` `0x002a9580`), `sh2gfw_AllInit_CharacterOT`
//!   (`0x0012de80`), `CharacterOt_ExecPre` (`0x0012e170`): every transparent `tprim` triangle is
//!   bucketed into a 4096-entry (`0..=0xfff`) Ordering Table keyed by its farthest vertex depth
//!   (`pminw(z0, z1, z2) >> 8` in PS2 reverse-Z) and drawn strictly back-to-front (`0 -> 0xfff`)
//!   with hardware Z-write enabled (`ZBUF_1.ZMSK = 0`) and `ALPHA_1 = 0x44`.
//! - `sh2pc.exe` `FUN_00504e00` (`0x00504e00`, `sh2pc_00500000.c:3099-3120`), `FUN_00504630`
//!   (`0x00504630`, per-vertex `DAT_00a541ec`), `FUN_005041c0` (`0x005041c0`,
//!   `sh2pc_00500000.c:2624-2694`), and `FUN_00504310` (`0x00504310`,
//!   `sh2pc_00500000.c:2699-2828`): multiplies clip Z by `4096.0` (`0x1000`) to quantize each
//!   vertex's `ndc_z = clip.z / clip.w` into `0..=0xfff`, keys each triangle by `max(z0, z1, z2)`
//!   (farthest vertex in forward-Z `[0, 1]`), walks `max_bucket` down to `min_bucket`
//!   (far-to-near), and coalesces contiguous triangles of identical `prim_idx` into draw calls
//!   with `D3DRS_ZWRITEENABLE = 1` (`FUN_00503800` `0x00503800`).

use std::collections::HashMap;

use sh2_core::PlayerMeshVisibility;

/// Exact PS2/PC transparent character Ordering Table bucket count (`0x1000` = 4096).
///
/// Matches `SLUS_202.28` `SortTriangleNormal` (`0x0012a790`, `0..=0xfff`) and `sh2pc.exe`
/// `FUN_00504e00` (`0x00504e00:3099-3111`, `* 4096.0`, `0x1000` buckets) / `FUN_005041c0`
/// (`0x005041c0:2667`, `iVar3 < 0x1000`).
pub const TRANSPARENT_OT_BUCKETS: usize = 0x1000;

/// Maximum valid Ordering Table bucket index (`0xfff` = 4095).
///
/// Matches `SLUS_202.28` `SortEnvPrim` (`0x00128550` bucket `0xfff`) and `sh2pc.exe`
/// `FUN_00504e00` (`0x00504e00:3119`, `DAT_00a541d8 = 0xfff`).
pub const TRANSPARENT_OT_MAX_BUCKET: usize = TRANSPARENT_OT_BUCKETS - 1;

/// Sentinel value marking the end of a per-bucket intrusive singly-linked triangle list.
const OT_LIST_EMPTY: u32 = u32::MAX;

/// Compact vertex record used by the CPU Ordering Table depth sorter (matching `sh2pc.exe`
/// `FUN_00504630` `0x00504630` -> `DAT_00a541ec` per-vertex depth quantization).
#[derive(Debug, Clone, Copy)]
pub struct TransparentSortVertex {
    /// Original vertex index in [`super::GpuSkeletalMesh::vertex_buffer`] (for `.cls` morph sync).
    pub gpu_vertex_index: u32,
    /// Model bind-space position `(x, y, z)` in PS2 world millimeters.
    pub position: [f32; 3],
    /// Up to 4 skeleton bone indices influencing this vertex.
    pub bone_indices: [u16; 4],
    /// Normalized 4-bone LBS weights summing to `1.0`.
    pub weights: [f32; 4],
}

/// Compact triangle record for per-frame 4096-bucket OT sorting (matching `sh2pc.exe`
/// `FUN_005041c0` `0x005041c0` OT node `[next, prim_idx, tri_indices]`).
#[derive(Debug, Clone, Copy)]
pub struct TransparentSortTriangle {
    /// Vertex indices in [`super::GpuSkeletalMesh::vertex_buffer`] with preserved winding parity.
    pub gpu_indices: [u32; 3],
    /// Dense indices into [`TransparentSortData::vertices`] for O(1) vertex depth lookup.
    pub sort_vertices: [u16; 3],
    /// Index into [`super::GpuSkeletalMesh::primitives`].
    pub prim_idx: u16,
    /// `true` when this triangle belongs to the cranial region skipped under
    /// [`PlayerMeshVisibility::HideHeadOnly`] (`SH2-93`).
    pub is_cranial: bool,
}

/// Contiguous run of sorted triangles sharing a single primitive (`prim_idx`), matching the
/// draw-batch coalescing loop in `sh2pc.exe` `FUN_00504310` (`0x00504310:2742`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortedTransparentRun {
    /// Index into [`super::GpuSkeletalMesh::primitives`].
    pub prim_idx: u16,
    /// Starting index in the sorted transparent GPU index buffer.
    pub first_index: u32,
    /// Number of indices (`3 * triangle_count`) in this run.
    pub index_count: u32,
}

/// Immutable (except for optional `.cls` morph position updates) transparent triangle geometry
/// extracted once at [`super::GpuSkeletalMesh::from_model`] compilation time.
#[derive(Debug, Clone, Default)]
pub struct TransparentSortData {
    /// Deduplicated vertices referenced by transparent skeletal triangles.
    pub vertices: Vec<TransparentSortVertex>,
    /// All transparent skeletal triangles across every `is_transparent` primitive.
    pub triangles: Vec<TransparentSortTriangle>,
}

impl TransparentSortData {
    /// Returns `true` when the mesh contains no transparent triangles to sort.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Returns the total index count (`3 * triangles.len()`) required for the dynamic sorted GPU
    /// index buffer.
    #[inline]
    pub fn max_index_count(&self) -> usize {
        self.triangles.len() * 3
    }

    /// Appends triangles belonging to primitive `prim_idx`, deduplicating vertices into
    /// `self.vertices` via `gpu_to_sort_map`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_primitive_triangles(
        &mut self,
        prim_idx: u16,
        tris: &[[u16; 3]],
        is_cranial: bool,
        positions: &[[f32; 3]],
        bone_indices: &[[u16; 4]],
        weights: &[[f32; 4]],
        gpu_to_sort_map: &mut HashMap<u32, u16>,
    ) {
        for &[i0, i1, i2] in tris {
            if i0 == i1 || i1 == i2 || i0 == i2 {
                continue;
            }
            let gpu = [u32::from(i0), u32::from(i1), u32::from(i2)];
            let mut sv = [0u16; 3];
            for (slot, &vi) in gpu.iter().enumerate() {
                let sort_idx = if let Some(&existing) = gpu_to_sort_map.get(&vi) {
                    existing
                } else {
                    let idx = self.vertices.len();
                    let Ok(idx_u16) = u16::try_from(idx) else {
                        return;
                    };
                    let v_usize = vi as usize;
                    let pos = positions.get(v_usize).copied().unwrap_or([0.0; 3]);
                    let bones = bone_indices.get(v_usize).copied().unwrap_or([0; 4]);
                    let w = weights
                        .get(v_usize)
                        .copied()
                        .unwrap_or([1.0, 0.0, 0.0, 0.0]);
                    self.vertices.push(TransparentSortVertex {
                        gpu_vertex_index: vi,
                        position: pos,
                        bone_indices: bones,
                        weights: w,
                    });
                    gpu_to_sort_map.insert(vi, idx_u16);
                    idx_u16
                };
                sv[slot] = sort_idx;
            }
            self.triangles.push(TransparentSortTriangle {
                gpu_indices: gpu,
                sort_vertices: sv,
                prim_idx,
                is_cranial,
            });
        }
    }

    /// Synchronizes CPU sort-vertex positions after `.cls` facial morph cluster evaluation.
    pub fn update_morphed_positions(&mut self, morphed_positions: &[[f32; 3]]) {
        for v in &mut self.vertices {
            if let Some(&pos) = morphed_positions.get(v.gpu_vertex_index as usize) {
                v.position = pos;
            }
        }
    }
}

/// Reusable per-mesh scratch buffers and latest sorted output for zero-allocation per-frame OT
/// sorting.
#[derive(Debug)]
pub struct TransparentSortScratch {
    /// Per-vertex linear view-space depth (`clip.w`) prior to per-mesh 4096-bucket normalization.
    vertex_depths: Vec<f32>,
    /// Per-vertex quantized depth buckets (`0..=0xfff`), matching `sh2pc.exe` `DAT_00a541ec`.
    vertex_buckets: Vec<u16>,
    /// Per-bucket singly-linked list head (`0..4096`), matching `sh2pc.exe` `DAT_00a3fdc0` (LIFO
    /// head-insertion per `FUN_005041c0` `0x005041c0:2672-2673`).
    bucket_heads: Box<[u32; TRANSPARENT_OT_BUCKETS]>,
    /// Next-triangle link per triangle index.
    tri_next: Vec<u32>,
    /// Latest back-to-front sorted GPU index stream uploaded to `transparent_index_buffer`.
    pub sorted_indices: Vec<u32>,
    /// Coalesced per-primitive draw runs matching `sorted_indices`.
    pub sorted_runs: Vec<SortedTransparentRun>,
}

impl Default for TransparentSortScratch {
    fn default() -> Self {
        Self {
            vertex_depths: Vec::new(),
            vertex_buckets: Vec::new(),
            bucket_heads: Box::new([OT_LIST_EMPTY; TRANSPARENT_OT_BUCKETS]),
            tri_next: Vec::new(),
            sorted_indices: Vec::new(),
            sorted_runs: Vec::new(),
        }
    }
}

/// Quantizes a clip-space `(z, w)` pair into a 4096-bucket Ordering Table key (`0..=0xfff`),
/// matching `sh2pc.exe` `FUN_00504e00` (`0x00504e00:3099-3106`, `clip_z * 4096.0 / clip_w`) and
/// `SLUS_202.28` `SortTriangleNormal` (`0x0012a790`, 4096 buckets).
///
/// Maps `[0.0, 1.0]` NDC depth to `[0, 4095]`. Under Reverse-Z (`near -> 1.0`, `far -> 0.0`),
/// [`quantize_reverse_z_to_far_ot_bucket`] inverts this key so higher indices stay farther.
#[inline]
pub fn quantize_ndc_z_to_ot_bucket(clip_z: f32, clip_w: f32) -> u16 {
    if clip_w <= 1e-6 {
        return 0;
    }
    let ndc_z = clip_z / clip_w;
    if !ndc_z.is_finite() || ndc_z <= 0.0 {
        return 0;
    }
    let scaled = (ndc_z * (TRANSPARENT_OT_BUCKETS as f32)).floor();
    if scaled >= (TRANSPARENT_OT_MAX_BUCKET as f32) {
        TRANSPARENT_OT_MAX_BUCKET as u16
    } else {
        scaled as u16
    }
}

/// Converts a Reverse-Z clip-space `(z, w)` pair (`near -> 1.0`, `far -> 0.0`) into a far-to-near
/// 4096-bucket OT key (`0` nearest .. `4095` farthest) for the coplanar `w_span <= 1e-4` fallback.
#[inline]
pub fn quantize_reverse_z_to_far_ot_bucket(clip_z: f32, clip_w: f32) -> u16 {
    (TRANSPARENT_OT_MAX_BUCKET as u16).saturating_sub(quantize_ndc_z_to_ot_bucket(clip_z, clip_w))
}

/// Evaluates 4-bone Linear Blend Skinning for a single bind-space vertex against row-major
/// `skin_matrices`, matching `vs_main` in `skeletal/shader.rs` and `sh2pc.exe` `FUN_00504630`.
#[inline]
fn skin_vertex_position(
    pos: [f32; 3],
    bone_indices: [u16; 4],
    weights: [f32; 4],
    skin_matrices: &[[[f32; 4]; 4]],
) -> [f32; 3] {
    if skin_matrices.is_empty() {
        return pos;
    }
    let last = skin_matrices.len() - 1;
    let mut out = [0.0f32; 3];
    for slot in 0..4 {
        let w = weights[slot];
        if w == 0.0 {
            continue;
        }
        let m = &skin_matrices[(bone_indices[slot] as usize).min(last)];
        out[0] += w * (m[0][0] * pos[0] + m[0][1] * pos[1] + m[0][2] * pos[2] + m[0][3]);
        out[1] += w * (m[1][0] * pos[0] + m[1][1] * pos[1] + m[1][2] * pos[2] + m[1][3]);
        out[2] += w * (m[2][0] * pos[0] + m[2][1] * pos[1] + m[2][2] * pos[2] + m[2][3]);
    }
    out
}

/// Sorts all active transparent skeletal triangles strictly back-to-front using the exact PS2/PC
/// 4096-bucket Ordering Table algorithm (`SLUS_202.28` `SortTriangleNormal` `0x0012a790`;
/// `sh2pc.exe` `FUN_005041c0` `0x005041c0` + `FUN_00504310` `0x00504310`).
///
/// - `active_prims[prim_idx]` indicates whether primitive `prim_idx` is currently active.
/// - `visibility` + `force_full_body` apply First-Person `HideHeadOnly` filtering (`SH2-93`) while
///   keeping mirror reflections full-body.
pub fn sort_transparent_triangles(
    data: &TransparentSortData,
    skin_matrices: &[[[f32; 4]; 4]],
    view_proj: &glam::Mat4,
    active_prims: &[bool],
    visibility: PlayerMeshVisibility,
    force_full_body: bool,
    scratch: &mut TransparentSortScratch,
) {
    scratch.sorted_indices.clear();
    scratch.sorted_runs.clear();
    if data.is_empty() {
        return;
    }

    // 1. Skin every unique transparent vertex once (`sh2pc.exe` `FUN_00504630` -> `DAT_00a541ec`)
    //    and quantize linear view-space depth (`clip_w`) across this mesh's `[min_w, max_w]` span
    //    onto all 4096 OT buckets (`0..=0xfff`). Linear per-mesh normalization preserves strict
    //    monotonicity with perspective `ndc_z` while preventing cutscene distances (`1500–2500 mm`)
    //    from crushing a character's ~200 mm head into ~6–8 buckets (`SH2-223`).
    scratch.vertex_depths.clear();
    scratch.vertex_depths.reserve(data.vertices.len());
    scratch.vertex_buckets.clear();
    scratch.vertex_buckets.reserve(data.vertices.len());
    let cols = view_proj.to_cols_array_2d();
    let mut min_w = f32::INFINITY;
    let mut max_w = f32::NEG_INFINITY;
    for v in &data.vertices {
        let wp = skin_vertex_position(v.position, v.bone_indices, v.weights, skin_matrices);
        let clip_w = cols[0][3] * wp[0] + cols[1][3] * wp[1] + cols[2][3] * wp[2] + cols[3][3];
        scratch.vertex_depths.push(clip_w);
        if clip_w.is_finite() && clip_w > 1e-6 {
            min_w = min_w.min(clip_w);
            max_w = max_w.max(clip_w);
        }
    }
    let w_span = max_w - min_w;
    if w_span.is_finite() && w_span > 1e-4 {
        let inv_span = (TRANSPARENT_OT_BUCKETS as f32) / w_span;
        for &clip_w in &scratch.vertex_depths {
            if !clip_w.is_finite() || clip_w <= 1e-6 {
                scratch.vertex_buckets.push(0);
            } else {
                let scaled = ((clip_w - min_w) * inv_span).floor();
                let b = if scaled <= 0.0 {
                    0
                } else if scaled >= (TRANSPARENT_OT_MAX_BUCKET as f32) {
                    TRANSPARENT_OT_MAX_BUCKET as u16
                } else {
                    scaled as u16
                };
                scratch.vertex_buckets.push(b);
            }
        }
    } else {
        for (vi, v) in data.vertices.iter().enumerate() {
            let wp = skin_vertex_position(v.position, v.bone_indices, v.weights, skin_matrices);
            let clip_z = cols[0][2] * wp[0] + cols[1][2] * wp[1] + cols[2][2] * wp[2] + cols[3][2];
            scratch
                .vertex_buckets
                .push(quantize_reverse_z_to_far_ot_bucket(
                    clip_z,
                    scratch.vertex_depths[vi],
                ));
        }
    }

    // 2. Bucket every active triangle by `max(b0, b1, b2)` (farthest vertex in forward-Z) using
    //    exact `sh2pc.exe` `FUN_005041c0` (`0x005041c0:2672-2673`) LIFO head-insertion (`SH2-223`).
    scratch.tri_next.clear();
    scratch.tri_next.resize(data.triangles.len(), OT_LIST_EMPTY);
    let hide_cranial = !force_full_body && visibility == PlayerMeshVisibility::HideHeadOnly;
    let mut min_bucket = TRANSPARENT_OT_MAX_BUCKET;
    let mut max_bucket = 0usize;
    let mut any_inserted = false;

    for (ti, tri) in data.triangles.iter().enumerate() {
        if !active_prims
            .get(tri.prim_idx as usize)
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        if hide_cranial && tri.is_cranial {
            continue;
        }
        let b0 = scratch.vertex_buckets[tri.sort_vertices[0] as usize];
        let b1 = scratch.vertex_buckets[tri.sort_vertices[1] as usize];
        let b2 = scratch.vertex_buckets[tri.sort_vertices[2] as usize];
        let bucket = b0.max(b1).max(b2) as usize;

        let ti_u32 = ti as u32;
        scratch.tri_next[ti] = scratch.bucket_heads[bucket];
        scratch.bucket_heads[bucket] = ti_u32;
        if bucket < min_bucket {
            min_bucket = bucket;
        }
        if bucket > max_bucket {
            max_bucket = bucket;
        }
        any_inserted = true;
    }

    if !any_inserted {
        return;
    }

    // 3. Walk `max_bucket` down to `min_bucket` (strict far-to-near painter's order, matching
    //    `sh2pc.exe` `FUN_00504310` `0x00504310:2735-2814` and `SLUS_202.28` `CharacterOt_ExecPre`),
    //    clearing each touched bucket head as we go and coalescing contiguous `prim_idx` runs.
    scratch.sorted_indices.reserve(data.triangles.len() * 3);
    for bucket in (min_bucket..=max_bucket).rev() {
        let mut cursor = scratch.bucket_heads[bucket];
        if cursor == OT_LIST_EMPTY {
            continue;
        }
        scratch.bucket_heads[bucket] = OT_LIST_EMPTY;

        while cursor != OT_LIST_EMPTY {
            let tri = &data.triangles[cursor as usize];
            let start_idx = scratch.sorted_indices.len() as u32;
            scratch.sorted_indices.extend_from_slice(&tri.gpu_indices);

            if let Some(last_run) = scratch.sorted_runs.last_mut() {
                if last_run.prim_idx == tri.prim_idx {
                    last_run.index_count += 3;
                } else {
                    scratch.sorted_runs.push(SortedTransparentRun {
                        prim_idx: tri.prim_idx,
                        first_index: start_idx,
                        index_count: 3,
                    });
                }
            } else {
                scratch.sorted_runs.push(SortedTransparentRun {
                    prim_idx: tri.prim_idx,
                    first_index: start_idx,
                    index_count: 3,
                });
            }

            cursor = scratch.tri_next[cursor as usize];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_skin() -> [[[f32; 4]; 4]; 1] {
        [[
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]]
    }

    #[test]
    fn quantize_ndc_z_matches_sh2pc_4096_buckets() {
        assert_eq!(quantize_ndc_z_to_ot_bucket(-0.1, 1.0), 0);
        assert_eq!(quantize_ndc_z_to_ot_bucket(0.0, 1.0), 0);
        assert_eq!(quantize_ndc_z_to_ot_bucket(0.5, 1.0), 2048);
        assert_eq!(quantize_ndc_z_to_ot_bucket(1.0, 1.0), 4095);
        assert_eq!(quantize_ndc_z_to_ot_bucket(1.5, 1.0), 4095);
        assert_eq!(quantize_ndc_z_to_ot_bucket(0.5, -1.0), 0);

        // Reverse-Z maps near (`ndc_z = 1.0`) -> bucket `0` and far (`ndc_z = 0.0`) -> bucket `4095`.
        assert_eq!(quantize_reverse_z_to_far_ot_bucket(1.0, 1.0), 0);
        assert_eq!(quantize_reverse_z_to_far_ot_bucket(0.0, 1.0), 4095);
        assert!(
            quantize_reverse_z_to_far_ot_bucket(0.2, 1.0)
                > quantize_reverse_z_to_far_ot_bucket(0.8, 1.0)
        );
    }

    #[test]
    fn sorts_triangles_strictly_far_to_near_by_farthest_vertex_and_coalesces_runs() {
        // Camera at origin looking down -Z (`proj * view` maps `-z` from 100..5000 mm to `[0, 1]`).
        let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
        let proj = glam::Mat4::perspective_rh(45.0f32.to_radians(), 1.0, 100.0, 5000.0);
        let vp = proj * view;

        // 3 triangles:
        // - tri 0 (prim 0, near): z = -300
        // - tri 1 (prim 1, far):  z = -2000 (one vertex at -2500 -> max depth wins)
        // - tri 2 (prim 1, mid):  z = -900
        let positions = [
            // tri 0 (indices 0,1,2)
            [-10.0, 0.0, -300.0],
            [10.0, 0.0, -300.0],
            [0.0, 10.0, -300.0],
            // tri 1 (indices 3,4,5)
            [-10.0, 0.0, -2000.0],
            [10.0, 0.0, -2000.0],
            [0.0, 10.0, -2500.0],
            // tri 2 (indices 6,7,8)
            [-10.0, 0.0, -900.0],
            [10.0, 0.0, -900.0],
            [0.0, 10.0, -900.0],
        ];
        let bones = [[0u16; 4]; 9];
        let weights = [[1.0, 0.0, 0.0, 0.0]; 9];

        let mut data = TransparentSortData::default();
        let mut map = HashMap::new();
        data.push_primitive_triangles(
            0,
            &[[0, 1, 2]],
            false,
            &positions,
            &bones,
            &weights,
            &mut map,
        );
        data.push_primitive_triangles(
            1,
            &[[3, 4, 5], [6, 7, 8]],
            false,
            &positions,
            &bones,
            &weights,
            &mut map,
        );

        let mut scratch = TransparentSortScratch::default();
        sort_transparent_triangles(
            &data,
            &identity_skin(),
            &vp,
            &[true, true],
            PlayerMeshVisibility::FullBody,
            false,
            &mut scratch,
        );

        // Far-to-near order: tri 1 (3,4,5) -> tri 2 (6,7,8) -> tri 0 (0,1,2)
        // Winding of every triangle is preserved verbatim.
        assert_eq!(scratch.sorted_indices, vec![3, 4, 5, 6, 7, 8, 0, 1, 2]);
        // Contiguous prim 1 triangles (tri 1 + tri 2) coalesce into a single 6-index run.
        assert_eq!(
            scratch.sorted_runs,
            vec![
                SortedTransparentRun {
                    prim_idx: 1,
                    first_index: 0,
                    index_count: 6,
                },
                SortedTransparentRun {
                    prim_idx: 0,
                    first_index: 6,
                    index_count: 3,
                },
            ]
        );
    }

    #[test]
    fn respects_hide_head_only_and_force_full_body_for_mirrors() {
        let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
        let proj = glam::Mat4::perspective_rh(45.0f32.to_radians(), 1.0, 100.0, 5000.0);
        let vp = proj * view;

        let positions = [
            [-10.0, 0.0, -500.0],
            [10.0, 0.0, -500.0],
            [0.0, 10.0, -500.0],
            [-10.0, 0.0, -800.0],
            [10.0, 0.0, -800.0],
            [0.0, 10.0, -800.0],
        ];
        let bones = [[0u16; 4]; 6];
        let weights = [[1.0, 0.0, 0.0, 0.0]; 6];

        let mut data = TransparentSortData::default();
        let mut map = HashMap::new();
        data.push_primitive_triangles(
            0,
            &[[0, 1, 2]],
            false,
            &positions,
            &bones,
            &weights,
            &mut map,
        );
        data.push_primitive_triangles(
            0,
            &[[3, 4, 5]],
            true,
            &positions,
            &bones,
            &weights,
            &mut map,
        );

        let mut scratch = TransparentSortScratch::default();
        sort_transparent_triangles(
            &data,
            &identity_skin(),
            &vp,
            &[true],
            PlayerMeshVisibility::HideHeadOnly,
            false,
            &mut scratch,
        );
        assert_eq!(scratch.sorted_indices, vec![0, 1, 2]);

        sort_transparent_triangles(
            &data,
            &identity_skin(),
            &vp,
            &[true],
            PlayerMeshVisibility::HideHeadOnly,
            true,
            &mut scratch,
        );
        assert_eq!(scratch.sorted_indices, vec![3, 4, 5, 0, 1, 2]);
    }

    #[test]
    fn sh2_223_sorts_lifo_in_colliding_bucket_and_resolves_cutscene_head_depth() {
        // Cutscene camera looking down -Z (`near = 25 mm`, `far = 45000 mm`) at a 200 mm head
        // around 2000 mm distance: perspective `ndc_z * 4096` would crush 1995 mm vs 2005 mm into
        // the SAME bucket, whereas per-mesh linear `clip_w` bucketing separates them cleanly.
        let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::NEG_Z, glam::Vec3::Y);
        let proj = glam::Mat4::perspective_rh(45.0f32.to_radians(), 1.0, 25.0, 45_000.0);
        let vp = proj * view;

        let positions = [
            // tri 0 (near, z = -1900)
            [-10.0, 0.0, -1900.0],
            [10.0, 0.0, -1900.0],
            [0.0, 10.0, -1900.0],
            // tri 1 (mid-near, z = -1995)
            [-10.0, 0.0, -1995.0],
            [10.0, 0.0, -1995.0],
            [0.0, 10.0, -1995.0],
            // tri 2 (mid-far, z = -2005)
            [-10.0, 0.0, -2005.0],
            [10.0, 0.0, -2005.0],
            [0.0, 10.0, -2005.0],
            // tri 3 (far A, z = -2100) and tri 4 (far B, exact same z = -2100 -> LIFO tie-break)
            [-10.0, 0.0, -2100.0],
            [10.0, 0.0, -2100.0],
            [0.0, 10.0, -2100.0],
            [-12.0, 0.0, -2100.0],
            [12.0, 0.0, -2100.0],
            [0.0, 12.0, -2100.0],
        ];
        let bones = [[0u16; 4]; 15];
        let weights = [[1.0, 0.0, 0.0, 0.0]; 15];

        let mut data = TransparentSortData::default();
        let mut map = HashMap::new();
        data.push_primitive_triangles(
            0,
            &[[0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [12, 13, 14]],
            false,
            &positions,
            &bones,
            &weights,
            &mut map,
        );

        let mut scratch = TransparentSortScratch::default();
        sort_transparent_triangles(
            &data,
            &identity_skin(),
            &vp,
            &[true],
            PlayerMeshVisibility::FullBody,
            false,
            &mut scratch,
        );

        // Exact expected order:
        // - Far bucket (-2100): LIFO head-insertion (`FUN_005041c0`) emits tri 4 [12,13,14] before tri 3 [9,10,11]
        // - Mid-far (-2005): tri 2 [6,7,8] strictly before mid-near (-1995) tri 1 [3,4,5]
        // - Near (-1900): tri 0 [0,1,2] last
        assert_eq!(
            scratch.sorted_indices,
            vec![12, 13, 14, 9, 10, 11, 6, 7, 8, 3, 4, 5, 0, 1, 2]
        );
    }
}
