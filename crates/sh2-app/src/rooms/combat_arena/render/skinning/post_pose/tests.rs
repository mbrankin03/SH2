use super::*;
use sh2_assets::formats::cld::FloorTriangle;

fn make_slot(base_pose: &[[[f32; 4]; 4]], species: EnemySpecies) -> SkinnedEnemyDraw {
    SkinnedEnemyDraw {
        enemy_id: 42,
        species,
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
    }
}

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
    let mut slot = make_slot(&base_pose, EnemySpecies::Nurse);
    let slot_before = slot.world_bone_matrices.clone();
    let mut pose_scratch = Vec::new();
    let mut skin_scratch = Vec::new();
    let mut solvers = HashMap::new();
    let mut corpses = CorpseSettleCache::new();
    let mut hit_react = HitReactSystem::new();
    let mut ragdolls = RagdollSystem::new();

    apply_enemy_post_pose_modifiers(
        true,
        true,
        false,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: false,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: false,
            last_hit_snapshot: Some(EnemyHitSnapshot {
                seq: 1,
                attack_id: 4,
                dir_xz: [0.0, 1.0],
            }),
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
        &mut hit_react,
        &mut ragdolls,
        &mut slot,
    );
    assert!(solvers.contains_key(&42));
    assert!(hit_react.get(42).is_some());
    assert!(ragdolls.get(42).is_none());
    assert_eq!(base_pose, actor_bones_before);
    assert_ne!(
        slot.world_bone_matrices[FootIkRigSpec::NSE.left.ankle],
        slot_before[FootIkRigSpec::NSE.left.ankle],
    );

    // Cutscene evicts Foot IK, corpse settle, & ragdoll, and suppresses hit-react while keeping
    // `last_seen_seq` so pre-cutscene hits never ghost-flinch on exit (`SH2-519`, `SH2-520`).
    let pre_cutscene_snap = Some(EnemyHitSnapshot {
        seq: 1,
        attack_id: 4,
        dir_xz: [0.0, 1.0],
    });
    let mut unchanged_slot = make_slot(&base_pose, EnemySpecies::Nurse);
    apply_enemy_post_pose_modifiers(
        true,
        true,
        true,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: false,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: true,
            anim_clip_finished_or_static: false,
            last_hit_snapshot: pre_cutscene_snap,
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
        &mut hit_react,
        &mut ragdolls,
        &mut unchanged_slot,
    );
    assert!(!solvers.contains_key(&42));
    assert!(hit_react
        .get(42)
        .unwrap()
        .is_at_rest(sh2_core::presentation::HitReactRigSpec::NSE.count));
    assert_eq!(hit_react.get(42).unwrap().last_seen_seq, 1);
    assert!(ragdolls.get(42).is_none());
    assert_eq!(unchanged_slot.world_bone_matrices, slot_before);

    // Exiting cutscene with the same `seq = 1` produces zero ghost flinch.
    let mut post_cutscene_slot = make_slot(&base_pose, EnemySpecies::Nurse);
    apply_enemy_post_pose_modifiers(
        false,
        true,
        false,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: false,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: false,
            last_hit_snapshot: pre_cutscene_snap,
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
        &mut hit_react,
        &mut ragdolls,
        &mut post_cutscene_slot,
    );
    assert_eq!(post_cutscene_slot.world_bone_matrices, slot_before);

    // Foot IK eviction on downed, grappling, and crawling/non-upright states (restored `SH2-517`).
    for (is_downed, is_grappling, is_crawling) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        solvers.insert(42, FootIkSolver::with_rig(FootIkRigSpec::NSE));
        let mut rejected_slot = make_slot(&base_pose, EnemySpecies::Nurse);
        apply_enemy_post_pose_modifiers(
            true,
            false,
            false,
            false,
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: false,
                is_downed,
                is_grappling,
                is_crawling,
                cutscene_active: false,
                anim_clip_finished_or_static: false,
                last_hit_snapshot: None,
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
            &mut hit_react,
            &mut ragdolls,
            &mut rejected_slot,
        );
        assert!(!solvers.contains_key(&42));
        assert_eq!(rejected_slot.world_bone_matrices, slot_before);
    }

    // Dead static pose evicts Foot IK + active hit-react and populates corpse settle cache.
    solvers.insert(42, FootIkSolver::with_rig(FootIkRigSpec::NSE));
    assert!(hit_react.get(42).is_some());
    apply_enemy_post_pose_modifiers(
        true,
        true,
        false,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: true,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: true,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut unchanged_slot,
    );
    assert!(!solvers.contains_key(&42));
    assert!(hit_react.get(42).is_none());
    assert!(corpses.get(42).is_some());
    assert_eq!(base_pose, actor_bones_before);

    // Hit-react-only (`enable_foot_ik = false`) still evicts on `is_dead = true`.
    hit_react.acknowledge_if_unseen(42, pre_cutscene_snap);
    assert!(hit_react.get(42).is_some());
    apply_enemy_post_pose_modifiers(
        false,
        true,
        false,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: true,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: true,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut unchanged_slot,
    );
    assert!(hit_react.get(42).is_none());

    // Opt-in ragdoll supersedes corpse_settle_cache for eligible dead biped (`SH2-520`).
    let mut ragdoll_slot = make_slot(&base_pose, EnemySpecies::Nurse);
    apply_enemy_post_pose_modifiers(
        true,
        true,
        true,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: true,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: true,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut ragdoll_slot,
    );
    assert!(corpses.get(42).is_none());
    assert!(ragdolls.get(42).is_some());
    assert_eq!(base_pose, actor_bones_before);

    // Pre-seeded active ragdoll is evicted on cutscene (`SH2-520` review).
    let mut cs_slot = make_slot(&base_pose, EnemySpecies::Nurse);
    apply_enemy_post_pose_modifiers(
        true,
        true,
        true,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: true,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: true,
            anim_clip_finished_or_static: true,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut cs_slot,
    );
    assert!(ragdolls.get(42).is_none());

    // Dead -> alive transition evicts ragdoll cleanly (`post_pose/mod.rs`).
    let mut reseed = make_slot(&base_pose, EnemySpecies::Nurse);
    apply_enemy_post_pose_modifiers(
        false,
        false,
        true,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: true,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: true,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut reseed,
    );
    assert!(ragdolls.get(42).is_some());
    apply_enemy_post_pose_modifiers(
        false,
        false,
        true,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: false,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: false,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut reseed,
    );
    assert!(ragdolls.get(42).is_none());

    // Toggle-off (`enable_corpse_ragdoll = false`) falls back cleanly to `corpse_settle_cache`.
    apply_enemy_post_pose_modifiers(
        true,
        false,
        false,
        false,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: true,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: false,
            anim_clip_finished_or_static: true,
            last_hit_snapshot: None,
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
        &mut hit_react,
        &mut ragdolls,
        &mut reseed,
    );
    assert!(ragdolls.get(42).is_none());
    assert!(corpses.get(42).is_some());

    // Re-seed corpse cache on each iteration so both `is_downed` & unfinished-clip prove eviction.
    for (is_dead, is_downed, clip_ok) in [(true, true, true), (true, false, false)] {
        let mut rejected_slot = make_slot(&base_pose, EnemySpecies::Nurse);
        apply_enemy_post_pose_modifiers(
            true,
            false,
            false,
            false,
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead: true,
                is_downed: false,
                is_grappling: false,
                is_crawling: false,
                cutscene_active: false,
                anim_clip_finished_or_static: true,
                last_hit_snapshot: None,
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
            &mut hit_react,
            &mut ragdolls,
            &mut rejected_slot,
        );
        assert!(corpses.get(42).is_some());
        let mut rejected_slot = make_slot(&base_pose, EnemySpecies::Nurse);
        apply_enemy_post_pose_modifiers(
            true,
            true,
            true,
            false,
            EnemyPostPoseGate {
                enemy_id: 42,
                species: EnemySpecies::Nurse,
                is_dead,
                is_downed,
                is_grappling: false,
                is_crawling: false,
                cutscene_active: false,
                anim_clip_finished_or_static: clip_ok,
                last_hit_snapshot: None,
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
            &mut hit_react,
            &mut ragdolls,
            &mut rejected_slot,
        );
        assert!(corpses.get(42).is_none());
        assert!(ragdolls.get(42).is_none());
        assert_eq!(rejected_slot.world_bone_matrices, slot_before);
    }
}
