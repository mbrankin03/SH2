//! Keyboard shortcut handling for the Audio & Multi-Channel AIX Spatial Mixing Debug Room.

use winit::keyboard::KeyCode;

use crate::state::AppState;
use sh2_audio::{
    play_menu_sound, SoundCueKind, BGM_PAGES, CUT_AND_RARE_AUDIO_CATALOG, E3_PROTOTYPE_SDB_CATALOG,
    LAURA_LETTER_VOICEOVER_SLICES,
};
use sh2_ui::menu::TitlePhase;

use super::{AudioDebugRoomController, AUDIO_DEBUG_STAGE_PRESETS};

impl AudioDebugRoomController {
    pub(super) fn handle_audio_room_shortcut(state: &mut AppState, key_code: KeyCode) -> bool {
        match key_code {
            KeyCode::Escape | KeyCode::Backspace => {
                state.exit_room_to_menu(TitlePhase::TestRoomsSelect);
                tracing::info!("Returned from Audio Debug Room to Test Rooms menu.");
                true
            }
            KeyCode::KeyB => {
                let next_source = state
                    .bgm_manager
                    .audio_pack_source
                    .toggle_concrete(&state.menu_ctrl.audio_pack_status);
                if let Err(e) = state
                    .bgm_manager
                    .set_audio_pack_source(next_source, state.audio_engine.as_mut())
                {
                    tracing::warn!("[Audio Debug] Failed to switch audio pack source: {:?}", e);
                } else {
                    let resolver = sh2_assets::AssetPathResolver::resolve();
                    state.audio_bank = Some(sh2_audio::MenuAudioBank::load_from_dirs_for_source(
                        &resolver.data_dir,
                        resolver.sh2e_dir.as_deref(),
                        next_source,
                    ));
                    tracing::info!(
                        "[Audio Debug] Switched AudioPackSource -> {:?} ({})",
                        next_source,
                        state.bgm_manager.hud_summary()
                    );
                }
                true
            }
            KeyCode::KeyN => {
                state.audio_debug.manual_page_override = None;
                state.audio_debug.preset_index =
                    (state.audio_debug.preset_index + 1) % AUDIO_DEBUG_STAGE_PRESETS.len();
                let (stg, desc) = state.audio_debug.current_stage_preset();
                state.bgm_stage_override = Some(stg);
                Self::teleport_to_stage_sound_box(state, stg);
                tracing::info!("[Audio Debug] Selected {}", desc);
                true
            }
            KeyCode::KeyP => {
                state.audio_debug.manual_page_override = None;
                if state.audio_debug.preset_index == 0 {
                    state.audio_debug.preset_index = AUDIO_DEBUG_STAGE_PRESETS.len() - 1;
                } else {
                    state.audio_debug.preset_index -= 1;
                }
                let (stg, desc) = state.audio_debug.current_stage_preset();
                state.bgm_stage_override = Some(stg);
                Self::teleport_to_stage_sound_box(state, stg);
                tracing::info!("[Audio Debug] Selected {}", desc);
                true
            }
            KeyCode::PageUp => {
                let cur = state
                    .audio_debug
                    .manual_page_override
                    .unwrap_or(state.bgm_manager.target_page);
                let next = (cur + 1) % (BGM_PAGES.len() as u32);
                state.audio_debug.manual_page_override = Some(next);
                state.bgm_manager.request_page(next);
                tracing::info!("[Audio Debug] Manual BGM Page override -> Page {}", next);
                true
            }
            KeyCode::PageDown => {
                let cur = state
                    .audio_debug
                    .manual_page_override
                    .unwrap_or(state.bgm_manager.target_page);
                let next = if cur == 0 {
                    (BGM_PAGES.len() - 1) as u32
                } else {
                    cur - 1
                };
                state.audio_debug.manual_page_override = Some(next);
                state.bgm_manager.request_page(next);
                tracing::info!("[Audio Debug] Manual BGM Page override -> Page {}", next);
                true
            }
            KeyCode::KeyT => {
                state.audio_debug.situation_sim_mode =
                    (state.audio_debug.situation_sim_mode + 1) % 6;
                tracing::info!(
                    "[Audio Debug] Situation simulation -> {}",
                    state.audio_debug.situation_mode_label()
                );
                true
            }
            KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5
            | KeyCode::Digit6
            | KeyCode::Digit7 => {
                let idx = match key_code {
                    KeyCode::Digit1 => 0,
                    KeyCode::Digit2 => 1,
                    KeyCode::Digit3 => 2,
                    KeyCode::Digit4 => 3,
                    KeyCode::Digit5 => 4,
                    KeyCode::Digit6 => 5,
                    _ => 6,
                };
                if state.audio_debug.solo_track == Some(idx) {
                    state.audio_debug.solo_track = None;
                } else {
                    state.audio_debug.solo_track = Some(idx);
                }
                true
            }
            KeyCode::Digit0 => {
                state.audio_debug.solo_track = None;
                true
            }
            KeyCode::F4 => {
                state.audio_debug.show_sound_boxes_3d = !state.audio_debug.show_sound_boxes_3d;
                true
            }
            KeyCode::KeyE => {
                state.audio_debug.reverb_preset_idx = (state.audio_debug.reverb_preset_idx + 1) % 5;
                let preset = state.audio_debug.reverb_preset();
                if let Some(ref mut eng) = state.audio_engine {
                    eng.set_environmental_preset(preset);
                }
                true
            }
            KeyCode::KeyU | KeyCode::KeyO | KeyCode::KeyI | KeyCode::KeyL | KeyCode::KeyJ
                if matches!(key_code, KeyCode::KeyU | KeyCode::KeyO)
                    || !state.sim_core.active_camera_mode().is_modern() =>
            {
                let (cue, label) = match key_code {
                    KeyCode::KeyU => (SoundCueKind::CursorMove, "10000: CursorMove (0x2710)"),
                    KeyCode::KeyI => (SoundCueKind::Confirm, "10002: Confirm (0x2712)"),
                    KeyCode::KeyO => (SoundCueKind::Cancel, "10003: Cancel (0x2713)"),
                    KeyCode::KeyL => (
                        SoundCueKind::GameStartTransition,
                        "15002: GameStartTransition (0x3A9A)",
                    ),
                    _ => (SoundCueKind::SavePoint, "10051: SavePoint Chime (0x2743)"),
                };
                if let Some(ref mut eng) = state.audio_engine {
                    let _ = play_menu_sound(eng, state.audio_bank.as_ref(), cue);
                }
                state.audio_debug.last_sfx_triggered = label;
                true
            }
            KeyCode::KeyM => {
                state.audio_debug.test_surface_material =
                    state.audio_debug.test_surface_material.next();
                state.sim_core.active_floor_material = state.audio_debug.test_surface_material;
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_footstep(
                        eng,
                        state.active_maria,
                        state.audio_debug.test_surface_material,
                        state.sim_core.input.state.is_running,
                        0.95,
                    );
                }
                state.audio_debug.last_sfx_triggered =
                    state.audio_debug.test_surface_material.label();
                true
            }
            KeyCode::KeyH => {
                const DIST_STEPS: &[f32] = &[1500.0, 4000.0, 6500.0, 9000.0, 11500.0];
                let next_dist = DIST_STEPS
                    .iter()
                    .copied()
                    .find(|&d| d > state.audio_debug.test_emitter_distance + 10.0)
                    .unwrap_or(DIST_STEPS[0]);
                state.audio_debug.test_emitter_distance = next_dist;

                let p_pos = state.sim_core.scenario.player_position;
                let (listener_yaw, listener_pitch) = state.sim_core.active_listener_yaw_pitch(1.0);
                let fwd = glam::Vec3::new(listener_yaw.sin(), 0.0, listener_yaw.cos());
                let right = glam::Vec3::new(listener_yaw.cos(), 0.0, -listener_yaw.sin());
                let emitter_pos = p_pos + (fwd * 0.7 + right * 0.7).normalize() * next_dist;

                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_ref())
                {
                    eng.set_listener_transform(p_pos, fwd);
                    let _ = bank.play_se_id_3d_with_occlusion(
                        eng,
                        11048,
                        p_pos,
                        listener_yaw,
                        listener_pitch,
                        state.active_maria,
                        emitter_pos,
                        1.0,
                        Some(&state.sim_core.collision),
                    );
                }
                state.audio_debug.last_sfx_triggered = "11048: 3D Handgun Shot (0x2B28)";
                true
            }
            KeyCode::BracketRight | KeyCode::BracketLeft | KeyCode::Enter => {
                if key_code == KeyCode::BracketRight {
                    state.audio_debug.cut_catalog_index = (state.audio_debug.cut_catalog_index + 1)
                        % CUT_AND_RARE_AUDIO_CATALOG.len();
                } else if key_code == KeyCode::BracketLeft {
                    if state.audio_debug.cut_catalog_index == 0 {
                        state.audio_debug.cut_catalog_index = CUT_AND_RARE_AUDIO_CATALOG.len() - 1;
                    } else {
                        state.audio_debug.cut_catalog_index -= 1;
                    }
                }
                let entry = CUT_AND_RARE_AUDIO_CATALOG[state.audio_debug.cut_catalog_index];
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_cut_catalog_entry(eng, &entry, 0.95);
                }
                state.audio_debug.last_sfx_triggered = entry.title;
                true
            }
            KeyCode::KeyK if !state.sim_core.active_camera_mode().is_modern() => {
                let slice_idx = state.audio_debug.laura_slice_index;
                let slice = LAURA_LETTER_VOICEOVER_SLICES[slice_idx];
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_laura_letter_slice(eng, slice_idx, 1.0);
                }
                state.audio_debug.last_sfx_triggered = slice.subtitle_excerpt;
                state.audio_debug.laura_slice_index =
                    (slice_idx + 1) % LAURA_LETTER_VOICEOVER_SLICES.len();
                true
            }
            KeyCode::KeyR => {
                let next_val = !state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .audio
                    .enable_restored_cut_audio;
                state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .audio
                    .enable_restored_cut_audio = next_val;
                state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .audio
                    .enable_restored_cut_audio = next_val;
                state.fmv_viewer.enable_restored_cut_audio = next_val;
                state.bgm_manager.event_flags.enable_restored_cut_audio = next_val;
                if !next_val {
                    if let Some(ref mut bank) = state.audio_bank {
                        bank.stop_active_cut_audio();
                    }
                }
                true
            }
            KeyCode::KeyG => {
                if !state.audio_debug.show_proto_tgs_sdb_boxes {
                    state.audio_debug.show_proto_tgs_sdb_boxes = true;
                } else {
                    state.audio_debug.proto_sdb_index =
                        (state.audio_debug.proto_sdb_index + 1) % E3_PROTOTYPE_SDB_CATALOG.len();
                    if state.audio_debug.proto_sdb_index == 0 {
                        state.audio_debug.show_proto_tgs_sdb_boxes = false;
                    }
                }
                true
            }
            _ => false,
        }
    }
}
