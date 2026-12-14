//! 60 Hz simulation step, combat arena ticks, player combat animation/SFX sync, listener acoustics,
//! footsteps, and dynamic BGM manager stepping.

mod audio;
mod gun_fx;

pub(crate) use audio::step_audio_managers;
pub(super) use audio::sync_continuous_weapon_sfx;

use std::time::Duration;

use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;

use audio::{sync_pocket_radio_inputs, update_listener_acoustics_and_footsteps};

pub(super) fn step_simulation_and_audio(
    state: &mut AppState,
    dt: Duration,
    is_in_game: bool,
) -> u32 {
    super::super::camera_wiring::sync_camera_enemies_for_tick(state);
    let ticks_processed = state.sim_core.update(dt);
    let combat_pad_edges = if ticks_processed > 0 {
        state.sim_core.input.take_combat_edge_triggers()
    } else {
        sh2_core::input::CombatEdgeTriggers::default()
    };

    if ticks_processed > 0 && is_in_game {
        update_listener_acoustics_and_footsteps(state);
    }

    if (state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some())
        && ticks_processed > 0
    {
        let (triggered_sfx, chainsaw_attack_started, chainsaw_hit) =
            step_combat_arena_ticks(state, ticks_processed, combat_pad_edges);
        let combat_dt_secs = ticks_processed as f32 / 60.0;
        sync_combat_player_animation_and_sfx(
            state,
            &triggered_sfx,
            combat_dt_secs,
            chainsaw_attack_started,
            chainsaw_hit,
        );
        if state.upper_body_split_active {
            for _ in 0..ticks_processed {
                state
                    .upper_body_animation
                    .update(Duration::from_nanos(16_666_667));
            }
        }
    } else if state.upper_body_split_active && ticks_processed > 0 {
        state.upper_body_split_active = false;
    }

    if is_in_game {
        step_audio_managers(state, dt, false);
    }

    ticks_processed
}

/// Resolves physical Run / Guard rising-edge (`shPadTrigger`) and held (`shPadPress`) inputs
/// from desktop keyboard (`ShiftLeft`/`ShiftRight`) and gamepad (`Button::West`, PS2 Type 2
/// Square `0x8000`) matching `_DAT_0116db3c` in `SLUS_202.28` `PlayerChectGuardSuccess`
/// (`0x001101d0`) and `DAT_00932ca4` in `sh2pc.exe` `FUN_00534210` (`0x00534210`).
#[inline]
fn resolve_guard_inputs(
    key_guard_pressed: bool,
    key_run_held: bool,
    gamepad_guard_pressed: bool,
    gamepad_guard_held: bool,
) -> (bool, bool) {
    (
        key_guard_pressed || gamepad_guard_pressed,
        key_run_held || gamepad_guard_held,
    )
}

/// Drains both player and enemy pending combat SFX emitted on a single 60 Hz combat tick so
/// multi-tick catch-up frames (`ticks_processed >= 2`) never overwrite earlier SFX IDs.
fn drain_tick_combat_sfx(arena: &mut sh2_core::combat::CombatArena, out: &mut Vec<u32>) {
    if let Some(sfx_id) = arena.player.pending_sfx.take() {
        out.push(sfx_id);
    }
    if let Some(enemy_sfx_id) = arena.pending_enemy_sfx.take() {
        out.push(enemy_sfx_id);
    }
}

fn step_combat_arena_ticks(
    state: &mut AppState,
    ticks_processed: u32,
    pad_edges: sh2_core::input::CombatEdgeTriggers,
) -> (Vec<u32>, bool, bool) {
    let tick_dt = 1.0 / 60.0;
    let ready_held = state.key_ready_held || state.sim_core.input.state.ready_weapon_pressed;
    let atk_held = state.key_attack_held || state.sim_core.input.state.action_pressed;
    let mut atk_pressed = state.key_attack_pressed
        || pad_edges.action_triggered
        || state.sim_core.input.state.action_triggered;
    state.key_attack_pressed = false;
    let (mut guard_pressed, guard_held) = resolve_guard_inputs(
        state.key_guard_pressed,
        state.key_run_held,
        pad_edges.guard_pressed || state.sim_core.input.state.guard_pressed,
        state.sim_core.input.state.guard_held,
    );
    state.key_guard_pressed = false;
    let mut native_light_pressed = pad_edges.native_light_attack_pressed
        || state.sim_core.input.state.native_light_attack_pressed;
    let mut native_heavy_pressed = pad_edges.native_heavy_attack_pressed
        || state.sim_core.input.state.native_heavy_attack_pressed;
    let mut struggle_presses = state.struggle_button_press_count;
    state.struggle_button_press_count = 0;
    let mut triggered_sfx = Vec::with_capacity((ticks_processed as usize) * 2);
    let mut chainsaw_attack_started = false;
    let mut chainsaw_hit = false;

    sync_pocket_radio_inputs(state, false);
    for _ in 0..ticks_processed {
        state.sim_core.step_player_column_for_combat(
            state.combat_arena.player.mode,
            state.combat_arena.player.weapon,
            false,
        );
        state.combat_arena.player_position = state.sim_core.scenario.player_position;
        state.combat_arena.flashlight_on = state.sim_core.scenario.flashlight_on;
        let is_modern_cam = state.sim_core.active_camera_mode().is_modern();
        let is_ready_armed =
            ready_held && state.combat_arena.player.weapon != sh2_core::combat::WeaponGrip::None;
        state.combat_arena.free_aim_mode = is_modern_cam;
        if is_modern_cam && is_ready_armed {
            let (_aim_origin, raw_aim_dir) = state.sim_core.active_aim_ray();
            let aim_dir = if state.sim_core.modern_camera.enable_modern_fps_aiming
                && state.sim_core.active_camera_mode()
                    == sh2_core::modern_camera::GameplayCameraMode::FirstPerson
            {
                let (muzzle_pos, _) = sh2_core::combat::james_weapon_end_ray(
                    state.combat_arena.player.weapon,
                    &state.combat_arena.player_bone_pose,
                    state.combat_arena.player_position,
                    raw_aim_dir,
                    true,
                );
                state
                    .sim_core
                    .converged_fps_aim_dir(muzzle_pos)
                    .unwrap_or(raw_aim_dir)
            } else {
                raw_aim_dir
            };
            let norm_dir = aim_dir.normalize_or_zero();
            state.combat_arena.aim_dir_override =
                (norm_dir.length_squared() > 1e-6).then_some(norm_dir);
            if aim_dir.x.abs() + aim_dir.z.abs() > 1e-4 {
                state.combat_arena.player_yaw = aim_dir.x.atan2(aim_dir.z);
            } else {
                state.combat_arena.player_yaw = state.sim_core.scenario.player_yaw;
            }
        } else {
            state.combat_arena.aim_dir_override = None;
            state.combat_arena.player_yaw = state.sim_core.scenario.player_yaw;
        }

        if struggle_presses > 0 {
            if state.combat_arena.grapple_session.is_some() {
                state
                    .combat_arena
                    .register_grapple_struggle_input(struggle_presses);
            } else if state.combat_arena.player.mode == sh2_core::combat::CombatMode::Held {
                state
                    .combat_arena
                    .player
                    .process_struggle_inputs(struggle_presses, tick_dt, false);
            }
            struggle_presses = 0;
        }

        state
            .combat_arena
            .player
            .apply_control_options(&state.menu_ctrl.options_menu.original_config.controls);

        let r2 = state.sim_core.input.state.r2_analog_pressure;
        let attack_pressure = (r2 > 0.0).then(|| (r2 * 255.0).round().clamp(1.0, 255.0) as u8);
        let combat_input = sh2_core::combat::CombatInputSnapshot {
            ready_held,
            action_pressed: atk_pressed,
            action_held: atk_held,
            has_downed_enemy_nearby: false,
            is_running: state.sim_core.last_locomotion.state.is_running()
                || state.sim_core.input.state.is_running,
            attack_pressure,
            native_light_pressed,
            native_heavy_pressed,
            guard_pressed,
            guard_held,
            difficulty: state.combat_arena.ai.difficulty.as_index() as u8,
        };

        let prev_shot_discharged = state.combat_arena.player.shot_discharged;
        let prev_attack_sequence = state.combat_arena.player.attack_sequence;
        let prev_enemy_states: Vec<(f32, bool)> = state
            .combat_arena
            .ai
            .enemies
            .iter()
            .map(|e| (e.controller.health(), e.is_dead()))
            .collect();

        if state.campaign_orchestrator.is_some() {
            let prev_player_hp = state.combat_arena.player.health;
            state.combat_arena.tick_with_collision_input(
                combat_input,
                Some(&state.sim_core.collision),
                tick_dt,
            );
            // Record James damage (`GameJamesDamagedCountUp` `0x002904e0` / `sh2pc.exe` `0x00539bb0`)
            // and Maria friendly-fire vs enemy damage (`GameMariaDamagedCountUp` `0x00290500` /
            // `sh2pc.exe` `0x00539bd0`, `SH2-74`).
            if state.combat_arena.player.health < prev_player_hp {
                state
                    .sim_core
                    .scenario
                    .playing_info
                    .record_james_damage(prev_player_hp - state.combat_arena.player.health);
            }
            for (attack_id, dmg) in state.combat_arena.ai.maria.drain_damage_events() {
                state
                    .sim_core
                    .scenario
                    .playing_info
                    .record_maria_damage_by_attack(attack_id, dmg);
            }
            // Keep `ScenarioState` HP in lockstep with live `CombatController` HP (`SH2-226`) so
            // `CampaignOrchestrator`, Inventory Status `look_hp`, Red Cross HUD, BGM situation,
            // Save snapshots, and `[F3]` Playtest telemetry all observe real combat damage/healing.
            state.sim_core.scenario.health = state.combat_arena.player.health;
            state.sim_core.scenario.max_health = state.combat_arena.player.max_health;
            let boss_events = state.combat_arena.ai.consume_boss_events();
            state.sim_core.scenario.apply_boss_events(&boss_events);
        } else {
            state
                .combat_arena
                .tick_isolated_input(combat_input, tick_dt, state.combat_enemy_idx);
        }
        drain_tick_combat_sfx(&mut state.combat_arena, &mut triggered_sfx);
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
            chainsaw_attack_started = true;
        }
        let hit_rand_seed = state.combat_arena.player.attack_sequence;
        let mut any_enemy_damaged = false;
        for (idx, enemy) in state.combat_arena.ai.enemies.iter().enumerate() {
            if let Some(&(prev_hp, prev_dead)) = prev_enemy_states.get(idx) {
                let damaged = enemy.controller.health() < prev_hp - 0.01;
                let just_killed = !prev_dead && enemy.is_dead();
                if damaged {
                    any_enemy_damaged = true;
                }
                if damaged || (just_killed && is_stomp_mode) {
                    let hit_pos = enemy.position() + glam::Vec3::new(0.0, -700.0, 0.0);
                    let hit_dir = enemy.position() - state.combat_arena.player_position;
                    state.blood_system.post_hit_splash(hit_pos, hit_dir);
                    if active_weapon == sh2_core::combat::WeaponGrip::Chainsaw && !is_stomp_mode {
                        // Routed through `ChainsawSoundController` (`0x2B26`, `PlayChainsawHitSoundASM`)
                        // so `0x2B26` is never double-triggered in live combat (`SH2-282`).
                        chainsaw_hit = true;
                    } else if let Some((se_id, _vol)) = sh2_core::combat::resolve_enemy_hit_sfx(
                        enemy.species(),
                        active_weapon,
                        is_stomp_mode,
                        prev_dead,
                        hit_rand_seed.wrapping_add(idx as u32),
                    ) {
                        triggered_sfx.push(se_id);
                    }
                }
                if just_killed {
                    state.blood_system.post_enemy_death_pool(enemy.position());
                }
            }
        }
        let just_discharged = state.combat_arena.player.shot_discharged
            && (!prev_shot_discharged
                || state.combat_arena.player.attack_sequence != prev_attack_sequence);
        if just_discharged {
            let fallback_aim = state.combat_arena.aim_dir_override.unwrap_or_else(|| {
                glam::Vec3::new(
                    state.combat_arena.player_yaw.sin(),
                    0.0,
                    state.combat_arena.player_yaw.cos(),
                )
                .normalize_or(glam::Vec3::Z)
            });
            let (weapon_start_pos, _) = sh2_core::combat::james_weapon_start_ray(
                &state.combat_arena.player_bone_pose,
                state.combat_arena.player_position,
                fallback_aim,
            );
            let (muzzle_pos, muzzle_dir) = sh2_core::combat::james_weapon_end_ray(
                active_weapon,
                &state.combat_arena.player_bone_pose,
                state.combat_arena.player_position,
                fallback_aim,
                state.combat_arena.aim_dir_override.is_some(),
            );
            let max_range_mm = state.combat_arena.player.active_attack.map_or_else(
                || super::vfx::firearm_max_range_mm(active_weapon),
                |a| a.max_range,
            );
            let enable_spark_lights = state
                .menu_ctrl
                .options_menu
                .original_config
                .video
                .enable_spark_flash_lights;
            super::vfx::emit_firearm_ballistic_fx(
                &mut state.vfx,
                active_weapon,
                weapon_start_pos,
                muzzle_pos,
                muzzle_dir,
                max_range_mm,
                any_enemy_damaged,
                Some(&state.sim_core.collision),
                enable_spark_lights,
                &mut state.fx_rng,
            );
        }
        atk_pressed = false;
        guard_pressed = false;
        native_light_pressed = false;
        native_heavy_pressed = false;

        state.sim_core.scenario.player_position = state.combat_arena.player_position;
        let mode = state.combat_arena.player.mode;
        let sync_free_aim_yaw = state.combat_arena.free_aim_mode
            && (is_ready_armed
                || matches!(
                    mode,
                    sh2_core::combat::CombatMode::Swing
                        | sh2_core::combat::CombatMode::Shot
                        | sh2_core::combat::CombatMode::Stomp
                ));
        if mode == sh2_core::combat::CombatMode::Held
            || sync_free_aim_yaw
            || (!state.combat_arena.free_aim_mode && state.combat_arena.locked_target_idx.is_some())
        {
            state.sim_core.scenario.player_yaw = state.combat_arena.player_yaw;
        }
    }
    (triggered_sfx, chainsaw_attack_started, chainsaw_hit)
}

fn sync_combat_player_animation_and_sfx(
    state: &mut AppState,
    triggered_sfx: &[u32],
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

    let mut residual = Vec::new();
    drain_tick_combat_sfx(&mut state.combat_arena, &mut residual);
    for &sfx_id in triggered_sfx.iter().chain(residual.iter()) {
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
    use super::{drain_tick_combat_sfx, resolve_guard_inputs};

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

        // Tick 0: both player and enemy emit SFX
        arena.player.pending_sfx = Some(11028);
        arena.pending_enemy_sfx = Some(10200);
        drain_tick_combat_sfx(&mut arena, &mut drained);
        assert!(arena.player.pending_sfx.is_none());
        assert!(arena.pending_enemy_sfx.is_none());

        // Tick 1: another player SFX fires on the second tick of the same frame
        arena.player.pending_sfx = Some(11027);
        drain_tick_combat_sfx(&mut arena, &mut drained);

        assert_eq!(drained, vec![11028, 10200, 11027]);
    }
}
