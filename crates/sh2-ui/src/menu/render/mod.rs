//! Authentic 4:3-scaled Title Screen, Scenario, Side-by-Side Difficulty, Credits, and Test Room
//! rasterization (`SLUS_202.28` `Event/title.c` `0x001c3490..0x001c45a0` & `sh2pc.exe` `0x00496950..0x00497960`).
//!
//! Coordinate space:
//! - Centered PS2/PC virtual space `[-256..+256] × [-224..+224]` (512×448) mapped into a 4:3
//!   pillarboxed viewport inside any target [`TextRasterizer`] resolution.

mod subscreens;

use super::state::TitleStateMachine;
pub use super::test_rooms::draw_test_rooms_screen;
use super::types::{MainMenuOption, TitlePhase};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::button_atlas::{AuthenticButtonSprite, ButtonSpriteSheet};
use crate::font::TextRasterizer;
pub use subscreens::{draw_difficulty_selection, draw_scenario_selection};

/// Virtual 4:3 viewport projection mapping centered PS2 512×448 coordinates (`[-256..+256]`,
/// `[-224..+224]`) into pixel coordinates inside `rast`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Viewport43 {
    pub(super) center_x: f32,
    pub(super) center_y: f32,
    pub(super) scale_x: f32,
    pub(super) scale_y: f32,
    pub(super) x_offset: f32,
    pub(super) base_w: f32,
}

impl Viewport43 {
    pub(super) fn from_rasterizer(rast: &TextRasterizer) -> Self {
        let w = rast.width as f32;
        let h = rast.height as f32;
        let target_4_3_w = h * (4.0 / 3.0);
        let (x_offset, base_w) = if target_4_3_w <= w {
            ((w - target_4_3_w) * 0.5, target_4_3_w)
        } else {
            (0.0, w)
        };
        Self {
            center_x: x_offset + base_w * 0.5,
            center_y: h * 0.5,
            scale_x: base_w / 512.0,
            scale_y: h / 448.0,
            x_offset,
            base_w,
        }
    }

    /// Maps centered PS2 512×448 `(cx, cy)` to screen pixel `(px, py)`.
    fn centered_to_px(&self, cx: f32, cy: f32) -> (i32, i32) {
        (
            (self.center_x + cx * self.scale_x).round() as i32,
            (self.center_y + cy * self.scale_y).round() as i32,
        )
    }

    /// Scales a 2048×2048 HD `start01e.tex` sprite (4× PS2 512×512 texels) into target pixels.
    fn hd_sprite_scale(&self) -> f32 {
        self.scale_y * 0.25
    }
}

/// Computes the exact `(tint_rgba, screen_viewport)` for GPU-composited rendering of the
/// enhanced `SILENT HILL 2` pulsing title logo (`TitleSpr[0]` in `start01e.tex`, `2048×384`)
/// locked pixel-for-pixel onto `sh2e/pic/etc/start00.tex` (`2732×2048`).
///
/// Uses `SLUS_202.28` `TitleSprChgColor[0]` (`0x0033baa0`, `titleDrawTitle` `0x001c3490`,
/// `titleChangeColor` `0x001c4740`, `7.5 s` period) so the 4K title screen composites at 240 Hz
/// on the GPU with zero per-frame CPU rasterization (`SH2-385`).
#[must_use]
pub fn pulsing_title_logo_gpu_params(
    elapsed_timer: f32,
    bg_uv_rect: (f32, f32, f32, f32),
    bg_vp: (f32, f32, f32, f32),
) -> ([f32; 4], (f32, f32, f32, f32)) {
    // `SLUS_202.28` `TitleSprChgColor[0]` (`0x0033baa0`, `titleDrawTitle` `0x001c3490`,
    // `titleChangeColor` `0x001c4740`): `start_rgba = (255, 255, 255, 128)`,
    // `end_rgba = (38, 38, 38, 8)` (PS2 GS `0..=128` alpha), `period = 7.5 s`.
    const PERIOD_SECS: f32 = 7.5;
    const START_RGB: f32 = 255.0;
    const END_RGB: f32 = 38.0;
    const START_ALPHA_GS: f32 = 128.0;
    const END_ALPHA_GS: f32 = 8.0;
    let phase = (elapsed_timer % PERIOD_SECS) / PERIOD_SECS;
    let s = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    let rgb = (START_RGB + s * (END_RGB - START_RGB)) / START_RGB;
    let alpha = (START_ALPHA_GS + s * (END_ALPHA_GS - START_ALPHA_GS)) / START_ALPHA_GS;

    let (u0, v0, u1, v1) = bg_uv_rect;
    let du = (u1 - u0).max(1e-4);
    let dv = (v1 - v0).max(1e-4);
    let norm_x = ((342.0 / 2732.0) - u0) / du;
    let norm_w = (2048.0 / 2732.0) / du;
    let norm_y = ((566.5 / 2048.0) - v0) / dv;
    let norm_h = (528.0 / 2048.0) / dv;

    let (bg_x, bg_y, bg_w, bg_h) = bg_vp;
    let logo_vp = (
        bg_x + norm_x * bg_w,
        bg_y + norm_y * bg_h,
        norm_w * bg_w,
        norm_h * bg_h,
    );
    ([rgb, rgb, rgb, alpha], logo_vp)
}

/// Draws the animated `SILENT HILL 2` title logo overlay (`TitleSpr[0]` in `start01e.tex`)
/// locked pixel-for-pixel onto `sh2e/pic/etc/start00.tex` (`2732×2048`) at any window aspect.
///
/// Uses `SLUS_202.28` `titleDrawTitle` (`0x001c3490`) & `titleChangeColor` (`0x001c4740`, `7.5s` period).
pub fn draw_pulsing_title_logo_for_bg(
    sm: &TitleStateMachine,
    atlas: &ButtonSpriteSheet,
    rast: &mut TextRasterizer,
    bg_uv_rect: (f32, f32, f32, f32),
    bg_vp: (f32, f32, f32, f32),
    ui_vp: (f32, f32, f32, f32),
) {
    draw_pulsing_title_logo_with_style(sm, atlas, rast, bg_uv_rect, bg_vp, ui_vp, true);
}

/// Draws the animated `SILENT HILL 2` title logo overlay (`TitleSpr[0]` in `start01e.tex` or
/// `sh2e/ps2/etc/start01.tex`) locked pixel-for-pixel onto either `sh2e/pic/etc/start00.tex`
/// (`enhanced_style == true`) or `sh2e/ps2/etc/start00.tex` (`enhanced_style == false`).
pub fn draw_pulsing_title_logo_with_style(
    sm: &TitleStateMachine,
    atlas: &ButtonSpriteSheet,
    rast: &mut TextRasterizer,
    bg_uv_rect: (f32, f32, f32, f32),
    bg_vp: (f32, f32, f32, f32),
    ui_vp: (f32, f32, f32, f32),
    enhanced_style: bool,
) {
    // `SLUS_202.28` `TitleSprChgColor[0]` (`0x0033baa0`, `titleDrawTitle` `0x001c3490`,
    // `titleChangeColor` `0x001c4740`): `start_rgba = (255, 255, 255, 128)`,
    // `end_rgba = (38, 38, 38, 8)` (PS2 GS `0..=128` alpha), `period = 7.5 s`.
    // `SLUS_202.28` `TitleSprChgColor[0]` (`0x0033baa0`, `titleDrawTitle` `0x001c3490`,
    // `titleChangeColor` `0x001c4740`): `start_rgba = (255, 255, 255, 128)`,
    // `end_rgba = (38, 38, 38, 8)` (PS2 GS `0..=128` alpha), `period = 7.5 s`.
    const PERIOD_SECS: f32 = 7.5;
    const START_RGB: f32 = 255.0;
    const END_RGB: f32 = 38.0;
    const START_ALPHA_GS: f32 = 128.0;
    const END_ALPHA_GS: f32 = 8.0;
    let phase = (sm.elapsed_timer % PERIOD_SECS) / PERIOD_SECS;
    // Smooth periodic cycle `0 -> 1 -> 0` over `7.5 s` between `TitleSprChgColor[0]` endpoints.
    let s = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    let rgb = (START_RGB + s * (END_RGB - START_RGB)) / START_RGB;
    let alpha = (START_ALPHA_GS + s * (END_ALPHA_GS - START_ALPHA_GS)) / START_ALPHA_GS;

    let (u0, v0, u1, v1) = bg_uv_rect;
    let du = (u1 - u0).max(1e-4);
    let dv = (v1 - v0).max(1e-4);

    let (sprite, norm_x, norm_w, norm_y, norm_h, src_w, src_h) = if enhanced_style {
        // Measured directly from `sh2e/pic/etc/start00.tex` (`2732×2048`, black logo `x=421..2310, y=606..1062`,
        // glyph height `456px`) vs `start01e.tex` (`2048×384`, white logo `x=82..1972, y=29..365`, glyph height `336px`).
        (
            AuthenticButtonSprite::TitleLogo,
            ((342.0 / 2732.0) - u0) / du,
            (2048.0 / 2732.0) / du,
            ((566.5 / 2048.0) - v0) / dv,
            (528.0 / 2048.0) / dv,
            2048.0f32,
            384.0f32,
        )
    } else {
        // Measured directly from `sh2e/ps2/etc/start00.tex` (`512×512`, dark logo `x=19..491, y=150..220`)
        // vs `sh2e/ps2/etc/start01.tex` (`512×96`, white logo `x=17..490, y=12..83`).
        let (ow, oh) = if atlas.orig_logo_rgba.is_some() {
            (
                atlas.orig_logo_width.min(512) as f32,
                atlas.orig_logo_height.min(96) as f32,
            )
        } else {
            (2048.0, 244.0)
        };
        (
            AuthenticButtonSprite::TitleLogoOriginal,
            ((2.0 / 512.0) - u0) / du,
            1.0 / du,
            ((138.0 / 512.0) - v0) / dv,
            (96.0 / 512.0) / dv,
            ow,
            oh,
        )
    };

    let (bg_x, bg_y, bg_w, bg_h) = bg_vp;
    let (ui_x, ui_y, ui_w, ui_h) = ui_vp;
    let ui_w = ui_w.max(1.0);
    let ui_h = ui_h.max(1.0);

    // Map exact screen-space logo rect inside `bg_vp` into `ui_vp` (`rast` pixel space).
    let logo_screen_x = bg_x + norm_x * bg_w;
    let logo_screen_y = bg_y + norm_y * bg_h;
    let logo_screen_w = norm_w * bg_w;
    let logo_screen_h = norm_h * bg_h;

    let rast_w = rast.width as f32;
    let rast_h = rast.height as f32;
    let lx = (((logo_screen_x - ui_x) / ui_w) * rast_w).round() as i32;
    let ly = (((logo_screen_y - ui_y) / ui_h) * rast_h).round() as i32;
    let scale_x = ((logo_screen_w / ui_w) * rast_w) / src_w;
    let scale_y = ((logo_screen_h / ui_h) * rast_h) / src_h;

    atlas.blit_sprite_xy(
        sprite,
        &mut rast.pixels,
        rast.width,
        rast.height,
        lx,
        ly,
        scale_x,
        scale_y,
        [rgb, rgb, rgb, alpha],
    );
}

/// Draws the authentic title screen text/sprite elements onto `rast` (`titleDrawMainMenu`
/// `0x001c38c0` / `sh2pc` `0x004971d0`).
pub fn draw_title_screen(
    sm: &TitleStateMachine,
    button_sprites: Option<&ButtonSpriteSheet>,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let vp = Viewport43::from_rasterizer(rast);
    let center_x = vp.center_x.round() as usize;

    match sm.phase {
        TitlePhase::SplashIntro => {
            if let Some(logo) = sm.boot_sequence.current_logo() {
                let y = vp.centered_to_px(0.0, 0.0).1.max(0) as usize;
                let font_sz = (18.0 * vp.scale_y).round().max(12.0) as usize;
                font.draw_line_centered(
                    rast,
                    logo.fallback_title(),
                    (center_x, y),
                    font_sz,
                    Sh2TextColor::White,
                    true,
                );
            }
        }
        TitlePhase::TitleLogo => {
            // Driven by continuous `sm.pulse_phase_rad` (`_DAT_0116d964`, not frozen `splash_timer`!).
            let pulse = sm.selection_pulse_alpha();
            if let Some(atlas) = button_sprites {
                let rect = AuthenticButtonSprite::StartPrompt.atlas_rect();
                let scale = vp.hd_sprite_scale();
                let w = (rect.width as f32 * scale) as i32;
                let (cx, py) = vp.centered_to_px(0.0, 152.0);
                atlas.blit_sprite(
                    AuthenticButtonSprite::StartPrompt,
                    &mut rast.pixels,
                    rast.width,
                    rast.height,
                    cx - (w / 2),
                    py,
                    scale,
                    [1.0, 1.0, 1.0, pulse],
                );
            } else {
                let (_, py) = vp.centered_to_px(0.0, 156.0);
                let font_sz = (16.0 * vp.scale_y).round().max(12.0) as usize;
                font.draw_line_centered(
                    rast,
                    "PRESS ANY KEY OR ENTER TO START",
                    (center_x, py.max(0) as usize),
                    font_sz,
                    Sh2TextColor::GoldSelected,
                    true,
                );
            }
        }
        TitlePhase::MainMenu => {
            let slots = sm.visible_main_menu_options();
            let pulse_alpha = sm.selection_pulse_alpha();

            if let Some(atlas) = button_sprites {
                // `titleDrawMainMenu` (`0x001c38c0`): slot Y starts at +74, step +22 in 512×448 centered space.
                // `TitleSpr[0xb]` (`0x0033b880`) glow cursor height is `29`, and width is `asStack_42[idx + 0x19] + 8`
                // (`Load=104`, `Continue=164`, `NewGame=168`, `Options=150`, `Movies=124`, `Exit=128`).
                let btn_scale = vp.hd_sprite_scale();
                let start_cy = if slots.len() >= 6 {
                    44.0
                } else if slots.len() > 4 {
                    52.0
                } else {
                    74.0
                };
                let step_cy = if slots.len() >= 6 { 21.0 } else { 22.0 };
                let fallback_font_sz = (20.0 * vp.scale_y).round().max(14.0) as usize;

                for (idx, opt) in slots.iter().enumerate() {
                    let is_selected = idx == sm.main_menu_index;
                    let cy = start_cy + idx as f32 * step_cy;
                    let (cx, py) = vp.centered_to_px(0.0, cy);

                    let sprite_entry = match opt {
                        MainMenuOption::Load => Some((AuthenticButtonSprite::Load, 104.0_f32)),
                        MainMenuOption::Continue => {
                            Some((AuthenticButtonSprite::Continue, 164.0_f32))
                        }
                        MainMenuOption::NewGame => {
                            Some((AuthenticButtonSprite::NewGame, 168.0_f32))
                        }
                        MainMenuOption::Options => {
                            Some((AuthenticButtonSprite::Options, 150.0_f32))
                        }
                        MainMenuOption::Movies => Some((AuthenticButtonSprite::Movies, 124.0_f32)),
                        MainMenuOption::Credits if atlas.credits_btn_rgba.is_some() => {
                            Some((AuthenticButtonSprite::Credits, 144.0_f32))
                        }
                        MainMenuOption::Credits => None,
                        MainMenuOption::Exit => Some((AuthenticButtonSprite::Exit, 128.0_f32)),
                    };

                    if let Some((sprite, glow_virt_w)) = sprite_entry {
                        let rect = if sprite == AuthenticButtonSprite::Credits {
                            crate::button_atlas::AtlasRect {
                                x: 0,
                                y: 0,
                                width: atlas.credits_btn_width,
                                height: atlas.credits_btn_height,
                            }
                        } else {
                            sprite.atlas_rect()
                        };
                        let scaled_w = (rect.width as f32 * btn_scale) as i32;
                        let btn_h = (rect.height as f32 * btn_scale) as i32;
                        let btn_x = cx - (scaled_w / 2);

                        if is_selected {
                            let glow_w = (glow_virt_w * vp.scale_x).round() as i32;
                            let glow_h = (29.0 * vp.scale_y).round() as i32;
                            ButtonSpriteSheet::draw_analytic_glow_cursor(
                                &mut rast.pixels,
                                rast.width,
                                rast.height,
                                cx,
                                py + (btn_h / 2),
                                glow_w,
                                glow_h,
                                [1.0, 1.0, 1.0, pulse_alpha],
                            );
                        }

                        let tint = if is_selected {
                            [1.0f32, 1.0, 1.0, pulse_alpha]
                        } else {
                            [0.72f32, 0.72, 0.75, 0.75]
                        };

                        atlas.blit_sprite(
                            sprite,
                            &mut rast.pixels,
                            rast.width,
                            rast.height,
                            btn_x,
                            py,
                            btn_scale,
                            tint,
                        );
                    } else {
                        // `CREDITS` (`SH2-256`): rendered with the authentic SH2 bitmap font
                        // aligned to the exact same slot rhythm and analytic glow cursor.
                        let btn_h = fallback_font_sz as i32;
                        if is_selected {
                            let glow_w = (136.0 * vp.scale_x).round() as i32;
                            let glow_h = (29.0 * vp.scale_y).round() as i32;
                            ButtonSpriteSheet::draw_analytic_glow_cursor(
                                &mut rast.pixels,
                                rast.width,
                                rast.height,
                                cx,
                                py + (btn_h / 2),
                                glow_w,
                                glow_h,
                                [1.0, 1.0, 1.0, pulse_alpha],
                            );
                        }
                        let color = if is_selected {
                            Sh2TextColor::White
                        } else {
                            Sh2TextColor::SilverUnselected
                        };
                        let text_y = (py + (6.0 * vp.scale_y).round() as i32).max(0) as usize;
                        font.draw_line_centered(
                            rast,
                            opt.label(),
                            (cx.max(0) as usize, text_y),
                            fallback_font_sz,
                            color,
                            true,
                        );
                    }
                }
            } else {
                let start_cy = if slots.len() > 4 { 52.0 } else { 74.0 };
                let step_cy = 22.0;
                let font_sz = (17.0 * vp.scale_y).round().max(12.0) as usize;
                for (idx, opt) in slots.iter().enumerate() {
                    let is_selected = idx == sm.main_menu_index;
                    let (_, py) = vp.centered_to_px(0.0, start_cy + idx as f32 * step_cy);
                    let style = if is_selected {
                        Sh2TextColor::GoldSelected
                    } else {
                        Sh2TextColor::SilverUnselected
                    };
                    let full_label = if is_selected {
                        format!("> {}", opt.label())
                    } else {
                        format!("  {}", opt.label())
                    };
                    font.draw_line_centered(
                        rast,
                        &full_label,
                        (center_x, py.max(0) as usize),
                        font_sz,
                        style,
                        true,
                    );
                }
            }
        }
        TitlePhase::Credits => match sm.credits_sub_view {
            crate::menu::types::CreditsSubView::ChooserMenu => {
                crate::credits_attribution::draw_credits_chooser_menu(
                    rast,
                    font,
                    sm.credits_menu_index,
                    sm.sh2ee_credits_available,
                    sm.vsr_4k_credits_available,
                );
            }
            crate::menu::types::CreditsSubView::AttributionScreen => {
                crate::credits_attribution::draw_attribution_credits_screen(
                    rast,
                    font,
                    sm.sh2ee_credits_available,
                    sm.sh2ee_credits_available,
                );
            }
            crate::menu::types::CreditsSubView::PlayingMovie { .. } => {}
        },
        TitlePhase::ExitConfirm => {
            // Same retail `sh2pc.exe` `FUN_00407610` (`0x00407610`) 512×448 confirmation geometry:
            // prompt at `(256, 232)` (`0, +8` centered), Yes at `(226, 266)` (`-30, +42`), No at `(286, 266)` (`+30, +42`).
            let hdr_sz = (22.0 * vp.scale_y).round().max(14.0) as usize;
            let item_sz = (18.0 * vp.scale_y).round().max(12.0) as usize;
            let pop_dx = (2.0 * vp.scale_x).round().max(1.0) as usize;
            let pop_dy = (2.0 * vp.scale_y).round().max(1.0) as usize;

            let (px, py) = vp.centered_to_px(0.0, 8.0);
            font.draw_line_centered(
                rast,
                "Exit the game?",
                (px.max(0) as usize, py.max(0) as usize),
                hdr_sz,
                Sh2TextColor::White,
                true,
            );

            let (yx, yy) = vp.centered_to_px(-30.0, 42.0);
            let (nx, ny) = vp.centered_to_px(30.0, 42.0);
            let yes_pos = (yx.max(0) as usize, yy.max(0) as usize);
            let no_pos = (nx.max(0) as usize, ny.max(0) as usize);

            let unselected = Sh2TextColor::Custom {
                top: [0x7f, 0x7f, 0x7f, 0x60],
                bottom: [0x7f, 0x7f, 0x7f, 0x60],
            };
            font.draw_line_centered(rast, "Yes", yes_pos, item_sz, unselected, false);
            font.draw_line_centered(rast, "No", no_pos, item_sz, unselected, false);

            let (sel_label, sel_pos) = if sm.exit_confirm_index == 0 {
                ("Yes", yes_pos)
            } else {
                ("No", no_pos)
            };
            font.draw_line_centered(
                rast,
                sel_label,
                (
                    sel_pos.0.saturating_sub(pop_dx),
                    sel_pos.1.saturating_sub(pop_dy),
                ),
                item_sz,
                Sh2TextColor::White,
                false,
            );
        }
        _ => {}
    }
}

/// Draws the retail PC (`sh2pc.exe` / SH2:EE) white pointer arrow cursor with a crisp black outline
/// onto `rast` at normalized coordinates `(norm_x, norm_y)` (`[0.0..1.0]`).
pub fn draw_pc_mouse_cursor(rast: &mut TextRasterizer, norm_x: f32, norm_y: f32) {
    if !(0.0..=1.0).contains(&norm_x) || !(0.0..=1.0).contains(&norm_y) {
        return;
    }
    let tip_x = (norm_x * rast.width as f32).round() as i32;
    let tip_y = (norm_y * rast.height as f32).round() as i32;
    let scale = ((rast.height as f32 / 448.0).round() as i32).max(1);

    // Classic 18×24 angled pointer arrow template (`1` = black outline, `2` = white fill).
    const CURSOR_ROWS: [&str; 19] = [
        "1000000000000",
        "1100000000000",
        "1210000000000",
        "1221000000000",
        "1222100000000",
        "1222210000000",
        "1222221000000",
        "1222222100000",
        "1222222210000",
        "1222222221000",
        "1222222222100",
        "1222222111110",
        "1222122100000",
        "1221122100000",
        "1210012210000",
        "1100012210000",
        "1000001221000",
        "0000001221000",
        "0000000110000",
    ];

    for (ry, row) in CURSOR_ROWS.iter().enumerate() {
        for (rx, ch) in row.bytes().enumerate() {
            let color = match ch {
                b'1' => [0x00, 0x00, 0x00, 0xff],
                b'2' => [0xf4, 0xf4, 0xf4, 0xff],
                _ => continue,
            };
            let px0 = tip_x + (rx as i32) * scale;
            let py0 = tip_y + (ry as i32) * scale;
            for sy in 0..scale {
                let py = py0 + sy;
                if py < 0 || py >= rast.height as i32 {
                    continue;
                }
                for sx in 0..scale {
                    let px = px0 + sx;
                    if px >= 0 && px < rast.width as i32 {
                        let idx = (py as usize * rast.width + px as usize) * 4;
                        rast.pixels[idx..idx + 4].copy_from_slice(&color);
                    }
                }
            }
        }
    }
}
