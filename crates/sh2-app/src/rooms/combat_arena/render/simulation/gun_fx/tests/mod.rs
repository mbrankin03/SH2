//! Unit and live-pipeline tests for `GunFire`, `GunSmoke`, and firearm ballistic VFX gating
//! (`SH2-268`, `SH2-450`).

use super::super::super::vfx::RuntimeVfxState;
use super::super::combat_step::maybe_emit_firearm_ballistic_fx;
use super::*;
use sh2_core::ai::creatures::lying_figure::LyingFigureController;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::{AttackSpec, ATK_SHOTGUN};
use sh2_core::effects::{
    GUN_FIRE_COLOR_INDOOR_GS, GUN_FIRE_COLOR_OUTDOOR_GS, GUN_FIRE_VANE_COUNT, GUN_SMOKE_LAYER_COUNT,
};

mod pipeline;

const ALL_FIREARMS: [WeaponGrip; 4] = [
    WeaponGrip::Handgun,
    WeaponGrip::Shotgun,
    WeaponGrip::HuntingRifle,
    WeaponGrip::MariaRevolver,
];

#[derive(Default)]
struct FxCounts {
    flashes: usize,
    smokes: usize,
    shells: usize,
    spark_bursts: usize,
    flash_lights: usize,
}

#[allow(clippy::too_many_arguments)]
fn step_fx_pair(
    gun_fx: &mut GunFxSystem,
    vfx: &mut RuntimeVfxState,
    rng: &mut FxRng,
    arena: &CombatArena,
    room: &str,
    flashlight_lit: bool,
    prev_sd: bool,
    prev_seq: u32,
    collision: Option<&CollisionWorld>,
    enable_spark_lights: bool,
    dt: f32,
    counts: &mut FxCounts,
) {
    let prev_flash_len = gun_fx.flashes.len();
    let prev_smoke_len = gun_fx.smokes.len();
    let prev_shell_len = vfx.shell_casings.shells.len();
    let prev_spark_len = vfx.impact_sparks.sparks.len();
    let prev_light_len = vfx.impact_sparks.flashes.len();

    step_and_emit_gun_fx(
        gun_fx,
        rng,
        arena,
        room,
        flashlight_lit,
        prev_sd,
        prev_seq,
        dt,
    );
    maybe_emit_firearm_ballistic_fx(
        vfx,
        arena,
        prev_sd,
        prev_seq,
        false,
        collision,
        enable_spark_lights,
        rng,
    );

    if gun_fx.flashes.len() > prev_flash_len {
        counts.flashes += 1;
    }
    counts.smokes += gun_fx.smokes.len().saturating_sub(prev_smoke_len);
    counts.shells += vfx
        .shell_casings
        .shells
        .len()
        .saturating_sub(prev_shell_len);
    if vfx.impact_sparks.sparks.len() > prev_spark_len {
        counts.spark_bursts += 1;
    }
    counts.flash_lights += vfx
        .impact_sparks
        .flashes
        .len()
        .saturating_sub(prev_light_len);
}

fn spawn_downed_lying_figure(pos: Vec3) -> EnemyActor {
    let mut enemy = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        99,
        pos,
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    )));
    // Overkill standing hit puts Lying Figure into writhing `Down` (`!is_dead()`), matching
    // `locomotion_and_downed.rs` (`SLUS_202.28` `en_scu.c:1241-1255`).
    let lethal_standing_hit = AttackSpec {
        ap: 2000.0,
        ..ATK_SHOTGUN
    };
    let _ = enemy.receive_hit_with_overflow_and_rng(
        &lethal_standing_hit,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    assert!(enemy.is_downed() && !enemy.is_dead());
    enemy
}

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

        let mut counts = FxCounts::default();
        step_fx_pair(
            &mut gun_fx,
            &mut vfx,
            &mut rng,
            &arena,
            "hp202",
            true,
            true,
            1,
            Some(&wall_col),
            true,
            1.0 / 60.0,
            &mut counts,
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
