use std::f32::consts::PI;

use glam::{Mat4, Vec3};
use sh2_core::ai::creatures::anim::MaryBossAnimClips;
use sh2_core::ai::creatures::mary::{
    BosState, MaryBossController, BOS_APPROACH_OFFSET_PC_MM, BOS_HOVER_CENTER_Y_MM,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::ai::ActiveEnemy;
use sh2_core::collision::{CollisionWorld, DynamicWall, JAMES_HEAD_OFFSET_Y};
use sh2_core::combat::grapple::{BestiaryId, GrapplePhase, SPEC_MARY_BOSS};
use sh2_core::combat::{CombatArena, CombatInputSnapshot, CombatMode};

use crate::{load_bos_rig, load_ru73_world, populate_world_bones, DT_60HZ};

#[test]
fn sh2_449_mary_eye_ray_steering_uses_real_ru73_cld_walls_and_nothru() {
    let Some(world) = load_ru73_world() else {
        eprintln!("skipping ru73.cld test: retail assets missing");
        return;
    };

    // Verify `ru73.cld` contains zero `Thru` wall materials (`9 | 11 | 12`) across all 70 planes,
    // and sample walls at James's head bone `0x14` elevation (`JAMES_HEAD_OFFSET_Y = -844.6 mm`).
    let thru_count = world
        .raw_walls
        .iter()
        .filter(|rw| matches!(rw.material & 0x7f, 9 | 11 | 12))
        .count();
    assert_eq!(thru_count, 0, "ru73.cld has no Thru wall materials");

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut eye_covering = 0usize;
    let eye_y = -16_005.0 + JAMES_HEAD_OFFSET_Y;
    for w in &world.walls {
        if w.group != 2 && w.y_top <= eye_y && eye_y <= w.y_bottom {
            eye_covering += 1;
            min_x = min_x.min(w.start[0]).min(w.end[0]);
            max_x = max_x.max(w.start[0]).max(w.end[0]);
        }
    }
    assert!(eye_covering > 0, "ru73.cld must have walls covering eye_y");

    // 1. Open center: unobstructed front (+Z) -> turns Mary toward +Z (`ang_vel < 0`).
    let open_james =
        PerceivableTarget::new(Vec3::new(60_000.0, -16_005.0, 60_000.0), 0.0, true, false);
    let mut mary_open = MaryBossController::new(
        1,
        Vec3::new(61_000.0, BOS_HOVER_CENTER_Y_MM, 60_000.0),
        -std::f32::consts::FRAC_PI_2,
        false,
        DifficultyLevel::Normal,
    );
    mary_open.move_angle = std::f32::consts::FRAC_PI_2;
    mary_open.update_with_context(
        &open_james,
        false,
        0.0,
        None,
        false,
        false,
        AiWallSource::World(&world),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!(mary_open.ang_vel < 0.0, "got {}", mary_open.ang_vel);

    // 2. Wall-blocked front: James 200 mm from east wall facing +X -> flips goal behind (-X).
    let wall_james = PerceivableTarget::new(
        Vec3::new(max_x - 200.0, -16_005.0, 60_000.0),
        std::f32::consts::FRAC_PI_2,
        true,
        false,
    );
    let mut mary_blocked = MaryBossController::new(
        2,
        Vec3::new(max_x - 200.0, BOS_HOVER_CENTER_Y_MM, 61_000.0),
        PI,
        false,
        DifficultyLevel::Normal,
    );
    mary_blocked.move_angle = PI;
    mary_blocked.update_with_context(
        &wall_james,
        false,
        0.0,
        None,
        false,
        false,
        AiWallSource::World(&world),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!(mary_blocked.ang_vel > 0.0, "got {}", mary_blocked.ang_vel);

    // 3. `EyeRayMode::NoThru` (`clCheckHitEyes(..., 0)`) skips invisible walk boundary `material == 12`,
    //    whereas solid `material == 0` blocks the front goal and flips Mary behind James.
    //    Winding `(59_600 -> 60_400)` at `z = 60_250` orients the wall normal toward `-Z` (James).
    let mut test_world = CollisionWorld::default();
    test_world.add_dynamic_wall(DynamicWall::new(
        59_600.0, 60_250.0, 60_400.0, 60_250.0, -18_000.0, -15_000.0, 12,
    ));
    let mut mary_mat12 = MaryBossController::new(
        3,
        Vec3::new(61_000.0, BOS_HOVER_CENTER_Y_MM, 60_000.0),
        -std::f32::consts::FRAC_PI_2,
        false,
        DifficultyLevel::Normal,
    );
    mary_mat12.move_angle = std::f32::consts::FRAC_PI_2;
    mary_mat12.update_with_context(
        &open_james,
        false,
        0.0,
        None,
        false,
        false,
        AiWallSource::World(&test_world),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!(
        mary_mat12.ang_vel < 0.0,
        "NoThru must skip material 12 (ang_vel={})",
        mary_mat12.ang_vel
    );

    let mut solid_world = CollisionWorld::default();
    solid_world.add_dynamic_wall(DynamicWall::new(
        59_600.0, 60_250.0, 60_400.0, 60_250.0, -18_000.0, -15_000.0, 0,
    ));
    let mut mary_mat0 = MaryBossController::new(
        4,
        Vec3::new(61_000.0, BOS_HOVER_CENTER_Y_MM, 60_000.0),
        -std::f32::consts::FRAC_PI_2,
        false,
        DifficultyLevel::Normal,
    );
    mary_mat0.move_angle = std::f32::consts::FRAC_PI_2;
    mary_mat0.update_with_context(
        &open_james,
        false,
        0.0,
        None,
        false,
        false,
        AiWallSource::World(&solid_world),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!(
        mary_mat0.ang_vel > 0.0,
        "solid material 0 wall must flip goal behind James (ang_vel={})",
        mary_mat0.ang_vel
    );
}

#[test]
fn sh2_449_mary_lunge_speed_no_damage_gate_and_attack2_ang_vel_decay() {
    let james = PerceivableTarget::new(Vec3::new(60_000.0, -16_005.0, 60_000.0), 0.0, true, false);
    let mut mary = MaryBossController::new(
        1,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 60_650.0),
        PI,
        false,
        DifficultyLevel::Normal,
    );

    // 1. `player_no_damage = true` prevents both Strangle Grab (`2`) and Tentacle Whip (`1`).
    assert_eq!(
        mary.can_attack_player_with_guard_and_no_damage(
            &james,
            DifficultyLevel::Normal,
            false,
            true
        ),
        0
    );
    mary.position.z = 60_500.0;
    assert_eq!(
        mary.can_attack_player_with_guard_and_no_damage(
            &james,
            DifficultyLevel::Normal,
            false,
            true
        ),
        0
    );
    mary.update_with_context(
        &james,
        false,
        0.0,
        None,
        false,
        true,
        AiWallSource::Slice(&[]),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(mary.state, BosState::Approach);

    // 2. `Attack sub 1` lunge integrates at `1.0 * dt` (`SLUS 0x00140450` / `sh2pc 0x004b56c2`).
    mary.state = BosState::Attack;
    mary.sub_state = 1;
    mary.hover_mode = 2;
    mary.position = Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 60_650.0);
    let expected_z = 60_650.0 + (60_000.0 + BOS_APPROACH_OFFSET_PC_MM - 60_650.0) * DT_60HZ;
    mary.update_with_context(
        &james,
        false,
        0.0,
        None,
        false,
        false,
        AiWallSource::Slice(&[]),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!((mary.position.z - expected_z).abs() < 1e-3);

    // 3. `Attack2` keeps `hover_mode < 2` and `ang_accel = 0.0`, decaying `ang_vel *= 0.95`.
    mary.state = BosState::Attack2;
    mary.sub_state = 1;
    mary.hover_mode = 0;
    mary.ang_vel = 0.1;
    mary.update_with_context(
        &james,
        false,
        0.0,
        None,
        false,
        false,
        AiWallSource::Slice(&[]),
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert!((mary.ang_vel - 0.095).abs() < 1e-5);
}

#[test]
fn sh2_449_mary_live_bone_0x2c_strangle_grab_65_negatives_and_guard() {
    let world = load_ru73_world();
    let Some((mdl, bind_locals, anm)) = load_bos_rig() else {
        eprintln!("skipping live bone 0x2c test: retail assets missing");
        return;
    };
    assert_eq!(SPEC_MARY_BOSS.grab_range, 300.0);

    // 1. Live `CombatArena` at `580 mm` (> `grab_range = 300.0`): real bone `0x2c` dispatch via
    //    `step_enemy_attack_dispatch` -> `initiate_grapple_from_hit` applies `10.0` AP and latches.
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = Vec3::new(60_000.0, -16_005.0, 60_000.0);
    arena.player_yaw = 0.0;
    arena.ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        1,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 60_580.0),
        PI,
    );
    let mut saw_attack_65 = false;
    let mut grabbed = false;
    for _ in 0..90 {
        populate_world_bones(&mut arena, &mdl, &bind_locals, &anm);
        arena.tick_with_collision(false, false, false, world.as_ref(), DT_60HZ);
        if arena.ai.enemies[0].active_attack_id() == Some(65) {
            saw_attack_65 = true;
        }
        if let Some(ref s) = arena.grapple_session {
            assert_eq!(s.species, BestiaryId::MaryBoss);
            assert_eq!(s.spec.strike_id, 65);
            assert_eq!(s.phase, GrapplePhase::Latching);
            assert_eq!(arena.player.mode, CombatMode::Held);
            assert!(
                (arena.player.health - 90.0).abs() < 1e-3,
                "Strike 65 must deal 10.0 AP on grab entry (got hp={})",
                arena.player.health
            );
            grabbed = true;
            break;
        }
    }
    assert!(
        saw_attack_65 && grabbed,
        "bone 0x2c Strangle Grab 65 must latch at 580 mm"
    );

    // 2. Negative: Mary facing away (bone `0x2c` sweeps away from James) must NOT latch or damage.
    let mut away_arena = CombatArena::new();
    away_arena.ai.enemies.clear();
    away_arena.ai.difficulty = DifficultyLevel::Normal;
    away_arena.player_position = Vec3::new(60_000.0, -16_005.0, 60_000.0);
    away_arena.player_yaw = 0.0;
    away_arena.ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        2,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 60_580.0),
        0.0,
    );
    if let ActiveEnemy::MaryBoss(ref mut m) = away_arena.ai.enemies[0].controller {
        m.state = BosState::Attack;
        m.sub_state = 1;
        m.hover_mode = 2;
    }
    for _ in 0..30 {
        populate_world_bones(&mut away_arena, &mdl, &bind_locals, &anm);
        away_arena.tick_with_collision(false, false, false, world.as_ref(), DT_60HZ);
    }
    assert!(away_arena.grapple_session.is_none());
    assert!((away_arena.player.health - 100.0).abs() < 1e-3);

    // 3. Negative: Mary out of bone `0x2c` reach (`1200 mm`) must NOT latch or damage.
    let mut far_arena = CombatArena::new();
    far_arena.ai.enemies.clear();
    far_arena.ai.difficulty = DifficultyLevel::Normal;
    far_arena.player_position = Vec3::new(60_000.0, -16_005.0, 60_000.0);
    far_arena.player_yaw = 0.0;
    far_arena.ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        3,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 61_200.0),
        PI,
    );
    if let ActiveEnemy::MaryBoss(ref mut m) = far_arena.ai.enemies[0].controller {
        m.state = BosState::Attack;
        m.sub_state = 1;
        m.hover_mode = 2;
    }
    for _ in 0..30 {
        populate_world_bones(&mut far_arena, &mdl, &bind_locals, &anm);
        far_arena.tick_with_collision(false, false, false, world.as_ref(), DT_60HZ);
    }
    assert!(far_arena.grapple_session.is_none());
    assert!((far_arena.player.health - 100.0).abs() < 1e-3);

    // 4. Unblockable check (`PlayerChectGuardSuccess` `SLUS 0x001101d0` / `sh2pc 0x00534210`):
    //    `is_guardable_attack(65, _)` is `false` (only Tentacle Whip `67` is guardable), so holding
    //    guard does NOT prevent Strangle Grab `65` from latching and dealing `10.0` AP.
    assert!(!sh2_core::combat::targeting::is_guardable_attack(65, 2));
    assert!(sh2_core::combat::targeting::is_guardable_attack(67, 2));
    let mut guard_arena = CombatArena::new();
    guard_arena.ai.enemies.clear();
    guard_arena.ai.difficulty = DifficultyLevel::Normal;
    guard_arena.player_position = Vec3::new(60_000.0, -16_005.0, 60_000.0);
    guard_arena.player_yaw = 0.0;
    guard_arena.ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        4,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 60_580.0),
        PI,
    );
    for _ in 0..90 {
        populate_world_bones(&mut guard_arena, &mdl, &bind_locals, &anm);
        guard_arena.tick_with_collision_input(
            CombatInputSnapshot {
                guard_pressed: true,
                guard_held: true,
                ..Default::default()
            },
            world.as_ref(),
            DT_60HZ,
        );
        if guard_arena.grapple_session.is_some() {
            break;
        }
    }
    assert!(
        guard_arena.grapple_session.is_some() && (guard_arena.player.health - 90.0).abs() < 1e-3,
        "Strike 65 is unblockable per sh2pc 0x00534210 and must latch for 10.0 AP"
    );

    // 5. `player_no_damage` (`invulnerability_timer > 0.0`) prevents attack initiation.
    let mut invuln_arena = CombatArena::new();
    invuln_arena.ai.enemies.clear();
    invuln_arena.ai.difficulty = DifficultyLevel::Normal;
    invuln_arena.player_position = Vec3::new(60_000.0, -16_005.0, 60_000.0);
    invuln_arena.player_yaw = 0.0;
    invuln_arena.player.invulnerability_timer = 1.0;
    invuln_arena.ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        5,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 60_580.0),
        PI,
    );
    invuln_arena.tick_with_collision(false, false, false, world.as_ref(), DT_60HZ);
    assert!(matches!(
        &invuln_arena.ai.enemies[0].controller,
        ActiveEnemy::MaryBoss(m) if m.state == BosState::Approach
    ));
}

#[test]
fn sh2_449_bos_mdl_bone_0x2c_reach_audit() {
    let Some((mdl, bind_locals, anm)) = load_bos_rig() else {
        eprintln!("skipping bos.mdl test: retail assets missing");
        return;
    };
    assert!(mdl.bone_count > 0x2c, "bos.mdl must contain bone 0x2c (44)");

    let sample_reach = |frame_idx: usize| -> (Vec3, Vec3, f32) {
        let pose = sh2_assets::formats::anm::evaluate_pose(
            &mdl.parents,
            &bind_locals,
            &anm.frames[frame_idx],
        );
        let m = Mat4::from_cols_array_2d(&pose[0x2c]).transpose();
        let origin = m.transform_point3(Vec3::ZERO);
        let tip_dir = (m.transform_point3(Vec3::new(500.0, 0.0, 0.0)) - origin).normalize();
        let tip_300 = origin + tip_dir * 300.0;
        let reach_xz = origin.x.hypot(origin.z).max(tip_300.x.hypot(tip_300.z));
        (origin, tip_300, reach_xz)
    };

    for f in MaryBossAnimClips::ATTACK_HIT_START..=MaryBossAnimClips::ATTACK_HIT_END {
        let (orig, tip, reach) = sample_reach(f as usize);
        assert!(orig.is_finite() && tip.is_finite() && reach > 400.0);
    }
    for f in MaryBossAnimClips::TENTACLE_HIT_START..=MaryBossAnimClips::TENTACLE_HIT_END {
        let (orig, tip, reach) = sample_reach(f as usize);
        assert!(orig.is_finite() && tip.is_finite() && reach > 200.0);
    }
}
