//! Detailed mode renderer for the Togglable 1:1 PS2 Ending Tracker HUD (`SH2-74`).
//!
//! Renders the predicted ending summary, all 8 continuous counters with graphical progress bars,
//! the 2-column 9-flag story checklist, seen-ending tie-breaker biases, and Rebirth / Dog / UFO
//! special ending status.

use sh2_core::endings::{ContinuousFactorEntry, EndingPredictionBreakdown};

use crate::font::TextRasterizer;

use super::{
    ending_color, COLOR_BAR_BG, COLOR_BAR_BORDER, COLOR_HEADER, COLOR_IN_WATER, COLOR_LEAVE,
    COLOR_MARIA, COLOR_MUTED, COLOR_NEGATIVE, COLOR_SECTION, COLOR_SPECIAL, COLOR_TEXT,
    DIVIDER_COLOR, LINE_STEP_Y, PANEL_PAD_X, PANEL_PAD_Y,
};

/// Graphical progress bar width in pixels at `scale = 1`.
const BAR_WIDTH_PX: usize = 78;
/// Graphical progress bar height in pixels at `scale = 1`.
const BAR_HEIGHT_PX: usize = 7;

pub(super) fn draw_detailed_body(
    breakdown: &EndingPredictionBreakdown,
    origin_x: usize,
    origin_y: usize,
    panel_w: usize,
    panel_h: usize,
    s: usize,
    rasterizer: &mut TextRasterizer,
) {
    let text_x = origin_x + (PANEL_PAD_X + 2) * s;
    let inner_w = panel_w.saturating_sub((PANEL_PAD_X * 2 + 4) * s);
    let max_chars = inner_w / (8 * s);
    let max_y = origin_y + panel_h;
    let mut y = origin_y + (PANEL_PAD_Y + 2) * s;

    // Header
    draw_clipped_line(
        rasterizer,
        "ENDING TRACKER [F5: DETAILED]  (1:1 PS2/PC EvProgEndingJudge)",
        text_x,
        y,
        max_chars,
        s,
        COLOR_HEADER,
        max_y,
    );
    y += LINE_STEP_Y * s;

    // Summary scores line
    let summary = format!(
        "PREDICTED: {:<8}   LEAVE:{:<3}  MARIA:{:<3}  IN WATER:{:<3}",
        breakdown.predicted_ending.label(),
        breakdown.leave_points,
        breakdown.maria_points,
        breakdown.in_water_points,
    );
    draw_clipped_line(
        rasterizer,
        &summary,
        text_x,
        y,
        max_chars,
        s,
        ending_color(breakdown.predicted_ending),
        max_y,
    );
    y += LINE_STEP_Y * s;
    y = draw_divider(rasterizer, text_x, y, inner_w, s, max_y);

    // Section 1: Continuous Counters (8)
    draw_clipped_line(
        rasterizer,
        "CONTINUOUS COUNTERS (8)",
        text_x,
        y,
        max_chars,
        s,
        COLOR_SECTION,
        max_y,
    );
    y += LINE_STEP_Y * s;

    for factor in &breakdown.continuous_factors {
        if y + 8 * s > max_y {
            break;
        }
        draw_continuous_row(rasterizer, factor, text_x, y, max_chars, s);
        y += LINE_STEP_Y * s;
    }

    y = draw_divider(rasterizer, text_x, y, inner_w, s, max_y);

    // Section 2: Discrete Story Flags (9) in 2 crisp columns (5 rows)
    draw_clipped_line(
        rasterizer,
        "STORY FLAGS (9)",
        text_x,
        y,
        max_chars,
        s,
        COLOR_SECTION,
        max_y,
    );
    y += LINE_STEP_Y * s;

    let col2_x = text_x + 34 * 8 * s;
    let col_max_chars = 33usize.min(max_chars);
    for pair in breakdown.discrete_flags.chunks(2) {
        if y + 8 * s > max_y {
            break;
        }
        if let Some(left) = pair.first() {
            let txt = format_flag_cell(left.flag_id, left.label, left.active, left.effect_tag);
            let col = if left.active {
                COLOR_LEAVE
            } else {
                COLOR_MUTED
            };
            draw_clipped_line(rasterizer, &txt, text_x, y, col_max_chars, s, col, max_y);
        }
        if let Some(right) = pair.get(1) {
            let txt = format_flag_cell(right.flag_id, right.label, right.active, right.effect_tag);
            let col = if right.active {
                COLOR_LEAVE
            } else {
                COLOR_MUTED
            };
            let r_max = max_chars.saturating_sub(34);
            draw_clipped_line(rasterizer, &txt, col2_x, y, r_max, s, col, max_y);
        }
        y += LINE_STEP_Y * s;
    }

    y = draw_divider(rasterizer, text_x, y, inner_w, s, max_y);

    // Section 3: Seen-Ending Tie-Breaker Bias
    let sb = &breakdown.seen_bias;
    let seen_line = if sb.all_three_seen {
        "SEEN: L[X] M[X] W[X]  TIE ORDER: IN WATER >= LEAVE >= MARIA".to_string()
    } else {
        format!(
            "SEEN: L[{}] M[{}] W[{}]  BIAS: L:+{} M:+{} W:+{}",
            mark(sb.seen_leave),
            mark(sb.seen_maria),
            mark(sb.seen_in_water),
            sb.bonus_leave,
            sb.bonus_maria,
            sb.bonus_in_water,
        )
    };
    draw_clipped_line(
        rasterizer, &seen_line, text_x, y, max_chars, s, COLOR_TEXT, max_y,
    );
    y += LINE_STEP_Y * s;

    y = draw_divider(rasterizer, text_x, y, inner_w, s, max_y);

    // Section 4: Special Endings (Rebirth / Dog / UFO)
    let sp = &breakdown.special;
    let rebirth_line = format!(
        "REBIRTH ({}/4): [{}]Chrism [{}]Memories [{}]Goblet [{}]Ceremony",
        sp.rebirth_items_owned,
        mark(sp.rebirth_item_flags[0]),
        mark(sp.rebirth_item_flags[1]),
        mark(sp.rebirth_item_flags[2]),
        mark(sp.rebirth_item_flags[3]),
    );
    let rebirth_color = if sp.rebirth_override_active {
        COLOR_SPECIAL
    } else {
        COLOR_TEXT
    };
    draw_clipped_line(
        rasterizer,
        &rebirth_line,
        text_x,
        y,
        max_chars,
        s,
        rebirth_color,
        max_y,
    );
    y += LINE_STEP_Y * s;

    let dog_state = if sp.dog_ending_triggered {
        "DONE"
    } else if sp.has_dog_key && sp.dog_ngplus_unlocked {
        "READY"
    } else if sp.dog_ngplus_unlocked {
        "NG+"
    } else {
        "LOCKED"
    };
    let ufo_state = if sp.ufo_ending_triggered {
        "DONE".to_string()
    } else if sp.ufo_blocked_by_vcr {
        "VCR-LOCK".to_string()
    } else if sp.ufo_ngplus_unlocked {
        format!("{}/3", sp.ufo_stage_progress)
    } else {
        "LOCKED".to_string()
    };
    let special_line = format!(
        "DOG: Key[{}] ({:<6})  |  UFO: Gem[{}] ({})",
        mark(sp.has_dog_key),
        dog_state,
        mark(sp.has_blue_gem),
        ufo_state,
    );
    draw_clipped_line(
        rasterizer,
        &special_line,
        text_x,
        y,
        max_chars,
        s,
        COLOR_SPECIAL,
        max_y,
    );
}

fn draw_continuous_row(
    rasterizer: &mut TextRasterizer,
    factor: &ContinuousFactorEntry,
    text_x: usize,
    y: usize,
    max_chars: usize,
    s: usize,
) {
    // 1. Label (15 chars)
    let label_str = format!("{:<15}", factor.label);
    let label_clipped: String = label_str.chars().take(max_chars).collect();
    rasterizer.draw_text(&label_clipped, text_x, y, s, COLOR_TEXT, true);

    // 2. Graphical progress bar starting at col 16
    let bar_x = text_x + 16 * 8 * s;
    let bar_w = BAR_WIDTH_PX * s;
    let bar_h = BAR_HEIGHT_PX * s;
    if bar_x + bar_w <= rasterizer.width && y + bar_h <= rasterizer.height {
        rasterizer.fill_rect(bar_x, y, bar_w, bar_h, COLOR_BAR_BG);
        let fill_w = ((bar_w.saturating_sub(2) as f32) * factor.progress_ratio).round() as usize;
        if fill_w > 0 {
            let fill_color = factor_delta_color(factor);
            rasterizer.fill_rect(
                bar_x + 1,
                y + 1,
                fill_w,
                bar_h.saturating_sub(2),
                fill_color,
            );
        }
        rasterizer.draw_rect_outline(bar_x, y, bar_w, bar_h, 1, COLOR_BAR_BORDER);
    }

    // 3. Value/threshold + delta badge starting at col 27
    let val_x = text_x + 27 * 8 * s;
    let rem_chars = max_chars.saturating_sub(27);
    let val_text = format_continuous_value(factor);
    let delta_text = format_factor_delta(factor);
    let right_str = format!(
        "{:<12} {:<4} ({})",
        val_text, delta_text, factor.rule_summary
    );
    let clipped: String = right_str.chars().take(rem_chars).collect();
    rasterizer.draw_text(&clipped, val_x, y, s, factor_delta_color(factor), true);
}

fn format_continuous_value(f: &ContinuousFactorEntry) -> String {
    if f.unit.is_empty() {
        format!("{:.0}/{:.0}", f.current_value, f.next_threshold)
    } else if f.unit == "%" || f.unit == "x" {
        format!("{:.1}/{:.1}{}", f.current_value, f.next_threshold, f.unit)
    } else {
        format!("{:.0}/{:.0}{}", f.current_value, f.next_threshold, f.unit)
    }
}

fn format_factor_delta(f: &ContinuousFactorEntry) -> String {
    if f.delta_leave != 0 {
        format!("{:+}L", f.delta_leave)
    } else if f.delta_maria != 0 {
        format!("{:+}M", f.delta_maria)
    } else if f.delta_in_water != 0 {
        format!("{:+}W", f.delta_in_water)
    } else {
        "--".to_string()
    }
}

fn factor_delta_color(f: &ContinuousFactorEntry) -> [u8; 4] {
    if f.delta_leave < 0 || f.delta_maria < 0 || f.delta_in_water < 0 {
        COLOR_NEGATIVE
    } else if f.delta_leave > 0 {
        COLOR_LEAVE
    } else if f.delta_maria > 0 {
        COLOR_MARIA
    } else if f.delta_in_water > 0 {
        COLOR_IN_WATER
    } else {
        COLOR_MUTED
    }
}

fn format_flag_cell(flag_id: usize, label: &str, active: bool, effect_tag: &str) -> String {
    let short: String = label.chars().take(15).collect();
    format!(
        "[{}] {:>3} {:<15} {:>6}",
        mark(active),
        flag_id,
        short,
        effect_tag
    )
}

const fn mark(active: bool) -> char {
    if active {
        'X'
    } else {
        ' '
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clipped_line(
    rasterizer: &mut TextRasterizer,
    text: &str,
    x: usize,
    y: usize,
    max_chars: usize,
    scale: usize,
    color: [u8; 4],
    max_y: usize,
) {
    if y + 8 * scale > max_y || max_chars == 0 {
        return;
    }
    let clipped: String = text.chars().take(max_chars).collect();
    rasterizer.draw_text(&clipped, x, y, scale, color, true);
}

fn draw_divider(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    width: usize,
    scale: usize,
    max_y: usize,
) -> usize {
    let div_y = y + 2 * scale;
    if div_y + scale <= max_y && width > 0 {
        rasterizer.fill_rect(x, div_y, width, scale, DIVIDER_COLOR);
    }
    y + 6 * scale
}
