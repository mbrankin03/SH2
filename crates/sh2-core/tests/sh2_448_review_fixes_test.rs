//! SH2-448 Tech Lead review regression tests (`PR #434`):
//! 1. Elevated `enCheckPath2` (`SLUS_202.28` `0x00145440` / `sh2pc.exe` `0x004a9d20`) sensory LOS and
//!    Mannequin `STAY` wake-up across sloped floors/ramps and column-only worlds (`has_geometry`).
//! 2. `check_path2_ray` retail `EyeRayMode::Thru` (`sh2pc.exe` `0x004a9d20` -> `0x004a7550` ->
//!    `0x00527c00(..., 1)`) semantics and exact `EnemySize::eye_y` offsets (plus `NoThru` coverage).
//! 3. `PyramidHead` `Chase` `los_clear` parity (`enREDCanSeePlayer` `0x0015f530:1106`).
//! 4. `TwinPyramidHead` `BothAttack` `sub_state` `0..=4` parity (`enONICtrlBothAttack` `0x002297b0`).
//! 5. `CollisionWorld::check_ai_los` synthetic fallback `dynamic_floors` & `t > 0.0` handling.

use glam::Vec3;
use sh2_assets::formats::cld::{FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment};
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::pyramid_head::{PyramidHeadController, RedState};
use sh2_core::ai::creatures::twin_pyramid_head::{
    OniState, TwinPartnerSnapshot, TwinPyramidHeadController,
};
use sh2_core::ai::pathfinding::{
    check_path2_ray, path2_ray_y_offset_mm, ForbiddenAreaFlags, ForbiddenRect, PathEnemyType,
    RoomForbiddenAreas,
};
use sh2_core::ai::sensory::{
    check_hit_eyes_no_thru, evaluate_sensory_with_wall_source, AiWallSource, DifficultyLevel,
    PerceivableTarget, RoomLighting, SensoryNotice, SensoryProfile,
};
use sh2_core::ai::{ActiveEnemy, EnemyUpdateContext};
use sh2_core::collision::raycast::EyeRayMode;
use sh2_core::collision::{CollisionWorld, DynamicFloor};

const DT_60HZ: f32 = 1.0 / 60.0;

fn make_ramp_plane_blocking_foot_ray() -> HitPolyPlane {
    // Sloped floor rising from y = 100 at z = 300 to y = -280 at z = 600 (facing -Z/-Y toward
    // origin in PS2 +Y-down coordinates), keeping the entire plane well below eye height (-750 mm).
    HitPolyPlane::from_ps2_quad(
        [
            [-1000.0, 100.0, 300.0, 1.0],
            [-1000.0, -280.0, 600.0, 1.0],
            [1000.0, -280.0, 600.0, 1.0],
            [1000.0, 100.0, 300.0, 1.0],
        ],
        0,
        0,
    )
}

fn make_wall_plane(z: f32, y_top: f32, y_bottom: f32, group: u32, material: u32) -> HitPolyPlane {
    let seg = WallSegment {
        start: [-1000.0, z],
        end: [1000.0, z],
        y_top,
        y_bottom,
        group,
        material,
    };
    HitPolyPlane::from_wall_segment(&seg)
}

#[test]
fn sloped_floor_sensory_los_and_mannequin_wakeup_not_occluded() {
    let mut world = CollisionWorld::new();
    world.raw_floors.push(make_ramp_plane_blocking_foot_ray());

    let enemy_pos = Vec3::ZERO;
    let target_pos = Vec3::new(0.0, 0.0, 800.0);
    // Confirm the foot-level ray genuinely hits the ramp plane (the pre-fix regression).
    assert!(
        world.check_ai_los(enemy_pos, target_pos) >= 0.0,
        "test setup must occlude a raw foot-level ray"
    );

    let target = PerceivableTarget::new(target_pos, std::f32::consts::PI, true, false);
    let scu_notice = evaluate_sensory_with_wall_source(
        &SensoryProfile::lying_figure(),
        enemy_pos,
        0.0,
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
    );
    assert_eq!(scu_notice, SensoryNotice::InAttackRange);

    let mkn_notice = evaluate_sensory_with_wall_source(
        &SensoryProfile::mannequin(),
        enemy_pos,
        0.0,
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        AiWallSource::World(&world),
    );
    assert_eq!(mkn_notice, SensoryNotice::InAttackRange);

    // Mannequin STAY wake-up across the ramp succeeds at eye height (`y = -750` mm).
    let ramp_ctx = EnemyUpdateContext {
        collision: Some(&world),
        ..EnemyUpdateContext::default()
    };
    let mut mkn = ActiveEnemy::Mannequin(MannequinController::new(
        1,
        enemy_pos,
        0.0,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(mkn, ActiveEnemy::Mannequin(ref e) if e.state == MknState::Stay));
    mkn.update_with_context(
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        ramp_ctx,
        DT_60HZ,
    );
    assert!(
        matches!(mkn, ActiveEnemy::Mannequin(ref e) if e.state != MknState::Stay),
        "Mannequin STAY must wake up over ramp at eye height"
    );

    // `enMKNCanSeePlayer2` (`0x00156ae0`): |player.y - self.y| > 500.0 suppresses wake-up.
    let mut mkn_high = ActiveEnemy::Mannequin(MannequinController::new(
        2,
        enemy_pos,
        0.0,
        DifficultyLevel::Normal,
    ));
    let high_target = PerceivableTarget::new(
        Vec3::new(0.0, -600.0, 800.0),
        std::f32::consts::PI,
        true,
        false,
    );
    mkn_high.update_with_context(
        &high_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        ramp_ctx,
        DT_60HZ,
    );
    assert!(matches!(mkn_high, ActiveEnemy::Mannequin(ref e) if e.state == MknState::Stay));
}

#[test]
fn check_path2_ray_no_thru_eye_offsets_and_column_only_sensory_guard() {
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::LyingFigure), -750.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::Mannequin), -750.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::Nurse), -750.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::Eddie), -750.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::Creeper), -100.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::PyramidHead), -850.0);
    assert_eq!(
        path2_ray_y_offset_mm(PathEnemyType::TwinPyramidHead),
        -850.0
    );
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::AbstractDaddy), -650.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::FleshLips), 600.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::Mandarin), 600.0);
    assert_eq!(path2_ray_y_offset_mm(PathEnemyType::MaryBoss), 150.0);

    // Retail `enCheckHitEyes2` (`sh2pc.exe` `0x004a7550` -> `EyeRayMode::Thru`): skips `Thru`
    // materials `9, 11, 12` and excludes `swd` (`raw_side_walls`).
    let mut skip_world = CollisionWorld::new();
    skip_world
        .raw_walls
        .push(make_wall_plane(600.0, -1500.0, 0.0, 1, 9));
    skip_world
        .raw_walls
        .push(make_wall_plane(650.0, -1500.0, 0.0, 1, 11));
    skip_world
        .raw_walls
        .push(make_wall_plane(700.0, -1500.0, 0.0, 1, 12));
    skip_world
        .raw_side_walls
        .push(make_wall_plane(500.0, -1500.0, 0.0, 3, 0));
    assert!(
        check_path2_ray(
            PathEnemyType::PyramidHead,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1200.0),
            AiWallSource::World(&skip_world),
        ) < 0.0
    );

    // `EyeRayMode::NoThru` (`enCheckPlayerHitEyes` `0x00145920` / `0x004a7630`) still blocks on
    // `material == 9`, whereas `check_path2_ray` (`Thru`) skips it and blocks on solid `mat == 0`.
    let mut mat9_world = CollisionWorld::new();
    mat9_world
        .raw_walls
        .push(make_wall_plane(700.0, -1500.0, 0.0, 1, 9));
    let no_thru_hit9 = mat9_world.check_ai_los_with_mode(
        Vec3::new(0.0, -750.0, 0.0),
        Vec3::new(0.0, -750.0, 1200.0),
        EyeRayMode::NoThru,
    );
    assert!(
        (no_thru_hit9 - 700.0).abs() < 1.0,
        "expected NoThru +700.0 hit on mat 9, got {no_thru_hit9}"
    );
    assert!(
        check_path2_ray(
            PathEnemyType::Nurse,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1200.0),
            AiWallSource::World(&mat9_world),
        ) < 0.0
    );

    // Column-only `CollisionWorld` must trigger `has_geometry()` in `evaluate_sensory_with_wall_source`.
    let mut col_world = CollisionWorld::new();
    col_world.columns.push(HitPolyColumn {
        kind: 1,
        shape: 3,
        wall_id: 9,
        weight: 0,
        material: 0,
        flg: 0,
        center_x: 0.0,
        y_bottom: 100.0,
        center_z: 1000.0,
        y_top: -1500.0,
        radius: 200.0,
    });
    let far_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, false, false);
    let notice = evaluate_sensory_with_wall_source(
        &SensoryProfile::lying_figure(),
        Vec3::ZERO,
        0.0,
        &far_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        AiWallSource::World(&col_world),
    );
    assert_eq!(notice, SensoryNotice::None);
}

#[test]
fn pyramid_head_chase_los_clear_uses_en_check_path2() {
    let mut clear_world = CollisionWorld::new();
    // Low knee-high wall (below `-850` mm eye line), `material == 12` glass, and `swd` side wall.
    clear_world
        .raw_walls
        .push(make_wall_plane(300.0, -400.0, 0.0, 1, 0));
    clear_world
        .raw_walls
        .push(make_wall_plane(350.0, -1500.0, 0.0, 1, 12));
    clear_world
        .raw_side_walls
        .push(make_wall_plane(400.0, -1500.0, 0.0, 3, 0));
    let forbidden = RoomForbiddenAreas {
        rects: vec![ForbiddenRect::new(-500.0, 200.0, 500.0, 500.0)],
        flags: ForbiddenAreaFlags::default(),
    };
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 700.0), 0.0, false, false);
    let mut red_c = PyramidHeadController::new_with_difficulty(
        1,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        false,
    );
    red_c.state = RedState::Chase;
    red_c.walk_anim_progress = 60_000.0;
    let mut red = ActiveEnemy::PyramidHead(red_c);
    let clear_ctx = EnemyUpdateContext {
        collision: Some(&clear_world),
        forbidden_areas: Some(&forbidden),
        ..EnemyUpdateContext::default()
    };
    red.update_with_context(
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        clear_ctx,
        DT_60HZ,
    );
    assert!(matches!(red, ActiveEnemy::PyramidHead(ref e) if e.state == RedState::Attack));

    // Solid full-height `wld` (`material == 0`) blocks `-850` mm `enCheckPath2` -> stays in `Chase`.
    let mut blocked_world = CollisionWorld::new();
    blocked_world
        .raw_walls
        .push(make_wall_plane(400.0, -1500.0, 0.0, 1, 0));
    let mut red_blocked_c = PyramidHeadController::new_with_difficulty(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        false,
    );
    red_blocked_c.state = RedState::Chase;
    red_blocked_c.walk_anim_progress = 60_000.0;
    let mut red_blocked = ActiveEnemy::PyramidHead(red_blocked_c);
    let blocked_ctx = EnemyUpdateContext {
        collision: Some(&blocked_world),
        ..EnemyUpdateContext::default()
    };
    red_blocked.update_with_context(
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        blocked_ctx,
        DT_60HZ,
    );
    assert!(matches!(red_blocked, ActiveEnemy::PyramidHead(ref e) if e.state == RedState::Chase));
}

#[test]
fn twin_pyramid_head_both_attack_sub_state_transitions() {
    let partner_close = |pos: Vec3, player_pos: Vec3| TwinPartnerSnapshot {
        position: pos,
        state: OniState::Chase,
        sub_state: 0,
        player_dist: (player_pos - pos).length(),
        is_dead: false,
    };

    // 1. `sub 0 -> 1` (dist >= 500) -> `sub 2` (|player_dir - partner_dir| > 100°).
    let player = PerceivableTarget::new(Vec3::ZERO, 0.0, false, false);
    let partner = partner_close(Vec3::new(0.0, 0.0, -1000.0), player.position);
    let mut twin = TwinPyramidHeadController::new_with_subtype(
        1,
        Vec3::new(0.0, 0.0, -2000.0),
        std::f32::consts::PI, // off-axis so `see == 1`
        1,
        0,
        DifficultyLevel::Normal,
    );
    twin.state = OniState::BothAttack;
    twin.sub_state = 0;
    // Place twin nearly opposite partner (`ang_diff ~= 180° > 100°`).
    twin.position = Vec3::new(0.0, 0.0, 2000.0);
    twin.update(&player, Some(partner), DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(twin.sub_state, 2);

    // 2. `sub 2 -> 3` when `enSetPath` reports blocked on the 500 mm approach goal.
    // Reverse wall winding so the one-sided normal faces `+Z` toward twin at `z = 2000`.
    let mut wall_world = CollisionWorld::new();
    wall_world
        .raw_walls
        .push(HitPolyPlane::from_wall_segment(&WallSegment {
            start: [1000.0, 1000.0],
            end: [-1000.0, 1000.0],
            y_top: -1500.0,
            y_bottom: 0.0,
            group: 1,
            material: 0,
        }));
    let mut twin_ae = ActiveEnemy::TwinPyramidHead(twin);
    let wall_ctx = EnemyUpdateContext {
        collision: Some(&wall_world),
        twin_partner: Some(partner),
        ..EnemyUpdateContext::default()
    };
    twin_ae.update_with_context(
        &player,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        wall_ctx,
        DT_60HZ,
    );
    let ActiveEnemy::TwinPyramidHead(mut twin) = twin_ae else {
        unreachable!();
    };
    assert_eq!(twin.sub_state, 3);

    // 3. `sub 3 -> 1` when `dist > 2500.0` (and `<= 4000.0`).
    twin.position = Vec3::new(0.0, 0.0, 2800.0);
    twin.update(&player, Some(partner), DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(twin.sub_state, 1);

    // 4. `sub 3 -> 4` when `dist < 500.0` (off-axis so `see == 1`), then `4 -> 1` after 2 loops.
    let partner_very_close = partner_close(Vec3::new(0.0, 0.0, -100.0), player.position);
    twin.sub_state = 3;
    twin.position = Vec3::new(400.0, 0.0, 0.0);
    twin.yaw = 0.0;
    twin.update(
        &player,
        Some(partner_very_close),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(twin.sub_state, 4);

    twin.position = Vec3::new(1500.0, 0.0, 0.0);
    twin.anim_finished = true;
    twin.update(
        &player,
        Some(partner_very_close),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(twin.sub_state, 4);
    twin.anim_finished = true;
    twin.update(
        &player,
        Some(partner_very_close),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(twin.sub_state, 1);
}

#[test]
fn check_ai_los_fallback_tests_dynamic_floors_and_skips_t_zero() {
    let mut world = CollisionWorld::new();
    // Vertical dynamic floor triangle blocking segment (0, -50, 0) -> (0, -50, 1000) at z = 500.
    world.dynamic_floors.push(DynamicFloor {
        triangle: FloorTriangle {
            v: [
                [-500.0, -500.0, 500.0],
                [500.0, -500.0, 500.0],
                [0.0, 500.0, 500.0],
            ],
            material: 0,
        },
        active: true,
    });
    let hit = world.check_ai_los(Vec3::new(0.0, -50.0, 0.0), Vec3::new(0.0, -50.0, 1000.0));
    assert!((hit - 500.0).abs() < 1.0, "expected +500.0 hit, got {hit}");

    // Wall exactly at ray origin (`t == 0.0`) must not self-occlude.
    let mut origin_wall = CollisionWorld::new();
    origin_wall.walls.push(WallSegment {
        start: [-500.0, 0.0],
        end: [500.0, 0.0],
        y_top: -500.0,
        y_bottom: 100.0,
        group: 1,
        material: 0,
    });
    assert!(
        origin_wall.check_ai_los(Vec3::new(0.0, -50.0, 0.0), Vec3::new(0.0, -50.0, 1000.0)) < 0.0
    );
}

#[test]
fn check_hit_eyes_no_thru_slice_matches_collision_world_on_group_2_ceilings() {
    // `SLUS_202.28` `0x00139680` (`clCheckHitEyeVectorNoThru`): tests `ced` (`group == 2`)
    // ceilings and skips only `group == 3` (`swd`) and `material == 12`.
    let from = Vec3::new(0.0, -850.0, 0.0);
    let to = Vec3::new(0.0, -850.0, 1200.0);

    let ceiling_seg = WallSegment {
        start: [-1000.0, 700.0],
        end: [1000.0, 700.0],
        y_top: -1500.0,
        y_bottom: 0.0,
        group: 2,
        material: 0,
    };

    // 1. Slice fallback vs `CollisionWorld` (`raw_ceilings` + `walls` fallback) on `group == 2`.
    let slice_hit = check_hit_eyes_no_thru(from, to, &[ceiling_seg]);
    let path2_slice_hit = check_path2_ray(
        PathEnemyType::PyramidHead,
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, 1200.0),
        AiWallSource::Slice(&[ceiling_seg]),
    );

    let mut raw_world = CollisionWorld::new();
    raw_world
        .raw_ceilings
        .push(HitPolyPlane::from_wall_segment(&ceiling_seg));
    let world_raw_hit = raw_world.check_ai_los_with_mode(from, to, EyeRayMode::NoThru);

    let mut seg_world = CollisionWorld::new();
    seg_world.walls.push(ceiling_seg);
    let world_seg_hit = seg_world.check_ai_los_with_mode(from, to, EyeRayMode::NoThru);

    assert!(
        (slice_hit - 700.0).abs() < 1.0,
        "slice fallback must hit group == 2 ceiling at +700.0, got {slice_hit}"
    );
    assert!(
        (path2_slice_hit - slice_hit).abs() < 1e-3
            && (world_raw_hit - slice_hit).abs() < 1e-3
            && (world_seg_hit - slice_hit).abs() < 1e-3,
        "slice ({slice_hit}), path2_slice ({path2_slice_hit}), world_raw ({world_raw_hit}), and world_seg ({world_seg_hit}) must match"
    );

    // 2. `group == 2` with `material == 12` and `group == 3` (`swd`) are still skipped by both.
    let skipped = [
        WallSegment {
            material: 12,
            ..ceiling_seg
        },
        WallSegment {
            start: [-1000.0, 500.0],
            end: [1000.0, 500.0],
            group: 3,
            material: 0,
            ..ceiling_seg
        },
    ];
    let mut skip_world = CollisionWorld::new();
    skip_world
        .raw_ceilings
        .push(HitPolyPlane::from_wall_segment(&skipped[0]));
    skip_world
        .raw_side_walls
        .push(HitPolyPlane::from_wall_segment(&skipped[1]));

    assert!(check_hit_eyes_no_thru(from, to, &skipped) < 0.0);
    assert!(skip_world.check_ai_los_with_mode(from, to, EyeRayMode::NoThru) < 0.0);
}
