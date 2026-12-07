//! Multi-floor elevator floor-selection HUD (`SH2-254`).
//!
//! Renders the interactive floor-select button list and highlighted cursor frame tinted using
//! `sh2pc.exe` `FUN_004a2a50` (`0x004a2e29..0x004a2e78`) / `ElevatorCursorColorFix.cpp`
//! (`MultiFloorElevatorPanel::cursor_color.gs_tint_rgb()`).

use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

/// Converts a PS2 GS 128-based RGB tint (`0x00RRGGBB`, where `0x80` = 1.0 unity modulation in
/// `sh2pc.exe` `FUN_004a2a50` `0x004a2e29..0x004a2e78`) into an 8-bit `[R, G, B, alpha]` color.
#[must_use]
pub const fn gs_tint_to_rgba(gs_rgb: u32, alpha: u8) -> [u8; 4] {
    const fn scale_ch(ch: u32) -> u8 {
        let v = ch * 2;
        if v > 255 {
            255
        } else {
            v as u8
        }
    }
    let r = scale_ch((gs_rgb >> 16) & 0xff);
    let g = scale_ch((gs_rgb >> 8) & 0xff);
    let b = scale_ch(gs_rgb & 0xff);
    [r, g, b, alpha]
}

const fn floor_label(floor: ElevatorFloor) -> &'static str {
    match floor {
        ElevatorFloor::Roof => "RF",
        ElevatorFloor::Floor3 => "3F",
        ElevatorFloor::Floor2 => "2F",
        ElevatorFloor::Floor1 => "1F",
        ElevatorFloor::Basement1 => "B1",
    }
}

const fn elevator_title(kind: ElevatorKind) -> &'static str {
    match kind {
        ElevatorKind::HospitalNormal => "HOSPITAL ELEVATOR",
        ElevatorKind::HospitalOtherworld => "ELEVATOR",
        ElevatorKind::HotelEmployee => "EMPLOYEE ELEVATOR",
    }
}

/// Draws the live campaign [`MultiFloorElevatorPanel`] floor-selection overlay into `rast`.
pub fn draw_elevator_panel_hud(
    panel: &MultiFloorElevatorPanel,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let w = rast.width;
    let h = rast.height;
    if w < 160 || h < 120 {
        return;
    }

    let scale = (h as f32 / 720.0).max(0.5);
    let sp = |v: f32| (v * scale).round().max(1.0) as usize;
    let panel_w = (w / 4).clamp(sp(240.0), sp(340.0));
    let floors = panel.available_floors();
    let row_h = sp(46.0);
    let header_h = sp(48.0);
    let footer_h = sp(34.0);
    let panel_h = header_h + floors.len() * row_h + footer_h + sp(16.0);
    let x0 = w.saturating_sub(panel_w).saturating_sub(w / 14);
    let y0 = h.saturating_sub(panel_h) / 2;

    let tint_border = gs_tint_to_rgba(panel.cursor_color.gs_tint_rgb(), 245);
    let tint_fill = gs_tint_to_rgba(panel.cursor_color.gs_tint_rgb(), 72);

    // Translucent dark slate backing box
    rast.fill_rect(x0, y0, panel_w, panel_h, [10, 12, 16, 210]);
    rast.draw_rect_outline(x0, y0, panel_w, panel_h, sp(2.0), [140, 145, 155, 190]);

    // Header title
    font.draw_line_centered(
        rast,
        elevator_title(panel.kind),
        (x0 + panel_w / 2, y0 + sp(14.0)),
        sp(20.0),
        Sh2TextColor::White,
        true,
    );

    // Floor button rows
    let pad_x = sp(18.0);
    let row_gap = sp(8.0);
    for (idx, &floor) in floors.iter().enumerate() {
        let ry = y0 + header_h + idx * row_h;
        let rx = x0 + pad_x;
        let rw = panel_w.saturating_sub(pad_x * 2);
        let rh = row_h.saturating_sub(row_gap);
        let selected = idx == panel.cursor_index;
        let is_current = floor == panel.current_floor;

        if selected {
            rast.fill_rect(rx, ry, rw, rh, tint_fill);
            rast.draw_rect_outline(rx, ry, rw, rh, sp(3.0), tint_border);
        } else {
            rast.fill_rect(rx, ry, rw, rh, [24, 28, 34, 180]);
            rast.draw_rect_outline(rx, ry, rw, rh, sp(1.0), [90, 96, 108, 160]);
        }

        let label = if is_current {
            format!("{}  [CURRENT]", floor_label(floor))
        } else {
            floor_label(floor).to_string()
        };
        let color = if selected {
            tint_border
        } else {
            [215, 220, 228, 235]
        };
        font.draw_line(
            rast,
            &label,
            (rx + pad_x, ry + row_gap),
            sp(22.0),
            color,
            true,
        );
    }

    // Controls footer
    let fy = y0 + panel_h - footer_h + sp(4.0);
    font.draw_line_centered(
        rast,
        "UP/DOWN: Floor   E: Press   BKSP: Exit",
        (x0 + panel_w / 2, fy),
        sp(15.0),
        Sh2TextColor::MutedFooter,
        true,
    );
}
