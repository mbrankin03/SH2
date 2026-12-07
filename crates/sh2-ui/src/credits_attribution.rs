//! In-Game Credits & Silent Hill 2: Enhanced Edition Attribution Screen (`SH2-256`).
//!
//! Renders the in-game Credits/About view honoring Team Silent and the
//! **Silent Hill 2: Enhanced Edition (SH2:EE)** team
//! (<https://enhanced.townofsilenthill.com/SH2/>), distinguishing runtime ingestion of
//! user-supplied `sh2e/` packs from clean-room Rust re-implementations of documented PC fixes.

#![forbid(unsafe_code)]

use sh2_assets::SH2EE_PROJECT_URL;

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

/// Exact duration of the Silent Hill 2: Enhanced Edition `sh2e/movie/credits.bik` FMV
/// (`1920x1080`, `2997/100` fps, `145.378712` s — includes the SH2:EE team credits after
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
            "(EnhancedFlashlight, SpecularFix, Room312ShadowFix, etc.)",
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

/// Renders the in-game Credits & Attribution screen (`MenuState::Credits`, `SH2-256`) into `rast`.
pub fn draw_attribution_credits_screen(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    sh2ee_installed: bool,
    sh2ee_credits_bik_present: bool,
) {
    rast.fill_rect(0, 0, rast.width, rast.height, [6, 6, 8, 255]);

    let scale = (rast.height as f32 / 720.0).clamp(0.45, 1.5);
    let center_x = rast.width / 2;

    font.draw_line_centered(
        rast,
        "CREDITS & ATTRIBUTION",
        (center_x, (36.0 * scale) as usize),
        ((32.0 * scale) as usize).max(12),
        Sh2TextColor::AmberHeader,
        true,
    );

    let mut y = (96.0 * scale) as usize;
    let heading_h = ((24.0 * scale) as usize).max(10);
    let body_h = ((19.0 * scale) as usize).max(9);
    let heading_step = (34.0 * scale) as usize;
    let line_step = (26.0 * scale) as usize;
    let section_gap = (22.0 * scale) as usize;

    for (heading, lines) in ATTRIBUTION_CREDITS_SECTIONS {
        font.draw_line_centered(
            rast,
            heading,
            (center_x, y),
            heading_h,
            Sh2TextColor::White,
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

    let status_line = if sh2ee_installed && sh2ee_credits_bik_present {
        "SH2:EE Detected - sh2e/movie/credits.bik available in Movies & Endings"
    } else if sh2ee_installed {
        "SH2:EE Detected - vanilla data/movie/credits.bik active"
    } else {
        "SH2:EE Not Installed - Download at enhanced.townofsilenthill.com/SH2/"
    };
    font.draw_line_centered(
        rast,
        status_line,
        (
            center_x,
            rast.height.saturating_sub((64.0 * scale) as usize),
        ),
        ((19.0 * scale) as usize).max(9),
        Sh2TextColor::GoldSelected,
        true,
    );

    let url_hint = format!("Official SH2:EE Project: {SH2EE_PROJECT_URL}");
    font.draw_line_centered(
        rast,
        &url_hint,
        (
            center_x,
            rast.height.saturating_sub((34.0 * scale) as usize),
        ),
        ((16.0 * scale) as usize).max(8),
        Sh2TextColor::MutedFooter,
        true,
    );
}

/// Renders the interactive Title Screen `CREDITS` chooser menu (`TitlePhase::Credits`,
/// `CreditsSubView::ChooserMenu`, `SH2-256`) letting the player pick which credits to watch:
/// SH2:EE `sh2e/movie/credits.bik`, 4K AI Upscaled `credits_4k_master.mp4`, Vanilla PC
/// `data/movie/credits.bik`, Ending Movie + Credits, or Credits & Attribution.
pub fn draw_credits_chooser_menu(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    selected_index: usize,
    sh2ee_credits_available: bool,
    vsr_4k_credits_available: bool,
) {
    use crate::menu::types::CreditsMenuOption;

    let scale = (rast.height as f32 / 720.0).clamp(0.45, 1.5);
    let panel_w = ((820.0 * scale) as usize).min(rast.width.saturating_sub(32));
    let panel_h = ((440.0 * scale) as usize).min(rast.height.saturating_sub(48));
    let panel_x = rast.width.saturating_sub(panel_w) / 2;
    let panel_y = rast.height.saturating_sub(panel_h) / 2;
    rast.fill_rect(panel_x, panel_y, panel_w, panel_h, [6, 8, 12, 224]);

    let center_x = rast.width / 2;
    font.draw_line_centered(
        rast,
        "CREDITS",
        (center_x, panel_y + (26.0 * scale) as usize),
        ((32.0 * scale) as usize).max(14),
        Sh2TextColor::AmberHeader,
        true,
    );
    font.draw_line_centered(
        rast,
        "Select which credits movie or attribution view to play",
        (center_x, panel_y + (68.0 * scale) as usize),
        ((16.0 * scale) as usize).max(10),
        Sh2TextColor::MutedFooter,
        true,
    );

    let start_y = panel_y + (116.0 * scale) as usize;
    let step_y = (44.0 * scale) as usize;
    let row_h = ((21.0 * scale) as usize).max(11);

    for (idx, opt) in CreditsMenuOption::ALL.iter().enumerate() {
        let is_selected = idx == selected_index;
        let is_available = match opt {
            CreditsMenuOption::Sh2eeCredits => sh2ee_credits_available,
            CreditsMenuOption::Upscaled4kCredits => vsr_4k_credits_available,
            _ => true,
        };
        let suffix = match opt {
            CreditsMenuOption::Sh2eeCredits if !sh2ee_credits_available => " [Requires SH2:EE]",
            CreditsMenuOption::Upscaled4kCredits if !vsr_4k_credits_available => " [Not Installed]",
            _ => "",
        };
        let prefix = if is_selected { "> " } else { "  " };
        let line = format!("{prefix}{}{suffix}", opt.label());
        let color = if !is_available {
            Sh2TextColor::MutedFooter
        } else if is_selected {
            Sh2TextColor::GoldSelected
        } else {
            Sh2TextColor::SilverUnselected
        };
        font.draw_line_centered(
            rast,
            &line,
            (center_x, start_y + idx * step_y),
            row_h,
            color,
            true,
        );
    }

    font.draw_line_centered(
        rast,
        "Up/Down: Select   |   Enter: Watch   |   Esc: Back",
        (
            center_x,
            panel_y + panel_h.saturating_sub((36.0 * scale) as usize),
        ),
        ((15.0 * scale) as usize).max(9),
        Sh2TextColor::MutedFooter,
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

        if let Ok(out_dir) = std::env::var("SH2_CREDITS_PROOF_DIR") {
            let dir = std::path::Path::new(&out_dir);
            let _ = std::fs::create_dir_all(dir);
            for (name, rast) in [
                ("sh2_256_credits_sh2ee_detected.png", &rast_ee),
                ("sh2_256_credits_vanilla_locked.png", &rast_van),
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
