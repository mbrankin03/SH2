//! Clean-room XPBD particle/constraint solver and pose reconstruction (`SH2-520`, `docs/13` §5.3).
//!
//! Operates strictly in SH2 world space (`mm`, `+Y` down) using `glam = "0.29"` only:
//! - Synthetic zero-length `b00 ↔ b01` split-root weld (`d_rest = 0.0`, `α = 0.0`).
//! - Structural distance constraints, swing-cone limits, and `0°..135°` knee/elbow hinges.
//! - Sphere-vs-[`StaticMapContactBvh`] pushout respecting [`MapPartVisibilityFilter`], plus a
//!   coarse `.cld` safety floor clamp so limbs never tunnel below single-sided `.map` backsides.

use glam::{Mat4, Quat, Vec3};

use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::contact_bvh::ContactHit;
use crate::presentation::StaticMapContactBvh;

use super::types::{
    RagdollInstance, RagdollRigSpec, RagdollState, RAGDOLL_CLD_PROBE_DOWN_MM,
    RAGDOLL_CLD_PROBE_UP_MM, RAGDOLL_GRAVITY_MM_S2, RAGDOLL_GROUND_FRICTION_KEEP,
    RAGDOLL_HARD_SLEEP_SECS, RAGDOLL_MAX_CLD_BVH_DELTA_MM, RAGDOLL_MAX_PARTICLES,
    RAGDOLL_MAX_SPEED_MM_S, RAGDOLL_SLEEP_SPEED_EPS_MM_S, RAGDOLL_SLEEP_TICKS, RAGDOLL_SUBSTEPS,
};

/// Converts a row-major `[[f32; 4]; 4]` matrix (`sh2-assets` convention) into a `glam::Mat4`.
#[inline]
pub(super) fn row_major_to_mat4(m: &[[f32; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(m).transpose()
}

/// Converts a `glam::Mat4` back into the row-major `[[f32; 4]; 4]` convention used by `sh2-assets`.
#[inline]
pub(super) fn mat4_to_row_major(m: Mat4) -> [[f32; 4]; 4] {
    m.transpose().to_cols_array_2d()
}

/// Initializes a [`RagdollInstance`] from the unmodified deterministic `DEAD` pose (`0`-frame pop).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub(super) fn init_instance_from_pose(
    rig: &RagdollRigSpec,
    parents: &[u8],
    base_pose_local: &[[[f32; 4]; 4]],
    world_mat: Mat4,
    actor_pos: Vec3,
    actor_yaw: f32,
    filter_fp: u64,
    activation_order: u64,
) -> RagdollInstance {
    let bone_count = base_pose_local.len();
    let particle_count = rig.particles.len();
    let mut world_bones = Vec::with_capacity(bone_count);
    let mut initial_bone_quats = Vec::with_capacity(bone_count);
    let mut initial_bone_rel_mats = Vec::with_capacity(bone_count);
    for local_row in base_pose_local {
        let wm = world_mat * row_major_to_mat4(local_row);
        world_bones.push(wm);
        let (_, q, _) = wm.to_scale_rotation_translation();
        initial_bone_quats.push(q.normalize());
    }
    for i in 0..bone_count {
        let p = parents.get(i).copied().unwrap_or(255);
        let rel = if (p as usize) < bone_count {
            world_bones[p as usize].inverse() * world_bones[i]
        } else {
            world_bones[i]
        };
        initial_bone_rel_mats.push(rel);
    }

    let mut positions = [Vec3::ZERO; RAGDOLL_MAX_PARTICLES];
    let mut rest_lengths = [0.0f32; RAGDOLL_MAX_PARTICLES];
    let mut rest_parent_dirs = [Vec3::NEG_Y; RAGDOLL_MAX_PARTICLES];
    let mut bone_to_particle = vec![255u8; bone_count];
    for (pi, pspec) in rig.particles.iter().enumerate() {
        let b = usize::from(pspec.bone);
        positions[pi] = world_bones[b].w_axis.truncate();
        bone_to_particle[b] = pi as u8;
    }
    // Enforce exact coincident spawn on the synthetic split-root weld (`b00 ↔ b01`).
    let weld_pos = 0.5
        * (positions[usize::from(rig.root_weld.lower_particle)]
            + positions[usize::from(rig.root_weld.upper_particle)]);
    positions[usize::from(rig.root_weld.lower_particle)] = weld_pos;
    positions[usize::from(rig.root_weld.upper_particle)] = weld_pos;

    let mut orient_child_particle = [255u8; RAGDOLL_MAX_PARTICLES];
    let mut rest_orient_dirs = [Vec3::NEG_Y; RAGDOLL_MAX_PARTICLES];
    for (pi, pspec) in rig.particles.iter().enumerate() {
        let pp = pspec.parent_particle;
        if pp != 255 {
            let delta = positions[pi] - positions[usize::from(pp)];
            let len = delta.length();
            rest_lengths[pi] = if pi == usize::from(rig.root_weld.upper_particle)
                && pp == rig.root_weld.lower_particle
            {
                0.0
            } else {
                len
            };
            if len > 1e-4 {
                rest_parent_dirs[pi] = delta / len;
            }
            if orient_child_particle[usize::from(pp)] == 255
                && !(pi == usize::from(rig.root_weld.upper_particle)
                    && pp == rig.root_weld.lower_particle)
                && len > 1e-3
            {
                orient_child_particle[usize::from(pp)] = pi as u8;
                rest_orient_dirs[usize::from(pp)] = delta / len;
            }
        }
    }

    RagdollInstance {
        state: RagdollState::Active,
        activation_order,
        positions,
        prev_positions: positions,
        velocities: [Vec3::ZERO; RAGDOLL_MAX_PARTICLES],
        rest_lengths,
        rest_parent_dirs,
        initial_bone_quats,
        initial_bone_rel_mats,
        orient_child_particle,
        rest_orient_dirs,
        bone_to_particle,
        particle_count,
        elapsed_secs: 0.0,
        low_vel_ticks: 0,
        substep_count: 0,
        filter_fingerprint: filter_fp,
        actor_pos_mm: actor_pos.to_array(),
        actor_yaw,
        cached_pose_local: base_pose_local.to_vec(),
        max_weld_error_mm: 0.0,
        last_max_speed_mm_s: 0.0,
    }
}

/// Projects two particles to satisfy exact rest distance `d_rest` (zero-compliance XPBD).
#[inline]
fn solve_distance_pair(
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

/// Clamps segment `(parent -> child)` inside a swing cone around `ref_dir` (`max_swing_rad`).
#[inline]
fn solve_swing_cone(
    positions: &mut [Vec3; RAGDOLL_MAX_PARTICLES],
    rig: &RagdollRigSpec,
    cone: &super::types::RagdollConeSpec,
    rest_len: f32,
    ref_dir: Vec3,
) {
    let parent = usize::from(cone.parent);
    let child = usize::from(cone.child);
    let inv_mp = rig.particles[parent].inv_mass;
    let inv_mc = rig.particles[child].inv_mass;
    let max_swing_rad = cone.max_swing_rad;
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
    let min_cos = max_swing_rad.cos();
    if cos_ang >= min_cos {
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

/// Enforces anatomical flexion angle `[0°, max_bend_rad]` via chord-length XPBD between
/// `proximal` and `distal` (law of cosines, immune to left/right mirroring sign flips).
#[inline]
fn solve_hinge_limit(
    positions: &mut [Vec3; RAGDOLL_MAX_PARTICLES],
    rig: &RagdollRigSpec,
    hinge: &super::types::RagdollHingeSpec,
    rest_lengths: &[f32; RAGDOLL_MAX_PARTICLES],
) {
    let proximal = usize::from(hinge.proximal);
    let joint = usize::from(hinge.joint);
    let distal = usize::from(hinge.distal);
    let inv_mp = rig.particles[proximal].inv_mass;
    let inv_md = rig.particles[distal].inv_mass;
    let l1 = rest_lengths[joint];
    let l2 = rest_lengths[distal];
    let max_bend_rad = hinge.max_bend_rad;
    if l1 <= 1e-3 || l2 <= 1e-3 {
        return;
    }
    let interior_min = std::f32::consts::PI - max_bend_rad;
    let min_chord_sq = (l1 * l1 + l2 * l2 - 2.0 * l1 * l2 * interior_min.cos()).max(0.0);
    let delta = positions[distal] - positions[proximal];
    let dist_sq = delta.length_squared();
    if dist_sq >= min_chord_sq {
        return;
    }
    let min_chord = min_chord_sq.sqrt();
    let dist = dist_sq.sqrt();
    let dir = if dist > 1e-4 {
        delta / dist
    } else {
        ((positions[joint] - positions[proximal]).normalize_or_zero() + Vec3::X).normalize_or_zero()
    };
    let w_sum = inv_mp + inv_md;
    if w_sum <= 1e-8 {
        return;
    }
    let corr = dir * ((min_chord - dist) / w_sum);
    positions[proximal] -= corr * inv_mp;
    positions[distal] += corr * inv_md;
}

/// Steps one `Active` ragdoll forward by `dt_secs` (clamped to `1/60 s`) using 4 XPBD substeps.
pub(super) fn step_instance(
    inst: &mut RagdollInstance,
    rig: &RagdollRigSpec,
    dt_secs: f32,
    cld_world: &CollisionWorld,
    bvh: Option<&StaticMapContactBvh>,
    vis_filter: Option<&MapPartVisibilityFilter>,
    contacts_scratch: &mut Vec<ContactHit>,
) {
    if inst.state != RagdollState::Active {
        return;
    }
    let dt = dt_secs.clamp(0.0, 1.0 / 60.0);
    if dt <= 1e-6 {
        return;
    }
    let h = dt / (RAGDOLL_SUBSTEPS as f32);
    let gravity = Vec3::new(0.0, RAGDOLL_GRAVITY_MM_S2, 0.0);
    let count = inst.particle_count;
    let weld_lo = usize::from(rig.root_weld.lower_particle);
    let weld_hi = usize::from(rig.root_weld.upper_particle);

    let mut grounded = [false; RAGDOLL_MAX_PARTICLES];
    let mut contact_normals = [Vec3::ZERO; RAGDOLL_MAX_PARTICLES];
    for _ in 0..RAGDOLL_SUBSTEPS {
        grounded[..count].fill(false);
        contact_normals[..count].fill(Vec3::ZERO);
        for i in 0..count {
            inst.prev_positions[i] = inst.positions[i];
            inst.velocities[i] = (inst.velocities[i] + gravity * h) * rig.vel_damping_per_substep;
            inst.positions[i] += inst.velocities[i] * h;
        }

        // 1. Structural distance + synthetic split-root zero-length weld (`b00 ↔ b01`).
        for i in 0..count {
            let pspec = rig.particles[i];
            if pspec.parent_particle == 255 {
                continue;
            }
            let pp = usize::from(pspec.parent_particle);
            solve_distance_pair(
                &mut inst.positions,
                pp,
                i,
                rig.particles[pp].inv_mass,
                pspec.inv_mass,
                inst.rest_lengths[i],
            );
        }

        // 2. Swing cones rotated into the parent's current anatomical frame (zero-pop at init
        //    even for perpendicular hips/shoulders where `rest_child != rest_parent`).
        for cone in rig.cones {
            let parent = usize::from(cone.parent);
            let child = usize::from(cone.child);
            let ref_dir = if cone.ref_parent == 255 {
                inst.rest_parent_dirs[child]
            } else {
                let u0 = inst.rest_parent_dirs[parent];
                let u = (inst.positions[parent] - inst.positions[usize::from(cone.ref_parent)])
                    .normalize_or_zero();
                let v0 = inst.rest_parent_dirs[child];
                if u0.length_squared() > 0.5
                    && u.length_squared() > 0.5
                    && v0.length_squared() > 0.5
                {
                    (Quat::from_rotation_arc(u0, u) * v0).normalize_or_zero()
                } else {
                    v0
                }
            };
            solve_swing_cone(
                &mut inst.positions,
                rig,
                cone,
                inst.rest_lengths[child],
                ref_dir,
            );
        }

        // 3. Knee & elbow flexion hinges (`0°..135°`).
        for hinge in rig.hinges {
            solve_hinge_limit(&mut inst.positions, rig, hinge, &inst.rest_lengths);
        }

        // 4. StaticMapContactBvh sphere pushout (respecting MapPartVisibilityFilter) + .cld clamp.
        for i in 0..count {
            let radius = rig.particles[i].radius_mm;
            let mut p = inst.positions[i];
            if let Some(map_bvh) = bvh {
                contacts_scratch.clear();
                map_bvh.query_sphere_pushout(p, radius, vis_filter, contacts_scratch);
                for hit in contacts_scratch.iter() {
                    if hit.distance > 0.0 && hit.normal.is_finite() {
                        p += hit.normal * hit.distance;
                        contact_normals[i] += hit.normal;
                        grounded[i] = true;
                    }
                }
            }
            if let Some(cld_hit) = cld_world.check_hit_eyes_only_floor(
                Vec3::new(p.x, p.y - RAGDOLL_CLD_PROBE_UP_MM, p.z),
                Vec3::new(p.x, p.y + RAGDOLL_CLD_PROBE_DOWN_MM, p.z),
            ) {
                let floor_limit_y = cld_hit.point.y - radius;
                if p.y > floor_limit_y + 1.0e-3
                    && (p.y - cld_hit.point.y).abs() <= RAGDOLL_MAX_CLD_BVH_DELTA_MM + radius
                {
                    p.y = floor_limit_y;
                    contact_normals[i] += Vec3::NEG_Y;
                    grounded[i] = true;
                }
            }
            inst.positions[i] = p;
        }

        // Re-lock split roots after contact resolution so weld separation stays ~0 mm.
        solve_distance_pair(
            &mut inst.positions,
            weld_lo,
            weld_hi,
            rig.particles[weld_lo].inv_mass,
            rig.particles[weld_hi].inv_mass,
            0.0,
        );
        let weld_err = inst.positions[weld_lo].distance(inst.positions[weld_hi]);
        inst.max_weld_error_mm = inst.max_weld_error_mm.max(weld_err);

        for i in 0..count {
            let mut v = (inst.positions[i] - inst.prev_positions[i]) / h;
            if grounded[i] {
                let cn = contact_normals[i].normalize_or_zero();
                if cn.length_squared() > 0.5 {
                    // Kill depenetration bounce velocity injected by sphere-vs-BVH pushout.
                    let vn = v.dot(cn);
                    if vn > 0.0 {
                        v -= cn * vn;
                    }
                }
                v.x *= RAGDOLL_GROUND_FRICTION_KEEP;
                v.z *= RAGDOLL_GROUND_FRICTION_KEEP;
                if v.y > 0.0 {
                    v.y = 0.0;
                }
            }
            let speed_sq = v.length_squared();
            if speed_sq > RAGDOLL_MAX_SPEED_MM_S * RAGDOLL_MAX_SPEED_MM_S {
                v *= RAGDOLL_MAX_SPEED_MM_S / speed_sq.sqrt();
            }
            inst.velocities[i] = v;
        }
        inst.substep_count += 1;
    }

    let max_speed = inst.velocities[..count]
        .iter()
        .map(|v| v.length())
        .fold(0.0f32, f32::max);
    inst.last_max_speed_mm_s = max_speed;
    inst.elapsed_secs += dt;
    if max_speed < RAGDOLL_SLEEP_SPEED_EPS_MM_S {
        inst.low_vel_ticks = inst.low_vel_ticks.saturating_add(1);
    } else {
        inst.low_vel_ticks = 0;
    }
    if inst.low_vel_ticks >= RAGDOLL_SLEEP_TICKS || inst.elapsed_secs >= RAGDOLL_HARD_SLEEP_SECS {
        inst.state = RagdollState::Sleeping;
        inst.velocities[..count].fill(Vec3::ZERO);
    }
}

/// Reconstructs model-local row-major pose matrices from simulated particle world positions.
/// Non-particle child bones (straightjacket sleeves, nurse pipe socket `b24`, fingers) rigidly
/// follow their nearest reconstructed ancestor so accessories never detach.
pub(super) fn reconstruct_local_pose_into(
    inst: &mut RagdollInstance,
    rig: &RagdollRigSpec,
    parents: &[u8],
    world_mat: Mat4,
    out_pose_local: &mut Vec<[[f32; 4]; 4]>,
) {
    let bone_count = inst.initial_bone_quats.len();
    let inv_world = world_mat.inverse();
    let mut world_bones = vec![Mat4::IDENTITY; bone_count];

    for b in 0..bone_count {
        let pi = inst.bone_to_particle[b];
        if pi != 255 {
            let p_idx = usize::from(pi);
            let child_pi = inst.orient_child_particle[p_idx];
            let q = if child_pi != 255 {
                let cur_dir = (inst.positions[usize::from(child_pi)] - inst.positions[p_idx])
                    .normalize_or_zero();
                let rest_dir = inst.rest_orient_dirs[p_idx];
                if cur_dir.length_squared() > 0.5 && rest_dir.length_squared() > 0.5 {
                    Quat::from_rotation_arc(rest_dir, cur_dir) * inst.initial_bone_quats[b]
                } else {
                    inst.initial_bone_quats[b]
                }
            } else {
                let pp = rig.particles[p_idx].parent_particle;
                if pp != 255 {
                    let cur_dir = (inst.positions[p_idx] - inst.positions[usize::from(pp)])
                        .normalize_or_zero();
                    let rest_dir = inst.rest_parent_dirs[p_idx];
                    if cur_dir.length_squared() > 0.5 && rest_dir.length_squared() > 0.5 {
                        Quat::from_rotation_arc(rest_dir, cur_dir) * inst.initial_bone_quats[b]
                    } else {
                        inst.initial_bone_quats[b]
                    }
                } else {
                    inst.initial_bone_quats[b]
                }
            };
            world_bones[b] = Mat4::from_rotation_translation(q.normalize(), inst.positions[p_idx]);
        } else {
            let p = parents.get(b).copied().unwrap_or(255);
            if (p as usize) < b {
                world_bones[b] = world_bones[p as usize] * inst.initial_bone_rel_mats[b];
            } else {
                world_bones[b] = inst.initial_bone_rel_mats[b];
            }
        }
    }

    inst.cached_pose_local.clear();
    inst.cached_pose_local.reserve(bone_count);
    for wm in &world_bones {
        inst.cached_pose_local
            .push(mat4_to_row_major(inv_world * *wm));
    }
    out_pose_local.clear();
    out_pose_local.extend_from_slice(&inst.cached_pose_local);
}
