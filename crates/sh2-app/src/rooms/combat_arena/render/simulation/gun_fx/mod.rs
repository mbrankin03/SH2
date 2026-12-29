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
mod tests;
