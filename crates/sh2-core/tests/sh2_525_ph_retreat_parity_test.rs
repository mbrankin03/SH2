//! SH2-525: Pyramid Head `ap88` siren retreat collision decoupling & `enREDCtrlBattleEnd`
//! (`SLUS_202.28` `0x0015eeb0` / `sh2pc.exe` `0x004c0a70` + `0x004a9680`) 1:1 parity tests.

use glam::Vec3;
use sh2_assets::formats::cld::{parse_cld, FloorTriangle, WallSegment};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_AP_BATTLE_END_POINTS, RED_ROT_SPEED_MULT,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::collision::{CollisionConfig, CollisionWorld};
use sh2_core::combat::get_attack_spec;

const DT_60HZ: f32 = 1.0 / 60.0;

#[test]
fn resolve_enemy_floor_only_bypasses_walls_while_snapping_to_floor() {
    let mut world = CollisionWorld::new();
    // Place a solid wall directly across X = 500 mm blocking movement from X = 0 -> 1000.
    world.add_extra_wall(WallSegment {
        start: [500.0, -2000.0],
        end: [500.0, 2000.0],
        y_top: -2000.0,
        y_bottom: 2000.0,
        group: 0,
        material: 0,
    });
    // Flat floor at Y = -855.0 mm (PS2 +Y down).
    world.floors.push(FloorTriangle::new(
        [
            [-2000.0, -855.0, -2000.0],
            [2000.0, -855.0, -2000.0],
            [2000.0, -855.0, 2000.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-2000.0, -855.0, -2000.0],
            [2000.0, -855.0, 2000.0],
            [-2000.0, -855.0, 2000.0],
        ],
        0,
    ));

    let cfg = CollisionConfig {
        radius: 150.0,
        height: 1700.0,
        ..CollisionConfig::default()
    };

    let start = Vec3::new(0.0, -860.0, 0.0);
    let desired = Vec3::new(1000.0, -860.0, 0.0);

    // Full enemy collision blocks XZ at the wall (X < 500).
    let mut timer = 0;
    let blocked = world.resolve_enemy_movement_with_timer(start, desired, &cfg, &mut timer);
    assert!(
        blocked.x < 500.0,
        "full enemy collision must block against wall, got x={}",
        blocked.x
    );

    // Floor-only collision (`work+0x10 & 0x10`, `sh2pc 0x004a9680`) preserves XZ past the wall
    // while snapping Y to the floor at -855.0 mm.
    let floor_only = world.resolve_enemy_floor_only(start, desired, &cfg);
    assert!(
        (floor_only.x - desired.x).abs() < 1e-3 && (floor_only.z - desired.z).abs() < 1e-3,
        "resolve_enemy_floor_only must preserve XZ unchanged, got {floor_only:?}"
    );
    assert!(
        (floor_only.y - (-855.0)).abs() < 1e-3,
        "resolve_enemy_floor_only must snap Y to floor (-855.0), got y={}",
        floor_only.y
    );
}

#[test]
fn pyramid_head_leave_decouples_wall_bypass_from_floor_snap_per_en_set_hit_column() {
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::PyramidHead,
        1,
        Vec3::new(98_850.0, -1705.0, -99_400.0),
        0.0,
    );

    let set_leave_sub = |ai: &mut AiSubsystem, sub: u8| {
        if let ActiveEnemy::PyramidHead(ref mut ph) = ai.enemies[0].controller {
            ph.state = RedState::Leave;
            ph.sub_state = sub;
        }
    };

    // sub_state 0..=5: both `.cld` walls and `.cld` floor snapping active.
    for sub in 0..=5 {
        set_leave_sub(&mut ai, sub);
        assert!(
            ai.enemies[0].should_resolve_world_collision(),
            "Leave sub_state {sub} must resolve walls"
        );
        assert!(
            ai.enemies[0].should_snap_to_floor(),
            "Leave sub_state {sub} must snap to floor"
        );
    }

    // sub_state 6..=8 (`work+0x10 |= 0x10`): walls bypassed, floor snap STILL active!
    for sub in 6..=8 {
        set_leave_sub(&mut ai, sub);
        assert!(
            !ai.enemies[0].should_resolve_world_collision(),
            "Leave sub_state {sub} must bypass walls (work+0x10 |= 0x10)"
        );
        assert!(
            ai.enemies[0].should_snap_to_floor(),
            "Leave sub_state {sub} must keep floor snapping active (work+0x10 & 0x02 == 0)"
        );
    }

    // sub_state >= 9 (`work+0x10 |= 0x02`, `enFlyingFunc`): both walls and floor snap disabled.
    set_leave_sub(&mut ai, 9);
    assert!(!ai.enemies[0].should_resolve_world_collision());
    assert!(!ai.enemies[0].should_snap_to_floor());
}

#[test]
fn step_leave_uses_en_red_get_rot_speed_min_walk_floor_and_x_counter_guard() {
    // 1. Verify `step_leave` turn rate matches `enREDGetRotSpeed()` (`sh2pc 0x004bf120`) on
    //    Beginner (0.5x) vs Hard (1.5x) instead of hardcoded `1.8 * dt`.
    let far_player =
        PerceivableTarget::new(Vec3::new(99_000.0, -1705.0, -101_500.0), 0.0, true, false);
    for difficulty in [
        DifficultyLevel::Beginner,
        DifficultyLevel::Easy,
        DifficultyLevel::Normal,
        DifficultyLevel::Hard,
    ] {
        let mut ph = PyramidHeadController::new_with_difficulty(
            1,
            Vec3::new(98_800.0, -1705.0, -99_000.0),
            0.0, // facing +Z, while waypoint [2] (101136, -850, -98992) is at +X (~PI/2)
            difficulty,
            true,
        );
        ph.state = RedState::Leave;
        ph.sub_state = 6;
        // Drain endurance to 0 so `speed_scale = 0.25` -> raw `walk_q12 < 4096.0`.
        ph.stats.endurance = 0.0;
        ph.slow_timer_ticks = 60.0;

        ph.update(&far_player, RoomLighting::Lit, difficulty, DT_60HZ);

        let expected_rot_step = RED_ROT_SPEED_MULT[difficulty.as_index()] * 0.052_359_88;
        assert!(
            (ph.yaw - expected_rot_step).abs() < 1e-4,
            "difficulty {difficulty:?}: expected yaw={expected_rot_step}, got {}",
            ph.yaw
        );
        // Minimum walk speed floor `>= 0x1000` (`4096.0` / `1.0x`, `sh2pc 0x004c0a70:536-538`).
        assert!(
            (ph.anim_speed_q12 - 4096.0).abs() < 1e-3,
            "difficulty {difficulty:?}: expected anim_speed_q12 >= 4096.0, got {}",
            ph.anim_speed_q12
        );
    }

    // 2. Verify `sub_state 4..=6` counter-attack `x <= 99_000.0 && self.position.x >= 99_000.0`
    //    guard (`sh2pc 0x004c0a70:516-531`).
    let mut ph_swing = PyramidHeadController::new(1, Vec3::new(99_200.0, -1705.0, -99_200.0), 0.0);
    ph_swing.state = RedState::Leave;
    ph_swing.sub_state = 6;
    let player_left =
        PerceivableTarget::new(Vec3::new(98_800.0, -1705.0, -99_400.0), 0.0, true, false);
    ph_swing.update(
        &player_left,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(
        ph_swing.sub_state, 2,
        "dist <= 900 && target.x <= 99000 && self.x >= 99000 must pick swing (sub 2)"
    );

    // Same distance (<= 900), but player.x > 99_000.0 -> must pick cleave (sub 3), not swing!
    let mut ph_cleave = PyramidHeadController::new(1, Vec3::new(99_200.0, -1705.0, -99_200.0), 0.0);
    ph_cleave.state = RedState::Leave;
    ph_cleave.sub_state = 6;
    let player_right =
        PerceivableTarget::new(Vec3::new(99_500.0, -1705.0, -99_400.0), 0.0, true, false);
    ph_cleave.update(
        &player_right,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(
        ph_cleave.sub_state, 3,
        "target.x > 99000 must pick cleave (sub 3) even when dist <= 900"
    );
}

#[test]
fn retail_ap88_cld_pyramid_head_siren_retreat_descends_stairs_without_handrail_snag() {
    let resolver = AssetPathResolver::resolve();
    let cld_path = resolver.data_dir.join("bg/ap/ap88.cld");
    if !cld_path.exists() {
        return;
    }
    let cld = parse_cld(&std::fs::read(&cld_path).expect("read ap88.cld")).expect("parse ap88.cld");
    let world = CollisionWorld::from_cld(&cld);

    // Test both an upper-arena starting point and a near-handrail starting point.
    for start_pos in [
        Vec3::new(99_500.0, -1705.0, -100_400.0),
        Vec3::new(98_850.0, -1705.0, -99_200.0),
    ] {
        let mut ai = AiSubsystem::default();
        ai.difficulty = DifficultyLevel::Normal;
        ai.spawn_enemy(EnemySpecies::PyramidHead, 1, start_pos, 0.0);

        // Trigger siren retreat via lethal damage (`enREDSetDamage` -> `RedState::Leave`).
        let rifle = get_attack_spec(6).expect("rifle attack spec");
        ai.enemies[0].stats_mut().health = 10.0;
        ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);

        let safe_player = Vec3::new(99_500.0, -1705.0, -101_000.0);
        let mut saw_started = false;
        let mut saw_complete = false;
        let mut saw_mid_landing = false;
        let mut saw_bottom_landing = false;
        let mut saw_submerged = false;
        let mut max_sub_state = 0u8;

        // Simulate up to 35 seconds (2100 ticks at 60 Hz): 5s stair guard + ~24s descent.
        for _tick in 0..2100 {
            ai.update_filtered_with_collision(
                safe_player,
                0.0,
                true,
                false,
                false,
                None,
                Some(&world),
                DT_60HZ,
            );
            let ev = ai.consume_boss_events();
            saw_started |= ev.ph_battle_end_started;
            saw_complete |= ev.ph_battle_end_complete;

            let pos = ai.enemies[0].position();
            if let ActiveEnemy::PyramidHead(ref ph) = ai.enemies[0].controller {
                max_sub_state = max_sub_state.max(ph.sub_state);
                if ph.sub_state == 7 && (-900.0..=-800.0).contains(&pos.y) {
                    saw_mid_landing = true;
                }
                if ph.sub_state == 8 && (-100.0..=60.0).contains(&pos.y) {
                    saw_bottom_landing = true;
                }
                if ph.sub_state == 9 && pos.y > 100.0 {
                    saw_submerged = true;
                }
            }
            if saw_complete {
                break;
            }
        }

        let final_pos = ai.enemies[0].position();
        assert!(
            saw_started,
            "ph_battle_end_started must fire (start={start_pos:?})"
        );
        assert!(
            saw_complete,
            "Pyramid Head got stuck before completing ap88 retreat (start={start_pos:?}, max_sub={max_sub_state}, final_pos={final_pos:?}, wp5={:?})",
            RED_AP_BATTLE_END_POINTS[5]
        );
        assert!(
            saw_mid_landing,
            "Pyramid Head must snap to ap88.cld mid-landing Y≈-855 during sub_state 7 (start={start_pos:?})"
        );
        assert!(
            saw_bottom_landing,
            "Pyramid Head must snap to ap88.cld bottom landing Y≈0 during sub_state 8 (start={start_pos:?})"
        );
        assert!(
            saw_submerged,
            "Pyramid Head must submerge below Y=0 (>100 mm) in sub_state 9 when floor snap turns off (start={start_pos:?}, final_pos={final_pos:?})"
        );
    }
}
