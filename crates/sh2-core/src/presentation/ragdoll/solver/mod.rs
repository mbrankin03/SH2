//! Clean-room fixed-timestep XPBD ragdoll solver and pose reconstruction (`SH2-520`).

mod constraints;

pub(super) use constraints::row_major_to_mat4;

use glam::{Mat3, Mat4, Quat, Vec3};

use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::contact_bvh::ContactHit;
use crate::presentation::StaticMapContactBvh;

use super::types::{
    RagdollInstance, RagdollRigSpec, RagdollState, RAGDOLL_FIXED_DT_SECS, RAGDOLL_GRAVITY_MM_S2,
    RAGDOLL_GROUND_FRICTION_KEEP, RAGDOLL_HARD_SLEEP_SECS, RAGDOLL_MAX_PARTICLES,
    RAGDOLL_MAX_SPEED_MM_S, RAGDOLL_MAX_STEPS_PER_FRAME, RAGDOLL_SLEEP_SPEED_EPS_MM_S,
    RAGDOLL_SLEEP_TICKS, RAGDOLL_SUBSTEPS,
};
use constraints::{
    build_orthonormal_basis, mat4_to_row_major, resolve_particle_contact, solve_distance_pair,
    solve_hinge_limit, solve_swing_cone, solve_waist_weld_cone,
};

/// Initializes a [`RagdollInstance`] from the unmodified deterministic `DEAD` pose (`0`-frame pop).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub(super) fn init_instance_from_pose(
    rig: &RagdollRigSpec,
    parents: &[u8],
    base_pose_local: &[[[f32; 4]; 4]],
    world_mat: Mat4,
    actor_pos: Vec3,
    actor_yaw: f32,
    filter_fp: u64,
    had_bvh: bool,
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
    let weld_lo = usize::from(rig.root_weld.lower_particle);
    let weld_hi = usize::from(rig.root_weld.upper_particle);
    let weld_pos = 0.5 * (positions[weld_lo] + positions[weld_hi]);
    positions[weld_lo] = weld_pos;
    positions[weld_hi] = weld_pos;

    let mut orient_child_particle = [255u8; RAGDOLL_MAX_PARTICLES];
    let mut orient_sec_child_particle = [255u8; RAGDOLL_MAX_PARTICLES];
    let mut rest_orient_dirs = [Vec3::NEG_Y; RAGDOLL_MAX_PARTICLES];
    let mut rest_orient_sec_dirs = [Vec3::X; RAGDOLL_MAX_PARTICLES];
    for (pi, pspec) in rig.particles.iter().enumerate() {
        let pp = pspec.parent_particle;
        if pp == 255 {
            continue;
        }
        let pp_u = usize::from(pp);
        let delta = positions[pi] - positions[pp_u];
        let len = delta.length();
        let is_weld_edge = pi == weld_hi && pp_u == weld_lo;
        rest_lengths[pi] = if is_weld_edge { 0.0 } else { len };
        if len > 1e-4 {
            let unit = delta / len;
            rest_parent_dirs[pi] = unit;
            if !is_weld_edge {
                if orient_child_particle[pp_u] == 255 {
                    orient_child_particle[pp_u] = pi as u8;
                    rest_orient_dirs[pp_u] = unit;
                } else if orient_sec_child_particle[pp_u] == 255 {
                    orient_sec_child_particle[pp_u] = pi as u8;
                    rest_orient_sec_dirs[pp_u] = unit;
                }
            }
        }
    }

    let spine_idx = usize::from(rig.root_weld.spine_child_particle);
    let spine_dir = (positions[spine_idx] - positions[weld_hi]).normalize_or_zero();
    let rest_waist_local_dir =
        if orient_child_particle[weld_lo] != 255 && orient_sec_child_particle[weld_lo] != 255 {
            build_orthonormal_basis(rest_orient_dirs[weld_lo], rest_orient_sec_dirs[weld_lo])
                .map_or(Vec3::X, |b| (b.transpose() * spine_dir).normalize_or_zero())
        } else {
            Vec3::X
        };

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
        orient_sec_child_particle,
        rest_orient_dirs,
        rest_orient_sec_dirs,
        rest_waist_local_dir,
        bone_to_particle,
        particle_count,
        step_accum_secs: 0.0,
        elapsed_secs: 0.0,
        low_vel_ticks: 0,
        substep_count: 0,
        filter_fingerprint: filter_fp,
        had_bvh,
        actor_pos_mm: actor_pos.to_array(),
        actor_yaw,
        cached_pose_local: base_pose_local.to_vec(),
        max_weld_error_mm: 0.0,
        last_max_speed_mm_s: 0.0,
    }
}

/// Runs one fixed `1/60 s` XPBD tick (`RAGDOLL_SUBSTEPS = 4`, `h = 1/240 s`) with once-per-tick
/// tangential friction and post-contact distance projection.
fn step_fixed_tick(
    inst: &mut RagdollInstance,
    rig: &RagdollRigSpec,
    cld_world: &CollisionWorld,
    bvh: Option<&StaticMapContactBvh>,
    vis_filter: Option<&MapPartVisibilityFilter>,
    contacts_scratch: &mut Vec<ContactHit>,
) {
    let dt = RAGDOLL_FIXED_DT_SECS;
    let h = dt / (RAGDOLL_SUBSTEPS as f32);
    let gravity = Vec3::new(0.0, RAGDOLL_GRAVITY_MM_S2, 0.0);
    let count = inst.particle_count;
    let weld_lo = usize::from(rig.root_weld.lower_particle);
    let weld_hi = usize::from(rig.root_weld.upper_particle);

    let mut tick_grounded = [false; RAGDOLL_MAX_PARTICLES];
    for _ in 0..RAGDOLL_SUBSTEPS {
        let mut sub_normals = [None; RAGDOLL_MAX_PARTICLES];
        for i in 0..count {
            inst.prev_positions[i] = inst.positions[i];
            inst.velocities[i] = (inst.velocities[i] + gravity * h) * rig.vel_damping_per_substep;
            inst.positions[i] += inst.velocities[i] * h;
        }

        // 1. Structural distances + synthetic zero-length split-root weld (`b00 ↔ b01`).
        project_structural_distances(inst, rig);
        // 2. Pelvis-to-spine waist cone (`root_weld.max_swing_rad`) + anatomical swing cones.
        solve_waist_weld_cone(inst, rig);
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
        // 3. Directional knee/elbow hinges (`0°..135°`, zero backward hyperextension).
        for hinge in rig.hinges {
            solve_hinge_limit(&mut inst.positions, rig, hinge, &inst.rest_lengths);
        }
        // 4. Non-additive BVH sphere pushout + `.cld` safety floor clamp.
        for i in 0..count {
            let (new_p, hit_n) = resolve_particle_contact(
                inst.positions[i],
                rig.particles[i].radius_mm,
                cld_world,
                bvh,
                vis_filter,
                contacts_scratch,
            );
            inst.positions[i] = new_p;
            if let Some(n) = hit_n {
                sub_normals[i] = Some(n);
                tick_grounded[i] = true;
            }
        }
        // 5. Post-contact structural distance pass + atomic weld re-lock & contact re-clamp.
        project_structural_distances(inst, rig);
        let weld_mid = 0.5 * (inst.positions[weld_lo] + inst.positions[weld_hi]);
        let weld_r = rig.particles[weld_lo]
            .radius_mm
            .max(rig.particles[weld_hi].radius_mm);
        let (clamped_mid, weld_n) = resolve_particle_contact(
            weld_mid,
            weld_r,
            cld_world,
            bvh,
            vis_filter,
            contacts_scratch,
        );
        inst.positions[weld_lo] = clamped_mid;
        inst.positions[weld_hi] = clamped_mid;
        if let Some(n) = weld_n {
            sub_normals[weld_lo] = Some(n);
            sub_normals[weld_hi] = Some(n);
            tick_grounded[weld_lo] = true;
            tick_grounded[weld_hi] = true;
        }
        let weld_err = inst.positions[weld_lo].distance(inst.positions[weld_hi]);
        inst.max_weld_error_mm = inst.max_weld_error_mm.max(weld_err);

        for i in 0..count {
            let mut v = (inst.positions[i] - inst.prev_positions[i]) / h;
            if let Some(cn) = sub_normals[i] {
                if cn.length_squared() > 0.5 {
                    let vn = v.dot(cn);
                    if vn > 0.0 {
                        v -= cn * vn;
                    }
                }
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

    // Apply tangential Coulomb ground friction ONCE per 60 Hz tick (rate-independent).
    for i in 0..count {
        if tick_grounded[i] {
            inst.velocities[i].x *= RAGDOLL_GROUND_FRICTION_KEEP;
            inst.velocities[i].z *= RAGDOLL_GROUND_FRICTION_KEEP;
        }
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

#[inline]
fn project_structural_distances(inst: &mut RagdollInstance, rig: &RagdollRigSpec) {
    for i in 0..inst.particle_count {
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
}

/// Advances `inst` using a fixed `1/60 s` accumulator (capped at `RAGDOLL_MAX_STEPS_PER_FRAME`)
/// so 30/60/120 Hz render rates produce identical ragdoll dynamics and sleep timing.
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
    if dt_secs <= 1e-6 {
        return;
    }
    inst.step_accum_secs = (inst.step_accum_secs + dt_secs).min(0.1);
    let mut steps = 0usize;
    while inst.step_accum_secs + 1e-6 >= RAGDOLL_FIXED_DT_SECS
        && steps < RAGDOLL_MAX_STEPS_PER_FRAME
        && inst.state == RagdollState::Active
    {
        inst.step_accum_secs = (inst.step_accum_secs - RAGDOLL_FIXED_DT_SECS).max(0.0);
        step_fixed_tick(inst, rig, cld_world, bvh, vis_filter, contacts_scratch);
        steps += 1;
    }
}

/// Reconstructs model-local row-major pose matrices using orthonormal 2-child bases for branching
/// hubs (pelvis, chest) and arc rotation for single-child limbs. Non-particle child bones rigidly
/// follow their parent so straightjacket sleeves and Nurse pipe socket `b24` never detach.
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
            let c1 = inst.orient_child_particle[p_idx];
            let c2 = inst.orient_sec_child_particle[p_idx];
            let q = if c1 != 255 && c2 != 255 {
                let d1 = inst.positions[usize::from(c1)] - inst.positions[p_idx];
                let d2 = inst.positions[usize::from(c2)] - inst.positions[p_idx];
                if let (Some(rest_b), Some(cur_b)) = (
                    build_orthonormal_basis(
                        inst.rest_orient_dirs[p_idx],
                        inst.rest_orient_sec_dirs[p_idx],
                    ),
                    build_orthonormal_basis(d1, d2),
                ) {
                    let delta_m: Mat3 = cur_b * rest_b.transpose();
                    Quat::from_mat3(&delta_m) * inst.initial_bone_quats[b]
                } else {
                    inst.initial_bone_quats[b]
                }
            } else if c1 != 255 {
                let cur_dir =
                    (inst.positions[usize::from(c1)] - inst.positions[p_idx]).normalize_or_zero();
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
            debug_assert!(
                p == 255 || (p as usize) < b,
                "bone b{b:02} parent b{p:02} violates topological order"
            );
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
