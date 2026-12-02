//! 60 Hz simulation step, combat arena ticks, player combat animation/SFX sync, listener acoustics,
//! footsteps, and dynamic BGM manager stepping.

use std::time::Duration;

use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;

pub(super) fn step_simulation_and_audio(
    state: &mut AppState,
    dt: Duration,
    is_in_game: bool,
) -> u32 {
    let ticks_processed = state.sim_core.update(dt);
    let combat_pad_edges = if ticks_processed > 0 {
        state.sim_core.input.take_combat_edge_triggers()
    } else {
        sh2_core::input::CombatEdgeTriggers::default()
    };

    if ticks_processed > 0 {
        update_listener_acoustics_and_footsteps(state);
    }

    if (state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some())
        && ticks_processed > 0
    {
        let triggered_sfx = step_combat_arena_ticks(state, ticks_processed, combat_pad_edges);
        sync_combat_player_animation_and_sfx(state, &triggered_sfx);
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

/// Steps `BgmManager` (`SeBgmManager` `0x00194300` / `0x00516430`), `SePoolManager`
/// (`Se2dManager` `0x001932f0` / `Se3dManager` `0x00193790`), and the 4-track Pocket Radio
/// (`RadioNoise` `0x001ab300` / `shSdRadio` `0x00291420`), including global pause/demo/map ducking.
pub(crate) fn step_audio_managers(state: &mut AppState, dt: Duration, is_paused: bool) {
    let ducking_mode = resolve_audio_ducking_mode(state, is_paused);
    step_bgm_manager(state, dt, ducking_mode);
    crate::audio_dispatch::tick_standalone_stage_audio(state, dt.as_secs_f32(), is_paused);
    step_se_pool_manager(state, dt, ducking_mode);
    step_pocket_radio(state, dt, is_paused);
}

fn resolve_radio_ducking_state(
    state: &AppState,
    is_paused: bool,
) -> sh2_core::ai::radio::RadioDuckingState {
    if state.ingame_menus.map_viewer.is_open || state.ingame_menus.memo_reader.is_open {
        sh2_core::ai::radio::RadioDuckingState::MapOrMemo
    } else if is_paused
        || state.menu_ctrl.pause_menu.is_open
        || state.ingame_menus.is_any_open()
        || matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(sh2_core::campaign::CampaignPhase::OverlayMenu(_))
        )
    {
        sh2_core::ai::radio::RadioDuckingState::PauseOrInventory
    } else {
        sh2_core::ai::radio::RadioDuckingState::Normal
    }
}

fn sync_pocket_radio_inputs(state: &mut AppState, is_paused: bool) {
    let camera_pos = state.sim_core.active_camera_eye(1.0);
    let wvs_matrix = state.sim_core.active_ps2_wvs_matrix(1.0);
    let ducking_state = resolve_radio_ducking_state(state, is_paused);
    let radio_volume = state.ingame_menus.inventory.radio_volume;

    // Resolve Stage 5 `WorldSource` (`0x0059e0c5`) & `ForcedFirstEnemy` (`0x0059d9b0`) radio modes.
    let radio_mode = if state.campaign_orchestrator.is_some() {
        sh2_core::ai::radio::resolve_stage_radio_mode(state.sim_core.scenario.current_stage, |id| {
            state.sim_core.scenario.has_flag(id as u32)
        })
    } else {
        sh2_core::ai::radio::RadioMode::Normal
    };
    state.combat_arena.ai.radio_evaluator.mode = radio_mode;

    // Retail `sh2pc.exe` `RadioNoise` (`FUN_0048c710` `sh2pc_00480000.c:7703-7717`):
    // Mute radio outside active gameplay (`DAT_00932174 != 0xd`) and during DramaDemo / FMV / Save
    // / Loading (`DAT_00932178` in `{7, 9, 11, 12}`). `DoorTransition` is also defensively muted so
    // static never bleeds across fade-out (retail `EventExecMove` uses submode `1` and clears room
    // enemies on reload).
    let in_muted_phase = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished)
        || matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(
                sh2_core::campaign::CampaignPhase::Prologue { .. }
                    | sh2_core::campaign::CampaignPhase::RoomLoading { .. }
                    | sh2_core::campaign::CampaignPhase::DramaDemo { .. }
                    | sh2_core::campaign::CampaignPhase::DoorTransition { .. }
                    | sh2_core::campaign::CampaignPhase::FmvPlayback { .. }
                    | sh2_core::campaign::CampaignPhase::OverlayMenu(
                        sh2_core::campaign::OverlayMenuKind::Save
                    )
                    | sh2_core::campaign::CampaignPhase::GameOverFadeOut
                    | sh2_core::campaign::CampaignPhase::GameOver
                    | sh2_core::campaign::CampaignPhase::EndingCredits { .. }
            )
        );

    let radio_active_room = state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some();
    // Mode 1 (`WorldSource`) plays before James owns the Pocket Radio (`FUN_0048c710:7705-7706`:
    // `DAT_01f7a7e0 & 0x80000` is only required when `radio_mode == 0`). In Mode 2
    // (`ForcedFirstEnemy`), James already has the radio (`cutscene_handoff.rs` sets `radio_on = true`),
    // so respecting `radio_on` lets the player mute Mode 2 via Inventory (`FUN_0048c710:7705`).
    let radio_allowed_by_mode = match radio_mode {
        sh2_core::ai::radio::RadioMode::Normal => {
            state.active_test_room == TestRoomKind::CombatArena || state.sim_core.scenario.radio_on
        }
        sh2_core::ai::radio::RadioMode::WorldSource { .. } => true,
        sh2_core::ai::radio::RadioMode::ForcedFirstEnemy => state.sim_core.scenario.radio_on,
    };
    let radio_enabled = radio_active_room && !in_muted_phase && radio_allowed_by_mode;
    state.combat_arena.radio_enabled = radio_enabled;
    state
        .combat_arena
        .ai
        .set_radio_listener(camera_pos, wvs_matrix);
    state.combat_arena.ai.radio_evaluator.ducking_state = ducking_state;
    state.combat_arena.ai.radio_evaluator.volume_level = radio_volume;
}

fn step_pocket_radio(state: &mut AppState, dt: Duration, is_paused: bool) {
    sync_pocket_radio_inputs(state, is_paused);
    let radio_enabled = state.combat_arena.radio_enabled;
    if is_paused || !radio_enabled {
        let player_pos = state.sim_core.scenario.player_position;
        state
            .combat_arena
            .ai
            .step_radio_only(radio_enabled, player_pos, dt.as_secs_f32());
    }
    crate::audio_dispatch::dispatch_pocket_radio(state);
}

fn resolve_audio_ducking_mode(state: &AppState, is_paused: bool) -> sh2_audio::BgmDuckingMode {
    let in_overlay = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(sh2_core::campaign::CampaignPhase::OverlayMenu(_))
    );
    let game_mode = if is_paused
        || state.menu_ctrl.pause_menu.is_open
        || state.ingame_menus.is_any_open()
        || in_overlay
    {
        5 // Pause / Inventory / Map / Memo / Options (`0.5` ducking)
    } else {
        4 // Normal gameplay
    };
    let drama_demo_id = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished)
        .map_or(0, |s| s.player.info.demo_no as i32);
    sh2_audio::bgm_ducking_mode_from_game_state(game_mode, drama_demo_id)
}

fn update_listener_acoustics_and_footsteps(state: &mut AppState) {
    let p_pos = state.sim_core.scenario.player_position;
    let (listener_yaw, _listener_pitch) = state.sim_core.active_listener_yaw_pitch(1.0);
    let fwd = glam::Vec3::new(listener_yaw.sin(), 0.0, listener_yaw.cos());
    let is_interior_map = !matches!(
        state.active_test_room,
        TestRoomKind::ObservationDeck | TestRoomKind::SurfaceSfxTestRoom
    );
    let active_cam_record = state.sim_core.camera.cam_file.as_ref().and_then(|cam| {
        state
            .sim_core
            .camera
            .active_road_index
            .and_then(|idx| cam.records.get(idx))
            .or_else(|| cam.find_active_record([p_pos.x, p_pos.y, p_pos.z], 50.0))
    });
    if let Some(ref mut eng) = state.audio_engine {
        eng.set_listener_transform(p_pos, fwd);
        eng.update_room_acoustics_from_record(active_cam_record, is_interior_map);
    }
    if state.sim_core.footstep_triggered_since_last_poll {
        state.sim_core.footstep_triggered_since_last_poll = false;
        let is_running = state.sim_core.last_locomotion.state.is_running();
        if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
            let _ = bank.play_footstep(
                eng,
                state.active_maria,
                state.sim_core.active_floor_material,
                is_running,
                state.sim_core.last_locomotion.footstep_volume,
            );
        }
        // Kick up `Effect2/hh_class_raise_dust_phenomenon_00.c` (`0x0025b2e0`) airborne dust motes
        // on running footsteps using exact `HH_Effect_Object_Ground_Impact_Post` (`0x0025aa30`
        // line 221: `y - 50.0`) and `HH_Class_Plural_Phenomenon_01` (`0x00286ea0` line 216,
        // `0x0037b490`: `[0.0, -2500.0, 0.0]`).
        if is_running {
            let spawn_pos = p_pos
                + glam::Vec3::new(0.0, sh2_core::lighting::GROUND_IMPACT_FOOT_Y_OFFSET_MM, 0.0);
            let impact_vel =
                glam::Vec3::from_array(sh2_core::lighting::PLURAL_PHENOMENON_RAISE_DUST_VEL);
            state
                .dust_system
                .spawn_raise_dust(spawn_pos, impact_vel, p_pos.y);
        }
    }
    if state.sim_core.tired_breath_triggered_since_last_poll {
        state.sim_core.tired_breath_triggered_since_last_poll = false;
        if !state.active_maria {
            // Retail `SLUS_202.28` `shJamesSoundOn` (`0x00284380`) & `sh2pc.exe` `FUN_0054a1d0:6658`:
            // `SeCallPos(0x2B09, 0.3, &james.pos, 0)` (camera-distance attenuated & screen-space panned).
            let se_listener = sh2_audio::SeListenerContext {
                camera_pos: state.sim_core.active_camera_eye(1.0),
                player_pos: p_pos,
                wvs_matrix: state.sim_core.active_ps2_wvs_matrix(1.0),
                room_id: state.bgm_manager.room_id as u16,
            };
            let mut pool_actions = Vec::new();
            state.se_pool.call_pos(
                sh2_core::simulation::JAMES_TIRED_BREATH_VOLUME,
                sh2_core::simulation::SE_JAMES_TIRED_BREATH,
                Some(p_pos),
                0,
                &se_listener,
                &mut pool_actions,
            );
            crate::audio_dispatch::dispatch_se_pool_actions(state, &pool_actions);
        }
    }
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
) -> Vec<u32> {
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

    sync_pocket_radio_inputs(state, false);
    for _ in 0..ticks_processed {
        state.combat_arena.player_position = state.sim_core.scenario.player_position;
        state.combat_arena.flashlight_on = state.sim_core.scenario.flashlight_on;
        let is_modern_cam = state.sim_core.active_camera_mode().is_modern();
        state.combat_arena.free_aim_mode = is_modern_cam;
        if is_modern_cam && ready_held {
            let (_aim_origin, aim_dir) = state.sim_core.active_aim_ray();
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
            .apply_control_options(&state.menu_ctrl.options_menu.draft_config.controls);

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

        let prev_enemy_states: Vec<(f32, bool)> = state
            .combat_arena
            .ai
            .enemies
            .iter()
            .map(|e| (e.controller.health(), e.is_dead()))
            .collect();

        if state.campaign_orchestrator.is_some() {
            state.combat_arena.tick_with_collision_input(
                combat_input,
                Some(&state.sim_core.collision),
                tick_dt,
            );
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

        // Dispatch `Effect2` hit splashes, `shBattleSetSoundDamage` (`0x001207c0`) impact SFX,
        // and dying blood pools (`enDyingExec` -> `enEfctBloodPool`).
        let is_stomp_mode = state.combat_arena.player.mode == sh2_core::combat::CombatMode::Stomp;
        let active_weapon = state.combat_arena.player.weapon;
        let hit_rand_seed = state.combat_arena.player.attack_sequence;
        for (idx, enemy) in state.combat_arena.ai.enemies.iter().enumerate() {
            if let Some(&(prev_hp, prev_dead)) = prev_enemy_states.get(idx) {
                let damaged = enemy.controller.health() < prev_hp - 0.01;
                let just_killed = !prev_dead && enemy.is_dead();
                if damaged || (just_killed && is_stomp_mode) {
                    let hit_pos = enemy.position() + glam::Vec3::new(0.0, -700.0, 0.0);
                    let hit_dir = enemy.position() - state.combat_arena.player_position;
                    state.blood_system.post_hit_splash(hit_pos, hit_dir);
                    if let Some((se_id, _vol)) = sh2_core::combat::resolve_enemy_hit_sfx(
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
        atk_pressed = false;
        guard_pressed = false;
        native_light_pressed = false;
        native_heavy_pressed = false;

        state.sim_core.scenario.player_position = state.combat_arena.player_position;
        let mode = state.combat_arena.player.mode;
        let sync_free_aim_yaw = state.combat_arena.free_aim_mode
            && (ready_held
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
    triggered_sfx
}

fn sync_combat_player_animation_and_sfx(state: &mut AppState, triggered_sfx: &[u32]) {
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
    sync_continuous_weapon_sfx(state, false);
}

/// Starts, volume-modulates, or stops the tracked looping `voice.afs` weapon SFX streams
/// (`0x2b24` Chainsaw start/idle, `0x2b25` Chainsaw attack rev, `0x2b27` Hyper Spray hiss)
/// matching `SLUS_202.28` `Chacter/m3_play_efect.c:976-1009` and `m3_play.c:2636, 2966`.
pub(super) fn sync_continuous_weapon_sfx(state: &mut AppState, paused: bool) {
    let desired = if paused {
        sh2_core::combat::ContinuousWeaponSfxState::default()
    } else {
        state.combat_arena.player.continuous_weapon_sfx()
    };
    let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) else {
        return;
    };
    for (se_id, vol_opt) in [
        (
            sh2_core::combat::SE_CHAINSAW_IDLE_START,
            desired.chainsaw_idle_vol,
        ),
        (
            sh2_core::combat::SE_CHAINSAW_ATTACK_REV,
            desired.chainsaw_attack_vol,
        ),
        (
            sh2_core::combat::SE_HYPER_SPRAY_SHOT,
            desired.hyper_spray_vol,
        ),
    ] {
        if let Some(vol) = vol_opt {
            let _ = bank.play_looping_se_id(eng, se_id, vol);
            bank.set_looping_se_volume(eng, se_id, vol);
        } else {
            bank.stop_looping_se_id(se_id);
        }
    }
}

fn step_bgm_manager(state: &mut AppState, dt: Duration, ducking_mode: sh2_audio::BgmDuckingMode) {
    let (bgm_stage_id, bgm_flags) = state.active_bgm_stage_and_flags();
    state.bgm_manager.event_flags = bgm_flags;
    state.bgm_manager.set_ducking_mode(ducking_mode);
    let (hp_ratio, min_enemy_dist_xz) = if state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some()
    {
        let p_hp = if state.campaign_orchestrator.is_some() {
            (state.sim_core.scenario.health / state.sim_core.scenario.max_health.max(1.0))
                .clamp(0.0, 1.0)
        } else {
            (state.combat_arena.player.health / state.combat_arena.player.max_health.max(1.0))
                .clamp(0.0, 1.0)
        };
        let p_pos = state.sim_core.scenario.player_position;
        let min_dist = state
            .combat_arena
            .ai
            .enemies
            .iter()
            .filter(|e| !e.is_dead() && e.is_aggroed())
            .map(|e| {
                let pos = e.position();
                let dx = pos.x - p_pos.x;
                let dz = pos.z - p_pos.z;
                (dx * dx + dz * dz).sqrt()
            })
            .fold(None::<f32>, |acc, d| Some(acc.map_or(d, |a| a.min(d))));
        (p_hp, min_dist)
    } else {
        (1.0, None)
    };
    if let Err(e) = state.bgm_manager.tick(
        bgm_stage_id,
        state.sim_core.scenario.player_position,
        hp_ratio,
        min_enemy_dist_xz,
        dt.as_secs_f32(),
        state.audio_engine.as_mut(),
    ) {
        tracing::warn!("[BGM] SeBgmManager tick warning: {:?}", e);
    }
}

fn step_se_pool_manager(
    state: &mut AppState,
    dt: Duration,
    ducking_mode: sh2_audio::BgmDuckingMode,
) {
    crate::audio_dispatch::sync_se_pool_3d_bank(state);
    let listener = sh2_audio::SeListenerContext {
        camera_pos: state.sim_core.active_camera_eye(1.0),
        player_pos: state.sim_core.scenario.player_position,
        wvs_matrix: state.sim_core.active_ps2_wvs_matrix(1.0),
        room_id: state.bgm_manager.room_id as u16,
    };
    let mut actions = Vec::new();
    let mut finished_2d = [false; sh2_audio::SE_2D_SLOT_COUNT];
    if let Some(ref bank) = state.audio_bank {
        for (idx, slot_opt) in state.se_pool.slots_2d.iter().enumerate() {
            if let Some(slot) = slot_opt {
                if !bank.is_2d_se_playing(slot.se_id) {
                    finished_2d[idx] = true;
                }
            }
        }
    }
    state.se_pool.tick_2d_with_finished(
        &listener,
        ducking_mode,
        dt.as_secs_f32(),
        &finished_2d,
        &mut actions,
    );
    let mut finished_channels = [false; sh2_audio::SE_3D_CHANNEL_COUNT];
    if let Some(ref bank) = state.audio_bank {
        for (idx, ch_opt) in state.se_pool.channels_3d.iter().enumerate() {
            if let Some(ch) = ch_opt {
                let playing = bank.is_2d_se_playing(ch.se_id)
                    || bank
                        .active_spatial_voices
                        .get(&ch.se_id)
                        .is_some_and(|v| !v.is_finished());
                if !playing {
                    finished_channels[idx] = true;
                }
            }
        }
    }
    state
        .se_pool
        .tick_3d(&listener, &finished_channels, &mut actions);
    crate::audio_dispatch::dispatch_se_pool_actions(state, &actions);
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
