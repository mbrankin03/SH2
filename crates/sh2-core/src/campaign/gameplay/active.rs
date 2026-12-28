//! Active-gameplay tick handler (`EventMain` `0x001a7810` / `EventMainStandard` `0x001a7b50`).

use super::ending_hooks::{ending_stage_for_clear_bit, tick_ending_telemetry_and_room};
use super::{sync_outdoor_streaming, tick_stage_events, GameplayStepOutcome};
use crate::campaign::cutscene_handoff::{DramaDemoTrigger, AUTO_STAGE_DEMO_RULES};
use crate::campaign::io::{CampaignEffects, CampaignTickInput};
use crate::campaign::state::{
    CutawayFadeState, ScreenFadeState, PS2_DEFAULT_FADE_SPEED, SE_GAME_OVER,
};
use crate::cutscene::find_drama_demo_for_stage;
use crate::event_camera::{EventCameraSystem, PostSequenceRestorePolicy};
use crate::events::engine::{EventEngine, PlayerAnimSignal};
use crate::events::stages_act1::act1_apply_roof_pyramid_head_push;
use crate::events::triggers::EventEvalInput;
use crate::events::{
    PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP,
};
use crate::simulation::SimulationCore;
use crate::types::ItemListEntry;
use crate::world::OutdoorTileStreamer;
use glam::Vec3;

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

    // 1. Check `PlayerEventJamesDeadly` (`0x00283840`), `PlayerEventMariaDeadly` (`0x00283880`,
    //    `Event/event.c:258`), and `PlayerEventDeadAnimeFinish` (`0x00283820`, `Event/event.c:312-325`):
    //    - While `DAT_003c8410 == 1` (`player_death_anim_in_progress`), lock player input and
    //      suppress menus/events while the death collapse animation plays.
    //    - Once `DAT_003c8410 == 2` (`!player_death_anim_in_progress`), or immediately when
    //      companion Maria dies (`flag(15) && input.maria_dead`), start the PS2 fade-out
    //      (`ScreenEffectFadeStart(1.0, 1)`), clear messages (`fontClear()`), play `SE_GAME_OVER`
    //      (`shSdCall(0x3f4)`), and enter `GameOverFadeOut` -> `GameOver`.
    let maria_fatal = sim.scenario.flags.get(15) && input.maria_dead;
    if sim.scenario.health <= 0.0 || maria_fatal {
        *player_locked = true;
        if !maria_fatal && input.player_death_anim_in_progress {
            // Keep 3D simulation & combat animation stepping so `CombatMode::Dying` advances
            // `DEATH_COLLAPSE` to `CombatMode::Dead` (`PlayerEventDeadAnimeFinish` `0x00283820`).
            effects.allow_gameplay_sim = true;
            return GameplayStepOutcome::Continue;
        }
        fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
        effects.sound_effects.push(SE_GAME_OVER);
        effects.clear_message = true;
        return GameplayStepOutcome::EnterGameOver;
    }

    // 2. Check overlay menu toggle (`PlayerEventButtonCheck` `0x001a78cc` / `PauseSetType` `0x0020b854`)
    if let Some(menu_kind) = input.overlay_toggle {
        return GameplayStepOutcome::OpenOverlay(menu_kind);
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
        // Gate pad input while fading in a cutaway (`EvSubPictureDisplay` `0x001aca00` step `7`
        // waits for `ScreenEffectFadeCheck() != 0` before checking `shPadTrigger`).
        let fade_blocks_input =
            sim.scenario.cutaway_overlay.active_picture().is_some() && !fade.is_fully_clear();
        let dir_mask = PROG_KEY_UP | PROG_KEY_DOWN | PROG_KEY_LEFT | PROG_KEY_RIGHT;
        let (down, held) = if fade_blocks_input {
            (0, 0)
        } else {
            let down = (if input.action_pressed { PROG_KEY_A } else { 0 })
                | (if input.cancel_pressed { PROG_KEY_B } else { 0 })
                | (input.prog_dir_down & dir_mask);
            let held = down | (input.prog_dir_held & dir_mask);
            (down, held)
        };
        let riddle = sim.scenario.riddle_difficulty;
        let had_cutaway = sim.scenario.cutaway_overlay.active_picture().is_some();
        // Advance any active `PlayerEventMove` (`SLUS_202.28` `0x00283d10` / `sh2pc.exe`
        // `0x0053b3c0`) before ticking `prog_runner` so `PlayerEventMoveIsEnd` (`0x0053b6d0`)
        // unlocks James on the exact frame he completes his turn-around and stops.
        if sim.event_move.is_active() && sim.step_event_move(dt_sec) {
            sim.scenario.prog_runner.notify_event_move_finished();
        }
        let pickup_anim_ctx = crate::events::stage_programs::PickupAnimContext {
            player_y: sim.scenario.player_position.y,
            anim_success_frame: sim.is_event_anim_at_success_frame(),
            anim_ended: sim.is_event_anim_finished(),
            live_sim: true,
        };
        let (
            still_running,
            walkback_delta,
            player_teleport,
            event_move_target,
            camera_override,
            requested_demo,
            requested_demo_id,
            requested_demo_post_pose,
            open_save_point_id,
            open_map_id,
            ending_bit,
            player_pickup_anim,
            player_anim_signal,
        ) = {
            let scen = &mut sim.scenario;
            let prev_prog_msg = scen.prog_runner.active_message_id();
            let prev_prog_common_msg = scen.prog_runner.active_common_message_id();
            scen.prog_runner
                .set_sh2ee_world_fixes(input.enable_sh2ee_world_fixes);
            scen.prog_runner.set_pickup_anim_context(pickup_anim_ctx);
            let still_running = scen.prog_runner.tick_with_campaign(
                down,
                held,
                dt_sec,
                &mut scen.flags,
                &mut scen.puzzle_state,
                &mut scen.inventory_mgr,
                &mut scen.cutaway_overlay,
                riddle,
                Some(&scen.playing_info),
                Some(&scen.ending_tracker),
                Some(&mut scen.active_elevator),
            );
            *player_locked = still_running && scen.prog_runner.is_player_locked();
            if let Some(turn_on) = scen.prog_runner.take_enable_flashlight() {
                if turn_on {
                    scen.acquire_flashlight(true);
                } else {
                    scen.flashlight_on = false;
                }
            }
            if let Some(chr_id) = scen.prog_runner.take_deleted_item_model() {
                effects.deleted_item_model = Some(chr_id);
            }
            if let Some(wake) = scen.prog_runner.take_enemy_wake_kind() {
                effects.enemy_wake_kind = Some(wake);
            }
            if scen.prog_runner.take_apply_roof_ph_push() {
                // `EvProgTriheadOnRoof` (`sh2pc.exe` `0x0058cafa..0x0058cb3e`):
                // `hp = hp > max * 0.7 ? hp - max * 0.7 : hp.min(max * 0.05)`.
                scen.health = act1_apply_roof_pyramid_head_push(
                    scen.health,
                    scen.max_health,
                    &mut scen.flags,
                );
            }
            if let Some(allow) = scen.prog_runner.take_set_can_quicksave() {
                // Retail PC `DAT_0079b830` (`can_quicksave`) lock/unlock write.
                scen.can_quicksave = allow;
            }
            scen.sync_legacy_views();
            let player_pickup_anim = scen.prog_runner.take_player_pickup_anim();
            let player_anim_signal = scen.prog_runner.take_player_anim_signal();
            effects
                .sound_effects
                .extend_from_slice(scen.prog_runner.sound_effects());
            effects
                .adxt_looping_se_starts
                .extend_from_slice(scen.prog_runner.looping_se_starts());
            effects
                .adxt_looping_se_volumes
                .extend_from_slice(scen.prog_runner.looping_se_volumes());
            effects
                .stop_sound_effects
                .extend_from_slice(scen.prog_runner.stop_sound_effects());
            effects
                .scripted_enemy_spawns
                .extend_from_slice(scen.prog_runner.scripted_enemy_spawns());
            effects
                .scripted_enemy_despawns
                .extend_from_slice(scen.prog_runner.scripted_enemy_despawns());
            for &(se_id, pos) in scen.prog_runner.positional_sound_effects() {
                effects
                    .positional_sounds
                    .push(crate::events::engine::EventPositionalSound {
                        se_id: se_id as i16,
                        pos,
                        volume: 1.0,
                        channel: 0,
                    });
            }
            let requested_demo = scen.prog_runner.take_requested_demo();
            if let Some(msg_id) = scen.prog_runner.active_message_id() {
                if msg_id >= 0 {
                    effects.stage_message = Some(msg_id as u16);
                    effects.message_var_slots = scen.prog_runner.message_var_slots().clone();
                }
            } else if let Some(common_id) = scen.prog_runner.active_common_message_id() {
                effects.common_message = Some(common_id);
            } else if !still_running
                || prev_prog_msg.is_some()
                || prev_prog_common_msg.is_some()
                || requested_demo.is_some()
            {
                // Match `sh2pc.exe` `0x0059d446 -> 0x47eee0` (`fontClear()`): clear an active
                // stage-program subtitle as soon as the program drops `active_message_id` from
                // `Some(_)` to `None` mid-program (e.g. Stage 5 `ev_prog[3]` clearing *"Are these
                // marks... blood!?"* at `2.2 s` before launching `machi.dds`), not only when the
                // program finishes (`SH2-227`).
                effects.clear_message = true;
            }
            (
                still_running,
                scen.prog_runner.take_walkback_delta(),
                scen.prog_runner.take_player_teleport(),
                scen.prog_runner.take_event_move_target(),
                scen.prog_runner.take_camera_override(),
                requested_demo,
                scen.prog_runner.take_requested_demo_id(),
                scen.prog_runner.take_requested_demo_post_pose(),
                scen.prog_runner.take_open_save_point_id(),
                scen.prog_runner.take_open_map_id(),
                scen.prog_runner.take_triggered_ending(),
                player_pickup_anim,
                player_anim_signal,
            )
        };
        if let Some(anim_id) = player_pickup_anim {
            sim.start_event_anim(anim_id);
        }
        match player_anim_signal {
            Some(crate::events::engine::PlayerAnimSignal::Pause) => sim.pause_event_anim(),
            Some(crate::events::engine::PlayerAnimSignal::Restart) => sim.restart_event_anim(),
            None => {}
        }
        // Advance active scripted player event animations (`0x4e21` crouch pickup, `0x4e22`
        // Wood Side 2F `ap50` scream reaction in `EvProgAnyoneCry` `0x0059b1f0`) while an
        // `ev_prog` holds James locked and no `PlayerEventMove` is driving locomotion.
        if *player_locked && !sim.event_move.is_active() {
            sim.step_event_anim(dt_sec);
        }
        let has_next_cutaway = sim.scenario.cutaway_overlay.active_picture().is_some();
        let incar_alpha = sim.scenario.cutaway_overlay.incar_alpha();
        if !had_cutaway && has_next_cutaway {
            if let Some(picture) = sim
                .scenario
                .cutaway_overlay
                .active_picture()
                .map(str::to_owned)
            {
                // `EvSubPictureDisplay` step `0 -> 4` (`SLUS_202.28` `0x001aca00` / `sh2pc.exe`
                // `FUN_004a3600` `0x004a3600`): fade 3D gameplay out to black before revealing
                // the cutaway still and fading it in. Clear any stage/common message emitted on
                // this frame so inspection text never renders over the 3D scene prior to the still.
                sim.scenario
                    .cutaway_overlay
                    .set_picture(None, &sim.scenario.flags);
                *player_locked = true;
                effects.stage_message = None;
                effects.common_message = None;
                effects.clear_message = true;
                fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
                *cutaway_fade = CutawayFadeState::FadingOutToCutaway {
                    picture,
                    incar_alpha,
                };
            }
        } else if had_cutaway
            && !has_next_cutaway
            && open_save_point_id.is_none()
            && open_map_id.is_none()
        {
            if let Some(picture) = sim.scenario.cutaway_overlay.take_last_cleared_picture() {
                // `EvSubPictureDisplay` step `6 -> 0xb`: hold cutaway still while fading out
                // to black, then hide it and fade 3D gameplay back in.
                sim.scenario
                    .cutaway_overlay
                    .set_picture(Some(&picture), &sim.scenario.flags);
                sim.scenario.cutaway_overlay.set_incar_alpha(incar_alpha);
                *player_locked = true;
                fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
                *cutaway_fade = CutawayFadeState::FadingOutToGameplay {
                    picture,
                    incar_alpha,
                };
            }
        }
        if let Some((tp_pos, tp_yaw)) = player_teleport {
            sim.snap_player_transform(Vec3::from_array(tp_pos), tp_yaw);
        }
        if let Some(cmd) = camera_override {
            let pos = sim.scenario.player_position;
            let yaw = sim.scenario.player_yaw;
            event_camera.apply_stage_override(cmd, &mut sim.camera, pos, yaw);
        }
        if let Some(target_pos) = event_move_target {
            sim.start_event_move(Vec3::from_array(target_pos));
            if sim.step_event_move(dt_sec) {
                sim.scenario.prog_runner.notify_event_move_finished();
            }
        } else if let Some(delta) = walkback_delta {
            let target = sim.scenario.player_position + Vec3::from_array(delta);
            sim.start_event_move(target);
            // `sh2pc.exe` `0x5a0d5d` / `0x5a0e8c` / `0x59d7cc`: Step `0x1b` falls straight
            // through to `PlayerEventMove` (`0x53b3c0`) on the same frame the message closes.
            if sim.step_event_move(dt_sec) {
                sim.scenario.prog_runner.notify_event_move_finished();
            }
        }
        if sim.event_move.is_active() {
            *player_locked = true;
        }
        // Complete `EventExecMode::Program` (`EventMainStandard` `0x001a7b50` / `0x0048e610`)
        // BEFORE any early return (`StartDemo`, `OpenOverlay`, `TriggerEnding`) whenever
        // `prog_runner` finishes on the same tick; otherwise `event_engine` stays stuck in
        // `EventExecMode::Program` (`ev_e_step = 2`) and infinitely re-triggers `ev_prog`
        // (e.g. Stage 4 `ev_prog[2]` `0x005a0570` `haka_agl` `demo_no = 3`) on return to
        // `ActiveGameplay` (`SH2-191`).
        if !still_running {
            sim.clear_event_anim();
            event_engine.finish_active_program();
        }
        if let Some(demo_no) = requested_demo {
            let rule = AUTO_STAGE_DEMO_RULES.iter().find(|r| r.demo_no == demo_no);
            let (post_pos, post_yaw) = if let Some((pos, yaw)) = requested_demo_post_pose {
                (Some(pos), Some(yaw))
            } else {
                (rule.and_then(|r| r.post_pos), rule.and_then(|r| r.post_yaw))
            };
            return GameplayStepOutcome::StartDemo(DramaDemoTrigger {
                demo_no,
                demo_id: requested_demo_id
                    .or_else(|| find_drama_demo_for_stage(stage_id, demo_no as u16).map(|d| d.id)),
                post_pos,
                post_yaw,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            });
        }
        if let Some(save_point_id) = open_save_point_id {
            return GameplayStepOutcome::OpenSavePoint(u8::try_from(save_point_id).unwrap_or(0));
        }
        if let Some(map_id) = open_map_id {
            return GameplayStepOutcome::OpenProgramMap(map_id);
        }
        if let Some(ending_bit) = ending_bit {
            return GameplayStepOutcome::TriggerEnding(ending_stage_for_clear_bit(
                ending_bit, stage_id,
            ));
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
