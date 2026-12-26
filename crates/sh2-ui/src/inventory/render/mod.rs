//! 1:1 PS2 Status & Inventory renderer (`Item/otn_itemmain.c` in `SLUS_202.28`).
//!
//! All layout coordinates are expressed directly in Silent Hill 2's native `512x448` PS2 logical
//! coordinate space centered inside a 4:3 canvas (`ps2_ui_canvas_rect`) so every element matches
//! `SLUS_202.28` and `CommandWindowMouseFix.cpp` 1:1 without horizontal stretching on 16:9/21:9:
//! - **Top-left `Status` 3D snapshot (`look_hp` @ `0x001d9660`):**
//!   `(-230, -175)..(-90, -70)` centered → `(26, 49, 140, 105)` in `512x448`, with neutral-to-red
//!   modulation and `10 - 10*(hp/max)` randomized 2px glitch scanlines.
//! - **6-layer tapering cyan-blue header/footer bars (`sprite` @ `0x001d8890`, `scolor = 60`):**
//!   3 columns of width `140` at `x0 = 26, 186, 346`, top `y = 35`, bottom `y = 413`, pulsing
//!   toward bright white-cyan exclusively on the active tab.
//! - **Top headers (`font_print` @ `0x001d5cb4..0x001d5cfc`, `y = 0x32 = 50`):**
//!   `Status`, `Equipment`, `Command`.
//! - **Command list (`look_command` @ `0x001d8f50` & `look_volume` @ `0x001d9480`):**
//!   `x = 0x168 = 360`, `26.0` px row pitch, full 140px (`346..486`) 6-layer green-teal eased glow
//!   bar, and 16-bar green Radio volume meter in `InventoryFocus::RadioVolume`.
//! - **7-slot circular carousel (`item_position` @ `0x001d3270`, `lookline` @ `0x001d6c30`,
//!   `item_allay` @ `0x001d7640`, `stock_line` @ `0x001da170`, `look_combine` @ `0x001da490`):**
//!   floating `itemmenu2.tex` sprites framed by the single `RGB(48,96,240)` reticle + active
//!   L-bracket corners, pulsing double-chevron L/R arrows, `0xffa0a0a0` flanking bars for bare
//!   counts and Flashlight/Radio `"ON"`/`"OFF"` badges, and 3 green-tinted combine preview slots.
//! - **Item Name (`0x14 = 20, 0x145 = 325`) & Multi-Line Description (`0x2d = 45, 0x168 = 360`)**
//!   from `font_print` (`0x001d5b50..0x001d5b90`).
//! - **Bottom navigation row (`font_print` @ `0x001d5c50..0x001d5ca8`, `y = 0x1ac = 428`):**
//!   `Option`, `Map`, `Memo`.

mod overlays;
mod panels;

use crate::atlas_font::AtlasFont;
use crate::fingerprint::UiFingerprintHasher;
use crate::font::TextRasterizer;
use crate::inventory::widgets::{draw_look_combine, Ps2Canvas};
use crate::inventory::{ExaminePhase, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen};
use overlays::{
    draw_bottom_nav_bar, draw_examine_overlay, draw_inline_examine_popup, draw_item_footer,
};
use panels::{
    draw_carousel_arc, draw_command_column, draw_equipped_weapon_panel, draw_top_headers,
};
use sh2_core::InventoryManager;

/// Command list text X in `512x448` space (`font_print` `0x001d5e14`: `0x168 = 360`).
const COMMAND_TEXT_X: f32 = 360.0;

/// Formats a `u32` into a stack buffer with zero heap allocation.
#[inline]
fn fmt_u32_stack(mut val: u32, buf: &mut [u8; 16]) -> &str {
    let mut i = buf.len();
    if val == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while val > 0 {
            i -= 1;
            buf[i] = b'0' + (val % 10) as u8;
            val /= 10;
        }
    }
    std::str::from_utf8(&buf[i..]).unwrap_or("0")
}

/// Computes a deterministic 64-bit state fingerprint for [`draw_inventory_screen`] (`SH2-177`).
///
/// Captures every field affecting rendered pixels: carousel selection & animation offset,
/// focus zone & reticle/trail rects, command list & glow, health ECG sweep/pulse/static frame,
/// examine overlay phase/dim/popup rect, fade scrim, player snapshot, and texture identities.
#[must_use]
pub fn inventory_render_fingerprint(
    screen: &InventoryScreen,
    inventory: &InventoryManager,
    snapshot: &InventoryPlayerSnapshot,
    item_atlas_rgba: Option<(&[u8], usize, usize)>,
    examine_tex_rgba: Option<(&[u8], usize, usize)>,
    viewport: (usize, usize),
) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x494E_5645_4E54_4F52);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_bool(screen.is_open);
    h.write_usize(
        screen
            .localized_messages
            .as_ref()
            .map_or(0, |m| std::sync::Arc::as_ptr(m) as usize),
    );
    // When full-screen Item Examine is active (`screen.is_fullscreen_examine()`), the underlying
    // inventory carousel, ECG pulse, and command glow are completely occluded behind the opaque
    // black examine backdrop. Hashing only examine-visible fields avoids dirtying the UI cache
    // every frame and eliminates 4K CPU rasterization stalls on static examine screens (`SH2-405`).
    if screen.is_fullscreen_examine() {
        h.write_u8(0xEE);
        h.write_usize(screen.examine_page);
        h.write_u8(screen.examine_phase as u8);
        h.write_f32(screen.examine_rgb);
        for v in screen.examine_popup_rect {
            h.write_f32(v);
        }
        h.write_u8(screen.examine_coin_side);
        h.write_f32(screen.screen_fade_alpha);
        if let Some(sel_id) = screen.selected_item_id() {
            h.write_u8(sel_id);
        }
        h.write_opt_texture(examine_tex_rgba);
        return h.finish();
    }
    h.write_usize(screen.owned_items.len());
    h.write_bytes(&screen.owned_items);
    h.write_usize(screen.selected_index);
    match screen.focus {
        InventoryFocus::Carousel => h.write_u8(0),
        InventoryFocus::CommandWindow => h.write_u8(1),
        InventoryFocus::CombineTarget => h.write_u8(2),
        InventoryFocus::ExamineOverlay => h.write_u8(3),
        InventoryFocus::RadioVolume => h.write_u8(4),
        InventoryFocus::Corner(btn) => {
            h.write_u8(5);
            h.write_u8(btn as u8);
        }
    }
    h.write_usize(screen.active_commands.len());
    for &cmd in &screen.active_commands {
        h.write_u8(cmd as u8);
    }
    h.write_usize(screen.command_index);
    for slot in screen.combine_slots {
        h.write_u8(slot.unwrap_or(0));
    }
    h.write_f32(screen.combine_fade);
    h.write_f32(screen.selected_scale);
    h.write_f32(screen.arrow_pulse);
    h.write_f32(screen.arrow_fade);
    h.write_f32(screen.tab_pulse);
    h.write_f32(screen.command_cursor_y);
    h.write_f32(screen.command_glow);
    h.write_u8(screen.radio_volume);
    h.write_f32(screen.health_ecg.sweep_x);
    h.write_f32(screen.health_ecg.pulse_timer);
    h.write_f32(screen.health_ecg.pulse_brightness);
    h.write_u32(screen.health_ecg.static_frame);
    match screen.status_toast.as_deref() {
        Some(t) => {
            h.write_u8(1);
            h.write_str(t);
        }
        None => h.write_u8(0),
    }
    match screen.system_message_id {
        Some(id) => {
            h.write_u8(1);
            h.write_usize(id);
        }
        None => h.write_u8(0),
    }
    match screen.map_too_dark_message.as_deref() {
        Some(msg) => {
            h.write_u8(1);
            h.write_str(msg);
        }
        None => h.write_u8(0),
    }
    h.write_usize(screen.examine_page);
    h.write_u8(screen.examine_phase as u8);
    h.write_f32(screen.examine_rgb);
    for v in screen.examine_popup_rect {
        h.write_f32(v);
    }
    h.write_u8(screen.examine_coin_side);
    h.write_f32(screen.carousel_anim_offset);
    for v in screen.focus_rect {
        h.write_f32(v);
    }
    for v in screen.prev_focus_rect {
        h.write_f32(v);
    }
    h.write_f32(screen.screen_fade_alpha);
    h.write_f32(snapshot.hp);
    h.write_f32(snapshot.max_hp);
    h.write_u8(snapshot.equipped_weapon_item_id.unwrap_or(0));
    h.write_u32(snapshot.equipped_magazine_rounds.unwrap_or(u32::MAX));
    h.write_bool(snapshot.flashlight_on);
    h.write_bool(snapshot.radio_on);
    h.write_u8(snapshot.radio_volume);
    h.write_bool(snapshot.has_any_memo);
    if let Some(sel_id) = screen.selected_item_id() {
        h.write_u8(sel_id);
        h.write_u16(inventory.count(sel_id));
    }
    h.write_opt_texture(item_atlas_rgba);
    h.write_opt_texture(examine_tex_rgba);
    h.finish()
}

/// Renders the authentic 1:1 PS2 Status & Inventory screen onto `rasterizer`.
///
/// The rasterizer begins fully transparent so the frozen 3D gameplay snapshot blitted into
/// `HealthEcgState::snapshot_viewport_rect` remains visible inside the top-left `Status` box
/// while `look_hp` applies its health modulation and glitch scanlines over it.
#[allow(clippy::too_many_arguments)]
pub fn draw_inventory_screen(
    screen: &InventoryScreen,
    inventory: &InventoryManager,
    snapshot: &InventoryPlayerSnapshot,
    item_atlas_rgba: Option<(&[u8], usize, usize)>,
    examine_tex_rgba: Option<(&[u8], usize, usize)>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    if !screen.is_open {
        return;
    }

    let c = Ps2Canvas::from_viewport(rasterizer.width, rasterizer.height);

    // Fullscreen `examine_main` (`0x001d3a00`, `command_kind == 9`: Letter from Mary, Laura's Letter,
    // Rebirth books) renders exclusively on pure black. Inline popup (`command_kind == 0xb/8`: Photo of
    // Mary, etc.) keeps the Inventory screen visible underneath and draws the `200x200` framed popup on top.
    if screen.focus == InventoryFocus::ExamineOverlay
        && matches!(
            screen.examine_phase,
            ExaminePhase::FullscreenInspect | ExaminePhase::FullscreenReading
        )
    {
        draw_examine_overlay(screen, examine_tex_rgba, font, rasterizer, c);
        return;
    }

    // 1. Top-left `Status` health modulation + glitch scanlines (`look_hp` `0x001d9660`)
    screen
        .health_ecg
        .draw_snapshot_tint(snapshot.hp, snapshot.max_hp, rasterizer);

    // 2. Top row headers with 6-layer tapering cyan-blue bars (`sprite` `0x001d8890`)
    draw_top_headers(screen, font, rasterizer, c);

    // 3. Equipped weapon icon from `itemmenu2.tex` + bare ammo count flanked by `stock_line`
    draw_equipped_weapon_panel(snapshot, item_atlas_rgba, font, rasterizer, c);

    // 4. Command list with eased 6-layer green-teal glow (`look_command` `0x001d8f50`) or
    //    16-bar green Radio volume meter (`look_volume` `0x001d9480`)
    draw_command_column(screen, inventory, snapshot, font, rasterizer, c);

    // 5. 7-slot floating `itemmenu2.tex` carousel, `lookline` reticle + L-brackets,
    //    `item_allay` double-chevron arrows, and `stock_line` counts / ON-OFF badges
    draw_carousel_arc(
        screen,
        inventory,
        snapshot,
        item_atlas_rgba,
        font,
        rasterizer,
        c,
    );

    // 6. 3 green-tinted combine preview slots at bottom-right (`look_combine` `0x001da490`)
    draw_look_combine(
        rasterizer,
        c,
        screen.combine_slots,
        screen.combine_fade,
        item_atlas_rgba,
    );

    // 7. Item Name (`20, 325`) & Multi-Line Description (`45, 360`) from `font_print` (`0x001d5b50`)
    draw_item_footer(screen, font, rasterizer, c);

    // 8. Bottom navigation row with 6-layer tapering cyan-blue bars (`sprite` `0x001d8890`)
    draw_bottom_nav_bar(screen, snapshot, font, rasterizer, c);

    // 9. Inline `200x200` Examine Popup (`sh2pc.exe` `FUN_0046af30` `case 0xc`: Photo of Mary, etc.)
    if screen.focus == InventoryFocus::ExamineOverlay
        && matches!(
            screen.examine_phase,
            ExaminePhase::InlinePopup | ExaminePhase::InlineClosing
        )
    {
        draw_inline_examine_popup(screen, item_atlas_rgba, examine_tex_rgba, rasterizer, c);
    }

    // 10. Inventory fade-in / fade-out scrim (`SLUS_202.28` `itemmain` `0x001cdb40` & `item_fade_out` `0x001db0e0`)
    if screen.screen_fade_alpha > 0.001 {
        let a = (screen.screen_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        rasterizer.fill_rect(0, 0, rasterizer.width, rasterizer.height, [0, 0, 0, a]);
    }
}

#[cfg(test)]
mod tests;
