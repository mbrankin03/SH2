//! Zero-allocation raycast, sphere-pushout, and hybrid `.cld`+BVH queries for
//! [`super::StaticMapContactBvh`] (`SH2-516`).
//!
//! Uses clean-room slab ray-AABB, Möller-Trumbore ray-triangle, and Ericson closest-point-on-
//! triangle algorithms (pure `glam = "0.29"` math). Every triangle hit is checked live against
//! [`MapPartVisibilityFilter::is_batch_visible`] (`sh2pc.exe` `SetDispOnOffMask` `0x005b4760`).

use glam::Vec3;

use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;

use super::types::{BvhNode, ContactHit, TriMeta, MAX_BVH_STACK_DEPTH};
use super::StaticMapContactBvh;

/// Minimum barycentric / determinant tolerance for Möller-Trumbore ray-triangle tests (`math-derived`).
const MT_EPSILON: f32 = 1e-6;

/// Returns `true` when `meta` passes the live `MapPartVisibilityFilter` (`variant_index == 0` is
/// unconditionally solid per `sh2pc.exe` `0x005b47a0`).
#[inline]
fn is_tri_visible(
    base_room_id: u16,
    meta: TriMeta,
    filter: Option<&MapPartVisibilityFilter>,
) -> bool {
    match filter {
        Some(f) => f.is_batch_visible(base_room_id, meta.part_group, meta.variant_index),
        None => true,
    }
}

/// Slab ray-AABB intersection handling parallel axes (`|dir[axis]| <= 1e-12`) explicitly so
/// boundary hits (`origin == bounds_min` or `origin == bounds_max`) never produce `0.0 * inf = NaN`.
#[inline]
fn ray_aabb_dist(origin: Vec3, dir: Vec3, node: &BvhNode, max_t: f32) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;
    for axis in 0..3 {
        let d = dir[axis];
        let o = origin[axis];
        let bmin = node.bounds_min[axis];
        let bmax = node.bounds_max[axis];
        if d.abs() <= 1e-12 {
            if o < bmin || o > bmax {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d;
        let mut t1 = (bmin - o) * inv;
        let mut t2 = (bmax - o) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmax < tmin {
            return None;
        }
    }
    Some(tmin)
}

/// Double-sided Möller-Trumbore ray-triangle intersection returning `(t, raw_unit_normal)`.
#[inline]
fn ray_triangle_intersect(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    max_t: f32,
) -> Option<(f32, Vec3)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() <= MT_EPSILON {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if !(0.0..=max_t).contains(&t) {
        return None;
    }
    let normal = e1.cross(e2).normalize_or_zero();
    (normal.length_squared() > 0.5).then_some((t, normal))
}

/// Clean-room closest point on triangle `(a, b, c)` to point `p` (Voronoi region classification).
#[must_use]
pub(super) fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

impl StaticMapContactBvh {
    /// Casts a segment ray from `origin` to `target` in PS2 world mm (`+Y` down), filtering
    /// triangles dynamically through `visibility_filter` (`SetDispOnOffMask` `0x005b4760`).
    #[must_use]
    pub fn raycast_segment(
        &self,
        origin: Vec3,
        target: Vec3,
        visibility_filter: Option<&MapPartVisibilityFilter>,
    ) -> Option<ContactHit> {
        let delta = target - origin;
        let max_t = delta.length();
        if self.nodes.is_empty() || max_t <= 1e-5 {
            return None;
        }
        let dir = delta / max_t;
        self.raycast_unit(origin, dir, max_t, false, visibility_filter)
    }

    /// Casts a downward vertical floor probe along `+Y` (`+Y`-down SH2 coordinates) at `(x, z)`
    /// from `y_start` to `y_end`. Returned normals are oriented upward (`normal.y <= 0.0`).
    #[must_use]
    pub fn raycast_vertical(
        &self,
        x: f32,
        y_start: f32,
        y_end: f32,
        z: f32,
        visibility_filter: Option<&MapPartVisibilityFilter>,
    ) -> Option<ContactHit> {
        let max_t = y_end - y_start;
        if self.nodes.is_empty() || max_t <= 1e-5 {
            return None;
        }
        self.raycast_unit(
            Vec3::new(x, y_start, z),
            Vec3::Y,
            max_t,
            true,
            visibility_filter,
        )
    }

    fn raycast_unit(
        &self,
        origin: Vec3,
        dir: Vec3,
        mut best_t: f32,
        orient_normal_up: bool,
        visibility_filter: Option<&MapPartVisibilityFilter>,
    ) -> Option<ContactHit> {
        let mut stack = [0u32; MAX_BVH_STACK_DEPTH];
        let mut sp = 1usize;
        let mut best_hit: Option<ContactHit> = None;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if ray_aabb_dist(origin, dir, node, best_t).is_none() {
                continue;
            }
            if node.is_leaf() {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri_idx in first..end {
                    let meta = self.tri_meta[tri_idx];
                    if !is_tri_visible(self.base_room_id, meta, visibility_filter) {
                        continue;
                    }
                    let tri = self.indices[tri_idx];
                    let v0 = Vec3::from_array(self.positions[tri[0] as usize]);
                    let v1 = Vec3::from_array(self.positions[tri[1] as usize]);
                    let v2 = Vec3::from_array(self.positions[tri[2] as usize]);
                    if let Some((t, mut normal)) =
                        ray_triangle_intersect(origin, dir, v0, v1, v2, best_t)
                    {
                        if orient_normal_up && normal.y > 0.0 {
                            normal = -normal;
                        }
                        best_t = t;
                        best_hit = Some(ContactHit {
                            point: origin + dir * t,
                            normal,
                            distance: t,
                            tri_index: tri_idx as u32,
                            meta,
                        });
                    }
                }
            } else {
                debug_assert!(sp + 2 <= MAX_BVH_STACK_DEPTH);
                if sp + 2 <= MAX_BVH_STACK_DEPTH {
                    let left_idx = node.left_or_first;
                    let right_idx = left_idx + 1;
                    let d_left = ray_aabb_dist(origin, dir, &self.nodes[left_idx as usize], best_t);
                    let d_right =
                        ray_aabb_dist(origin, dir, &self.nodes[right_idx as usize], best_t);
                    match (d_left, d_right) {
                        (Some(dl), Some(dr)) => {
                            if dl <= dr {
                                stack[sp] = right_idx;
                                stack[sp + 1] = left_idx;
                            } else {
                                stack[sp] = left_idx;
                                stack[sp + 1] = right_idx;
                            }
                            sp += 2;
                        }
                        (Some(_), None) => {
                            stack[sp] = left_idx;
                            sp += 1;
                        }
                        (None, Some(_)) => {
                            stack[sp] = right_idx;
                            sp += 1;
                        }
                        (None, None) => {}
                    }
                }
            }
        }

        best_hit
    }

    /// Appends all visible triangle contacts intersecting the sphere `(center, radius)`, storing
    /// penetration depth in [`ContactHit::distance`] and pushout normal in [`ContactHit::normal`].
    pub fn query_sphere_pushout(
        &self,
        center: Vec3,
        radius: f32,
        visibility_filter: Option<&MapPartVisibilityFilter>,
        out: &mut Vec<ContactHit>,
    ) {
        if self.nodes.is_empty() || !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let radius_sq = radius * radius;
        let mut stack = [0u32; MAX_BVH_STACK_DEPTH];
        let mut sp = 1usize;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if !node.aabb().intersects_sphere(center, radius_sq) {
                continue;
            }
            if node.is_leaf() {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri_idx in first..end {
                    let meta = self.tri_meta[tri_idx];
                    if !is_tri_visible(self.base_room_id, meta, visibility_filter) {
                        continue;
                    }
                    let tri = self.indices[tri_idx];
                    let v0 = Vec3::from_array(self.positions[tri[0] as usize]);
                    let v1 = Vec3::from_array(self.positions[tri[1] as usize]);
                    let v2 = Vec3::from_array(self.positions[tri[2] as usize]);
                    let closest = closest_point_on_triangle(center, v0, v1, v2);
                    let delta = center - closest;
                    let dist_sq = delta.length_squared();
                    if dist_sq > radius_sq {
                        continue;
                    }
                    let (dist, normal) = if dist_sq > 1e-8 {
                        let d = dist_sq.sqrt();
                        (d, delta / d)
                    } else {
                        let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
                        (
                            0.0,
                            if n.length_squared() > 0.5 {
                                n
                            } else {
                                Vec3::NEG_Y
                            },
                        )
                    };
                    out.push(ContactHit {
                        point: closest,
                        normal,
                        distance: radius - dist,
                        tri_index: tri_idx as u32,
                        meta,
                    });
                }
            } else if sp + 2 <= MAX_BVH_STACK_DEPTH {
                let left_idx = node.left_or_first;
                stack[sp] = left_idx + 1;
                stack[sp + 1] = left_idx;
                sp += 2;
            }
        }
    }
}

/// Two-tier hybrid ground sample combining the coarse `.cld` floor (`clCheckHitEyesOnlyFloor`
/// `0x00138f10`) with optional [`StaticMapContactBvh`] stair/curb refinement (`docs/13` §3.2).
///
/// Always clamps BVH hits within `±max_bvh_delta_mm` around the `.cld` hit when present so limbs
/// never tunnel into missing `.map` backsides.
#[must_use]
pub fn hybrid_ground_height(
    cld_world: &CollisionWorld,
    bvh: Option<&StaticMapContactBvh>,
    visibility_filter: Option<&MapPartVisibilityFilter>,
    xz: (f32, f32),
    y_start: f32,
    y_end: f32,
    max_bvh_delta_mm: f32,
) -> Option<(f32, Vec3)> {
    let cld_hit = cld_world
        .check_hit_eyes_only_floor(Vec3::new(xz.0, y_start, xz.1), Vec3::new(xz.0, y_end, xz.1));
    let bvh_hit =
        bvh.and_then(|b| b.raycast_vertical(xz.0, y_start, y_end, xz.1, visibility_filter));

    match (cld_hit, bvh_hit) {
        (Some(ch), Some(bh)) => {
            if (bh.point.y - ch.point.y).abs() <= max_bvh_delta_mm {
                Some((bh.point.y, bh.normal))
            } else {
                let mut n = ch.normal.normalize_or_zero();
                if n.length_squared() < 1e-6 {
                    n = Vec3::NEG_Y;
                } else if n.y > 0.0 {
                    n = -n;
                }
                Some((ch.point.y, n))
            }
        }
        (Some(ch), None) => {
            let mut n = ch.normal.normalize_or_zero();
            if n.length_squared() < 1e-6 {
                n = Vec3::NEG_Y;
            } else if n.y > 0.0 {
                n = -n;
            }
            Some((ch.point.y, n))
        }
        (None, Some(bh)) => Some((bh.point.y, bh.normal)),
        (None, None) => None,
    }
}
