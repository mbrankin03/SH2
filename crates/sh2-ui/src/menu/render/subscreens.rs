use super::super::state::{TitleStateMachine, ACTION_DIFFICULTY_ROWS, RIDDLE_DIFFICULTY_ROWS};
use super::super::types::TitlePhase;
use super::Viewport43;
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::button_atlas::{AuthenticButtonSprite, ButtonSpriteSheet};
use crate::font::TextRasterizer;
use sh2_core::scenario::ScenarioKind;

/// Draws the authentic scenario selection screen onto `rast` (`sh2pc.exe` `titleDrawScenarioMenu`
/// `0x00497960`).
pub fn draw_scenario_selection(
    sm: &TitleStateMachine,
    button_sprites: Option<&ButtonSpriteSheet>,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let vp = Viewport43::from_rasterizer_with_mode(rast, sm.ui_layout_mode);
    let center_x = vp.center_x.round() as usize;
    let pulse_alpha = sm.selection_pulse_alpha();

    if let Some(atlas) = button_sprites {
        let scale = vp.hd_sprite_scale();

        // `sh2pc.exe` `FUN_00497960` (`0x00497960`): draws Main Scenario (`Y = +76` / `0xffffff4c`? centered)
        // and Sub Scenario (`Y = +108`) with glow widths `0x1fc` (508) / `0x198` (408) and height `22`.
        let scenarios = [
            (0, AuthenticButtonSprite::MainScenario, 508.0_f32),
            (1, AuthenticButtonSprite::SubScenario, 408.0_f32),
        ];
        for (idx, sprite, glow_virt_w) in &scenarios {
            let is_selected = *idx == sm.scenario_index;
            let (cx, py) = vp.centered_to_px(0.0, 76.0 + *idx as f32 * 32.0);
            let rect = sprite.atlas_rect();
            let w = (rect.width as f32 * scale) as i32;
            let btn_h = (rect.height as f32 * scale) as i32;

            if is_selected {
                let glow_w = (glow_virt_w * vp.scale_x).round() as i32;
                let glow_h = (22.0 * vp.scale_y).round() as i32;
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
                *sprite,
                &mut rast.pixels,
                rast.width,
                rast.height,
                cx - (w / 2),
                py,
                scale,
                tint,
            );
        }
    } else {
        let hdr_sz = (18.0 * vp.scale_y).round().max(12.0) as usize;
        let row_sz = (15.0 * vp.scale_y).round().max(11.0) as usize;
        let (_, y_hdr) = vp.centered_to_px(0.0, 48.0);
        font.draw_line_centered(
            rast,
            "SELECT SCENARIO",
            (center_x, y_hdr.max(0) as usize),
            hdr_sz,
            Sh2TextColor::AmberHeader,
            true,
        );
        let scenarios = [
            "LETTER FROM SILENT HEAVEN (JAMES)",
            "BORN FROM A WISH (MARIA)",
        ];
        for (idx, name) in scenarios.iter().enumerate() {
            let is_selected = idx == sm.scenario_index;
            let (_, py) = vp.centered_to_px(0.0, 92.0 + idx as f32 * 30.0);
            let style = if is_selected {
                Sh2TextColor::GoldSelected
            } else {
                Sh2TextColor::SilverUnselected
            };
            let line = if is_selected {
                format!("> {}", name)
            } else {
                format!("  {}", name)
            };
            font.draw_line_centered(
                rast,
                &line,
                (center_x, py.max(0) as usize),
                row_sz,
                style,
                true,
            );
        }

        let (_, y_foot) = vp.centered_to_px(0.0, 190.0);
        let foot_sz = (11.0 * vp.scale_y).round().max(9.0) as usize;
        font.draw_line_centered(
            rast,
            "[Up/Down: Select | Enter: Confirm | Esc: Back]",
            (center_x, y_foot.max(0) as usize),
            foot_sz,
            Sh2TextColor::MutedFooter,
            true,
        );
    }
}

/// Draws the authentic side-by-side Action & Riddle difficulty selection screen
/// (`SLUS_202.28` `titleDrawSubMenu` `0x001c3e10` / `sh2pc.exe` `0x004974d0`).
///
/// Exact 512×448 centered coordinates:
/// - Action column center: `X = -100` (`header left -196 + 96`), or `0` (`-96 + 96`) in Born From a Wish.
/// - Riddle column center: `X = +107` (`header left +11 + 96`), hidden in Born From a Wish.
/// - Header Y: `+60` (`0x3c`); rows: Hard `+80` (`0x50`), Normal `+98` (`0x62`), Easy `+115` (`0x73`),
///   Beginner `+134` (`0x86`, Action column only).
pub fn draw_difficulty_selection(
    sm: &TitleStateMachine,
    button_sprites: Option<&ButtonSpriteSheet>,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let vp = Viewport43::from_rasterizer_with_mode(rast, sm.ui_layout_mode);
    let is_action = sm.phase == TitlePhase::ActionDifficultySelect;
    let is_bfaw = sm.selected_scenario == ScenarioKind::BornFromAWish;
    let pulse_alpha = sm.selection_pulse_alpha();

    // Exact centered X coordinates from `titleDrawSubMenu` (`0x001c3e10` / `sh2pc` `0x004974d0`).
    let action_cx = if is_bfaw { 0.0 } else { -100.0 };
    let riddle_cx = 107.0;
    const HEADER_CY: f32 = 60.0;
    const ROW_CYS: [f32; 4] = [80.0, 98.0, 115.0, 134.0];

    let action_sprites = [
        AuthenticButtonSprite::Hard,
        AuthenticButtonSprite::Normal,
        AuthenticButtonSprite::Easy,
        AuthenticButtonSprite::Beginner,
    ];
    let riddle_sprites = [
        AuthenticButtonSprite::Hard,
        AuthenticButtonSprite::Normal,
        AuthenticButtonSprite::Easy,
    ];

    if let Some(atlas) = button_sprites {
        let scale = vp.hd_sprite_scale();

        // Action Level header + 4 rows (Hard, Normal, Easy, Beginner)
        let hdr_rect = AuthenticButtonSprite::ActionLevel.atlas_rect();
        let hdr_w = (hdr_rect.width as f32 * scale) as i32;
        let (ax, hy) = vp.centered_to_px(action_cx, HEADER_CY);
        atlas.blit_sprite(
            AuthenticButtonSprite::ActionLevel,
            &mut rast.pixels,
            rast.width,
            rast.height,
            ax - hdr_w / 2,
            hy,
            scale,
            if is_action {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.65, 0.65, 0.68, 0.75]
            },
        );

        for (idx, (&diff, &sprite)) in ACTION_DIFFICULTY_ROWS
            .iter()
            .zip(action_sprites.iter())
            .enumerate()
        {
            let is_selected = diff == sm.action_difficulty;
            // `titleDrawSubMenu` (`0x001c3e10`, `param_1 == 1` lines 1324-1332): once Action Level is
            // confirmed and Riddle Level is being chosen, hide unselected Action rows so only the
            // confirmed Action selection remains visible with its locked glow.
            if !is_action && !is_selected {
                continue;
            }
            let (px, py) = vp.centered_to_px(action_cx, ROW_CYS[idx]);
            let rect = sprite.atlas_rect();
            let w = (rect.width as f32 * scale) as i32;
            let h = (rect.height as f32 * scale) as i32;

            if is_selected {
                let glow_w = (120.0 * vp.scale_x).round() as i32;
                // `titleDrawSubMenu` (`0x001c3e10` line 1299 / 1337): `TitleSpr._362_2_ -= 7` (`29 - 7 = 22`).
                let glow_h = (22.0 * vp.scale_y).round() as i32;
                let glow_alpha = if is_action { pulse_alpha } else { 0.85 };
                ButtonSpriteSheet::draw_analytic_glow_cursor(
                    &mut rast.pixels,
                    rast.width,
                    rast.height,
                    px,
                    py + h / 2,
                    glow_w,
                    glow_h,
                    [1.0, 1.0, 1.0, glow_alpha],
                );
            }

            let tint = if is_selected && is_action {
                [1.0, 0.95, 0.75, pulse_alpha]
            } else if is_selected {
                [0.9, 0.9, 0.92, 0.9]
            } else {
                [0.65, 0.65, 0.68, 0.7]
            };
            atlas.blit_sprite(
                sprite,
                &mut rast.pixels,
                rast.width,
                rast.height,
                px - w / 2,
                py,
                scale,
                tint,
            );
        }

        // Riddle Level column (hidden in Born From a Wish per `sh2pc` `0x004974d0`)
        if !is_bfaw {
            let hdr_rect = AuthenticButtonSprite::RiddleLevel.atlas_rect();
            let hdr_w = (hdr_rect.width as f32 * scale) as i32;
            let (rx, hy) = vp.centered_to_px(riddle_cx, HEADER_CY);
            atlas.blit_sprite(
                AuthenticButtonSprite::RiddleLevel,
                &mut rast.pixels,
                rast.width,
                rast.height,
                rx - hdr_w / 2,
                hy,
                scale,
                if !is_action {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.65, 0.65, 0.68, 0.75]
                },
            );

            for (idx, (&diff, &sprite)) in RIDDLE_DIFFICULTY_ROWS
                .iter()
                .zip(riddle_sprites.iter())
                .enumerate()
            {
                let is_selected = diff == sm.riddle_difficulty;
                let (px, py) = vp.centered_to_px(riddle_cx, ROW_CYS[idx]);
                let rect = sprite.atlas_rect();
                let w = (rect.width as f32 * scale) as i32;
                let h = (rect.height as f32 * scale) as i32;

                if is_selected && !is_action {
                    let glow_w = (120.0 * vp.scale_x).round() as i32;
                    let glow_h = (22.0 * vp.scale_y).round() as i32;
                    ButtonSpriteSheet::draw_analytic_glow_cursor(
                        &mut rast.pixels,
                        rast.width,
                        rast.height,
                        px,
                        py + h / 2,
                        glow_w,
                        glow_h,
                        [1.0, 1.0, 1.0, pulse_alpha],
                    );
                }

                let tint = if is_selected && !is_action {
                    [1.0, 0.95, 0.75, pulse_alpha]
                } else if is_selected {
                    [0.9, 0.9, 0.92, 0.9]
                } else {
                    [0.65, 0.65, 0.68, 0.7]
                };
                atlas.blit_sprite(
                    sprite,
                    &mut rast.pixels,
                    rast.width,
                    rast.height,
                    px - w / 2,
                    py,
                    scale,
                    tint,
                );
            }
        }
    } else {
        let hdr_sz = (15.0 * vp.scale_y).round().max(11.0) as usize;
        let row_sz = (14.0 * vp.scale_y).round().max(10.0) as usize;

        let (ax, hy) = vp.centered_to_px(action_cx, HEADER_CY);
        font.draw_line_centered(
            rast,
            "ACTION LEVEL",
            (ax.max(0) as usize, hy.max(0) as usize),
            hdr_sz,
            if is_action {
                Sh2TextColor::AmberHeader
            } else {
                Sh2TextColor::SilverUnselected
            },
            true,
        );
        for (idx, &diff) in ACTION_DIFFICULTY_ROWS.iter().enumerate() {
            let is_sel = diff == sm.action_difficulty;
            let (px, py) = vp.centered_to_px(action_cx, ROW_CYS[idx]);
            let label = if is_sel && is_action {
                format!("> {} <", diff.label().to_uppercase())
            } else {
                diff.label().to_uppercase()
            };
            let color = if is_sel && is_action {
                Sh2TextColor::GoldSelected
            } else if is_sel {
                Sh2TextColor::White
            } else {
                Sh2TextColor::SilverUnselected
            };
            font.draw_line_centered(
                rast,
                &label,
                (px.max(0) as usize, py.max(0) as usize),
                row_sz,
                color,
                true,
            );
        }

        if !is_bfaw {
            let (rx, hy) = vp.centered_to_px(riddle_cx, HEADER_CY);
            font.draw_line_centered(
                rast,
                "RIDDLE LEVEL",
                (rx.max(0) as usize, hy.max(0) as usize),
                hdr_sz,
                if !is_action {
                    Sh2TextColor::AmberHeader
                } else {
                    Sh2TextColor::SilverUnselected
                },
                true,
            );
            for (idx, &diff) in RIDDLE_DIFFICULTY_ROWS.iter().enumerate() {
                let is_sel = diff == sm.riddle_difficulty;
                let (px, py) = vp.centered_to_px(riddle_cx, ROW_CYS[idx]);
                let label = if is_sel && !is_action {
                    format!("> {} <", diff.label().to_uppercase())
                } else {
                    diff.label().to_uppercase()
                };
                let color = if is_sel && !is_action {
                    Sh2TextColor::GoldSelected
                } else if is_sel {
                    Sh2TextColor::White
                } else {
                    Sh2TextColor::SilverUnselected
                };
                font.draw_line_centered(
                    rast,
                    &label,
                    (px.max(0) as usize, py.max(0) as usize),
                    row_sz,
                    color,
                    true,
                );
            }
        }

        let (_, y_foot) = vp.centered_to_px(0.0, 190.0);
        let foot_sz = (11.0 * vp.scale_y).round().max(9.0) as usize;
        let footer_text = if is_action && !is_bfaw {
            "[Up/Down: Change | Enter: Next | Esc: Back]"
        } else {
            "[Up/Down: Change | Enter: Start Game | Esc: Back]"
        };
        font.draw_line_centered(
            rast,
            footer_text,
            (vp.center_x.round() as usize, y_foot.max(0) as usize),
            foot_sz,
            Sh2TextColor::MutedFooter,
            true,
        );
    }
}
