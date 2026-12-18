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

const PANEL_PAD_X: usize = 10;
const PANEL_PAD_Y: usize = 6;
const LINE_STEP_Y: usize = 12;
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

    /// Releases the cached GPU banner surface (e.g. on swapchain suspension); it will
    /// lazily reallocate on the next active frame.
    pub(crate) fn drop_surface(&mut self) {
        self.surface = None;
        self.dirty = true;
    }
}

/// Loads `--repro <path>` during `bootstrap_app_state` and warps immediately into entry `[1/N]`.
///
/// Returns `true` if a repro queue was successfully loaded and applied.
pub(crate) fn apply_cli_repro_boot(state: &mut AppState, cli: &CliArgs) -> bool {
    let Some(ref repro_path) = cli.repro_path else {
        return false;
    };
    match ReproQueue::load(repro_path) {
        Ok(queue) => {
            tracing::info!(
                "[Repro] Loaded {} report bundle(s) from '{}'",
                queue.len(),
                repro_path
            );
            state.repro_hud.queue = Some(queue);
            state.repro_hud.dirty = true;
            warp_to_current_repro_entry(state);
            true
        }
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
        state.menu_ctrl.options_menu.original_config = cfg.clone();
        state.menu_ctrl.options_menu.draft_config = cfg.clone();
        state.menu_ctrl.config_applied_pending = Some(cfg);
        crate::menu_events::apply_pending_engine_config(state);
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

/// Handles `PageDown` (Next) and `PageUp` (Prev) when `--repro` is active.
///
/// Returns `true` if the key event was consumed. No-op (`false`) when `--repro` is inactive.
pub(crate) fn handle_repro_key_event(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if !state.repro_hud.is_active() || !pressed || repeat {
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
                wgpu::ImageCopyTexture {
                    texture: &surf.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &surf.rasterizer.pixels,
                wgpu::ImageDataLayout {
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
