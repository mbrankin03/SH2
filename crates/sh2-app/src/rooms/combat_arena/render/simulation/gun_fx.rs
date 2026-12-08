//! Runtime firearm discharge wiring for `Effect/ef_stage.c` GunFire & GunSmoke VFX (`SH2-268`).
//!
//! Connects fixed 60 Hz `CombatArena` firearm discharges (`shot_discharged` on `first_hit_frame`)
//! to [`sh2_core::effects::GunFxSystem`], resolving exact barrel origin & direction via
//! `shGetJamesWeaponEndPos` (`SLUS_202.28` `0x00120540` -> `shGetJamesWeaponPos` `0x00120220`)
//! and outdoor lighting state via `BgIsOut` (`SLUS_202.28` `0x001b0cd0`).

use glam::Vec3;
use sh2_core::combat::{james_weapon_end_ray, CombatArena, WeaponGrip};
use sh2_core::effects::{FxRng, GunFxSystem, GunFxWeaponKind};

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

    let just_discharged = arena.player.shot_discharged
        && (!prev_shot_discharged || arena.player.attack_sequence != prev_attack_sequence);
    if !just_discharged {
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
    use super::*;
    use sh2_core::effects::{
        GUN_FIRE_COLOR_INDOOR_GS, GUN_FIRE_COLOR_OUTDOOR_GS, GUN_FIRE_VANE_COUNT,
        GUN_SMOKE_LAYER_COUNT,
    };

    #[test]
    fn firearm_discharge_spawns_and_advances_gun_fx() {
        let mut gun_fx = GunFxSystem::default();
        let mut rng = FxRng::new(0x5348_3268);
        let mut arena = CombatArena::new();
        arena.player.weapon = WeaponGrip::Shotgun;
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
}
