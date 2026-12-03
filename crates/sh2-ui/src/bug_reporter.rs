//! Pure CPU rasterizer for the in-engine Playtest Bug Reporter modal & confirmation toast (`SH2-43`).
//!
//! Matches the dark, crisp aesthetic of [`crate::dev_console`] and [`crate::playtest_overlay`]
//! with zero `wgpu` or `winit` dependencies (`AGENTS.md` §1).

use sh2_debug::{BugReportCategory, BugReporterModalState, BUG_REPORT_MAX_NOTE_LEN};

use crate::font::TextRasterizer;

/// Logical pixel width of the Playtest Bug Reporter modal surface (native-upgrade dev overlay).
pub const BUG_REPORTER_WIDTH: usize = 760;

/// Logical pixel height of the Playtest Bug Reporter modal surface (native-upgrade dev overlay).
pub const BUG_REPORTER_HEIGHT: usize = 308;

/// Inner width of the 16:9 screenshot thumbnail preview box (native-upgrade dev overlay).
const THUMB_INNER_W: usize = 160;

/// Inner height of the 16:9 screenshot thumbnail preview box (native-upgrade dev overlay).
const THUMB_INNER_H: usize = 90;

/// Logical pixel width of the transient post-save toast banner (native-upgrade dev overlay).
pub const BUG_TOAST_WIDTH: usize = 560;

/// Logical pixel height of the transient post-save toast banner (native-upgrade dev overlay).
pub const BUG_TOAST_HEIGHT: usize = 36;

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
    let header_h = 32;
    fill_rect(rasterizer, 2, 2, w - 4, header_h, HEADER_BG);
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
        w.saturating_sub(session_badge.len() * 8 + 16),
        12,
        &session_badge,
        TEXT_CYAN,
    );

    // Telemetry summary (left) + Screenshot thumbnail preview (right)
    let info_y = header_h + 10;
    let info_h = 98;
    let thumb_box_w = THUMB_INNER_W + 4;
    let thumb_box_x = w.saturating_sub(thumb_box_w + 12);
    let info_w = thumb_box_x.saturating_sub(20);

    fill_rect(rasterizer, 12, info_y, info_w, info_h, PANEL_INNER_BG);
    stroke_rect(rasterizer, 12, info_y, info_w, info_h, [64, 82, 104, 190]);

    let max_info_chars = info_w.saturating_sub(16) / 8;
    if let Some(ref t) = state.telemetry_preview {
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
            Some((sw, sh)) => format!("Shot:  PNG {sw}x{sh} captured"),
            None if state.pending_screenshot => "Shot:  Capturing PNG...".to_string(),
            None => "Shot:  Unavailable".to_string(),
        };
        draw_shadow_text(
            rasterizer,
            20,
            info_y + 8,
            &truncate_ascii(&stage_line, max_info_chars),
            TEXT_WHITE,
        );
        draw_shadow_text(
            rasterizer,
            20,
            info_y + 26,
            &truncate_ascii(&pos_line, max_info_chars),
            TEXT_WHITE,
        );
        draw_shadow_text(
            rasterizer,
            20,
            info_y + 44,
            &truncate_ascii(&cam_line, max_info_chars),
            TEXT_CYAN,
        );
        draw_shadow_text(
            rasterizer,
            20,
            info_y + 62,
            &truncate_ascii(&fog_line, max_info_chars),
            TEXT_MUTED,
        );
        draw_shadow_text(
            rasterizer,
            20,
            info_y + 80,
            &truncate_ascii(&shot_txt, max_info_chars),
            TEXT_GREEN,
        );
    } else {
        draw_shadow_text(
            rasterizer,
            20,
            info_y + 12,
            "Location: (telemetry unavailable)",
            TEXT_MUTED,
        );
    }

    // Thumbnail preview frame
    fill_rect(
        rasterizer,
        thumb_box_x,
        info_y,
        thumb_box_w,
        info_h,
        INPUT_BG,
    );
    stroke_rect(
        rasterizer,
        thumb_box_x,
        info_y,
        thumb_box_w,
        info_h,
        INNER_BORDER,
    );
    let inner_x = thumb_box_x + 2;
    let inner_y = info_y + (info_h.saturating_sub(THUMB_INNER_H)) / 2;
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
            info_y + info_h / 2 - 4,
            "NO PREVIEW",
            TEXT_MUTED,
        );
    }

    // Category pill strip
    let cat_y = info_y + info_h + 10;
    draw_shadow_text(rasterizer, 14, cat_y + 5, "CATEGORY [TAB]:", TEXT_MUTED);
    let mut px = 142;
    for cat in BugReportCategory::PLAYTEST_CYCLE {
        let label = cat.label();
        let pill_w = label.len() * 8 + 12;
        if px + pill_w > w - 14 {
            break;
        }
        let active = cat == state.category;
        fill_rect(
            rasterizer,
            px,
            cat_y,
            pill_w,
            20,
            if active { PILL_ACTIVE_BG } else { PILL_IDLE_BG },
        );
        stroke_rect(
            rasterizer,
            px,
            cat_y,
            pill_w,
            20,
            if active {
                TEXT_ACCENT
            } else {
                [56, 70, 88, 175]
            },
        );
        draw_shadow_text(
            rasterizer,
            px + 6,
            cat_y + 6,
            label,
            if active { TEXT_ACCENT } else { TEXT_MUTED },
        );
        px += pill_w + 5;
    }

    // Note input box (up to 3 wrapped lines of 84 chars each)
    let input_y = cat_y + 30;
    let input_h = 74;
    fill_rect(rasterizer, 12, input_y, w - 24, input_h, INPUT_BG);
    stroke_rect(rasterizer, 12, input_y, w - 24, input_h, INNER_BORDER);

    let counter = format!("{}/{}", state.note_buffer.len(), BUG_REPORT_MAX_NOTE_LEN);
    draw_shadow_text(
        rasterizer,
        20,
        input_y + 8,
        "NOTE (1-2 sentences, optional):",
        TEXT_MUTED,
    );
    draw_shadow_text(
        rasterizer,
        w.saturating_sub(counter.len() * 8 + 20),
        input_y + 8,
        &counter,
        TEXT_MUTED,
    );

    let display_with_caret = format!("> {}_", state.note_buffer);
    let max_cols = 86;
    for (row_idx, chunk) in wrap_ascii(&display_with_caret, max_cols)
        .into_iter()
        .take(3)
        .enumerate()
    {
        draw_shadow_text(
            rasterizer,
            20,
            input_y + 26 + row_idx * 14,
            &chunk,
            TEXT_WHITE,
        );
    }

    // Footer controls
    let footer_y = h.saturating_sub(30);
    fill_rect(rasterizer, 2, footer_y, w - 4, 28, HEADER_BG);
    draw_shadow_text(
        rasterizer,
        14,
        footer_y + 10,
        "[ENTER] Save Bundle to reports/   [TAB] Category   [ESC] Cancel",
        TEXT_CYAN,
    );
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

    let max_chars = (w.saturating_sub(24)) / 8;
    let text = truncate_ascii(message, max_chars);
    draw_shadow_text(rasterizer, 12, (h.saturating_sub(8)) / 2, &text, TEXT_GREEN);
}

fn wrap_ascii(text: &str, max_cols: usize) -> Vec<String> {
    if max_cols == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        if current.len() >= max_cols {
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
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

    // Preserve source aspect ratio inside (dst_w x dst_h) with clean letterboxing.
    let scale = (dst_w as f32 / sw as f32).min(dst_h as f32 / sh as f32);
    let fit_w = ((sw as f32 * scale).round() as usize).clamp(1, dst_w);
    let fit_h = ((sh as f32 * scale).round() as usize).clamp(1, dst_h);
    let ox = dst_x + (dst_w - fit_w) / 2;
    let oy = dst_y + (dst_h - fit_h) / 2;

    for py in 0..fit_h {
        let sy = (py * sh + sh / 2) / fit_h;
        let sy = sy.min(sh - 1);
        let out_y = oy + py;
        if out_y >= rasterizer.height {
            break;
        }
        for px in 0..fit_w {
            let sx = (px * sw + sw / 2) / fit_w;
            let sx = sx.min(sw - 1);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_debug::BugReportTelemetry;

    #[test]
    fn renders_bug_reporter_modal_and_toast_cleanly() {
        let mut state = BugReporterModalState::new();
        let telemetry = BugReportTelemetry {
            stage_id: Some(12),
            stage_name: "South Vale East".to_string(),
            room_id: "ca12".to_string(),
            player_pos_mm: [1420.0, 0.0, -8310.0],
            player_yaw_deg: 215.0,
            camera_mode: "PS2 Rail".to_string(),
            camera_cam_slot: Some(14),
            fcl_env_zone: Some(2),
            fog_near_mm: 1800.0,
            fog_far_mm: 18500.0,
            fps: 60.0,
            ..BugReportTelemetry::default()
        };
        state.open(telemetry);
        state.set_screenshot_ready(1920, 1080);
        for ch in "Screen fog band cuts off behind parked van on Lindsey St".chars() {
            state.push_char(ch);
        }

        // Synthetic 320x180 foggy street preview frame for thumbnail verification.
        let (tw, th) = (320u32, 180u32);
        let mut thumb_rgba = vec![0u8; (tw * th * 4) as usize];
        for y in 0..th {
            for x in 0..tw {
                let idx = ((y * tw + x) * 4) as usize;
                let horizon = y < th / 2;
                let fog = ((y as f32 / th as f32) * 90.0) as u8;
                let road = !horizon && x > 95 && x < 225;
                let px = if horizon {
                    [
                        110u8.saturating_add(fog / 2),
                        118u8.saturating_add(fog / 2),
                        124u8.saturating_add(fog / 2),
                        255,
                    ]
                } else if road {
                    [58, 62, 66, 255]
                } else {
                    [44, 54, 46, 255]
                };
                thumb_rgba[idx..idx + 4].copy_from_slice(&px);
            }
        }

        let mut modal_ras = TextRasterizer::new(BUG_REPORTER_WIDTH, BUG_REPORTER_HEIGHT);
        draw_bug_reporter_modal_with_thumbnail(&state, Some((&thumb_rgba, tw, th)), &mut modal_ras);
        let non_zero_modal = modal_ras
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert_eq!(non_zero_modal, BUG_REPORTER_WIDTH * BUG_REPORTER_HEIGHT);

        let mut toast_ras = TextRasterizer::new(BUG_TOAST_WIDTH, BUG_TOAST_HEIGHT);
        draw_bug_reporter_toast(
            "SAVED #1 [RENDERING]: note_20261203_170000 (+PNG)",
            &mut toast_ras,
        );
        let non_zero_toast = toast_ras
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert_eq!(non_zero_toast, BUG_TOAST_WIDTH * BUG_TOAST_HEIGHT);

        if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
            let dir = std::path::Path::new(&out_dir);
            let _ = std::fs::create_dir_all(dir);
            let _ = image::save_buffer(
                dir.join("sh2_43_bug_reporter_modal.png"),
                &modal_ras.pixels,
                BUG_REPORTER_WIDTH as u32,
                BUG_REPORTER_HEIGHT as u32,
                image::ColorType::Rgba8,
            );
            let _ = image::save_buffer(
                dir.join("sh2_43_bug_reporter_toast.png"),
                &toast_ras.pixels,
                BUG_TOAST_WIDTH as u32,
                BUG_TOAST_HEIGHT as u32,
                image::ColorType::Rgba8,
            );
        }
    }
}
