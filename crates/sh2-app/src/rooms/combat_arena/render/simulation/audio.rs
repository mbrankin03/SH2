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
        // on running footsteps ONLY in retail-whitelisted rooms (`sh2pc.exe` `FUN_004c7c10`
        // `0x004c7c10` + `HH_Class_Plural_Phenomenon_01` `0x004ebe46..0x004ec0b2`; `SLUS_202.28`
        // `0x0025aa30` + `0x00286ea0`), using exact `y - 50.0` (`0x0025aa30:221`) and
        // `[0.0, -2500.0, 0.0]` (`0x0037b490` / `0x0089e790`).
        if is_running {
            let room_id = sh2_core::campaign::room_name::room_name_for_stage_pos(
                state.sim_core.scenario.current_stage,
                p_pos.to_array(),
            );
            let room_0xb8_flag = state
                .sim_core
                .scenario
                .has_flag(sh2_core::lighting::RAISE_DUST_ROOM_0XB8_FLAG);
            if sh2_core::lighting::should_emit_raise_dust(room_id, p_pos.y, room_0xb8_flag) {
                let spawn_pos = p_pos
                    + glam::Vec3::new(0.0, sh2_core::lighting::GROUND_IMPACT_FOOT_Y_OFFSET_MM, 0.0);
                let impact_vel =
                    glam::Vec3::from_array(sh2_core::lighting::PLURAL_PHENOMENON_RAISE_DUST_VEL);
                state
                    .dust_system
                    .spawn_raise_dust(spawn_pos, impact_vel, p_pos.y);
            }
        }
        // Emit `hh_class_water_pool_00.c` concentric ripples & `hh_class_water_splash_phenomenon_00.c`
        // 6-droplet radial splashes on flooded/wet footsteps (`SurfaceMaterial::Water`, `SH2-283`),
        // using exact `HH_Effect_Object_WaterSplash_Impact_Post` (`SLUS_202.28` `0x0025adc0`:
        // `y - 50.0`, `vel = 0x0036ed30 = (0.0, -2500.0, 0.0)` with `y -= 50.0`).
        if state.sim_core.active_floor_material == sh2_core::SurfaceMaterial::Water {
            let splash_pos = p_pos
                + glam::Vec3::new(0.0, super::super::vfx::WATER_SPLASH_IMPACT_Y_OFFSET_MM, 0.0);
            let impact_vel =
                glam::Vec3::from_array(super::super::vfx::WATER_SPLASH_IMPACT_VEL_MM_S);
            super::super::vfx::emit_water_step_or_oar_fx(
                &mut state.vfx,
                splash_pos,
                impact_vel,
                &mut state.fx_rng,
            );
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

/// Per-frame parameters passed to [`step_campaign_chainsaw_sfx`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct CampaignChainsawStepParams {
    pub player_pos_mm: glam::Vec3,
    pub dt_secs: f32,
    pub attack_started_this_frame: bool,
    pub hit_this_frame: bool,
    pub paused: bool,
    pub enable_chainsaw_sound_fix: bool,
}

/// Pure helper that advances [`sh2_audio::ChainsawSoundController`] from live campaign /
/// Combat Arena player state (`ChainsawSoundFix.cpp`, `SH2-282`).
///
/// - When `params.paused` is `true`, resets the controller and emits zero volumes so idle/loop
///   handles stop cleanly.
/// - When the Chainsaw is active (`chainsaw_idle_vol.is_some()`) and the controller is
///   [`sh2_audio::ChainsawIdleState::Inactive`], starts the idle state machine (`0x2B24` ->
///   `0x1642` crossfade when `params.enable_chainsaw_sound_fix` is `true`, or immediate `0x1642`
///   loop in strict Vanilla mode).
pub(crate) fn step_campaign_chainsaw_sfx(
    controller: &mut sh2_audio::ChainsawSoundController,
    player: &sh2_core::combat::CombatController,
    params: CampaignChainsawStepParams,
) -> sh2_audio::ChainsawAudioOutput {
    if params.paused {
        controller.stop();
        return sh2_audio::ChainsawAudioOutput {
            idle_start_volume: 0.0,
            idle_loop_volume: 0.0,
            trigger_attack_sfx_volume: None,
            trigger_hit_sfx_volume: None,
            world_pos_mm: params.player_pos_mm,
        };
    }

    let desired = player.continuous_weapon_sfx();
    let weapon_volume = desired.chainsaw_idle_vol.unwrap_or(0.0);
    if weapon_volume >= sh2_audio::CHAINSAW_MIN_ACTIVE_VOLUME
        && matches!(
            controller.idle_state,
            sh2_audio::ChainsawIdleState::Inactive
        )
    {
        controller.start_idle(params.enable_chainsaw_sound_fix);
    }

    let attack_active = desired.chainsaw_attack_vol.is_some();
    let current_anim_frame = if params.attack_started_this_frame {
        0
    } else {
        player.anim_frame.max(0.0) as u32
    };
    let anim_speed_q11 = if player.mode == sh2_core::combat::CombatMode::Rebound {
        -2048
    } else {
        2048
    };

    controller.tick(sh2_audio::ChainsawTickInput {
        dt_secs: params.dt_secs,
        james_pos_mm: params.player_pos_mm,
        weapon_volume,
        attack_active,
        current_anim_frame,
        anim_speed_q11,
        hit_this_frame: params.hit_this_frame,
        enable_chainsaw_sound_fix: params.enable_chainsaw_sound_fix,
    })
}

/// Starts, volume-modulates, or stops continuous weapon SFX streams:
/// - Hyper Spray (`0x2b27` aerosol hiss, `SLUS_202.28` `Chacter/m3_play_efect.c:997-1007`) on its
///   tracked continuous loop.
/// - Chainsaw (`0x2b24` idle start, `0x1642` sliced idle loop, `0x2b25` attack rev, `0x2b26`
///   enemy hit) routed through [`AppState::chainsaw_sfx`] and
///   [`crate::audio_dispatch::dispatch_chainsaw_audio`] (`SH2-282`).
pub(crate) fn sync_continuous_weapon_sfx(
    state: &mut AppState,
    dt_secs: f32,
    chainsaw_attack_started: bool,
    chainsaw_hit: bool,
    paused: bool,
) {
    let desired = if paused {
        sh2_core::combat::ContinuousWeaponSfxState::default()
    } else {
        state.combat_arena.player.continuous_weapon_sfx()
    };

    // 1. Hyper Spray continuous hiss (`0x2b27`).
    if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
        if let Some(vol) = desired.hyper_spray_vol {
            let _ = bank.play_looping_se_id(eng, sh2_core::combat::SE_HYPER_SPRAY_SHOT, vol);
            bank.set_looping_se_volume(eng, sh2_core::combat::SE_HYPER_SPRAY_SHOT, vol);
        } else {
            bank.stop_looping_se_id(sh2_core::combat::SE_HYPER_SPRAY_SHOT);
        }
        if paused {
            bank.stop_spatial_se(sh2_audio::SE_CHAINSAW_ATTACK);
        }
    }

    // 2. Chainsaw spatialized audio (`0x2B24` / `0x1642` / `0x2B25` / `0x2B26`).
    let enable_chainsaw_sound_fix = state
        .menu_ctrl
        .options_menu
        .original_config
        .audio
        .enable_chainsaw_sound_fix;
    let player_pos = state.sim_core.scenario.player_position;
    let out = step_campaign_chainsaw_sfx(
        &mut state.chainsaw_sfx,
        &state.combat_arena.player,
        CampaignChainsawStepParams {
            player_pos_mm: player_pos,
            dt_secs,
            attack_started_this_frame: chainsaw_attack_started,
            hit_this_frame: chainsaw_hit,
            paused,
            enable_chainsaw_sound_fix,
        },
    );
    crate::audio_dispatch::dispatch_chainsaw_audio(state, out, enable_chainsaw_sound_fix);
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
    use super::{step_campaign_chainsaw_sfx, CampaignChainsawStepParams};
    use glam::Vec3;
    use sh2_audio::{ChainsawIdleState, ChainsawSoundController};
    use sh2_core::combat::{CombatController, CombatMode, WeaponGrip};

    #[test]
    fn campaign_chainsaw_transitions_idle_crossfade_attack_hit_and_pause() {
        let mut sfx = ChainsawSoundController::new();
        let mut player = CombatController::new(false, false);
        player.weapon = WeaponGrip::Chainsaw;
        player.mode = CombatMode::Ready;
        let base = CampaignChainsawStepParams {
            player_pos_mm: Vec3::new(100.0, 0.0, -250.0),
            dt_secs: 0.5,
            attack_started_this_frame: false,
            hit_this_frame: false,
            paused: false,
            enable_chainsaw_sound_fix: true,
        };

        // 1. Raising/readying Chainsaw starts `0x2B24` idle start at 0.7 volume.
        let out_start = step_campaign_chainsaw_sfx(&mut sfx, &player, base);
        assert!((out_start.idle_start_volume - 0.7).abs() < 1e-5);
        assert_eq!(out_start.idle_loop_volume, 0.0);
        assert!(matches!(
            sfx.idle_state,
            ChainsawIdleState::WaitingForLoopPoint { .. }
        ));

        // 2. After 1.0 s + 0.1 s crossfade, transitions to steady `0x1642` idle loop.
        let _ = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 0.6,
                ..base
            },
        );
        let out_loop = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 0.12,
                ..base
            },
        );
        assert_eq!(sfx.idle_state, ChainsawIdleState::Looping);
        assert_eq!(out_loop.idle_start_volume, 0.0);
        assert!((out_loop.idle_loop_volume - 0.7).abs() < 1e-5);

        // 3. Attack swing mutes `0x1642` loop, fires `0x2B25` once, and debounces `0x2B26` hit.
        player.mode = CombatMode::Swing;
        player.anim_frame = 0.5;
        let out_atk1 = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 1.0 / 60.0,
                attack_started_this_frame: true,
                hit_this_frame: true,
                ..base
            },
        );
        assert_eq!(out_atk1.idle_loop_volume, 0.0);
        assert_eq!(out_atk1.trigger_attack_sfx_volume, Some(0.7));
        assert_eq!(out_atk1.trigger_hit_sfx_volume, Some(1.0));

        player.anim_frame = 1.5;
        let out_atk2 = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 1.0 / 60.0,
                attack_started_this_frame: false,
                hit_this_frame: true,
                ..base
            },
        );
        assert_eq!(out_atk2.idle_loop_volume, 0.0);
        assert_eq!(out_atk2.trigger_attack_sfx_volume, None);
        assert_eq!(out_atk2.trigger_hit_sfx_volume, None);

        // 4. Pause cleanly stops & resets Chainsaw state machine.
        let out_pause = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 0.0,
                paused: true,
                ..base
            },
        );
        assert_eq!(sfx.idle_state, ChainsawIdleState::Inactive);
        assert_eq!(out_pause.idle_start_volume, 0.0);
        assert_eq!(out_pause.idle_loop_volume, 0.0);
        assert_eq!(out_pause.trigger_attack_sfx_volume, None);
        assert_eq!(out_pause.trigger_hit_sfx_volume, None);
    }

    #[test]
    fn campaign_chainsaw_vanilla_mode_skips_crossfade_and_keeps_idle_loop() {
        let mut sfx = ChainsawSoundController::new();
        let mut player = CombatController::new(false, false);
        player.weapon = WeaponGrip::Chainsaw;
        player.mode = CombatMode::Ready;

        let out = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                player_pos_mm: Vec3::ZERO,
                dt_secs: 1.0 / 60.0,
                attack_started_this_frame: false,
                hit_this_frame: false,
                paused: false,
                enable_chainsaw_sound_fix: false,
            },
        );
        assert_eq!(sfx.idle_state, ChainsawIdleState::Looping);
        assert_eq!(out.idle_start_volume, 0.0);
        assert!((out.idle_loop_volume - 0.7).abs() < 1e-5);
    }
}
