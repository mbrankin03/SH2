//! In-Game Credits Chooser & Silent Hill 2: Enhanced Edition Attribution Modals (`SH2-256`).
//!
//! Renders both the Title Screen `CREDITS` chooser menu and the `CREDITS & ATTRIBUTION`
//! subscreen using the exact PS2 `look_board` (`0x002171a0`) chamfered octagon modal geometry,
//! charcoal fill (`[0x20, 0x20, 0x20, 0xd8]`), blue-gray border (`[0x60, 0x60, 0xd0, 0x30]`),
//! and bottom description box from the Options menu.

#![forbid(unsafe_code)]

use sh2_assets::SH2EE_PROJECT_URL;

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use crate::options::draw_polygon;

/// Exact duration of the Silent Hill 2: Enhanced Edition `sh2e/movie/credits.bik` FMV
/// (`1920x1080`, `2997/100` fps, `145.378712` s - includes the SH2:EE team credits after
/// Team Silent's original staff roll).
pub const SH2EE_CREDITS_BIK_DURATION_SECS: f32 = 145.378_71;

/// Structured in-game attribution sections displayed on the Credits / About screen.
pub const ATTRIBUTION_CREDITS_SECTIONS: &[(&str, &[&str])] = &[
    (
        "ORIGINAL GAME",
        &[
            "Silent Hill 2 (2001) - Team Silent / Konami",
            "Requires legal retail Silent Hill 2 PC/PS2 game files.",
        ],
    ),
    (
        "SILENT HILL 2: ENHANCED EDITION (SH2:EE)",
        &[
            "Honoring the SH2:EE Team: enhanced.townofsilenthill.com/SH2/",
            "Runtime ingestion of user-supplied sh2e/ asset packs",
            "(HD textures, 1080p60 FMVs, 48kHz audio, .glb models, .cam)",
            "Clean-room Rust re-implementations of documented PC fixes",
            "SH2:EE enhancements require a user-installed sh2e/ directory.",
        ],
    ),
    (
        "SILENT HILL 2: MIRA'S EDITION (OPEN PORT)",
        &[
            "Open-source, asset-free clean-room Rust engine port",
            "1:1 PS2/PC parity baseline + toggleable modern upgrades",
        ],
    ),
];

/// Draws the exact PS2 `look_board` (`0x002171a0`) chamfered octagon Options modal frame
/// (`panel_pts` + bottom `box_pts` + outer `outline_pts`) in 4:3 centered 512×448 space.
fn draw_look_board_modal_frame(rast: &mut TextRasterizer) -> (f32, f32, f32) {
    let target_w = rast.height as f32 * (4.0 / 3.0);
    let x_offset = ((rast.width as f32 - target_w) * 0.5).max(0.0);
    let effective_w = target_w.min(rast.width as f32);
    let scale_x = effective_w / 512.0;
    let scale_y = rast.height as f32 / 448.0;

    let to_centered = |cx: f32, cy: f32| -> (i32, i32) {
        (
            (x_offset + (cx + 256.0) * scale_x).round() as i32,
            ((cy + 224.0) * scale_y).round() as i32,
        )
    };

    let panel_pts = [
        to_centered(-210.0, -165.0),
        to_centered(210.0, -165.0),
        to_centered(227.0, -145.0),
        to_centered(227.0, 155.0),
        to_centered(-227.0, 155.0),
        to_centered(-227.0, -145.0),
    ];
    let box_pts = [
        to_centered(-227.0, 161.0),
        to_centered(227.0, 161.0),
        to_centered(227.0, 185.0),
        to_centered(210.0, 205.0),
        to_centered(-210.0, 205.0),
        to_centered(-227.0, 185.0),
    ];
    let outline_pts = [
        to_centered(-212.0, -170.0),
        to_centered(212.0, -170.0),
        to_centered(232.0, -147.0),
        to_centered(232.0, 187.0),
        to_centered(212.0, 210.0),
        to_centered(-212.0, 210.0),
        to_centered(-232.0, 187.0),
        to_centered(-232.0, -147.0),
    ];

    let fill_color = [0x20, 0x20, 0x20, 0xd8];
    let border_color = [0x60, 0x60, 0xd0, 0x30];
    draw_polygon(rast, &panel_pts, Some(fill_color), Some(border_color));
    draw_polygon(rast, &box_pts, Some(fill_color), Some(border_color));
    draw_polygon(rast, &outline_pts, None, Some(border_color));

    (x_offset, scale_x, scale_y)
}

/// Renders the in-game Credits & Attribution modal (`OptionsSubScreen::CreditsAttribution`
/// and `CreditsSubView::AttributionScreen`, `SH2-256`) matching the Options `look_board` style.
pub fn draw_attribution_credits_screen(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    sh2ee_installed: bool,
    sh2ee_credits_bik_present: bool,
) {
    draw_attribution_credits_screen_with_summary(
        rast,
        font,
        sh2ee_installed,
        sh2ee_credits_bik_present,
        None,
    );
}

/// Renders the in-game Credits & Attribution modal with an optional dynamic `sh2e/` pack summary
/// (`SH2-302`).
pub fn draw_attribution_credits_screen_with_summary(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    sh2ee_installed: bool,
    sh2ee_credits_bik_present: bool,
    pack_summary: Option<&str>,
) {
    let (x_offset, scale_x, scale_y) = draw_look_board_modal_frame(rast);
    let center_x = (x_offset + 256.0 * scale_x).round() as usize;

    font.draw_line_centered(
        rast,
        "C R E D I T S   &   A T T R I B U T I O N",
        (center_x, (32.0 * scale_y).round() as usize),
        (22.0 * scale_y).round().max(14.0) as usize,
        Sh2TextColor::White,
        true,
    );

    let mut y = (78.0 * scale_y).round() as usize;
    let heading_h = (15.0 * scale_y).round().max(10.0) as usize;
    let body_h = (13.0 * scale_y).round().max(9.0) as usize;
    let heading_step = (20.0 * scale_y).round() as usize;
    let line_step = (17.0 * scale_y).round() as usize;
    let section_gap = (12.0 * scale_y).round() as usize;

    for (heading, lines) in ATTRIBUTION_CREDITS_SECTIONS {
        font.draw_line_centered(
            rast,
            heading,
            (center_x, y),
            heading_h,
            Sh2TextColor::GoldSelected,
            true,
        );
        y += heading_step;

        for line in *lines {
            font.draw_line_centered(
                rast,
                line,
                (center_x, y),
                body_h,
                Sh2TextColor::SilverUnselected,
                true,
            );
            y += line_step;
        }
        y += section_gap;
    }

    let status_line = if let Some(summary) = pack_summary.filter(|s| !s.is_empty()) {
        format!("{summary} - {SH2EE_PROJECT_URL}")
    } else if sh2ee_installed && sh2ee_credits_bik_present {
        format!("SH2:EE Detected (sh2e/movie/credits.bik) - {SH2EE_PROJECT_URL}")
    } else if sh2ee_installed {
        format!("SH2:EE Detected (vanilla credits.bik) - {SH2EE_PROJECT_URL}")
    } else {
        format!("SH2:EE Not Installed - Download at {SH2EE_PROJECT_URL}")
    };
    font.draw_line_centered(
        rast,
        &status_line,
        (center_x, (396.0 * scale_y).round() as usize),
        (13.0 * scale_y).round().max(9.0) as usize,
        Sh2TextColor::White,
        true,
    );
}

/// Renders the interactive Title Screen `CREDITS` chooser modal (`TitlePhase::Credits`,
/// `CreditsSubView::ChooserMenu`, `SH2-256`) using the exact Options `look_board` (`0x002171a0`)
/// chamfered octagon modal, row highlight bar, and bottom description box.
pub fn draw_credits_chooser_menu(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    selected_index: usize,
    sh2ee_credits_available: bool,
    vsr_4k_credits_available: bool,
) {
    use crate::menu::types::CreditsMenuOption;

    let (x_offset, scale_x, scale_y) = draw_look_board_modal_frame(rast);
    let center_x = (x_offset + 256.0 * scale_x).round() as usize;

    font.draw_line_centered(
        rast,
        "C R E D I T S",
        (center_x, (32.0 * scale_y).round() as usize),
        (26.0 * scale_y).round().max(16.0) as usize,
        Sh2TextColor::White,
        true,
    );

    // 8-row × 2-column centered layout inside `look_board` (`0x002171a0`):
    // `y = 94 + row * 32` (`94..=318`), left col center `x = 148`, right col center `x = 364`.
    let row_font_h = (16.5 * scale_y).round().max(11.0) as usize;
    let left_col_cx = (x_offset + 148.0 * scale_x).round() as usize;
    let right_col_cx = (x_offset + 364.0 * scale_x).round() as usize;
    let pop_dx = (2.0 * scale_x).round().max(1.0) as usize;
    let pop_dy = (2.0 * scale_y).round().max(1.0) as usize;

    let unselected_color = Sh2TextColor::Custom {
        top: [0x90, 0x90, 0x90, 0x60],
        bottom: [0x90, 0x90, 0x90, 0x60],
    };
    let locked_color = Sh2TextColor::Custom {
        top: [0x68, 0x68, 0x68, 0x50],
        bottom: [0x68, 0x68, 0x68, 0x50],
    };

    for (idx, opt) in CreditsMenuOption::ALL.iter().enumerate() {
        let is_selected = idx == selected_index;
        let (row, col) = opt.grid_pos();
        let row_y = ((94.0 + row as f32 * 32.0) * scale_y).round() as usize;
        let col_cx = match col {
            Some(0) => left_col_cx,
            Some(_) => right_col_cx,
            None => center_x,
        };

        let available = (!opt.requires_sh2ee() || sh2ee_credits_available)
            && (!opt.requires_4k_vsr() || vsr_4k_credits_available);
        let base_color = if available {
            unselected_color
        } else {
            locked_color
        };

        let label = opt.label();
        let lw = font.text_width(label, row_font_h);
        let lx = col_cx.saturating_sub(lw / 2);
        font.draw_line_styled(rast, label, (lx, row_y), row_font_h, base_color, false);
        if is_selected {
            let sel_color = if available {
                Sh2TextColor::White
            } else {
                Sh2TextColor::MutedFooter
            };
            font.draw_line_styled(
                rast,
                label,
                (lx.saturating_sub(pop_dx), row_y.saturating_sub(pop_dy)),
                row_font_h,
                sel_color,
                false,
            );
        }
    }

    let selected_opt = CreditsMenuOption::ALL
        .get(selected_index)
        .copied()
        .unwrap_or(CreditsMenuOption::Sh2eeCredits4k);
    let help_text = match selected_opt {
        opt if opt.requires_4k_vsr() && !vsr_4k_credits_available => {
            "Download the optional 4K AI FMV pack to unlock (Esc: Back)"
        }
        CreditsMenuOption::Sh2eeCredits1080p if !sh2ee_credits_available => {
            "Requires SH2:EE install (enhanced.townofsilenthill.com/SH2/)"
        }
        CreditsMenuOption::Sh2eeCredits4k => {
            "Watch 4K AI Upscaled Silent Hill 2: Enhanced Edition Credits (Esc: Back)"
        }
        CreditsMenuOption::Sh2eeCredits1080p => {
            "Watch 1080p Silent Hill 2: Enhanced Edition Team Credits (Esc: Back)"
        }
        CreditsMenuOption::CreatureLabsCredits => {
            "Watch Original 2002 PC Port Credits by Creature Labs & Team Silent (Esc: Back)"
        }
        CreditsMenuOption::LeaveEnding4k => "Watch Leave Ending in 4K AI Upscale (Esc: Back)",
        CreditsMenuOption::LeaveEndingOriginal => "Watch Original Leave Ending FMV (Esc: Back)",
        CreditsMenuOption::MariaEnding4k => "Watch Maria Ending in 4K AI Upscale (Esc: Back)",
        CreditsMenuOption::MariaEndingOriginal => "Watch Original Maria Ending FMV (Esc: Back)",
        CreditsMenuOption::InWaterEnding4k => "Watch In Water Ending in 4K AI Upscale (Esc: Back)",
        CreditsMenuOption::InWaterEndingOriginal => {
            "Watch Original In Water Ending FMV (Esc: Back)"
        }
        CreditsMenuOption::RebirthEnding4k => "Watch Rebirth Ending in 4K AI Upscale (Esc: Back)",
        CreditsMenuOption::RebirthEndingOriginal => "Watch Original Rebirth Ending FMV (Esc: Back)",
        CreditsMenuOption::DogEnding4k => "Watch Dog Ending in 4K AI Upscale (Esc: Back)",
        CreditsMenuOption::DogEndingOriginal => "Watch Original Dog Ending FMV (Esc: Back)",
        CreditsMenuOption::BornFromAWishEnding4k => {
            "Watch Born From a Wish Ending in 4K AI Upscale (Esc: Back)"
        }
        CreditsMenuOption::BornFromAWishEndingOriginal => {
            "Watch Original Born From a Wish Ending FMV (Esc: Back)"
        }
    };
    font.draw_line_centered(
        rast,
        help_text,
        (center_x, (396.0 * scale_y).round() as usize),
        (14.0 * scale_y).round().max(10.0) as usize,
        Sh2TextColor::White,
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribution_credits_screen_renders_cleanly_for_both_install_states() {
        let font = AtlasFont::load_embedded();
        let mut rast_ee = TextRasterizer::new(1280, 720);
        draw_attribution_credits_screen(&mut rast_ee, &font, true, true);
        let non_bg_ee = rast_ee
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 12 || px[1] > 12 || px[2] > 12)
            .count();
        assert!(non_bg_ee > 500, "expected rendered credits glyphs");

        let mut rast_van = TextRasterizer::new(1280, 720);
        draw_attribution_credits_screen(&mut rast_van, &font, false, false);
        assert_ne!(
            rast_ee.pixels, rast_van.pixels,
            "SH2:EE installed vs absent status footer should differ"
        );

        let mut rast_chooser = TextRasterizer::new(1280, 720);
        draw_credits_chooser_menu(&mut rast_chooser, &font, 0, true, true);
        let non_bg_ch = rast_chooser
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 12 || px[1] > 12 || px[2] > 12)
            .count();
        assert!(non_bg_ch > 500, "expected rendered credits chooser modal");

        if let Ok(out_dir) = std::env::var("SH2_CREDITS_PROOF_DIR") {
            let dir = std::path::Path::new(&out_dir);
            let _ = std::fs::create_dir_all(dir);
            for (name, rast) in [
                ("sh2_256_credits_sh2ee_detected.png", &rast_ee),
                ("sh2_256_credits_vanilla_locked.png", &rast_van),
                ("sh2_256_credits_chooser_modal.png", &rast_chooser),
            ] {
                if let Some(img) = image::RgbaImage::from_raw(
                    rast.width as u32,
                    rast.height as u32,
                    rast.pixels.clone(),
                ) {
                    let _ = img.save(dir.join(name));
                }
            }
        }
    }
}
