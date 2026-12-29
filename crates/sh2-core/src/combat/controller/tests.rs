//! Unit tests for [`CombatController`] damage, shot-discharge lifecycle, and stomp reset parity
//! (`SH2-450`).
//!
//! # Ground Truth
//! - `SLUS_202.28` `upper_attack` (`0x0021ef50` L1392): clears `*(chara + 0x140) = 0` on exit.
//! - `SLUS_202.28` `PlayerCheckAttack` (`0x0021c920` L402, L611) -> `shBattleAttackHitCheckInit`
//!   (`0x00123130`) / `sh2pc.exe` `FUN_00556d60` (`0x00556d60` L3790, L3810) -> `FUN_00544dd0`
//!   (`0x00544dd0`): clears `*(chara + 0x140)` / `*(chara + 0x124)` on every attack & kick/stomp.

use super::*;

const ALL_FIREARMS: [WeaponGrip; 4] = [
    WeaponGrip::Handgun,
    WeaponGrip::Shotgun,
    WeaponGrip::HuntingRifle,
    WeaponGrip::MariaRevolver,
];

fn expected_gunshot_sfx(weapon: WeaponGrip) -> u32 {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => SE_HANDGUN_SHOT,
        WeaponGrip::Shotgun => SE_SHOTGUN_SHOT,
        WeaponGrip::HuntingRifle => SE_RIFLE_SHOT,
        _ => unreachable!("non-firearm passed to expected_gunshot_sfx"),
    }
}

fn ready_weapon(ctrl: &mut CombatController, weapon: WeaponGrip, dt: f32) {
    ctrl.equip_weapon(weapon);
    for _ in 0..120 {
        ctrl.handle_combat_inputs(true, false, false, false, dt);
        if ctrl.mode == CombatMode::Ready {
            break;
        }
    }
    assert_eq!(ctrl.mode, CombatMode::Ready, "{weapon:?} failed to ready");
}

#[test]
fn test_fog_spray_flinches_player_1_to_1_per_player_check_damage() {
    let mut ctrl = CombatController::new(false, false);
    ctrl.weapon = WeaponGrip::WoodenPlank;
    ctrl.mode = CombatMode::Swing;
    ctrl.active_attack = Some(ATK_PLANK_LIGHT);
    let initial_hp = ctrl.health;

    ctrl.apply_damage(10.0, true);
    assert_eq!(ctrl.mode, CombatMode::Hurt);
    assert!(ctrl.active_attack.is_none());
    assert!((ctrl.health - (initial_hp - 10.0)).abs() < 1e-4);
    assert!(ctrl.pending_sfx.is_some());
}

#[test]
fn firearm_shot_exit_and_stomp_clear_shot_discharged_for_all_guns() {
    let dt = 1.0 / 60.0;
    for weapon in ALL_FIREARMS {
        for is_two_footed_stomp in [false, true] {
            let mut ctrl = CombatController::new(false, weapon == WeaponGrip::MariaRevolver);
            ready_weapon(&mut ctrl, weapon, dt);

            let ammo_before = ctrl.loaded_ammo();
            ctrl.handle_combat_inputs(true, true, false, false, dt);
            assert_eq!(ctrl.mode, CombatMode::Shot, "{weapon:?} must enter Shot");

            let mut saw_discharge = false;
            let mut saw_shot_sfx = false;
            for _ in 0..240 {
                ctrl.handle_combat_inputs(true, false, false, false, dt);
                if ctrl.pending_sfx == Some(expected_gunshot_sfx(weapon)) {
                    saw_shot_sfx = true;
                }
                if ctrl.shot_discharged {
                    saw_discharge = true;
                }
                if ctrl.mode != CombatMode::Shot {
                    break;
                }
            }

            assert!(saw_discharge, "{weapon:?} must discharge during Shot");
            assert!(saw_shot_sfx, "{weapon:?} must emit gunshot SFX during Shot");
            assert_eq!(
                ctrl.mode,
                CombatMode::Ready,
                "{weapon:?} must exit to Ready"
            );
            assert_eq!(ctrl.loaded_ammo(), ammo_before - 1);
            assert!(
                !ctrl.shot_discharged,
                "{weapon:?} must clear shot_discharged when exiting CombatMode::Shot"
            );

            // Trigger Quick Kick or Two-Footed Stomp with a downed enemy nearby.
            let ammo_before_stomp = ctrl.loaded_ammo();
            ctrl.handle_combat_inputs_ex(
                CombatInputSnapshot {
                    ready_held: true,
                    action_pressed: true,
                    action_held: is_two_footed_stomp,
                    has_downed_enemy_nearby: true,
                    attack_pressure: Some(if is_two_footed_stomp { 0xFF } else { 0x40 }),
                    ..CombatInputSnapshot::default()
                },
                dt,
            );
            // Hold through tap/hold threshold when Sh2eeTapHold is active.
            for _ in 0..20 {
                if ctrl.mode == CombatMode::Stomp {
                    break;
                }
                ctrl.handle_combat_inputs_ex(
                    CombatInputSnapshot {
                        ready_held: true,
                        action_held: is_two_footed_stomp,
                        has_downed_enemy_nearby: true,
                        ..CombatInputSnapshot::default()
                    },
                    dt,
                );
            }
            assert_eq!(
                ctrl.mode,
                CombatMode::Stomp,
                "{weapon:?} stomp={is_two_footed_stomp} must enter Stomp"
            );
            assert_eq!(ctrl.is_heavy_attack, is_two_footed_stomp);
            assert!(!ctrl.shot_discharged);

            // Run the entire stomp and verify zero gunshot side effects.
            let mut saw_grunt = false;
            for _ in 0..180 {
                ctrl.handle_combat_inputs(true, false, false, true, dt);
                assert!(
                    !ctrl.shot_discharged,
                    "{weapon:?} must never latch shot_discharged during Stomp"
                );
                assert_ne!(
                    ctrl.pending_sfx,
                    Some(expected_gunshot_sfx(weapon)),
                    "{weapon:?} must never emit gunshot SFX during Stomp"
                );
                assert_eq!(
                    ctrl.muzzle_flash_timer, 0.0,
                    "{weapon:?} must never arm muzzle_flash_timer during Stomp"
                );
                if ctrl.pending_sfx == Some(SE_KICK_STOMP_GRUNT) {
                    saw_grunt = true;
                }
                if ctrl.mode != CombatMode::Stomp {
                    break;
                }
            }
            assert!(saw_grunt, "{weapon:?} stomp must emit kick/stomp grunt");
            assert_eq!(
                ctrl.loaded_ammo(),
                ammo_before_stomp,
                "{weapon:?} stomp must never deduct ammo"
            );
        }
    }
}

#[test]
fn defense_in_depth_start_methods_clear_stale_shot_discharged() {
    for weapon in ALL_FIREARMS {
        let mut ctrl = CombatController::new(false, weapon == WeaponGrip::MariaRevolver);
        ctrl.weapon = weapon;

        for is_stomp in [false, true] {
            ctrl.shot_discharged = true;
            ctrl.start_stomp(is_stomp);
            assert!(!ctrl.shot_discharged, "{weapon:?} start_stomp({is_stomp})");
        }

        ctrl.shot_discharged = true;
        ctrl.start_reload();
        assert!(!ctrl.shot_discharged, "{weapon:?} start_reload");

        ctrl.shot_discharged = true;
        ctrl.start_firearm_shot();
        assert!(!ctrl.shot_discharged, "{weapon:?} start_firearm_shot");
    }

    let mut melee = CombatController::new(false, false);
    melee.weapon = WeaponGrip::SteelPipe;
    melee.shot_discharged = true;
    melee.start_pipe_lunge();
    assert!(!melee.shot_discharged, "start_pipe_lunge");

    melee.shot_discharged = true;
    melee.start_melee_attack(false, false, false, 2);
    assert!(!melee.shot_discharged, "start_melee_attack");

    let mut spray = CombatController::new(false, false);
    spray.weapon = WeaponGrip::HyperSpray;
    spray.shot_discharged = true;
    spray.start_hyper_spray(false);
    assert!(!spray.shot_discharged, "start_hyper_spray(false)");

    spray.shot_discharged = true;
    spray.start_hyper_spray(true);
    assert!(!spray.shot_discharged, "start_hyper_spray(true)");
}

#[test]
fn hyper_spray_shot_exit_clears_stale_shot_discharged() {
    let dt = 1.0 / 60.0;
    let mut ctrl = CombatController::new(false, false);
    ctrl.weapon = WeaponGrip::HyperSpray;
    ctrl.start_hyper_spray(false);
    ctrl.shot_discharged = true;

    for _ in 0..240 {
        ctrl.handle_combat_inputs(true, false, false, false, dt);
        if ctrl.mode != CombatMode::Shot {
            break;
        }
    }
    assert_eq!(ctrl.mode, CombatMode::Ready);
    assert!(!ctrl.shot_discharged);
}
