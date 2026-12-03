//! Viewport layout & mouse hit-testing for the `SH2-43` Playtest Bug Reporter modal.
//!
//! Shared between [`super::draw_bug_reporter_modal_with_thumbnail`] and `sh2-app` mouse input so
//! clicking anywhere in the note input box or category pill strip maps 1:1 to rendered pixels.

use sh2_debug::{BugReportCategory, BugReporterModalState};

use super::{
    BUG_REPORTER_HEIGHT, BUG_REPORTER_WIDTH, CAT_PILL_START_X, CAT_ROW_H, CAT_ROW_Y, NOTE_BOX_H,
    NOTE_BOX_X, NOTE_BOX_Y, NOTE_CHAR_W, NOTE_LINE_H, NOTE_MAX_COLS, NOTE_MAX_ROWS, NOTE_TEXT_X,
    NOTE_TEXT_Y,
};

/// Result of clicking inside the Playtest Bug Reporter modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BugReporterHitTarget {
    /// User clicked a subsystem category pill.
    Category(BugReportCategory),
    /// User clicked inside the note input box at the given ASCII character index.
    NoteCursor(usize),
}

/// Computes the centered `(x, y, width, height)` swapchain viewport rectangle where the Bug
/// Reporter modal is blitted for a window of size `win_w` x `win_h`.
#[must_use]
pub fn modal_viewport_rect(win_w: f32, win_h: f32) -> (f32, f32, f32, f32) {
    let win_w = win_w.max(1.0);
    let win_h = win_h.max(1.0);
    let surf_w = BUG_REPORTER_WIDTH as f32;
    let surf_h = BUG_REPORTER_HEIGHT as f32;
    let scale = ((win_w * 0.85) / surf_w)
        .min((win_h * 0.65) / surf_h)
        .clamp(0.6, 1.35);
    let draw_w = (surf_w * scale).min(win_w).max(1.0);
    let draw_h = (surf_h * scale).min(win_h).max(1.0);
    let vx = ((win_w - draw_w) * 0.5).max(0.0);
    let vy = ((win_h - draw_h) * 0.5).max(0.0);
    (vx, vy, draw_w, draw_h)
}

/// Converts a window pixel coordinate `(win_x, win_y)` into logical modal surface coordinates
/// `(modal_x, modal_y)`, returning `None` if outside the modal rectangle.
#[must_use]
pub fn window_to_modal_coords(
    win_x: f32,
    win_y: f32,
    win_w: f32,
    win_h: f32,
) -> Option<(f32, f32)> {
    let (vx, vy, draw_w, draw_h) = modal_viewport_rect(win_w, win_h);
    if win_x < vx || win_x > vx + draw_w || win_y < vy || win_y > vy + draw_h {
        return None;
    }
    let modal_x = ((win_x - vx) / draw_w) * (BUG_REPORTER_WIDTH as f32);
    let modal_y = ((win_y - vy) / draw_h) * (BUG_REPORTER_HEIGHT as f32);
    Some((modal_x, modal_y))
}

/// Hit-tests a logical modal surface point `(modal_x, modal_y)` against category pills and the
/// wrapped note input box.
#[must_use]
pub fn hit_test_bug_reporter_modal(
    state: &BugReporterModalState,
    modal_x: f32,
    modal_y: f32,
) -> Option<BugReporterHitTarget> {
    // 1. Category pill strip
    if modal_y >= CAT_ROW_Y as f32 && modal_y <= (CAT_ROW_Y + CAT_ROW_H) as f32 {
        let mut px = CAT_PILL_START_X;
        for cat in BugReportCategory::PLAYTEST_CYCLE {
            let pill_w = cat.label().len() * NOTE_CHAR_W + 12;
            if px + pill_w > BUG_REPORTER_WIDTH - 14 {
                break;
            }
            if modal_x >= px as f32 && modal_x <= (px + pill_w) as f32 {
                return Some(BugReporterHitTarget::Category(cat));
            }
            px += pill_w + 5;
        }
    }

    // 2. Note input box (maps click directly to wrapped (row, col) character index)
    let box_right = (BUG_REPORTER_WIDTH - NOTE_BOX_X) as f32;
    if modal_x >= NOTE_BOX_X as f32
        && modal_x <= box_right
        && modal_y >= NOTE_BOX_Y as f32
        && modal_y <= (NOTE_BOX_Y + NOTE_BOX_H) as f32
    {
        let rel_y = (modal_y - NOTE_TEXT_Y as f32).max(0.0);
        let row = ((rel_y / NOTE_LINE_H as f32).floor() as usize).min(NOTE_MAX_ROWS - 1);
        let rel_x = (modal_x - NOTE_TEXT_X as f32).max(0.0);
        let col = ((rel_x / NOTE_CHAR_W as f32).round() as usize).min(NOTE_MAX_COLS);
        let idx = (row * NOTE_MAX_COLS + col).min(state.note_buffer.len());
        return Some(BugReporterHitTarget::NoteCursor(idx));
    }

    None
}
