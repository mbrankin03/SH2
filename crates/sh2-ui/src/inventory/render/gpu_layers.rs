//! GPU dynamic primitive list for the 1:1 PS2 Status & Inventory screen (`Item/otn_itemmain.c`,
//! `SH2-543`).
//!
//! Moves the per-frame animated Inventory layers (`look_hp` `0x001d9660` tint, `sprite`
//! `0x001d8890` pulsing tab bars, `look_command` `0x001d8f50` eased glow bar, and `item_allay`
//! `0x001d7640` pulsing double-chevron arrows) to `Ui2dRenderer`, drawn strictly behind the cached
//! static Inventory overlay to preserve exact 1:1 Z-order with zero per-frame 4K CPU redraws.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use crate::gpu_primitives::{ui2d_line_segment_tris, Ui2dQuad, Ui2dTri};
use crate::inventory::health_ecg::{
    HealthEcgState, ECG_BASE_COLOR_INTENSITY, STATUS_FINE_OVERLAY_RGBA, STATUS_PC_RED_MAX_ALPHA,
    STATUS_PC_RED_PEAK_RATIO, STATUS_PC_RED_RAMP_SPAN, STATUS_PC_RED_RGB,
    STATUS_PC_RED_START_RATIO, STATUS_SNAPSHOT_H_448, STATUS_SNAPSHOT_W_512, STATUS_SNAPSHOT_X_512,
    STATUS_SNAPSHOT_Y_448,
};
use crate::inventory::widgets::{
    item_allay_brightness, look_command_layer_rgb, sprite_layer_rgb, Ps2Canvas, GLOW_BAR_LAYERS,
    ITEM_ALLAY_OUTLINE_RGB, LOOK_COMMAND_ROW_PITCH, LOOK_COMMAND_X0, LOOK_COMMAND_X1,
    SPRITE_BAR_WIDTH, SPRITE_BAR_X0, SPRITE_BOT_BAR_CY, SPRITE_TOP_BAR_CY,
};
use crate::inventory::{
    corner_button_anchor, CornerButton, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
    CMD_WIN_MOUSE_Y_MIN,
};
use crate::layout::UiAnchor;
use sh2_core::InventoryManager;

/// Dynamic GPU primitives emitted for one frame of the Status & Inventory screen (`SH2-543`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InventoryGpuPrimitives {
    /// Solid-color quads (`look_hp` tint, `sprite` 6-layer bars, `look_command` 6-layer glow).
    pub quads: Vec<Ui2dQuad>,
    /// Solid-color triangles (`item_allay` pulsing double-chevron fills + outlines).
    pub tris: Vec<Ui2dTri>,
}

impl InventoryGpuPrimitives {
    /// Returns `true` when no dynamic quads or triangles are emitted.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty() && self.tris.is_empty()
    }
}

/// Builds the exact 1:1 GPU dynamic draw list for `look_hp`, `sprite`, `look_command`, and
/// `item_allay` in `viewport` pixel coordinates (`SH2-543`).
///
/// Must be rendered **before** the cached static Inventory overlay so header/command text and
/// carousel sprites composite on top in exact `Item/otn_itemmain.c` Z-order.
#[must_use]
pub fn inventory_dynamic_gpu_primitives(
    screen: &InventoryScreen,
    inventory: &InventoryManager,
    snapshot: &InventoryPlayerSnapshot,
    viewport: (usize, usize),
) -> InventoryGpuPrimitives {
    let mut out = InventoryGpuPrimitives::default();
    if !screen.is_open || screen.is_fullscreen_examine() || viewport.0 == 0 || viewport.1 == 0 {
        return out;
    }

    let c = Ps2Canvas::from_viewport_with_mode(viewport.0, viewport.1, screen.ui_layout_mode);

    // 1. `look_hp` (`0x001d9660` / `sh2pc.exe` `0x0046ee66..0x0046f196`) status snapshot tint
    push_look_hp_quads(&mut out.quads, screen, snapshot, viewport);

    // 2. `sprite` (`0x001d8890`, `scolor = 60`): 3 top header bars + 3 bottom nav bars
    let cmd_active = matches!(
        screen.focus,
        InventoryFocus::CommandWindow | InventoryFocus::RadioVolume
    );
    for (col_idx, active) in [(0, false), (1, false), (2, cmd_active)] {
        push_sprite_bar_quads(
            &mut out.quads,
            c,
            UiAnchor::for_3col(col_idx),
            SPRITE_BAR_X0[col_idx],
            SPRITE_TOP_BAR_CY,
            active,
            screen.tab_pulse,
        );
    }
    for (col_idx, btn) in CornerButton::ALL.iter().copied().enumerate() {
        let is_selected = screen.focus == InventoryFocus::Corner(btn);
        push_sprite_bar_quads(
            &mut out.quads,
            c,
            corner_button_anchor(btn),
            SPRITE_BAR_X0[col_idx],
            SPRITE_BOT_BAR_CY,
            is_selected,
            screen.tab_pulse,
        );
    }

    // 3. `look_command` (`0x001d8f50`): eased 6-layer green-teal command highlight bar
    if screen.focus != InventoryFocus::RadioVolume && screen.command_glow > 0.0 {
        let cmds: Cow<'_, [crate::inventory::ItemCommand]> =
            if screen.focus == InventoryFocus::CommandWindow {
                Cow::Borrowed(screen.active_commands.as_slice())
            } else if let Some(id) = screen.selected_item_id() {
                Cow::Owned(screen.commands_for_item(id, inventory, snapshot))
            } else {
                Cow::Borrowed(&[])
            };
        if !cmds.is_empty() {
            let font_px = ((28.0 * c.sy).round() as usize).max(12);
            let half_font_448 = (font_px as f32 / c.sy) * 0.5;
            let bar_cy_448 = CMD_WIN_MOUSE_Y_MIN
                + half_font_448
                + screen.command_cursor_y * LOOK_COMMAND_ROW_PITCH;
            push_look_command_quads(&mut out.quads, c, bar_cy_448, screen.command_glow);
        }
    }

    // 4. `item_allay` (`0x001d7640`): pulsing double-chevron L/R arrows flanking carousel reticle
    if screen.owned_items.len() > 1 && (screen.arrow_fade as i32) > 0 {
        push_item_allay_tris(&mut out.tris, c, screen.arrow_pulse, screen.arrow_fade);
    }

    out
}

fn push_look_hp_quads(
    quads: &mut Vec<Ui2dQuad>,
    screen: &InventoryScreen,
    snapshot: &InventoryPlayerSnapshot,
    viewport: (usize, usize),
) {
    let (x0, y0, w, h) = if screen.ui_layout_mode.is_responsive_widescreen() {
        let (fx, fy, fw, fh) = HealthEcgState::snapshot_viewport_rect_with_mode(
            viewport.0 as f32,
            viewport.1 as f32,
            screen.ui_layout_mode,
        );
        (
            fx.round().max(0.0),
            fy.round().max(0.0),
            fw.round().max(1.0),
            fh.round().max(1.0),
        )
    } else {
        let sx = viewport.0 as f32 / 512.0;
        let sy = viewport.1 as f32 / 480.0;
        (
            (STATUS_SNAPSHOT_X_512 * sx).round(),
            ((STATUS_SNAPSHOT_Y_448 + 16.0) * sy).round(),
            (STATUS_SNAPSHOT_W_512 * sx).round().max(1.0),
            (STATUS_SNAPSHOT_H_448 * sy).round().max(1.0),
        )
    };
    let x1 = x0 + w;
    let y1 = y0 + h;

    let ratio = if snapshot.max_hp > 0.0 {
        (snapshot.hp / snapshot.max_hp).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let pulse = screen.health_ecg.pulse_brightness;
    let dim_a = (255.0 - ECG_BASE_COLOR_INTENSITY * pulse)
        .round()
        .clamp(0.0, 255.0) as u8;
    if dim_a > 0 {
        quads.push(Ui2dQuad::solid(x0, y0, x1, y1, [0, 0, 0, dim_a]));
    }

    if ratio >= 1.0 {
        quads.push(Ui2dQuad::solid(x0, y0, x1, y1, STATUS_FINE_OVERLAY_RGBA));
    } else if ratio < STATUS_PC_RED_START_RATIO {
        let red_factor = if ratio < STATUS_PC_RED_PEAK_RATIO {
            1.0
        } else {
            ((STATUS_PC_RED_START_RATIO - ratio) / STATUS_PC_RED_RAMP_SPAN).clamp(0.0, 1.0)
        };
        let tint_a = (red_factor * pulse * STATUS_PC_RED_MAX_ALPHA)
            .round()
            .clamp(0.0, 255.0) as u8;
        if tint_a > 0 {
            quads.push(Ui2dQuad::solid(
                x0,
                y0,
                x1,
                y1,
                [
                    STATUS_PC_RED_RGB[0],
                    STATUS_PC_RED_RGB[1],
                    STATUS_PC_RED_RGB[2],
                    tint_a,
                ],
            ));
        }
    }
}

fn push_sprite_bar_quads(
    quads: &mut Vec<Ui2dQuad>,
    c: Ps2Canvas,
    anchor: UiAnchor,
    x0_512: f32,
    cy_448: f32,
    active: bool,
    tab_pulse: f32,
) {
    let strip_h = c.sy.ceil().max(1.0);
    for i in 0..GLOW_BAR_LAYERS {
        let [r, g, b] = sprite_layer_rgb(i, active, tab_pulse);
        let taper = ((i * i) / 10) as f32;
        let lx0 = c.anchor_xi(anchor, x0_512 + taper) as f32;
        let lx1 = c.anchor_xi(anchor, x0_512 + SPRITE_BAR_WIDTH - taper) as f32;
        if lx1 <= lx0 {
            continue;
        }
        let rgba = [r, g, b, 255];
        let y_pos = c.yi(cy_448 + i as f32) as f32;
        let y_neg = c.yi(cy_448 - i as f32 - 1.0) as f32;
        quads.push(Ui2dQuad::solid(lx0, y_pos, lx1, y_pos + strip_h, rgba));
        quads.push(Ui2dQuad::solid(lx0, y_neg, lx1, y_neg + strip_h, rgba));
    }
}

fn push_look_command_quads(quads: &mut Vec<Ui2dQuad>, c: Ps2Canvas, center_y_448: f32, glow: f32) {
    if (glow.round() as i32) <= 0 {
        return;
    }
    let strip_h = c.sy.ceil().max(1.0);
    for i in 0..GLOW_BAR_LAYERS {
        let [r, g, b] = look_command_layer_rgb(i, glow);
        if g == 0 && b == 0 {
            continue;
        }
        let taper = ((i * i) / 10) as f32;
        let lx0 = c.anchor_xi(UiAnchor::Right, LOOK_COMMAND_X0 + taper) as f32;
        let lx1 = c.anchor_xi(UiAnchor::Right, LOOK_COMMAND_X1 - taper) as f32;
        if lx1 <= lx0 {
            continue;
        }
        let rgba = [r, g, b, 255];
        let y_pos = c.yi(center_y_448 + i as f32) as f32;
        let y_neg = c.yi(center_y_448 - i as f32 - 1.0) as f32;
        quads.push(Ui2dQuad::solid(lx0, y_pos, lx1, y_pos + strip_h, rgba));
        quads.push(Ui2dQuad::solid(lx0, y_neg, lx1, y_neg + strip_h, rgba));
    }
}

fn push_item_allay_tris(tris: &mut Vec<Ui2dTri>, c: Ps2Canvas, pulse_phase: f32, fade: f32) {
    let lum = item_allay_brightness(pulse_phase);
    let fill_a = (fade * 2.0).round().clamp(0.0, 255.0) as u8;
    let outline_a = (fade * 5.0 * 2.0).round().clamp(0.0, 255.0) as u8;
    let fill_rgba = [lum, lum, lum, fill_a];
    let outline_rgba = [
        ITEM_ALLAY_OUTLINE_RGB[0],
        ITEM_ALLAY_OUTLINE_RGB[1],
        ITEM_ALLAY_OUTLINE_RGB[2],
        outline_a,
    ];
    let chevrons: [[(f32, f32); 3]; 4] = [
        [(78.0, -11.0), (78.0, 11.0), (95.0, 0.0)],
        [(95.0, -11.0), (95.0, 11.0), (112.0, 0.0)],
        [(-78.0, -11.0), (-78.0, 11.0), (-95.0, 0.0)],
        [(-95.0, -11.0), (-95.0, 11.0), (-112.0, 0.0)],
    ];
    let thickness = (c.sy * 0.75).round().max(1.0);
    for tri in chevrons {
        let p0 = c.centered(tri[0].0, tri[0].1);
        let p1 = c.centered(tri[1].0, tri[1].1);
        let p2 = c.centered(tri[2].0, tri[2].1);
        tris.push(Ui2dTri::solid(
            [p0.0, p0.1],
            [p1.0, p1.1],
            [p2.0, p2.1],
            fill_rgba,
        ));
        tris.extend_from_slice(&ui2d_line_segment_tris(p0, p1, thickness, outline_rgba));
        tris.extend_from_slice(&ui2d_line_segment_tris(p1, p2, thickness, outline_rgba));
        tris.extend_from_slice(&ui2d_line_segment_tris(p2, p0, thickness, outline_rgba));
    }
}
