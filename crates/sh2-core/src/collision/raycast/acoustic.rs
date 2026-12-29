//! 3D acoustic occlusion raycasting against `.cld` wall/door planes and floor slabs (`SH2-84`).

use glam::Vec3;
use sh2_assets::formats::cld::{FloorTriangle, WallSegment};

use super::{intersect_segment_xz_t, MIN_DISTINCT_BARRIER_SEPARATION_UNITS};

/// Zero-allocation summary of a 3D line-of-sight acoustic raycast from a 3D SFX emitter to
/// James's/Maria's head against `.cld` wall/door planes and multi-story floor slabs (`SH2-84`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcousticOcclusionHit {
    /// Number of distinct solid `.cld` wall or door barriers intersected (`wldofs` `group == 1` or `cedofs` `group == 2`).
    pub wall_hit_count: u32,
    /// Number of distinct solid `.cld` floor/ceiling slabs intersected vertically between stories.
    pub slab_hit_count: u32,
    /// Closest hit parameter $t \in [0.0, 1.0]$ along `emitter_pos -> listener_head_pos` (`1.0` if clear).
    pub closest_t: f32,
    /// Raw `.cld` surface material attribute (`0` = concrete, `7` = wood door, `5/11` = metal, etc.) of the closest barrier.
    pub primary_material: u32,
    /// Accumulated material-weighted transmission density (`0.0` = unoccluded, `~0.85` = 1 wood door, `1.0` = 1 wall, `>= 2.0` = multi-wall).
    pub barrier_density: f32,
}

impl Default for AcousticOcclusionHit {
    fn default() -> Self {
        Self::clear()
    }
}

impl AcousticOcclusionHit {
    /// Unoccluded clear line-of-sight result.
    #[inline]
    pub const fn clear() -> Self {
        Self {
            wall_hit_count: 0,
            slab_hit_count: 0,
            closest_t: 1.0,
            primary_material: 0,
            barrier_density: 0.0,
        }
    }

    /// Returns `true` if at least one solid wall, door, or floor slab occludes the direct path.
    #[inline]
    pub const fn is_occluded(&self) -> bool {
        self.wall_hit_count > 0 || self.slab_hit_count > 0
    }

    /// Total number of distinct physical barriers crossed between emitter and listener head.
    #[inline]
    pub const fn total_hits(&self) -> u32 {
        self.wall_hit_count + self.slab_hit_count
    }
}

/// Returns `true` when a `.cld` `_CL_HITPOLY_PLANE::material` (`+0x08`) is acoustically and
/// visually see-through (`Thru`), matching `SLUS_202.28` `clCheckHitEyeVectorWall` (`0x00139b90` at
/// `0x00139be4..0x00139c04`) and `clCheckHitEyesOnlyFloorThru` (`0x00139010`):
/// - `9`: Chainlink fence / wire mesh (`Thru` — sight and sound pass unoccluded)
/// - `11`: Toluca Prison iron cell bars & Labyrinth open metal floor grates (`Thru`)
/// - `12`: Invisible player walk-containment boundary (`er01.cld`, `rr21.cld`, `hp01.cld`, `ob01.cld`) (`Thru`)
#[inline]
pub const fn is_cld_material_thru(raw_material: u32) -> bool {
    // Synthetic surface-SFX pad markers have bit 0x80 set; only inspect raw `.cld` plane materials.
    if (raw_material & 0x80) != 0 {
        return false;
    }
    matches!(raw_material, 9 | 11 | 12)
}

/// Relative acoustic transmission weight per solid `.cld` `_CL_HITPOLY_PLANE::material` (`+0x08`).
///
/// Verified across all 337 retail `.cld` files (`{0, 1, 2, 3, 5, 7, 8, 9, 10, 11, 12, 99}`) and
/// `SLUS_202.28` `clCheckHitEyeVectorWall` (`0x00139b90`):
/// - `9, 11, 12` return `0.0` (`Thru` — chainlink fence, iron prison bars / grates, invisible walk boundary).
/// - `7, 8` return `0.85` (wooden doors / partitions in `ap01.cld` & `ps01.cld` and carpeted dividers).
/// - `5` returns `1.15` (solid boiler / bulkhead steel plate in `rr21.cld` & `ap01.cld`).
/// - `0, 1, 2, 3, 4, 6, 10, 99` (and any other solid `.cld` material) return `1.0` (standard concrete, plaster, brick, stone).
#[inline]
pub const fn cld_material_barrier_weight(raw_material: u32) -> f32 {
    if is_cld_material_thru(raw_material) {
        return 0.0;
    }
    let material = if (raw_material & 0x80) != 0 {
        raw_material & !0x80
    } else {
        raw_material
    };
    match material {
        7 | 8 => 0.85, // Wood door / carpeted partition
        5 => 1.15,     // Solid metal plate / bulkhead
        _ => 1.0,      // Standard concrete / plaster / stone wall (including retail material 99)
    }
}

/// 3D Möller–Trumbore ray-triangle intersection along segment `origin -> target`.
/// Returns parameter $t \in [0.0, 1.0]$ if the segment pierces `tri`.
#[inline]
pub fn intersect_ray_triangle_3d(origin: Vec3, target: Vec3, tri: &FloorTriangle) -> Option<f32> {
    let dir = target - origin;
    let v0 = Vec3::from_array(tri.v[0]);
    let v1 = Vec3::from_array(tri.v[1]);
    let v2 = Vec3::from_array(tri.v[2]);

    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-6 {
        return None;
    }

    let inv_det = 1.0 / det;
    let s = origin - v0;
    let u = inv_det * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }

    let q = s.cross(e1);
    let v = inv_det * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }

    let t = inv_det * e2.dot(q);
    if (0.0..=1.0).contains(&t) {
        Some(t)
    } else {
        None
    }
}

/// Zero-allocation incremental accumulator shared by brute-force [`raycast_acoustic_occlusion`]
/// and `SpatialGrid`-accelerated [`super::CollisionWorld::raycast_acoustic_occlusion`].
pub(crate) struct AcousticOcclusionAccumulator {
    emitter_pos: Vec3,
    listener_head_pos: Vec3,
    delta: Vec3,
    ray_len: f32,
    padded_origin: Vec3,
    padded_target: Vec3,
    padded_len: f32,
    upper_y: f32,
    lower_y: f32,
    check_slabs: bool,
    barrier_dists: [f32; 8],
    barrier_weights: [f32; 8],
    barrier_is_slab: [bool; 8],
    barrier_count: usize,
    closest_t: f32,
    primary_material: u32,
}

impl AcousticOcclusionAccumulator {
    /// Fixed stack-buffer capacity for tracked barriers (`native-upgrade`: zero-allocation acoustic
    /// raycast budget, no PS2/PC binary counterpart).
    const MAX_TRACKED_BARRIERS: usize = 8;
    /// Vertical wall endpoint tolerance in world mm (`native-upgrade`: numerical stability margin
    /// for `.cld` acoustic occlusion raycasting, no PS2/PC binary counterpart).
    const WALL_Y_EPSILON: f32 = 20.0;
    /// Normalized ray parameter margin at endpoints (`native-upgrade`: numerical stability guard
    /// excluding emitter/listener self-walls, no PS2/PC binary counterpart).
    const ENDPOINT_T_MARGIN: f32 = 0.015;
    /// Vertical slab ray padding in world mm (`native-upgrade`: numerical stability extension
    /// catching floor slabs adjacent to feet/head, no PS2/PC binary counterpart).
    const SLAB_RAY_PAD: f32 = 20.0;

    #[inline]
    pub(crate) fn new(emitter_pos: Vec3, listener_head_pos: Vec3) -> Option<Self> {
        if !emitter_pos.is_finite() || !listener_head_pos.is_finite() {
            return None;
        }
        let delta = listener_head_pos - emitter_pos;
        let ray_len = delta.length();
        if !ray_len.is_finite() || ray_len <= 10.0 {
            return None;
        }
        let check_slabs = delta.y.abs() > 450.0;
        let (padded_origin, padded_target, padded_len) = if check_slabs {
            let ray_dir_unit = delta / ray_len;
            (
                emitter_pos - ray_dir_unit * Self::SLAB_RAY_PAD,
                listener_head_pos + ray_dir_unit * Self::SLAB_RAY_PAD,
                ray_len + 2.0 * Self::SLAB_RAY_PAD,
            )
        } else {
            (emitter_pos, listener_head_pos, ray_len)
        };
        Some(Self {
            emitter_pos,
            listener_head_pos,
            delta,
            ray_len,
            padded_origin,
            padded_target,
            padded_len,
            upper_y: emitter_pos.y.min(listener_head_pos.y),
            lower_y: emitter_pos.y.max(listener_head_pos.y),
            check_slabs,
            barrier_dists: [0.0; Self::MAX_TRACKED_BARRIERS],
            barrier_weights: [0.0; Self::MAX_TRACKED_BARRIERS],
            barrier_is_slab: [false; Self::MAX_TRACKED_BARRIERS],
            barrier_count: 0,
            closest_t: 1.0,
            primary_material: 0,
        })
    }

    #[inline]
    pub(crate) fn checks_slabs(&self) -> bool {
        self.check_slabs
    }

    #[inline]
    pub(crate) fn padded_endpoints(&self) -> (Vec3, Vec3) {
        (self.padded_origin, self.padded_target)
    }

    #[inline]
    pub(crate) fn test_wall(&mut self, w: &WallSegment) {
        if w.group == 3 || is_cld_material_thru(w.material) {
            return;
        }
        if let Some(t) = intersect_segment_xz_t(
            self.emitter_pos.x,
            self.emitter_pos.z,
            self.listener_head_pos.x,
            self.listener_head_pos.z,
            w,
        ) {
            if !t.is_finite()
                || !(Self::ENDPOINT_T_MARGIN..=(1.0 - Self::ENDPOINT_T_MARGIN)).contains(&t)
            {
                return;
            }
            let y_at_hit = self.emitter_pos.y + self.delta.y * t;
            if y_at_hit < w.y_top - Self::WALL_Y_EPSILON
                || y_at_hit > w.y_bottom + Self::WALL_Y_EPSILON
            {
                return;
            }

            let hit_dist = t * self.ray_len;
            let weight = cld_material_barrier_weight(w.material);
            if t < self.closest_t {
                self.closest_t = t;
                self.primary_material = w.material;
            }

            if let Some(existing_idx) = self.barrier_dists[..self.barrier_count]
                .iter()
                .position(|&d| (d - hit_dist).abs() < MIN_DISTINCT_BARRIER_SEPARATION_UNITS)
            {
                if weight > self.barrier_weights[existing_idx] {
                    self.barrier_weights[existing_idx] = weight;
                }
            } else if self.barrier_count < Self::MAX_TRACKED_BARRIERS {
                self.barrier_dists[self.barrier_count] = hit_dist;
                self.barrier_weights[self.barrier_count] = weight;
                self.barrier_is_slab[self.barrier_count] = false;
                self.barrier_count += 1;
            }
        }
    }

    #[inline]
    pub(crate) fn test_floor(&mut self, tri: &FloorTriangle) {
        if !self.check_slabs || is_cld_material_thru(tri.material) {
            return;
        }
        if let Some(t_padded) =
            intersect_ray_triangle_3d(self.padded_origin, self.padded_target, tri)
        {
            if !t_padded.is_finite() {
                return;
            }
            let hit_pt = self.padded_origin + (self.padded_target - self.padded_origin) * t_padded;
            let y_at_hit = hit_pt.y;
            if self.upper_y > y_at_hit + 25.0 || self.lower_y < y_at_hit + 350.0 {
                return;
            }

            let unpadded_dist =
                (t_padded * self.padded_len - Self::SLAB_RAY_PAD).clamp(0.0, self.ray_len);
            let t = (unpadded_dist / self.ray_len).clamp(0.0, 1.0);
            let weight = cld_material_barrier_weight(tri.material);
            if t < self.closest_t {
                self.closest_t = t;
                self.primary_material = tri.material;
            }

            if let Some(existing_idx) = self.barrier_dists[..self.barrier_count]
                .iter()
                .position(|&d| (d - unpadded_dist).abs() < MIN_DISTINCT_BARRIER_SEPARATION_UNITS)
            {
                if weight > self.barrier_weights[existing_idx] {
                    self.barrier_weights[existing_idx] = weight;
                }
            } else if self.barrier_count < Self::MAX_TRACKED_BARRIERS {
                self.barrier_dists[self.barrier_count] = unpadded_dist;
                self.barrier_weights[self.barrier_count] = weight;
                self.barrier_is_slab[self.barrier_count] = true;
                self.barrier_count += 1;
            }
        }
    }

    #[inline]
    pub(crate) fn finish(self) -> AcousticOcclusionHit {
        let mut wall_hit_count = 0u32;
        let mut slab_hit_count = 0u32;
        let mut barrier_density = 0.0f32;
        for i in 0..self.barrier_count {
            if self.barrier_is_slab[i] {
                slab_hit_count += 1;
            } else {
                wall_hit_count += 1;
            }
            barrier_density += self.barrier_weights[i];
        }
        AcousticOcclusionHit {
            wall_hit_count,
            slab_hit_count,
            closest_t: self.closest_t,
            primary_material: self.primary_material,
            barrier_density,
        }
    }
}

/// Casts a zero-allocation 3D line-of-sight ray from `emitter_pos` to `listener_head_pos`
/// (in SH2 world units, `+Y` downward) against active `.cld` walls (`wldofs` `group == 1` &
/// `cedofs` `group == 2`, matching `SLUS_202.28` `clCheckHitEyeVector` `0x00139420`) and
/// multi-story floor/ceiling slabs (`fldofs` `group == 0`, `clCheckHitEyesOnlyFloorThru` `0x00139010`) (`SH2-84`).
pub fn raycast_acoustic_occlusion<'w, 'f, W, F>(
    emitter_pos: Vec3,
    listener_head_pos: Vec3,
    walls: W,
    floors: F,
) -> AcousticOcclusionHit
where
    W: Iterator<Item = &'w WallSegment>,
    F: Iterator<Item = &'f FloorTriangle>,
{
    let Some(mut acc) = AcousticOcclusionAccumulator::new(emitter_pos, listener_head_pos) else {
        return AcousticOcclusionHit::clear();
    };
    for w in walls {
        acc.test_wall(w);
    }
    if acc.checks_slabs() {
        for tri in floors {
            acc.test_floor(tri);
        }
    }
    acc.finish()
}
