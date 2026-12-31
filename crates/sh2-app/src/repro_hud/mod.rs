//! Thin `sh2-app` runtime integration for the `--repro <path>` batch playtest verification
//! queue (`SH2-378`).
//!
//! Boots directly into entry `[1/N]`, warps stage/room/player pose/camera mode/options on
//! `PageUp` / `PageDown` (or gamepad `LB+Select` / `RB+Select`), and renders a compact
//! top-center banner via `SurfaceBlitter` with zero VRAM allocated when `--repro` is inactive.

use glam::Vec3;
use winit::keyboard::KeyCode;

use sh2_core::scenario::ScenarioKind;
use sh2_core::GamepadSnapshot;
use sh2_debug::ReproQueue;
use sh2_ui::TextRasterizer;

use crate::cli::CliArgs;
use crate::state::AppState;

/// Horizontal padding (px) for the `native-upgrade` `--repro` debug banner HUD.
const PANEL_PAD_X: usize = 10;
/// Vertical padding (px) for the `native-upgrade` `--repro` debug banner HUD.
const PANEL_PAD_Y: usize = 6;
/// Line advance (px) for the `native-upgrade` `--repro` debug banner HUD.
const LINE_STEP_Y: usize = 12;
/// Maximum note characters per line for the `native-upgrade` `--repro` debug banner HUD.
const MAX_NOTE_CHARS: usize = 76;

const PANEL_BG_COLOR: [u8; 4] = [12, 14, 20, 224];
const PANEL_OUTER_BORDER: [u8; 4] = [0, 0, 0, 235];
const PANEL_INNER_BORDER: [u8; 4] = [235, 190, 95, 210];
const HEADER_COLOR: [u8; 4] = [252, 218, 92, 255];
const NOTE_COLOR: [u8; 4] = [242, 246, 252, 255];
const HINT_COLOR: [u8; 4] = [140, 220, 245, 255];

/// Lazily-allocated compact GPU surface for the `--repro` top-center banner (0 bytes VRAM when off).
pub(crate) struct ReproBannerSurface {
    width: u32,
    height: u32,
    rasterizer: TextRasterizer,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

impl ReproBannerSurface {
    fn new(state: &AppState, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let rasterizer = TextRasterizer::new(width as usize, height as usize);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Repro Queue Banner Texture"),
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
        }
    }
}

/// Runtime state for the `--repro <path>` batch verification queue.
#[derive(Default)]
pub(crate) struct ReproHudState {
    queue: Option<ReproQueue>,
    source_path: Option<std::path::PathBuf>,
    surface: Option<ReproBannerSurface>,
    dirty: bool,
}

impl ReproHudState {
    /// Returns `true` when a `--repro` verification queue is loaded and active.
    #[inline]
    #[must_use]
    pub(crate) fn is_active(&self) -> bool {
        self.queue.is_some()
    }

    /// Returns a compact read-only summary for the in-game QA Launcher (`SH2-383`).
    #[must_use]
    pub(crate) fn active_summary(&self) -> Option<sh2_debug::ReproActiveSummary> {
        let q = self.queue.as_ref()?;
        let cur = q.current();
        Some(sh2_debug::ReproActiveSummary {
            source_path: self
                .source_path
                .clone()
                .unwrap_or_else(|| cur.bundle_dir.clone()),
            current_index: q.current_index(),
            total_entries: q.len(),
            banner_line: q.banner_line(),
            current_note: cur.display_note().to_string(),
        })
    }

    /// Clears the active repro queue and releases its banner surface.
    pub(crate) fn clear(&mut self) {
        self.queue = None;
        self.source_path = None;
        self.surface = None;
        self.dirty = false;
    }

    /// Releases the cached GPU banner surface (e.g. on swapchain suspension); it will
    /// lazily reallocate on the next active frame.
    pub(crate) fn drop_surface(&mut self) {
        self.surface = None;
        self.dirty = true;
    }
}

/// Loads a `--repro` verification queue from `path` and warps immediately into entry `[1/N]`.
pub(crate) fn load_repro_queue_from_path(
    state: &mut AppState,
    path: &std::path::Path,
) -> Result<usize, String> {
    let queue = ReproQueue::load(path).map_err(|err| err.to_string())?;
    let count = queue.len();
    tracing::info!(
        "[Repro] Loaded {} report bundle(s) from '{}'",
        count,
        path.display()
    );
    state.repro_hud.queue = Some(queue);
    state.repro_hud.source_path = Some(path.to_path_buf());
    state.repro_hud.dirty = true;
    warp_to_current_repro_entry(state);
    Ok(count)
}

/// Loads `--repro <path>` during `bootstrap_app_state` and warps immediately into entry `[1/N]`.
///
/// Returns `true` if a repro queue was successfully loaded and applied.
pub(crate) fn apply_cli_repro_boot(state: &mut AppState, cli: &CliArgs) -> bool {
    let Some(ref repro_path) = cli.repro_path else {
        return false;
    };
    match load_repro_queue_from_path(state, std::path::Path::new(repro_path)) {
        Ok(_) => true,
        Err(err) => {
            tracing::error!(
                "[Repro] Failed to load --repro queue from '{}': {}",
                repro_path,
                err
            );
            false
        }
    }
}

/// Warps the live session to the currently selected [`sh2_debug::ReproEntry`].
pub(crate) fn warp_to_current_repro_entry(state: &mut AppState) {
    let Some((entry, banner)) = state
        .repro_hud
        .queue
        .as_ref()
        .map(|q| (q.current().clone(), q.banner_line()))
    else {
        return;
    };

    tracing::info!("[Repro] Warping to {}", banner);

    if let Some(cfg) = entry.options {
        let target_quality = cfg.video.texture_quality;
        state.menu_ctrl.options_menu.original_config = cfg.clone();
        state.menu_ctrl.options_menu.draft_config = cfg.clone();
        state.menu_ctrl.config_applied_pending = Some(cfg);
        crate::menu_events::apply_pending_engine_config(state);
        // `apply_pending_engine_config` queues an async texture reload that `warp_to_stage_raw`
        // (`start_session` -> `cancel_active_preserving_prewarm`) would discard before updating
        // `loaded_texture_quality` / `loaded_sh2ee_world_fixes`. Clear `active_map_source` so we
        // skip redundantly reloading the outgoing map, then synchronously commit the target tier.
        state.active_map_source = crate::state::ActiveMapSource::None;
        state.apply_texture_quality(target_quality);
    }

    let stage_id = entry.stage_id.unwrap_or(1).clamp(1, 58);
    let room_override = (!entry.room_id.trim().is_empty()).then(|| entry.room_id.clone());
    let pos = entry.player_pos_mm;
    let yaw_rad = entry.player_yaw_deg.to_radians();
    let scenario = if stage_id >= 53 {
        ScenarioKind::BornFromAWish
    } else {
        ScenarioKind::LetterFromSilentHeaven
    };

    crate::dev_console_hud::warp_to_stage_raw(
        state,
        stage_id,
        room_override,
        pos,
        yaw_rad,
        scenario,
    );

    if entry.active_cutscene.is_none() {
        if let Some(ref mut orch) = state.campaign_orchestrator {
            suppress_auto_stage_cutscenes(orch, stage_id);
        }
    }

    if let Some(shoulder) = entry.ots_shoulder {
        state.sim_core.modern_camera.ots.shoulder_side = shoulder;
    }
    state.sim_core.set_camera_mode(entry.camera_mode);
    state
        .sim_core
        .reset_cameras_to_player(Vec3::from_array(pos), yaw_rad);
    state.sync_cursor_grab_for_camera();
    state.repro_hud.dirty = true;
}

/// Steps the active `--repro` queue forward (`true`) or backward (`false`) and warps immediately.
pub(crate) fn step_repro_queue(state: &mut AppState, forward: bool) {
    if let Some(ref mut queue) = state.repro_hud.queue {
        if forward {
            queue.next();
        } else {
            queue.prev();
        }
    } else {
        return;
    }
    warp_to_current_repro_entry(state);
}

/// Returns `true` only during active gameplay when menus and Photo Mode are closed, so
/// `PageUp`/`PageDown` and gamepad `LB/RB+Select` never hijack menu navigation or Photo Mode.
#[inline]
#[must_use]
pub(crate) const fn should_accept_repro_input(
    in_game_active: bool,
    pause_menu_open: bool,
    ingame_menu_open: bool,
    photo_mode_active: bool,
) -> bool {
    in_game_active && !pause_menu_open && !ingame_menu_open && !photo_mode_active
}

/// Marks automatic stage-entry FMV/DramaDemo triggers for `stage_id` as already triggered
/// on `orch` so booting a gameplay repro bundle (`active_cutscene.is_none()`) on scripted
/// stages (e.g. Stage 2 `er01`) drops directly into `player_pos_mm` instead of launching
/// `toilet.bik` or an intro cutscene (`SH2-378`).
pub(crate) fn suppress_auto_stage_cutscenes(
    orch: &mut sh2_core::campaign::CampaignOrchestrator,
    stage_id: u16,
) {
    if stage_id == 2 {
        orch.triggered_demos
            .insert(u32::from(sh2_core::cutscene::CS_INTRO_BATHROOM_DEMO_NO));
    }
    for rule in sh2_core::campaign::AUTO_STAGE_DEMO_RULES {
        if rule.stage_id == stage_id {
            orch.triggered_demos.insert(rule.demo_no);
        }
    }
}

/// Handles `PageDown` (Next) and `PageUp` (Prev) during active gameplay when `--repro` is active.
///
/// Returns `true` if the key event was consumed. No-op (`false`) when `--repro` is inactive or
/// while menus or Photo Mode are open.
pub(crate) fn handle_repro_key_event(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if !state.repro_hud.is_active()
        || !pressed
        || repeat
        || !should_accept_repro_input(
            state.menu_ctrl.in_game_active,
            state.menu_ctrl.pause_menu.is_open,
            state.ingame_menus.is_any_open(),
            state.photo_mode.active,
        )
    {
        return false;
    }
    match key_code {
        KeyCode::PageDown => {
            step_repro_queue(state, true);
            true
        }
        KeyCode::PageUp => {
            step_repro_queue(state, false);
            true
        }
        _ => false,
    }
}

/// Handles gamepad `RB+Select` (Next) and `LB+Select` (Prev) when `--repro` is active.
///
/// Returns `true` if the combo was consumed so `Select` does not also open the Pause menu.
pub(crate) fn handle_repro_gamepad(state: &mut AppState, gp: &GamepadSnapshot) -> bool {
    if !state.repro_hud.is_active() || !gp.pause_pressed {
        return false;
    }
    if gp.strafe_right {
        step_repro_queue(state, true);
        return true;
    }
    if gp.strafe_left {
        step_repro_queue(state, false);
        return true;
    }
    false
}

/// Renders the compact top-center `--repro` banner overlay when active.
///
/// Allocates zero GPU memory and performs zero work when `--repro` was not passed.
pub(crate) fn render_repro_banner_if_active(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let Some(lines) = state
        .repro_hud
        .queue
        .as_ref()
        .map(|q| q.hud_banner_lines(MAX_NOTE_CHARS))
    else {
        return;
    };

    if state.repro_hud.dirty || state.repro_hud.surface.is_none() {
        let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
        let req_w = (max_chars * 8 + PANEL_PAD_X * 2 + 4).max(1) as u32;
        let req_h = ((lines.len() - 1) * LINE_STEP_Y + 8 + PANEL_PAD_Y * 2 + 4).max(1) as u32;

        let needs_alloc = match state.repro_hud.surface.as_ref() {
            None => true,
            Some(existing) => existing.width != req_w || existing.height != req_h,
        };
        if needs_alloc {
            state.repro_hud.surface = Some(ReproBannerSurface::new(state, req_w, req_h));
        }

        if let Some(ref mut surf) = state.repro_hud.surface {
            let w = surf.width as usize;
            let h = surf.height as usize;
            surf.rasterizer.clear();
            surf.rasterizer.fill_rect(0, 0, w, h, PANEL_BG_COLOR);
            surf.rasterizer
                .draw_rect_outline(0, 0, w, h, 1, PANEL_OUTER_BORDER);
            if w > 2 && h > 2 {
                surf.rasterizer
                    .draw_rect_outline(1, 1, w - 2, h - 2, 1, PANEL_INNER_BORDER);
            }

            let text_x = PANEL_PAD_X + 2;
            let mut cursor_y = PANEL_PAD_Y + 2;
            let colors = [HEADER_COLOR, NOTE_COLOR, HINT_COLOR];
            for (line, color) in lines.iter().zip(colors) {
                surf.rasterizer
                    .draw_text(line, text_x, cursor_y, 1, color, true);
                cursor_y += LINE_STEP_Y;
            }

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
                    bytes_per_row: Some(4 * surf.width),
                    rows_per_image: Some(surf.height),
                },
                wgpu::Extent3d {
                    width: surf.width,
                    height: surf.height,
                    depth_or_array_layers: 1,
                },
            );
            state.repro_hud.dirty = false;
        }
    }

    let Some(ref surf) = state.repro_hud.surface else {
        return;
    };
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let ui_scale = if win_w >= 2560.0 { 1.5 } else { 1.0 };
    let vp_w = (surf.width as f32 * ui_scale).min((win_w - 24.0).max(1.0));
    let vp_h = (surf.height as f32 * ui_scale).min((win_h - 24.0).max(1.0));
    let vp_x = ((win_w - vp_w) * 0.5).max(0.0);
    let vp_y = 12.0f32.min(win_h);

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
    use sh2_core::campaign::cutscene_handoff::evaluate_auto_stage_fmv;
    use sh2_core::campaign::{evaluate_auto_stage_demo, CampaignOrchestrator};
    use sh2_core::config::OutdoorStreamingMode;
    use sh2_core::events::EventFlags;

    use super::{should_accept_repro_input, suppress_auto_stage_cutscenes};

    #[test]
    fn repro_input_is_only_accepted_during_active_gameplay_outside_menus_and_photo_mode() {
        assert!(should_accept_repro_input(true, false, false, false));
        assert!(!should_accept_repro_input(false, false, false, false));
        assert!(!should_accept_repro_input(true, true, false, false));
        assert!(!should_accept_repro_input(true, false, true, false));
        assert!(!should_accept_repro_input(true, false, false, true));
    }

    #[test]
    fn suppress_auto_stage_cutscenes_prevents_stage2_intro_fmv_and_demo() {
        let mut orch = CampaignOrchestrator::from_saved_stage(
            2,
            Some("er01".to_string()),
            [0.0, 0.0, 0.0],
            0.0,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            true,
        );
        let flags = EventFlags::new();
        assert!(evaluate_auto_stage_fmv(2, &flags, &orch.triggered_demos).is_some());
        assert!(evaluate_auto_stage_demo(2, &flags, &orch.triggered_demos).is_some());

        suppress_auto_stage_cutscenes(&mut orch, 2);

        assert!(evaluate_auto_stage_fmv(2, &flags, &orch.triggered_demos).is_none());
        assert!(evaluate_auto_stage_demo(2, &flags, &orch.triggered_demos).is_none());
    }
}
