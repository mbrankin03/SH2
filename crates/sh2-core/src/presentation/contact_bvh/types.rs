//! Data types and SAH configuration constants for [`super::StaticMapContactBvh`] (`SH2-516`).
//!
//! Memory layout targets ~0.68 MB typical / ~1.16 MB worst-case (`ps125.map`, 22,721 non-degenerate
//! `BatchGroup::Opaque` triangles) with `0 B` resident when disabled (`native-upgrade`).

use glam::Vec3;

/// Maximum triangles stored inside a single [`BvhNode`] leaf (`native-upgrade`: leaf size 4
/// from `docs/13_3D_PHYSICS_FOOT_IK_AND_RAGDOLL_SPIKE.md` §3.2 for ~0.7x node-to-tri ratio).
pub const BVH_LEAF_MAX_TRIS: usize = 4;

/// Number of centroid projection bins per axis during binned SAH splitting (`native-upgrade`:
/// standard 12-bin SAH trade-off keeping `ps125.map` build under `< 5 ms`).
pub const CONTACT_BVH_SAH_BINS: usize = 12;

/// Minimum doubled triangle area squared (`|e1 x e2|^2`, in mm^4) below which degenerate slivers
/// are skipped during BVH extraction (`math-derived`: `1e-4 mm^2` area threshold squared).
pub const TRI_AREA_SQ_EPSILON: f32 = 1e-4;

/// Default relative SAH traversal cost (`native-upgrade`: standard BVH cost ratio `1 : 1`).
pub const SAH_TRAVERSAL_COST: f32 = 1.0;

/// Default relative SAH triangle intersection cost (`native-upgrade`: standard BVH cost ratio `1 : 1`).
pub const SAH_INTERSECT_COST: f32 = 1.0;

/// Default empty triangle material flag bitmask (`native-upgrade`: no special contact flags).
pub const TRI_FLAG_NONE: u16 = 0;

/// Maximum traversal stack depth for iterative BVH queries (`math-derived`: `2^64` worst-case
/// node capacity, zero heap allocation during ray/sphere queries).
pub(super) const MAX_BVH_STACK_DEPTH: usize = 64;

/// Axis-aligned bounding box in SH2 world millimeters (`+Y` down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    /// Minimum corner `[min_x, min_y, min_z]` in PS2 mm.
    pub min: Vec3,
    /// Maximum corner `[max_x, max_y, max_z]` in PS2 mm.
    pub max: Vec3,
}

impl Aabb {
    /// Empty inverted bounding box ready for incremental expansion via [`Self::grow_point`].
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    /// Expands this AABB to include `p`.
    #[inline]
    pub fn grow_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    /// Expands this AABB to include `other`.
    #[inline]
    pub fn grow_aabb(&mut self, other: &Self) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    /// Returns the half surface area of this box (`xy + yz + zx`, proportional to SAH area).
    #[inline]
    #[must_use]
    pub fn half_area(self) -> f32 {
        let e = (self.max - self.min).max(Vec3::ZERO);
        e.x * e.y + e.y * e.z + e.z * e.x
    }

    /// Returns the longest axis index (`0 = X, 1 = Y, 2 = Z`).
    #[inline]
    #[must_use]
    pub fn longest_axis(self) -> usize {
        let e = self.max - self.min;
        if e.x >= e.y && e.x >= e.z {
            0
        } else if e.y >= e.z {
            1
        } else {
            2
        }
    }

    /// Returns `true` if `self` overlaps a sphere centered at `center` with radius `radius`.
    #[inline]
    #[must_use]
    pub fn intersects_sphere(self, center: Vec3, radius_sq: f32) -> bool {
        let closest = center.clamp(self.min, self.max);
        (center - closest).length_squared() <= radius_sq
    }
}

/// Compact 32-byte linear BVH node (`internal`: `tri_count == 0`, children at `left_or_first` and
/// `left_or_first + 1`; `leaf`: `tri_count > 0`, triangles at `left_or_first..left_or_first + tri_count`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct BvhNode {
    /// Minimum corner `[x, y, z]` in PS2 mm.
    pub bounds_min: [f32; 3],
    /// Left child node index when `tri_count == 0`, or first triangle index when `tri_count > 0`.
    pub left_or_first: u32,
    /// Maximum corner `[x, y, z]` in PS2 mm.
    pub bounds_max: [f32; 3],
    /// Number of triangles in this leaf (`0` denotes an internal node with two children).
    pub tri_count: u32,
}

const _: () = assert!(std::mem::size_of::<BvhNode>() == 32);

impl BvhNode {
    /// Returns this node's [`Aabb`].
    #[inline]
    #[must_use]
    pub fn aabb(&self) -> Aabb {
        Aabb {
            min: Vec3::from_array(self.bounds_min),
            max: Vec3::from_array(self.bounds_max),
        }
    }

    /// Returns `true` if this node is a leaf containing triangle references.
    #[inline]
    #[must_use]
    pub const fn is_leaf(&self) -> bool {
        self.tri_count > 0
    }
}

/// Compact 4-byte per-triangle metadata synced live against `MapPartVisibilityFilter`
/// (`sh2pc.exe` `SetDispOnOffMask` `0x005b4760`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct TriMeta {
    /// Sub-room / part-group offset from upper byte of `geo_id` (`geo_id >> 8`, `sh2pc.exe` `0x005b47a0`).
    pub part_group: u8,
    /// 1-based switchable variant index from low byte of `geo_id` (`geo_id & 0xff`, `0` = always solid).
    pub variant_index: u8,
    /// Reserved material contact flags (`native-upgrade`, default [`TRI_FLAG_NONE`]).
    pub material_flags: u16,
}

const _: () = assert!(std::mem::size_of::<TriMeta>() == 4);

/// Raycast or sphere-pushout contact result returned by [`super::StaticMapContactBvh`] queries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactHit {
    /// World-space contact point in PS2 mm (`+Y` down).
    pub point: Vec3,
    /// Unit surface normal in PS2 world space (oriented upward `normal.y <= 0.0` for vertical floor queries).
    pub normal: Vec3,
    /// Parametric ray distance (in mm along unit ray) or sphere penetration depth (mm, `>= 0.0`).
    pub distance: f32,
    /// Index of the hit triangle in [`super::StaticMapContactBvh`].
    pub tri_index: u32,
    /// Visibility/material metadata of the hit triangle.
    pub meta: TriMeta,
}

/// Configuration parameters for building a [`super::StaticMapContactBvh`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactBvhConfig {
    /// Maximum triangles per leaf node (clamped to `>= 1`, default [`BVH_LEAF_MAX_TRIS`]).
    pub max_leaf_tris: usize,
    /// Number of SAH centroid bins per split axis (clamped to `>= 2`, default [`CONTACT_BVH_SAH_BINS`]).
    pub sah_bins: usize,
}

impl Default for ContactBvhConfig {
    fn default() -> Self {
        Self {
            max_leaf_tris: BVH_LEAF_MAX_TRIS,
            sah_bins: CONTACT_BVH_SAH_BINS,
        }
    }
}

/// Extraction and memory statistics reported by [`super::StaticMapContactBvh::stats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BvhStats {
    /// Compacted unique vertex count retained in RAM.
    pub vertex_count: usize,
    /// Retained non-degenerate opaque non-cutout triangle count.
    pub triangle_count: usize,
    /// Total linear BVH node count (`32 B` each).
    pub node_count: usize,
    /// Opaque triangles excluded because their material texture contains binary alpha cutout (`alpha == 0`).
    pub cutout_tris_skipped: usize,
    /// Opaque triangles excluded due to repeated indices or near-zero area.
    pub degenerate_tris_skipped: usize,
    /// Total resident heap bytes across positions, indices, metadata, and nodes.
    pub resident_bytes: usize,
}
