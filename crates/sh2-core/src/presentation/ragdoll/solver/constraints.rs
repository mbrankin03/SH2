//! XPBD constraint projections, contact pushout, and orthonormal pose reconstruction (`SH2-520`).

use glam::{Mat3, Mat4, Quat, Vec3};

use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::contact_bvh::ContactHit;
use crate::presentation::StaticMapContactBvh;

use super::super::types::{
    RagdollConeSpec, RagdollHingeSpec, RagdollInstance, RagdollRigSpec, RAGDOLL_CLD_PROBE_DOWN_MM,
    RAGDOLL_CLD_PROBE_UP_MM, RAGDOLL_MAX_CLD_BVH_DELTA_MM, RAGDOLL_MAX_PARTICLES,
};

/// Builds a right-handed orthonormal 3×3 basis whose columns are `(x, y_ortho, x × y_ortho)`.
#[inline]
pub(super) fn build_orthonormal_basis(primary: Vec3, secondary: Vec3) -> Option<Mat3> {
    let x = primary.normalize_or_zero();
    if x.length_squared() < 0.5 {
        return None;
    }
    let y_raw = secondary - x * secondary.dot(x);
    let y = y_raw.normalize_or_zero();
    if y.length_squared() < 0.5 {
        return None;
    }
    let z = x.cross(y).normalize_or_zero();
    if z.length_squared() < 0.5 {
        return None;
    }
    Some(Mat3::from_cols(x, y, z))
}

/// Computes the pelvis orthonormal basis using its two hip children (`orient_child_particle`,
/// `orient_sec_child_particle`). Returns `None` if degenerate.
#[inline]
pub(super) fn pelvis_basis(inst: &RagdollInstance, rig: &RagdollRigSpec) -> Option<Mat3> {
    let lo = usize::from(rig.root_weld.lower_particle);
    let c1 = inst.orient_child_particle[lo];
    let c2 = inst.orient_sec_child_particle[lo];
    if c1 == 255 || c2 == 255 {
        return None;
    }
    let d1 = inst.positions[usize::from(c1)] - inst.positions[lo];
    let d2 = inst.positions[usize::from(c2)] - inst.positions[lo];
    build_orthonormal_basis(d1, d2)
}

/// Projects two particles to satisfy exact rest distance `d_rest` (zero-compliance XPBD).
#[inline]
pub(super) fn solve_distance_pair(
    positions: &mut [Vec3; RAGDOLL_MAX_PARTICLES],
    a: usize,
    b: usize,
    inv_ma: f32,
    inv_mb: f32,
    d_rest: f32,
) {
    let w_sum = inv_ma + inv_mb;
    if w_sum <= 1e-8 {
        return;
    }
    let delta = positions[b] - positions[a];
    let dist = delta.length();
    if d_rest <= 1e-6 {
        // Exact zero-length weld (`b00 ↔ b01`) uniting split roots with zero separation drift.
        let corr = delta / w_sum;
        positions[a] += corr * inv_ma;
        positions[b] -= corr * inv_mb;
        return;
    }
    if dist <= 1e-5 {
        return;
    }
    let err = (dist - d_rest) / (dist * w_sum);
    let corr = delta * err;
    positions[a] += corr * inv_ma;
    positions[b] -= corr * inv_mb;
}

/// Projects `child` around `parent` so `(child - parent)` lies within `max_swing_rad` of `ref_dir`.
#[inline]
pub(super) fn solve_swing_cone(
    positions: &mut [Vec3; RAGDOLL_MAX_PARTICLES],
    rig: &RagdollRigSpec,
    cone: &RagdollConeSpec,
    rest_len: f32,
    ref_dir: Vec3,
) {
    let parent = usize::from(cone.parent);
    let child = usize::from(cone.child);
    let inv_mp = rig.particles[parent].inv_mass;
    let inv_mc = rig.particles[child].inv_mass;
    clamp_direction_cone(
        positions,
        parent,
        child,
        inv_mp,
        inv_mc,
        rest_len,
        ref_dir,
        cone.max_swing_rad,
    );
}

/// Clamps segment `(parent -> child)` onto a cone of half-angle `max_swing_rad` around `ref_dir`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) fn clamp_direction_cone(
    positions: &mut [Vec3; RAGDOLL_MAX_PARTICLES],
    parent: usize,
    child: usize,
    inv_mp: f32,
    inv_mc: f32,
    rest_len: f32,
    ref_dir: Vec3,
    max_swing_rad: f32,
) {
    if rest_len <= 1e-4 || ref_dir.length_squared() < 0.5 {
        return;
    }
    let vec = positions[child] - positions[parent];
    let len = vec.length();
    if len <= 1e-4 {
        return;
    }
    let dir = vec / len;
    let cos_ang = dir.dot(ref_dir).clamp(-1.0, 1.0);
    if cos_ang >= max_swing_rad.cos() {
        return;
    }
    let ang = cos_ang.acos();
    let raw_axis = ref_dir.cross(dir);
    let axis = if raw_axis.length_squared() > 1e-8 {
        raw_axis.normalize()
    } else {
        ref_dir.any_orthogonal_vector().normalize_or_zero()
    };
    let clamped_q = Quat::from_axis_angle(axis, max_swing_rad - ang);
    let target_dir = if clamped_q.is_finite() {
        (clamped_q * dir).normalize_or_zero()
    } else {
        ref_dir
    };
    let target = positions[parent] + target_dir * len;
    let err = target - positions[child];
    let w_sum = inv_mp + inv_mc;
    if w_sum > 1e-8 {
        positions[parent] -= err * (inv_mp / w_sum);
        positions[child] += err * (inv_mc / w_sum);
    }
}

/// Enforces `rig.root_weld.max_swing_rad` between the orthonormal pelvis frame and the upper-root
/// spine child (`b02`), preventing the spine from folding backward through the pelvis/legs.
pub(super) fn solve_waist_weld_cone(inst: &mut RagdollInstance, rig: &RagdollRigSpec) {
    let Some(basis) = pelvis_basis(inst, rig) else {
        return;
    };
    let ref_dir = (basis * inst.rest_waist_local_dir).normalize_or_zero();
    let hi = usize::from(rig.root_weld.upper_particle);
    let spine = usize::from(rig.root_weld.spine_child_particle);
    let rest_len = inst.rest_lengths[spine];
    clamp_direction_cone(
        &mut inst.positions,
        hi,
        spine,
        rig.particles[hi].inv_mass,
        rig.particles[spine].inv_mass,
        rest_len,
        ref_dir,
        rig.root_weld.max_swing_rad,
    );
}

/// Directional anatomical hinge clamping flexion strictly to `[0°, hinge.max_bend_rad]` (`0°..135°`,
/// **zero backward hyperextension**, preserving exact distal segment length `l2`).
pub(super) fn solve_hinge_limit(
    positions: &mut [Vec3; RAGDOLL_MAX_PARTICLES],
    rig: &RagdollRigSpec,
    hinge: &RagdollHingeSpec,
    rest_lengths: &[f32; RAGDOLL_MAX_PARTICLES],
) {
    let pr = usize::from(hinge.proximal);
    let jt = usize::from(hinge.joint);
    let di = usize::from(hinge.distal);
    let l1 = rest_lengths[jt];
    let l2 = rest_lengths[di];
    if l1 <= 1e-3 || l2 <= 1e-3 {
        return;
    }
    let u = (positions[jt] - positions[pr]).normalize_or_zero();
    if u.length_squared() < 0.5 {
        return;
    }
    let side_raw = positions[usize::from(hinge.side_r)] - positions[usize::from(hinge.side_l)];
    let bend_raw = side_raw.cross(u) * hinge.bend_sign;
    let bend_ref = if bend_raw.length_squared() > 1e-6 {
        bend_raw.normalize()
    } else {
        u.any_orthogonal_vector().normalize_or_zero()
    };

    let v = positions[di] - positions[jt];
    let proj_u = v.dot(u);
    let proj_b = v.dot(bend_ref);
    let alpha = proj_b.atan2(proj_u);
    let alpha_clamped = alpha.clamp(0.0, hinge.max_bend_rad);
    let in_plane_len = (proj_u * proj_u + proj_b * proj_b).sqrt();
    let lateral = v - u * proj_u - bend_ref * proj_b;
    if (alpha - alpha_clamped).abs() <= 1e-4 && lateral.length_squared() <= 1e-4 {
        return;
    }
    let _ = in_plane_len;
    let target_dir = (u * alpha_clamped.cos() + bend_ref * alpha_clamped.sin()).normalize_or_zero();
    let target_di = positions[jt] + target_dir * l2;
    let err = target_di - positions[di];
    let inv_mj = rig.particles[jt].inv_mass;
    let inv_md = rig.particles[di].inv_mass;
    let w_sum = inv_mj + inv_md;
    if w_sum > 1e-8 {
        positions[jt] -= err * (inv_mj / w_sum);
        positions[di] += err * (inv_md / w_sum);
    }
}

/// Resolves single-particle BVH sphere contact (non-additive max-penetration along weighted unit
/// normal, eliminating 2×–3× corner over-projection) plus coarse `.cld` safety floor clamp.
pub(super) fn resolve_particle_contact(
    p: Vec3,
    radius: f32,
    cld_world: &CollisionWorld,
    bvh: Option<&StaticMapContactBvh>,
    vis_filter: Option<&MapPartVisibilityFilter>,
    contacts_scratch: &mut Vec<ContactHit>,
) -> (Vec3, Option<Vec3>) {
    let mut pos = p;
    let mut normal_acc = Vec3::ZERO;
    let mut hit_any = false;

    if let Some(map_bvh) = bvh {
        contacts_scratch.clear();
        map_bvh.query_sphere_pushout(pos, radius, vis_filter, contacts_scratch);
        let mut max_pen = 0.0f32;
        let mut n_sum = Vec3::ZERO;
        for hit in contacts_scratch.iter() {
            if hit.distance > 0.0 && hit.normal.is_finite() {
                max_pen = max_pen.max(hit.distance);
                n_sum += hit.normal * hit.distance;
            }
        }
        if max_pen > 0.0 {
            let n_avg = n_sum.normalize_or_zero();
            if n_avg.length_squared() > 0.5 {
                pos += n_avg * max_pen;
                normal_acc += n_avg;
                hit_any = true;
            }
        }
    }

    if let Some(cld_hit) = cld_world.check_hit_eyes_only_floor(
        Vec3::new(pos.x, pos.y - RAGDOLL_CLD_PROBE_UP_MM, pos.z),
        Vec3::new(pos.x, pos.y + RAGDOLL_CLD_PROBE_DOWN_MM, pos.z),
    ) {
        let floor_limit_y = cld_hit.point.y - radius;
        if pos.y > floor_limit_y + 1.0e-3
            && (pos.y - cld_hit.point.y).abs() <= RAGDOLL_MAX_CLD_BVH_DELTA_MM + radius
        {
            pos.y = floor_limit_y;
            normal_acc += Vec3::NEG_Y;
            hit_any = true;
        }
    }

    let out_n = hit_any.then(|| normal_acc.normalize_or_zero());
    (pos, out_n)
}

/// Converts a row-major `[[f32; 4]; 4]` matrix (`sh2-assets` convention) into a `glam::Mat4`.
#[inline]
pub(in super::super) fn row_major_to_mat4(m: &[[f32; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(m).transpose()
}

/// Converts a `glam::Mat4` back into the row-major `[[f32; 4]; 4]` convention used by `sh2-assets`.
#[inline]
pub(super) fn mat4_to_row_major(m: Mat4) -> [[f32; 4]; 4] {
    m.transpose().to_cols_array_2d()
}
