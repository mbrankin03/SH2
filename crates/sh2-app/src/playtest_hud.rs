//! Thin `sh2-app` runtime wiring for the toggleable Playtest Debug Overlay (`SH2-201`).
//!
//! Collects live telemetry from `AppState` into a [`PlaytestOverlaySnapshot`], manages the lazy
//! compact GPU texture surface (zero VRAM allocated while disabled), and blits the corner HUD
//! via `SurfaceBlitter` without touching `menu_rasterizer` or vanilla presentation.

use std::time::{Duration, Instant};

use crate::state::AppState;
use sh2_core::modern_camera::GameplayCameraMode;
use sh2_core::room_loader::stage_room_descriptor;
use sh2_debug::{
    PlaytestCameraMode, PlaytestFramePhasesMs, PlaytestOverlaySnapshot, PlaytestPlayerLifeState,
};
use sh2_ui::TextRasterizer;

/// Minimum interval between Playtest Debug Overlay CPU re-rasterization + GPU texture uploads
/// (`80 ms` ≈ `12.5 Hz`), eliminating per-frame CPU text layout & PCIe upload churn (`SH2-225`).
const PLAYTEST_HUD_REFRESH_INTERVAL: Duration = Duration::from_millis(80);

/// Exponential moving average smoothing factor for per-phase frame-time telemetry (`SH2-225`).
const PHASE_EMA_ALPHA: f32 = 0.1;

/// Live atmospheric fog telemetry recorded during `update_atmosphere_and_fog` each frame.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ActiveFogTelemetry {
    /// Active `.fcl` `FogEnv` zone index returned by `FclFile::evaluate_area_env`, if any.
    pub fcl_env_zone: Option<usize>,
    /// Effective depth-fog near plane distance in PS2 millimeters (mm).
    pub fog_near_mm: f32,
    /// Effective depth-fog far plane distance in PS2 millimeters (mm).
    pub fog_far_mm: f32,
}

/// EMA-smoothed per-phase frame-time breakdown recorded each frame in `frame.rs` (`SH2-225`, `SH2-410`).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FramePhaseTelemetry {
    pub sim_ms: f32,
    pub encode_3d_ms: f32,
    pub hud_ui_ms: f32,
    pub acquire_ms: f32,
    pub submit_present_ms: f32,
    initialized: bool,
    frame_start: Option<Instant>,
    encode_3d_start: Option<Instant>,
}

impl FramePhaseTelemetry {
    /// Marks the start of a new frame's simulation phase (`SH2-225`).
    pub(crate) fn begin_frame(&mut self, now: Instant) {
        self.frame_start = Some(now);
        self.encode_3d_start = None;
    }

    /// Marks the boundary between CPU simulation/skinning and 3D uniform/render-pass encoding.
    pub(crate) fn mark_encode_3d_start(&mut self) {
        self.encode_3d_start = Some(Instant::now());
    }

    /// Computes `(sim_ms, encode_3d_ms)` up to `encode_end`, falling back to `fallback_split`
    /// for rooms that do not explicitly invoke [`Self::mark_encode_3d_start`].
    #[must_use]
    pub(crate) fn elapsed_sim_and_encode_ms(
        &self,
        fallback_split: Instant,
        encode_end: Instant,
    ) -> (f32, f32) {
        let start = self.frame_start.unwrap_or(fallback_split);
        let split = self.encode_3d_start.unwrap_or(fallback_split);
        let sim_ms = split.saturating_duration_since(start).as_secs_f32() * 1000.0;
        let encode_3d_ms = encode_end.saturating_duration_since(split).as_secs_f32() * 1000.0;
        (sim_ms, encode_3d_ms)
    }

    /// Updates the EMA-smoothed phase timings with a single frame's measurements (ms).
    pub(crate) fn record_sample(
        &mut self,
        sim_ms: f32,
        encode_3d_ms: f32,
        hud_ui_ms: f32,
        acquire_ms: f32,
        submit_present_ms: f32,
    ) {
        if !self.initialized {
            self.sim_ms = sim_ms;
            self.encode_3d_ms = encode_3d_ms;
            self.hud_ui_ms = hud_ui_ms;
            self.acquire_ms = acquire_ms;
            self.submit_present_ms = submit_present_ms;
            self.initialized = true;
            return;
        }
        let a = PHASE_EMA_ALPHA;
        let b = 1.0 - a;
        self.sim_ms = self.sim_ms * b + sim_ms * a;
        self.encode_3d_ms = self.encode_3d_ms * b + encode_3d_ms * a;
        self.hud_ui_ms = self.hud_ui_ms * b + hud_ui_ms * a;
        self.acquire_ms = self.acquire_ms * b + acquire_ms * a;
        self.submit_present_ms = self.submit_present_ms * b + submit_present_ms * a;
    }

    /// Returns a pure [`PlaytestFramePhasesMs`] snapshot for the F3 Playtest Debug Overlay.
    #[must_use]
    pub(crate) fn snapshot(&self) -> PlaytestFramePhasesMs {
        PlaytestFramePhasesMs {
            sim_ms: self.sim_ms,
            encode_3d_ms: self.encode_3d_ms,
            hud_ui_ms: self.hud_ui_ms,
            acquire_ms: self.acquire_ms,
            submit_present_ms: self.submit_present_ms,
        }
    }
}

/// Formats a [`wgpu::PresentMode`] into a compact ASCII label for the F3 Playtest HUD (`SH2-225`).
#[must_use]
pub(crate) fn present_mode_label(mode: wgpu::PresentMode) -> &'static str {
    match mode {
        wgpu::PresentMode::AutoVsync => "AutoVsync",
        wgpu::PresentMode::AutoNoVsync => "AutoNoVsync",
        wgpu::PresentMode::Fifo => "Fifo",
        wgpu::PresentMode::FifoRelaxed => "FifoRelaxed",
        wgpu::PresentMode::Immediate => "Immediate",
        wgpu::PresentMode::Mailbox => "Mailbox",
    }
}

/// Lazily-allocated compact GPU surface for the Playtest Debug Overlay (0 bytes VRAM when off).
///
/// Dimensions are derived directly from [`sh2_ui::measure_playtest_overlay`] and grown
/// monotonically so long telemetry rows never clip horizontally and shrinking lines do not
/// trigger per-frame GPU texture reallocations.
pub(crate) struct PlaytestOverlaySurface {
    pub width: u32,
    pub height: u32,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    /// Timestamp of the last CPU rasterization + GPU upload (`SH2-225` 10-15 Hz throttle).
    pub last_refresh: Option<Instant>,
}

impl PlaytestOverlaySurface {
    fn new(state: &AppState, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let rasterizer = TextRasterizer::new(width as usize, height as usize);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Playtest Debug Overlay Texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state
            .blitter
            .create_bind_group(&state.render_ctx.device, &view);
        Self {
            width,
            height,
            rasterizer,
            texture,
            bind_group,
            last_refresh: None,
        }
    }
}

/// Toggles the Playtest Debug Overlay (`F3` hotkey) and mirrors the state into `OptionsMenu` so
/// opening Pause -> Options immediately reflects the live toggle without spurious dirty flags.
pub(crate) fn toggle_playtest_overlay(state: &mut AppState) {
    let enabled = state.playtest_overlay.toggle();
    state
        .menu_ctrl
        .options_menu
        .original_config
        .debug
        .show_playtest_overlay = enabled;
    state
        .menu_ctrl
        .options_menu
        .original_config
        .debug
        .show_playtest_overlay = enabled;
    if !enabled {
        state.playtest_overlay_surface = None;
    }
    tracing::info!(
        "[Playtest Debug Overlay] {}",
        if enabled { "ENABLED" } else { "DISABLED" }
    );
}

/// Captures an exact live [`PlaytestOverlaySnapshot`] from `AppState` for the current frame.
pub(crate) fn build_playtest_snapshot(state: &AppState) -> PlaytestOverlaySnapshot {
    let (stage_id, stage_name) = if let Some((ref manifest, _)) = state.campaign_loaded_room {
        (Some(manifest.stage_id), manifest.stage_name.to_string())
    } else if state.sim_core.scenario.current_stage > 0 {
        let id = state.sim_core.scenario.current_stage;
        let name = stage_room_descriptor(id)
            .map(|d| d.stage_name.to_string())
            .unwrap_or_else(|| state.active_test_room.label().to_string());
        (Some(id), name)
    } else {
        (None, state.active_test_room.label().to_string())
    };

    let room_id = if !state.sim_core.scenario.current_room.is_empty() {
        state.sim_core.scenario.current_room.clone()
    } else if let Some((ref manifest, _)) = state.campaign_loaded_room {
        manifest.room_id.clone()
    } else {
        String::new()
    };

    let mut loaded_outdoor_tiles: Vec<String> = Vec::new();
    if let Some(area) = state.outdoor_tile_pool.active_area() {
        let prefix = area.prefix();
        let mut block_nos: Vec<u16> = state
            .outdoor_tile_pool
            .resident_tiles()
            .map(|(block_no, _)| block_no)
            .collect();
        block_nos.sort_unstable();
        loaded_outdoor_tiles.extend(block_nos.into_iter().map(|b| format!("{prefix}{b:02}")));
    }

    let p_pos = state.sim_core.scenario.player_position;
    let p_yaw_deg = state.sim_core.scenario.player_yaw.to_degrees();
    let floor_material = state.sim_core.active_floor_material;

    let cutscene_session = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input());
    let (camera_eye, camera_mode) = if let Some(session) = cutscene_session {
        (session.player.camera.eye, PlaytestCameraMode::Cutscene)
    } else {
        let eye = state.sim_core.active_camera_snapshot(1.0).eye;
        let mode = match state.sim_core.active_camera_mode() {
            GameplayCameraMode::ClassicPs2Rail => PlaytestCameraMode::Ps2Rail,
            GameplayCameraMode::OverTheShoulder => PlaytestCameraMode::OverTheShoulder {
                shoulder: state.sim_core.modern_camera.ots.shoulder_side.label(),
            },
            GameplayCameraMode::FirstPerson => PlaytestCameraMode::FirstPerson,
        };
        (eye, mode)
    };

    let mut playing_se: Vec<u32> = Vec::new();
    for slot in state.se_pool.slots_2d.iter().flatten() {
        if slot.se_id != 0 {
            playing_se.push(slot.se_id);
        }
    }
    for ch in state.se_pool.channels_3d.iter().flatten() {
        if ch.se_id != 0 {
            playing_se.push(ch.se_id);
        }
    }
    playing_se.sort_unstable();
    playing_se.dedup();

    let (player_hp, player_max_hp, player_life_state) = if state.active_test_room
        == sh2_ui::menu::TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some()
    {
        let life = match state.combat_arena.player.mode {
            sh2_core::combat::CombatMode::Dying => PlaytestPlayerLifeState::Dying,
            sh2_core::combat::CombatMode::Dead => PlaytestPlayerLifeState::Dead,
            _ if state.combat_arena.player.health <= 0.0 => PlaytestPlayerLifeState::Dead,
            _ => PlaytestPlayerLifeState::Alive,
        };
        (
            state.combat_arena.player.health,
            state.combat_arena.player.max_health,
            life,
        )
    } else {
        let life = if state.sim_core.scenario.health <= 0.0 {
            PlaytestPlayerLifeState::Dead
        } else {
            PlaytestPlayerLifeState::Alive
        };
        (
            state.sim_core.scenario.health,
            state.sim_core.scenario.max_health,
            life,
        )
    };

    PlaytestOverlaySnapshot {
        stage_id,
        stage_name,
        room_id,
        loaded_outdoor_tiles,
        player_pos_mm: [p_pos.x, p_pos.y, p_pos.z],
        player_yaw_deg: p_yaw_deg,
        floor_material,
        player_hp,
        player_max_hp,
        player_life_state,
        camera_eye_mm: [camera_eye.x, camera_eye.y, camera_eye.z],
        camera_mode,
        cam_slot_index: state.sim_core.camera.active_road_index,
        fcl_env_zone: state.active_fog_telemetry.fcl_env_zone,
        fog_near_mm: state.active_fog_telemetry.fog_near_mm,
        fog_far_mm: state.active_fog_telemetry.fog_far_mm,
        bgm_page: state.bgm_manager.current_page,
        bgm_track: state.bgm_manager.loaded_rel_path.map(str::to_string),
        playing_ambient_se_ids: playing_se,
        frame_time_ms: state.frame_pacer.ema_frame_time_ms,
        frame_phases_ms: state.frame_phase_telemetry.snapshot(),
        present_mode: present_mode_label(state.surface_config.present_mode).to_string(),
        active_dev_assists: state.dev_assists.active_badges(state.dev_console.enabled),
    }
}

/// Renders the compact Playtest Debug Overlay in the top-left corner if enabled; no-op when off.
///
/// Throttles CPU snapshot formatting, rasterization, and GPU texture uploads to ~12.5 Hz
/// (`PLAYTEST_HUD_REFRESH_INTERVAL`) while blitting the cached GPU texture every frame (`SH2-225`).
pub(crate) fn render_playtest_overlay_if_enabled(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    if !state.playtest_overlay.is_enabled() {
        return;
    }

    let now = Instant::now();
    let needs_refresh = match state.playtest_overlay_surface.as_ref() {
        None => true,
        Some(surf) => surf
            .last_refresh
            .is_none_or(|t| now.duration_since(t) >= PLAYTEST_HUD_REFRESH_INTERVAL),
    };

    if needs_refresh {
        let snapshot = build_playtest_snapshot(state);
        let lines = snapshot.format_lines();
        let (measured_w, measured_h) = sh2_ui::measure_playtest_overlay(&lines, 1);
        let req_w = (measured_w as u32).max(1);
        let req_h = (measured_h as u32).max(1);

        let needs_alloc = match state.playtest_overlay_surface.as_ref() {
            None => Some((req_w, req_h)),
            Some(existing) if existing.width < req_w || existing.height < req_h => {
                Some((existing.width.max(req_w), existing.height.max(req_h)))
            }
            Some(_) => None,
        };
        if let Some((new_w, new_h)) = needs_alloc {
            state.playtest_overlay_surface = Some(PlaytestOverlaySurface::new(state, new_w, new_h));
        }

        if let Some(ref mut surf) = state.playtest_overlay_surface {
            let canvas_w = surf.width;
            let canvas_h = surf.height;
            surf.rasterizer.clear();
            let _rect = sh2_ui::draw_playtest_overlay_at(&snapshot, 0, 0, 1, &mut surf.rasterizer);

            state.render_ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &surf.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &surf.rasterizer.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * canvas_w),
                    rows_per_image: Some(canvas_h),
                },
                wgpu::Extent3d {
                    width: canvas_w,
                    height: canvas_h,
                    depth_or_array_layers: 1,
                },
            );
            surf.last_refresh = Some(now);
        }
    }

    let Some(ref surf) = state.playtest_overlay_surface else {
        return;
    };
    let canvas_w = surf.width;
    let canvas_h = surf.height;

    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let ui_scale = if win_w >= 2560.0 { 1.5 } else { 1.0 };
    let vp_x = 12.0f32.min(win_w);
    let vp_y = 12.0f32.min(win_h);
    let vp_w = (canvas_w as f32 * ui_scale).min((win_w - vp_x).max(1.0));
    let vp_h = (canvas_h as f32 * ui_scale).min((win_h - vp_y).max(1.0));

    state.blitter.render_with_bind_group_in_viewport(
        encoder,
        &surf.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        (vp_x, vp_y, vp_w, vp_h),
    );
}

#[cfg(test)]
mod tests {
    use super::{present_mode_label, FramePhaseTelemetry, PHASE_EMA_ALPHA};

    #[test]
    fn frame_phase_telemetry_initializes_then_smooths_with_ema() {
        let mut tel = FramePhaseTelemetry::default();
        tel.record_sample(1.0, 2.0, 0.5, 3.0, 0.25);
        let first = tel.snapshot();
        assert!((first.sim_ms - 1.0).abs() < 1e-6);
        assert!((first.encode_3d_ms - 2.0).abs() < 1e-6);
        assert!((first.hud_ui_ms - 0.5).abs() < 1e-6);
        assert!((first.acquire_ms - 3.0).abs() < 1e-6);
        assert!((first.submit_present_ms - 0.25).abs() < 1e-6);

        tel.record_sample(11.0, 12.0, 10.5, 13.0, 10.25);
        let second = tel.snapshot();
        let expected_sim = 1.0 * (1.0 - PHASE_EMA_ALPHA) + 11.0 * PHASE_EMA_ALPHA;
        let expected_enc = 2.0 * (1.0 - PHASE_EMA_ALPHA) + 12.0 * PHASE_EMA_ALPHA;
        let expected_hud = 0.5 * (1.0 - PHASE_EMA_ALPHA) + 10.5 * PHASE_EMA_ALPHA;
        let expected_acq = 3.0 * (1.0 - PHASE_EMA_ALPHA) + 13.0 * PHASE_EMA_ALPHA;
        let expected_pres = 0.25 * (1.0 - PHASE_EMA_ALPHA) + 10.25 * PHASE_EMA_ALPHA;
        assert!((second.sim_ms - expected_sim).abs() < 1e-5);
        assert!((second.encode_3d_ms - expected_enc).abs() < 1e-5);
        assert!((second.hud_ui_ms - expected_hud).abs() < 1e-5);
        assert!((second.acquire_ms - expected_acq).abs() < 1e-5);
        assert!((second.submit_present_ms - expected_pres).abs() < 1e-5);
    }

    #[test]
    fn present_mode_label_covers_all_modes() {
        assert_eq!(
            present_mode_label(wgpu::PresentMode::AutoVsync),
            "AutoVsync"
        );
        assert_eq!(
            present_mode_label(wgpu::PresentMode::AutoNoVsync),
            "AutoNoVsync"
        );
        assert_eq!(present_mode_label(wgpu::PresentMode::Fifo), "Fifo");
        assert_eq!(
            present_mode_label(wgpu::PresentMode::FifoRelaxed),
            "FifoRelaxed"
        );
        assert_eq!(
            present_mode_label(wgpu::PresentMode::Immediate),
            "Immediate"
        );
        assert_eq!(present_mode_label(wgpu::PresentMode::Mailbox), "Mailbox");
    }
}
