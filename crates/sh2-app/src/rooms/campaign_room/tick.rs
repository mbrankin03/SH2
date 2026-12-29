//! Per-frame campaign stepping, outdoor tile upload polling, phase side effects, and 3D/FMV rendering.

use std::time::Duration;

use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::fmv_player::{
    clear_ldr_output_black, fade_out_fmv_audio, stop_active_fmv_session_with_bgm_policy,
    tick_and_render_fmv_frame,
};
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_core::campaign::{CampaignPhase, OverlayMenuKind};
use sh2_core::cutscene::DramaDemoStep;

use super::{
    apply_campaign_gamepad_directions, apply_campaign_gamepad_snapshot, cutaway,
    step_campaign_orchestrator_if_unpaused, CampaignRoomController,
};

pub(super) fn tick_and_render_3d(
    state: &mut AppState,
    dt: Duration,
    dt_sec: f32,
    aspect: f32,
    grain_pct: u32,
    is_paused: bool,
    is_in_game: bool,
) {
    if state.campaign_orchestrator.is_none() {
        CampaignRoomController::start_session(state, false);
    }

    // Texture quality reloads are triggered asynchronously on explicit Options Apply
    // (`menu_events.rs`), never eagerly while browsing `draft_config` (`SH2-219`, Bug #24).
    let streaming_mode = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .outdoor_streaming_mode;
    let delayed_fade_in = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_delayed_fade_in;

    // Poll gamepad once per frame for Campaign Confirm/Cancel edges (`SH2-213`) and cache the
    // snapshot for `CombatArenaRoomController` (`camera_wiring.rs`) to avoid double-draining `gilrs`.
    let in_fmv_for_pad = state
        .campaign_orchestrator
        .as_ref()
        .is_some_and(|o| matches!(o.phase, CampaignPhase::FmvPlayback { .. }));
    let in_drama_demo_for_pad = state
        .campaign_orchestrator
        .as_ref()
        .is_some_and(|o| matches!(o.phase, CampaignPhase::DramaDemo { .. }));
    let gp_prog_dir_held = if !is_paused {
        let mut gp = state
            .frame_gamepad_snapshot
            .take()
            .unwrap_or_else(|| state.gamepad.poll());
        let prog_or_elevator_active = cutaway::has_active_cutaway(state)
            || state.sim_core.scenario.prog_runner.is_running()
            || state.sim_core.scenario.active_elevator.is_some();
        apply_campaign_gamepad_snapshot(
            &mut state.campaign_messages,
            &mut state.campaign_pending_input,
            in_fmv_for_pad,
            in_drama_demo_for_pad,
            &mut gp,
        );
        let dir_held = apply_campaign_gamepad_directions(
            &mut state.campaign_pending_input,
            &mut state.campaign_gamepad_stick_mask,
            prog_or_elevator_active,
            &mut gp,
        );
        if (state.campaign_pending_input.prog_dir_down
            & (sh2_core::events::PROG_KEY_LEFT | sh2_core::events::PROG_KEY_RIGHT))
            != 0
            && state.campaign_messages.toggle_yes_no_selection()
        {
            state.campaign_pending_input.prog_dir_down &=
                !(sh2_core::events::PROG_KEY_LEFT | sh2_core::events::PROG_KEY_RIGHT);
        }
        state.frame_gamepad_snapshot = Some(gp);
        dir_held
    } else {
        state.frame_gamepad_snapshot = None;
        0
    };

    // Preserve queued inputs (such as `item_use_id` from Inventory `Use`/`Combine`) while
    // `is_paused` is true during the 0.5s Inventory fade-out so they are not dropped before
    // `orch.step` runs on the first unpaused frame. Also keep held `StageProgramRunner`
    // D-pad directions across frames while unpaused (SH2-165).
    let mut tick_input = if is_paused {
        sh2_core::campaign::CampaignTickInput::default()
    } else {
        let held_dir = state.campaign_pending_input.prog_dir_held;
        let mut input = std::mem::take(&mut state.campaign_pending_input);
        state.campaign_pending_input.prog_dir_held = held_dir;
        input.prog_dir_held |= gp_prog_dir_held;
        input
    };
    // Keep campaign `.cam` camera rail loading strictly 1:1 with retail PC/PS2 (`data/bg/...`),
    // regardless of texture quality tier (`SH2-273`): `sh2e/bg/ob/ob01.cam` alters Record [4]
    // `max_hy` from `-2000.0` to `-2720.0` (+628 mm overhead angle) and Record [1] `lim_rd.x2`.
    tick_input.prefer_sh2ee = false;
    tick_input.enable_sh2ee_world_fixes = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;
    let in_drama_demo = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::DramaDemo { .. })
    );
    tick_input.drama_demo_finished = in_drama_demo
        && state.async_loader.pending_cutscene.is_none()
        && state
            .drama_demo_session
            .as_ref()
            .is_none_or(|s| s.player.step == DramaDemoStep::Finished);
    tick_input.drama_demo_frame = in_drama_demo
        .then(|| {
            state
                .drama_demo_session
                .as_ref()
                .map(|s| s.player.msg_frame.max(s.player.scene_frame))
        })
        .flatten();
    tick_input.retract_doorway_piston = in_drama_demo
        && state
            .drama_demo_session
            .as_ref()
            .is_some_and(|s| s.player.piston_fix.doorway_piston_culled);
    let was_fmv = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::FmvPlayback { .. })
    );
    let was_fmv_playing = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::FmvPlayback {
            exit_state: sh2_core::campaign::FmvExitState::Playing,
            ..
        })
    );
    tick_input.fmv_finished =
        state.fmv_session.is_none() && state.async_loader.pending_fmv.is_none() && was_fmv_playing;
    tick_input.active_stage_se_ids = crate::audio_dispatch::collect_active_stage_se_ids(state);
    #[cfg(feature = "dev-tools")]
    {
        tick_input.dev_skeleton_key = state
            .dev_assists
            .skeleton_key_active(state.dev_console.enabled);
    }
    // `SLUS_202.28` `PlayerEventDeadAnimeFinish` (`0x00283820`, `DAT_003c8410 == 2`):
    // while `CombatMode::Dying` is playing, hold off Game Over fade-out until collapse finishes.
    tick_input.player_death_anim_in_progress =
        state.combat_arena.player.mode == sh2_core::combat::CombatMode::Dying;
    // Live Maria companion telemetry (`sh2pc.exe` `0x0048ed1e..0x0048ed8c` & `PlayerEventMariaDeadly` `0x00283880`).
    if state.combat_arena.ai.maria.is_present && !state.active_maria {
        tick_input.maria_distance_mm = Some(state.combat_arena.ai.maria.distance_to_james);
        tick_input.maria_bumped = state.combat_arena.ai.maria.bumped_this_tick;
        tick_input.maria_dead = state.combat_arena.ai.maria.is_dead();
    }
    let was_player_locked = state
        .campaign_orchestrator
        .as_ref()
        .is_some_and(|o| o.player_locked);
    let was_game_over = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::GameOver)
    );
    let was_save_menu_fade_out = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::SaveMenuFadeOut)
    );
    if was_game_over {
        // Confirm/Cancel during Game Over skips into smooth fade-out (`sh2pc.exe` `FUN_00497ad0`)
        // rather than hard-cutting straight to Title before `GameOverScreen` finishes fading.
        if tick_input.confirm_terminal_exit
            || tick_input.action_pressed
            || tick_input.cancel_pressed
        {
            state.ingame_menus.gameover.request_skip();
            tick_input.confirm_terminal_exit = false;
            tick_input.action_pressed = false;
            tick_input.cancel_pressed = false;
        }
        tick_input.gameover_finished = state.ingame_menus.gameover.is_done();
    }

    if let Some(ref mut ls) = state.loading_screen {
        ls.tick(dt_sec);
    }

    // Clamp single-frame campaign delta to PS2 `shSetDF(2)` (`2.0 / 60.0` s, `SLUS_202.28`
    // `0x00220170`) so any OS/load hiccup cannot consume an entire fade ramp in one tick.
    // Under `--dev` speed-playtest fast-forward (`SH2-380`), scale the cap proportionally.
    #[cfg(feature = "dev-tools")]
    let dev_time_scale = state
        .dev_assists
        .effective_time_scale(state.dev_console.enabled);
    #[cfg(not(feature = "dev-tools"))]
    let dev_time_scale = 1.0_f32;
    let campaign_dt_sec = dt_sec.min((2.0 / 60.0) * dev_time_scale);
    // Only step `CampaignOrchestrator` and apply its `CampaignEffects` when `!is_paused`.
    // In `SLUS_202.28` `PlayableMain` (`0x0020b3c0`, `gamemain.c:462-636`), `ChizuMain`
    // (`0x001c6b90`, `Event/chizu.c:23-165`), `PauseDisp` (`0x00298bb0`, `pause.c:89-217`),
    // and retail `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0`) / `FUN_00401700` (`0x00401700`),
    // opening or closing Map (`M`), Pause, Inventory, Memo, Save/Load, or Options never
    // evicts or reloads resident 3D stage/NPC/prop models. Applying a default (empty)
    // `CampaignEffects` while `is_paused` would evict every resident NPC (wiping
    // `anim_clocks`) and every `Model_List` prop, stalling on the first unpaused frame
    // (`SH2-210`).
    if !is_paused {
        // Reconcile `EventEngine` (`EventExecDoor` `0x001a9f20` / `EventExecMessage` `0x001a9cc0`
        // waiting in `ev_e_step == 2`) with `CampaignMessageState`: if no standalone message is
        // displayed on screen (e.g. cleared or failed to resolve), immediately signal
        // `message_dismissed` (`fontGetStatus() == -2`) so James can never remain frozen with
        // no visible text (`SH2-305`).
        let waiting_for_standalone_msg = state.campaign_orchestrator.as_ref().is_some_and(
            sh2_core::campaign::CampaignOrchestrator::is_waiting_for_standalone_message,
        );
        if waiting_for_standalone_msg && !state.campaign_messages.has_standalone_active() {
            tick_input.message_dismissed = true;
        }
    }

    #[cfg(feature = "dev-tools")]
    let photo_mode_pauses_gameplay = state.photo_mode.active
        && (!state.photo_mode.in_cutscene || state.photo_mode.director.cutscene_paused);
    #[cfg(not(feature = "dev-tools"))]
    let photo_mode_pauses_gameplay = false;

    let effects = if let Some(mut orch) = state.campaign_orchestrator.take() {
        let eff = if is_paused {
            // `SLUS_202.28` `mcSaveMenu` (`0x00242c70`) / `sh2pc.exe` `FUN_00453d60`
            // (`0x00453d60`): advance only the `1.5s` red fade-in / `1.5s` black exit fade-out
            // while 3D gameplay is paused so the Save UI never deadlocks (`SH2-335`) and never
            // emits empty `CampaignEffects` (`SH2-210`).
            if !state.menu_ctrl.pause_menu.is_open && !photo_mode_pauses_gameplay && !dt.is_zero() {
                let real_campaign_dt_sec = dt.as_secs_f32().min(2.0 / 60.0);
                orch.delayed_fade_in_fix = delayed_fade_in;
                orch.tick_save_menu_fade(real_campaign_dt_sec);
            }
            None
        } else {
            step_campaign_orchestrator_if_unpaused(
                &mut orch,
                &mut state.sim_core,
                &tick_input,
                campaign_dt_sec,
                streaming_mode,
                delayed_fade_in,
                false,
            )
        };
        state.campaign_orchestrator = Some(orch);
        eff
    } else {
        None
    };

    let is_fmv_now = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::FmvPlayback { .. })
    );
    let now_fmv_fading_skip = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::FmvPlayback {
            exit_state: sh2_core::campaign::FmvExitState::FadingOutSkip,
            ..
        })
    );
    if was_fmv_playing && now_fmv_fading_skip {
        let fade_dur = Duration::from_secs_f32(1.0 / sh2_core::campaign::PS2_DEFAULT_FADE_SPEED);
        fade_out_fmv_audio(state, fade_dur);
    }
    if was_fmv && !is_fmv_now {
        stop_active_fmv_session_with_bgm_policy(state, false);
    }

    if !is_paused && state.drama_demo_session.is_none() {
        let voice_pos = state
            .audio_engine
            .as_ref()
            .and_then(|eng| eng.voice_playback_position_secs());
        state
            .campaign_ambient_voice
            .tick(campaign_dt_sec, voice_pos);
    }

    let (mut allow_sim, performed_sync_load) = match effects {
        Some(effects) => {
            let allow = effects.allow_gameplay_sim;
            let synced = CampaignRoomController::apply_effects(state, effects);
            (allow, synced)
        }
        None => (false, false),
    };
    // Lock James while a standalone non-`ev_prog` message (e.g. `EventExecChizuFail`
    // `SLUS_202.28` `0x001aae40` -> `SCNowPlayableEventSwitch(_sh2jms, 1)`) is displayed.
    if allow_sim && state.campaign_messages.has_standalone_active() {
        allow_sim = false;
        state.sim_core.tick_locked_event_idle(campaign_dt_sec);
    }

    // Drain completed background outdoor `.map` + `.cld` tile loads (`SH2-183`, `SH2-219`).
    // Limit to 1 tile upload per frame so 4K tile swaps never spike frame time.
    const MAX_OUTDOOR_UPLOADS_PER_FRAME: usize = 1;
    let uploaded_blocks = state
        .outdoor_tile_pool
        .poll_uploads(&state.render_ctx, MAX_OUTDOOR_UPLOADS_PER_FRAME);
    if !uploaded_blocks.is_empty() {
        if let Some(ref mut orch) = state.campaign_orchestrator {
            for block_no in uploaded_blocks {
                orch.outdoor_streamer.mark_resident(block_no);
            }
        }
    }
    if let Some(merged_collision) = state.outdoor_tile_pool.take_merged_collision_if_dirty() {
        state.sim_core.collision = merged_collision;
    }

    match state.campaign_orchestrator.as_ref().map(|o| &o.phase) {
        Some(CampaignPhase::GameOver) => {
            if !was_game_over {
                state.ingame_menus.gameover = sh2_ui::GameOverScreen::new();
                // `sh2pc.exe` `FUN_00497ad0` (`0x00497ad0`, `0x3f4` + `0xeaef`):
                // silence active stage BGM and looping/spatial SEs when entering Game Over.
                state.bgm_manager.stop_all(state.audio_engine.as_mut());
                state.se_pool.reset();
                state.chainsaw_sfx.stop();
                state.standalone_stage_audio.reset();
                if let Some(ref mut eng) = state.audio_engine {
                    eng.stop_radio_tracks();
                }
                if let Some(ref mut bank) = state.audio_bank {
                    bank.stop_all_gameplay_se();
                }
            }
            state.ingame_menus.gameover.tick(dt_sec);
        }
        Some(CampaignPhase::ActiveGameplay) => {
            if should_clear_save_load_on_active_gameplay(was_save_menu_fade_out) {
                state.ingame_menus.save_load = None;
                state.ingame_menus.pending_save_thumbnail_capture = false;
                state.ingame_menus.cached_save_thumbnail = None;
            }
            state.ingame_menus.red_cross.tick(
                dt_sec,
                state.sim_core.scenario.health,
                state.sim_core.scenario.max_health,
            );
        }
        Some(CampaignPhase::SaveMenuFadeOut) => {
            // `frame/mod.rs` -> `state.ingame_menus.tick(real_dt)` already ticks `save_load`
            // once per frame with real `dt` (`SH2-335`).
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Save)) => {
            if state.ingame_menus.save_load.is_none() {
                state.clear_held_gameplay_keys();
                state.ingame_menus.save_load = Some(crate::ingame_menus::build_save_load_screen(
                    state,
                    sh2_ui::SaveLoadMode::Save,
                ));
            }
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Map)) => {
            if !state.ingame_menus.map_viewer.is_open {
                let program_map_id = state
                    .campaign_orchestrator
                    .as_ref()
                    .and_then(|o| o.active_program_map_id);
                if let Some(map_id) = program_map_id {
                    crate::ingame_menus::open_map_by_id(state, map_id, false);
                } else {
                    crate::ingame_menus::open_map_direct(state, false);
                }
            }
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)) => {
            if !state.ingame_menus.inventory.is_open {
                crate::ingame_menus::open_inventory(state);
            }
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Memo)) => {
            if !state.ingame_menus.memo_reader.is_open {
                crate::ingame_menus::open_memo_reader(state, false);
            }
        }
        Some(CampaignPhase::EndingCredits {
            ending_stage,
            showing_results: false,
        }) => {
            let stage = *ending_stage;
            let seq = state.campaign_credits_seq.get_or_insert_with(|| {
                let ending = match stage {
                    48 => sh2_core::endings::GameEnding::Leave,
                    49 => sh2_core::endings::GameEnding::Maria,
                    50 => sh2_core::endings::GameEnding::InWater,
                    51 => sh2_core::endings::GameEnding::Rebirth,
                    52 => sh2_core::endings::GameEnding::Dog,
                    53 => sh2_core::endings::GameEnding::Ufo,
                    54 => sh2_core::endings::GameEnding::BornFromAWish,
                    _ => sh2_core::endings::GameEnding::Leave,
                };
                let sh2ee_installed = state.menu_ctrl.options_menu.sh2ee_installed;
                let sh2ee_enabled = state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .sh2ee_effectively_enabled(sh2ee_installed);
                let sh2ee_credits_active = sh2ee_enabled
                    && sh2_assets::AssetPathResolver::resolve()
                        .resolve_credits_bik(true)
                        .is_some_and(|(_, src)| {
                            src == sh2_assets::MovieResolutionSource::Sh2eeOverride
                        });
                sh2_ui::credits::EndingCreditsSequence::start_for_sh2ee(
                    ending,
                    sh2ee_credits_active,
                )
            });
            seq.tick(dt_sec, false);
            let prefer_sh2ee = state
                .menu_ctrl
                .options_menu
                .original_config
                .sh2ee_effectively_enabled(state.menu_ctrl.options_menu.sh2ee_installed);
            seq.prepare_ufo_slide_from_disk(&state.bgm_manager.game_root, prefer_sh2ee);
        }
        _ => {}
    }

    let now_in_drama_demo = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::DramaDemo { .. })
    );
    let now_prog_or_move_locked = state.campaign_orchestrator.as_ref().is_some_and(|o| {
        o.player_locked
            && !matches!(
                o.event_engine.step_state.ev_m_step,
                sh2_core::events::engine::EventExecMode::Door
                    | sh2_core::events::engine::EventExecMode::Message
                    | sh2_core::events::engine::EventExecMode::MapDisabledFail
            )
    });
    if (!in_drama_demo && now_in_drama_demo) || (!was_fmv && is_fmv_now) {
        // Mirror `SCNowDemoEventSwitch(sc, 1)` (`SLUS_202.28` `0x0011e730` / `sh2pc.exe`
        // `FUN_00538990` `0x00538990`) immediately on cutscene/FMV entry, including non-3D frames.
        state.sim_core.set_demo_event_active(true);
    }
    if (!in_drama_demo && now_in_drama_demo)
        || (!was_fmv && is_fmv_now)
        || (!was_player_locked && now_prog_or_move_locked)
    {
        // Match `sh2pc.exe` `FUN_005389c0` / `FUN_0053b4a0` (`0x0059d6c0..0x0059d6c8`):
        // reset latched movement/action keys when entering a cutscene, FMV, or locked
        // stage event program — never wipe live held movement keys on brief locked-door /
        // standalone message checks (`EventExecDoor` `0x001a9f20`) or on unlock (`SH2-258`, `SH2-305`).
        state.clear_held_gameplay_keys();
    }
    if (in_drama_demo && !now_in_drama_demo) || (was_fmv && !is_fmv_now && !now_in_drama_demo) {
        // Mirror `SCNowDemoEventSwitch(sc, 0)` + `sh2pc.exe` `FUN_0053b4a0` symmetrically on exit.
        state.sim_core.set_demo_event_active(false);
        state.async_loader.pending_cutscene = None;
        state.drama_demo_session = None;
        if in_drama_demo && !now_in_drama_demo {
            // Re-anchor NPC gameplay idle clips on cutscene exit (`sh2pc.exe` `0x005a07d9`,
            // `0x0059f516`, `0x0059f636`: `shCharacterHumanAGLAnimeSetP(angela, 0x0f3e)`).
            state.campaign_npcs.reset_anim_clocks();
        }
        if let Some(ref mut eng) = state.audio_engine {
            eng.stop_voice(Duration::from_millis(50));
        }
    }

    let fmv_exit_state = match state.campaign_orchestrator.as_ref().map(|o| &o.phase) {
        Some(CampaignPhase::FmvPlayback { exit_state, .. }) => Some(*exit_state),
        _ => None,
    };
    if let Some(exit_state) = fmv_exit_state {
        let keep_bgm_active = state
            .fmv_session
            .as_ref()
            .and_then(|s| sh2_audio::cutscene_bgm::find_cutscene_audio_mapping(s.meta.id))
            .is_some_and(|m| {
                m.bgm_action == sh2_audio::cutscene_bgm::CutsceneBgmAction::KeepActive
            });
        if keep_bgm_active && is_in_game {
            crate::rooms::combat_arena::render::step_audio_managers(state, dt, is_paused);
        }
        if state.fmv_session.is_none() {
            clear_ldr_output_black(state);
        } else {
            let effective_dt = match exit_state {
                sh2_core::campaign::FmvExitState::Playing => dt_sec,
                sh2_core::campaign::FmvExitState::FadingOutSkip => 0.0,
            };
            let _ = tick_and_render_fmv_frame(state, effective_dt, aspect, grain_pct, false);
        }
    } else if now_in_drama_demo && state.drama_demo_session.is_none() {
        // Cutscene is preparing on a background worker thread (`SH2-219`); keep the screen
        // cleanly black while pumping `winit` events.
        clear_ldr_output_black(state);
    } else {
        let is_rowing_boat = !now_in_drama_demo
            && sh2_core::campaign::CampaignBoatTracker::is_rowing_active(
                state.sim_core.scenario.current_stage,
                &state.sim_core.scenario.flags,
            );
        state.sim_core.camera.on_boat = is_rowing_boat;
        let (render_dt, render_dt_sec) = if performed_sync_load || is_paused {
            (Duration::ZERO, 0.0)
        } else {
            (dt, campaign_dt_sec)
        };
        if is_rowing_boat && !is_paused && allow_sim && !state.async_loader.is_blocking_gameplay() {
            super::boat::step_campaign_boat(state, render_dt, is_in_game);
        }
        // During `DramaDemo`, keep `is_paused` false (unless user opened Pause Menu) so
        // `step_cutscene_player` advances the `.dds` cutscene while `locks_gameplay_input()`
        // suppresses player locomotion. While rowing on Stage 38 Toluca Lake, bypass walking
        // locomotion (`render_paused = true`) so `RowboatController` owns James's pose.
        let render_paused = if now_in_drama_demo {
            is_paused
        } else {
            is_paused || !allow_sim || is_rowing_boat || state.async_loader.is_blocking_gameplay()
        };
        CombatArenaRoomController::tick_and_render_3d(
            state,
            render_dt,
            render_dt_sec,
            aspect,
            grain_pct,
            render_paused,
            is_in_game,
        );
    }

    // Always discard any unconsumed per-frame gamepad snapshot (e.g., during FMV, locked
    // message frames, overlays, or transitions) so stale input never leaks into a later frame.
    state.frame_gamepad_snapshot = None;
}

/// Returns `true` only on the actual `SaveMenuFadeOut -> ActiveGameplay` phase transition so
/// Save/Load opened from the Pause Menu (`Save Anywhere` / `Load Game`, where `pause_menu` closes
/// while `CampaignPhase` remains `ActiveGameplay`) is never cleared on the next frame (`SH2-317`).
#[must_use]
pub(crate) const fn should_clear_save_load_on_active_gameplay(
    was_save_menu_fade_out: bool,
) -> bool {
    was_save_menu_fade_out
}
