//! Multi-tick fire-then-stomp and back-to-back shot pipeline regression tests (`SH2-450`).

use super::*;
use sh2_core::combat::CombatInputSnapshot;

#[test]
fn fire_then_stomp_pipeline_emits_once_on_shot_and_zero_on_stomp_for_all_guns() {
    let dt = 1.0 / 60.0;
    let wall_col = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 0.0, 0.0);

    for weapon in ALL_FIREARMS {
        let mut gun_fx = GunFxSystem::default();
        let mut vfx = RuntimeVfxState::default();
        let mut rng = FxRng::new(0x5348_4500);
        let mut arena = CombatArena::new();
        arena.player.is_maria = weapon == WeaponGrip::MariaRevolver;
        arena.player.equip_weapon(weapon);
        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0;

        let mut unused = FxCounts::default();
        for _ in 0..120 {
            let prev_sd = arena.player.shot_discharged;
            let prev_seq = arena.player.attack_sequence;
            arena
                .player
                .handle_combat_inputs(true, false, false, false, dt);
            step_fx_pair(
                &mut gun_fx,
                &mut vfx,
                &mut rng,
                &arena,
                "hp202",
                true,
                prev_sd,
                prev_seq,
                Some(&wall_col),
                true,
                dt,
                &mut unused,
            );
            if arena.player.mode == CombatMode::Ready {
                break;
            }
        }
        assert_eq!(arena.player.mode, CombatMode::Ready);

        let mut shot_counts = FxCounts::default();
        for tick in 0..240 {
            let prev_sd = arena.player.shot_discharged;
            let prev_seq = arena.player.attack_sequence;
            arena
                .player
                .handle_combat_inputs(true, tick == 0, false, false, dt);
            step_fx_pair(
                &mut gun_fx,
                &mut vfx,
                &mut rng,
                &arena,
                "hp202",
                true,
                prev_sd,
                prev_seq,
                Some(&wall_col),
                true,
                dt,
                &mut shot_counts,
            );
            if arena.player.mode != CombatMode::Shot {
                break;
            }
        }
        assert_eq!(
            shot_counts.flashes, 1,
            "{weapon:?} must emit exactly 1 GunFire"
        );
        assert_eq!(
            shot_counts.smokes, GUN_SMOKE_LAYER_COUNT,
            "{weapon:?} smoke count"
        );
        assert_eq!(
            shot_counts.shells, 1,
            "{weapon:?} must eject 1 shell casing"
        );
        assert_eq!(
            shot_counts.spark_bursts, 1,
            "{weapon:?} must emit 1 spark burst"
        );
        assert_eq!(
            shot_counts.flash_lights, 1,
            "{weapon:?} must emit 1 SparkFlashLight"
        );
        assert!(
            !arena.player.shot_discharged,
            "{weapon:?} exit clears latch"
        );

        for is_heavy_stomp in [false, true] {
            gun_fx.flashes.clear();
            gun_fx.smokes.clear();
            vfx.clear_room_vfx();
            let mut stomp_counts = FxCounts::default();
            for tick in 0..180 {
                let prev_sd = arena.player.shot_discharged;
                let prev_seq = arena.player.attack_sequence;
                arena.player.handle_combat_inputs_ex(
                    CombatInputSnapshot {
                        ready_held: true,
                        action_pressed: tick == 0,
                        action_held: is_heavy_stomp && tick < 20,
                        has_downed_enemy_nearby: true,
                        ..CombatInputSnapshot::default()
                    },
                    dt,
                );
                step_fx_pair(
                    &mut gun_fx,
                    &mut vfx,
                    &mut rng,
                    &arena,
                    "hp202",
                    true,
                    prev_sd,
                    prev_seq,
                    Some(&wall_col),
                    true,
                    dt,
                    &mut stomp_counts,
                );
                if tick > 25 && arena.player.mode == CombatMode::Ready {
                    break;
                }
            }
            assert!(
                gun_fx.flashes.is_empty()
                    && gun_fx.smokes.is_empty()
                    && vfx.shell_casings.shells.is_empty()
                    && vfx.impact_sparks.sparks.is_empty()
                    && vfx.impact_sparks.flashes.is_empty(),
                "{weapon:?} stomp (heavy={is_heavy_stomp}) leaked firearm VFX"
            );
        }
    }
}

#[test]
fn tick_with_collision_input_fire_then_stomp_suppresses_all_fx_for_all_guns() {
    let dt = 1.0 / 60.0;
    let wall_col = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 0.0, 0.0);

    for weapon in ALL_FIREARMS {
        let mut gun_fx = GunFxSystem::default();
        let mut vfx = RuntimeVfxState::default();
        let mut rng = FxRng::new(0x5348_4510);
        let mut arena = CombatArena::new();
        arena.ai.enemies.clear();
        arena.player.is_maria = weapon == WeaponGrip::MariaRevolver;
        arena.player.equip_weapon(weapon);
        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0;

        let mut unused = FxCounts::default();
        for _ in 0..120 {
            let prev_sd = arena.player.shot_discharged;
            let prev_seq = arena.player.attack_sequence;
            arena.tick_with_collision_input(
                CombatInputSnapshot {
                    ready_held: true,
                    ..CombatInputSnapshot::default()
                },
                Some(&wall_col),
                dt,
            );
            step_fx_pair(
                &mut gun_fx,
                &mut vfx,
                &mut rng,
                &arena,
                "hp202",
                true,
                prev_sd,
                prev_seq,
                Some(&wall_col),
                true,
                dt,
                &mut unused,
            );
            if arena.player.mode == CombatMode::Ready {
                break;
            }
        }
        assert_eq!(arena.player.mode, CombatMode::Ready);

        // 1. Fire through `tick_with_collision_input` -> single full firearm FX burst.
        let mut shot_counts = FxCounts::default();
        for tick in 0..240 {
            let prev_sd = arena.player.shot_discharged;
            let prev_seq = arena.player.attack_sequence;
            arena.tick_with_collision_input(
                CombatInputSnapshot {
                    ready_held: true,
                    action_pressed: tick == 0,
                    ..CombatInputSnapshot::default()
                },
                Some(&wall_col),
                dt,
            );
            step_fx_pair(
                &mut gun_fx,
                &mut vfx,
                &mut rng,
                &arena,
                "hp202",
                true,
                prev_sd,
                prev_seq,
                Some(&wall_col),
                true,
                dt,
                &mut shot_counts,
            );
            if arena.player.mode != CombatMode::Shot {
                break;
            }
        }
        assert_eq!(shot_counts.flashes, 1, "{weapon:?} shot GunFire");
        assert_eq!(
            shot_counts.smokes, GUN_SMOKE_LAYER_COUNT,
            "{weapon:?} smoke"
        );
        assert_eq!(shot_counts.shells, 1, "{weapon:?} shell casing");
        assert_eq!(shot_counts.spark_bursts, 1, "{weapon:?} wall sparks");
        assert_eq!(shot_counts.flash_lights, 1, "{weapon:?} SparkFlashLight");
        assert!(
            !arena.player.shot_discharged,
            "{weapon:?} exit clears latch"
        );

        // 2. Place a real downed enemy inside stomp LOS and trigger Quick Kick & Two-Footed Stomp
        //    via `tick_with_collision_input` (no manual `has_downed_enemy_nearby` override).
        for is_heavy_stomp in [false, true] {
            arena.ai.enemies.clear();
            arena
                .ai
                .enemies
                .push(spawn_downed_lying_figure(Vec3::new(0.0, 0.0, 400.0)));
            assert!(
                arena.has_downed_enemy_at_feet_with_collision(Some(&wall_col)),
                "{weapon:?} downed enemy must be in stomp range"
            );

            gun_fx.flashes.clear();
            gun_fx.smokes.clear();
            vfx.clear_room_vfx();
            let mut saw_stomp = false;
            let mut stomp_counts = FxCounts::default();
            for tick in 0..180 {
                let prev_sd = arena.player.shot_discharged;
                let prev_seq = arena.player.attack_sequence;
                arena.tick_with_collision_input(
                    CombatInputSnapshot {
                        ready_held: true,
                        action_pressed: tick == 0,
                        action_held: is_heavy_stomp && tick < 20,
                        ..CombatInputSnapshot::default()
                    },
                    Some(&wall_col),
                    dt,
                );
                if arena.player.mode == CombatMode::Stomp {
                    saw_stomp = true;
                }
                step_fx_pair(
                    &mut gun_fx,
                    &mut vfx,
                    &mut rng,
                    &arena,
                    "hp202",
                    true,
                    prev_sd,
                    prev_seq,
                    Some(&wall_col),
                    true,
                    dt,
                    &mut stomp_counts,
                );
                if saw_stomp && arena.player.mode == CombatMode::Ready {
                    break;
                }
            }
            assert!(
                saw_stomp,
                "{weapon:?} tick_with_collision_input must enter Stomp (heavy={is_heavy_stomp})"
            );
            assert!(
                stomp_counts.flashes == 0
                    && stomp_counts.smokes == 0
                    && stomp_counts.shells == 0
                    && stomp_counts.spark_bursts == 0
                    && stomp_counts.flash_lights == 0
                    && gun_fx.flashes.is_empty()
                    && gun_fx.smokes.is_empty()
                    && vfx.shell_casings.shells.is_empty()
                    && vfx.impact_sparks.sparks.is_empty()
                    && vfx.impact_sparks.flashes.is_empty(),
                "{weapon:?} stomp via tick_with_collision_input (heavy={is_heavy_stomp}) leaked FX"
            );
        }
    }
}

#[test]
fn back_to_back_firearm_shots_emit_each_shot_for_all_guns() {
    let dt = 1.0 / 60.0;
    let wall_col = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 0.0, 0.0);
    for weapon in ALL_FIREARMS {
        let mut gun_fx = GunFxSystem::default();
        let mut vfx = RuntimeVfxState::default();
        let mut rng = FxRng::new(0x1234_5678);
        let mut arena = CombatArena::new();
        arena.player.is_maria = weapon == WeaponGrip::MariaRevolver;
        arena.player.equip_weapon(weapon);
        arena.player.mode = CombatMode::Ready;
        arena.player_position = Vec3::ZERO;
        arena.player_yaw = 0.0;

        let mut counts = FxCounts::default();
        for _shot in 0..2 {
            let mut fired = false;
            for tick in 0..240 {
                let prev_sd = arena.player.shot_discharged;
                let prev_seq = arena.player.attack_sequence;
                let press = !fired && arena.player.mode == CombatMode::Ready;
                if press {
                    fired = true;
                }
                arena
                    .player
                    .handle_combat_inputs(true, press, false, false, dt);
                step_fx_pair(
                    &mut gun_fx,
                    &mut vfx,
                    &mut rng,
                    &arena,
                    "ap01",
                    false,
                    prev_sd,
                    prev_seq,
                    Some(&wall_col),
                    true,
                    dt,
                    &mut counts,
                );
                if fired && tick > 0 && arena.player.mode == CombatMode::Ready {
                    break;
                }
            }
        }
        assert_eq!(
            counts.flashes, 2,
            "{weapon:?} must emit GunFire for both shots"
        );
        assert_eq!(
            counts.shells, 2,
            "{weapon:?} must eject shells for both shots"
        );
        assert_eq!(
            counts.spark_bursts, 2,
            "{weapon:?} must emit wall sparks for both shots"
        );
        assert_eq!(
            counts.flash_lights, 2,
            "{weapon:?} must emit SparkFlashLight for both shots"
        );
    }
}
