//! Presentation-only post-writeback enemy pose modifiers (`SH2-517`..`SH2-520`).
//!
//! # Mandatory Ordering (`AGENTS.md` §3.4 & `docs/13` §2.4)
//! Every function here executes **strictly AFTER** `evaluate_enemy_skinning` writes unmodified
//! deterministic pose matrices into `EnemyActor::world_bone_matrices` (`actors.rs:274`). Only
//! renderer-facing `SkinnedEnemyDraw::{skin_matrices, world_bone_matrices}` are modified.

use std::collections::HashMap;

use sh2_assets::formats::anm::compute_skin_matrices_with_inv_into;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::collision::CollisionWorld;
use sh2_core::events::stageparts::MapPartVisibilityFilter;
use sh2_core::presentation::{CorpseSettleCache, StaticMapContactBvh};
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

/// Applies Phase 1 presentation-only post-writeback modifiers (`SH2-517` upright biped Foot IK
/// and `SH2-518` 3-point corpse ground-normal & height settling). Strictly leaves
/// `EnemyActor::world_bone_matrices` untouched and skips/evicts during cutscenes.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_enemy_post_pose_modifiers(
    enabled: bool,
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
    slot: &mut SkinnedEnemyDraw,
) {
    if !enabled {
        return;
    }
    if gate.cutscene_active {
        foot_ik_solvers.remove(&gate.enemy_id);
        corpse_settle_cache.remove(gate.enemy_id);
        return;
    }

    if gate.is_dead {
        foot_ik_solvers.remove(&gate.enemy_id);
        pose_scratch.clear();
        pose_scratch.extend_from_slice(base_pose_local);
        let modified = corpse_settle_cache.apply_if_eligible(
            enabled,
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
    if !is_enemy_foot_ik_active(
        enabled,
        gate.species,
        gate.is_dead,
        gate.is_downed,
        gate.is_grappling,
        gate.is_crawling,
    ) {
        foot_ik_solvers.remove(&gate.enemy_id);
        return;
    }
    let Some(rig) = FootIkRigSpec::for_enemy_species(gate.species) else {
        return;
    };

    pose_scratch.clear();
    pose_scratch.extend_from_slice(base_pose_local);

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

    upload_pose_to_slot(
        world_mat,
        inv_initial_matrices,
        pose_scratch,
        skin_scratch,
        slot,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::cld::FloorTriangle;

    #[test]
    fn post_writeback_leaves_actor_bones_untouched_and_evicts_on_ineligible_states() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
        let nse_path = root.join("data/chr/nse/nse.mdl");
        if !nse_path.exists() {
            return;
        }
        let mdl = sh2_assets::formats::mdls::parse_mdl(&std::fs::read(nse_path).unwrap()).unwrap();
        let base_pose = mdl.initial_matrices.clone();
        let actor_bones_before = base_pose.clone();

        let mut world = CollisionWorld::default();
        world.floors.push(FloorTriangle::new(
            [
                [-300.0, -100.0, -300.0],
                [0.0, -100.0, -300.0],
                [0.0, -100.0, 300.0],
            ],
            0,
        ));
        world.floors.push(FloorTriangle::new(
            [
                [-300.0, -100.0, -300.0],
                [0.0, -100.0, 300.0],
                [-300.0, -100.0, 300.0],
            ],
            0,
        ));

        let world_mat = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut slot = SkinnedEnemyDraw {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            pos: glam::Vec3::ZERO,
            yaw: 0.0,
            skin_matrices: Vec::new(),
            world_bone_matrices: base_pose
                .iter()
                .map(|m| {
                    glam::Mat4::from_cols_array_2d(m)
                        .transpose()
                        .to_cols_array_2d()
                })
                .collect(),
        };
        let slot_before = slot.world_bone_matrices.clone();
        let mut pose_scratch = Vec::new();
        let mut skin_scratch = Vec::new();
        let mut solvers = HashMap::new();
        let mut corpses = CorpseSettleCache::new();

        apply_enemy_post_pose_modifiers(
            true,
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: false,
                is_downed: false,
                is_grappling: false,
                is_crawling: false,
                cutscene_active: false,
                anim_clip_finished_or_static: false,
            },
            world_mat,
            1.0,
            &world,
            None,
            None,
            &mdl.parents,
            &mdl.inv_initial_matrices,
            &base_pose,
            &mut pose_scratch,
            &mut skin_scratch,
            &mut solvers,
            &mut corpses,
            &mut slot,
        );
        assert!(solvers.contains_key(&42));
        assert_eq!(
            base_pose, actor_bones_before,
            "actor pose must stay unmodified"
        );
        assert_ne!(
            slot.world_bone_matrices[FootIkRigSpec::NSE.left.ankle],
            slot_before[FootIkRigSpec::NSE.left.ankle],
            "renderer slot must receive Foot IK adjustment"
        );

        // Down, grapple, non-upright (`Fall`/`Fall2`/`Event`), and cutscene all evict solver.
        for bad_gate in [
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: false,
                is_downed: true,
                is_grappling: false,
                is_crawling: false,
                cutscene_active: false,
                anim_clip_finished_or_static: true,
            },
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: false,
                is_downed: false,
                is_grappling: true,
                is_crawling: false,
                cutscene_active: false,
                anim_clip_finished_or_static: false,
            },
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Mannequin,
                is_dead: false,
                is_downed: false,
                is_grappling: false,
                is_crawling: true,
                cutscene_active: false,
                anim_clip_finished_or_static: false,
            },
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: false,
                is_downed: false,
                is_grappling: false,
                is_crawling: false,
                cutscene_active: true,
                anim_clip_finished_or_static: false,
            },
        ] {
            solvers.insert(42, FootIkSolver::with_rig(FootIkRigSpec::NSE));
            let mut unchanged_slot = SkinnedEnemyDraw {
                enemy_id: 42,
                species: bad_gate.species,
                pos: glam::Vec3::ZERO,
                yaw: 0.0,
                skin_matrices: Vec::new(),
                world_bone_matrices: slot_before.clone(),
            };
            apply_enemy_post_pose_modifiers(
                true,
                bad_gate,
                world_mat,
                1.0,
                &world,
                None,
                None,
                &mdl.parents,
                &mdl.inv_initial_matrices,
                &base_pose,
                &mut pose_scratch,
                &mut skin_scratch,
                &mut solvers,
                &mut corpses,
                &mut unchanged_slot,
            );
            assert!(!solvers.contains_key(&42));
            assert_eq!(unchanged_slot.world_bone_matrices, slot_before);
        }

        // Dead static pose evicts Foot IK solver and populates corpse settle cache without touching actor pose.
        solvers.insert(42, FootIkSolver::with_rig(FootIkRigSpec::NSE));
        let mut dead_slot = SkinnedEnemyDraw {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            pos: glam::Vec3::ZERO,
            yaw: 0.0,
            skin_matrices: Vec::new(),
            world_bone_matrices: slot_before.clone(),
        };
        apply_enemy_post_pose_modifiers(
            true,
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: true,
                is_downed: false,
                is_grappling: false,
                is_crawling: false,
                cutscene_active: false,
                anim_clip_finished_or_static: true,
            },
            world_mat,
            1.0 / 60.0,
            &world,
            None,
            None,
            &mdl.parents,
            &mdl.inv_initial_matrices,
            &base_pose,
            &mut pose_scratch,
            &mut skin_scratch,
            &mut solvers,
            &mut corpses,
            &mut dead_slot,
        );
        assert!(!solvers.contains_key(&42));
        assert!(corpses.get(42).is_some());
        assert_eq!(base_pose, actor_bones_before);
    }
}
