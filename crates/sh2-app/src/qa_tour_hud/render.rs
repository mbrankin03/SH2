//! Compact corner HUD banner renderer for active `--qa-tour` sessions (`SH2-379`, `SH2-451`).
//!
//! Allocates zero GPU memory and performs zero work when `AppState::qa_tour` is `None`.

use sh2_ui::TextRasterizer;

use crate::state::AppState;

use super::boss_status::compute_boss_tour_status_line;

/// Horizontal padding (px) for the `native-upgrade` `--qa-tour` corner HUD banner.
const BANNER_PAD_X: usize = 10;
/// Vertical padding (px) for the `native-upgrade` `--qa-tour` corner HUD banner.
const BANNER_PAD_Y: usize = 7;
/// Line spacing (px) for the `native-upgrade` `--qa-tour` corner HUD banner.
const LINE_GAP_Y: usize = 5;
/// Monospace bitmap glyph width (px) for the `native-upgrade` `--qa-tour` corner HUD banner.
const GLYPH_W: usize = 8;
/// Monospace bitmap glyph height (px) for the `native-upgrade` `--qa-tour` corner HUD banner.
const GLYPH_H: usize = 16;
const COLOR_BG: [u8; 4] = [10, 12, 16, 212];
const COLOR_BORDER: [u8; 4] = [195, 162, 88, 220];
const COLOR_HEADER: [u8; 4] = [245, 212, 122, 255];
const COLOR_DETAIL: [u8; 4] = [228, 228, 228, 255];
const COLOR_BOSS_STATUS: [u8; 4] = [148, 232, 178, 255];

/// Rasterizes the `--qa-tour` corner HUD banner into a CPU [`TextRasterizer`] buffer.
///
/// Shared between live GPU upload in [`render_qa_tour_hud_if_active`] and offscreen visual proof
/// tests (`SH2-451`).
#[must_use]
pub(crate) fn rasterize_qa_tour_banner(
    header: &str,
    detail: &str,
    boss_status: Option<&str>,
) -> TextRasterizer {
    let status_chars = boss_status.map_or(0, |s| s.chars().count());
    let max_chars = header
        .chars()
        .count()
        .max(detail.chars().count())
        .max(status_chars)
        .max(16);
    let line_count = if boss_status.is_some() { 3 } else { 2 };
    let target_w = (max_chars * GLYPH_W + BANNER_PAD_X * 2).min(1120);
    let target_h = GLYPH_H * line_count + LINE_GAP_Y * (line_count - 1) + BANNER_PAD_Y * 2;

    let mut rasterizer = TextRasterizer::new(target_w.max(1), target_h.max(1));
    rasterizer.clear();
    rasterizer.fill_rect(0, 0, target_w, target_h, COLOR_BG);
    rasterizer.draw_rect_outline(0, 0, target_w, target_h, 1, COLOR_BORDER);
    rasterizer.draw_text(header, BANNER_PAD_X, BANNER_PAD_Y, 1, COLOR_HEADER, true);
    rasterizer.draw_text(
        detail,
        BANNER_PAD_X,
        BANNER_PAD_Y + GLYPH_H + LINE_GAP_Y,
        1,
        COLOR_DETAIL,
        true,
    );
    if let Some(status) = boss_status {
        rasterizer.draw_text(
            status,
            BANNER_PAD_X,
            BANNER_PAD_Y + (GLYPH_H + LINE_GAP_Y) * 2,
            1,
            COLOR_BOSS_STATUS,
            true,
        );
    }
    rasterizer
}

/// Lazily-allocated compact GPU texture surface for the active QA Tour corner HUD banner.
pub(crate) struct QaTourSurface {
    pub width: u32,
    pub height: u32,
    pub stop_index: usize,
    pub boss_status_line: Option<String>,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
}

impl QaTourSurface {
    fn new(
        state: &AppState,
        rasterizer: TextRasterizer,
        stop_index: usize,
        boss_status_line: Option<String>,
    ) -> Self {
        let width = (rasterizer.width as u32).max(1);
        let height = (rasterizer.height as u32).max(1);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("QA Tour HUD Banner Texture"),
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
            stop_index,
            boss_status_line,
            rasterizer,
            texture,
            bind_group,
        }
    }
}

/// Renders the compact QA Tour corner HUD banner into `surface_view` when `--qa-tour` is active.
///
/// Rebuilds the cached texture only when `(stop_index, boss_status_line)` changes (at most 1 Hz
/// during PH / Twin PH countdowns, or immediately on HP change / phase transition / `[Insert]` / `[Home]`).
/// Allocates zero VRAM and performs zero work when `state.qa_tour.is_none()`.
pub(crate) fn render_qa_tour_hud_if_active(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let Some((stop_index, header, detail, boss_status_line)) =
        state.qa_tour.as_ref().map(|session| {
            let (h, d) = session.banner_lines();
            let status = compute_boss_tour_status_line(
                session,
                &state.sim_core.scenario,
                &state.combat_arena.ai,
            );
            (session.current_index, h, d, status)
        })
    else {
        return;
    };

    let needs_rebuild = state.qa_tour_surface.as_ref().is_none_or(|surf| {
        surf.stop_index != stop_index || surf.boss_status_line != boss_status_line
    });

    if needs_rebuild {
        let rasterizer = rasterize_qa_tour_banner(&header, &detail, boss_status_line.as_deref());
        let surf = QaTourSurface::new(state, rasterizer, stop_index, boss_status_line);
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
        state.qa_tour_surface = Some(surf);
    }

    let Some(ref surf) = state.qa_tour_surface else {
        return;
    };
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let ui_scale = if win_w >= 2560.0 { 1.5 } else { 1.0 };
    let vp_w = (surf.width as f32 * ui_scale).min((win_w - 24.0).max(1.0));
    let vp_h = (surf.height as f32 * ui_scale).min((win_h - 24.0).max(1.0));
    let vp_x = 12.0f32.min((win_w - vp_w).max(0.0));
    // Place at top-left by default; shift to bottom-left when Playtest Overlay occupies top-left.
    let vp_y = if state.playtest_overlay.enabled {
        (win_h - vp_h - 12.0).max(12.0)
    } else {
        12.0f32.min(win_h)
    };

    state.blitter.render_with_bind_group_in_viewport(
        encoder,
        &surf.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        (vp_x, vp_y, vp_w, vp_h),
    );
}
