//! Pure CPU rasterizer for the in-engine Playtest Bug Reporter modal & confirmation toast (`SH2-43`).
//!
//! Matches the dark, crisp aesthetic of [`crate::dev_console`] and [`crate::playtest_overlay`]
//! with zero `wgpu` or `winit` dependencies (`AGENTS.md` §1).

mod hit_test;
#[cfg(test)]
mod tests;

pub use hit_test::{
    hit_test_bug_reporter_modal, modal_viewport_rect, window_to_modal_coords, BugReporterHitTarget,
};

use sh2_debug::{BugReportCategory, BugReporterModalState, BUG_REPORT_MAX_NOTE_LEN};

use crate::font::TextRasterizer;

/// Logical pixel width of the Playtest Bug Reporter modal surface (native-upgrade dev overlay).
pub const BUG_REPORTER_WIDTH: usize = 760;

/// Logical pixel height of the Playtest Bug Reporter modal surface (native-upgrade dev overlay).
pub const BUG_REPORTER_HEIGHT: usize = 308;

/// Logical pixel width of the transient post-save toast banner (native-upgrade dev overlay).
pub const BUG_TOAST_WIDTH: usize = 560;

/// Logical pixel height of the transient post-save toast banner (native-upgrade dev overlay).
pub const BUG_TOAST_HEIGHT: usize = 36;

// Shared modal layout metrics (native-upgrade dev overlay, used by both render and hit_test).
const HEADER_H: usize = 32;
const INFO_Y: usize = HEADER_H + 10;
const INFO_H: usize = 98;
const THUMB_INNER_W: usize = 160;
const THUMB_INNER_H: usize = 90;
pub(super) const CAT_ROW_Y: usize = INFO_Y + INFO_H + 10;
pub(super) const CAT_ROW_H: usize = 20;
pub(super) const CAT_PILL_START_X: usize = 142;
pub(super) const NOTE_BOX_X: usize = 12;
pub(super) const NOTE_BOX_Y: usize = CAT_ROW_Y + 30;
pub(super) const NOTE_BOX_H: usize = 74;
pub(super) const NOTE_TEXT_X: usize = 36; // `20` prompt left + `16` for `"> "` prefix
pub(super) const NOTE_TEXT_Y: usize = NOTE_BOX_Y + 26;
pub(super) const NOTE_CHAR_W: usize = 8;
pub(super) const NOTE_LINE_H: usize = 14;
pub(super) const NOTE_MAX_COLS: usize = 84;
pub(super) const NOTE_MAX_ROWS: usize = 3;

const BG_COLOR: [u8; 4] = [11, 14, 20, 238];
const PANEL_INNER_BG: [u8; 4] = [16, 21, 30, 242];
const OUTER_BORDER: [u8; 4] = [0, 0, 0, 245];
const INNER_BORDER: [u8; 4] = [155, 180, 205, 205];
const HEADER_BG: [u8; 4] = [24, 34, 50, 248];
const INPUT_BG: [u8; 4] = [7, 10, 15, 248];
const PILL_ACTIVE_BG: [u8; 4] = [44, 82, 120, 240];
const PILL_IDLE_BG: [u8; 4] = [20, 26, 36, 210];
const TOAST_BG: [u8; 4] = [14, 32, 22, 235];
const TOAST_BORDER: [u8; 4] = [112, 224, 140, 225];

const TEXT_WHITE: [u8; 4] = [242, 246, 252, 255];
const TEXT_MUTED: [u8; 4] = [164, 178, 196, 255];
const TEXT_ACCENT: [u8; 4] = [255, 214, 102, 255];
const TEXT_CYAN: [u8; 4] = [120, 224, 240, 255];
const TEXT_GREEN: [u8; 4] = [126, 232, 148, 255];

/// Renders the interactive Playtest Bug Reporter modal into `rasterizer` (expected size
/// `BUG_REPORTER_WIDTH` x `BUG_REPORTER_HEIGHT`) without a screenshot thumbnail.
pub fn draw_bug_reporter_modal(state: &BugReporterModalState, rasterizer: &mut TextRasterizer) {
    draw_bug_reporter_modal_with_thumbnail(state, None, rasterizer);
}

/// Renders the interactive Playtest Bug Reporter modal into `rasterizer` (expected size
/// `BUG_REPORTER_WIDTH` x `BUG_REPORTER_HEIGHT`), optionally blitting a downsampled preview of
/// the captured RGBA8 screenshot (`(rgba_bytes, width, height)`) into the top-right preview box.
pub fn draw_bug_reporter_modal_with_thumbnail(
    state: &BugReporterModalState,
    thumbnail: Option<(&[u8], u32, u32)>,
    rasterizer: &mut TextRasterizer,
) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    if w < 320 || h < 220 {
        return;
    }

    rasterizer.clear();
    fill_rect(rasterizer, 0, 0, w, h, BG_COLOR);
    stroke_rect(rasterizer, 0, 0, w, h, OUTER_BORDER);
    stroke_rect(rasterizer, 1, 1, w - 2, h - 2, INNER_BORDER);

    // Header bar
    fill_rect(rasterizer, 2, 2, w - 4, HEADER_H, HEADER_BG);
    draw_shadow_text(
        rasterizer,
        14,
        12,
        "SILENT HILL 2 // PLAYTEST BUG REPORTER [F10]",
        TEXT_ACCENT,
    );
    let session_badge = format!("SESSION #{}", state.session_report_count + 1);
    draw_shadow_text(
        rasterizer,
        w.saturating_sub(session_badge.len() * NOTE_CHAR_W + 16),
        12,
        &session_badge,
        TEXT_CYAN,
    );

    // Telemetry summary (left) + Screenshot thumbnail preview (right)
    let thumb_box_w = THUMB_INNER_W + 4;
    let thumb_box_x = w.saturating_sub(thumb_box_w + 12);
    let info_w = thumb_box_x.saturating_sub(20);
    draw_telemetry_panel(state, info_w, rasterizer);
    draw_thumbnail_panel(thumbnail, thumb_box_x, thumb_box_w, rasterizer);

    // Category pill strip
    draw_shadow_text(rasterizer, 14, CAT_ROW_Y + 5, "CATEGORY [TAB]:", TEXT_MUTED);
    let mut px = CAT_PILL_START_X;
    for cat in BugReportCategory::PLAYTEST_CYCLE {
        let label = cat.label();
        let pill_w = label.len() * NOTE_CHAR_W + 12;
        if px + pill_w > w - 14 {
            break;
        }
        let active = cat == state.category;
        fill_rect(
            rasterizer,
            px,
            CAT_ROW_Y,
            pill_w,
            CAT_ROW_H,
            if active { PILL_ACTIVE_BG } else { PILL_IDLE_BG },
        );
        stroke_rect(
            rasterizer,
            px,
            CAT_ROW_Y,
            pill_w,
            CAT_ROW_H,
            if active {
                TEXT_ACCENT
            } else {
                [56, 70, 88, 175]
            },
        );
        draw_shadow_text(
            rasterizer,
            px + 6,
            CAT_ROW_Y + 6,
            label,
            if active { TEXT_ACCENT } else { TEXT_MUTED },
        );
        px += pill_w + 5;
    }

    // Note input box with exact caret indicator (supports mouse click & arrow keys)
    fill_rect(
        rasterizer,
        NOTE_BOX_X,
        NOTE_BOX_Y,
        w - 24,
        NOTE_BOX_H,
        INPUT_BG,
    );
    stroke_rect(
        rasterizer,
        NOTE_BOX_X,
        NOTE_BOX_Y,
        w - 24,
        NOTE_BOX_H,
        INNER_BORDER,
    );

    let counter = format!("{}/{}", state.note_buffer.len(), BUG_REPORT_MAX_NOTE_LEN);
    draw_shadow_text(
        rasterizer,
        20,
        NOTE_BOX_Y + 8,
        "NOTE (click or use arrows to move cursor):",
        TEXT_MUTED,
    );
    draw_shadow_text(
        rasterizer,
        w.saturating_sub(counter.len() * NOTE_CHAR_W + 20),
        NOTE_BOX_Y + 8,
        &counter,
        TEXT_MUTED,
    );
    draw_shadow_text(rasterizer, 20, NOTE_TEXT_Y, ">", TEXT_ACCENT);

    let bytes = state.note_buffer.as_bytes();
    for row in 0..NOTE_MAX_ROWS {
        let start = row * NOTE_MAX_COLS;
        if start >= bytes.len() {
            break;
        }
        let end = (start + NOTE_MAX_COLS).min(bytes.len());
        if let Ok(line) = std::str::from_utf8(&bytes[start..end]) {
            draw_shadow_text(
                rasterizer,
                NOTE_TEXT_X,
                NOTE_TEXT_Y + row * NOTE_LINE_H,
                line,
                TEXT_WHITE,
            );
        }
    }

    // Draw vertical insertion caret at exact `state.cursor_pos`
    let caret_idx = state.cursor_pos.min(state.note_buffer.len());
    let mut caret_row = caret_idx / NOTE_MAX_COLS;
    let mut caret_col = caret_idx % NOTE_MAX_COLS;
    if caret_row >= NOTE_MAX_ROWS {
        caret_row = NOTE_MAX_ROWS - 1;
        caret_col = NOTE_MAX_COLS;
    }
    let caret_x = NOTE_TEXT_X + caret_col * NOTE_CHAR_W;
    let caret_y = NOTE_TEXT_Y + caret_row * NOTE_LINE_H;
    fill_rect(
        rasterizer,
        caret_x,
        caret_y.saturating_sub(1),
        2,
        11,
        TEXT_ACCENT,
    );

    // Footer controls
    let footer_y = h.saturating_sub(30);
    fill_rect(rasterizer, 2, footer_y, w - 4, 28, HEADER_BG);
    draw_shadow_text(
        rasterizer,
        14,
        footer_y + 10,
        "[ENTER] Save Bundle to reports/   [TAB/Click] Category   [ESC] Cancel",
        TEXT_CYAN,
    );
}

fn draw_telemetry_panel(
    state: &BugReporterModalState,
    info_w: usize,
    rasterizer: &mut TextRasterizer,
) {
    fill_rect(rasterizer, 12, INFO_Y, info_w, INFO_H, PANEL_INNER_BG);
    stroke_rect(rasterizer, 12, INFO_Y, info_w, INFO_H, [64, 82, 104, 190]);

    let max_chars = info_w.saturating_sub(16) / NOTE_CHAR_W;
    let Some(ref t) = state.telemetry_preview else {
        draw_shadow_text(
            rasterizer,
            20,
            INFO_Y + 12,
            "Location: (telemetry unavailable)",
            TEXT_MUTED,
        );
        return;
    };

    let stage_line = match t.stage_id {
        Some(id) => format!("Stage: STG {id} {} ({})", t.stage_name, t.room_id),
        None if !t.room_id.is_empty() => format!("Room:  {} ({})", t.stage_name, t.room_id),
        None => format!("Mode:  {}", t.active_test_room),
    };
    let pos_line = format!(
        "Pos:   XYZ({:.0}, {:.0}, {:.0}) | Yaw {:.0}deg",
        t.player_pos_mm[0], t.player_pos_mm[1], t.player_pos_mm[2], t.player_yaw_deg
    );
    let cam_line = format!(
        "Cam:   {} ({}) | {:.0} FPS",
        t.camera_mode,
        t.camera_cam_slot
            .map_or_else(|| "-".to_string(), |s| format!("#{s}")),
        t.fps
    );
    let fog_line = format!(
        "Fog:   zone={:?} near={:.0}mm far={:.0}mm",
        t.fcl_env_zone, t.fog_near_mm, t.fog_far_mm
    );
    let shot_txt = match state.screenshot_dimensions {
        Some((sw, sh)) => format!("Shot:  JPG {sw}x{sh} captured"),
        None if state.pending_screenshot => "Shot:  Capturing frame...".to_string(),
        None => "Shot:  Unavailable".to_string(),
    };

    draw_shadow_text(
        rasterizer,
        20,
        INFO_Y + 8,
        &truncate_ascii(&stage_line, max_chars),
        TEXT_WHITE,
    );
    draw_shadow_text(
        rasterizer,
        20,
        INFO_Y + 26,
        &truncate_ascii(&pos_line, max_chars),
        TEXT_WHITE,
    );
    draw_shadow_text(
        rasterizer,
        20,
        INFO_Y + 44,
        &truncate_ascii(&cam_line, max_chars),
        TEXT_CYAN,
    );
    draw_shadow_text(
        rasterizer,
        20,
        INFO_Y + 62,
        &truncate_ascii(&fog_line, max_chars),
        TEXT_MUTED,
    );
    draw_shadow_text(
        rasterizer,
        20,
        INFO_Y + 80,
        &truncate_ascii(&shot_txt, max_chars),
        TEXT_GREEN,
    );
}

fn draw_thumbnail_panel(
    thumbnail: Option<(&[u8], u32, u32)>,
    thumb_box_x: usize,
    thumb_box_w: usize,
    rasterizer: &mut TextRasterizer,
) {
    fill_rect(
        rasterizer,
        thumb_box_x,
        INFO_Y,
        thumb_box_w,
        INFO_H,
        INPUT_BG,
    );
    stroke_rect(
        rasterizer,
        thumb_box_x,
        INFO_Y,
        thumb_box_w,
        INFO_H,
        INNER_BORDER,
    );
    let inner_x = thumb_box_x + 2;
    let inner_y = INFO_Y + (INFO_H.saturating_sub(THUMB_INNER_H)) / 2;
    if let Some((rgba, src_w, src_h)) = thumbnail {
        blit_thumbnail_letterboxed(
            rasterizer,
            rgba,
            src_w,
            src_h,
            inner_x,
            inner_y,
            THUMB_INNER_W,
            THUMB_INNER_H,
        );
    } else {
        draw_shadow_text(
            rasterizer,
            thumb_box_x + 42,
            INFO_Y + INFO_H / 2 - 4,
            "NO PREVIEW",
            TEXT_MUTED,
        );
    }
}

/// Renders a compact post-save confirmation toast banner into `rasterizer` (expected size
/// `BUG_TOAST_WIDTH` x `BUG_TOAST_HEIGHT`).
pub fn draw_bug_reporter_toast(message: &str, rasterizer: &mut TextRasterizer) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    if w < 120 || h < 20 {
        return;
    }

    rasterizer.clear();
    fill_rect(rasterizer, 0, 0, w, h, TOAST_BG);
    stroke_rect(rasterizer, 0, 0, w, h, OUTER_BORDER);
    stroke_rect(rasterizer, 1, 1, w - 2, h - 2, TOAST_BORDER);

    let max_chars = (w.saturating_sub(24)) / NOTE_CHAR_W;
    let text = truncate_ascii(message, max_chars);
    draw_shadow_text(rasterizer, 12, (h.saturating_sub(8)) / 2, &text, TEXT_GREEN);
}

fn truncate_ascii(text: &str, max_chars: usize) -> String {
    if text.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut s: String = text.chars().take(max_chars - 3).collect();
    s.push_str("...");
    s
}

fn draw_shadow_text(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    text: &str,
    color: [u8; 4],
) {
    rasterizer.draw_text(text, x, y, 1, color, true);
}

fn fill_rect(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    rgba: [u8; 4],
) {
    let x_end = (x + w).min(rasterizer.width);
    let y_end = (y + h).min(rasterizer.height);
    for py in y..y_end {
        for px in x..x_end {
            let idx = (py * rasterizer.width + px) * 4;
            rasterizer.pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
}

fn stroke_rect(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    rgba: [u8; 4],
) {
    if w == 0 || h == 0 {
        return;
    }
    fill_rect(rasterizer, x, y, w, 1, rgba);
    fill_rect(rasterizer, x, y + h - 1, w, 1, rgba);
    fill_rect(rasterizer, x, y, 1, h, rgba);
    fill_rect(rasterizer, x + w - 1, y, 1, h, rgba);
}

#[allow(clippy::too_many_arguments)]
fn blit_thumbnail_letterboxed(
    rasterizer: &mut TextRasterizer,
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_x: usize,
    dst_y: usize,
    dst_w: usize,
    dst_h: usize,
) {
    let sw = src_w as usize;
    let sh = src_h as usize;
    if sw == 0 || sh == 0 || dst_w == 0 || dst_h == 0 || src_rgba.len() < sw * sh * 4 {
        return;
    }

    let scale = (dst_w as f32 / sw as f32).min(dst_h as f32 / sh as f32);
    let fit_w = ((sw as f32 * scale).round() as usize).clamp(1, dst_w);
    let fit_h = ((sh as f32 * scale).round() as usize).clamp(1, dst_h);
    let ox = dst_x + (dst_w - fit_w) / 2;
    let oy = dst_y + (dst_h - fit_h) / 2;

    for py in 0..fit_h {
        let sy = ((py * sh + sh / 2) / fit_h).min(sh - 1);
        let out_y = oy + py;
        if out_y >= rasterizer.height {
            break;
        }
        for px in 0..fit_w {
            let sx = ((px * sw + sw / 2) / fit_w).min(sw - 1);
            let out_x = ox + px;
            if out_x >= rasterizer.width {
                break;
            }
            let src_idx = (sy * sw + sx) * 4;
            let dst_idx = (out_y * rasterizer.width + out_x) * 4;
            rasterizer.pixels[dst_idx] = src_rgba[src_idx];
            rasterizer.pixels[dst_idx + 1] = src_rgba[src_idx + 1];
            rasterizer.pixels[dst_idx + 2] = src_rgba[src_idx + 2];
            rasterizer.pixels[dst_idx + 3] = 255;
        }
    }
}
