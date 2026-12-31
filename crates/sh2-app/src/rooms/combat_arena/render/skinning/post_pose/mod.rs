//! Presentation-only post-writeback enemy pose modifiers (`SH2-517`..`SH2-520`).
//!
//! # Mandatory Ordering (`AGENTS.md` §3.4 & `docs/13` §2.4)
//! Every function here executes **strictly AFTER** `evaluate_enemy_skinning` writes unmodified
//! deterministic pose matrices into `EnemyActor::world_bone_matrices` (`actors.rs:352-358`). Only
//! renderer-facing `SkinnedEnemyDraw::{skin_matrices, world_bone_matrices}` are modified.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use sh2_assets::formats::anm::compute_skin_matrices_with_inv_into;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::EnemyHitSnapshot;
use sh2_core::collision::CollisionWorld;
use sh2_core::events::stageparts::MapPartVisibilityFilter;
use sh2_core::presentation::{
    CorpseSettleCache, HitReactSystem, RagdollSystem, StaticMapContactBvh,
};
use sh2_core::{is_enemy_foot_ik_active, FootIkRigSpec, FootIkSolver};

use super::actors::SkinnedEnemyDraw;

/// Immutable snapshot of enemy gameplay state gating presentation-only post-pose modifiers.
#[derive(Debug, Clone, Copy)]
pub(super) struct EnemyPostPoseGate {
    pub enemy_id: u32,
    pub species: EnemySpecies,
    pub is_dead: bool,
    pub is_downed: bool,
    pub is_grappling: bool,
    pub is_crawling: bool,
    pub cutscene_active: bool,
    pub anim_clip_finished_or_static: bool,
    pub last_hit_snapshot: Option<EnemyHitSnapshot>,
}

/// Uploads a modified presentation-only `pose_scratch` into renderer-facing `slot` buffers
/// without ever writing back into `EnemyActor::world_bone_matrices`.
fn upload_pose_to_slot(
    world_mat: [[f32; 4]; 4],
    inv_initial_matrices: &[[[f32; 4]; 4]],
    pose_scratch: &[[[f32; 4]; 4]],
    skin_scratch: &mut Vec<[[f32; 4]; 4]>,
    slot: &mut SkinnedEnemyDraw,
) {
    compute_skin_matrices_with_inv_into(pose_scratch, inv_initial_matrices, skin_scratch);
    slot.skin_matrices.clear();
    for m_skin in skin_scratch.iter() {
        let mut combined = [[0.0f32; 4]; 4];
        for r in 0..4 {
            for col in 0..4 {
                combined[r][col] = world_mat[r][0] * m_skin[0][col]
                    + world_mat[r][1] * m_skin[1][col]
                    + world_mat[r][2] * m_skin[2][col]
                    + world_mat[r][3] * m_skin[3][col];
            }
        }
        slot.skin_matrices.push(combined);
    }

    let world_col = glam::Mat4::from_cols_array_2d(&world_mat).transpose();
    slot.world_bone_matrices.clear();
    slot.world_bone_matrices.reserve(pose_scratch.len());
    for local_row in pose_scratch.iter() {
        let local_col = glam::Mat4::from_cols_array_2d(local_row).transpose();
        slot.world_bone_matrices
            .push((world_col * local_col).to_cols_array_2d());
    }
}

/// Applies Phase 1/2/3 presentation-only post-writeback modifiers (`SH2-517` upright biped Foot IK,
/// `SH2-518` 3-point corpse settling, `SH2-519` damped hit-reaction springs, and `SH2-520` opt-in
/// XPBD ragdoll settling). Strictly leaves `EnemyActor::world_bone_matrices` untouched and
/// skips/evicts during cutscenes.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_enemy_post_pose_modifiers(
    enable_foot_ik: bool,
    enable_hit_react: bool,
    enable_corpse_ragdoll: bool,
    low_ram_mode: bool,
    gate: EnemyPostPoseGate,
    world_mat: [[f32; 4]; 4],
    post_pose_dt: f32,
    collision_world: &CollisionWorld,
    static_bvh: Option<&StaticMapContactBvh>,
    vis_filter: Option<&MapPartVisibilityFilter>,
    parents: &[u8],
    inv_initial_matrices: &[[[f32; 4]; 4]],
    base_pose_local: &[[[f32; 4]; 4]],
    pose_scratch: &mut Vec<[[f32; 4]; 4]>,
    skin_scratch: &mut Vec<[[f32; 4]; 4]>,
    foot_ik_solvers: &mut HashMap<u32, FootIkSolver>,
    corpse_settle_cache: &mut CorpseSettleCache,
    hit_react_system: &mut HitReactSystem,
    ragdoll_system: &mut RagdollSystem,
    slot: &mut SkinnedEnemyDraw,
) {
    if !enable_foot_ik && !enable_hit_react && !enable_corpse_ragdoll {
        return;
    }
    if gate.cutscene_active {
        foot_ik_solvers.remove(&gate.enemy_id);
        corpse_settle_cache.remove(gate.enemy_id);
        if enable_hit_react {
            hit_react_system.suppress_during_cutscene(gate.enemy_id, gate.last_hit_snapshot);
        } else {
            hit_react_system.remove(gate.enemy_id);
        }
        ragdoll_system.remove(gate.enemy_id);
        return;
    }

    if gate.is_dead {
        foot_ik_solvers.remove(&gate.enemy_id);
        hit_react_system.remove(gate.enemy_id);
        pose_scratch.clear();
        pose_scratch.extend_from_slice(base_pose_local);
        // Opt-in M5 XPBD ragdoll supersedes M3 3-point corpse settle for eligible dead bipeds.
        if enable_corpse_ragdoll
            && ragdoll_system.apply_if_eligible(
                enable_corpse_ragdoll,
                low_ram_mode,
                gate.cutscene_active,
                gate.enemy_id,
                gate.species,
                gate.is_dead,
                gate.is_downed,
                gate.anim_clip_finished_or_static,
                collision_world,
                static_bvh,
                vis_filter,
                parents,
                world_mat,
                slot.pos,
                slot.yaw,
                post_pose_dt,
                pose_scratch,
            )
        {
            corpse_settle_cache.remove(gate.enemy_id);
            upload_pose_to_slot(
                world_mat,
                inv_initial_matrices,
                pose_scratch,
                skin_scratch,
                slot,
            );
            return;
        }
        ragdoll_system.remove(gate.enemy_id);
        if !enable_foot_ik {
            return;
        }
        let modified = corpse_settle_cache.apply_if_eligible(
            enable_foot_ik,
            gate.enemy_id,
            gate.species,
            gate.is_dead,
            gate.is_downed,
            gate.anim_clip_finished_or_static,
            collision_world,
            static_bvh,
            vis_filter,
            slot.pos,
            slot.yaw,
            post_pose_dt,
            pose_scratch,
        );
        if modified {
            upload_pose_to_slot(
                world_mat,
                inv_initial_matrices,
                pose_scratch,
                skin_scratch,
                slot,
            );
        }
        return;
    }

    corpse_settle_cache.remove(gate.enemy_id);
    ragdoll_system.remove(gate.enemy_id);
    let mut modified = false;
    pose_scratch.clear();
    pose_scratch.extend_from_slice(base_pose_local);

    if is_enemy_foot_ik_active(
        enable_foot_ik,
        gate.species,
        gate.is_dead,
        gate.is_downed,
        gate.is_grappling,
        gate.is_crawling,
    ) {
        if let Some(rig) = FootIkRigSpec::for_enemy_species(gate.species) {
            let solver = foot_ik_solvers
                .entry(gate.enemy_id)
                .or_insert_with(|| FootIkSolver::with_rig(rig));
            solver.solve_into_world_with_bvh(
                collision_world,
                static_bvh,
                vis_filter,
                slot.pos,
                slot.yaw,
                post_pose_dt,
                parents,
                pose_scratch,
            );
            modified = true;
        }
    } else if enable_foot_ik {
        foot_ik_solvers.remove(&gate.enemy_id);
    }

    if enable_hit_react
        && hit_react_system.apply_if_eligible(
            enable_hit_react,
            gate.enemy_id,
            gate.species,
            gate.is_dead,
            gate.cutscene_active,
            gate.last_hit_snapshot,
            slot.yaw,
            post_pose_dt,
            parents,
            pose_scratch,
        )
    {
        modified = true;
    }

    if modified {
        upload_pose_to_slot(
            world_mat,
            inv_initial_matrices,
            pose_scratch,
            skin_scratch,
            slot,
        );
    }
}
