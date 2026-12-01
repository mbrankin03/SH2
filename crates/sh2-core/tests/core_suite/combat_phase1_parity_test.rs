//! Deterministic Phase 1 Player Combat, Hitboxes, Timing, Combo Gating, Auto-Aim & Input Parity Tests.
//!
//! Verifies 1:1 parity against `SLUS_202.28` (`docs/decomp/slus/`) and `sh2pc.exe` (`docs/decomp/sh2pc/`):
//! - P-C1: Gamepad rising-edge `action_triggered` vs held `action_pressed`.
//! - P-C2 / P-L2: Animated weapon bone rays (`shGetJamesWeaponPos`), 5-ray `clswPerc` sweep,
//!   early `prev_blade_tip` seeding before `first_hit_frame`, and no miss-lockout on Plank/Pipe.
//! - P-C3 / P-H2: Elevated-floor (`y = -3400.0`) Kick/Stomp hit & Plank/Cleaver stomp eligibility.
//! - P-C4: Runtime auto-aim target lock & yaw turning (`PlayerCheckAimingToEnemy`).
//! - P-C5 / P-H1: Authentic `_AnimeInfo` clip speed/duration & `shBattleRequestNextAttackIsOk`
//!   (`0x001231a0` / `0x00544e70`) combo gating.
//! - P-H3 / P-H5: Exact 3D capped-cylinder raycast (`clCheckSubLineToColumnPlus` `0x00131a10`),
//!   `.cld` wall occlusion, and Hunting Rifle piercing (`kind == 7`, `clCheckHitGunWeaponThrust`).
//! - P-H4: Wall & standing-enemy melee rebound (`CombatMode::Rebound`).
//! - P-M1 / P-M2: Hard Steel Pipe running override (`0x005343a0`), Great Knife `shoulder_side`
//!   (`19/20`, `21/22`), Handgun `ID 1` vs `ID 2` & discharge on `first_hit_frame`.

use glam::Vec3;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::animation::{
    melee_rebound_clip_for, resolve_rebound_clip_from_impact, ChainsawClips, GreatKnifeClips,
    SteelPipeClips, WoodenPlankClips,
};
use sh2_core::collision::{CollisionWorld, DynamicWall};
use sh2_core::combat::{
    request_next_attack_is_ok, resolve_combat_clip_timing, CombatArena, CombatController,
    CombatHitbox, CombatInputSnapshot, CombatMode, PlayerCombatBonePose, WeaponGrip,
    ATK_CHAINSAW_LIGHT, ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1,
    ATK_GREAT_KNIFE_OVERHEAD_2, ATK_GREAT_KNIFE_SWING_1, ATK_GREAT_KNIFE_SWING_2, ATK_HANDGUN,
    ATK_HANDGUN_STANDING, ATK_HUNTING_RIFLE, ATK_HYPER_SPRAY_1, ATK_MARIA_CLEAVER_HEAVY,
    ATK_MARIA_CLEAVER_LIGHT, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_SHOTGUN, SE_PLANK_WALL_HIT,
};
use sh2_core::{ControllerConfig, GamepadSnapshot, InputManager};

#[test]
fn test_request_next_attack_is_ok_all_weapons() {
    // Handgun ID 1: `[first + 9 ..= last + 9]`
    let hg1_first = ATK_HANDGUN_STANDING.first_hit_frame as u16;
    let hg1_last = ATK_HANDGUN_STANDING.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_first + 8,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_first + 9,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_last + 9,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_last + 10,
        false
    ));

    // Handgun ID 2: `[first + 9 ..= last + 9]`
    let hg2_first = ATK_HANDGUN.first_hit_frame as u16;
    let hg2_last = ATK_HANDGUN.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_first + 8,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_first + 9,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_last + 9,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_last + 10,
        false
    ));

    // Uncomboable attacks: Shotgun (4), Rifle (6), Plank Heavy (14), Pipe Overhead/Lunge (17, 18),
    // Great Knife (19..=22), Chainsaw (23, 24), Maria Cleaver Heavy (30)
    for id in [
        3,
        ATK_SHOTGUN.id,
        5,
        ATK_HUNTING_RIFLE.id,
        7,
        ATK_PLANK_HEAVY.id,
        ATK_PIPE_OVERHEAD.id,
        ATK_PIPE_LUNGE.id,
        ATK_GREAT_KNIFE_SWING_1.id,
        ATK_GREAT_KNIFE_SWING_2.id,
        ATK_GREAT_KNIFE_OVERHEAD_1.id,
        ATK_GREAT_KNIFE_OVERHEAD_2.id,
        ATK_CHAINSAW_LIGHT.id,
        ATK_CHAINSAW_THRUST.id,
        27,
        ATK_MARIA_CLEAVER_HEAVY.id,
    ] {
        for frame in 0..=40 {
            assert!(
                !request_next_attack_is_ok(id, frame, false),
                "attack_id {id} must never allow combo at frame {frame}"
            );
            assert!(
                !request_next_attack_is_ok(id, frame, true),
                "attack_id {id} must never allow combo even when rebounding at frame {frame}"
            );
        }
    }

    // Wooden Plank Light (ID 12, last=15): `[17..=19]` or rebounding
    let last_pl = ATK_PLANK_LIGHT.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 1,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 4,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 5,
        false
    ));
    assert!(request_next_attack_is_ok(ATK_PLANK_LIGHT.id, 2, true));

    // Steel Pipe Swing (ID 15, last=12): `[14..=16]` or rebounding
    let last_ps = ATK_PIPE_SWING.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 1,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 4,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 5,
        false
    ));
    assert!(request_next_attack_is_ok(ATK_PIPE_SWING.id, 0, true));

    // Maria Cleaver Light (ID 28): `[last+2..=last+4]` or rebounding
    let last_mc = ATK_MARIA_CLEAVER_LIGHT.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 1,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 4,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 5,
        false
    ));

    // Hyper Spray (ID 8): `[last-2..=last]`
    let last_sp = ATK_HYPER_SPRAY_1.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp - 3,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp - 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp + 1,
        false
    ));
}

#[test]
fn test_authentic_clip_duration_and_speed_parity() {
    let duration = |w: WeaponGrip, m: CombatMode, id: Option<u32>, heavy: bool| {
        let (frames, speed_ps2) = resolve_combat_clip_timing(w, m, id, heavy, 0);
        let fps = (speed_ps2 / 2048.0) * 30.0;
        (frames, speed_ps2, frames / fps)
    };

    // Plank Heavy: 28 frames @ speed 1024 (15.0 fps) -> 1.8667s
    let (f, s, dur) = duration(
        WeaponGrip::WoodenPlank,
        CombatMode::Swing,
        Some(ATK_PLANK_HEAVY.id),
        true,
    );
    assert_eq!(f, 28.0);
    assert!((s - 1024.0).abs() < 0.01);
    assert!((dur - 28.0 / 15.0).abs() < 0.01);

    // Great Knife Overhead: speed 768 (11.25 fps)
    let (f_gk, s_gk, dur_gk) = duration(
        WeaponGrip::GreatKnife,
        CombatMode::Swing,
        Some(ATK_GREAT_KNIFE_OVERHEAD_1.id),
        true,
    );
    assert!((s_gk - 768.0).abs() < 0.01, "Great Knife speed={s_gk}");
    assert!(f_gk >= 30.0 && dur_gk > 2.5, "Great Knife dur={dur_gk}");

    // Chainsaw Light: speed 1536 (22.5 fps)
    let (_f_cs, s_cs, dur_cs) = duration(
        WeaponGrip::Chainsaw,
        CombatMode::Swing,
        Some(ATK_CHAINSAW_LIGHT.id),
        false,
    );
    assert!(
        s_cs < 2048.0 && dur_cs > 1.0,
        "Chainsaw speed={s_cs}, dur={dur_cs}"
    );

    // Stomp: 18 frames @ speed 512 (7.5 fps) -> 2.40s
    let (f_st, s_st, dur_st) = duration(WeaponGrip::WoodenPlank, CombatMode::Stomp, None, true);
    assert_eq!(f_st, 18.0);
    assert!((s_st - 512.0).abs() < 0.01);
    assert!((dur_st - 2.40).abs() < 0.01);

    // Hunting Rifle: 31 frames @ speed 1280 (18.75 fps)
    let (f_rf, s_rf, _) = duration(
        WeaponGrip::HuntingRifle,
        CombatMode::Shot,
        Some(ATK_HUNTING_RIFLE.id),
        false,
    );
    assert_eq!(f_rf, 31.0);
    assert!((s_rf - 1280.0).abs() < 0.01);

    // Shotgun: 51 frames @ speed 1792 (26.25 fps)
    let (f_sg, s_sg, _) = duration(
        WeaponGrip::Shotgun,
        CombatMode::Shot,
        Some(ATK_SHOTGUN.id),
        false,
    );
    assert_eq!(f_sg, 51.0);
    assert!((s_sg - 1792.0).abs() < 0.01);

    // Handgun ID 1 (30 frames @ 1792) vs ID 2 (15 frames @ 1792)
    let (f_hg1, s_hg1, _) = duration(
        WeaponGrip::Handgun,
        CombatMode::Shot,
        Some(ATK_HANDGUN_STANDING.id),
        false,
    );
    let (f_hg2, s_hg2, _) = duration(
        WeaponGrip::Handgun,
        CombatMode::Shot,
        Some(ATK_HANDGUN.id),
        false,
    );
    assert_eq!(f_hg1, 30.0);
    assert_eq!(f_hg2, 15.0);
    assert!((s_hg1 - 1792.0).abs() < 0.01);
    assert!((s_hg2 - 1792.0).abs() < 0.01);
}

#[test]
fn test_melee_multi_frame_miss_then_hit_sweep_and_prev_tip_seeding() {
    let mut arena = CombatArena::new();
    arena.free_aim_mode = true;
    arena.ai.difficulty = DifficultyLevel::Easy; // disable standing-enemy rebound so we inspect hit registration cleanly
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;
    // Place enemy off to the side where initial windup misses, then sweep blade across enemy
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 500.0), 0.0);
    let hp_before = arena.ai.enemies[0].stats().health;

    // Trigger Plank Light swing (ID 12, first_hit_frame = 8, last_hit_frame = 11)
    let dt = 1.0 / 60.0;
    arena.tick_isolated(true, true, true, dt, 0);
    arena.tick_isolated(true, false, false, dt, 0);
    assert_eq!(arena.player.mode, CombatMode::Swing);
    assert_eq!(arena.player.active_attack.unwrap().id, ATK_PLANK_LIGHT.id);

    // Before `first_hit_frame`, point weapon to the right (+X): `prev_blade_tip` MUST be seeded!
    arena.player_bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(Vec3::new(0.0, -1000.0, 200.0)),
        weapon_bone1_pos: Some(Vec3::new(300.0, -1000.0, 200.0)),
        ..Default::default()
    };
    arena.player.anim_frame = 6.0;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        arena.prev_blade_tip.is_some(),
        "prev_blade_tip must be seeded before first_hit_frame (0x00121370 L704)"
    );
    assert!(!arena.attack_hit_registered);

    // Frame 12 (first_hit_frame): weapon still swung right (+X), misses enemy at Z=450 -> MUST NOT lock out!
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 450.0), 0.0);
    arena.player.anim_frame = ATK_PLANK_LIGHT.first_hit_frame as f32;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        !arena.attack_hit_registered,
        "Plank miss on first_hit_frame must NOT lock out subsequent active frames"
    );
    assert_eq!(arena.ai.enemies[0].stats().health, hp_before);

    // Frame 13: weapon sweeps across to the left (-X, Z=600), sweeping through enemy via 5-ray `clswPerc`!
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 450.0), 0.0);
    arena.player_bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(Vec3::new(0.0, -1000.0, 200.0)),
        weapon_bone1_pos: Some(Vec3::new(-100.0, -1000.0, 600.0)),
        ..Default::default()
    };
    arena.player.anim_frame = (ATK_PLANK_LIGHT.first_hit_frame + 1) as f32;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        arena.attack_hit_registered,
        "Swept blade crossing enemy on frame 9 must register hit"
    );
    assert!(
        arena.ai.enemies[0].stats().health < hp_before,
        "Enemy must take damage from swept melee arc"
    );
}

#[test]
fn test_elevated_floor_stomp_and_plank_stomp_eligibility() {
    let mut arena = CombatArena::new();
    arena.free_aim_mode = true;
    let dt = 1.0 / 60.0;
    let floor_y = -3400.0;

    arena.player_position = Vec3::new(0.0, floor_y, 0.0);
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, floor_y, 300.0), 0.0);
    arena.ai.enemies[0].force_downed(10.0);

    // Wooden Plank MUST be eligible to Stomp/Kick downed enemies (`PlayerCheckAttack` 0x0021c920)
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;

    arena.tick_isolated(true, true, true, dt, 0);
    for _ in 0..15 {
        arena.tick_isolated(true, false, true, dt, 0);
    }
    assert_eq!(
        arena.player.mode,
        CombatMode::Stomp,
        "Wooden Plank must trigger Stomp on downed enemy"
    );

    // Advance into active stomp window and confirm enemy dies on elevated floor y = -3400.0
    arena.player.anim_frame = 4.0;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        arena.ai.enemies[0].is_dead(),
        "Stomp on elevated floor y=-3400.0 must hit and kill downed enemy"
    );
}

#[test]
fn test_3d_capped_cylinder_raycast_wall_occlusion_and_rifle_piercing() {
    // 1. Exact 3D capped-cylinder raycast pitched downward at a low Creeper hitbox (`-400..=0`)
    let creeper_hb = CombatHitbox {
        center_x: 0.0,
        center_z: 1000.0,
        radius: 150.0,
        top_y: -400.0,
        bottom_y: 0.0,
        is_downed: false,
    };
    let origin = Vec3::new(0.0, -1100.0, 0.0);
    let target = Vec3::new(0.0, -200.0, 1000.0);
    let pitched_dir = (target - origin).normalize();
    let hit_dist = creeper_hb.intersects_ray(origin, pitched_dir, 0.0, 5000.0);
    assert!(
        hit_dist.is_some(),
        "Downward-pitched ray aimed at Creeper must hit capped cylinder"
    );

    // Ray passing 20 mm above top_y (-420.0) must MISS (no unverified ±50 mm Y margin!)
    let horizontal_miss = creeper_hb.intersects_ray(
        Vec3::new(0.0, -420.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.0,
        5000.0,
    );
    assert!(
        horizontal_miss.is_none(),
        "Ray 20mm above top_y must miss (no unverified ±50mm Y margin)"
    );

    // Near-vertical downward ray entering through top cap must HIT
    let cap_hit = creeper_hb.intersects_ray(
        Vec3::new(0.0, -1000.0, 1000.0),
        Vec3::new(0.0, 1.0, 0.0),
        0.0,
        2000.0,
    );
    assert!(
        cap_hit.is_some_and(|d| (d - 600.0).abs() < 1.0),
        "Vertical ray entering top cap at y=-400 from y=-1000 must hit at distance 600mm, got {cap_hit:?}"
    );

    // 2. Hunting Rifle (`kind == 7`) pierces two enemies in a line, but is blocked by a solid `.cld` wall
    let mut arena = CombatArena::new();
    arena.free_aim_mode = true;
    arena.ai.enemies.clear();
    arena.ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 1500.0),
        0.0,
    );
    arena.ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        2,
        Vec3::new(0.0, 0.0, 2500.0),
        0.0,
    );
    arena.ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        3,
        Vec3::new(0.0, 0.0, 4000.0),
        0.0,
    );

    // Solid `.cld` wall at Z = 3200 between enemy 2 (2500) and enemy 3 (4000)
    let mut world = CollisionWorld::new();
    world.add_dynamic_wall(DynamicWall::new(
        -1000.0, 3200.0, 1000.0, 3200.0, -2500.0, 0.0, 0,
    ));

    let dt = 1.0 / 60.0;
    arena.player.equip_weapon(WeaponGrip::HuntingRifle);
    arena.player.mode = CombatMode::Ready;
    arena.tick_with_collision(true, true, true, Some(&world), dt);
    arena.player.anim_frame = ATK_HUNTING_RIFLE.first_hit_frame as f32;
    arena.tick_with_collision(true, false, false, Some(&world), dt);

    assert!(
        arena.ai.enemies[0].stats().health < 700.0,
        "Rifle must hit enemy 0 in front of wall"
    );
    assert!(
        arena.ai.enemies[1].stats().health < 700.0,
        "Rifle (kind == 7) must pierce through enemy 0 and hit enemy 1"
    );
    assert_eq!(
        arena.ai.enemies[2].stats().health,
        700.0,
        "Solid .cld wall at Z=3200 must block Rifle shot from hitting enemy 2 behind wall"
    );
}

#[test]
fn test_gamepad_action_triggered_rising_edge_vs_held() {
    let mut mgr = InputManager::new(ControllerConfig::default());

    // Frame 1: South button pressed (rising edge)
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        action_triggered: true,
        action_pressed: true,
        ..Default::default()
    });
    mgr.update();
    assert!(
        mgr.state.action_triggered,
        "rising edge must fire on tick 1"
    );
    assert!(
        mgr.state.action_pressed,
        "held state must be true on tick 1"
    );

    // Frame 2: South button still held (no new rising edge)
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        action_triggered: false,
        action_pressed: true,
        ..Default::default()
    });
    mgr.update();
    assert!(
        !mgr.state.action_triggered,
        "held button must NOT re-trigger action_triggered on tick 2"
    );
    assert!(
        mgr.state.action_pressed,
        "held state must remain true on tick 2"
    );
}

#[test]
fn test_steel_pipe_hard_running_override_and_great_knife_shoulder_side() {
    let dt = 1.0 / 60.0;
    let mut ctrl = CombatController::new(false, false);

    // Steel Pipe running on Hard (difficulty = 3) -> Pipe Swing (ID 15), NOT Lunge (ID 18)
    ctrl.equip_weapon(WeaponGrip::SteelPipe);
    ctrl.mode = CombatMode::Ready;
    ctrl.enable_swap_light_heavy = false;
    ctrl.handle_combat_inputs_ex(
        CombatInputSnapshot {
            ready_held: true,
            action_pressed: true,
            action_held: true,
            is_running: true,
            difficulty: 3,
            ..Default::default()
        },
        dt,
    );
    assert_eq!(
        ctrl.active_attack.unwrap().id,
        ATK_PIPE_SWING.id,
        "Hard Steel Pipe running attack must dispatch Pipe Swing (ID 15) per 0x005343a0"
    );

    // Great Knife uses `shoulder_side` (0 -> 19/21, 1 -> 20/22)
    ctrl.mode = CombatMode::Ready;
    ctrl.equip_weapon(WeaponGrip::GreatKnife);
    ctrl.shoulder_side = 0;
    ctrl.handle_combat_inputs_ex(
        CombatInputSnapshot {
            ready_held: true,
            action_pressed: true,
            action_held: true,
            attack_pressure: Some(100), // light
            ..Default::default()
        },
        dt,
    );
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_GREAT_KNIFE_SWING_1.id);

    ctrl.mode = CombatMode::Ready;
    ctrl.shoulder_side = 1;
    ctrl.handle_combat_inputs_ex(
        CombatInputSnapshot {
            ready_held: true,
            action_pressed: true,
            action_held: true,
            attack_pressure: Some(100), // light
            ..Default::default()
        },
        dt,
    );
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_GREAT_KNIFE_SWING_2.id);
}

#[test]
fn test_melee_rebound_on_standing_enemy_and_hard_wall_hit() {
    let dt = 1.0 / 60.0;

    // 1. Standing enemy hit with Wooden Plank on Normal triggers CombatMode::Rebound
    let mut arena = CombatArena::new();
    arena.free_aim_mode = true;
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 450.0), 0.0);
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;
    arena.tick_isolated(true, true, true, dt, 0);
    arena.tick_isolated(true, false, false, dt, 0);
    arena.player.anim_frame = ATK_PLANK_LIGHT.first_hit_frame as f32;
    arena.tick_isolated(true, false, false, dt, 0);
    assert_eq!(
        arena.player.mode,
        CombatMode::Rebound,
        "Plank hit on standing enemy on Normal must trigger Rebound"
    );

    // 2. Wall hit before `last_hit_frame` on Hard triggers Rebound + wall-clank SFX
    let mut arena2 = CombatArena::new();
    arena2.free_aim_mode = true;
    arena2.ai.difficulty = DifficultyLevel::Hard;
    arena2.ai.enemies.clear();
    let mut world = CollisionWorld::new();
    world.add_dynamic_wall(DynamicWall::new(
        -500.0, 350.0, 500.0, 350.0, -2500.0, 0.0, 0,
    ));
    arena2.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena2.player.mode = CombatMode::Ready;
    arena2.tick_with_collision(true, true, true, Some(&world), dt);
    arena2.tick_with_collision(true, false, false, Some(&world), dt);
    arena2.player.anim_frame = ATK_PLANK_LIGHT.first_hit_frame as f32;
    arena2.tick_with_collision(true, false, false, Some(&world), dt);
    assert_eq!(
        arena2.player.mode,
        CombatMode::Rebound,
        "Hard wall hit before last_hit_frame must trigger Rebound"
    );
    assert_eq!(arena2.player.pending_sfx, Some(SE_PLANK_WALL_HIT));
}

#[test]
fn test_runtime_auto_aim_lock_and_turning() {
    let mut arena = CombatArena::new();
    arena.free_aim_mode = false;
    arena.ai.enemies.clear();
    // Place enemy to James's right (+X, +Z) so target_yaw > 0
    arena.ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(1000.0, 0.0, 1000.0),
        0.0,
    );
    arena.player_yaw = 0.0;
    arena.player.equip_weapon(WeaponGrip::Handgun);
    arena.player.mode = CombatMode::Ready;

    let dt = 1.0 / 60.0;
    for _ in 0..10 {
        arena.tick(true, false, false, dt);
    }
    assert_eq!(arena.locked_target_idx, Some(0));
    assert!(
        arena.player_yaw > 0.1,
        "Auto-aim must smoothly turn James toward locked enemy (+yaw), got {}",
        arena.player_yaw
    );
}

#[test]
fn test_melee_rebound_impact_clamping_paired_clips_and_exit_combo_parity() {
    let dt = 1.0 / 60.0;

    // 1. Wooden Plank Light (`0x171` 810..=831) hit at local frame 13 -> rebounds `815..=823`
    //    (9 frames @ `-15.0 fps`, NOT `815..=831`), returning to `Ready` when `ready_held` is true.
    let mut ctrl = CombatController::new(false, false);
    ctrl.equip_weapon(WeaponGrip::WoodenPlank);
    ctrl.shoulder_side = 0;
    ctrl.mode = CombatMode::Swing;
    ctrl.is_heavy_attack = false;
    ctrl.active_attack = Some(ATK_PLANK_LIGHT);
    ctrl.anim_frame = 13.0;
    ctrl.trigger_rebound(Some(SE_PLANK_WALL_HIT));

    assert_eq!(ctrl.mode, CombatMode::Rebound);
    assert_eq!(ctrl.rebound_source_attack_id, Some(ATK_PLANK_LIGHT.id));
    let plank_light_rebound = ctrl
        .rebound_clip
        .expect("rebound_clip must be populated on trigger_rebound");
    assert_eq!(plank_light_rebound.start_frame, 815);
    assert_eq!(plank_light_rebound.end_frame, 823);
    assert_eq!(plank_light_rebound.frame_count(), 9);
    assert!((plank_light_rebound.fps - (-15.0)).abs() < 1e-4);
    assert_eq!(ctrl.clip_length, 9.0);
    assert!((ctrl.anim_speed - 1024.0).abs() < 1e-3);

    // Advance until rebound completes while `ready_held = true` -> returns to `CombatMode::Ready`.
    for _ in 0..60 {
        ctrl.handle_combat_inputs(true, false, false, false, dt);
        if ctrl.mode != CombatMode::Rebound {
            break;
        }
    }
    assert_eq!(
        ctrl.mode,
        CombatMode::Ready,
        "Plank rebound must return to Ready when ready_held is true"
    );
    assert!(ctrl.rebound_clip.is_none());
    assert!(ctrl.rebound_source_attack_id.is_none());

    // 2. Wooden Plank Light rebound with action_pressed during rebound chains into Combo (`ATK_PLANK_COMBO`)!
    ctrl.shoulder_side = 0;
    ctrl.mode = CombatMode::Swing;
    ctrl.is_heavy_attack = false;
    ctrl.active_attack = Some(ATK_PLANK_LIGHT);
    ctrl.anim_frame = 13.0;
    ctrl.trigger_rebound(None);
    // Press attack on tick 1 of rebound (`shBattleRequestNextAttackIsOk` with `is_rebounding = true`).
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert!(
        ctrl.combo_requested,
        "Action press during Plank Light rebound must buffer combo"
    );
    for _ in 0..60 {
        ctrl.handle_combat_inputs(true, false, false, false, dt);
        if ctrl.mode != CombatMode::Rebound {
            break;
        }
    }
    assert_eq!(ctrl.mode, CombatMode::Swing);
    assert_eq!(ctrl.shoulder_side, 1);
    assert_eq!(
        ctrl.active_attack.map(|a| a.id),
        Some(ATK_PLANK_COMBO.id),
        "Buffered combo during Plank Light rebound must chain into ATK_PLANK_COMBO"
    );
    assert!(ctrl.rebound_clip.is_none());

    // 3. Wooden Plank Heavy (`0x17b` 876..=903) hit at frame 9 -> rebounds `876..=885` (`0x17c` Heavy rebound).
    ctrl.shoulder_side = 0;
    ctrl.mode = CombatMode::Swing;
    ctrl.is_heavy_attack = true;
    ctrl.active_attack = Some(ATK_PLANK_HEAVY);
    ctrl.anim_frame = 9.0;
    ctrl.trigger_rebound(None);
    let plank_heavy_rebound = ctrl.rebound_clip.expect("plank heavy rebound clip");
    assert_eq!(
        plank_heavy_rebound.start_frame,
        WoodenPlankClips::REBOUND_HEAVY_R.start_frame
    );
    assert_eq!(plank_heavy_rebound.start_frame, 876);
    assert_eq!(plank_heavy_rebound.end_frame, 885);
    assert_eq!(plank_heavy_rebound.frame_count(), 10);
    assert!((plank_heavy_rebound.fps - (-15.0)).abs() < 1e-4);

    // 4. Steel Pipe Lunge (`0x1af` 942..=971 -> `0x1b0` `REBOUND_LUNGE_R`) &
    //    Overhead (`0x1a9` 877..=911 -> `0x1aa` `REBOUND_OVERHEAD_R`) clamp `end_frame` to impact frame.
    let pipe_lunge = resolve_rebound_clip_from_impact(
        WeaponGrip::SteelPipe,
        Some(ATK_PIPE_LUNGE.id),
        false,
        0,
        10.0,
    );
    assert_eq!(
        pipe_lunge.start_frame,
        SteelPipeClips::REBOUND_LUNGE_R.start_frame
    );
    assert_eq!(pipe_lunge.start_frame, 942);
    assert_eq!(pipe_lunge.end_frame, 952);
    assert!((pipe_lunge.fps - SteelPipeClips::REBOUND_LUNGE_R.fps).abs() < 1e-4);

    let pipe_overhead = resolve_rebound_clip_from_impact(
        WeaponGrip::SteelPipe,
        Some(ATK_PIPE_OVERHEAD.id),
        true,
        0,
        14.0,
    );
    assert_eq!(
        pipe_overhead.start_frame,
        SteelPipeClips::REBOUND_OVERHEAD_R.start_frame
    );
    assert_eq!(pipe_overhead.start_frame, 877);
    assert_eq!(pipe_overhead.end_frame, 891);
    assert!((pipe_overhead.fps - SteelPipeClips::REBOUND_OVERHEAD_R.fps).abs() < 1e-4);

    // 5. Paired left/right Great Knife Overhead (`0x1d2`/`0x1d0`) & Chainsaw Thrust (`0x23c`/`0x23a`).
    assert_eq!(
        melee_rebound_clip_for(
            WeaponGrip::GreatKnife,
            Some(ATK_GREAT_KNIFE_OVERHEAD_1.id),
            true,
            0
        ),
        GreatKnifeClips::REBOUND_OVERHEAD_R
    );
    assert_eq!(
        melee_rebound_clip_for(
            WeaponGrip::GreatKnife,
            Some(ATK_GREAT_KNIFE_OVERHEAD_2.id),
            true,
            1
        ),
        GreatKnifeClips::REBOUND_OVERHEAD_L
    );
    assert_eq!(
        melee_rebound_clip_for(WeaponGrip::Chainsaw, Some(ATK_CHAINSAW_THRUST.id), true, 0),
        ChainsawClips::REBOUND_THRUST_R
    );
    assert_eq!(
        melee_rebound_clip_for(WeaponGrip::Chainsaw, Some(ATK_CHAINSAW_THRUST.id), true, 1),
        ChainsawClips::REBOUND_THRUST_L
    );
}
