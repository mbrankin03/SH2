//! 8-Material Acoustic Surface Footstep & 3D SFX Attenuation Test Chamber (`SH2-61`).
//!
//! Provides an interactive 3D and 2D studio environment purpose-built for verifying `SH2-61`:
//! 1. **8 Walkable Collision Floor Material Pads** (`FloorTriangle::material` `0..=7`):
//!    - `0: Concrete / Stone`, `1: Wood / Planks`, `2: Metal Grating`, `3: Carpet / Rug`,
//!      `4: Water / Puddle`, `5: Grass / Forest Dirt`, `6: Gravel / Rubble`, `7: Blood / Organic`.
//!    - Walking or running across the pads with James or Maria (`[C]` to switch character) automatically
//!      samples `CollisionWorld::sample_floor_surface`, resolves `footstep_sddata_indices_for_cld_material(is_maria, cld_material, is_running)`,
//!      and enforces the `DoubleFootstepFix` (`MIN_FOOTSTEP_INTERVAL_SECS = 0.20`).
//! 2. **Interactive 3D Sound Emitter & Attenuation Runway (`SeCallPosDistanceF` `0x5155E0`)**:
//!    - Places a live 3D sound emitter beacon in the hall with wireframe inner ($d_{\min} = 1500.0$) and
//!      outer ($d_{\max} = 11500.0$) distance rings (`[H]` to trigger 3D spatialized SFX at emitter,
//!      `[G]` to move the emitter across calibrated distance markers, `[T]` to cycle emitter SFX cue).
//! 3. **Full 417-Entry `sddata.bin` & 32-Entry `voice.afs` Jukebox Browser**:
//!    - `[PageUp]` / `[PageDown]` to step through all `0..=416` `sddata.bin` entries and `[Enter]` to trigger.
//!    - `[J]` for Save Point chime (`10051` / `0x2743` in `voice.afs` entry `35` or `sh2e/sound/extra/save_sound.wav`).
//!    - `[L]` for Game Start transition (`15002` / `0x3A9A` in `voice.afs` entry `24` or `sh2e/sound/extra/g_start.wav`).
//!    - `[F]` for Flashlight On/Off toggle (`sh2e/sound/extra/flashlight_on.wav` / `flashlight_off.wav`).

mod hud;
mod input;

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::RoomController;
use crate::state::AppState;
use crate::synthetic_geometry::surface_sfx_test_pad_zones;
use sh2_audio::{SFX_MAX_DISTANCE, SFX_MIN_DISTANCE};
use sh2_core::SurfaceMaterial;
use sh2_debug::DebugLineVertex;

/// Curated 3D spatial SFX cues (`se_id`, label) from the 666-entry `0x8A1ED8` table.
pub(crate) const SPATIAL_SFX_PRESETS: &[(u32, &str)] = &[
    (11048, "11048 (0x2B28): Handgun Fire (sddata[274])"),
    (11051, "11051 (0x2B2B): Shotgun Blast (sddata[279])"),
    (11056, "11056 (0x2B30): Hunting Rifle Shot (sddata[26])"),
    (11032, "11032 (0x2B18): Wooden Plank Hit (sddata[346])"),
    (11040, "11040 (0x2B20): Steel Pipe Hit (sddata[348])"),
    (11005, "11005 (0x2AFD): James Wood Footstep (sddata[151])"),
    (5698, "5698 (0x1642): Chainsaw Loop (sddata[352], Looped)"),
    (11001, "11001 (0x2AF9): James Concrete Step (sddata[147])"),
];

/// Interactive runtime state for [`TestRoomKind::SurfaceSfxTestRoom`] (`SH2-61`).
#[derive(Debug, Clone)]
pub(crate) struct SurfaceSfxRoomState {
    /// World-space 3D position of the spatial SFX emitter beacon.
    pub emitter_pos: glam::Vec3,
    /// Index into [`SPATIAL_SFX_PRESETS`].
    pub spatial_preset_idx: usize,
    /// Currently tracked 3D spatial `se_id` (`Some(5698)` for Chainsaw Loop, etc.) so movement & exit update/stop it.
    pub active_tracked_se_id: Option<u32>,
    /// Selected `sddata.bin` entry index (`0..417`) for the raw sample jukebox browser.
    pub browse_sddata_idx: usize,
    /// Last `sddata.bin` index triggered by a footstep (`0..112`).
    pub last_footstep_sddata_idx: usize,
    /// Total footsteps triggered since entering the room (verifying `DoubleFootstepFix`).
    pub footstep_counter: u32,
    /// Last triggered SFX description for the HUD banner.
    pub last_triggered_desc: String,
    /// Whether to draw 3D wireframe pad boundaries and `SeCallPosDistanceF` attenuation rings.
    pub show_3d_guides: bool,
}

impl Default for SurfaceSfxRoomState {
    fn default() -> Self {
        Self {
            emitter_pos: glam::Vec3::new(0.0, 0.0, 4000.0),
            spatial_preset_idx: 0,
            active_tracked_se_id: None,
            browse_sddata_idx: 147, // James concrete footstep (`11001`)
            last_footstep_sddata_idx: 147,
            footstep_counter: 0,
            last_triggered_desc: "Walk across the 8 colored floor pads or press [1-8] to teleport"
                .to_string(),
            show_3d_guides: true,
        }
    }
}

impl SurfaceSfxRoomState {
    pub fn current_spatial_preset(&self) -> (u32, &'static str) {
        SPATIAL_SFX_PRESETS
            .get(self.spatial_preset_idx % SPATIAL_SFX_PRESETS.len())
            .copied()
            .unwrap_or(SPATIAL_SFX_PRESETS[0])
    }
}

/// Builds 3D wireframe outlines for the 8 material pads, the 3D sound emitter beacon,
/// and the `SeCallPosDistanceF` inner ($1500$) / outer ($11500$) distance rings.
pub(crate) fn build_surface_sfx_debug_lines(
    active_material: SurfaceMaterial,
    emitter_pos: glam::Vec3,
) -> Vec<DebugLineVertex> {
    let mut lines = Vec::with_capacity(512);

    // 1. Outline the 8 material pads; highlight the currently occupied pad in bright gold/green
    for pad in surface_sfx_test_pad_zones() {
        let is_active = pad.pad_index == (active_material as u8);
        let y = if is_active { -8.0 } else { -3.0 };
        let color = if is_active {
            [0.20, 1.0, 0.35, 1.0]
        } else {
            [
                pad.color_rgba[0] as f32 / 255.0,
                pad.color_rgba[1] as f32 / 255.0,
                pad.color_rgba[2] as f32 / 255.0,
                0.85,
            ]
        };

        let corners = [
            [pad.min_x, y, pad.min_z],
            [pad.max_x, y, pad.min_z],
            [pad.max_x, y, pad.max_z],
            [pad.min_x, y, pad.max_z],
        ];
        for i in 0..4 {
            let next = (i + 1) % 4;
            lines.push(DebugLineVertex::new(corners[i], color));
            lines.push(DebugLineVertex::new(corners[next], color));
        }
    }

    // 2. Draw 3D Sound Emitter Beacon (`emitter_pos`) + Inner (`1500u`) & Outer (`11500u`) `SeCallPosDistanceF` rings
    let beacon_lines = sh2_debug::build_chara_collision_debug_lines(
        [emitter_pos.x, emitter_pos.y, emitter_pos.z],
        180.0,
        1400.0,
        16,
        [1.0, 0.55, 0.15, 1.0], // Orange emitter beacon cylinder
    );
    lines.extend(beacon_lines);

    let segs = 36usize;
    for &(radius, col) in &[
        (SFX_MIN_DISTANCE, [0.2, 0.95, 0.4, 0.95]), // d_min = 1500 (full volume)
        (SFX_MAX_DISTANCE, [0.95, 0.25, 0.25, 0.85]), // d_max = 11500 (cutoff)
    ] {
        for i in 0..segs {
            let a0 = (i as f32) * std::f32::consts::TAU / (segs as f32);
            let a1 = ((i + 1) as f32) * std::f32::consts::TAU / (segs as f32);
            let p0 = [
                emitter_pos.x + a0.cos() * radius,
                -4.0,
                emitter_pos.z + a0.sin() * radius,
            ];
            let p1 = [
                emitter_pos.x + a1.cos() * radius,
                -4.0,
                emitter_pos.z + a1.sin() * radius,
            ];
            lines.push(DebugLineVertex::new(p0, col));
            lines.push(DebugLineVertex::new(p1, col));
        }
    }

    lines
}

pub(crate) struct SurfaceSfxRoomController;

impl RoomController for SurfaceSfxRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool) {
        input::handle_key_input(state, key_code, pressed, repeat);
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        dt: Duration,
        _dt_sec: f32,
        _aspect: f32,
        _grain_pct: u32,
        is_paused: bool,
        is_in_game: bool,
    ) {
        if !is_paused {
            super::combat_arena::camera_wiring::sync_host_input_and_handoffs(state);
            super::combat_arena::camera_wiring::sync_player_pose_and_visibility(state);
            state.sim_core.locomotion.enable_double_footstep_fix = state
                .menu_ctrl
                .options_menu
                .original_config
                .audio
                .enable_double_footstep_fix;
            let ticks = state.sim_core.update(dt);
            if ticks > 0 {
                let p_pos = state.sim_core.scenario.player_position;
                let (listener_yaw, listener_pitch) = state.sim_core.active_listener_yaw_pitch(1.0);
                let fwd = glam::Vec3::new(listener_yaw.sin(), 0.0, listener_yaw.cos());
                if let Some(ref mut eng) = state.audio_engine {
                    eng.set_listener_transform(p_pos, fwd);
                    eng.update_room_acoustics_from_record(None, false);
                }
                if let Some(tracked_se) = state.surface_sfx_room.active_tracked_se_id {
                    let emit_pos = state.surface_sfx_room.emitter_pos;
                    if let (Some(eng), Some(bank)) =
                        (state.audio_engine.as_ref(), state.audio_bank.as_mut())
                    {
                        let _ = bank.update_se_id_3d_with_occlusion(
                            eng,
                            tracked_se,
                            p_pos,
                            listener_yaw,
                            listener_pitch,
                            state.active_maria,
                            emit_pos,
                            1.0,
                            Some(&state.sim_core.collision),
                        );
                    }
                }
                if state.sim_core.footstep_triggered_since_last_poll {
                    state.sim_core.footstep_triggered_since_last_poll = false;
                    let mat = state.sim_core.active_floor_material;
                    let cld_mat = state.sim_core.active_floor_cld_material;
                    let is_running = state.sim_core.last_locomotion.state.is_running();
                    let vol = state.sim_core.last_locomotion.footstep_volume;
                    if let (Some(eng), Some(bank)) =
                        (state.audio_engine.as_mut(), state.audio_bank.as_mut())
                    {
                        if let Ok((sd_idx, _)) = bank.play_footstep_for_cld_material(
                            eng,
                            state.active_maria,
                            cld_mat,
                            is_running,
                            vol,
                        ) {
                            state.surface_sfx_room.last_footstep_sddata_idx = sd_idx;
                            state.surface_sfx_room.footstep_counter += 1;
                            state.surface_sfx_room.last_triggered_desc = format!(
                                "Footstep #{}: {} ({}) -> sddata[{}] @ vol {:.0}%",
                                state.surface_sfx_room.footstep_counter,
                                mat.label(),
                                if is_running { "Run" } else { "Walk" },
                                sd_idx,
                                vol * 100.0
                            );
                        }
                    }
                }
            }
        }

        let alpha = state.sim_core.interpolation_alpha();
        let (player_pos, player_yaw) = state.sim_core.interpolated_player_pose(alpha);

        // Evaluate active character (James or Maria) skeletal pose
        state.skin_matrices_scratch.clear();
        let active_char_mut = if state.active_maria {
            state.maria.as_mut().or(state.character.as_mut())
        } else {
            state.character.as_mut().or(state.maria.as_mut())
        };
        if let Some(c) = active_char_mut {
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
        super::combat_arena::camera_wiring::sync_player_pose_and_visibility(state);
        super::combat_arena::camera_wiring::update_camera_uniforms(state, alpha, None);
        super::combat_arena::camera_wiring::update_spotlight_uniforms(state, alpha);

        let mut skeletal_draw = Vec::new();
        let active_char_ref = if state.active_maria {
            state.maria.as_ref().or(state.character.as_ref())
        } else {
            state.character.as_ref().or(state.maria.as_ref())
        };
        if let Some(c) = active_char_ref {
            if !state.skin_matrices_scratch.is_empty() {
                skeletal_draw.push((
                    &c.gpu_mesh,
                    state.skin_matrices_scratch.as_slice(),
                    Some(c.texture_bind_groups.as_slice()),
                ));
            }
        }

        if is_in_game {
            if state.surface_sfx_room.show_3d_guides {
                let mut debug_lines = build_surface_sfx_debug_lines(
                    state.sim_core.active_floor_material,
                    state.surface_sfx_room.emitter_pos,
                );
                // Draw yellow player cylinder
                let chara_lines = sh2_debug::build_chara_collision_debug_lines(
                    player_pos.into(),
                    state.sim_core.collision_config.radius,
                    state.sim_core.collision_config.height,
                    16,
                    [1.0, 0.9, 0.1, 1.0],
                );
                debug_lines.extend(chara_lines);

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
    }

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        hud::render_hud(state, encoder, surface_view);
    }
}
