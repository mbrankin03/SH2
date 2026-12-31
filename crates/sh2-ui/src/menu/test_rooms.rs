//! Test Rooms selection screen layout, rendering, and mouse hit-testing (`SH2-215`).
//!
//! Styled identically to the `SLUS_202.28` Options board (`Item/otn_option.c` `look_board`
//! `0x002171a0`) in virtual `640 × 480` 4:3 space, pillarboxed/letterboxed inside any window
//! via [`crate::inventory::ps2_ui_canvas_rect`].
//!
//! All hit-test rectangles are derived directly from the shared layout constants used by
//! [`draw_test_rooms_screen`], guaranteeing exact visual-to-input alignment across arbitrary
//! aspect ratios (4:3, 16:9, 21:9, portrait) and HiDPI scales.

use super::render::Viewport43;
use super::state::TitleStateMachine;
use super::types::TestRoomKind;
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

/// Virtual width of the Test Rooms 4:3 canvas in logical pixels.
pub const TEST_ROOMS_VIRTUAL_W: f32 = 640.0;
/// Virtual height of the Test Rooms 4:3 canvas in logical pixels.
pub const TEST_ROOMS_VIRTUAL_H: f32 = 480.0;

/// Left inner boundary of the `look_board` (`0x002171a0`) list panel in `640 × 480` space.
pub const TEST_ROOMS_PANEL_LEFT_X: f32 = 36.0;
/// Right inner boundary of the `look_board` (`0x002171a0`) list panel in `640 × 480` space.
pub const TEST_ROOMS_PANEL_RIGHT_X: f32 = 604.0;
/// Horizontal center of the list panel in `640 × 480` space.
pub const TEST_ROOMS_PANEL_CENTER_X: f32 = 320.0;

/// Header baseline Y (`<   T E S T   R O O M S   >`) in `640 × 480` space.
pub const TEST_ROOMS_HEADER_Y: f32 = 28.0;
/// Header font height in `640 × 480` space.
pub const TEST_ROOMS_HEADER_FONT_SIZE: f32 = 22.0;
/// Horizontal center of the clickable `<` header arrow in `640 × 480` space.
pub const TEST_ROOMS_HEADER_PREV_X: f32 = 152.0;
/// Horizontal center of the clickable `>` header arrow in `640 × 480` space.
pub const TEST_ROOMS_HEADER_NEXT_X: f32 = 488.0;
/// Half-width of each clickable `<` / `>` header arrow hit box in `640 × 480` space.
pub const TEST_ROOMS_HEADER_ARROW_HALF_W: f32 = 24.0;
/// Vertical padding around the header glyph height for `<` / `>` hit boxes in `640 × 480` space.
pub const TEST_ROOMS_HEADER_ARROW_PAD_Y: f32 = 6.0;

/// Top Y of the first Test Room row (`idx = 0`) in `640 × 480` space.
pub const TEST_ROOMS_LIST_START_Y: f32 = 80.0;
/// Top Y of the last Test Room row (`idx = len - 1`) in `640 × 480` space.
pub const TEST_ROOMS_LIST_END_Y: f32 = 384.0;
/// Maximum vertical pitch between consecutive rows in `640 × 480` space.
pub const TEST_ROOMS_MAX_ROW_STEP_Y: f32 = 38.0;
/// Font height of each Test Room row label in `640 × 480` space.
pub const TEST_ROOMS_ROW_FONT_SIZE: f32 = 14.0;

/// Description box text origin X in `640 × 480` space.
pub const TEST_ROOMS_HELP_X: f32 = 90.0;
/// Description box text origin Y in `640 × 480` space.
pub const TEST_ROOMS_HELP_Y: f32 = 436.0;

/// Main list panel polygon vertices (`look_board` `0x002171a0`) in `640 × 480` space.
const TEST_ROOMS_PANEL_VERTS: [(f32, f32); 6] = [
    (48.0, 64.0),
    (593.0, 64.0),
    (604.0, 76.0),
    (604.0, 407.0),
    (36.0, 407.0),
    (36.0, 76.0),
];

/// Bottom description box polygon vertices (`look_board` `0x002171a0`) in `640 × 480` space.
const TEST_ROOMS_BOX_VERTS: [(f32, f32); 6] = [
    (36.0, 414.0),
    (604.0, 414.0),
    (604.0, 436.0),
    (580.0, 461.0),
    (60.0, 461.0),
    (36.0, 436.0),
];

/// Outer chamfered frame outline vertices (`look_board` `0x002171a0`) in `640 × 480` space.
const TEST_ROOMS_OUTLINE_VERTS: [(f32, f32); 8] = [
    (55.0, 58.0),
    (586.0, 58.0),
    (612.0, 83.0),
    (612.0, 440.0),
    (586.0, 467.0),
    (55.0, 467.0),
    (30.0, 440.0),
    (30.0, 83.0),
];

/// Axis-aligned hit-test rectangle in virtual `640 × 480` Test Rooms canvas coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestRoomsHitRect {
    /// Left edge (inclusive) in `640 × 480` virtual pixels.
    pub x0: f32,
    /// Top edge (inclusive) in `640 × 480` virtual pixels.
    pub y0: f32,
    /// Right edge (inclusive) in `640 × 480` virtual pixels.
    pub x1: f32,
    /// Bottom edge (exclusive for stacked rows, inclusive for standalone controls) in `640 × 480` virtual pixels.
    pub y1: f32,
}

impl TestRoomsHitRect {
    /// Returns `true` when virtual point `(vx, vy)` lies inside this rectangle (inclusive on all edges).
    #[must_use]
    pub fn contains(&self, vx: f32, vy: f32) -> bool {
        vx >= self.x0 && vx <= self.x1 && vy >= self.y0 && vy <= self.y1
    }

    /// Returns the geometric center `(cx, cy)` of this rectangle in `640 × 480` virtual pixels.
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        ((self.x0 + self.x1) * 0.5, (self.y0 + self.y1) * 0.5)
    }
}

/// Interactive hit target on the Test Rooms menu screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestRoomsHitTarget {
    /// Selectable room entry at index `0..TestRoomKind::ALL.len()`.
    Row(usize),
    /// Left `<` header arrow (steps selection to the previous room).
    HeaderPrev,
    /// Right `>` header arrow (steps selection to the next room).
    HeaderNext,
}

/// Computes the vertical row pitch in `640 × 480` virtual pixels for [`TestRoomKind::ALL`].
#[must_use]
pub fn test_rooms_row_step_y() -> f32 {
    let count = TestRoomKind::ALL.len();
    if count > 1 {
        ((TEST_ROOMS_LIST_END_Y - TEST_ROOMS_LIST_START_Y) / (count - 1) as f32)
            .min(TEST_ROOMS_MAX_ROW_STEP_Y)
    } else {
        TEST_ROOMS_MAX_ROW_STEP_Y
    }
}

/// Returns the hit-test rectangle in `640 × 480` virtual space for Test Room row `index`.
///
/// Adjacent rows partition the vertical span contiguously without overlap or dead gaps,
/// centered on each row's rendered glyph box `[row_y, row_y + TEST_ROOMS_ROW_FONT_SIZE]`.
#[must_use]
pub fn test_rooms_row_rect(index: usize) -> Option<TestRoomsHitRect> {
    if index >= TestRoomKind::ALL.len() {
        return None;
    }
    let step_y = test_rooms_row_step_y();
    let row_y = TEST_ROOMS_LIST_START_Y + index as f32 * step_y;
    let row_center_y = row_y + TEST_ROOMS_ROW_FONT_SIZE * 0.5;
    let half_h = step_y * 0.5;
    Some(TestRoomsHitRect {
        x0: TEST_ROOMS_PANEL_LEFT_X,
        y0: row_center_y - half_h,
        x1: TEST_ROOMS_PANEL_RIGHT_X,
        y1: row_center_y + half_h,
    })
}

/// Returns the hit-test rectangle in `640 × 480` virtual space for the `<` header arrow.
#[must_use]
pub const fn test_rooms_header_prev_rect() -> TestRoomsHitRect {
    TestRoomsHitRect {
        x0: TEST_ROOMS_HEADER_PREV_X - TEST_ROOMS_HEADER_ARROW_HALF_W,
        y0: TEST_ROOMS_HEADER_Y - TEST_ROOMS_HEADER_ARROW_PAD_Y,
        x1: TEST_ROOMS_HEADER_PREV_X + TEST_ROOMS_HEADER_ARROW_HALF_W,
        y1: TEST_ROOMS_HEADER_Y + TEST_ROOMS_HEADER_FONT_SIZE + TEST_ROOMS_HEADER_ARROW_PAD_Y,
    }
}

/// Returns the hit-test rectangle in `640 × 480` virtual space for the `>` header arrow.
#[must_use]
pub const fn test_rooms_header_next_rect() -> TestRoomsHitRect {
    TestRoomsHitRect {
        x0: TEST_ROOMS_HEADER_NEXT_X - TEST_ROOMS_HEADER_ARROW_HALF_W,
        y0: TEST_ROOMS_HEADER_Y - TEST_ROOMS_HEADER_ARROW_PAD_Y,
        x1: TEST_ROOMS_HEADER_NEXT_X + TEST_ROOMS_HEADER_ARROW_HALF_W,
        y1: TEST_ROOMS_HEADER_Y + TEST_ROOMS_HEADER_FONT_SIZE + TEST_ROOMS_HEADER_ARROW_PAD_Y,
    }
}

/// Maps physical window pixel coordinates `(mouse_x, mouse_y)` in a `win_w × win_h` viewport
/// into the `640 × 480` 4:3 virtual canvas used by [`draw_test_rooms_screen`].
///
/// Uses [`crate::layout::UiViewport::vga_640x480`] so pillarboxed (16:9 / 21:9), letterboxed
/// (portrait), and HiDPI-scaled physical viewports map 1:1 onto the rendered UI quad.
#[must_use]
pub fn window_to_test_rooms_virtual(
    mouse_x: f32,
    mouse_y: f32,
    win_w: f32,
    win_h: f32,
) -> Option<(f32, f32)> {
    window_to_test_rooms_virtual_with_mode(
        mouse_x,
        mouse_y,
        win_w,
        win_h,
        crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
    )
}

/// Mode-aware variant of [`window_to_test_rooms_virtual`] derived from
/// [`crate::layout::UiViewport::vga_640x480`] (`SH2-512`).
#[must_use]
pub fn window_to_test_rooms_virtual_with_mode(
    mouse_x: f32,
    mouse_y: f32,
    win_w: f32,
    win_h: f32,
    mode: crate::layout::UiAspectLayoutMode,
) -> Option<(f32, f32)> {
    crate::layout::UiViewport::vga_640x480(win_w, win_h, mode).window_to_virtual(mouse_x, mouse_y)
}

/// Converts centered PS2 `512 × 448` coordinates `(cx, cy)` (`[-256..+256] × [-224..+224]`)
/// into `640 × 480` Test Rooms virtual canvas coordinates.
#[must_use]
pub fn centered_ps2_to_test_rooms_virtual(cx: f32, cy: f32) -> (f32, f32) {
    let vx = (cx + 256.0) * (TEST_ROOMS_VIRTUAL_W / 512.0);
    let vy = (cy + 224.0) * (TEST_ROOMS_VIRTUAL_H / 448.0);
    (vx, vy)
}

/// Hit-tests a point `(vx, vy)` in `640 × 480` Test Rooms virtual space against `<` / `>`
/// header controls and all [`TestRoomKind::ALL`] list rows.
#[must_use]
pub fn hit_test_test_rooms_virtual(vx: f32, vy: f32) -> Option<TestRoomsHitTarget> {
    if test_rooms_header_prev_rect().contains(vx, vy) {
        return Some(TestRoomsHitTarget::HeaderPrev);
    }
    if test_rooms_header_next_rect().contains(vx, vy) {
        return Some(TestRoomsHitTarget::HeaderNext);
    }
    let count = TestRoomKind::ALL.len();
    for idx in 0..count {
        if let Some(rect) = test_rooms_row_rect(idx) {
            let in_y = if idx + 1 < count {
                vy >= rect.y0 && vy < rect.y1
            } else {
                vy >= rect.y0 && vy <= rect.y1
            };
            if vx >= rect.x0 && vx <= rect.x1 && in_y {
                return Some(TestRoomsHitTarget::Row(idx));
            }
        }
    }
    None
}

/// Hit-tests physical window coordinates `(mouse_x, mouse_y)` in a `win_w × win_h` viewport
/// against the Test Rooms screen controls and list rows.
#[must_use]
pub fn hit_test_test_rooms(
    mouse_x: f32,
    mouse_y: f32,
    win_w: f32,
    win_h: f32,
) -> Option<TestRoomsHitTarget> {
    hit_test_test_rooms_with_mode(
        mouse_x,
        mouse_y,
        win_w,
        win_h,
        crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
    )
}

/// Mode-aware variant of [`hit_test_test_rooms`] (`SH2-512`).
#[must_use]
pub fn hit_test_test_rooms_with_mode(
    mouse_x: f32,
    mouse_y: f32,
    win_w: f32,
    win_h: f32,
    mode: crate::layout::UiAspectLayoutMode,
) -> Option<TestRoomsHitTarget> {
    let (vx, vy) = window_to_test_rooms_virtual_with_mode(mouse_x, mouse_y, win_w, win_h, mode)?;
    hit_test_test_rooms_virtual(vx, vy)
}

/// Draws the Test Rooms selection stage list onto `rast` styled identically to `look_board`
/// (`SLUS_202.28` `Item/otn_option.c` `0x002171a0`).
pub fn draw_test_rooms_screen(sm: &TitleStateMachine, font: &AtlasFont, rast: &mut TextRasterizer) {
    let vp_u = crate::layout::UiViewport::vga_640x480(
        rast.width as f32,
        rast.height as f32,
        sm.ui_layout_mode,
    );
    let vp = Viewport43::from_rasterizer_with_mode(rast, sm.ui_layout_mode);
    let scale_x = vp_u.sx;
    let scale_y = vp_u.sy;

    let map_pts = |pts: &[(f32, f32)]| -> Vec<(i32, i32)> {
        pts.iter()
            .map(|(x, y)| {
                (
                    (vp.x_offset + x * scale_x).round() as i32,
                    (y * scale_y).round() as i32,
                )
            })
            .collect()
    };

    let panel_pts = map_pts(&TEST_ROOMS_PANEL_VERTS);
    let box_pts = map_pts(&TEST_ROOMS_BOX_VERTS);
    let outline_pts = map_pts(&TEST_ROOMS_OUTLINE_VERTS);

    // `look_board` (`0x002171a0`): fill `0x20808080`, border `0x30d06060` (ABGR -> RGBA).
    let fill_color = [0x80, 0x80, 0x80, 0x40];
    let border_color = [0x60, 0x60, 0xd0, 0x60];

    crate::options::draw_polygon(rast, &panel_pts, Some(fill_color), Some(border_color));
    crate::options::draw_polygon(rast, &box_pts, Some(fill_color), Some(border_color));
    crate::options::draw_polygon(rast, &outline_pts, None, Some(border_color));

    let title_x = (vp.x_offset + TEST_ROOMS_PANEL_CENTER_X * scale_x).round() as usize;
    let title_y = (TEST_ROOMS_HEADER_Y * scale_y).round() as usize;
    let header_font_size = (TEST_ROOMS_HEADER_FONT_SIZE * scale_y).round() as usize;
    let prev_x = (vp.x_offset + TEST_ROOMS_HEADER_PREV_X * scale_x).round() as usize;
    let next_x = (vp.x_offset + TEST_ROOMS_HEADER_NEXT_X * scale_x).round() as usize;

    font.draw_line_centered(
        rast,
        "T E S T   R O O M S",
        (title_x, title_y),
        header_font_size,
        Sh2TextColor::White,
        true,
    );
    font.draw_line_centered(
        rast,
        "<",
        (prev_x, title_y),
        header_font_size,
        Sh2TextColor::White,
        true,
    );
    font.draw_line_centered(
        rast,
        ">",
        (next_x, title_y),
        header_font_size,
        Sh2TextColor::White,
        true,
    );

    let step_y = test_rooms_row_step_y() * scale_y;
    let base_y = TEST_ROOMS_LIST_START_Y * scale_y;
    let center_panel_x = (vp.x_offset + TEST_ROOMS_PANEL_CENTER_X * scale_x).round() as usize;
    let font_size = (TEST_ROOMS_ROW_FONT_SIZE * scale_y).round().max(10.0) as usize;

    for (idx, room) in TestRoomKind::ALL.iter().enumerate() {
        let y = (base_y + idx as f32 * step_y).round() as usize;
        let is_selected = idx == sm.test_room_index;
        let style = if is_selected {
            Sh2TextColor::White
        } else {
            Sh2TextColor::SilverUnselected
        };
        let label = room.label();
        if is_selected {
            font.draw_line_centered(
                rast,
                label,
                (center_panel_x.saturating_sub(2), y.saturating_sub(2)),
                font_size,
                Sh2TextColor::White,
                false,
            );
        }
        font.draw_line_centered(rast, label, (center_panel_x, y), font_size, style, true);
    }

    let help_x = (vp.x_offset + TEST_ROOMS_HELP_X * scale_x).round() as usize;
    let help_y = (TEST_ROOMS_HELP_Y * scale_y).round() as usize;
    let selected_room = TestRoomKind::ALL
        .get(sm.test_room_index)
        .copied()
        .unwrap_or_default();
    font.draw_line_styled(
        rast,
        selected_room.description(),
        (help_x, help_y),
        font_size,
        Sh2TextColor::White,
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::types::{LaunchTarget, MenuSoundCue, TitlePhase};

    /// Helper: projects a `640 × 480` virtual coordinate into physical pixels of a `win_w × win_h` viewport.
    fn virtual_to_window(vx: f32, vy: f32, win_w: f32, win_h: f32) -> (f32, f32) {
        let (ox, oy, cw, ch) = crate::inventory::ps2_ui_canvas_rect(win_w, win_h);
        (
            ox + vx * cw / TEST_ROOMS_VIRTUAL_W,
            oy + vy * ch / TEST_ROOMS_VIRTUAL_H,
        )
    }

    #[test]
    fn test_all_16_rows_hit_test_across_4_3_16_9_and_hidpi_viewports() {
        let viewports = [
            (640.0, 480.0),   // 4:3 native
            (1280.0, 960.0),  // 4:3 2x DPI
            (1920.0, 1080.0), // 16:9 1080p
            (2560.0, 1440.0), // 16:9 1440p (1.33x / 1.5x DPI)
            (3840.0, 2160.0), // 16:9 4K (2x DPI)
            (3440.0, 1440.0), // 21:9 ultrawide
            (600.0, 1000.0),  // portrait letterboxed
        ];

        for (win_w, win_h) in viewports {
            for idx in 0..TestRoomKind::ALL.len() {
                let rect = test_rooms_row_rect(idx).expect("valid row rect");
                let (vcx, vcy) = rect.center();
                let (mx, my) = virtual_to_window(vcx, vcy, win_w, win_h);
                assert_eq!(
                    hit_test_test_rooms(mx, my, win_w, win_h),
                    Some(TestRoomsHitTarget::Row(idx)),
                    "row {idx} center should hit on {win_w}x{win_h}"
                );
            }

            // Header `<` and `>` arrows
            let (plx, ply) = test_rooms_header_prev_rect().center();
            let (pmx, pmy) = virtual_to_window(plx, ply, win_w, win_h);
            assert_eq!(
                hit_test_test_rooms(pmx, pmy, win_w, win_h),
                Some(TestRoomsHitTarget::HeaderPrev),
                "header '<' should hit on {win_w}x{win_h}"
            );

            let (nlx, nly) = test_rooms_header_next_rect().center();
            let (nmx, nmy) = virtual_to_window(nlx, nly, win_w, win_h);
            assert_eq!(
                hit_test_test_rooms(nmx, nmy, win_w, win_h),
                Some(TestRoomsHitTarget::HeaderNext),
                "header '>' should hit on {win_w}x{win_h}"
            );
        }
    }

    #[test]
    fn test_row_rects_are_contiguous_and_bounded_inside_panel() {
        let count = TestRoomKind::ALL.len();
        assert_eq!(count, 16);
        assert!(test_rooms_row_rect(count).is_none());

        for idx in 0..count {
            let r = test_rooms_row_rect(idx).unwrap();
            assert_eq!(r.x0, TEST_ROOMS_PANEL_LEFT_X);
            assert_eq!(r.x1, TEST_ROOMS_PANEL_RIGHT_X);
            assert!(r.y0 >= 64.0, "row {idx} top must stay inside panel");
            assert!(r.y1 <= 407.0, "row {idx} bottom must stay inside panel");
            if idx + 1 < count {
                let next = test_rooms_row_rect(idx + 1).unwrap();
                assert!(
                    (r.y1 - next.y0).abs() < 1e-4,
                    "rows {idx} and {} must tile contiguously without gaps",
                    idx + 1
                );
            }
        }
    }

    #[test]
    fn test_pillarbox_margins_and_empty_areas_return_none() {
        // 16:9 1920x1080 has 240px black pillarbox margins on left and right
        assert_eq!(hit_test_test_rooms(10.0, 540.0, 1920.0, 1080.0), None);
        assert_eq!(hit_test_test_rooms(1910.0, 540.0, 1920.0, 1080.0), None);
        // Zero-sized viewport guard
        assert_eq!(hit_test_test_rooms(100.0, 100.0, 0.0, 1080.0), None);
        assert_eq!(hit_test_test_rooms(100.0, 100.0, 1920.0, 0.0), None);
        // Description box area (y = 436) is non-interactive
        let (hx, hy) = virtual_to_window(320.0, 436.0, 1920.0, 1080.0);
        assert_eq!(hit_test_test_rooms(hx, hy, 1920.0, 1080.0), None);
        // Center of header title text between '<' and '>' is non-interactive
        let (tx, ty) = virtual_to_window(320.0, 38.0, 1920.0, 1080.0);
        assert_eq!(hit_test_test_rooms(tx, ty, 1920.0, 1080.0), None);
    }

    #[test]
    fn test_hover_click_arrows_and_right_click_state_transitions() {
        let mut sm = TitleStateMachine::new();
        sm.show_phase_immediately(TitlePhase::TestRoomsSelect);
        assert_eq!(sm.test_room_index, 0);

        let (win_w, win_h) = (1920.0, 1080.0);

        // Hover over row 8 (CombatArena) updates selection & returns true
        let r8 = test_rooms_row_rect(8).unwrap().center();
        let (mx8, my8) = virtual_to_window(r8.0, r8.1, win_w, win_h);
        assert!(sm.handle_test_rooms_mouse_move(mx8, my8, win_w, win_h));
        assert_eq!(sm.test_room_index, 8);
        assert_eq!(sm.pending_audio_cue, MenuSoundCue::CursorMove);

        // Re-hovering the same row returns false (no duplicate cursor sound)
        assert!(!sm.handle_test_rooms_mouse_move(mx8, my8, win_w, win_h));

        // Left-clicking `<` steps selection up (8 -> 7) without launching
        let prev = test_rooms_header_prev_rect().center();
        let (pmx, pmy) = virtual_to_window(prev.0, prev.1, win_w, win_h);
        assert_eq!(
            sm.handle_test_rooms_mouse_click(pmx, pmy, win_w, win_h),
            MenuSoundCue::CursorMove
        );
        assert_eq!(sm.test_room_index, 7);
        assert_eq!(sm.phase, TitlePhase::TestRoomsSelect);

        // Left-clicking `>` steps selection down (7 -> 8) without launching
        let next = test_rooms_header_next_rect().center();
        let (nmx, nmy) = virtual_to_window(next.0, next.1, win_w, win_h);
        assert_eq!(
            sm.handle_test_rooms_mouse_click(nmx, nmy, win_w, win_h),
            MenuSoundCue::CursorMove
        );
        assert_eq!(sm.test_room_index, 8);
        assert_eq!(sm.phase, TitlePhase::TestRoomsSelect);

        // Left-clicking empty pillarbox margin does nothing
        assert_eq!(
            sm.handle_test_rooms_mouse_click(10.0, 540.0, win_w, win_h),
            MenuSoundCue::None
        );
        assert_eq!(sm.phase, TitlePhase::TestRoomsSelect);

        // Left-clicking row 15 (StoryStagesAndEndingsRoom) selects & launches it
        let r15 = test_rooms_row_rect(15).unwrap().center();
        let (mx15, my15) = virtual_to_window(r15.0, r15.1, win_w, win_h);
        assert_eq!(
            sm.handle_test_rooms_mouse_click(mx15, my15, win_w, win_h),
            MenuSoundCue::GameStartTransition
        );
        assert_eq!(sm.test_room_index, 15);
        assert_eq!(
            sm.selected_test_room,
            TestRoomKind::StoryStagesAndEndingsRoom
        );
        assert_eq!(
            sm.launch_target,
            LaunchTarget::TestRoom(TestRoomKind::StoryStagesAndEndingsRoom)
        );
        assert_eq!(sm.phase, TitlePhase::TransitionToGame);
        assert!(sm.is_fading_out);

        // Right-clicking while on TestRoomsSelect returns to MainMenu
        sm.show_phase_immediately(TitlePhase::TestRoomsSelect);
        assert_eq!(sm.handle_test_rooms_right_click(), MenuSoundCue::Cancel);
        assert_eq!(sm.phase, TitlePhase::MainMenu);
    }

    #[test]
    fn test_draw_test_rooms_screen_renders_non_empty_pixels() {
        let font = AtlasFont::load_embedded();
        let mut rast = TextRasterizer::new(640, 480);
        let mut sm = TitleStateMachine::new();
        sm.show_phase_immediately(TitlePhase::TestRoomsSelect);
        draw_test_rooms_screen(&sm, &font, &mut rast);
        assert!(rast.pixels.chunks(4).any(|p| p[3] > 0));
    }
}
