use super::super::*;
use glam::Vec3;

#[test]
fn test_combat_controller_initialization() {
    let combat = CombatController::new(false, false);
    assert_eq!(combat.health, 100.0);
    assert_eq!(combat.max_health, 100.0);
    assert_eq!(combat.weapon, WeaponGrip::WoodenPlank);
    assert_eq!(combat.mode, CombatMode::Free);
    assert_eq!(combat.loaded_rounds[0], 10);
    assert_eq!(combat.loaded_rounds[1], 6);
    assert_eq!(combat.loaded_rounds[2], 4);
}

#[test]
fn test_ammo_consumption_and_reload() {
    let mut combat = CombatController::new(false, false);
    combat.equip_weapon(WeaponGrip::Handgun);
    assert_eq!(combat.loaded_ammo(), 10);
    assert_eq!(combat.spare_ammo(), 30);

    for _ in 0..10 {
        assert!(combat.consume_ammo());
    }
    assert_eq!(combat.loaded_ammo(), 0);
    assert!(!combat.consume_ammo());

    let reloaded = combat.execute_reload();
    assert_eq!(reloaded, 10);
    assert_eq!(combat.loaded_ammo(), 10);
    assert_eq!(combat.spare_ammo(), 20);
}

#[test]
fn test_low_health_indicator_formula() {
    let mut combat = CombatController::new(false, false);
    let dt = 1.0 / 60.0;

    assert_eq!(combat.update_low_health_alpha(dt), 0.0);

    combat.health = 25.0;
    let alpha = combat.update_low_health_alpha(dt);
    assert!(alpha > 0.5 && alpha <= 1.0);
}

#[test]
fn test_grab_struggle_meter_zero_passive_decay() {
    let mut combat = CombatController::new(false, false);
    combat.apply_grab(1.0);
    assert_eq!(combat.mode, CombatMode::Held);

    // Zero button presses -> ZERO passive decay (`PlayerCheckHuggingButton` 0x0021c360)
    combat.process_struggle_inputs(0, 1.0 / 30.0, false);
    assert_eq!(combat.struggle_meter, 1.0);
    assert_eq!(combat.mode, CombatMode::Held);

    // 30 button presses at 30 Hz (dt = 1/30) drain exactly 1.0 second
    combat.process_struggle_inputs(30, 1.0 / 30.0, false);
    assert_eq!(combat.struggle_meter, 0.0);
    assert_eq!(combat.mode, CombatMode::Hurt);
}

#[test]
fn test_tap_vs_hold_attack_states() {
    let mut combat = CombatController::new(false, false);
    let dt = 1.0 / 60.0;

    combat.handle_combat_inputs(true, false, false, false, dt);
    combat.mode = CombatMode::Ready;

    // Quick tap (< 0.2s) -> Light swing
    combat.handle_combat_inputs(true, true, true, false, dt);
    combat.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(combat.mode, CombatMode::Swing);
    assert!(!combat.is_heavy_attack);
    assert_eq!(combat.active_attack.unwrap().id, ATK_PLANK_LIGHT.id);

    // 0.2s hold -> Heavy downswing
    combat.mode = CombatMode::Ready;
    combat.handle_combat_inputs(true, true, true, false, dt);
    for _ in 0..15 {
        combat.handle_combat_inputs(true, false, true, false, dt);
    }
    assert_eq!(combat.mode, CombatMode::Swing);
    assert!(combat.is_heavy_attack);
    assert_eq!(combat.active_attack.unwrap().id, ATK_PLANK_HEAVY.id);
}

#[test]
fn test_combat_arena_melee_and_gun_hit_resolution() {
    let mut arena = CombatArena::new();
    let dt = 1.0 / 60.0;

    assert_eq!(arena.ai.enemies.len(), 9);
    assert_eq!(arena.ai.enemies[0].stats().health, 700.0);

    // 1. Ready handgun and fire raycast at Lying Figure in front (Z=1500)
    // First standing shot is `ATK_HANDGUN_STANDING` (ID 1, `first_hit_frame = 15`);
    // ammo/muzzle-flash/SFX fire on `first_hit_frame` (`0x00120cf0` L439-469).
    arena.player.equip_weapon(WeaponGrip::Handgun);
    arena.player.mode = CombatMode::Ready;

    arena.tick(true, true, true, dt);
    assert_eq!(arena.player.mode, CombatMode::Shot);
    assert_eq!(
        arena.player.active_attack.unwrap().id,
        ATK_HANDGUN_STANDING.id
    );
    assert_eq!(arena.player.pending_sfx, None);

    arena.player.anim_frame = 15.0;
    arena.tick(true, false, false, dt);
    assert_eq!(arena.player.pending_sfx, Some(SE_HANDGUN_SHOT));
    assert_eq!(arena.ai.enemies[0].stats().health, 580.0);

    arena.player.anim_ended = true;
    arena.tick(true, false, false, dt);
    assert_eq!(arena.player.mode, CombatMode::Ready);

    // 2. Move Lying Figure within authentic Wooden Plank swept blade reach
    // (weapon_origin Z=200 + max_range 350 = 550mm; enemy at Z=500mm)
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 500.0), 0.0);
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;

    arena.tick(true, true, true, dt);
    for _ in 0..15 {
        arena.tick(true, false, true, dt);
    }
    assert_eq!(arena.player.mode, CombatMode::Swing);
    assert!(arena.player.is_heavy_attack);

    arena.player.anim_frame = 8.0;
    arena.attack_hit_registered = false;
    arena.tick(true, false, false, dt);
    assert_eq!(arena.ai.enemies[0].stats().health, 440.0);
}

#[test]
fn test_downed_enemy_stomp_finish() {
    let mut arena = CombatArena::new();
    let dt = 1.0 / 60.0;

    arena.ai.enemies[0].force_downed(10.0);
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 300.0), 0.0);
    assert!(arena.has_downed_enemy_at_feet());

    arena.player.equip_weapon(WeaponGrip::Handgun);
    arena.player.mode = CombatMode::Ready;

    arena.tick(true, true, true, dt);
    for _ in 0..15 {
        arena.tick(true, false, true, dt);
    }
    assert_eq!(arena.player.mode, CombatMode::Stomp);
    assert!(arena.player.active_attack.is_some());

    arena.player.anim_frame = 3.0;
    arena.attack_hit_registered = false;
    arena.tick(true, false, true, dt);
    assert!(arena.ai.enemies[0].is_dead());
}

#[test]
fn test_enemy_player_and_enemy_enemy_collision_separation() {
    let mut arena = CombatArena::new();
    arena.player_position = Vec3::ZERO;
    arena.ai.enemies[0].snap_pose(Vec3::new(100.0, 0.0, 0.0), 0.0);
    let initial_player_x = arena.player_position.x;
    let initial_enemy_x = arena.ai.enemies[0].position().x;

    arena.resolve_character_separations();

    // James `JAMES_MOVE_RADIUS` (175mm, `0x00107d40` / `0x00142c80`) + SCU `enSetSize` 150mm = 325mm separation
    let separation = (arena.player_position.x - arena.ai.enemies[0].position().x).abs();
    assert!(separation >= 324.0, "separation was {}", separation);
    assert!(arena.player_position.x < initial_player_x);
    assert!(arena.ai.enemies[0].position().x > initial_enemy_x);

    arena.ai.enemies[1].snap_pose(Vec3::new(1000.0, 0.0, 0.0), 0.0);
    arena.ai.enemies[3].snap_pose(Vec3::new(1100.0, 0.0, 0.0), 0.0);
    arena.resolve_character_separations();

    // MKN 150mm + NSE 150mm = 300mm separation
    let enemy_sep = (arena.ai.enemies[1].position().x - arena.ai.enemies[3].position().x).abs();
    assert!(enemy_sep >= 299.0, "enemy_sep was {}", enemy_sep);
}

#[test]
fn test_grapple_binding_anchor_and_breakout_recoil() {
    let mut arena = CombatArena::new();
    let dt = 1.0 / 30.0;

    let pap_idx = 6;
    assert_eq!(arena.ai.enemies[pap_idx].id(), 5);

    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;
    // Place Abstract Daddy facing James (`yaw = PI`) at `z = 400.0 mm`.
    arena.ai.enemies[pap_idx].snap_pose(Vec3::new(0.0, 0.0, 400.0), std::f32::consts::PI);
    arena.ai.enemies[pap_idx].set_attacking(true);

    // Tick through `prev_weapon_tip` seeding + Abstract Daddy `63` `10.0 AP` Strike latch +
    // `PlayerCheckHuggedPos` slew (`250 mm/s`, `sh2pc_00550000.c:5020`) to
    // `enemy.pos + RotY(PI) * PS2_HUGGING_POS[2]` (`z = 328.0524 mm` separation).
    for _ in 0..35 {
        arena.tick(false, false, false, dt);
    }

    assert_eq!(arena.player.mode, CombatMode::Held);
    assert!(
        arena.player.health <= 90.0 + 1e-3,
        "Expected initial 10.0 AP strike deduction before hold, got hp={}",
        arena.player.health
    );
    assert_eq!(arena.grappling_enemy_idx, Some(pap_idx));
    assert!(arena.ai.enemies[pap_idx].is_grappling_player);

    let sep_z = (arena.ai.enemies[pap_idx].position().z - arena.player_position.z).abs();
    assert!(
        (sep_z - 328.0524).abs() < 1e-2,
        "Expected PlayerCheckHuggedPos separation 328.0524 mm, got {sep_z}"
    );

    // 30 presses at 30 Hz drain the 1.0s Normal Abstract Daddy hold gauge
    arena.player.process_struggle_inputs(30, dt, false);
    assert_eq!(arena.player.mode, CombatMode::Hurt);

    let pap_z_before_recoil = arena.ai.enemies[pap_idx].position().z;
    arena.tick(false, false, false, dt);

    assert!(arena.grappling_enemy_idx.is_none());
    assert!(!arena.ai.enemies[pap_idx].is_grappling_player);
    assert!(!arena.ai.enemies[pap_idx].is_attacking());
    // No fabricated 250 mm enemy teleport on breakout (`sh2pc.exe` uses release clip + flinch);
    // only weighted `cl_collect_chara_all` separation of the 272 mm cylinder overlap occurs.
    let pap_delta_z = arena.ai.enemies[pap_idx].position().z - pap_z_before_recoil;
    assert!(
        (0.0..120.0).contains(&pap_delta_z),
        "Expected only weighted cylinder separation (<120 mm, no 250 mm teleport), got {pap_delta_z}"
    );
    assert!(arena.ai.enemies[pap_idx].stats().flinch_timer > 0.0);
}

#[test]
fn test_all_grappling_enemies_grab_and_release() {
    let dt = 1.0 / 30.0;
    // Authentic grappling enemies in SH2 (`PlayerCheckHuggingAttack` 0x00110070 / 0x005340b0):
    // Creeper (id 8) does NOT have a Type 6 hug grapple.
    assert!(get_grapple_spec(BestiaryId::Creeper).is_none());

    let test_cases = [
        // (enemy_idx, expected_id, spawn_pos, expected_strike_ap)
        (7, 4, Vec3::new(0.0, 0.0, 200.0), 10.0_f32), // Pyramid Head (53/54, f=8..=10)
        (6, 5, Vec3::new(0.0, 0.0, 350.0), 10.0_f32), // Abstract Daddy (63/64, f=0..=19)
        (5, 6, Vec3::new(0.0, -1500.0, 200.0), 7.0_f32), // Flesh Lips ceiling boss (60/61, f=28..=31)
        (8, 9, Vec3::new(0.0, -1000.0, 250.0), 10.0_f32), // Mary Boss hovering (65/66, f=11..=14)
    ];

    for (enemy_idx, expected_id, spawn_pos, expected_ap) in test_cases {
        let mut arena = CombatArena::new();
        assert_eq!(arena.ai.enemies[enemy_idx].id(), expected_id);

        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0;
        arena.player.mode = CombatMode::Free;

        arena.ai.enemies[enemy_idx].snap_pose(spawn_pos, std::f32::consts::PI);
        arena.ai.enemies[enemy_idx].set_attacking(true);

        // Drive live ticks until the boss reaches its `first_hit_frame..=last_hit_frame` window
        // and connects through `shBattleAttackByEnemyStrike` (`0x00122550`) -> `PlayerCheckDamage`.
        for _ in 0..90 {
            arena.tick(false, false, false, dt);
            if arena.player.mode == CombatMode::Held {
                break;
            }
        }

        assert_eq!(
            arena.player.mode,
            CombatMode::Held,
            "Enemy id={expected_id} failed to initiate grapple via Strike dispatch"
        );
        assert!(
            (arena.player.health - (100.0 - expected_ap)).abs() < 1e-3,
            "Enemy id={expected_id} must deduct {expected_ap} initial strike AP before latching, got hp={}",
            arena.player.health
        );
        assert_eq!(arena.grappling_enemy_idx, Some(enemy_idx));
        assert!(arena.ai.enemies[enemy_idx].is_grappling_player);

        arena.player.process_struggle_inputs(45, dt, false);
        arena.tick(false, false, false, dt);

        assert_eq!(arena.player.mode, CombatMode::Hurt);
        assert!(arena.grappling_enemy_idx.is_none());
        assert!(!arena.ai.enemies[enemy_idx].is_grappling_player);
    }
}

#[test]
fn test_weapon_item_id_mappings_and_magazine_reload_conservation() {
    use crate::inventory::{ammo_for_firearm, firearm_for_ammo, item_metadata};

    let expected: &[(u8, WeaponGrip, &str)] = &[
        (4, WeaponGrip::Handgun, "Handgun"),
        (6, WeaponGrip::Shotgun, "Shotgun"),
        (8, WeaponGrip::HuntingRifle, "Hunting rifle"),
        (10, WeaponGrip::MariaRevolver, "Revolver"),
        (12, WeaponGrip::HyperSpray, "Hyper spray"),
        (13, WeaponGrip::WoodenPlank, "Wooden plank"),
        (14, WeaponGrip::SteelPipe, "Steel pipe"),
        (15, WeaponGrip::GreatKnife, "Great knife"),
        (16, WeaponGrip::Chainsaw, "Chainsaw"),
        (17, WeaponGrip::MariaChineseCleaver, "Chinese cleaver"),
    ];
    for &(id, grip, name) in expected {
        assert_eq!(CombatController::weapon_grip_from_item_id(id), Some(grip));
        assert_eq!(CombatController::weapon_grip_to_item_id(grip), Some(id));
        assert_eq!(item_metadata(id).unwrap().name, name);
    }

    for (gun_id, ammo_id) in [(4, 5), (6, 7), (8, 9), (10, 11)] {
        assert_eq!(ammo_for_firearm(gun_id), Some(ammo_id));
        assert_eq!(firearm_for_ammo(ammo_id), Some(gun_id));
    }

    let mut ctrl = CombatController::new(false, false);
    ctrl.equip_weapon(WeaponGrip::None);
    ctrl.loaded_rounds[0] = 3;
    ctrl.spare_rounds[0] = 0;
    let loaded = ctrl.load_magazine_rounds(WeaponGrip::Handgun, 5);
    assert_eq!(loaded, 5);
    assert_eq!(ctrl.loaded_rounds[0], 8);
    assert_eq!(ctrl.weapon, WeaponGrip::None);

    let loaded2 = ctrl.load_magazine_rounds(WeaponGrip::Handgun, 10);
    assert_eq!(loaded2, 2);
    assert_eq!(ctrl.loaded_rounds[0], 10);
}

#[test]
fn test_damage_mid_swing_clears_active_attack_and_prevents_phantom_hit_in_hurt() {
    let mut arena = CombatArena::new();
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;
    arena.player.mode = CombatMode::Swing;
    arena.player.active_attack = Some(ATK_PLANK_LIGHT);
    arena.player.anim_frame = ATK_PLANK_LIGHT.first_hit_frame as f32;
    arena.player.charge_timer = 0.12;
    arena.player.combo_requested = true;
    arena.player.handgun_rapid_chained = true;
    arena.player.shot_discharged = true;

    // Place Lying Figure directly in front of James inside plank range
    let idx = 0;
    arena.ai.enemies[idx].snap_pose(Vec3::new(0.0, 0.0, 450.0), std::f32::consts::PI);
    let hp_before = arena.ai.enemies[idx].controller.health();

    // Enemy damages James mid-swing -> clears active_attack & charge_timer
    arena.player.apply_damage(15.0, false);
    assert_eq!(arena.player.mode, CombatMode::Hurt);
    assert!(arena.player.active_attack.is_none());
    assert_eq!(arena.player.charge_timer, -1.0);
    assert!(!arena.player.combo_requested);
    assert!(!arena.player.handgun_rapid_chained);
    assert!(!arena.player.shot_discharged);

    // Even if a caller artificially leaves active_attack set during Hurt, step_active_attack_hits
    // must refuse to land phantom hits outside Swing/Shot/Stomp.
    arena.player.active_attack = Some(ATK_PLANK_LIGHT);
    arena.player.anim_frame = ATK_PLANK_LIGHT.first_hit_frame as f32;
    arena.tick_isolated(false, false, false, 1.0 / 60.0, idx);
    assert_eq!(arena.ai.enemies[idx].controller.health(), hp_before);
    assert!(!arena.attack_hit_registered);
    assert!(arena.prev_blade_tip.is_none());
}

#[test]
fn test_force_aggro_clears_no_damage() {
    let mut arena = CombatArena::new();
    let enemy = &mut arena.ai.enemies[0];
    enemy.stats_mut().no_damage = true;
    enemy.stats_mut().flinch_timer = 0.5;
    enemy.force_aggro();
    assert!(!enemy.stats().no_damage);
    assert_eq!(enemy.stats().flinch_timer, 0.0);
}
