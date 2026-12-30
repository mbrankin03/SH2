//! 60 Hz simulation step, combat arena ticks, player combat animation/SFX sync, listener acoustics,
//! footsteps, and dynamic BGM manager stepping.

mod audio;
mod combat_step;
mod gun_fx;

pub(crate) use audio::step_audio_managers;
pub(super) use audio::sync_continuous_weapon_sfx;
pub(crate) use combat_step::CombatSimScratch;

use std::time::Duration;

use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;

use audio::update_listener_acoustics_and_footsteps;
#[cfg(test)]
use combat_step::resolve_guard_inputs;
use combat_step::{drain_tick_combat_sfx, step_combat_arena_ticks};

/// Returns `true` when 60 Hz combat/enemy AI ticking (`step_combat_arena_ticks`) should execute.
///
/// Port-level safeguard matching retail cutscene freeze semantics (`SCNowDemoEventSwitch`
/// `SLUS_202.28` `0x0011e730` / `sh2pc.exe` `FUN_00538990` `0x00538990`, bit `0x2000`, which
/// also calls `FUN_0054ad00` `0x0054ad00` to stop continuous weapon loops `0x2b24`/`0x2b25`/
/// `0x2b27`). Note that in `SLUS_202.28`, `enExecTask` (`0x001413f0`) runs inside
/// `sh2gfw_Exec_AnimeAndCollision` (`0x0012e760`); in this port `step_combat_arena_ticks` steps
/// `AiSubsystem::update` independently of `.dds` cutscene actors, so gating on
/// `!demo_event_active` prevents background enemies (e.g. Stage 5 `cb54` Lying Figure in
/// `saisho`, `demo_no == 6`) from emitting `SE_SCU_STEP` (`0x2EF3` -> 3D `0x9D34`,
/// `SLUS_202.28` `Enemy/en_scu.c:1919`, `sh2pc.exe` `0x008a4b90`) over cutscene audio (`SH2-426`).
#[inline]
pub(super) const fn should_step_combat_arena_ticks(
    in_combat_or_campaign: bool,
    ticks_processed: u32,
    demo_event_active: bool,
) -> bool {
    in_combat_or_campaign && ticks_processed > 0 && !demo_event_active
}

/// Returns `true` when `step_simulation_and_audio` must silence continuous looping weapon SFX
/// (`0x2b24` Chainsaw idle, `0x2b25` Chainsaw rev, `0x2b27` Hyper Spray hiss) on the non-combat
/// branch, matching `sh2pc.exe` `FUN_00538990` (`0x00538990`) -> `FUN_0054ad00` (`0x0054ad00`).
#[inline]
pub(super) const fn should_silence_continuous_weapon_sfx(demo_event_active: bool) -> bool {
    demo_event_active
}

pub(super) fn step_simulation_and_audio(
    state: &mut AppState,
    dt: Duration,
    is_in_game: bool,
) -> u32 {
    state.sim_core.combat_search_view_suppressed =
        state.combat_arena.player.mode != sh2_core::CombatMode::Free;
    state.sim_core.locomotion.enable_double_footstep_fix = state
        .menu_ctrl
        .options_menu
        .original_config
        .audio
        .enable_double_footstep_fix;
    super::super::camera_wiring::sync_camera_enemies_for_tick(state);
    // Lock stick locomotion during `Hurt`/`Dying`/`Dead` (`lower_st == 0x19` in `SLUS_202.28`
    // `Chacter/m3_play_2d.c:1278,1949`) and drive `FUN_005594b0` (`0x005594b0`) recoil smoothly.
    state.sim_core.hurt_movement_locked = matches!(
        state.combat_arena.player.mode,
        sh2_core::CombatMode::Hurt | sh2_core::CombatMode::Dying | sh2_core::CombatMode::Dead
    );
    state.sim_core.hurt_recoil = state.combat_arena.player.hurt_recoil;
    let ticks_processed = state.sim_core.update(dt);
    state.combat_arena.player.hurt_recoil = state.sim_core.hurt_recoil;
    let combat_pad_edges = if ticks_processed > 0 {
        state.sim_core.input.take_combat_edge_triggers()
    } else {
        sh2_core::input::CombatEdgeTriggers::default()
    };

    if ticks_processed > 0 && is_in_game {
        update_listener_acoustics_and_footsteps(state);
    }

    if should_step_combat_arena_ticks(
        state.active_test_room == TestRoomKind::CombatArena
            || state.campaign_orchestrator.is_some(),
        ticks_processed,
        state.sim_core.demo_event_active,
    ) {
        let mut scratch = std::mem::take(&mut state.combat_sim_scratch);
        scratch.clear_for_step();
        let tick_flags =
            step_combat_arena_ticks(state, ticks_processed, combat_pad_edges, &mut scratch);
        let combat_dt_secs = ticks_processed as f32 / 60.0;
        sync_combat_player_animation_and_sfx(
            state,
            &mut scratch,
            combat_dt_secs,
            tick_flags.chainsaw_attack_started,
            tick_flags.chainsaw_hit,
        );
        state.combat_sim_scratch = scratch;
        if state.upper_body_split_active {
            for _ in 0..ticks_processed {
                state
                    .upper_body_animation
                    .update(Duration::from_nanos(16_666_667));
            }
        }
    } else {
        if should_silence_continuous_weapon_sfx(state.sim_core.demo_event_active) {
            sync_continuous_weapon_sfx(state, 0.0, false, false, true);
        }
        if state.upper_body_split_active && ticks_processed > 0 {
            state.upper_body_split_active = false;
        }
    }

    if is_in_game {
        step_audio_managers(state, dt, false);
    }

    ticks_processed
}

fn sync_combat_player_animation_and_sfx(
    state: &mut AppState,
    scratch: &mut CombatSimScratch,
    combat_dt_secs: f32,
    chainsaw_attack_started: bool,
    chainsaw_hit: bool,
) {
    let player = &state.combat_arena.player;
    let mode = player.mode;
    let weapon = player.weapon;
    let active_attack_id = player.active_attack.map(|a| a.id);
    let rebound_clip = player.rebound_clip;
    let rebound_source_attack_id = player.rebound_source_attack_id;
    let is_heavy = player.is_heavy_attack;
    let shoulder_side = player.shoulder_side;
    let cur_anim_frame = player.anim_frame;
    let key = (
        weapon,
        mode,
        active_attack_id.or(rebound_source_attack_id),
        shoulder_side,
    );
    let restarted_same_action = state.last_combat_anim_key == Some(key)
        && cur_anim_frame + 1e-3 < state.last_combat_anim_frame;
    state.last_combat_anim_key = Some(key);
    state.last_combat_anim_frame = cur_anim_frame;

    match mode {
        sh2_core::combat::CombatMode::Held => {
            state.upper_body_split_active = false;
            state.sim_core.animation_locked = true;
            let stage_anm_available = match state.combat_arena.active_grapple_james_anm_overlay() {
                None => true,
                Some(rel) => state.ensure_james_anm_path(rel).is_some(),
            };
            let struggle_clip = if stage_anm_available {
                state
                    .combat_arena
                    .active_grapple_player_clip()
                    .unwrap_or(sh2_core::animation::JamesBasicClips::STRUGGLE_TORSO)
            } else {
                state
                    .combat_arena
                    .grappling_enemy_idx
                    .and_then(|idx| state.combat_arena.ai.enemies.get(idx))
                    .and_then(|e| sh2_core::combat::BestiaryId::from_raw(e.id()))
                    .map(|sp| sh2_core::combat::GrappleAnchor::for_species(sp).struggle_clip)
                    .unwrap_or(sh2_core::animation::JamesBasicClips::STRUGGLE_TORSO)
            };
            if state.sim_core.animation.current_clip().start_frame != struggle_clip.start_frame {
                tracing::info!(
                    "[Combat Grapple] James held by Enemy #{}: transitioning to clip frames {}..={} @ {:.0}fps",
                    state
                        .combat_arena
                        .grappling_enemy_idx
                        .and_then(|idx| state.combat_arena.ai.enemies.get(idx).map(|e| e.id()))
                        .unwrap_or(0),
                    struggle_clip.start_frame,
                    struggle_clip.end_frame,
                    struggle_clip.fps
                );
            }
            state
                .sim_core
                .animation
                .transition_to(sh2_core::animation::AnimationStateKind::Held, struggle_clip);
        }
        sh2_core::combat::CombatMode::Free => {
            state.upper_body_split_active = false;
            state.sim_core.animation_locked = false;
        }
        _ => {
            let resolve_attack_id = if mode == sh2_core::combat::CombatMode::Rebound {
                rebound_source_attack_id.or(active_attack_id)
            } else {
                active_attack_id
            };
            if let Some(mut cmd) = sh2_core::animation::resolve_player_combat_anim(
                weapon,
                mode,
                resolve_attack_id,
                is_heavy,
                shoulder_side,
            ) {
                // `PlayerCheckBothArmsAngle` (`0x00109260`, `m3_play.c:1629-1639`) +
                // `PlayerCheckAnimeUpper` (`0x00109f90`, `m3_play.c:2515-2552,2716-2725`):
                // Shotgun uses 3 discrete elevation tiers (`DAT_003c83b5`: 0=low, 1=mid, 2=high).
                if !state.active_maria && weapon == sh2_core::combat::WeaponGrip::Shotgun {
                    let shotgun_tier = state
                        .combat_arena
                        .locked_target_idx
                        .and_then(|idx| state.combat_arena.ai.enemies.get(idx))
                        .filter(|e| !e.is_dead())
                        .map_or(1u8, |enemy| {
                            let pos = enemy.position();
                            let hb = enemy.hitbox();
                            let aim_pos =
                                glam::Vec3::new(pos.x, 0.5 * (hb.top_y + hb.bottom_y), pos.z);
                            let pitch = sh2_core::animation::compute_desired_arm_pitch(
                                state.combat_arena.player_position,
                                aim_pos,
                            );
                            if pitch > sh2_core::animation::head_tracking::ARM_PITCH_TIER_HIGH_RAD {
                                2
                            } else if pitch
                                < sh2_core::animation::head_tracking::ARM_PITCH_TIER_LOW_RAD
                            {
                                0
                            } else {
                                1
                            }
                        });
                    if let Some(elev_clip) =
                        sh2_core::animation::ShotgunClips::clip_for_elevation(mode, shotgun_tier)
                    {
                        cmd.clip = elev_clip;
                    }
                }
                if state.active_maria
                    && matches!(
                        mode,
                        sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
                    )
                {
                    cmd.clip = sh2_core::animation::MariaLocomotionClips::FALL;
                }
                if mode == sh2_core::combat::CombatMode::Rebound {
                    if let Some(clip) = rebound_clip {
                        cmd.clip = clip;
                        cmd.blend_mode = sh2_core::animation::BlendMode::Cut;
                    }
                }
                let use_split_body = !state.active_maria
                    && sh2_core::animation::combat_mode_uses_split_body(weapon, mode, is_heavy);
                if use_split_body {
                    // 1:1 PS2 split-body (`SLUS_202.28` `shCharacterPlayingExecAnimeOne` `0x0011e290`):
                    // keep `sim_core.animation` unlocked so James's legs continue walking/strafing
                    // while `upper_body_animation` drives the 26 upper-body weapon bones.
                    state.sim_core.animation_locked = false;
                    let _ = state.ensure_james_anm_path(cmd.anm_rel_path);
                    if !state.upper_body_split_active {
                        state.upper_body_animation = state.sim_core.animation.clone();
                        state.upper_body_animation.force_transition_to_with_mode(
                            cmd.state,
                            cmd.clip,
                            cmd.blend_mode,
                        );
                    } else if restarted_same_action {
                        state.upper_body_animation.force_transition_to_with_mode(
                            cmd.state,
                            cmd.clip,
                            cmd.blend_mode,
                        );
                    } else {
                        state.upper_body_animation.transition_to_with_mode(
                            cmd.state,
                            cmd.clip,
                            cmd.blend_mode,
                        );
                    }
                    state.upper_body_split_active = true;
                } else {
                    state.upper_body_split_active = false;
                    state.sim_core.animation_locked = true;
                    if !state.active_maria {
                        let _ = state.ensure_james_anm_path(cmd.anm_rel_path);
                    }
                    if restarted_same_action {
                        state.sim_core.animation.force_transition_to_with_mode(
                            cmd.state,
                            cmd.clip,
                            cmd.blend_mode,
                        );
                    } else {
                        state.sim_core.animation.transition_to_with_mode(
                            cmd.state,
                            cmd.clip,
                            cmd.blend_mode,
                        );
                    }
                }
            } else {
                state.upper_body_split_active = false;
                state.sim_core.animation_locked = false;
            }
        }
    }

    drain_tick_combat_sfx(
        &mut state.combat_arena,
        &mut scratch.residual_sfx,
        &mut scratch.residual_vol_sfx,
        &mut scratch.residual_enemy_sfx,
    );
    for &sfx_id in scratch
        .triggered_sfx
        .iter()
        .chain(scratch.residual_sfx.iter())
    {
        // Continuous `voice.afs` weapon loops (`0x2b24` Chainsaw start/idle, `0x2b25` Chainsaw rev,
        // `0x2b27` Hyper Spray hiss) are managed with tracked stop handles below (`m3_play_efect.c:976-1009`).
        if sh2_core::combat::is_continuous_weapon_sfx(sfx_id) {
            continue;
        }
        if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
            let _ = bank.play_se_id_mut(eng, sfx_id, 0.95);
        }
        tracing::info!("[Combat SFX] Triggered sound effect ID: {}", sfx_id);
    }
    for &(sfx_id, vol) in scratch
        .triggered_vol_sfx
        .iter()
        .chain(scratch.residual_vol_sfx.iter())
    {
        if sh2_core::combat::is_continuous_weapon_sfx(sfx_id) {
            continue;
        }
        if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
            let _ = bank.play_se_id_mut(eng, sfx_id, vol);
        }
        tracing::info!(
            "[Combat SFX] Triggered hit impact sound effect ID: {} (vol={:.2})",
            sfx_id,
            vol
        );
    }
    if !scratch.triggered_enemy_sfx.is_empty() {
        crate::audio_dispatch::dispatch_enemy_sfx_events(
            state,
            &scratch.triggered_enemy_sfx,
            combat_dt_secs,
        );
    }
    if !scratch.residual_enemy_sfx.is_empty() {
        crate::audio_dispatch::dispatch_enemy_sfx_events(
            state,
            &scratch.residual_enemy_sfx,
            combat_dt_secs,
        );
    }
    sync_continuous_weapon_sfx(
        state,
        combat_dt_secs,
        chainsaw_attack_started,
        chainsaw_hit,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::combat_step::resolve_controller_attack_pressure;
    use super::{
        drain_tick_combat_sfx, resolve_guard_inputs, should_silence_continuous_weapon_sfx,
        should_step_combat_arena_ticks,
    };

    #[test]
    fn test_sh2_426_combat_arena_ticks_gated_during_demo_event() {
        // Active gameplay in CombatArena or Campaign with >= 1 tick steps normally.
        assert!(should_step_combat_arena_ticks(true, 1, false));
        assert!(!should_silence_continuous_weapon_sfx(false));
        // During DramaDemo / FMV (`SCNowDemoEventSwitch` bit `0x2000`), skip combat & enemy AI
        // ticks so background Lying Figures cannot emit `0x2EF3`/`0x9D34` footsteps over cutscenes,
        // and silence continuous weapon loops (`FUN_00538990` -> `FUN_0054ad00`: `0x2b24`/`0x2b25`/`0x2b27`).
        assert!(!should_step_combat_arena_ticks(true, 1, true));
        assert!(!should_step_combat_arena_ticks(true, 4, true));
        assert!(should_silence_continuous_weapon_sfx(true));
        // Zero ticks or non-combat/non-campaign rooms also remain gated.
        assert!(!should_step_combat_arena_ticks(true, 0, false));
        assert!(!should_step_combat_arena_ticks(false, 1, false));
    }

    #[test]
    fn test_resolve_controller_attack_pressure_ignores_r2_when_bound_to_aim() {
        // PS2 Type 1/2/3: `actions[5]` (`Action`) = Cross (`0x4000`), `R2` (`0x80000`) is `Aim`.
        // Holding R2 (`1.0`) must return `None` so digital Cross taps use the 200 ms Light/Heavy timer.
        assert_eq!(resolve_controller_attack_pressure(1.0, 0x4000, false), None);
        assert_eq!(resolve_controller_attack_pressure(0.8, 0x4000, false), None);
        // Modern FPS aiming (`modern_fps_r2_is_attack == true`) remaps R2 -> Attack even when
        // `ps2_bindings.actions[5]` is still `Cross`, so R2 analog pressure is forwarded.
        assert_eq!(
            resolve_controller_attack_pressure(1.0, 0x4000, true),
            Some(255)
        );
        assert_eq!(
            resolve_controller_attack_pressure(0.5, 0x4000, true),
            Some(128)
        );
        // When `R2` (`0x80000`) is explicitly bound to `Action`, R2 pressure also applies.
        assert_eq!(
            resolve_controller_attack_pressure(1.0, 0x80000, false),
            Some(255)
        );
        assert_eq!(
            resolve_controller_attack_pressure(0.5, 0x80000, false),
            Some(128)
        );
        assert_eq!(
            resolve_controller_attack_pressure(0.0, 0x80000, false),
            None
        );
    }

    #[test]
    fn test_resolve_guard_inputs_merges_keyboard_and_gamepad() {
        assert_eq!(
            resolve_guard_inputs(false, false, false, false),
            (false, false)
        );
        // Keyboard Shift rising edge + held (`_DAT_0116db3c` / `DAT_00932ca4`).
        assert_eq!(resolve_guard_inputs(true, true, false, false), (true, true));
        // Held on subsequent tick without a new rising edge.
        assert_eq!(
            resolve_guard_inputs(false, true, false, false),
            (false, true)
        );
        // Gamepad `Button::West` (PS2 Type 2 Square `0x8000`) rising edge + held.
        assert_eq!(resolve_guard_inputs(false, false, true, true), (true, true));
        // Gamepad held only.
        assert_eq!(
            resolve_guard_inputs(false, false, false, true),
            (false, true)
        );
    }

    #[test]
    fn test_drain_tick_combat_sfx_preserves_player_and_enemy_sfx_across_multi_tick() {
        let mut arena = sh2_core::combat::CombatArena::new();
        let mut drained = Vec::new();
        let mut drained_vol = Vec::new();
        let mut drained_enemy = Vec::new();

        // Tick 0: both player (with explicit volume) and enemy emit SFX
        arena.player.pending_sfx = Some(11021);
        arena.player.pending_sfx_volume = Some(0.9);
        arena
            .pending_enemy_sfx
            .push(sh2_core::ai::EnemySfxEvent::call(
                0x30d4,
                [100.0, 0.0, 200.0],
                1.0,
                true,
            ));
        drain_tick_combat_sfx(
            &mut arena,
            &mut drained,
            &mut drained_vol,
            &mut drained_enemy,
        );
        assert!(arena.player.pending_sfx.is_none());
        assert!(arena.player.pending_sfx_volume.is_none());
        assert!(arena.pending_enemy_sfx.is_empty());

        // Tick 1: another player SFX fires on the second tick of the same frame
        arena.player.pending_sfx = Some(11027);
        drain_tick_combat_sfx(
            &mut arena,
            &mut drained,
            &mut drained_vol,
            &mut drained_enemy,
        );

        assert_eq!(drained, vec![11027]);
        assert_eq!(drained_vol, vec![(11021, 0.9)]);
        assert_eq!(drained_enemy.len(), 1);
        assert_eq!(drained_enemy[0].se_id, 0x30d4);
        assert!(drained_enemy[0].is_3d);
    }
}
