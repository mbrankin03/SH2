//! CPU and GPU-strip renderers for Epilogue Mary's Letter Upward Scroll, Staff Credits Roll,
//! and UFO Ending Slideshow (`sh2-ui::credits`, `SH2-543`).
//!
//! # Ground Truth References
//! - `sh2pc.exe` `0x00482f60..0x004832e4`, `0x006388a0` (`16.5` px/s `MaryLetterScroll`),
//! - `sh2pc.exe` `EvProgUfoMado` (`0x00578c50`, 35-slide UFO ending `.tex` sequence).

#![forbid(unsafe_code)]

use sh2_core::endings::{
    visible_letter_entries_at, MaryLetterScrollEntry, StaffCreditsSection,
    CREDITS_BIK_DURATION_SECS, LETTER_SCROLL_ENTRY_GAP_PX, LETTER_SCROLL_INITIAL_Y_PX,
    LETTER_SCROLL_SPEED_PX_PER_SEC, LETTER_W1_MSG_E_ENTRIES, TEAM_SILENT_STAFF_SECTIONS,
};

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use crate::gpu_primitives::Ui2dQuad;

use super::{CreditsSequencePhase, EndingCreditsSequence};

/// Maximum `wgpu` texture tile height (px) for pre-rasterized scrolling credit strips
/// (non-binary GPU allocation; fits within Vulkan/D3D12/Metal minimum `maxTextureDimension2D >= 4096`).
pub const CREDITS_GPU_TILE_MAX_HEIGHT: usize = 4096;

/// One pre-rasterized horizontal strip tile (`height <= 4096` px) of a scrolling Credits sequence.
#[derive(Debug, Clone)]
pub struct CreditsStripTile {
    /// Top Y offset in virtual strip pixels (`strip_y = 0` is scroll origin).
    pub y_offset_px: usize,
    /// Tile width in pixels (matches target overlay width).
    pub width: usize,
    /// Tile height in pixels (`1..=CREDITS_GPU_TILE_MAX_HEIGHT`).
    pub height: usize,
    /// Straight-alpha sRGB RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

/// Complete pre-rasterized GPU strip of a `MaryLetterScroll` or `ScrollingStaffRoll` sequence.
#[derive(Debug, Clone)]
pub struct CreditsScrollStrip {
    /// Vertical strip bounds `(y_offset_px, height)` + RGBA8 pixel tiles.
    pub tiles: Vec<CreditsStripTile>,
}

impl EndingCreditsSequence {
    /// Returns `true` when the active credits phase renders zero 2D HUD overlay pixels
    /// (`Idle`, `InWaterBedside`, `EpilogueScene`, `Finished`), allowing `sh2-app` to skip
    /// clearing and uploading `menu_rasterizer` altogether (`SH2-543`).
    #[inline]
    #[must_use]
    pub const fn is_render_noop(&self) -> bool {
        matches!(
            self.phase,
            CreditsSequencePhase::Idle
                | CreditsSequencePhase::InWaterBedside { .. }
                | CreditsSequencePhase::EpilogueScene { .. }
                | CreditsSequencePhase::Finished
        )
    }

    /// Computes the current vertical strip scroll offset (`strip_y` at screen `y = 0`) for
    /// `PreludeFmv`, `MaryLetterScroll`, or `ScrollingStaffRoll`, or `None` for other phases.
    #[must_use]
    pub fn gpu_strip_scroll_top_y(&self, viewport_h: usize) -> Option<f32> {
        let vh = viewport_h.max(1) as f32;
        match self.phase {
            CreditsSequencePhase::PreludeFmv { elapsed_secs, .. }
            | CreditsSequencePhase::MaryLetterScroll { elapsed_secs, .. } => {
                let y_scale = vh / 512.0;
                let scroll_px = (elapsed_secs.max(0.0) * LETTER_SCROLL_SPEED_PX_PER_SEC) as i32;
                Some((scroll_px as f32) * y_scale)
            }
            CreditsSequencePhase::ScrollingStaffRoll { elapsed_secs } => {
                let progress = (elapsed_secs / CREDITS_BIK_DURATION_SECS).clamp(0.0, 1.0);
                let total_virtual_h =
                    (viewport_h + TEAM_SILENT_STAFF_SECTIONS.len() * 110 + 160) as f32;
                Some((progress * total_virtual_h) as isize as f32)
            }
            _ => None,
        }
    }

    /// Renders the upward-scrolling `.mes` letter stanzas, scrolling staff credits, or UFO slide
    /// into `rast` (CPU reference path).
    pub fn render(&self, rast: &mut TextRasterizer, font: &AtlasFont) {
        match &self.phase {
            CreditsSequencePhase::PreludeFmv { elapsed_secs, .. } => {
                render_letter_scroll(rast, font, LETTER_W1_MSG_E_ENTRIES, *elapsed_secs);
            }
            CreditsSequencePhase::MaryLetterScroll {
                entries,
                elapsed_secs,
                ..
            } => {
                render_letter_scroll(rast, font, entries, *elapsed_secs);
            }
            CreditsSequencePhase::ScrollingStaffRoll { elapsed_secs } => {
                render_scrolling_staff_sections(
                    rast,
                    font,
                    &TEAM_SILENT_STAFF_SECTIONS,
                    self.descriptor.music_theme.title(),
                    *elapsed_secs,
                );
            }
            CreditsSequencePhase::UfoSlideShow(player) => {
                // Blit the decoded retail UFO slide texture (`staff01..07.tex`, etc., `EvProgUfoMado` `0x00578c50`)
                // centered with 4:3 aspect preservation rather than rendering filename text.
                rast.fill_rect(0, 0, rast.width, rast.height, [0, 0, 0, 255]);
                let cur_path = player.current_texture_path();
                if let Some(slide) = self
                    .cached_ufo_slide
                    .as_ref()
                    .filter(|s| s.path == cur_path)
                {
                    // Keep UFO ending slides (`IsScaled == false`) uncropped inside the `4:3` core canvas.
                    let (_, _, target_wf, target_hf) = crate::layout::UiViewport::ps2_512x448(
                        rast.width as f32,
                        rast.height as f32,
                        crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
                    )
                    .rect();
                    let target_w = target_wf.round().max(1.0) as usize;
                    let target_h = target_hf.round().max(1.0) as usize;
                    let dst_x = rast.width.saturating_sub(target_w) / 2;
                    let dst_y = rast.height.saturating_sub(target_h) / 2;
                    rast.blit_rgba_scaled(
                        dst_x,
                        dst_y,
                        target_w,
                        target_h,
                        &slide.rgba,
                        slide.width,
                        slide.height,
                        1.0,
                    );
                }
            }
            CreditsSequencePhase::Idle
            | CreditsSequencePhase::InWaterBedside { .. }
            | CreditsSequencePhase::EpilogueScene { .. }
            | CreditsSequencePhase::Finished => {}
        }
    }
}

/// Computes the centered 4:3 GPU quad for a `UfoSlideShow` slide texture (`EvProgUfoMado`
/// `0x00578c50`, `SH2-543`).
#[must_use]
pub fn ufo_slide_gpu_quad(viewport: (usize, usize)) -> Ui2dQuad {
    let vw = viewport.0.max(1) as f32;
    let vh = viewport.1.max(1) as f32;
    let (_, _, target_wf, target_hf) = crate::layout::UiViewport::ps2_512x448(
        vw,
        vh,
        crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
    )
    .rect();
    let target_w = target_wf.round().max(1.0);
    let target_h = target_hf.round().max(1.0);
    let dst_x = ((viewport.0.saturating_sub(target_w as usize)) / 2) as f32;
    let dst_y = ((viewport.1.saturating_sub(target_h as usize)) / 2) as f32;
    Ui2dQuad::textured_alpha(
        [dst_x, dst_y, dst_x + target_w, dst_y + target_h],
        [0.0, 0.0, 1.0, 1.0],
        255,
    )
}

/// Computes visible `(tile_index, Ui2dQuad)` pairs for pre-rasterized strip tiles at
/// `scroll_top_y` (`strip_y` aligned with screen `y = 0`) inside a `(strip_width, viewport_h)`
/// viewport (`SH2-543`).
#[must_use]
pub fn credits_strip_visible_quads(
    tile_bounds: &[(usize, usize)],
    strip_width: usize,
    scroll_top_y: f32,
    viewport_h: usize,
) -> Vec<(usize, Ui2dQuad)> {
    let mut out = Vec::with_capacity(2);
    if strip_width == 0 || viewport_h == 0 {
        return out;
    }
    let view_top = scroll_top_y;
    let view_bot = scroll_top_y + viewport_h as f32;
    let w = strip_width as f32;

    for (idx, &(tile_y, tile_h)) in tile_bounds.iter().enumerate() {
        if tile_h == 0 {
            continue;
        }
        let t_top = tile_y as f32;
        let t_bot = (tile_y + tile_h) as f32;
        let vis_top = t_top.max(view_top);
        let vis_bot = t_bot.min(view_bot);
        if vis_bot <= vis_top {
            continue;
        }
        let v0 = ((vis_top - t_top) / tile_h as f32).clamp(0.0, 1.0);
        let v1 = ((vis_bot - t_top) / tile_h as f32).clamp(0.0, 1.0);
        let dst_y0 = vis_top - view_top;
        let dst_y1 = vis_bot - view_top;
        out.push((
            idx,
            Ui2dQuad::textured_alpha([0.0, dst_y0, w, dst_y1], [0.0, v0, 1.0, v1], 255),
        ));
    }
    out
}

/// Pre-rasterizes `entries` (`MaryLetterScroll` / `PreludeFmv`, `16.5` px/s at `0x006388a0`) into
/// `<= 4096` px tall GPU strip tiles (`SH2-543`).
#[must_use]
pub fn rasterize_letter_scroll_strip(
    width: usize,
    viewport_h: usize,
    font: &AtlasFont,
    entries: &[MaryLetterScrollEntry],
) -> CreditsScrollStrip {
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let y_scale = (viewport_h.max(1) as f32) / 512.0;
    let mut cursor_y = LETTER_SCROLL_INITIAL_Y_PX;
    for entry in entries {
        let start_y = cursor_y + i32::from(entry.f8_spacing_px);
        let base_y = (start_y as f32 * y_scale).round().max(0.0) as usize;
        for (line_idx, line) in entry.text.lines().enumerate() {
            lines.push((base_y + line_idx * 28, line));
        }
        cursor_y = start_y + entry.height_px() + LETTER_SCROLL_ENTRY_GAP_PX;
    }
    build_tiled_strip(width, &lines, |rast, y, text| {
        font.draw_line_centered(rast, text, (width / 2, y), 22, Sh2TextColor::White, true);
    })
}

/// Pre-rasterizes `ScrollingStaffRoll` sections + ending music title into `<= 4096` px tall GPU
/// strip tiles (`SH2-543`).
#[must_use]
pub fn rasterize_staff_roll_strip(
    width: usize,
    viewport_h: usize,
    font: &AtlasFont,
    sections: &[StaffCreditsSection],
    music_title: &str,
) -> CreditsScrollStrip {
    let mut items: Vec<(usize, &str, usize, Sh2TextColor)> = Vec::new();
    let mut cursor_y = viewport_h;
    for section in sections {
        items.push((cursor_y, section.role, 18, Sh2TextColor::AmberHeader));
        cursor_y += 28;
        for name in section.names {
            items.push((cursor_y, name, 22, Sh2TextColor::White));
            cursor_y += 28;
        }
        cursor_y += 28;
    }
    items.push((cursor_y, music_title, 18, Sh2TextColor::SilverUnselected));

    let line_refs: Vec<(usize, usize)> =
        items.iter().enumerate().map(|(i, it)| (it.0, i)).collect();
    build_tiled_strip(width, &line_refs, |rast, y, &idx| {
        let (_, text, px, col) = items[idx];
        font.draw_line_centered(rast, text, (width / 2, y), px, col, true);
    })
}

fn build_tiled_strip<T>(
    width: usize,
    lines: &[(usize, T)],
    mut draw_line: impl FnMut(&mut TextRasterizer, usize, &T),
) -> CreditsScrollStrip {
    if width == 0 || lines.is_empty() {
        return CreditsScrollStrip { tiles: Vec::new() };
    }
    let min_y = lines.iter().map(|(y, _)| *y).min().unwrap_or(0);
    let max_y = lines.iter().map(|(y, _)| *y).max().unwrap_or(min_y) + 32;
    let mut tiles = Vec::new();
    let mut tile_y = min_y;
    while tile_y < max_y {
        let tile_h = (max_y - tile_y).clamp(1, CREDITS_GPU_TILE_MAX_HEIGHT);
        let tile_end = tile_y + tile_h;
        let mut rast = TextRasterizer::new(width, tile_h);
        for (y, item) in lines {
            if *y + 32 > tile_y && *y < tile_end && *y >= tile_y {
                draw_line(&mut rast, *y - tile_y, item);
            }
        }
        tiles.push(CreditsStripTile {
            y_offset_px: tile_y,
            width,
            height: tile_h,
            rgba: rast.pixels,
        });
        tile_y = tile_end;
    }
    CreditsScrollStrip { tiles }
}

fn render_letter_scroll(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    entries: &'static [MaryLetterScrollEntry],
    elapsed_secs: f32,
) {
    let viewport_h = rast.height.max(1) as i32;
    let y_scale = (rast.height as f32) / 512.0;
    for (virtual_y, entry) in visible_letter_entries_at(entries, elapsed_secs, 512) {
        let base_y = (virtual_y as f32 * y_scale).round() as isize;
        for (line_idx, line) in entry.text.lines().enumerate() {
            let y = base_y + (line_idx as isize) * 28;
            if y >= 0 && (y as usize) + 22 <= rast.height && (virtual_y < viewport_h + 64) {
                font.draw_line_centered(
                    rast,
                    line,
                    (rast.width / 2, y as usize),
                    22,
                    Sh2TextColor::White,
                    true,
                );
            }
        }
    }
}

fn render_scrolling_staff_sections(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    sections: &[StaffCreditsSection],
    music_title: &str,
    elapsed_secs: f32,
) {
    let progress = (elapsed_secs / CREDITS_BIK_DURATION_SECS).clamp(0.0, 1.0);
    let total_virtual_h = (rast.height + sections.len() * 110 + 160) as f32;
    let scroll_px = (progress * total_virtual_h) as isize;
    let center_x = rast.width / 2;

    let mut cursor_y = rast.height as isize - scroll_px;
    for section in sections {
        if cursor_y >= 0 && (cursor_y as usize) + 20 <= rast.height {
            font.draw_line_centered(
                rast,
                section.role,
                (center_x, cursor_y as usize),
                18,
                Sh2TextColor::AmberHeader,
                true,
            );
        }
        cursor_y += 28;
        for name in section.names {
            if cursor_y >= 0 && (cursor_y as usize) + 22 <= rast.height {
                font.draw_line_centered(
                    rast,
                    name,
                    (center_x, cursor_y as usize),
                    22,
                    Sh2TextColor::White,
                    true,
                );
            }
            cursor_y += 28;
        }
        cursor_y += 28;
    }

    if cursor_y >= 0 && (cursor_y as usize) + 20 <= rast.height {
        font.draw_line_centered(
            rast,
            music_title,
            (center_x, cursor_y as usize),
            18,
            Sh2TextColor::SilverUnselected,
            true,
        );
    }
}
