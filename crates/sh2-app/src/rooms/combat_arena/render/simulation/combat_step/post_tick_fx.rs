//! Post-tick combat SFX draining, delayed hit SFX queue, hanging meat impulses, wall-hit
//! DualShock rumble, blood/gun VFX dispatch, and R2 attack-pressure resolution (`SH2-13`, `SH2-312`,
//! `SH2-319`, `SH2-450`, `SH2-451`).

use crate::state::AppState;

use super::super::gun_fx;
use super::{drain_tick_combat_sfx, species_emits_hit_blood_splash, CombatTickOutput};

/// Applies all post-tick combat SFX, meat-carcass impulses, wall-hit haptics, gun/blood VFX,
/// and enemy hit/death dispatch for a single 60 Hz combat arena tick.
pub(super) fn apply_post_tick_fx(
    state: &mut AppState,
    tick_dt: f32,
    prev_shot_discharged: bool,
    prev_attack_sequence: u32,
    prev_enemy_states: &[(f32, bool)],
    out: &mut CombatTickOutput,
) {
    drain_tick_combat_sfx(
        &mut state.combat_arena,
        &mut out.triggered_sfx,
        &mut out.triggered_vol_sfx,
        &mut out.triggered_enemy_sfx,
    );
    // Advance the 1:1 PS2/PC 8-slot `0.1 s` delayed firearm hit SFX queue
    // (`enSoundSetQueue` `0x00146d30` / `enExecTask` `0x001413f0:283-315`).
    state
        .combat_arena
        .delayed_hit_sfx_queue
        .tick_drain(tick_dt, &mut out.triggered_vol_sfx);
    // Forward Stage 37 (`ps193`) hanging meat carcass weapon impacts into
    // `HangingMeatPendulum` (`enNIKCtrlMain` `0x0014ddd0`) and `0x4720` meat-hit SFX
    // (`sh2pc.exe` `FUN_005435c0:2376-2380`, `0.1 s` delayed for firearms, immediate for melee).
    for (meat_idx, dir_xz, impulse, is_firearm) in
        state.combat_arena.pending_meat_impulses.drain(..)
    {
        if let Some(campaign) = state.campaign_orchestrator.as_mut() {
            campaign
                .stage_models
                .apply_eddie_meat_impulse(meat_idx, dir_xz, impulse);
        }
        if is_firearm {
            state.combat_arena.delayed_hit_sfx_queue.push(
                sh2_core::combat::SE_EDDIE_MEAT_HIT,
                1.0,
                sh2_core::combat::FIREARM_HIT_SFX_DELAY_SECS,
            );
        } else {
            out.triggered_vol_sfx
                .push((sh2_core::combat::SE_EDDIE_MEAT_HIT, 1.0));
        }
    }
    // `SLUS_202.28` `shBattleGetResult` (`0x001233a0`, `sh_character_battle.c:1687`:
    // `DAT_003c8379 = 4`) -> `PlayerCheckDualShock` (`0x00286030`, `m3_play_efect.c:1036-1037`:
    // `DSR_Entry0(1.0f, 0x34d7a0, 0)`): DSR track 0 (`0x0034d7c0`) drives `actuator_type = 0`
    // (`Sequencer_Type_Hispeed` `0x00233050`, DualShock 2 high-speed/light motor) from
    // `t0 = 0.0272728 s` (`0x3cdf6b33`) to `t1 = 0.0848488 s` (`0x3dadc530` ≈ `5` ticks @ 60 Hz)
    // on melee wall contact across ALL action difficulties.
    if state.combat_arena.wall_hit_rumble_pending {
        const WALL_HIT_RUMBLE_DURATION_TICKS: u16 = 5;
        state.combat_arena.wall_hit_rumble_pending = false;
        state
            .sim_core
            .input
            .trigger_haptics(sh2_core::HapticFeedback {
                heavy_rumble: 0.0,
                light_rumble: 1.0,
                heartbeat_pulse: 0.0,
                duration_ticks: WALL_HIT_RUMBLE_DURATION_TICKS,
            });
    }
    gun_fx::step_and_emit_gun_fx(
        &mut state.gun_fx_system,
        &mut state.fx_rng,
        &state.combat_arena,
        state.sim_core.scenario.current_room.as_str(),
        state.sim_core.scenario.is_flashlight_active(),
        prev_shot_discharged,
        prev_attack_sequence,
        tick_dt,
    );

    // Dispatch `Effect2` hit splashes, `shBattleSetSoundDamage` (`0x001207c0`) impact SFX,
    // and dying blood pools (`enDyingExec` -> `enEfctBloodPool`).
    let is_stomp_mode = state.combat_arena.player.mode == sh2_core::combat::CombatMode::Stomp;
    let active_weapon = state.combat_arena.player.weapon;
    if active_weapon == sh2_core::combat::WeaponGrip::Chainsaw
        && state.combat_arena.player.mode == sh2_core::combat::CombatMode::Swing
        && state.combat_arena.player.attack_sequence != prev_attack_sequence
    {
        out.chainsaw_attack_started = true;
    }
    let hit_rand_seed = state.combat_arena.player.attack_sequence;
    let is_firearm_hit = active_weapon.is_firearm() && !is_stomp_mode;
    let mut any_enemy_damaged = false;
    let mut newly_queued_hit_sfx: Vec<(u32, f32)> = Vec::new();
    let mut impact_handled_mask = vec![false; state.combat_arena.ai.enemies.len()];
    for impact in state.combat_arena.pending_player_hit_impacts.drain(..) {
        let idx = impact.enemy_idx;
        if let Some(handled) = impact_handled_mask.get_mut(idx) {
            if *handled {
                continue;
            }
            *handled = true;
        }
        any_enemy_damaged = true;
        if species_emits_hit_blood_splash(impact.species) {
            let hit_dir = glam::Vec3::new(impact.hit_dir_xz[0], 0.0, impact.hit_dir_xz[1]);
            state
                .blood_system
                .post_hit_splash(impact.hit_pos_mm, hit_dir);
        }
        if let Some((se_id, vol)) = sh2_core::combat::resolve_enemy_hit_sfx(
            impact.species,
            impact.weapon,
            false,
            impact.enemy_was_dead,
            hit_rand_seed.wrapping_add(idx as u32),
        ) {
            if impact.is_firearm {
                newly_queued_hit_sfx.push((se_id, vol));
            } else {
                out.triggered_vol_sfx.push((se_id, vol));
            }
        }
    }
    for (idx, enemy) in state.combat_arena.ai.enemies.iter_mut().enumerate() {
        let melee_or_other_impact = enemy.take_pending_player_hit();
        if let Some(&(prev_hp, prev_dead)) = prev_enemy_states.get(idx) {
            let damaged = enemy.controller.health() < prev_hp - 0.01;
            let just_killed = !prev_dead && enemy.is_dead();
            let already_handled = impact_handled_mask.get(idx).copied().unwrap_or(false);
            if damaged || melee_or_other_impact {
                any_enemy_damaged = true;
            }
            if !already_handled
                && (damaged || melee_or_other_impact || (just_killed && is_stomp_mode))
            {
                if species_emits_hit_blood_splash(enemy.species()) {
                    let hit_pos = enemy.position() + glam::Vec3::new(0.0, -700.0, 0.0);
                    let hit_dir = enemy.position() - state.combat_arena.player_position;
                    state.blood_system.post_hit_splash(hit_pos, hit_dir);
                }
                if active_weapon == sh2_core::combat::WeaponGrip::Chainsaw && !is_stomp_mode {
                    // Routed through `ChainsawSoundController` (`0x2B26`, `PlayChainsawHitSoundASM`)
                    // so `0x2B26` is never double-triggered in live combat (`SH2-282`).
                    out.chainsaw_hit = true;
                } else if let Some((se_id, vol)) = sh2_core::combat::resolve_enemy_hit_sfx(
                    enemy.species(),
                    active_weapon,
                    is_stomp_mode,
                    prev_dead,
                    hit_rand_seed.wrapping_add(idx as u32),
                ) {
                    if is_firearm_hit {
                        newly_queued_hit_sfx.push((se_id, vol));
                    } else {
                        out.triggered_vol_sfx.push((se_id, vol));
                    }
                }
            }
            if just_killed {
                state.blood_system.post_enemy_death_pool(enemy.position());
            }
        }
    }
    for (se_id, vol) in newly_queued_hit_sfx {
        state.combat_arena.delayed_hit_sfx_queue.push(
            se_id,
            vol,
            sh2_core::combat::FIREARM_HIT_SFX_DELAY_SECS,
        );
    }
    let enable_spark_lights = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .enable_spark_flash_lights;
    maybe_emit_firearm_ballistic_fx(
        &mut state.vfx,
        &state.combat_arena,
        prev_shot_discharged,
        prev_attack_sequence,
        any_enemy_damaged,
        Some(&state.sim_core.collision),
        enable_spark_lights,
        &mut state.fx_rng,
    );
}

/// Emits ejected shell casings, bullet impact sparks, and optional `SparkFlashLight` strictly
/// when [`gun_fx::just_discharged_firearm`] confirms an active firearm discharge (`SH2-450`).
#[allow(clippy::too_many_arguments)]
pub(in super::super) fn maybe_emit_firearm_ballistic_fx(
    vfx: &mut super::super::super::vfx::RuntimeVfxState,
    arena: &sh2_core::combat::CombatArena,
    prev_shot_discharged: bool,
    prev_attack_sequence: u32,
    any_enemy_damaged: bool,
    collision: Option<&sh2_core::collision::CollisionWorld>,
    enable_spark_lights: bool,
    rng: &mut sh2_core::effects::FxRng,
) {
    if !gun_fx::just_discharged_firearm(&arena.player, prev_shot_discharged, prev_attack_sequence) {
        return;
    }
    let active_weapon = arena.player.weapon;
    let fallback_aim = arena.aim_dir_override.unwrap_or_else(|| {
        glam::Vec3::new(arena.player_yaw.sin(), 0.0, arena.player_yaw.cos())
            .normalize_or(glam::Vec3::Z)
    });
    let (weapon_start_pos, _) = sh2_core::combat::james_weapon_start_ray(
        &arena.player_bone_pose,
        arena.player_position,
        fallback_aim,
    );
    let (muzzle_pos, muzzle_dir) = sh2_core::combat::james_weapon_end_ray(
        active_weapon,
        &arena.player_bone_pose,
        arena.player_position,
        fallback_aim,
        arena.aim_dir_override.is_some(),
    );
    let max_range_mm = arena.player.active_attack.map_or_else(
        || super::super::super::vfx::firearm_max_range_mm(active_weapon),
        |a| a.max_range,
    );
    super::super::super::vfx::emit_firearm_ballistic_fx(
        vfx,
        active_weapon,
        weapon_start_pos,
        muzzle_pos,
        muzzle_dir,
        max_range_mm,
        any_enemy_damaged,
        collision,
        enable_spark_lights,
        rng,
    );
}

/// Converts `r2_analog_pressure` into a PS2 `0..=255` melee attack pressure sample **only** when
/// `R2` (`0x80000`) is bound to the `Action` slot (`ps2_bindings.actions[5]`) or Modern FPS aiming
/// remaps `R2 -> Attack` (`modern_fps_r2_is_attack`).
///
/// On standard PS2 Type 1/2/3 (`Action = Cross`, `Aim = R2`), holding `R2` to aim must return
/// `None` so digital face-button taps use the `200 ms` Light/Heavy tap-vs-hold timer instead of
/// synthesizing `255 >= 193` (`0xC0 < pressure`, `sh2pc.exe` `0x005343a0`).
pub(crate) fn resolve_controller_attack_pressure(
    r2_analog_pressure: f32,
    ps2_action_binding_mask: u32,
    modern_fps_r2_is_attack: bool,
) -> Option<u8> {
    const PS2_PAD_R2_MASK: u32 = 0x80000;
    let r2_is_attack = (ps2_action_binding_mask & PS2_PAD_R2_MASK) != 0 || modern_fps_r2_is_attack;
    if r2_is_attack && r2_analog_pressure > 0.0 {
        Some((r2_analog_pressure * 255.0).round().clamp(1.0, 255.0) as u8)
    } else {
        None
    }
}
