//! Binned SAH builder and binary alpha-cutout filter for [`super::StaticMapContactBvh`] (`SH2-516`).
//!
//! # Ground Truth & Filtering Rules
//! - Includes strictly non-degenerate `BatchGroup::Opaque` triangles (matching `strip_to_list_into`).
//! - Excludes materials whose retail `.map` texture contains `alpha == 0` cutout texels
//!   (`sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0`: `D3DRS_ALPHATESTENABLE = 1`, `D3DCMP_GREATER`,
//!   `D3DRS_ALPHAREF = 0`; `crates/sh2-renderer/src/pipeline/msaa.rs:102`) so fallen limbs do not
//!   rest on invisible foliage/chain-link quad borders.
//! - Retains `part_group = geo_id >> 8` and `variant_index = geo_id & 0xff` in [`TriMeta`] so
//!   queries filter dynamically via `MapPartVisibilityFilter` (`sh2pc.exe` `SetDispOnOffMask`
//!   `0x005b4760`) without rebuilding the BVH when doors toggle.

use glam::Vec3;
use sh2_assets::formats::map::{BatchGroup, MapFile};

use super::cutout::classify_cutout_materials;
use super::types::{
    Aabb, BvhNode, BvhStats, ContactBvhConfig, TriMeta, SAH_INTERSECT_COST, SAH_TRAVERSAL_COST,
    TRI_AREA_SQ_EPSILON, TRI_FLAG_NONE,
};

/// Parses the base numeric room ID from a `.map` name or relative path (e.g. `"bg/hp/hp37.map"`
/// -> `37`, `"ps125"` -> `125`), matching `sh2pc.exe` `FUN_0047d120` (`0x0047d120`).
#[must_use]
pub fn parse_base_room_id_from_map_name(name: &str) -> u16 {
    let file_name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = file_name
        .strip_suffix(".map")
        .or_else(|| file_name.strip_suffix(".MAP"))
        .unwrap_or(file_name);
    let digits_start = stem
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |idx| idx + 1);
    stem[digits_start..].parse::<u16>().unwrap_or(0)
}

pub(super) struct BuiltBvhData {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
    pub tri_meta: Vec<TriMeta>,
    pub nodes: Vec<BvhNode>,
    pub cutout_tris_skipped: usize,
    pub degenerate_tris_skipped: usize,
}

/// Extracts non-degenerate `BatchGroup::Opaque` non-cutout triangles and builds a compact SAH BVH.
pub(super) fn build_bvh_from_map(map: &MapFile, cfg: ContactBvhConfig) -> BuiltBvhData {
    let cutout_flags = classify_cutout_materials(map);
    let mut est_tris = 0usize;
    let mut est_verts = 0usize;
    for batch in &map.batches {
        if batch.group == BatchGroup::Opaque {
            est_tris += batch.indices.len() / 3;
            est_verts += batch.positions.len();
        }
    }

    let mut positions = Vec::with_capacity(est_verts);
    let mut indices = Vec::with_capacity(est_tris);
    let mut tri_meta = Vec::with_capacity(est_tris);
    let mut cutout_tris_skipped = 0usize;
    let mut degenerate_tris_skipped = 0usize;
    let mut remap: Vec<u32> = Vec::new();

    for batch in &map.batches {
        if batch.group != BatchGroup::Opaque {
            continue;
        }
        let batch_tris = batch.indices.len() / 3;
        if batch_tris == 0 {
            continue;
        }
        let is_cutout = cutout_flags
            .get(batch.material_index)
            .copied()
            .unwrap_or(false);
        if is_cutout {
            cutout_tris_skipped += batch_tris;
            continue;
        }

        remap.clear();
        remap.resize(batch.positions.len(), u32::MAX);
        let meta = TriMeta {
            part_group: batch.part_group(),
            variant_index: batch.variant_index(),
            material_flags: TRI_FLAG_NONE,
        };

        for chunk in batch.indices.as_chunks::<3>().0 {
            let i0 = chunk[0] as usize;
            let i1 = chunk[1] as usize;
            let i2 = chunk[2] as usize;
            if i0 == i1
                || i1 == i2
                || i0 == i2
                || i0 >= batch.positions.len()
                || i1 >= batch.positions.len()
                || i2 >= batch.positions.len()
            {
                degenerate_tris_skipped += 1;
                continue;
            }
            let p0 = Vec3::from_array(batch.positions[i0]);
            let p1 = Vec3::from_array(batch.positions[i1]);
            let p2 = Vec3::from_array(batch.positions[i2]);
            let area_sq = (p1 - p0).cross(p2 - p0).length_squared();
            if !area_sq.is_finite() || area_sq <= TRI_AREA_SQ_EPSILON {
                degenerate_tris_skipped += 1;
                continue;
            }

            let mut out_tri = [0u32; 3];
            for (slot, &src_idx) in out_tri.iter_mut().zip(&[i0, i1, i2]) {
                let mapped = &mut remap[src_idx];
                if *mapped == u32::MAX {
                    *mapped = positions.len() as u32;
                    positions.push(batch.positions[src_idx]);
                }
                *slot = *mapped;
            }
            indices.push(out_tri);
            tri_meta.push(meta);
        }
    }

    positions.shrink_to_fit();
    indices.shrink_to_fit();
    tri_meta.shrink_to_fit();

    let (nodes, reordered_indices, reordered_meta) =
        build_sah_bvh(&positions, &indices, &tri_meta, cfg);
    BuiltBvhData {
        positions,
        indices: reordered_indices,
        tri_meta: reordered_meta,
        nodes,
        cutout_tris_skipped,
        degenerate_tris_skipped,
    }
}

#[derive(Clone, Copy)]
struct TriBuildInfo {
    orig_idx: u32,
    centroid: Vec3,
    bounds: Aabb,
}

#[derive(Clone, Copy)]
struct SahBin {
    bounds: Aabb,
    count: u32,
}

impl SahBin {
    const EMPTY: Self = Self {
        bounds: Aabb::EMPTY,
        count: 0,
    };
}

/// Builds a linear SAH BVH and reorders `indices`/`tri_meta` in-place so leaves reference contiguous ranges.
fn build_sah_bvh(
    positions: &[[f32; 3]],
    indices: &[[u32; 3]],
    tri_meta: &[TriMeta],
    cfg: ContactBvhConfig,
) -> (Vec<BvhNode>, Vec<[u32; 3]>, Vec<TriMeta>) {
    if indices.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let max_leaf = cfg.max_leaf_tris.max(1);
    let bin_count = cfg.sah_bins.clamp(2, 32);

    let mut infos = Vec::with_capacity(indices.len());
    for (idx, tri) in indices.iter().enumerate() {
        let p0 = Vec3::from_array(positions[tri[0] as usize]);
        let p1 = Vec3::from_array(positions[tri[1] as usize]);
        let p2 = Vec3::from_array(positions[tri[2] as usize]);
        let bounds = Aabb {
            min: p0.min(p1).min(p2),
            max: p0.max(p1).max(p2),
        };
        let centroid = (p0 + p1 + p2) * (1.0 / 3.0);
        infos.push(TriBuildInfo {
            orig_idx: idx as u32,
            centroid,
            bounds,
        });
    }

    let mut nodes = Vec::with_capacity(indices.len());
    nodes.push(BvhNode {
        bounds_min: [0.0; 3],
        left_or_first: 0,
        bounds_max: [0.0; 3],
        tri_count: 0,
    });

    // Stack items: (node_index, start, count, depth).
    // Hard depth cap (`MAX_BVH_STACK_DEPTH - 2`) guarantees iterative traversal with `[u32; 64]`
    // never drops child nodes, switching to balanced median splits once depth >= 40 (`native-upgrade`).
    const BALANCED_MEDIAN_DEPTH: usize = 40;
    let max_build_depth = super::types::MAX_BVH_STACK_DEPTH - 2;
    let mut stack = Vec::with_capacity(super::types::MAX_BVH_STACK_DEPTH);
    stack.push((0usize, 0usize, infos.len(), 0usize));

    while let Some((node_idx, start, count, depth)) = stack.pop() {
        let mut node_bounds = Aabb::EMPTY;
        let mut centroid_bounds = Aabb::EMPTY;
        for info in &infos[start..start + count] {
            node_bounds.grow_aabb(&info.bounds);
            centroid_bounds.grow_point(info.centroid);
        }

        nodes[node_idx].bounds_min = node_bounds.min.to_array();
        nodes[node_idx].bounds_max = node_bounds.max.to_array();

        if count <= max_leaf || depth >= max_build_depth {
            nodes[node_idx].left_or_first = start as u32;
            nodes[node_idx].tri_count = count as u32;
            continue;
        }

        let mid_rel = if depth >= BALANCED_MEDIAN_DEPTH {
            let axis = centroid_bounds.longest_axis();
            let mid = count / 2;
            infos[start..start + count]
                .select_nth_unstable_by(mid, |a, b| a.centroid[axis].total_cmp(&b.centroid[axis]));
            mid
        } else {
            let Some((best_axis, best_split_val)) = find_best_sah_split(
                &infos[start..start + count],
                node_bounds,
                centroid_bounds,
                bin_count,
                count,
            ) else {
                nodes[node_idx].left_or_first = start as u32;
                nodes[node_idx].tri_count = count as u32;
                continue;
            };
            let p = partition_slice(&mut infos[start..start + count], best_axis, best_split_val);
            if p == 0 || p == count {
                count / 2
            } else {
                p
            }
        };

        let left_idx = nodes.len();
        let placeholder = BvhNode {
            bounds_min: [0.0; 3],
            left_or_first: 0,
            bounds_max: [0.0; 3],
            tri_count: 0,
        };
        nodes.push(placeholder);
        nodes.push(placeholder);

        nodes[node_idx].left_or_first = left_idx as u32;
        nodes[node_idx].tri_count = 0;

        stack.push((left_idx + 1, start + mid_rel, count - mid_rel, depth + 1));
        stack.push((left_idx, start, mid_rel, depth + 1));
    }

    nodes.shrink_to_fit();
    let mut reordered_indices = Vec::with_capacity(indices.len());
    let mut reordered_meta = Vec::with_capacity(tri_meta.len());
    for info in &infos {
        let orig = info.orig_idx as usize;
        reordered_indices.push(indices[orig]);
        reordered_meta.push(tri_meta[orig]);
    }
    (nodes, reordered_indices, reordered_meta)
}

fn find_best_sah_split(
    slice: &[TriBuildInfo],
    node_bounds: Aabb,
    centroid_bounds: Aabb,
    bin_count: usize,
    count: usize,
) -> Option<(usize, f32)> {
    let parent_area = node_bounds.half_area();
    if parent_area <= 1e-6 {
        return None;
    }

    let mut best_cost = count as f32 * SAH_INTERSECT_COST;
    let mut best_split: Option<(usize, f32)> = None;
    let mut left_area = [0.0f32; 31];
    let mut left_count = [0u32; 31];

    // Single pass over `slice` to bin all 3 axes simultaneously (3x fewer cache misses).
    let active_axes = [
        centroid_bounds.max.x - centroid_bounds.min.x > 1e-5,
        centroid_bounds.max.y - centroid_bounds.min.y > 1e-5,
        centroid_bounds.max.z - centroid_bounds.min.z > 1e-5,
    ];
    if !active_axes[0] && !active_axes[1] && !active_axes[2] {
        return None;
    }
    let scale = Vec3::new(
        if active_axes[0] {
            bin_count as f32 / (centroid_bounds.max.x - centroid_bounds.min.x)
        } else {
            0.0
        },
        if active_axes[1] {
            bin_count as f32 / (centroid_bounds.max.y - centroid_bounds.min.y)
        } else {
            0.0
        },
        if active_axes[2] {
            bin_count as f32 / (centroid_bounds.max.z - centroid_bounds.min.z)
        } else {
            0.0
        },
    );
    let mut bins = [[SahBin::EMPTY; 32]; 3];
    let max_bin = bin_count - 1;
    for info in slice {
        let rel = (info.centroid - centroid_bounds.min) * scale;
        if active_axes[0] {
            let b = (rel.x as usize).min(max_bin);
            bins[0][b].count += 1;
            bins[0][b].bounds.grow_aabb(&info.bounds);
        }
        if active_axes[1] {
            let b = (rel.y as usize).min(max_bin);
            bins[1][b].count += 1;
            bins[1][b].bounds.grow_aabb(&info.bounds);
        }
        if active_axes[2] {
            let b = (rel.z as usize).min(max_bin);
            bins[2][b].count += 1;
            bins[2][b].bounds.grow_aabb(&info.bounds);
        }
    }

    for (axis, &is_active) in active_axes.iter().enumerate() {
        if !is_active {
            continue;
        }
        let c_min = centroid_bounds.min[axis];
        let extent = centroid_bounds.max[axis] - c_min;
        let axis_bins = &bins[axis];

        let mut running_box = Aabb::EMPTY;
        let mut running_cnt = 0u32;
        for i in 0..max_bin {
            running_box.grow_aabb(&axis_bins[i].bounds);
            running_cnt += axis_bins[i].count;
            left_area[i] = running_box.half_area();
            left_count[i] = running_cnt;
        }

        running_box = Aabb::EMPTY;
        running_cnt = 0;
        for i in (0..max_bin).rev() {
            running_box.grow_aabb(&axis_bins[i + 1].bounds);
            running_cnt += axis_bins[i + 1].count;
            if left_count[i] == 0 || running_cnt == 0 {
                continue;
            }
            let cost = SAH_TRAVERSAL_COST
                + SAH_INTERSECT_COST
                    * (left_area[i] * left_count[i] as f32
                        + running_box.half_area() * running_cnt as f32)
                    / parent_area;
            if cost < best_cost {
                best_cost = cost;
                let split_pos = c_min + (i + 1) as f32 * (extent / bin_count as f32);
                best_split = Some((axis, split_pos));
            }
        }
    }

    best_split
}

fn partition_slice(slice: &mut [TriBuildInfo], axis: usize, split_val: f32) -> usize {
    let mut i = 0usize;
    let mut j = slice.len();
    while i < j {
        if slice[i].centroid[axis] < split_val {
            i += 1;
        } else {
            j -= 1;
            slice.swap(i, j);
        }
    }
    i
}

pub(super) fn compute_stats(
    positions: &[[f32; 3]],
    indices: &[[u32; 3]],
    tri_meta: &[TriMeta],
    nodes: &[BvhNode],
    cutout_tris_skipped: usize,
    degenerate_tris_skipped: usize,
) -> BvhStats {
    let resident_bytes = std::mem::size_of_val(positions)
        + std::mem::size_of_val(indices)
        + std::mem::size_of_val(tri_meta)
        + std::mem::size_of_val(nodes);
    BvhStats {
        vertex_count: positions.len(),
        triangle_count: indices.len(),
        node_count: nodes.len(),
        cutout_tris_skipped,
        degenerate_tris_skipped,
        resident_bytes,
    }
}
