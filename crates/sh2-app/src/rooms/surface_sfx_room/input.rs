//! Keyboard input handling for the 8-Material Surface Footstep & 3D SFX Attenuation Test Chamber (`SH2-61`).

use winit::keyboard::KeyCode;

use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::RoomController;
use crate::state::AppState;
use crate::synthetic_geometry::surface_sfx_test_pad_zones;
use sh2_audio::{play_menu_sound, SoundCueKind, SDDATA_ENTRY_COUNT};
use sh2_core::SurfaceMaterial;
use sh2_ui::menu::TitlePhase;

use super::SPATIAL_SFX_PRESETS;

pub(super) fn handle_key_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
    if pressed && !repeat {
        match key_code {
            KeyCode::Escape | KeyCode::Backspace => {
                state.exit_room_to_menu(TitlePhase::TestRoomsSelect);
                tracing::info!(
                    "Returned from Surface Footstep & 3D SFX Test Room to Test Rooms menu."
                );
                return;
            }
            // [Digit1]..=[Digit8]: Teleport directly onto Pad 0..=7 and trigger a footstep for that surface material
            KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5
            | KeyCode::Digit6
            | KeyCode::Digit7
            | KeyCode::Digit8 => {
                let pad_idx = match key_code {
                    KeyCode::Digit1 => 0,
                    KeyCode::Digit2 => 1,
                    KeyCode::Digit3 => 2,
                    KeyCode::Digit4 => 3,
                    KeyCode::Digit5 => 4,
                    KeyCode::Digit6 => 5,
                    KeyCode::Digit7 => 6,
                    _ => 7,
                };
                let pads = surface_sfx_test_pad_zones();
                let pad = pads[pad_idx];
                let cx = (pad.min_x + pad.max_x) * 0.5;
                let cz = (pad.min_z + pad.max_z) * 0.5;
                let target_pos = glam::Vec3::new(cx, 0.0, cz);
                state
                    .sim_core
                    .snap_player_transform(target_pos, state.sim_core.scenario.player_yaw);
                state
                    .sim_core
                    .reset_cameras_to_player(target_pos, state.sim_core.scenario.player_yaw);

                let mat = SurfaceMaterial::from_cld_material(pad.material_id);
                state.sim_core.active_floor_material = mat;
                state.sim_core.active_floor_cld_material = pad.material_id;

                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    if let Ok((sd_idx, _)) = bank.play_footstep_for_cld_material(
                        eng,
                        state.active_maria,
                        pad.material_id,
                        state.sim_core.input.state.is_running,
                        0.95,
                    ) {
                        state.surface_sfx_room.last_footstep_sddata_idx = sd_idx;
                        state.surface_sfx_room.footstep_counter += 1;
                        state.surface_sfx_room.last_triggered_desc = format!(
                            "Teleported to Pad #{}: {} -> played sddata[{}]",
                            pad_idx + 1,
                            mat.label(),
                            sd_idx
                        );
                    }
                }
                return;
            }
            // [H]: Fire & track active 3D spatial SFX preset from `emitter_pos` using `SeCallPosDistanceF` (`0x5155E0`)
            KeyCode::KeyH => {
                let (se_id, label) = state.surface_sfx_room.current_spatial_preset();
                let p_pos = state.sim_core.scenario.player_position;
                let (listener_yaw, listener_pitch) = state.sim_core.active_listener_yaw_pitch(1.0);
                let fwd = glam::Vec3::new(listener_yaw.sin(), 0.0, listener_yaw.cos());
                let emit_pos = state.surface_sfx_room.emitter_pos;

                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    if state.surface_sfx_room.active_tracked_se_id != Some(se_id) {
                        bank.stop_all_spatial_handles();
                    }
                    eng.set_listener_transform(p_pos, fwd);
                    eng.update_room_acoustics_from_record(None, false);
                    if let Ok((eval, occ)) = bank.play_se_id_3d_tracked_with_occlusion(
                        eng,
                        se_id,
                        p_pos,
                        listener_yaw,
                        listener_pitch,
                        state.active_maria,
                        emit_pos,
                        1.0,
                        Some(&state.sim_core.collision),
                    ) {
                        state.surface_sfx_room.active_tracked_se_id = Some(se_id);
                        state.surface_sfx_room.last_triggered_desc = format!(
                            "3D SFX {} @ dist={:.0}u -> gain={:.0}%, pan={:+.2}, lpf={:.0}Hz ({})",
                            label,
                            eval.distance,
                            eval.effective_gain * occ.dry_gain_scale * 100.0,
                            eval.stereo_pan,
                            occ.dry_cutoff_hz,
                            eng.spatial_audio_mode().label(),
                        );
                    }
                }
                return;
            }
            // [G]: Move 3D emitter beacon across calibrated `SeCallPosDistanceF` distance steps (`1500`, `4000`, `6500`, `9000`, `11500`)
            KeyCode::KeyG => {
                const Z_STEPS: &[f32] = &[1500.0, 4000.0, 6500.0, 9000.0, 11500.0];
                let cur_z = state.surface_sfx_room.emitter_pos.z;
                let next_z = Z_STEPS
                    .iter()
                    .copied()
                    .find(|&z| z > cur_z + 50.0)
                    .unwrap_or(Z_STEPS[0]);
                state.surface_sfx_room.emitter_pos = glam::Vec3::new(0.0, 0.0, next_z);
                state.surface_sfx_room.last_triggered_desc = format!(
                    "Moved 3D SFX Emitter Beacon to Z = {:.0} (Press [H] to fire 3D SFX)",
                    next_z
                );
                return;
            }
            // [T]: Cycle 3D spatial SFX preset (`Handgun`, `Shotgun`, `Rifle`, `Plank`, `Pipe`, `Great Knife`, `Chainsaw`)
            KeyCode::KeyT => {
                state.surface_sfx_room.spatial_preset_idx =
                    (state.surface_sfx_room.spatial_preset_idx + 1) % SPATIAL_SFX_PRESETS.len();
                let (_, label) = state.surface_sfx_room.current_spatial_preset();
                state.surface_sfx_room.last_triggered_desc =
                    format!("Selected 3D Emitter Preset: {}", label);
                return;
            }
            // [PageUp] / [PageDown] / [Enter]: Browse and play any of the 417 `sddata.bin` entries directly
            KeyCode::PageUp => {
                state.surface_sfx_room.browse_sddata_idx =
                    (state.surface_sfx_room.browse_sddata_idx + 1) % SDDATA_ENTRY_COUNT;
                let idx = state.surface_sfx_room.browse_sddata_idx;
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_sddata_index_mut(eng, idx, 0.95);
                }
                state.surface_sfx_room.last_triggered_desc =
                    format!("Played sddata.bin[{}] (417-entry bank browser)", idx);
                return;
            }
            KeyCode::PageDown => {
                state.surface_sfx_room.browse_sddata_idx =
                    if state.surface_sfx_room.browse_sddata_idx == 0 {
                        SDDATA_ENTRY_COUNT - 1
                    } else {
                        state.surface_sfx_room.browse_sddata_idx - 1
                    };
                let idx = state.surface_sfx_room.browse_sddata_idx;
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_sddata_index_mut(eng, idx, 0.95);
                }
                state.surface_sfx_room.last_triggered_desc =
                    format!("Played sddata.bin[{}] (417-entry bank browser)", idx);
                return;
            }
            KeyCode::Enter => {
                let idx = state.surface_sfx_room.browse_sddata_idx;
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_sddata_index_mut(eng, idx, 0.95);
                }
                state.surface_sfx_room.last_triggered_desc =
                    format!("Replayed sddata.bin[{}]", idx);
                return;
            }
            // [J]: Save Point Chime (`10051` / `0x2743` in `voice.afs` entry `35` or `sh2e/sound/extra/save_sound.wav`)
            KeyCode::KeyJ if !state.sim_core.active_camera_mode().is_modern() => {
                if let Some(ref mut eng) = state.audio_engine {
                    let _ =
                        play_menu_sound(eng, state.audio_bank.as_ref(), SoundCueKind::SavePoint);
                }
                state.surface_sfx_room.last_triggered_desc =
                    "Played 10051 (0x2743): Save Point Chime (voice.afs[35] / save_sound.wav)"
                        .to_string();
                return;
            }
            // [L]: Game Start Transition (`15002` / `0x3A9A` in `voice.afs` entry `24` or `sh2e/sound/extra/g_start.wav`)
            KeyCode::KeyL if !state.sim_core.active_camera_mode().is_modern() => {
                if let Some(ref mut eng) = state.audio_engine {
                    let _ = play_menu_sound(
                        eng,
                        state.audio_bank.as_ref(),
                        SoundCueKind::GameStartTransition,
                    );
                }
                state.surface_sfx_room.last_triggered_desc =
                    "Played 15002 (0x3A9A): Game Start Chime (voice.afs[24] / g_start.wav)"
                        .to_string();
                return;
            }
            // [F4]: Toggle 3D wireframe pad outlines & attenuation rings (`[V]` cycles camera mode)
            KeyCode::F4 => {
                state.surface_sfx_room.show_3d_guides = !state.surface_sfx_room.show_3d_guides;
                return;
            }
            _ => {}
        }
    }

    // Delegate movement (`WASD`, `Shift`), character switch (`C`), flashlight (`F`), and pack swap (`B`)
    CombatArenaRoomController::handle_key_input(state, key_code, pressed, repeat);
}
