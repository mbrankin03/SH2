//! Thin `sh2-app` runtime wiring for the Togglable 1:1 PS2 Ending Tracker HUD (`SH2-74`).
//!
//! Builds a live [`EndingPredictionBreakdown`] from `AppState::sim_core.scenario`, manages a lazy
//! compact GPU texture surface (zero VRAM allocated while [`EndingTrackerMode::Off`]), and blits
//! the top-right HUD overlay via `SurfaceBlitter` without touching vanilla PS2 presentation.

use std::time::{Duration, Instant};

use sh2_core::config::EndingTrackerMode;
use sh2_core::endings::build_ending_breakdown;
use sh2_ui::{draw_ending_tracker_at, measure_ending_tracker, TextRasterizer};

use crate::state::AppState;

/// Minimum interval between Ending Tracker CPU re-rasterization + GPU texture uploads (`100 ms` = 10 Hz).
const ENDING_TRACKER_REFRESH_INTERVAL: Duration = Duration::from_millis(100);

/// Lazily-allocated compact GPU surface for the Ending Tracker HUD (0 bytes VRAM when `Off`).
pub(crate) struct EndingTrackerSurface {
    pub width: u32,
    pub height: u32,
    pub mode: EndingTrackerMode,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub last_refresh: Option<Instant>,
}

impl EndingTrackerSurface {
    fn new(state: &AppState, width: u32, height: u32, mode: EndingTrackerMode) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let rasterizer = TextRasterizer::new(width as usize, height as usize);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Ending Tracker HUD Texture"),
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
            mode,
            rasterizer,
            texture,
            bind_group,
            last_refresh: None,
        }
    }
}

/// Cycles the Ending Tracker HUD mode (`F5` hotkey: `Off -> Minimal -> Detailed -> Off`) and
/// mirrors the live state into `OptionsMenu` so Options → Debug stays in sync.
pub(crate) fn cycle_ending_tracker_mode(state: &mut AppState) {
    let next = state.ending_tracker_mode.next();
    state.ending_tracker_mode = next;
    state
        .menu_ctrl
        .options_menu
        .original_config
        .debug
        .ending_tracker_mode = next;
    state
        .menu_ctrl
        .options_menu
        .draft_config
        .debug
        .ending_tracker_mode = next;
    if next == EndingTrackerMode::Off {
        state.ending_tracker_surface = None;
    } else if let Some(ref mut surf) = state.ending_tracker_surface {
        // Force immediate re-rasterization on mode switch (`Minimal <-> Detailed`).
        surf.last_refresh = None;
    }
    tracing::info!("[Ending Tracker HUD] Mode = {:?}", next);
}

/// Renders the Ending Tracker HUD into `surface_view` at the top-right corner when enabled.
/// Allocates zero GPU memory and performs zero work while [`EndingTrackerMode::Off`].
pub(crate) fn render_ending_tracker_if_enabled(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let mode = state.ending_tracker_mode;
    if mode == EndingTrackerMode::Off {
        return;
    }

    let now = Instant::now();
    let needs_refresh = state.ending_tracker_surface.as_ref().is_none_or(|surf| {
        surf.mode != mode
            || surf
                .last_refresh
                .is_none_or(|t| now.saturating_duration_since(t) >= ENDING_TRACKER_REFRESH_INTERVAL)
    });

    if needs_refresh {
        let owned_ids: Vec<u8> = state
            .sim_core
            .scenario
            .inventory_mgr
            .owned_items()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let breakdown = build_ending_breakdown(
            &state.sim_core.scenario.ending_tracker,
            &state.sim_core.scenario.playing_info,
            &state.sim_core.scenario.flags,
            &owned_ids,
        );
        let (req_w, req_h) = measure_ending_tracker(&breakdown, mode, 1);
        if req_w == 0 || req_h == 0 {
            return;
        }
        let target_w = req_w as u32;
        let target_h = req_h as u32;

        let recreate = state.ending_tracker_surface.as_ref().is_none_or(|surf| {
            surf.width != target_w || surf.height != target_h || surf.mode != mode
        });
        if recreate {
            state.ending_tracker_surface =
                Some(EndingTrackerSurface::new(state, target_w, target_h, mode));
        }

        if let Some(ref mut surf) = state.ending_tracker_surface {
            surf.rasterizer.clear();
            draw_ending_tracker_at(&breakdown, mode, 0, 0, 1, &mut surf.rasterizer);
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
                    bytes_per_row: Some(surf.width * 4),
                    rows_per_image: Some(surf.height),
                },
                wgpu::Extent3d {
                    width: surf.width,
                    height: surf.height,
                    depth_or_array_layers: 1,
                },
            );
            surf.last_refresh = Some(now);
        }
    }

    let Some(ref surf) = state.ending_tracker_surface else {
        return;
    };
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let ui_scale = if win_w >= 2560.0 { 1.5 } else { 1.0 };
    let vp_w = (surf.width as f32 * ui_scale).min((win_w - 12.0).max(1.0));
    let vp_h = (surf.height as f32 * ui_scale).min((win_h - 12.0).max(1.0));
    let vp_x = (win_w - vp_w - 12.0).max(0.0);
    let vp_y = 12.0f32.min(win_h);

    state.blitter.render_with_bind_group_in_viewport(
        encoder,
        &surf.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        (vp_x, vp_y, vp_w, vp_h),
    );
}
