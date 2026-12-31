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

    apply_enemy_post_pose_modifiers(
        true,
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
        &mut slot,
    );
    assert!(solvers.contains_key(&42));
    assert!(hit_react.get(42).is_some());
    assert_eq!(base_pose, actor_bones_before);
    assert_ne!(
        slot.world_bone_matrices[FootIkRigSpec::NSE.left.ankle],
        slot_before[FootIkRigSpec::NSE.left.ankle],
    );

    // Cutscene evicts all three caches cleanly.
    let mut unchanged_slot = make_slot(&base_pose, EnemySpecies::Nurse);
    apply_enemy_post_pose_modifiers(
        true,
        true,
        EnemyPostPoseGate {
            enemy_id: 42,
            species: EnemySpecies::Nurse,
            is_dead: false,
            is_downed: false,
            is_grappling: false,
            is_crawling: false,
            cutscene_active: true,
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
        &mut unchanged_slot,
    );
    assert!(!solvers.contains_key(&42));
    assert!(hit_react.get(42).is_none());
    assert_eq!(unchanged_slot.world_bone_matrices, slot_before);

    // Dead static pose evicts Foot IK + hit-react and populates corpse settle cache.
    solvers.insert(42, FootIkSolver::with_rig(FootIkRigSpec::NSE));
    apply_enemy_post_pose_modifiers(
        true,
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
        &mut unchanged_slot,
    );
    assert!(!solvers.contains_key(&42));
    assert!(hit_react.get(42).is_none());
    assert!(corpses.get(42).is_some());
    assert_eq!(base_pose, actor_bones_before);

    // Belt-and-suspenders: `is_dead && is_downed` and unfinished clip evict cached corpse.
    for (is_dead, is_downed, clip_ok) in [(true, true, true), (true, false, false)] {
        let mut rejected_slot = make_slot(&base_pose, EnemySpecies::Nurse);
        apply_enemy_post_pose_modifiers(
            true,
            true,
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
            &mut rejected_slot,
        );
        assert!(corpses.get(42).is_none());
        assert_eq!(rejected_slot.world_bone_matrices, slot_before);
    }
}
