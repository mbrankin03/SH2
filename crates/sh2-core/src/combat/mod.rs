//! Authentic Silent Hill 2 combat and weapon mechanics (PS2/PC 1:1 parity).
//!
//! # Parity & Ground Truth References
//! - **`SLUS_202.28` (`docs/decomp/slus/Chacter/`):**
//!   - `sh_character_battle.c`: `shBattleAttackByHumanGunshotTypeA` (`0x00120cf0`),
//!     `shBattleAttackByHumanGunshotTypeB` (`0x00120f30`), `shBattleAttackByHumanFightType` (`0x00121370`),
//!     `shGetHumanAttackSprayPos` (`0x00121630`), `shBattleAttackByHumanFog` (`0x00121a40`),
//!     `shBattleAttackByHumanFinish` (`0x00121f40`), `shBattleExecAttackQueue` (`0x00123760`).
//!   - `sh_character_status.c`: `shBattleGetTargetEnemy` (`0x00124390`),
//!     `shBattleChangeTargetEnemy` (`0x001244d0`), `shBattleGetNearDeadlyTargetEnemy` (`0x00124800`).
//!   - `m3_play.c`: `PlayerCheckHuggingAttack` (`0x00110070`), `PlayerChectGuardSuccess` (`0x001101d0`),
//!     `PlayerRequestAttack` (`0x00110530`).
//!   - `m3_play_common.c`: `PlayerCheckHuggingButton` (`0x0021c360`), `PlayerCheckAimingToEnemy` (`0x0021c7a0`),
//!     `PlayerCheckAttack` (`0x0021c920`), `upper_attack` (`0x0021ef50`).
//! - **`sh2pc.exe` Director's Cut (`docs/decomp/sh2pc/`):**
//!   - `0x00629000` / `0x006ec380`: Complete 72-entry `sh2_attack_list` (with +6 Born From a Wish shift).
//!   - `0x005340b0` (`PlayerCheckHuggingAttack`), `0x00534210` (`PlayerChectGuardSuccess`),
//!     `0x005343a0` (`PlayerRequestAttack`), `0x00543bc0` (Shotgun), `0x00543ec0` (Melee multi-hit).

pub mod arena;
pub mod attack_list;
pub mod combo_gate;
pub mod controller;
pub mod debug_hitboxes;
pub mod enemy_attack;
pub mod grapple;
pub mod hitboxes;
pub mod targeting;
pub mod weapon_ray;

pub use arena::CombatArena;
pub use attack_list::{
    get_attack_spec, is_continuous_weapon_sfx, resolve_enemy_hit_sfx, AttackDispatchKind,
    AttackSpec, HyperSprayColor, WeaponGrip, ATK_CHAINSAW_LIGHT, ATK_CHAINSAW_THRUST,
    ATK_GREAT_KNIFE_OVERHEAD_1, ATK_GREAT_KNIFE_OVERHEAD_2, ATK_GREAT_KNIFE_SWING_1,
    ATK_GREAT_KNIFE_SWING_2, ATK_HANDGUN, ATK_HANDGUN_STANDING, ATK_HUNTING_RIFLE,
    ATK_HYPER_SPRAY_1, ATK_HYPER_SPRAY_2, ATK_KICKS, ATK_MARIA_CLEAVER_COMBO,
    ATK_MARIA_CLEAVER_HEAVY, ATK_MARIA_CLEAVER_LIGHT, ATK_MARIA_REVOLVER_1, ATK_MARIA_REVOLVER_2,
    ATK_PIPE_COMBO, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO,
    ATK_PLANK_HEAVY, ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS, SE_CHAINSAW_ATTACK,
    SE_CHAINSAW_ATTACK_REV, SE_CHAINSAW_ENEMY_HIT, SE_CHAINSAW_IDLE_START, SE_CHAINSAW_WALL_HIT,
    SE_FIREARM_RELOAD, SE_GREAT_KNIFE_WALL_HIT, SE_HANDGUN_DRY_FIRE, SE_HANDGUN_SHOT,
    SE_HYPER_SPRAY_SHOT, SE_MELEE_SWISH, SE_PIPE_OR_FINISH, SE_PIPE_WALL_HIT, SE_PLANK_SWING,
    SE_PLANK_WALL_HIT, SE_RIFLE_DRY_FIRE, SE_RIFLE_SHOT, SE_SHOTGUN_DRY_FIRE, SE_SHOTGUN_SHOT,
    SE_STOMP_ENEMY_HIT, SH2_ATTACK_LIST,
};
pub use combo_gate::{request_next_attack_is_ok, resolve_combat_clip_timing};
pub use controller::{
    CombatController, CombatInputSnapshot, CombatMode, ContinuousWeaponSfxState,
    HOLD_TIMER_THRESHOLD, PS2_PRESSURE_HEAVY_THRESHOLD,
};
pub use debug_hitboxes::{
    CombatDebugSegment, CombatDebugSegmentKind, COMBAT_DEBUG_SEGMENT_CAPACITY,
    DEFAULT_COMBAT_DEBUG_SEGMENT_TTL_SECS,
};
pub use enemy_attack::{
    dispatch_enemy_attack, dispatch_enemy_attack_ex, enemy_fog_range_at_frame,
    select_enemy_dispatcher, EnemyAttackDispatcher, EnemyAttackGuardInput, EnemyAttackOutcome,
    EnemyAttackWork, GUARD_CHIP_DAMAGE_SCALE, PH_OVERHEAD_CHOP_ATTACK_ID,
};
pub use grapple::{
    compute_creature_grapple_transform, compute_grapple_coupling, get_grapple_spec, BestiaryId,
    GrappleAnchor, GrappleFacingMode, GrapplePhase, GrappleSession, GrappleSpec, PS2_HUGGING_POS,
    PS2_HURIHODOKI_TIMER, SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS,
    SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};
pub use hitboxes::{
    generate_hyper_spray_rays, generate_shotgun_cone_rays, hyper_spray_effective_range,
    CombatHitbox, CombatRng, SweptBladeQuad, HYPER_SPRAY_HALF_ANGLE_RAD,
    HYPER_SPRAY_INITIAL_SHAKES, HYPER_SPRAY_MAX_CHARGE_SECS, HYPER_SPRAY_STEP_MM,
    HYPER_SPRAY_TAPER_THRESHOLD_SECS, SHOTGUN_CONE_HALF_ANGLE_RAD, SHOTGUN_PELLET_COUNT,
};
pub use targeting::{
    aim_turn_toward_target, check_guard_success, cycle_auto_aim_target, find_near_deadly_target,
    is_guardable_attack, select_auto_aim_target, wrap_angle_pi, GuardState, TargetCandidate,
    AUTO_AIM_ANGLE_DIVISOR, AUTO_AIM_TURN_SPEED, GUARD_MIN_FACING_DELTA_RAD, MAX_TARGET_SLOTS,
    STOMP_TARGET_MAX_DIST_MM,
};
pub use weapon_ray::{
    generate_sword_sweep_rays, james_foot_ray, james_weapon_end_ray, james_weapon_start_ray,
    weapon_local_dir_890, PlayerCombatBonePose, CLSW_PERC, JAMES_KICK_BONE_INDEX,
    JAMES_KICK_LOCAL_DIR, JAMES_TRAMP_BONE_INDEX, JAMES_TRAMP_LOCAL_DIR,
};

#[cfg(test)]
mod tests {
    use super::*;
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

        // James 200mm + SCU `enSetSize` 150mm = 350mm separation
        let separation = (arena.player_position.x - arena.ai.enemies[0].position().x).abs();
        assert!(separation >= 349.0, "separation was {}", separation);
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
        arena.ai.enemies[pap_idx].snap_pose(Vec3::new(0.0, 0.0, 400.0), 0.0);
        arena.ai.enemies[pap_idx].set_attacking(true);

        arena.tick(false, false, false, dt);

        assert_eq!(arena.player.mode, CombatMode::Held);
        assert_eq!(arena.grappling_enemy_idx, Some(pap_idx));
        assert!(arena.ai.enemies[pap_idx].is_grappling_player);

        let pap_z = arena.ai.enemies[pap_idx].position().z;
        assert!((pap_z - 328.0524).abs() < 1e-2, "Pap Z was {}", pap_z);

        // 30 presses at 30 Hz drain the 1.0s Normal Abstract Daddy hold gauge
        arena.player.process_struggle_inputs(30, dt, false);
        assert_eq!(arena.player.mode, CombatMode::Hurt);

        arena.tick(false, false, false, dt);

        assert!(arena.grappling_enemy_idx.is_none());
        assert!(!arena.ai.enemies[pap_idx].is_grappling_player);
        assert!(!arena.ai.enemies[pap_idx].is_attacking());
        assert!(arena.ai.enemies[pap_idx].position().z > 328.0524 + 200.0);
        assert!(arena.ai.enemies[pap_idx].stats().flinch_timer > 0.0);
    }

    #[test]
    fn test_all_grappling_enemies_grab_and_release() {
        let dt = 1.0 / 30.0;
        // Authentic grappling enemies in SH2 (`PlayerCheckHuggingAttack` 0x00110070 / 0x005340b0):
        // Creeper (id 8) does NOT have a Type 6 hug grapple.
        assert!(get_grapple_spec(BestiaryId::Creeper).is_none());

        let test_cases = [
            (7, 4, 300.0), // Pyramid Head (53/54)
            (6, 5, 450.0), // Abstract Daddy (63/64)
            (5, 6, 350.0), // Flesh Lips (60/61)
            (8, 9, 450.0), // Mary Boss (65/66)
        ];

        for (enemy_idx, expected_id, spawn_dist) in test_cases {
            let mut arena = CombatArena::new();
            assert_eq!(arena.ai.enemies[enemy_idx].id(), expected_id);

            arena.player_position = Vec3::ZERO;
            arena.player_yaw = 0.0;
            arena.player.mode = CombatMode::Free;

            arena.ai.enemies[enemy_idx]
                .snap_pose(Vec3::new(0.0, 0.0, spawn_dist), std::f32::consts::PI);
            arena.ai.enemies[enemy_idx].set_attacking(true);

            arena.tick(false, false, false, dt);

            assert_eq!(arena.player.mode, CombatMode::Held);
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

    #[test]
    fn test_locks_locomotion_matches_ps2_lower_body_rules() {
        let mut ctrl = CombatController::new(false, false);

        // Free / Raise / Ready / Lower never lock locomotion (`lower_hold` `0x0021dc00`)
        for mode in [
            CombatMode::Free,
            CombatMode::Raise,
            CombatMode::Ready,
            CombatMode::Lower,
        ] {
            ctrl.mode = mode;
            assert!(!ctrl.locks_locomotion(), "expected {mode:?} unlocked");
        }

        // Always-locking lower-body modes (`lower_kick`, `lower_damage`, reload/rebound/recover)
        for mode in [
            CombatMode::Stomp,
            CombatMode::Hurt,
            CombatMode::Held,
            CombatMode::Dying,
            CombatMode::Dead,
            CombatMode::Reload,
            CombatMode::Rebound,
            CombatMode::Recover,
        ] {
            ctrl.mode = mode;
            assert!(ctrl.locks_locomotion(), "expected {mode:?} locked");
        }

        // Handgun Shot & light Plank/Pipe swings allow walking; Shotgun/Rifle/GreatKnife/Chainsaw
        // and heavy Plank/Pipe overhead swings lock locomotion (`lower_attack` `0x0021e7e0`).
        ctrl.mode = CombatMode::Shot;
        ctrl.weapon = WeaponGrip::Handgun;
        assert!(!ctrl.locks_locomotion());
        ctrl.weapon = WeaponGrip::Shotgun;
        assert!(ctrl.locks_locomotion());
        ctrl.weapon = WeaponGrip::HuntingRifle;
        assert!(ctrl.locks_locomotion());

        ctrl.mode = CombatMode::Swing;
        ctrl.weapon = WeaponGrip::WoodenPlank;
        ctrl.is_heavy_attack = false;
        assert!(!ctrl.locks_locomotion());
        ctrl.is_heavy_attack = true;
        assert!(ctrl.locks_locomotion());

        ctrl.weapon = WeaponGrip::SteelPipe;
        ctrl.is_heavy_attack = false;
        assert!(!ctrl.locks_locomotion());
        ctrl.is_heavy_attack = true;
        assert!(ctrl.locks_locomotion());

        ctrl.weapon = WeaponGrip::GreatKnife;
        ctrl.is_heavy_attack = false;
        assert!(ctrl.locks_locomotion());
        ctrl.weapon = WeaponGrip::Chainsaw;
        assert!(ctrl.locks_locomotion());
    }

    #[test]
    fn test_standing_scu_mkn_nse_zero_hp_enters_down_and_free_mode_stomp_finishes() {
        use crate::ai::creatures::lying_figure::LyingFigureController;
        use crate::ai::creatures::mannequin::MannequinController;
        use crate::ai::creatures::nurse::NurseController;
        use crate::ai::creatures::EnemySpecies;
        use crate::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
        use crate::ai::{ActiveEnemy, EnemyActor};

        let species_cases: [(&str, ActiveEnemy); 3] = [
            (
                "LyingFigure",
                ActiveEnemy::LyingFigure(LyingFigureController::new(
                    1,
                    Vec3::new(0.0, 0.0, 500.0),
                    0.0,
                    DifficultyLevel::Normal,
                )),
            ),
            (
                "Mannequin",
                ActiveEnemy::Mannequin(MannequinController::new(
                    2,
                    Vec3::new(0.0, 0.0, 500.0),
                    0.0,
                    DifficultyLevel::Normal,
                )),
            ),
            (
                "Nurse",
                ActiveEnemy::Nurse(NurseController::new(
                    3,
                    Vec3::new(0.0, 0.0, 500.0),
                    0.0,
                    DifficultyLevel::Normal,
                )),
            ),
        ];

        // Overkill standing hit (2000 AP) must drop SCU/MKN/NSE to 0 HP and into `Down`
        // (writhing, stompable, `!is_dead()`), NOT straight to `Dying` (`SLUS_202.28`
        // `en_scu.c:1241-1255`, `en_mkn.c:1147-1193`, `en_nse.c:559-601`).
        let lethal_standing_hit = AttackSpec {
            ap: 2000.0,
            ..ATK_SHOTGUN
        };

        for (label, controller) in species_cases {
            let mut enemy = EnemyActor::new(controller);
            assert!(matches!(
                enemy.species(),
                EnemySpecies::LyingFigure | EnemySpecies::Mannequin | EnemySpecies::Nurse
            ));
            assert!(!enemy.is_downed());
            assert!(!enemy.is_dead());

            let _ = enemy.receive_hit_with_overflow_and_rng(
                &lethal_standing_hit,
                [0.0, 1.0],
                DifficultyLevel::Normal,
                0.5,
            );

            assert!(
                enemy.is_downed(),
                "{label} dropping to 0 HP while standing must enter Down"
            );
            assert!(
                !enemy.is_dead(),
                "{label} dropping to 0 HP while standing must NOT die immediately"
            );
            assert_eq!(enemy.stats().health, 0.0);
            assert!(
                enemy.stats().down_timer > 0.0,
                "{label} must have an active down_timer while writhing"
            );

            // Stepping AI while Down at 0 HP must keep it Down (not prematurely flip to Dying).
            let target = PerceivableTarget {
                position: Vec3::ZERO,
                yaw: 0.0,
                is_flashlight_on: true,
                is_running: false,
                is_alive: true,
            };
            enemy.controller.update(
                &target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
            assert!(
                enemy.is_downed() && !enemy.is_dead(),
                "{label} must remain Down & stompable across ticks while down_timer > 0"
            );

            // `PlayerCheckAttack` (`SLUS_202.28` `0x0021c920` L393-400, 603-623):
            // Dispatch Stomp/Kick directly from `CombatMode::Free` WITHOUT holding Ready!
            let mut player = CombatController::new(false, false);
            player.weapon = WeaponGrip::WoodenPlank;
            player.enable_hold_to_stomp = false;
            assert_eq!(player.mode, CombatMode::Free);

            player.handle_combat_inputs(false, true, true, true, 1.0 / 60.0);
            assert_eq!(
                player.mode,
                CombatMode::Stomp,
                "{label}: Free-mode attack near downed enemy must dispatch Stomp without Ready"
            );
            let stomp_atk = player
                .active_attack
                .expect("stomp attack spec must be active");
            assert!(
                (31..=40).contains(&stomp_atk.id),
                "expected retail finish kick/stomp attack ID 31..=40, got {}",
                stomp_atk.id
            );

            // Landing the stomp finishes the downed enemy into `Dying` (`is_dead()`).
            let _ = enemy.receive_hit_with_overflow_and_rng(
                &stomp_atk,
                [0.0, 1.0],
                DifficultyLevel::Normal,
                0.5,
            );
            assert!(
                enemy.is_dead(),
                "{label} must transition to Dying/dead when stomped while Down"
            );
        }

        // Verify `CombatMode::Free` clears `charge_timer = -1.0` if `has_downed_enemy_nearby`
        // becomes `false` mid-charge.
        let mut player = CombatController::new(false, false);
        player.weapon = WeaponGrip::WoodenPlank;
        player.enable_hold_to_stomp = true;
        player.handle_combat_inputs(false, true, true, true, 1.0 / 60.0);
        assert_eq!(player.mode, CombatMode::Free);
        assert!(player.charge_timer >= 0.0);

        player.handle_combat_inputs(false, false, true, false, 1.0 / 60.0);
        assert_eq!(player.mode, CombatMode::Free);
        assert_eq!(
            player.charge_timer, -1.0,
            "charge_timer must reset to -1.0 when downed enemy leaves range in Free mode"
        );
    }

    #[test]
    fn test_equip_weapon_from_inventory_applies_across_active_modes_and_blocks_held_dead() {
        let mut ctrl = CombatController::new(false, false);
        for mode in [
            CombatMode::Free,
            CombatMode::Raise,
            CombatMode::Ready,
            CombatMode::Swing,
            CombatMode::Rebound,
            CombatMode::Recover,
            CombatMode::Lower,
            CombatMode::Shot,
            CombatMode::Reload,
            CombatMode::Stomp,
            CombatMode::Hurt,
        ] {
            ctrl.weapon = WeaponGrip::Handgun;
            ctrl.mode = mode;
            ctrl.active_attack = Some(ATK_PLANK_LIGHT);
            assert!(
                ctrl.equip_weapon_from_inventory(WeaponGrip::Shotgun),
                "inventory weapon swap must succeed from {mode:?}"
            );
            assert_eq!(ctrl.weapon, WeaponGrip::Shotgun);
            assert_eq!(ctrl.mode, CombatMode::Free);
            assert!(ctrl.active_attack.is_none());
        }

        for blocked_mode in [CombatMode::Held, CombatMode::Dying, CombatMode::Dead] {
            ctrl.weapon = WeaponGrip::Handgun;
            ctrl.mode = blocked_mode;
            assert!(
                !ctrl.equip_weapon_from_inventory(WeaponGrip::Chainsaw),
                "inventory weapon swap must be blocked in {blocked_mode:?}"
            );
            assert_eq!(ctrl.weapon, WeaponGrip::Handgun);
            assert_eq!(ctrl.mode, blocked_mode);
        }
    }

    #[test]
    fn test_hyper_spray_sfx_one_shot_latch_and_great_knife_run_lock() {
        let mut ctrl = CombatController::new(false, false);

        // `SLUS_202.28` `m3_play.c:554-559`: ONLY Great Knife (`DAT_003c8408 == 8`) disables running
        for weapon in [
            WeaponGrip::None,
            WeaponGrip::Handgun,
            WeaponGrip::Shotgun,
            WeaponGrip::HuntingRifle,
            WeaponGrip::HyperSpray,
            WeaponGrip::WoodenPlank,
            WeaponGrip::SteelPipe,
            WeaponGrip::Chainsaw,
            WeaponGrip::MariaRevolver,
            WeaponGrip::MariaChineseCleaver,
        ] {
            ctrl.weapon = weapon;
            assert!(
                !ctrl.prevents_running(),
                "{weapon:?} must NOT disable running"
            );
        }
        ctrl.weapon = WeaponGrip::GreatKnife;
        assert!(ctrl.prevents_running(), "GreatKnife must disable running");

        // `SLUS_202.28` `shBattleAttackByHumanFog` (`0x00121a40` L827-828, L905-911):
        // Hyper Spray `0x2b27` (`11047`) fires ONCE per continuous spray burst (not every 0.7 s).
        ctrl.weapon = WeaponGrip::HyperSpray;
        ctrl.mode = CombatMode::Ready;
        let dt = 1.0 / 60.0;
        let mut sfx_fires = 0u32;
        ctrl.handle_combat_inputs(true, true, true, false, dt);
        if ctrl.pending_sfx.take() == Some(SE_HYPER_SPRAY_SHOT) {
            sfx_fires += 1;
        }
        for _ in 0..90 {
            // 1.5 seconds of continuous held spray
            ctrl.handle_combat_inputs(true, false, true, false, dt);
            if ctrl.pending_sfx.take() == Some(SE_HYPER_SPRAY_SHOT) {
                sfx_fires += 1;
            }
        }
        assert_eq!(
            sfx_fires, 1,
            "continuous 1.5s Hyper Spray burst must emit 0x2b27 ONCE, not repeat every 0.7s"
        );

        // Release spray until back in Ready (clears `hyper_spray_sfx_played`), then start new burst
        for _ in 0..60 {
            ctrl.handle_combat_inputs(true, false, false, false, dt);
        }
        assert_eq!(ctrl.mode, CombatMode::Ready);
        assert!(!ctrl.hyper_spray_sfx_played);
        ctrl.handle_combat_inputs(true, true, true, false, dt);
        assert_eq!(ctrl.pending_sfx.take(), Some(SE_HYPER_SPRAY_SHOT));
    }

    #[test]
    fn test_continuous_weapon_sfx_matches_slus_m3_play_efect() {
        let mut ctrl = CombatController::new(false, false);

        // Chainsaw: Free/Lower -> stopped; Raise/Ready -> 0x2b24 idle (0.7); Swing -> 0x2b24 + 0x2b25 (0.7)
        ctrl.weapon = WeaponGrip::Chainsaw;
        ctrl.mode = CombatMode::Free;
        assert_eq!(
            ctrl.continuous_weapon_sfx(),
            ContinuousWeaponSfxState::default()
        );
        ctrl.mode = CombatMode::Raise;
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, Some(0.7));
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_attack_vol, None);
        ctrl.mode = CombatMode::Swing;
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, Some(0.7));
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_attack_vol, Some(0.7));
        ctrl.mode = CombatMode::Rebound;
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, Some(0.7));
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_attack_vol, None);
        ctrl.mode = CombatMode::Lower;
        assert_eq!(ctrl.continuous_weapon_sfx().chainsaw_idle_vol, None);

        // Hyper Spray: Ready -> None; Shot full charge -> 0.5; Shot 5s -> 0.25; Shot 0s -> None
        ctrl.weapon = WeaponGrip::HyperSpray;
        ctrl.mode = CombatMode::Ready;
        assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, None);
        ctrl.mode = CombatMode::Shot;
        ctrl.hyper_spray_charge = 15.0;
        assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, Some(0.5));
        ctrl.hyper_spray_charge = 5.0;
        assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, Some(0.25));
        ctrl.hyper_spray_charge = 0.0;
        assert_eq!(ctrl.continuous_weapon_sfx().hyper_spray_vol, None);

        assert!(is_continuous_weapon_sfx(SE_CHAINSAW_IDLE_START));
        assert!(is_continuous_weapon_sfx(SE_CHAINSAW_ATTACK_REV));
        assert!(is_continuous_weapon_sfx(SE_HYPER_SPRAY_SHOT));
        assert!(!is_continuous_weapon_sfx(SE_HANDGUN_SHOT));
    }

    #[test]
    fn test_chained_handgun_shots_reset_hit_and_pitch_aims_at_downed_enemy() {
        let dt = 1.0 / 60.0;

        // 1. Chained rapid-fire Handgun (`ID 1` -> `ID 2` -> `ID 2` without leaving `CombatMode::Shot`):
        //    every chained shot must reset `attack_hit_registered` and damage the enemy.
        let mut arena = CombatArena::new();
        arena.player.equip_weapon(WeaponGrip::Handgun);
        arena.player.mode = CombatMode::Ready;
        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0;
        arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 2000.0), std::f32::consts::PI);
        let initial_hp = arena.ai.enemies[0].controller.health();

        // Fire Shot 1 (`ID 1`), then press fire periodically to hit the `24..=27` / `11..=14`
        // combo windows and chain Shot 2 & Shot 3 directly in `CombatMode::Shot`.
        arena.tick_isolated(true, true, true, dt, 0);
        for tick in 0..200 {
            let press = tick > 15 && tick % 5 == 0;
            arena.tick_isolated(true, press, true, dt, 0);
            if arena.player.loaded_ammo() <= 7 {
                break;
            }
        }
        let shots_fired = 10 - arena.player.loaded_ammo();
        assert!(
            shots_fired >= 2,
            "expected at least 2 chained handgun shots, got {shots_fired}"
        );
        let total_dmg = initial_hp - arena.ai.enemies[0].controller.health();
        assert!(
            total_dmg >= 199.0,
            "chained Handgun shots must all land (expected >= 200 dmg across {shots_fired} shots, got {total_dmg})"
        );

        // 2. Classic PS2 Rail vertical pitch aiming: standing James (`muzzle.y = -1100`) must hit
        //    a downed Lying Figure (`top_y = -400..0`) at Z = 2000 mm when locked on.
        let mut arena2 = CombatArena::new();
        arena2.free_aim_mode = false;
        arena2.player.equip_weapon(WeaponGrip::Handgun);
        arena2.player.mode = CombatMode::Ready;
        arena2.player_position = Vec3::ZERO;
        arena2.player_yaw = 0.0;
        arena2.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 2000.0), 0.0);
        arena2.ai.enemies[0].force_downed(10.0);
        let downed_hp_before = arena2.ai.enemies[0].controller.health();

        arena2.tick_isolated(true, true, true, dt, 0);
        for _ in 0..45 {
            arena2.tick_isolated(true, false, false, dt, 0);
        }
        assert!(
            arena2.ai.enemies[0].controller.health() < downed_hp_before,
            "locked-on Handgun shot must pitch downward to hit downed enemy (hp stayed at {downed_hp_before})"
        );

        // 3. `PlayerCheckBothArmsAngle` (`0x00109260` L1618-1628) pitch clamp:
        //    even when standing directly over a downed enemy, Hunting Rifle ray pitch must not
        //    exceed `±0.8` rad (and Handgun must not exceed `±1.0` rad).
        let mut arena3 = CombatArena::new();
        arena3.free_aim_mode = false;
        arena3.player.equip_weapon(WeaponGrip::HuntingRifle);
        arena3.player.mode = CombatMode::Ready;
        arena3.player_position = Vec3::ZERO;
        arena3.player_yaw = 0.0;
        // Just outside the 600 mm stomp radius: `dy = 900 mm`, `horiz_dist = 450 mm` -> unclamped
        // pitch `atan2(900, 450) ≈ 1.107 rad > 0.8 rad`, which must clamp to `0.8 rad`.
        arena3.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 650.0), 0.0);
        arena3.ai.enemies[0].force_downed(10.0);
        arena3.locked_target_idx = Some(0);
        arena3.debug_hit_segments.clear();
        let mut rifle_dir = None;
        arena3.tick_isolated(true, true, true, dt, 0);
        for _ in 0..45 {
            if let Some(seg) = arena3.debug_hit_segments.iter().find(|s| {
                matches!(
                    s.kind,
                    CombatDebugSegmentKind::PlayerHit | CombatDebugSegmentKind::PlayerMiss
                )
            }) {
                rifle_dir = Some((seg.end - seg.start).normalize());
                break;
            }
            arena3.tick_isolated(true, false, false, dt, 0);
        }
        let dir = rifle_dir.expect("expected Rifle debug ray segment");
        let pitch_rad = dir.y.asin().abs();
        assert!(
            pitch_rad <= 0.8 + 1e-3,
            "Hunting Rifle pitch must clamp to <= 0.8 rad (`0x00109260`), got {pitch_rad:.4}"
        );
    }

    #[test]
    fn test_sh2_226_death_collapse_anim_and_session_reset_clears_dead_state() {
        use crate::animation::{resolve_player_combat_anim, AnimationStateKind, JamesStageClips};

        // 1. `CombatMode::Dying` & `CombatMode::Dead` resolve to `pjames_stage_anim[4]`
        //    (`aid=20010`, frames `80..=109` @ `11.25 fps` in `jms_stg_town_east.anm`).
        for mode in [CombatMode::Dying, CombatMode::Dead] {
            let cmd = resolve_player_combat_anim(WeaponGrip::WoodenPlank, mode, None, false, 0)
                .expect("Dying/Dead must resolve to a death collapse animation");
            assert_eq!(cmd.state, AnimationStateKind::Fall);
            assert_eq!(cmd.clip, JamesStageClips::DEATH_COLLAPSE);
            assert_eq!(
                cmd.anm_rel_path,
                JamesStageClips::DEATH_COLLAPSE_ANM_REL_PATH
            );
        }

        // 2. Lethal damage transitions `Free -> Dying -> Dead`, and `reset_for_session` cleanly
        //    restores saved HP and clears `CombatMode::Dead` / enemies / locks (`SH2-226` #15).
        let mut arena = CombatArena::new();
        arena.player.apply_damage(150.0, false);
        assert_eq!(arena.player.health, 0.0);
        assert_eq!(arena.player.mode, CombatMode::Dying);

        for _ in 0..240 {
            arena.tick_isolated(false, false, false, 1.0 / 60.0, 0);
            if arena.player.mode == CombatMode::Dead {
                break;
            }
        }
        assert_eq!(arena.player.mode, CombatMode::Dead);

        arena.locked_target_idx = Some(0);
        arena.player.weapon = WeaponGrip::WoodenPlank;
        arena.reset_for_session(72.5, 100.0, WeaponGrip::None);
        assert_eq!(arena.player.mode, CombatMode::Free);
        assert_eq!(arena.player.health, 72.5);
        assert_eq!(arena.player.max_health, 100.0);
        assert_eq!(arena.player.weapon, WeaponGrip::None);
        assert!(arena.locked_target_idx.is_none());
        assert!(arena.grapple_session.is_none());
        assert!(arena.ai.enemies.is_empty());

        // 3. Corrupt/0-HP save hydration guards against spawning dead on tick 1 (`SH2-226`).
        arena.reset_for_session(0.0, 100.0, WeaponGrip::None);
        assert_eq!(arena.player.health, 100.0);
        assert_eq!(arena.player.mode, CombatMode::Free);

        // 4. `player_base_max_hp` parity (`SLUS_202.28` `0x0010fcf0` / `0x002205b0` / `0x00533e80`):
        //    Beginner & Easy = 200 (James) / 160 (Maria); Normal & Hard = 100 / 80.
        use crate::config::ActionDifficulty;
        use crate::scenario::{player_base_max_hp, ScenarioKind};
        assert_eq!(
            player_base_max_hp(
                ScenarioKind::LetterFromSilentHeaven,
                ActionDifficulty::Beginner
            ),
            200.0
        );
        assert_eq!(
            player_base_max_hp(ScenarioKind::LetterFromSilentHeaven, ActionDifficulty::Easy),
            200.0
        );
        assert_eq!(
            player_base_max_hp(
                ScenarioKind::LetterFromSilentHeaven,
                ActionDifficulty::Normal
            ),
            100.0
        );
        assert_eq!(
            player_base_max_hp(ScenarioKind::LetterFromSilentHeaven, ActionDifficulty::Hard),
            100.0
        );
        assert_eq!(
            player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Beginner),
            160.0
        );
        assert_eq!(
            player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Easy),
            160.0
        );
        assert_eq!(
            player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Normal),
            80.0
        );
        assert_eq!(
            player_base_max_hp(ScenarioKind::BornFromAWish, ActionDifficulty::Hard),
            80.0
        );

        // 5. Grapple death (`CombatMode::Held -> Dying`) resets `anim_ended = false` and applies
        //    death collapse clip timing rather than skipping straight to `Dead`.
        let mut grapple_arena = CombatArena::new();
        grapple_arena.player.health = 5.0;
        grapple_arena.player.anim_ended = true;
        grapple_arena.player.enter_dying();
        assert_eq!(grapple_arena.player.mode, CombatMode::Dying);
        assert!(!grapple_arena.player.anim_ended);
        assert_eq!(grapple_arena.player.clip_length, 30.0);

        // 6. `shBattleSetSoundDamage` (`SLUS_202.28` `0x001207c0`) enemy-hit impact SFX parity.
        use crate::ai::creatures::EnemySpecies;
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::LyingFigure,
                WeaponGrip::WoodenPlank,
                false,
                false,
                0
            ),
            Some((0x2eef, 1.0))
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::LyingFigure,
                WeaponGrip::WoodenPlank,
                false,
                false,
                3
            ),
            Some((0x2ef2, 1.0))
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::LyingFigure,
                WeaponGrip::WoodenPlank,
                true,
                false,
                0
            ),
            Some((SE_STOMP_ENEMY_HIT, 0.8))
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::Mannequin,
                WeaponGrip::Chainsaw,
                false,
                false,
                0
            ),
            Some((SE_CHAINSAW_ENEMY_HIT, 0.8))
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::LyingFigure,
                WeaponGrip::HyperSpray,
                false,
                false,
                0
            ),
            None
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::PyramidHead,
                WeaponGrip::SteelPipe,
                false,
                false,
                0
            ),
            Some((0x3eef, 1.0))
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::PyramidHead,
                WeaponGrip::WoodenPlank,
                false,
                false,
                0
            ),
            Some((0x3ef0, 1.0))
        );
        assert_eq!(
            resolve_enemy_hit_sfx(
                EnemySpecies::LyingFigure,
                WeaponGrip::WoodenPlank,
                false,
                true,
                0
            ),
            None
        );
    }
}
