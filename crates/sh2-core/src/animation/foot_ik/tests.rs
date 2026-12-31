use super::*;
use crate::ai::creatures::EnemySpecies;
use crate::collision::CollisionConfig;
use sh2_assets::formats::cld::FloorTriangle;
use std::path::Path;

fn identity_pose_from_positions(positions: &[Vec3]) -> Vec<[[f32; 4]; 4]> {
    positions
        .iter()
        .map(|p| {
            [
                [1.0, 0.0, 0.0, p.x],
                [0.0, 1.0, 0.0, p.y],
                [0.0, 0.0, 1.0, p.z],
                [0.0, 0.0, 0.0, 1.0],
            ]
        })
        .collect()
}

fn james_test_skeleton() -> (Vec<u8>, Vec<[[f32; 4]; 4]>) {
    let mut parents = vec![255u8; 31];
    parents[4] = 1;
    parents[6] = 4;
    parents[13] = 6;
    parents[25] = 13;
    parents[29] = 25;
    parents[5] = 1;
    parents[7] = 5;
    parents[14] = 7;
    parents[26] = 14;
    parents[30] = 26;

    let mut positions = vec![Vec3::ZERO; 31];
    positions[0] = Vec3::new(0.0, -562.01, -21.35);
    positions[1] = Vec3::new(0.0, -562.01, -21.35);
    positions[4] = Vec3::new(-52.11, -472.44, -31.48);
    positions[6] = Vec3::new(-44.38, -257.55, -23.96);
    positions[13] = Vec3::new(-43.55, -235.95, -26.88);
    positions[25] = Vec3::new(-36.38, -52.81, -50.17);
    positions[29] = Vec3::new(-40.47, 0.31, -0.11);
    positions[5] = Vec3::new(52.11, -472.44, -31.48);
    positions[7] = Vec3::new(44.40, -257.60, -22.53);
    positions[14] = Vec3::new(43.57, -236.02, -25.52);
    positions[26] = Vec3::new(36.38, -52.81, -50.17);
    positions[30] = Vec3::new(40.47, 0.31, -0.11);
    (parents, identity_pose_from_positions(&positions))
}

#[test]
fn test_two_bone_law_of_cosines_golden_vector() {
    let (hip_a, knee_b) = solve_two_bone_ik_angles(300.0, 400.0, 500.0);
    assert!((knee_b - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    assert!((hip_a - (400.0_f32 / 500.0).asin()).abs() < 1e-4);
}

#[test]
fn test_foot_ik_on_stair_step_and_slope() {
    let (parents, mut pose) = james_test_skeleton();
    let orig_left_ankle_y = bone_translation(&pose[25]).y;
    let orig_right_ankle_y = bone_translation(&pose[26]).y;

    let mut world = CollisionWorld::default();
    world.floors.push(FloorTriangle::new(
        [
            [-300.0, -120.0, -300.0],
            [-1.0, -120.0, -300.0],
            [-1.0, -120.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-300.0, -120.0, -300.0],
            [-1.0, -120.0, 300.0],
            [-300.0, -120.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [1.0, 80.0, -300.0],
            [300.0, 80.0, -300.0],
            [300.0, 80.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [1.0, 80.0, -300.0],
            [300.0, 80.0, 300.0],
            [1.0, 80.0, 300.0],
        ],
        0,
    ));
    let ctrl = CollisionController::new(world, CollisionConfig::default());

    let mut solver = FootIkSolver::for_james();
    // dt = 1.0 converges in one step (alpha = clamp(1.0 * 20.0, 0, 1) = 1.0)
    solver.solve_into(&ctrl, Vec3::ZERO, 0.0, 1.0, &parents, &mut pose);

    assert!((solver.smoothed_pelvis_y - 80.0).abs() < 1e-3);
    let new_left_ankle_y = bone_translation(&pose[25]).y;
    let new_right_ankle_y = bone_translation(&pose[26]).y;
    assert!((new_left_ankle_y - (orig_left_ankle_y - 120.0)).abs() < 2.0);
    assert!((new_right_ankle_y - (orig_right_ankle_y + 80.0)).abs() < 2.0);
}

#[test]
fn test_foot_ik_pause_dt_zero_holds_smoothed_pose() {
    let (parents, mut pose) = james_test_skeleton();
    let world = CollisionWorld::default();
    let mut solver = FootIkSolver::for_james();
    solver.smoothed_pelvis_y = 45.0;
    solver.smoothed_left_y = -25.0;
    solver.smoothed_right_y = 45.0;

    // With dt = 0.0 (paused), smoothed state must be preserved (no snap to 0.0)
    solver.solve_if_enabled(true, &world, Vec3::ZERO, 0.0, 0.0, &parents, &mut pose);
    assert_eq!(solver.smoothed_pelvis_y, 45.0);
    assert_eq!(solver.smoothed_left_y, -25.0);
    assert_eq!(solver.smoothed_right_y, 45.0);
}

#[test]
fn test_foot_ik_toggle_off_restores_vanilla_ps2() {
    let (parents, orig_pose) = james_test_skeleton();
    let mut pose = orig_pose.clone();
    let world = CollisionWorld::default();
    let mut solver = FootIkSolver::for_james();
    solver.smoothed_pelvis_y = 42.0;

    solver.solve_if_enabled(
        false,
        &world,
        Vec3::ZERO,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut pose,
    );
    assert_eq!(pose, orig_pose);
    assert_eq!(solver.smoothed_pelvis_y, 0.0);
}

#[test]
fn test_retail_james_and_maria_mdl_foot_ik_chains() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if !root.exists() {
        return; // retail assets absent (CI)
    }

    let jms_bytes = std::fs::read(root.join("data/chr/jms/hll_jms.mdl")).unwrap();
    let jms = sh2_assets::formats::mdls::parse_mdl(&jms_bytes).unwrap();
    assert!(FootIkRigSpec::JAMES.matches_parents(&jms.parents));

    let mar_bytes = std::fs::read(root.join("data/chr/mar/lll_mar.mdl")).unwrap();
    let mar = sh2_assets::formats::mdls::parse_mdl(&mar_bytes).unwrap();
    assert!(FootIkRigSpec::MARIA.matches_parents(&mar.parents));

    let cld_bytes = std::fs::read(root.join("data/bg/er/er01.cld")).unwrap();
    let cld = sh2_assets::formats::cld::parse_cld(&cld_bytes).unwrap();
    let world = CollisionWorld::from_cld(&cld);
    let mut pose = jms.initial_matrices.clone();
    let mut solver = FootIkSolver::for_james();
    solver.solve_into_world(&world, Vec3::ZERO, 0.0, 1.0, &jms.parents, &mut pose);
    assert!(pose[25][1][3].is_finite());
    assert!(pose[26][1][3].is_finite());
}

#[test]
fn test_empty_foot_ik_solver_is_noop() {
    let (parents, orig_pose) = james_test_skeleton();
    let mut pose = orig_pose.clone();

    let mut world = CollisionWorld::default();
    world.floors.push(FloorTriangle::new(
        [
            [-300.0, -120.0, -300.0],
            [300.0, -120.0, -300.0],
            [300.0, -120.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-300.0, -120.0, -300.0],
            [300.0, -120.0, 300.0],
            [-300.0, -120.0, 300.0],
        ],
        0,
    ));
    let ctrl = CollisionController::new(world, CollisionConfig::default());

    let mut solver = FootIkSolver::new();
    assert_eq!(solver, FootIkSolver::default());
    assert!(!solver.is_configured());
    assert!(solver.rig.is_none());

    // Even when enabled on a valid James skeleton over a raised floor, an unconfigured solver
    // must be a strict no-op on both pose matrices and internal smoothed state.
    solver.solve_if_enabled(true, &ctrl.world, Vec3::ZERO, 0.0, 1.0, &parents, &mut pose);
    assert_eq!(pose, orig_pose);
    assert_eq!(solver.smoothed_pelvis_y, 0.0);
    assert_eq!(solver.smoothed_left_y, 0.0);
    assert_eq!(solver.smoothed_right_y, 0.0);

    solver.solve_into(&ctrl, Vec3::ZERO, 0.0, 1.0, &parents, &mut pose);
    assert_eq!(pose, orig_pose);
    assert_eq!(solver.smoothed_pelvis_y, 0.0);

    // Configured presets remain intact.
    let james = FootIkSolver::for_james();
    assert!(james.is_configured());
    assert_eq!(james.rig, Some(FootIkRigSpec::JAMES));

    let maria = FootIkSolver::for_maria();
    assert!(maria.is_configured());
    assert_eq!(maria.rig, Some(FootIkRigSpec::MARIA));
}

#[test]
fn test_retail_enemy_mdl_foot_ik_chains_and_polarity_swaps() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if !root.exists() {
        return; // retail assets absent (CI)
    }

    let cases = [
        (
            "data/chr/jms/hll_jms.mdl",
            FootIkRigSpec::JAMES,
            0usize,
            1usize,
        ),
        ("data/chr/mar/lll_mar.mdl", FootIkRigSpec::MARIA, 0, 1),
        ("data/chr/nse/nse.mdl", FootIkRigSpec::NSE, 0, 1),
        ("data/chr/xoo/xoo.mdl", FootIkRigSpec::XOO, 0, 1),
        ("data/chr/mkn/mkn.mdl", FootIkRigSpec::MKN, 1, 0),
        ("data/chr/scu/scu.mdl", FootIkRigSpec::SCU, 1, 0),
    ];

    for (rel, rig, expected_upper, expected_lower) in cases {
        let bytes = std::fs::read(root.join(rel)).expect("read retail mdl");
        let mdl = sh2_assets::formats::mdls::parse_mdl(&bytes).expect("parse retail mdl");
        assert_eq!(rig.upper_root, expected_upper, "{rel} upper_root");
        assert_eq!(rig.lower_root, expected_lower, "{rel} lower_root");
        assert!(
            rig.matches_parents(&mdl.parents),
            "{rel} parent chain mismatch"
        );
    }

    // Swapped-polarity MKN and 3-bone NSE must solve cleanly over a stair step.
    let mut world = CollisionWorld::default();
    world.floors.push(FloorTriangle::new(
        [
            [-300.0, -100.0, -300.0],
            [-1.0, -100.0, -300.0],
            [-1.0, -100.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-300.0, -100.0, -300.0],
            [-1.0, -100.0, 300.0],
            [-300.0, -100.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [1.0, 60.0, -300.0],
            [300.0, 60.0, -300.0],
            [300.0, 60.0, 300.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [1.0, 60.0, -300.0],
            [300.0, 60.0, 300.0],
            [1.0, 60.0, 300.0],
        ],
        0,
    ));

    for (rel, rig) in [
        ("data/chr/nse/nse.mdl", FootIkRigSpec::NSE),
        ("data/chr/mkn/mkn.mdl", FootIkRigSpec::MKN),
    ] {
        let bytes = std::fs::read(root.join(rel)).unwrap();
        let mdl = sh2_assets::formats::mdls::parse_mdl(&bytes).unwrap();
        let mut pose = mdl.initial_matrices.clone();
        let orig_l_y = pose[rig.left.ankle][1][3];
        let orig_r_y = pose[rig.right.ankle][1][3];
        let mut solver = FootIkSolver::with_rig(rig);
        solver.solve_into_world_with_bvh(
            &world,
            None,
            None,
            Vec3::ZERO,
            0.0,
            1.0,
            &mdl.parents,
            &mut pose,
        );
        assert!(
            pose[rig.left.ankle][1][3] < orig_l_y,
            "{rel} left foot should step up (-Y)"
        );
        assert!(
            pose[rig.right.ankle][1][3] > orig_r_y,
            "{rel} right foot should drop down (+Y)"
        );
    }
}

#[test]
fn test_enemy_foot_ik_gating_excludes_down_dying_grapple_and_scu() {
    assert!(is_enemy_foot_ik_active(
        true,
        EnemySpecies::Nurse,
        false,
        false,
        false,
        false
    ));
    assert!(is_enemy_foot_ik_active(
        true,
        EnemySpecies::Mannequin,
        false,
        false,
        false,
        false
    ));
    assert!(!is_enemy_foot_ik_active(
        false,
        EnemySpecies::Nurse,
        false,
        false,
        false,
        false
    ));
    assert!(!is_enemy_foot_ik_active(
        true,
        EnemySpecies::LyingFigure,
        false,
        false,
        false,
        false
    ));
    assert!(!is_enemy_foot_ik_active(
        true,
        EnemySpecies::Nurse,
        true,
        false,
        false,
        false
    ));
    assert!(!is_enemy_foot_ik_active(
        true,
        EnemySpecies::Nurse,
        false,
        true,
        false,
        false
    ));
    assert!(!is_enemy_foot_ik_active(
        true,
        EnemySpecies::Mannequin,
        false,
        false,
        true,
        false
    ));
    assert!(!is_enemy_foot_ik_active(
        true,
        EnemySpecies::PyramidHead,
        false,
        false,
        false,
        false
    ));
}

#[test]
fn test_probe_foot_ground_hybrid_and_solver_respect_bvh_and_visibility_filter() {
    use crate::events::stageparts::MapPartVisibilityFilter;
    use crate::presentation::StaticMapContactBvh;
    use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};

    let mut world = CollisionWorld::default();
    // Base `.cld` floor at y = 0.0.
    world.floors.push(FloorTriangle::new(
        [
            [-400.0, 0.0, -400.0],
            [400.0, 0.0, -400.0],
            [400.0, 0.0, 400.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-400.0, 0.0, -400.0],
            [400.0, 0.0, 400.0],
            [-400.0, 0.0, 400.0],
        ],
        0,
    ));

    let mut map = MapFile {
        name: "hp37.map".to_string(),
        ..MapFile::default()
    };
    map.materials.push(MapMaterial {
        mode: 0,
        texture_id: 0,
        color: 0xffff_ffff,
        overlay: 0,
        specularity: 0.0,
    });
    // Left-side variant step at y = -120 (`geo_id = 0x0201` -> room 39 bit 0).
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0x0201,
        bounds_min: [-400.0, -120.0, -400.0],
        bounds_max: [0.0, -120.0, 400.0],
        positions: vec![
            [-400.0, -120.0, -400.0],
            [0.0, -120.0, -400.0],
            [0.0, -120.0, 400.0],
            [-400.0, -120.0, 400.0],
        ],
        uvs: vec![[0.0, 0.0]; 4],
        colors: vec![[255; 4]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    });
    // Far-away step (`y = -320`, exceeds `MAX_FOOT_IK_STEP_MM = 250` -> clamps back to `.cld`).
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0x0000,
        bounds_min: [100.0, -320.0, -400.0],
        bounds_max: [400.0, -320.0, 400.0],
        positions: vec![
            [100.0, -320.0, -400.0],
            [400.0, -320.0, -400.0],
            [400.0, -320.0, 400.0],
            [100.0, -320.0, 400.0],
        ],
        uvs: vec![[0.0, 0.0]; 4],
        colors: vec![[255; 4]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    });
    let bvh = StaticMapContactBvh::from_map(&map);

    let mut show = MapPartVisibilityFilter::new();
    show.set_room_mask(39, 1);
    let mut hide = MapPartVisibilityFilter::new();
    hide.set_room_mask(39, 0);

    let hit_vis = probe_foot_ground_hybrid(
        &world,
        Some(&bvh),
        Some(&show),
        Vec3::new(-100.0, 0.0, 0.0),
        0.0,
    )
    .expect("visible BVH hit");
    assert!((hit_vis.delta_y_mm - (-120.0)).abs() < 1e-3);

    let hit_hid = probe_foot_ground_hybrid(
        &world,
        Some(&bvh),
        Some(&hide),
        Vec3::new(-100.0, 0.0, 0.0),
        0.0,
    )
    .expect("hidden variant falls back to .cld");
    assert!(hit_hid.delta_y_mm.abs() < 1e-3);

    let hit_clamped = probe_foot_ground_hybrid(
        &world,
        Some(&bvh),
        Some(&show),
        Vec3::new(200.0, 0.0, 0.0),
        0.0,
    )
    .expect("out-of-delta BVH hit clamps to .cld");
    assert!(hit_clamped.delta_y_mm.abs() < 1e-3);

    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let nse_path = root.join("data/chr/nse/nse.mdl");
    if !nse_path.exists() {
        return;
    }
    let mdl = sh2_assets::formats::mdls::parse_mdl(&std::fs::read(nse_path).unwrap()).unwrap();
    let orig_l_y = mdl.initial_matrices[FootIkRigSpec::NSE.left.ankle][1][3];

    let mut pose_vis = mdl.initial_matrices.clone();
    let mut solver_vis = FootIkSolver::with_rig(FootIkRigSpec::NSE);
    solver_vis.solve_into_world_with_bvh(
        &world,
        Some(&bvh),
        Some(&show),
        Vec3::ZERO,
        0.0,
        1.0,
        &mdl.parents,
        &mut pose_vis,
    );
    assert!(
        pose_vis[FootIkRigSpec::NSE.left.ankle][1][3] < orig_l_y - 80.0,
        "visible BVH variant must raise left ankle onto -120 mm step"
    );

    let mut pose_hid = mdl.initial_matrices.clone();
    let mut solver_hid = FootIkSolver::with_rig(FootIkRigSpec::NSE);
    solver_hid.solve_into_world_with_bvh(
        &world,
        Some(&bvh),
        Some(&hide),
        Vec3::ZERO,
        0.0,
        1.0,
        &mdl.parents,
        &mut pose_hid,
    );
    assert!(
        (pose_hid[FootIkRigSpec::NSE.left.ankle][1][3] - orig_l_y).abs() < 1e-2,
        "hidden BVH variant must leave left ankle on y=0 .cld base floor"
    );
}
