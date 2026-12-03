//! Grapple Animation & Elevation Inspection Room controller (`SH2-57`).

mod hud;
mod input;

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_debug::{build_skeleton_debug_lines, JamesAnmSource};

pub(crate) struct GrappleRoomController;

impl RoomController for GrappleRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool) {
        input::handle_key_input(state, key_code, pressed, repeat);
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        _dt: Duration,
        dt_sec: f32,
        aspect: f32,
        _grain_pct: u32,
        is_paused: bool,
        _is_in_game: bool,
    ) {
        let mut orbit_yaw_delta = 0.0f32;
        let mut orbit_pitch_delta = 0.0f32;
        let mut zoom_delta = 0.0f32;
        let mut pan_up_delta = 0.0f32;

        if !is_paused {
            if state.key_left {
                orbit_yaw_delta -= 1.8 * dt_sec;
            }
            if state.key_right {
                orbit_yaw_delta += 1.8 * dt_sec;
            }
            if state.key_forward {
                orbit_pitch_delta += 1.2 * dt_sec;
            }
            if state.key_backward {
                orbit_pitch_delta -= 1.2 * dt_sec;
            }
            if state.key_zoom_in {
                zoom_delta -= 1400.0 * dt_sec;
            }
            if state.key_zoom_out {
                zoom_delta += 1400.0 * dt_sec;
            }
            if state.key_pan_up {
                pan_up_delta += 800.0 * dt_sec;
            }
            if state.key_pan_down {
                pan_up_delta -= 800.0 * dt_sec;
            }

            state
                .grapple_viewer
                .camera
                .orbit(orbit_yaw_delta, orbit_pitch_delta);
            state.grapple_viewer.camera.zoom(zoom_delta);
            state.grapple_viewer.camera.pan(0.0, pan_up_delta);
            state.grapple_viewer.tick(dt_sec);
        }

        let view = state.grapple_viewer.camera.view_matrix();
        let proj = sh2_renderer::perspective_rh_reverse_z(
            state.grapple_viewer.camera.fov_y,
            aspect,
            super::DEFAULT_CAMERA_Z_NEAR,
            super::DEFAULT_CAMERA_Z_FAR,
        );
        let view_proj = proj * view;
        let inv_proj = proj.inverse();
        let eye_pos = state.grapple_viewer.camera.eye_position();

        // Neutral clean 3D inspection shading mode (3.0 = Full textured shading)
        state
            .render_ctx
            .update_camera_with_mode(view_proj, inv_proj, eye_pos, 3.0);

        // Stage spotlight configuration pointing at grapple focal center
        let target = state.grapple_viewer.camera.target;
        let to_target = (target - eye_pos).normalize_or_zero();
        let spot_uniforms = sh2_renderer::light::SpotlightUniforms {
            position: [eye_pos.x, eye_pos.y - 300.0, eye_pos.z, 1.0],
            direction_inner: [to_target.x, to_target.y, to_target.z, 0.70],
            color_outer: [1.3, 1.28, 1.22, 0.35],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        };
        state.render_ctx.update_spotlight(&spot_uniforms);

        state.skin_matrices_scratch.clear();
        let mut debug_lines = Vec::new();
        let mut skeletal_draw = Vec::new();
        let entry = state.grapple_viewer.current_entry();

        // 1. Evaluate and render James Sunderland (zero per-frame heap allocation via c.skin_scratch)
        let active_src = state.grapple_viewer.active_james_anm_source();
        if active_src != JamesAnmSource::Basic {
            let _ = state.ensure_james_anm(active_src);
        }
        if let Some(ref mut c) = state.character {
            let active_james_anm = match active_src {
                JamesAnmSource::Basic => &c.anm,
                src => state
                    .james_anm_cache
                    .get(src.rel_path())
                    .and_then(|opt| opt.as_ref())
                    .unwrap_or(&c.anm),
            };

            let frame_count = active_james_anm.frames.len();
            if frame_count > 0 {
                let (f0, f1, alpha) = state.grapple_viewer.sample_james_cursor(frame_count);
                interpolate_frames_into(
                    &active_james_anm.frames[f0],
                    &active_james_anm.frames[f1],
                    alpha,
                    &mut c.frame_scratch_a,
                );
                evaluate_pose_into(
                    &c.model.parents,
                    &c.bind_locals,
                    &c.frame_scratch_a,
                    &mut c.pose_scratch,
                );
                compute_skin_matrices_with_inv_into(
                    &c.pose_scratch,
                    &c.model.inv_initial_matrices,
                    &mut c.skin_scratch,
                );

                let (s, c_yaw) = entry.james_yaw.sin_cos();
                let world_mat = [
                    [c_yaw, 0.0, s, 0.0],
                    [0.0, 1.0, 0.0, state.grapple_viewer.james_y_offset],
                    [-s, 0.0, c_yaw, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ];

                for m_skin in &mut c.skin_scratch {
                    let orig = *m_skin;
                    for r in 0..4 {
                        for col in 0..4 {
                            m_skin[r][col] = world_mat[r][0] * orig[0][col]
                                + world_mat[r][1] * orig[1][col]
                                + world_mat[r][2] * orig[2][col]
                                + world_mat[r][3] * orig[3][col];
                        }
                    }
                }

                if state.grapple_viewer.skeleton_overlay {
                    debug_lines.extend(build_skeleton_debug_lines(
                        &c.model.parents,
                        &c.pose_scratch,
                        &world_mat,
                        35.0,
                    ));
                }
            }
        }

        // 2. Evaluate and render Creature (lazy-loaded on demand; zero per-frame heap allocation via ea.skin_scratch)
        let skeleton_overlay = state.grapple_viewer.skeleton_overlay;
        let enemy_y_offset = state.grapple_viewer.enemy_y_offset;
        let relative_z_offset = state.grapple_viewer.relative_z_offset;
        let enemy_frame_sample = state
            .ensure_enemy_asset_mut(entry.creature_id)
            .map(|ea| ea.anm.frames.len())
            .filter(|&fc| fc > 0)
            .map(|fc| state.grapple_viewer.sample_enemy_cursor(fc));

        if let (Some((f0, f1, alpha)), Some(ea)) = (
            enemy_frame_sample,
            state.ensure_enemy_asset_mut(entry.creature_id),
        ) {
            interpolate_frames_into(
                &ea.anm.frames[f0],
                &ea.anm.frames[f1],
                alpha,
                &mut ea.frame_scratch_a,
            );
            evaluate_pose_into(
                &ea.model.parents,
                &ea.bind_locals,
                &ea.frame_scratch_a,
                &mut ea.pose_scratch,
            );
            compute_skin_matrices_with_inv_into(
                &ea.pose_scratch,
                &ea.model.inv_initial_matrices,
                &mut ea.skin_scratch,
            );

            let (s, c_yaw) = entry.enemy_yaw.sin_cos();
            let ex = entry.default_anchor_offset.x;
            let ey = enemy_y_offset;
            let ez = entry.default_anchor_offset.z + relative_z_offset;
            let world_mat = [
                [c_yaw, 0.0, s, ex],
                [0.0, 1.0, 0.0, ey],
                [-s, 0.0, c_yaw, ez],
                [0.0, 0.0, 0.0, 1.0],
            ];

            for m_skin in &mut ea.skin_scratch {
                let orig = *m_skin;
                for r in 0..4 {
                    for col in 0..4 {
                        m_skin[r][col] = world_mat[r][0] * orig[0][col]
                            + world_mat[r][1] * orig[1][col]
                            + world_mat[r][2] * orig[2][col]
                            + world_mat[r][3] * orig[3][col];
                    }
                }
            }

            if skeleton_overlay {
                debug_lines.extend(build_skeleton_debug_lines(
                    &ea.model.parents,
                    &ea.pose_scratch,
                    &world_mat,
                    35.0,
                ));
            }
        }

        if let Some(ref c) = state.character {
            if !c.skin_scratch.is_empty() {
                skeletal_draw.push((
                    &c.gpu_mesh,
                    c.skin_scratch.as_slice(),
                    Some(c.texture_bind_groups.as_slice()),
                ));
            }
        }

        if let Some(ea) = state.enemy_asset(entry.creature_id) {
            if !ea.skin_scratch.is_empty() {
                skeletal_draw.push((
                    &ea.gpu_mesh,
                    ea.skin_scratch.as_slice(),
                    Some(ea.texture_bind_groups.as_slice()),
                ));
            }
        }

        if !debug_lines.is_empty() {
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

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        hud::render_hud(state, encoder, surface_view);
    }
}
