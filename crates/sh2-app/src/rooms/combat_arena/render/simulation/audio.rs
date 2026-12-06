//! Audio manager stepping (`SeBgmManager`, `SePoolManager`, Pocket Radio), listener acoustics,
//! footsteps, and continuous looping weapon SFX synchronization.

use std::time::Duration;

use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;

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

pub(super) fn sync_pocket_radio_inputs(state: &mut AppState, is_paused: bool) {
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

pub(super) fn update_listener_acoustics_and_footsteps(state: &mut AppState) {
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
    if let Some(is_on) = state.sim_core.flashlight_toggled_since_last_poll.take() {
        if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_ref()) {
            let _ = bank.play_flashlight_toggle(eng, is_on);
        }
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

/// Starts, volume-modulates, or stops the tracked looping `voice.afs` weapon SFX streams
/// (`0x2b24` Chainsaw start/idle, `0x2b25` Chainsaw attack rev, `0x2b27` Hyper Spray hiss)
/// matching `SLUS_202.28` `Chacter/m3_play_efect.c:976-1009` and `m3_play.c:2636, 2966`.
pub(crate) fn sync_continuous_weapon_sfx(state: &mut AppState, paused: bool) {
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
