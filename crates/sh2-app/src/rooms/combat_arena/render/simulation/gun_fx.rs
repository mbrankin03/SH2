//! Runtime firearm discharge wiring for `Effect/ef_stage.c` GunFire & GunSmoke VFX (`SH2-268`).
//!
//! Connects fixed 60 Hz `CombatArena` firearm discharges (`shot_discharged` on `first_hit_frame`)
//! to [`sh2_core::effects::GunFxSystem`], resolving exact barrel origin & direction via
//! `shGetJamesWeaponEndPos` (`SLUS_202.28` `0x00120540` -> `shGetJamesWeaponPos` `0x00120220`)
//! and outdoor lighting state via `BgIsOut` (`SLUS_202.28` `0x001b0cd0`).

use glam::Vec3;
use sh2_core::combat::{
    james_weapon_end_ray, CombatArena, CombatController, CombatMode, WeaponGrip,
};
use sh2_core::effects::{FxRng, GunFxSystem, GunFxWeaponKind};

/// Returns `true` strictly on the discharge tick of an active firearm shot in
/// [`CombatMode::Shot`], matching `shBattleAddEffectAttack` (`SLUS_202.28` `0x00120ca0`), which
/// is called only from `shBattleAttackByHumanGunshotTypeA` (`0x00120cf0` / `sh2pc.exe`
/// `FUN_005439b0` `0x005439b0`) and `shBattleAttackByHumanGunshotTypeB` (`0x00120f30` /
/// `sh2pc.exe` `FUN_00543bc0` `0x00543bc0`), never from `shBattleAttackByHumanFinish`
/// (`0x00121f40`) or `upper_kick` (`0x0021f510`).
#[inline]
#[must_use]
pub(super) const fn just_discharged_firearm(
    player: &CombatController,
    prev_shot_discharged: bool,
    prev_attack_sequence: u32,
) -> bool {
    matches!(player.mode, CombatMode::Shot)
        && player.weapon.is_firearm()
        && player.shot_discharged
        && (!prev_shot_discharged || player.attack_sequence != prev_attack_sequence)
}

/// Maps an equipped [`WeaponGrip`] to its `Effect/ef_stage.c` [`GunFxWeaponKind`]
/// (`GetGunFireObjectSize` `0x0013e490` / `GetGunSmokeObjectSize` `0x0013e830`).
#[must_use]
pub(super) const fn gun_fx_weapon_kind(weapon: WeaponGrip) -> Option<GunFxWeaponKind> {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => Some(GunFxWeaponKind::Handgun),
        WeaponGrip::Shotgun => Some(GunFxWeaponKind::Shotgun),
        WeaponGrip::HuntingRifle => Some(GunFxWeaponKind::Rifle),
        _ => None,
    }
}

/// Steps active `GunFire` & `GunSmoke` effects by one fixed 60 Hz tick (`tick_dt`), and when a
/// firearm discharged on this tick, spawns the 12-vane `GunFire` muzzle flash and 3 `GunSmoke`
/// layers (`SetGunFire` `0x0013c120`, `SetGunSmoke` `0x0013c250`).
#[allow(clippy::too_many_arguments)]
pub(super) fn step_and_emit_gun_fx(
    gun_fx: &mut GunFxSystem,
    rng: &mut FxRng,
    arena: &CombatArena,
    current_room: &str,
    flashlight_lit: bool,
    prev_shot_discharged: bool,
    prev_attack_sequence: u32,
    tick_dt: f32,
) {
    // Advance existing effects before spawning any new discharge on this tick so a freshly
    // spawned 1-frame `GunFire` (`0.025 s`) always survives onto the current render frame even
    // during multi-tick catch-up frames.
    gun_fx.step(tick_dt);

    if !just_discharged_firearm(&arena.player, prev_shot_discharged, prev_attack_sequence) {
        return;
    }

    let Some(gun_kind) = gun_fx_weapon_kind(arena.player.weapon) else {
        return;
    };

    let fallback_aim = arena.aim_dir_override.unwrap_or_else(|| {
        Vec3::new(arena.player_yaw.sin(), 0.0, arena.player_yaw.cos()).normalize_or(Vec3::Z)
    });
    let (muzzle_pos, muzzle_dir) = james_weapon_end_ray(
        arena.player.weapon,
        &arena.player_bone_pose,
        arena.player_position,
        fallback_aim,
        arena.aim_dir_override.is_some(),
    );
    let is_outdoor = sh2_core::fog::is_bg_out_stage_code(current_room) || arena.ai.is_outdoor;
    gun_fx.spawn_gunshot(
        muzzle_pos,
        muzzle_dir,
        gun_kind,
        is_outdoor,
        flashlight_lit,
        rng,
    );
}

#[cfg(test)]
mod tests {
    use super::super::super::vfx::RuntimeVfxState;
    use super::super::combat_step::maybe_emit_firearm_ballistic_fx;
    use super::*;
    use sh2_core::collision::CollisionWorld;
    use sh2_core::combat::CombatInputSnapshot;
    use sh2_core::effects::{
        GUN_FIRE_COLOR_INDOOR_GS, GUN_FIRE_COLOR_OUTDOOR_GS, GUN_FIRE_VANE_COUNT,
        GUN_SMOKE_LAYER_COUNT,
    };

    const ALL_FIREARMS: [WeaponGrip; 4] = [
        WeaponGrip::Handgun,
        WeaponGrip::Shotgun,
        WeaponGrip::HuntingRifle,
        WeaponGrip::MariaRevolver,
    ];

    #[test]
    fn firearm_discharge_spawns_and_advances_gun_fx() {
        let mut gun_fx = GunFxSystem::default();
        let mut rng = FxRng::new(0x5348_3268);
        let mut arena = CombatArena::new();
        arena.player.weapon = WeaponGrip::Shotgun;
        arena.player.mode = CombatMode::Shot;
        arena.player.shot_discharged = true;
        arena.player.attack_sequence = 1;
        arena.player_position = Vec3::new(1000.0, 0.0, 2000.0);
        arena.player_yaw = 0.0;

        // Indoor without flashlight -> indoor RGBA (`0x24, 0x20, 0x20, 0x26`)
        step_and_emit_gun_fx(
            &mut gun_fx,
            &mut rng,
            &arena,
            "ap01",
            false,
            false,
            0,
            1.0 / 60.0,
        );
        assert_eq!(gun_fx.flashes.len(), 1);
        assert_eq!(gun_fx.flashes[0].weapon, GunFxWeaponKind::Shotgun);
        assert_eq!(gun_fx.flashes[0].rgba_gs, GUN_FIRE_COLOR_INDOOR_GS);
        assert_eq!(gun_fx.smokes.len(), GUN_SMOKE_LAYER_COUNT);

        // Emit GPU quads via `append_gun_fx_quads` -> 12 vanes + 3 smoke puffs = 15 quads
        let mut quads = Vec::new();
        sh2_renderer::effects::append_gun_fx_quads(&gun_fx, Vec3::X, Vec3::NEG_Y, &mut quads);
        assert_eq!(quads.len(), GUN_FIRE_VANE_COUNT + GUN_SMOKE_LAYER_COUNT);

        // Next 2 ticks (no new discharge): GunFire expires after 0.025 s, GunSmoke remains active
        step_and_emit_gun_fx(
            &mut gun_fx,
            &mut rng,
            &arena,
            "ap01",
            false,
            true,
            1,
            1.0 / 60.0,
        );
        assert_eq!(gun_fx.flashes.len(), 1);
        step_and_emit_gun_fx(
            &mut gun_fx,
            &mut rng,
            &arena,
            "ap01",
            false,
            true,
            1,
            1.0 / 60.0,
        );
        assert!(gun_fx.flashes.is_empty());
        assert_eq!(gun_fx.smokes.len(), GUN_SMOKE_LAYER_COUNT);

        // Chained shot (attack_sequence increments while shot_discharged remains true) outdoors
        arena.player.weapon = WeaponGrip::HuntingRifle;
        arena.player.attack_sequence = 2;
        step_and_emit_gun_fx(
            &mut gun_fx,
            &mut rng,
            &arena,
            "cb01",
            false,
            true,
            1,
            1.0 / 60.0,
        );
        assert_eq!(gun_fx.flashes.len(), 1);
        assert_eq!(gun_fx.flashes[0].weapon, GunFxWeaponKind::Rifle);
        assert_eq!(gun_fx.flashes[0].rgba_gs, GUN_FIRE_COLOR_OUTDOOR_GS);
        assert_eq!(gun_fx.smokes.len(), GUN_SMOKE_LAYER_COUNT * 2);
    }

    #[test]
    fn melee_weapon_does_not_spawn_gun_fx() {
        let mut gun_fx = GunFxSystem::default();
        let mut rng = FxRng::new(7);
        let mut arena = CombatArena::new();
        arena.player.weapon = WeaponGrip::SteelPipe;
        arena.player.shot_discharged = true;
        arena.player.attack_sequence = 1;

        step_and_emit_gun_fx(
            &mut gun_fx,
            &mut rng,
            &arena,
            "er01",
            true,
            false,
            0,
            1.0 / 60.0,
        );
        assert!(gun_fx.flashes.is_empty());
        assert!(gun_fx.smokes.is_empty());
    }

    #[test]
    fn firearm_stomp_never_emits_fx_even_with_stale_shot_discharged() {
        let wall_col = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 0.0, 0.0);
        for weapon in ALL_FIREARMS {
            let mut gun_fx = GunFxSystem::default();
            let mut vfx = RuntimeVfxState::default();
            let mut rng = FxRng::new(0x5348_3450);
            let mut arena = CombatArena::new();
            arena.player.weapon = weapon;
            arena.player.mode = CombatMode::Stomp;
            // Defense-in-depth: even if a caller manually left `shot_discharged = true`,
            // stomping with any firearm must never emit GunFire, GunSmoke, casings, sparks,
            // or `SparkFlashLight`.
            arena.player.shot_discharged = true;
            arena.player.attack_sequence = 2;
            arena.player_position = Vec3::ZERO;
            arena.player_yaw = 0.0;

            assert!(!just_discharged_firearm(&arena.player, true, 1));
            assert!(!just_discharged_firearm(&arena.player, false, 1));

            step_and_emit_gun_fx(
                &mut gun_fx,
                &mut rng,
                &arena,
                "hp202",
                true,
                true,
                1,
                1.0 / 60.0,
            );
            maybe_emit_firearm_ballistic_fx(
                &mut vfx,
                &arena,
                true,
                1,
                false,
                Some(&wall_col),
                true,
                &mut rng,
            );

            assert!(gun_fx.flashes.is_empty(), "{weapon:?} emitted GunFire");
            assert!(gun_fx.smokes.is_empty(), "{weapon:?} emitted GunSmoke");
            assert!(
                vfx.shell_casings.shells.is_empty(),
                "{weapon:?} emitted shell casing"
            );
            assert!(
                vfx.impact_sparks.sparks.is_empty(),
                "{weapon:?} emitted bullet sparks"
            );
            assert!(
                vfx.impact_sparks.flashes.is_empty(),
                "{weapon:?} emitted SparkFlashLight"
            );
        }
    }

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

            // 1. Raise -> Ready -> Fire -> complete Shot.
            for _ in 0..120 {
                let prev_sd = arena.player.shot_discharged;
                let prev_seq = arena.player.attack_sequence;
                arena
                    .player
                    .handle_combat_inputs(true, false, false, false, dt);
                step_and_emit_gun_fx(
                    &mut gun_fx,
                    &mut rng,
                    &arena,
                    "hp202",
                    true,
                    prev_sd,
                    prev_seq,
                    dt,
                );
                maybe_emit_firearm_ballistic_fx(
                    &mut vfx,
                    &arena,
                    prev_sd,
                    prev_seq,
                    false,
                    Some(&wall_col),
                    true,
                    &mut rng,
                );
                if arena.player.mode == CombatMode::Ready {
                    break;
                }
            }
            assert_eq!(arena.player.mode, CombatMode::Ready);

            let mut shot_flashes = 0usize;
            let mut shot_smokes = 0usize;
            let mut shot_shells = 0usize;
            let mut shot_spark_bursts = 0usize;
            let mut shot_flash_lights = 0usize;
            for tick in 0..240 {
                let prev_sd = arena.player.shot_discharged;
                let prev_seq = arena.player.attack_sequence;
                arena
                    .player
                    .handle_combat_inputs(true, tick == 0, false, false, dt);
                let prev_flash_len = gun_fx.flashes.len();
                let prev_smoke_len = gun_fx.smokes.len();
                let prev_shell_len = vfx.shell_casings.shells.len();
                let prev_spark_len = vfx.impact_sparks.sparks.len();
                let prev_light_len = vfx.impact_sparks.flashes.len();
                step_and_emit_gun_fx(
                    &mut gun_fx,
                    &mut rng,
                    &arena,
                    "hp202",
                    true,
                    prev_sd,
                    prev_seq,
                    dt,
                );
                maybe_emit_firearm_ballistic_fx(
                    &mut vfx,
                    &arena,
                    prev_sd,
                    prev_seq,
                    false,
                    Some(&wall_col),
                    true,
                    &mut rng,
                );
                if gun_fx.flashes.len() > prev_flash_len {
                    shot_flashes += 1;
                }
                shot_smokes += gun_fx.smokes.len().saturating_sub(prev_smoke_len);
                shot_shells += vfx
                    .shell_casings
                    .shells
                    .len()
                    .saturating_sub(prev_shell_len);
                if vfx.impact_sparks.sparks.len() > prev_spark_len {
                    shot_spark_bursts += 1;
                }
                shot_flash_lights += vfx
                    .impact_sparks
                    .flashes
                    .len()
                    .saturating_sub(prev_light_len);
                if arena.player.mode != CombatMode::Shot {
                    break;
                }
            }
            assert_eq!(shot_flashes, 1, "{weapon:?} must emit exactly 1 GunFire");
            assert_eq!(shot_smokes, GUN_SMOKE_LAYER_COUNT, "{weapon:?} smoke count");
            assert_eq!(shot_shells, 1, "{weapon:?} must eject 1 shell casing");
            assert_eq!(shot_spark_bursts, 1, "{weapon:?} must emit 1 spark burst");
            assert_eq!(
                shot_flash_lights, 1,
                "{weapon:?} must emit 1 SparkFlashLight"
            );
            assert!(
                !arena.player.shot_discharged,
                "{weapon:?} exit clears latch"
            );

            // 2. Stomp (both Quick Kick and Two-Footed Stomp) must emit ZERO firearm FX.
            for is_heavy_stomp in [false, true] {
                gun_fx.flashes.clear();
                gun_fx.smokes.clear();
                vfx.clear_room_vfx();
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
                    step_and_emit_gun_fx(
                        &mut gun_fx,
                        &mut rng,
                        &arena,
                        "hp202",
                        true,
                        prev_sd,
                        prev_seq,
                        dt,
                    );
                    maybe_emit_firearm_ballistic_fx(
                        &mut vfx,
                        &arena,
                        prev_sd,
                        prev_seq,
                        false,
                        Some(&wall_col),
                        true,
                        &mut rng,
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
    fn back_to_back_firearm_shots_emit_each_shot_for_all_guns() {
        let dt = 1.0 / 60.0;
        for weapon in ALL_FIREARMS {
            let mut gun_fx = GunFxSystem::default();
            let mut vfx = RuntimeVfxState::default();
            let mut rng = FxRng::new(0x1234_5678);
            let mut arena = CombatArena::new();
            arena.player.is_maria = weapon == WeaponGrip::MariaRevolver;
            arena.player.equip_weapon(weapon);
            arena.player.mode = CombatMode::Ready;

            let mut flash_events = 0usize;
            let mut shell_events = 0usize;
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
                    let prev_flashes = gun_fx.flashes.len();
                    let prev_shells = vfx.shell_casings.shells.len();
                    step_and_emit_gun_fx(
                        &mut gun_fx,
                        &mut rng,
                        &arena,
                        "ap01",
                        false,
                        prev_sd,
                        prev_seq,
                        dt,
                    );
                    maybe_emit_firearm_ballistic_fx(
                        &mut vfx, &arena, prev_sd, prev_seq, false, None, false, &mut rng,
                    );
                    if gun_fx.flashes.len() > prev_flashes {
                        flash_events += 1;
                    }
                    shell_events += vfx.shell_casings.shells.len().saturating_sub(prev_shells);
                    if fired && tick > 0 && arena.player.mode == CombatMode::Ready {
                        break;
                    }
                }
            }
            assert_eq!(
                flash_events, 2,
                "{weapon:?} must emit GunFire for both shots"
            );
            assert_eq!(
                shell_events, 2,
                "{weapon:?} must eject shells for both shots"
            );
        }
    }
}
