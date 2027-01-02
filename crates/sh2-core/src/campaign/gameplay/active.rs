//! Active-gameplay tick handler (`EventMain` `0x001a7810` / `EventMainStandard` `0x001a7b50`).

use super::ending_hooks::tick_ending_telemetry_and_room;
use super::prog_step::step_active_stage_program;
use super::{sync_outdoor_streaming, tick_stage_events, GameplayStepOutcome};
use crate::campaign::io::{CampaignEffects, CampaignTickInput};
use crate::campaign::state::{
    CutawayFadeState, ScreenFadeState, PS2_DEFAULT_FADE_SPEED, SE_GAME_OVER,
};
use crate::event_camera::EventCameraSystem;
use crate::events::engine::{EventEngine, PlayerAnimSignal};
use crate::events::triggers::EventEvalInput;
use crate::simulation::SimulationCore;
use crate::types::ItemListEntry;
use crate::world::OutdoorTileStreamer;

/// Executes one frame of [`CampaignPhase::ActiveGameplay`] (`PlayableMain` step `4` `0x0020b73c` /
/// `EventMain` `0x001a7810`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_active_gameplay(
    sim: &mut SimulationCore,
    event_engine: &mut EventEngine,
    event_camera: &mut EventCameraSystem,
    outdoor_streamer: &mut OutdoorTileStreamer,
    fade: &mut ScreenFadeState,
    cutaway_fade: &mut CutawayFadeState,
    play_time_secs: &mut f64,
    player_locked: &mut bool,
    scratch_stage_items: &mut Vec<ItemListEntry>,
    cached_stage_items_id: &mut Option<u16>,
    input: &CampaignTickInput,
    dt_sec: f32,
    effects: &mut CampaignEffects,
) -> GameplayStepOutcome {
    if dt_sec > 0.0 {
        *play_time_secs += f64::from(dt_sec);
        let numeric_room = tick_ending_telemetry_and_room(sim, input, dt_sec, effects);
        // `SLUS_202.28` `EventMain` (`0x001a785c`) / `sh2pc.exe` (`0x0048e81b`) + SH2:EE
        // `Patches/FlashlightClockPush.cpp` Room 208 clock push `sys.flag` mask.
        let cam_y = sim.active_camera_eye(1.0).y;
        sim.scenario.event_main_sys_flags &= crate::world::event_main_sys_flag_mask(
            numeric_room,
            cam_y,
            input.enable_sh2ee_world_fixes,
        );
    }

    // 1. Check `PlayerEventJamesDeadly` (`0x00283840`), `PlayerEventMariaDeadly` (`0x00283880` /
    //    `FUN_0053b100` `0x0053b100`, `Event/event.c:258`), and `PlayerEventDeadAnimeFinish`
    //    (`0x00283820` / `FUN_0053b0d0` `0x0053b0d0`, `Event/event.c:312-325`):
    //    - While `DAT_003c8410 != 2` (`player_death_anim_in_progress` for James's
    //      `CombatMode::Dying` or Maria's fatal `mar_sub_damage` clip), lock player input and
    //      suppress menus/events while the death collapse animation plays.
    //    - Once `DAT_003c8410 == 2` (`!player_death_anim_in_progress`), start the PS2 fade-out
    //      (`ScreenEffectFadeStart(1.0, 1)`), clear messages (`fontClear()`), play `SE_GAME_OVER`
    //      (`shSdCall(0x3f4)`), and enter `GameOverFadeOut` -> `GameOver`.
    let maria_fatal = sim.scenario.flags.get(15) && input.maria_dead;
    if sim.scenario.health <= 0.0 || maria_fatal {
        *player_locked = true;
        if input.player_death_anim_in_progress {
            // Keep 3D simulation & combat/companion animation stepping so `CombatMode::Dying`
            // or Maria's fatal `mar_sub_damage` (`0x00225690`) clip advances to completion
            // (`PlayerEventDeadAnimeFinish` `0x00283820` / `FUN_0053b0d0` `0x0053b0d0`).
            effects.allow_gameplay_sim = true;
            return GameplayStepOutcome::Continue;
        }
        fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
        effects.sound_effects.push(SE_GAME_OVER);
        effects.clear_message = true;
        return GameplayStepOutcome::EnterGameOver;
    }

    // 2. Check overlay menu toggle (`PlayerEventButtonCheck` `0x001a78cc` / `PauseSetType` `0x0020b854`).
    //    Retail `sh2pc.exe` `FUN_0048e800` (`0x0048e800`, `sh2pc_00480000.c:9041`: `if (DAT_01f7a958 == 0)`)
    //    and `FUN_00401d10` (`0x00401d10`, `sh2pc_00400000.c:2835`: `if (DAT_01f7a958 != 0) return 1;`):
    //    suppress Inventory/Map/Pause overlay toggles whenever an event program, 2D cutaway,
    //    cutaway fade, multi-floor elevator, or player-locked event is active (`SH2-521`).
    let event_blocks_overlay = *player_locked
        || sim.scenario.prog_runner.is_running()
        || sim.scenario.cutaway_overlay.active_picture().is_some()
        || sim.scenario.active_elevator.is_some()
        || !matches!(cutaway_fade, CutawayFadeState::Idle)
        || event_engine.step_state.ev_m_step != crate::events::engine::EventExecMode::Idle;
    if !event_blocks_overlay {
        if let Some(menu_kind) = input.overlay_toggle {
            return GameplayStepOutcome::OpenOverlay(menu_kind);
        }
    }

    // 3. Advance cutaway black fade-out/fade-in wrapper (`SLUS_202.28` `EvSubPictureDisplay`
    //    `0x001aca00` steps `0 -> 4 -> 7` on entry and `6 -> 0xb` on exit).
    match cutaway_fade {
        CutawayFadeState::Idle => {}
        CutawayFadeState::FadingOutToCutaway { .. } => {
            *player_locked = true;
            // `SLUS_202.28` `EvSubPictureDisplay` (`0x001aca00` step `4`) / `sh2pc.exe`
            // `FUN_004a3600` (`0x004a3600`): never show or retain any message over the 3D
            // viewport while fading out to black before the cutaway still is revealed.
            effects.stage_message = None;
            effects.common_message = None;
            effects.clear_message = true;
            if fade.is_fully_black() {
                if let CutawayFadeState::FadingOutToCutaway {
                    picture,
                    incar_alpha,
                } = std::mem::replace(cutaway_fade, CutawayFadeState::Idle)
                {
                    sim.scenario
                        .cutaway_overlay
                        .set_picture(Some(&picture), &sim.scenario.flags);
                    sim.scenario.cutaway_overlay.set_incar_alpha(incar_alpha);
                    fade.start_fade_in(PS2_DEFAULT_FADE_SPEED, false);
                }
            }
            return GameplayStepOutcome::Continue;
        }
        CutawayFadeState::FadingOutToGameplay { .. } => {
            *player_locked = true;
            if fade.is_fully_black() {
                sim.scenario
                    .cutaway_overlay
                    .set_picture(None, &sim.scenario.flags);
                *player_locked = false;
                fade.start_fade_in(PS2_DEFAULT_FADE_SPEED, false);
                *cutaway_fade = CutawayFadeState::Idle;
            }
            return GameplayStepOutcome::Continue;
        }
    }

    // 4. Advance active `StageProgramRunner` (`ev_prog` / `EventExecProgram` `0x001a9e00`),
    //    or evaluate `EventMainStandard` (`0x001a7b50`) against the active stage's `Event_List` + `Item_List`.
    let stage_id = sim.scenario.current_stage;
    if sim.scenario.prog_runner.is_running() {
        if let Some(outcome) = step_active_stage_program(
            sim,
            event_engine,
            event_camera,
            fade,
            cutaway_fade,
            player_locked,
            input,
            stage_id,
            dt_sec,
            effects,
        ) {
            return outcome;
        }
    } else {
        // Step any active scripted player event animation (`EventExecItem` `0x001aa260` crouch
        // pickup `0x4e21` / stand pickup `0x0065`) ONLY while `*player_locked == true`
        // (`allow_gameplay_sim == false`) so unlocked gameplay never double-steps `sim.animation`.
        if *player_locked {
            sim.step_event_anim(dt_sec);
        }

        let (draw_env, is_dark_room) = crate::lighting::resolve_room_night_or_day(
            stage_id,
            &sim.scenario.current_room,
            sim.scenario.is_current_stage_dark(),
        );
        let bg_spot_active = crate::lighting::is_bg_spot_active_for_room(
            &sim.scenario.current_room,
            sim.scenario.has_flashlight(),
        );
        let eval_input = EventEvalInput {
            player_pos: sim.scenario.player_position.to_array(),
            player_rot_y: sim.scenario.player_yaw,
            action_pressed: input.action_pressed,
            used_item_id: (input.item_use_id != 0).then_some(input.item_use_id),
            is_dark_room,
            flashlight_on: sim.scenario.is_flashlight_active(),
            draw_env,
            bg_spot_active,
            action_difficulty: sim.scenario.action_difficulty,
            dev_skeleton_key: input.dev_skeleton_key,
            ..EventEvalInput::default()
        };

        let ev_effects = tick_stage_events(
            event_engine,
            sim,
            stage_id,
            scratch_stage_items,
            cached_stage_items_id,
            &eval_input,
            input,
        );
        if let Some(anim_id) = ev_effects.player_pickup_anim {
            sim.start_event_anim(anim_id);
        }
        match ev_effects.player_anim_signal {
            Some(PlayerAnimSignal::Pause) => sim.pause_event_anim(),
            Some(PlayerAnimSignal::Restart) => sim.restart_event_anim(),
            None => {}
        }
        if let Some(lock) = ev_effects.player_lock_change {
            *player_locked = lock;
            if !lock || ev_effects.player_pickup_anim.is_none() {
                // Defensively clear stale `event_anim` on unlock AND when entering a non-pickup
                // lock (`EventExecMessage` / `EventExecDoor`) so `tick_locked_event_idle` always
                // returns James to `Stand`/`Idle` during dialogue (`SH2-258`).
                sim.clear_event_anim();
            }
        }
        effects.common_message = ev_effects.common_message;
        effects.stage_message = ev_effects.stage_message;
        effects.clear_message = ev_effects.clear_message;
        // `EventExecMessage` (`SLUS_202.28` `0x001a9cc0`, `Event/event.c:1238-1271` / `sh2pc.exe`
        // `0x0048e8e0`): hold the active `.cam` framing while a `.mes` message locks gameplay and
        // release via `vcReturnPreAutoCamWork` (`0x00195ea0` / `0x0051d520`) on `fontClear()` (`SH2-260`).
        // `EventExecDoor` (`SLUS_202.28` `0x001a9f20` / `sh2pc.exe` `FUN_0048bd10` `0x0048bd10`)
        // never overrides the camera, so skip `DialogueHold` for `EventExecMode::Door` and always
        // release any lingering `DialogueHold` once `EventEngine` returns to `Idle` unlocked.
        if let Some(msg_id) = ev_effects.stage_message.or(ev_effects.common_message) {
            if event_engine.step_state.ev_m_step != crate::events::engine::EventExecMode::Door
                && !event_camera.script_camera.is_overriding()
            {
                event_camera
                    .script_camera
                    .begin_mes_dialogue_camera(msg_id, &mut sim.camera, None);
            }
        } else if (ev_effects.clear_message
            || ev_effects.player_lock_change == Some(false)
            || (event_engine.step_state.ev_m_step == crate::events::engine::EventExecMode::Idle
                && !*player_locked))
            && matches!(
                event_camera.script_camera.mode,
                crate::event_camera::ScriptCameraMode::DialogueHold { .. }
            )
        {
            // `EventExecMessage` (`0x001a9cc0`) / `EventExecItem` (`0x001aa260`) never call
            // `vcSetFirstCamWork` on `fontClear()`; release `DialogueHold` without resetting
            // `Ps2CameraController` framing or `active_road_index` (`SH2-309`).
            event_camera
                .script_camera
                .release_dialogue_hold(&mut sim.camera);
        }
        effects.sound_effects.extend(ev_effects.sound_effects);
        effects
            .stop_sound_effects
            .extend(ev_effects.stop_sound_effects);
        effects
            .positional_sounds
            .extend(ev_effects.positional_sounds);

        if let Some(prog_no) = ev_effects.active_prog_index {
            sim.scenario.prog_runner.start_with_item(
                stage_id as u8,
                prog_no,
                ev_effects.active_prog_completion_flag,
                ev_effects.active_prog_triggered_item,
                ev_effects.active_prog_item_consumed,
            );
            *player_locked = sim.scenario.prog_runner.is_player_locked();
        }

        if let Some(save_point_id) = ev_effects.save_point_name_id {
            return GameplayStepOutcome::OpenSavePoint(save_point_id);
        }

        if let Some(cmd) = ev_effects.stage_transition {
            return GameplayStepOutcome::RequestTransition {
                current_stage: stage_id,
                command: cmd,
            };
        }
    }

    // Keep PlayingInfo item counters synchronized with InventoryManager.
    sim.scenario.playing_info.item_get = sim.scenario.inventory_mgr.total_items_picked_up();
    sim.scenario.playing_info.hidden_item_get = sim.scenario.inventory_mgr.secret_items_mask();

    // 4. Plan outdoor multi-tile streaming (`LoadBgSync` `0x0020b240` / `loadBgAll_PrepareAround`
    //    `0x002715d0`) and seamlessly update the active outdoor tile room ID + `.cam` rails when
    //    crossing a 20,000 mm `BlockNumber` cell without firing a destructive single-tile
    //    `effects.load_room` sync reload (`SH2-183`).
    sync_outdoor_streaming(sim, outdoor_streamer, input.prefer_sh2ee, effects);

    // While gameplay controls are locked by a stage event message (outside an active
    // `PlayerEventMove` or scripted `PlayerEventAnimState` override already stepped at line 357),
    // transition locomotion to `Stand`/`Idle` and keep `sim.animation` advancing so James never
    // freezes mid-stride (`SLUS_202.28` `PlayableMain` `0x0020b3c0`, `SH2-233` / `SH2-235`).
    if *player_locked
        && !sim.event_move.is_active()
        && sim.event_anim == crate::animation::PlayerEventAnimState::None
    {
        sim.tick_locked_event_idle(dt_sec);
    }

    effects.allow_gameplay_sim = !*player_locked;
    GameplayStepOutcome::Continue
}
