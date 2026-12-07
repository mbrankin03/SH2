//! Togglable 1:1 PS2 Ending Tracker HUD overlay rasterizer (`SH2-74`).
//!
//! Renders an [`EndingPredictionBreakdown`] into any [`TextRasterizer`] in either:
//! - [`EndingTrackerMode::Minimal`]: compact top-right corner badge showing the predicted ending,
//!   live `L / M / W` point totals, and an optional special-ending badge (`Rebirth`, `Dog`, `UFO`).
//! - [`EndingTrackerMode::Detailed`]: full translucent HUD panel showing predicted ending,
//!   `L / M / W` scores, graphical progress bars for all 8 continuous counters vs thresholds,
//!   a 2-column checklist of all 9 discrete story flags, seen-ending tie-breaker biases, and
//!   Rebirth / Dog / UFO special ending progress.

mod detailed;
#[cfg(test)]
mod tests;

use sh2_core::config::EndingTrackerMode;
use sh2_core::endings::{EndingPredictionBreakdown, PredictedEnding};

use crate::font::TextRasterizer;

/// Default top-right screen margin (in rasterizer pixels) used by [`draw_ending_tracker`].
pub const ENDING_TRACKER_MARGIN_PX: usize = 10;

/// Horizontal padding inside the overlay panel border (in pixels at `scale = 1`).
pub(super) const PANEL_PAD_X: usize = 10;
/// Vertical padding inside the overlay panel border (in pixels at `scale = 1`).
pub(super) const PANEL_PAD_Y: usize = 8;
/// Vertical pitch between consecutive text lines (in pixels at `scale = 1`: 8px glyph + 4px gap).
pub(super) const LINE_STEP_Y: usize = 12;
/// Fixed width (in characters) of the `Detailed` panel interior.
const DETAILED_COLS: usize = 68;

/// Semi-transparent deep charcoal backdrop (`~86%` opacity) ensuring legibility over bright fog.
const PANEL_BG_COLOR: [u8; 4] = [10, 13, 18, 220];
/// Outer 1px dark halo framing the panel cleanly over bright outdoor fog.
const PANEL_OUTER_BORDER: [u8; 4] = [0, 0, 0, 230];
/// Inner 1px crisp cool-slate border framing the panel cleanly over pitch-black indoor rooms.
const PANEL_INNER_BORDER: [u8; 4] = [175, 195, 215, 190];
/// Subtle horizontal section divider color.
pub(super) const DIVIDER_COLOR: [u8; 4] = [115, 138, 165, 145];

pub(super) const COLOR_HEADER: [u8; 4] = [252, 218, 92, 255];
pub(super) const COLOR_SECTION: [u8; 4] = [165, 195, 228, 255];
pub(super) const COLOR_TEXT: [u8; 4] = [238, 242, 248, 255];
pub(super) const COLOR_MUTED: [u8; 4] = [148, 158, 172, 255];
pub(super) const COLOR_LEAVE: [u8; 4] = [138, 238, 168, 255];
pub(super) const COLOR_MARIA: [u8; 4] = [252, 162, 206, 255];
pub(super) const COLOR_IN_WATER: [u8; 4] = [126, 208, 255, 255];
pub(super) const COLOR_SPECIAL: [u8; 4] = [255, 194, 108, 255];
pub(super) const COLOR_NEGATIVE: [u8; 4] = [248, 128, 128, 255];
pub(super) const COLOR_BAR_BG: [u8; 4] = [30, 36, 46, 235];
pub(super) const COLOR_BAR_BORDER: [u8; 4] = [96, 112, 132, 200];

/// Bounding rectangle (in rasterizer pixels) occupied by the rendered Ending Tracker HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndingTrackerRect {
    /// Left X coordinate in pixels.
    pub x: usize,
    /// Top Y coordinate in pixels.
    pub y: usize,
    /// Panel width in pixels.
    pub width: usize,
    /// Panel height in pixels.
    pub height: usize,
}

/// Computes the exact pixel `(width, height)` required to render `breakdown` in `mode` at `scale`.
#[must_use]
pub fn measure_ending_tracker(
    breakdown: &EndingPredictionBreakdown,
    mode: EndingTrackerMode,
    scale: usize,
) -> (usize, usize) {
    let s = scale.max(1);
    match mode {
        EndingTrackerMode::Off => (0, 0),
        EndingTrackerMode::Minimal => {
            let lines = format_minimal_lines(breakdown);
            let max_chars = lines
                .iter()
                .map(|(t, _)| t.chars().count())
                .max()
                .unwrap_or(0);
            let w = max_chars * 8 * s + (PANEL_PAD_X * 2 + 4) * s;
            let header_extra = if lines.len() > 1 { 4 * s } else { 0 };
            let h = (lines.len().saturating_sub(1)) * LINE_STEP_Y * s
                + 8 * s
                + header_extra
                + (PANEL_PAD_Y * 2 + 4) * s;
            (w, h)
        }
        EndingTrackerMode::Detailed => {
            let w = DETAILED_COLS * 8 * s + (PANEL_PAD_X * 2 + 4) * s;
            // Header(1) + Summary(1) + Div + Sec1(1) + 8 counters + Div + Sec2(1) + 5 flag rows
            // + Div + Seen(1) + Div + Special(2) = 20 text lines + 4 dividers (6px each)
            let total_lines = 20usize;
            let dividers_h = 4 * 6 * s;
            let h = total_lines * LINE_STEP_Y * s + dividers_h + (PANEL_PAD_Y * 2 + 4) * s;
            (w, h)
        }
    }
}

/// Renders the Ending Tracker HUD anchored to the top-right corner of `rasterizer` (so it never
/// overlaps the top-left `F3` Playtest Debug Overlay).
pub fn draw_ending_tracker(
    breakdown: &EndingPredictionBreakdown,
    mode: EndingTrackerMode,
    rasterizer: &mut TextRasterizer,
) -> EndingTrackerRect {
    if mode == EndingTrackerMode::Off || rasterizer.width == 0 || rasterizer.height == 0 {
        return EndingTrackerRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
    }
    let scale = if rasterizer.width >= 2200 { 2 } else { 1 };
    let (w, _) = measure_ending_tracker(breakdown, mode, scale);
    let margin = ENDING_TRACKER_MARGIN_PX * scale;
    let origin_x = rasterizer.width.saturating_sub(w + margin);
    let origin_y = margin;
    draw_ending_tracker_at(breakdown, mode, origin_x, origin_y, scale, rasterizer)
}

/// Renders the Ending Tracker HUD at an explicit `(origin_x, origin_y)` position and integer `scale`.
pub fn draw_ending_tracker_at(
    breakdown: &EndingPredictionBreakdown,
    mode: EndingTrackerMode,
    origin_x: usize,
    origin_y: usize,
    scale: usize,
    rasterizer: &mut TextRasterizer,
) -> EndingTrackerRect {
    if mode == EndingTrackerMode::Off
        || rasterizer.width == 0
        || rasterizer.height == 0
        || origin_x >= rasterizer.width
        || origin_y >= rasterizer.height
    {
        return EndingTrackerRect {
            x: origin_x,
            y: origin_y,
            width: 0,
            height: 0,
        };
    }

    let s = scale.max(1);
    let (raw_w, raw_h) = measure_ending_tracker(breakdown, mode, s);
    let panel_w = raw_w.min(rasterizer.width.saturating_sub(origin_x));
    let panel_h = raw_h.min(rasterizer.height.saturating_sub(origin_y));

    draw_panel_frame(rasterizer, origin_x, origin_y, panel_w, panel_h);

    match mode {
        EndingTrackerMode::Off => {}
        EndingTrackerMode::Minimal => {
            draw_minimal_body(
                breakdown, origin_x, origin_y, panel_w, panel_h, s, rasterizer,
            );
        }
        EndingTrackerMode::Detailed => {
            detailed::draw_detailed_body(
                breakdown, origin_x, origin_y, panel_w, panel_h, s, rasterizer,
            );
        }
    }

    EndingTrackerRect {
        x: origin_x,
        y: origin_y,
        width: panel_w,
        height: panel_h,
    }
}

fn draw_panel_frame(rasterizer: &mut TextRasterizer, x: usize, y: usize, w: usize, h: usize) {
    rasterizer.fill_rect(x, y, w, h, PANEL_BG_COLOR);
    rasterizer.draw_rect_outline(x, y, w, h, 1, PANEL_OUTER_BORDER);
    if w > 2 && h > 2 {
        rasterizer.draw_rect_outline(x + 1, y + 1, w - 2, h - 2, 1, PANEL_INNER_BORDER);
    }
}

fn format_minimal_lines(breakdown: &EndingPredictionBreakdown) -> Vec<(String, [u8; 4])> {
    let mut lines = Vec::with_capacity(3);
    lines.push(("ENDING TRACKER [F5]".to_string(), COLOR_HEADER));
    lines.push((
        format!(
            "PRED: {:<8} L:{} M:{} W:{}",
            breakdown.predicted_ending.label(),
            breakdown.leave_points,
            breakdown.maria_points,
            breakdown.in_water_points,
        ),
        ending_color(breakdown.predicted_ending),
    ));
    if let Some(badge) = breakdown.special.minimal_badge() {
        lines.push((format!("SPECIAL: {badge}"), COLOR_SPECIAL));
    }
    lines
}

fn draw_minimal_body(
    breakdown: &EndingPredictionBreakdown,
    origin_x: usize,
    origin_y: usize,
    panel_w: usize,
    panel_h: usize,
    s: usize,
    rasterizer: &mut TextRasterizer,
) {
    let lines = format_minimal_lines(breakdown);
    let text_x = origin_x + (PANEL_PAD_X + 2) * s;
    let mut cursor_y = origin_y + (PANEL_PAD_Y + 2) * s;
    let max_chars = panel_w.saturating_sub((PANEL_PAD_X * 2 + 4) * s) / (8 * s);
    let inner_w = panel_w.saturating_sub((PANEL_PAD_X * 2 + 4) * s);

    for (idx, (text, color)) in lines.iter().enumerate() {
        if cursor_y + 8 * s > origin_y + panel_h {
            break;
        }
        let clipped: String = text.chars().take(max_chars).collect();
        rasterizer.draw_text(&clipped, text_x, cursor_y, s, *color, true);
        if idx == 0 && lines.len() > 1 {
            let div_y = cursor_y + 9 * s;
            if div_y < origin_y + panel_h && inner_w > 0 {
                rasterizer.fill_rect(text_x, div_y, inner_w, s, DIVIDER_COLOR);
            }
            cursor_y += (LINE_STEP_Y + 4) * s;
        } else {
            cursor_y += LINE_STEP_Y * s;
        }
    }
}

pub(super) const fn ending_color(ending: PredictedEnding) -> [u8; 4] {
    match ending {
        PredictedEnding::Leave => COLOR_LEAVE,
        PredictedEnding::Maria => COLOR_MARIA,
        PredictedEnding::InWater => COLOR_IN_WATER,
        PredictedEnding::Rebirth | PredictedEnding::Dog | PredictedEnding::Ufo => COLOR_SPECIAL,
    }
}
