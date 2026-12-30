//! Audio manager stepping (`SeBgmManager`, `SePoolManager`, Pocket Radio), listener acoustics,
//! footsteps, and continuous looping weapon SFX synchronization.

mod chainsaw;
mod footsteps;

use std::time::Duration;

use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;

pub(crate) use chainsaw::sync_continuous_weapon_sfx;
pub(super) use footsteps::update_listener_acoustics_and_footsteps;

/// Steps `BgmManager` (`SeBgmManager` `0x00194300` / `0x00516430`), `SePoolManager`
/// (`Se2dManager` `0x001932f0` / `Se3dManager` `0x00193790`), and the 4-track Pocket Radio
/// (`RadioNoise` `0x001ab300` / `shSdRadio` `0x00291420`), including global pause/demo/map ducking.
pub(crate) fn step_audio_managers(state: &mut AppState, dt: Duration, is_paused: bool) {
    let ducking_mode = resolve_audio_ducking_mode(state, is_paused);
    let is_active_gameplay = resolve_se2d_active_gameplay_mode(state, is_paused);
    step_bgm_manager(state, dt, ducking_mode);
    crate::audio_dispatch::tick_standalone_stage_audio(state, dt.as_secs_f32(), is_paused);
    step_se_pool_manager(state, dt, ducking_mode, is_active_gameplay);
    step_pocket_radio(state, dt, is_paused);
}

/// Pure helper resolving whether retail `sh2pc.exe` `FUN_00516b90` (`0x00516b90`,
/// `sh2pc_00510000.c:5045`) active-gameplay gate (`DAT_00932174 == 0xd && DAT_00932178 == 4`)
/// holds for `Se2dManager` room-change auto-stop (`SH2-502`).
///
/// - Real-time `.dds` cutscenes (`CampaignPhase::DramaDemo`) execute inside `PlayableMain`
///   `case 4` (`EventMain`, `sh2pc_00400000.c:3021-3130`), setting `DAT_00932194 |= 0x40`
///   (`SLUS_202.28` `DramaDemoMain` `0x001b0f00`) without changing `DAT_00932174` (`0xd`) or
///   `DAT_00932178` (`4`), so `DramaDemo` returns `true`.
/// - Pre-rendered FMV cutscenes (`CampaignPhase::FmvPlayback`) run under `DAT_00932178 == 0xe` /
///   `0xf` (`PlayableMain` steps `13..=14`), and pause/overlay menus run under `5..=9`, so they
///   return `false`.
pub(crate) fn is_se2d_active_gameplay_mode(
    campaign_phase: Option<&sh2_core::campaign::CampaignPhase>,
    active_test_room: TestRoomKind,
    is_paused: bool,
    pause_menu_open: bool,
    ingame_menu_open: bool,
) -> bool {
    if is_paused || pause_menu_open || ingame_menu_open {
        return false;
    }
    if let Some(phase) = campaign_phase {
        match phase {
            sh2_core::campaign::CampaignPhase::ActiveGameplay
            | sh2_core::campaign::CampaignPhase::DramaDemo { .. } => true,
            sh2_core::campaign::CampaignPhase::Prologue { .. }
            | sh2_core::campaign::CampaignPhase::RoomLoading { .. }
            | sh2_core::campaign::CampaignPhase::DoorTransition { .. }
            | sh2_core::campaign::CampaignPhase::FmvPlayback { .. }
            | sh2_core::campaign::CampaignPhase::OverlayMenu(_)
            | sh2_core::campaign::CampaignPhase::SavePointFadeOut { .. }
            | sh2_core::campaign::CampaignPhase::SaveMenuFadeOut
            | sh2_core::campaign::CampaignPhase::GameOverFadeOut
            | sh2_core::campaign::CampaignPhase::GameOver
            | sh2_core::campaign::CampaignPhase::EndingCredits { .. } => false,
        }
    } else {
        match active_test_room {
            TestRoomKind::CombatArena
            | TestRoomKind::ObservationDeck
            | TestRoomKind::RestroomStart
            | TestRoomKind::HotelBoilerRoom
            | TestRoomKind::SyntheticFogRunway
            | TestRoomKind::FallbackSandbox => true,
            TestRoomKind::ModelAndTextureViewer
            | TestRoomKind::FmvCutsceneViewer
            | TestRoomKind::LoadingScreenTest
            | TestRoomKind::GrappleAnimationRoom
            | TestRoomKind::AudioDebugRoom
            | TestRoomKind::SurfaceSfxTestRoom
            | TestRoomKind::InventoryAndItemsRoom
            | TestRoomKind::PuzzleAndCutawayRoom
            | TestRoomKind::HorrorTriggersRoom
            | TestRoomKind::StoryStagesAndEndingsRoom => false,
        }
    }
}

fn resolve_se2d_active_gameplay_mode(state: &AppState, is_paused: bool) -> bool {
    is_se2d_active_gameplay_mode(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        state.active_test_room,
        is_paused,
        state.menu_ctrl.pause_menu.is_open,
        state.ingame_menus.is_any_open(),
    )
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
                    | sh2_core::campaign::CampaignPhase::SavePointFadeOut { .. }
                    | sh2_core::campaign::CampaignPhase::SaveMenuFadeOut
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
    let fov_y = state.sim_core.active_fov_y(1.0);
    let aspect = (state.render_ctx.config.width.max(1) as f32)
        / (state.render_ctx.config.height.max(1) as f32);
    state
        .combat_arena
        .ai
        .set_screen_frustum(wvs_matrix, fov_y, aspect);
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
    is_active_gameplay: bool,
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
        is_active_gameplay,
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
    use super::*;
    use sh2_core::campaign::{
        CampaignPhase, ConnectStep, FmvExitState, OverlayMenuKind, RoomLoadTarget,
    };
    use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
    use sh2_core::event_camera::PostSequenceRestorePolicy;
    use sh2_core::events::{ClearData, StageTransitionCommand};
    use sh2_core::scenario::ScenarioKind;

    #[test]
    fn se2d_active_gameplay_mode_covers_all_campaign_phases_and_pause_gates() {
        let active_phases = [
            CampaignPhase::ActiveGameplay,
            CampaignPhase::DramaDemo {
                demo_no: 1,
                post_pos: None,
                post_yaw: None,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
                chain_cursor: 0,
            },
        ];
        for phase in &active_phases {
            assert!(
                is_se2d_active_gameplay_mode(
                    Some(phase),
                    TestRoomKind::AudioDebugRoom,
                    false,
                    false,
                    false,
                ),
                "expected active gameplay true for {phase:?}"
            );
            assert!(!is_se2d_active_gameplay_mode(
                Some(phase),
                TestRoomKind::CombatArena,
                true,
                false,
                false,
            ));
            assert!(!is_se2d_active_gameplay_mode(
                Some(phase),
                TestRoomKind::CombatArena,
                false,
                true,
                false,
            ));
            assert!(!is_se2d_active_gameplay_mode(
                Some(phase),
                TestRoomKind::CombatArena,
                false,
                false,
                true,
            ));
        }

        let inactive_phases = [
            CampaignPhase::Prologue {
                scenario: ScenarioKind::LetterFromSilentHeaven,
                action_difficulty: ActionDifficulty::Normal,
                riddle_difficulty: RiddleDifficulty::Normal,
                clear_data: ClearData::default(),
                rng_seed: 0,
            },
            CampaignPhase::RoomLoading {
                target: RoomLoadTarget {
                    stage_id: 2,
                    room_override: Some("er01".to_string()),
                    spawn_pos: [0.0; 3],
                    spawn_yaw: 0.0,
                    is_connected_stage: false,
                    show_loading_screen: false,
                },
                connect_step: ConnectStep::StageOverlay,
                assets_ready: false,
            },
            CampaignPhase::DoorTransition {
                command: StageTransitionCommand {
                    dest_stage: 2,
                    stage_change_mode: 0,
                    is_connected_stage: false,
                    observation_mode: false,
                    dest_pos: [0.0; 3],
                    dest_rot_y: 0.0,
                },
                resolved_room: "ob01".to_string(),
                connect_step: ConnectStep::StageOverlay,
                fade_out_complete: false,
                assets_ready: false,
                loading_screen_active: false,
            },
            CampaignPhase::FmvPlayback {
                movie_id: "toilet",
                post_stage: None,
                post_pos: None,
                post_yaw: None,
                post_demo: None,
                post_fmv: None,
                post_ending_stage: None,
                completion_flag: None,
                chain_cursor: 0,
                exit_state: FmvExitState::Playing,
            },
            CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory),
            CampaignPhase::SavePointFadeOut {
                save_point_name_id: 0,
            },
            CampaignPhase::SaveMenuFadeOut,
            CampaignPhase::GameOverFadeOut,
            CampaignPhase::GameOver,
            CampaignPhase::EndingCredits {
                ending_stage: 48,
                showing_results: false,
            },
        ];
        for phase in &inactive_phases {
            assert!(
                !is_se2d_active_gameplay_mode(
                    Some(phase),
                    TestRoomKind::CombatArena,
                    false,
                    false,
                    false,
                ),
                "expected active gameplay false for {phase:?}"
            );
        }
    }

    #[test]
    fn se2d_active_gameplay_mode_covers_all_test_room_kinds() {
        let playable_rooms = [
            TestRoomKind::CombatArena,
            TestRoomKind::ObservationDeck,
            TestRoomKind::RestroomStart,
            TestRoomKind::HotelBoilerRoom,
            TestRoomKind::SyntheticFogRunway,
            TestRoomKind::FallbackSandbox,
        ];
        for room in TestRoomKind::ALL {
            let expected = playable_rooms.contains(&room);
            assert_eq!(
                is_se2d_active_gameplay_mode(None, room, false, false, false),
                expected,
                "unexpected active gameplay mode for {room:?}"
            );
            assert!(!is_se2d_active_gameplay_mode(
                None, room, true, false, false
            ));
        }
    }
}
