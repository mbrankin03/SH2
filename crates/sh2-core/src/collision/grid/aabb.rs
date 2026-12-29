//! XZ AABB helpers and ray-AABB intersection for [`super::SpatialGrid`].

use sh2_assets::formats::cld::{FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment};

/// Empty sentinel AABB `[min_x, min_z, max_x, max_z]` with `min > max`.
pub(super) const EMPTY_AABB_XZ: [f32; 4] = [
    f32::INFINITY,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NEG_INFINITY,
];

#[inline]
pub(super) fn expand_aabb_xz(aabb: &mut [f32; 4], x: f32, z: f32) {
    aabb[0] = aabb[0].min(x);
    aabb[1] = aabb[1].min(z);
    aabb[2] = aabb[2].max(x);
    aabb[3] = aabb[3].max(z);
}

#[inline]
pub(super) fn union_aabb_xz(dst: &mut [f32; 4], src: [f32; 4]) {
    if src[0] <= src[2] && src[1] <= src[3] {
        dst[0] = dst[0].min(src[0]);
        dst[1] = dst[1].min(src[1]);
        dst[2] = dst[2].max(src[2]);
        dst[3] = dst[3].max(src[3]);
    }
}

#[inline]
pub(super) fn plane_aabb_xz(plane: &HitPolyPlane) -> [f32; 4] {
    let n = if plane.shape != 0 { 4 } else { 3 };
    let mut aabb = EMPTY_AABB_XZ;
    for pt in &plane.p[..n] {
        expand_aabb_xz(&mut aabb, pt[0], pt[2]);
    }
    aabb
}

#[inline]
pub(super) fn floor_tri_aabb_xz(tri: &FloorTriangle) -> [f32; 4] {
    let mut aabb = EMPTY_AABB_XZ;
    for pt in &tri.v {
        expand_aabb_xz(&mut aabb, pt[0], pt[2]);
    }
    aabb
}

#[inline]
pub(super) fn column_aabb_xz(col: &HitPolyColumn) -> [f32; 4] {
    let r = col.radius.max(0.0);
    [
        col.center_x - r,
        col.center_z - r,
        col.center_x + r,
        col.center_z + r,
    ]
}

#[inline]
pub(super) fn wall_seg_aabb_xz(w: &WallSegment) -> [f32; 4] {
    [
        w.start[0].min(w.end[0]),
        w.start[1].min(w.end[1]),
        w.start[0].max(w.end[0]),
        w.start[1].max(w.end[1]),
    ]
}

/// Exact 2D segment-vs-AABB intersection test in XZ (`clCheckCrossLine2BoxXZ` / slab method).
///
/// Uses inclusive bounds (`<=`) with a tiny floating-point pad so boundary, grazing, and
/// zero-length rays never produce false negatives.
#[inline]
pub fn segment_intersects_aabb_xz(x0: f32, z0: f32, x1: f32, z1: f32, aabb: [f32; 4]) -> bool {
    let [min_x, min_z, max_x, max_z] = aabb;
    if min_x > max_x || min_z > max_z {
        return false;
    }
    // Small epsilon pad prevents grazing rays on exact cell boundaries from missing due to rounding
    // (`native-upgrade`: IEEE-754 numerical stability margin, no PS2/PC binary counterpart).
    const PAD: f32 = 1e-2;
    let min_x = min_x - PAD;
    let min_z = min_z - PAD;
    let max_x = max_x + PAD;
    let max_z = max_z + PAD;

    let mut t_min = 0.0f32;
    let mut t_max = 1.0f32;

    let dx = x1 - x0;
    if dx.abs() < 1e-8 {
        if x0 < min_x || x0 > max_x {
            return false;
        }
    } else {
        let inv_dx = 1.0 / dx;
        let mut t1 = (min_x - x0) * inv_dx;
        let mut t2 = (max_x - x0) * inv_dx;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        t_min = t_min.max(t1);
        t_max = t_max.min(t2);
        if t_min > t_max {
            return false;
        }
    }

    let dz = z1 - z0;
    if dz.abs() < 1e-8 {
        if z0 < min_z || z0 > max_z {
            return false;
        }
    } else {
        let inv_dz = 1.0 / dz;
        let mut t1 = (min_z - z0) * inv_dz;
        let mut t2 = (max_z - z0) * inv_dz;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        t_min = t_min.max(t1);
        t_max = t_max.min(t2);
        if t_min > t_max {
            return false;
        }
    }

    true
}
