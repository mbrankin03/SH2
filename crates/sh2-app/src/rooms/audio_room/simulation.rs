//! 60 Hz audio simulation, 3D scene rendering, and stage sound-box teleportation for the Audio Debug Room.

use std::time::Duration;

use crate::state::AppState;
use sh2_audio::{BGM_MAX_TRACKS, E3_TGS_TRIAL_SDB_SAMPLE_RECORDS, STAGE_SOUND_DATA};

use super::{
    build_sound_data_debug_lines, build_sound_records_wireframe, AudioDebugRoomController,
};

impl AudioDebugRoomController {
    pub(super) fn step_audio_simulation(state: &mut AppState, dt: Duration, is_in_game: bool) {
        crate::rooms::combat_arena::camera_wiring::sync_host_input_and_handoffs(state);
        crate::rooms::combat_arena::camera_wiring::sync_player_pose_and_visibility(state);
        state.sim_core.locomotion.enable_double_footstep_fix = state
            .menu_ctrl
            .options_menu
            .original_config
            .audio
            .enable_double_footstep_fix;
        let ticks = state.sim_core.update(dt);
        if ticks > 0 {
            let p_pos = state.sim_core.scenario.player_position;
            let p_yaw = state.sim_core.scenario.player_yaw;
            let fwd = glam::Vec3::new(p_yaw.sin(), 0.0, p_yaw.cos());
            if let Some(ref mut eng) = state.audio_engine {
                eng.set_listener_transform(p_pos, fwd);
            }
            if state.sim_core.footstep_triggered_since_last_poll {
                state.sim_core.footstep_triggered_since_last_poll = false;
                let mat = state.audio_debug.test_surface_material;
                state.sim_core.active_floor_material = mat;
                if let (Some(eng), Some(bank)) =
                    (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                {
                    let _ = bank.play_footstep(
                        eng,
                        state.active_maria,
                        mat,
                        state.sim_core.last_locomotion.state.is_running(),
                        state.sim_core.last_locomotion.footstep_volume,
                    );
                }
            }
        }

        if !is_in_game {
            return;
        }

        let (stg, _) = state.audio_debug.current_stage_preset();
        state.bgm_stage_override = Some(stg);
        let (_, mut flags) = state.active_bgm_stage_and_flags();

        let (hp_ratio, min_enemy_dist_xz) = match state.audio_debug.situation_sim_mode {
            1 => (0.10, None),
            2 => (1.0, Some(1500.0)),
            3 => {
                flags.flag_61b |= 0x01;
                flags.ev_bgm_override = Some(4);
                (1.0, None)
            }
            4 => {
                flags.ev_bgm_override = Some(9);
                (1.0, None)
            }
            5 => {
                flags.ev_bgm_override = Some(14);
                (1.0, None)
            }
            _ => (1.0, None),
        };

        state.bgm_manager.event_flags = flags;
        let player_pos = state.sim_core.scenario.player_position;

        if let Some(manual_page) = state.audio_debug.manual_page_override {
            state.bgm_manager.stage_id = stg;
            state.bgm_manager.request_page(manual_page);
        } else {
            state.bgm_manager.update_stage_and_position(stg, player_pos);
        }

        if let Err(e) = state.bgm_manager.tick(
            stg,
            player_pos,
            hp_ratio,
            min_enemy_dist_xz,
            dt.as_secs_f32(),
            state.audio_engine.as_mut(),
        ) {
            tracing::warn!("[Audio Debug] SeBgmManager tick warning: {:?}", e);
        }

        let restored_enabled = state
            .menu_ctrl
            .options_menu
            .original_config
            .audio
            .enable_restored_cut_audio;
        let _ = state.audio_debug.cut_audio_restorer.tick(
            restored_enabled,
            0,
            state.bgm_manager.room_id,
            0.0,
            3,
            0,
            dt.as_secs_f32(),
        );

        if let Some(solo_idx) = state.audio_debug.solo_track {
            for i in 0..BGM_MAX_TRACKS {
                let v = if i == solo_idx { 1.0 } else { 0.0 };
                state.bgm_manager.tracks[i].volume = v;
                if let Some(ref mut eng) = state.audio_engine {
                    let gain = sh2_audio::bgm_level_to_amplitude(
                        v * state.bgm_manager.file_master_volume
                            * state.bgm_manager.global_bgm_fade,
                    );
                    eng.set_bgm_layer_gain(i, gain, Duration::from_millis(15));
                }
            }
        }
    }

    pub(super) fn render_audio_scene_3d(state: &mut AppState, _aspect: f32, is_in_game: bool) {
        let alpha = state.sim_core.interpolation_alpha();
        let (player_pos, player_yaw) = state.sim_core.interpolated_player_pose(alpha);

        state.skin_matrices_scratch.clear();
        if let Some(ref mut c) = state.character {
            let frame_count = c.anm.frames.len();
            if frame_count > 0 {
                let (_, cur_cursor, _) = state
                    .sim_core
                    .animation
                    .evaluate_blended_cursor_at_alpha(alpha);
                let f0 = (cur_cursor.0 as usize) % frame_count;
                let f1 = (cur_cursor.1 as usize) % frame_count;
                sh2_assets::formats::anm::interpolate_frames_into(
                    &c.anm.frames[f0],
                    &c.anm.frames[f1],
                    cur_cursor.2,
                    &mut c.frame_scratch_a,
                );
                sh2_assets::formats::anm::evaluate_pose_into(
                    &c.model.parents,
                    &c.bind_locals,
                    &c.frame_scratch_a,
                    &mut c.pose_scratch,
                );
                sh2_assets::formats::anm::compute_skin_matrices_with_inv_into(
                    &c.pose_scratch,
                    &c.model.inv_initial_matrices,
                    &mut c.skin_scratch,
                );
                let (s, c_yaw) = player_yaw.sin_cos();
                let world_mat = [
                    [c_yaw, 0.0, s, player_pos.x],
                    [0.0, 1.0, 0.0, player_pos.y],
                    [-s, 0.0, c_yaw, player_pos.z],
                    [0.0, 0.0, 0.0, 1.0],
                ];
                for m_skin in &c.skin_scratch {
                    let mut m = *m_skin;
                    let orig = m;
                    for r in 0..4 {
                        for col in 0..4 {
                            m[r][col] = world_mat[r][0] * orig[0][col]
                                + world_mat[r][1] * orig[1][col]
                                + world_mat[r][2] * orig[2][col]
                                + world_mat[r][3] * orig[3][col];
                        }
                    }
                    state.skin_matrices_scratch.push(m);
                }
            }
        }
        crate::rooms::combat_arena::camera_wiring::sync_player_pose_and_visibility(state);
        crate::rooms::combat_arena::camera_wiring::update_camera_uniforms(state, alpha, None);
        crate::rooms::combat_arena::camera_wiring::update_spotlight_uniforms(state, alpha);

        let mut skeletal_draw = Vec::new();
        if let Some(ref c) = state.character {
            if !state.skin_matrices_scratch.is_empty() {
                skeletal_draw.push((
                    &c.gpu_mesh,
                    state.skin_matrices_scratch.as_slice(),
                    Some(c.texture_bind_groups.as_slice()),
                ));
            }
        }

        if !is_in_game {
            return;
        }

        if state.audio_debug.show_sound_boxes_3d || state.audio_debug.show_proto_tgs_sdb_boxes {
            let mut debug_lines = if state.audio_debug.show_sound_boxes_3d {
                build_sound_data_debug_lines(
                    state.bgm_manager.stage_id,
                    state.bgm_manager.last_area_eval.matched_records(),
                    player_pos.y,
                )
            } else {
                Vec::new()
            };

            if state.audio_debug.show_proto_tgs_sdb_boxes {
                let proto_lines = build_sound_records_wireframe(
                    &E3_TGS_TRIAL_SDB_SAMPLE_RECORDS,
                    &[],
                    player_pos.y - 120.0,
                    [1.0, 0.75, 0.15, 1.0],
                    [0.95, 0.30, 0.85, 0.90],
                );
                debug_lines.extend(proto_lines);
            }

            let probe_lines = sh2_debug::build_chara_collision_debug_lines(
                player_pos.into(),
                100.0,
                1600.0,
                16,
                [1.0, 0.9, 0.1, 1.0],
            );
            debug_lines.extend(probe_lines);

            state.render_ctx.render_scene_with_debug_lines(
                Some(&state.gpu_map),
                Some(&state.map_texture_bind_groups),
                &skeletal_draw,
                &debug_lines,
            );
        } else {
            state.render_ctx.render_scene(
                Some(&state.gpu_map),
                Some(&state.map_texture_bind_groups),
                &skeletal_draw,
            );
        }
    }

    pub(crate) fn teleport_to_stage_sound_box(state: &mut AppState, stage_id: u32) {
        let records = STAGE_SOUND_DATA
            .get(stage_id as usize)
            .copied()
            .unwrap_or(&[]);
        let target_pos = if stage_id == 3 {
            glam::Vec3::new(0.0, -100.0, -5000.0)
        } else if let Some(rec) = records.get(1) {
            let cx = (rec.x0 + rec.x2) * 0.5;
            let cz = (rec.z0 + rec.z2) * 0.5;
            glam::Vec3::new(cx, 0.0, cz)
        } else {
            glam::Vec3::new(0.0, 0.0, 0.0)
        };
        state.sim_core.snap_player_transform(target_pos, 0.0);
        state.sim_core.reset_cameras_to_player(target_pos, 0.0);
    }
}
