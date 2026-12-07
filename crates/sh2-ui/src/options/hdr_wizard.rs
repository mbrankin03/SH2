//! 4-Step In-Game Brightness, Contrast & HDR Visual Calibration Wizard (`native-upgrade`, `SH2-97`).
//!
//! Keeps the authentic 1:1 PS2 20-bar `BrightnessCalibration` (`bright_main` `0x00212ec0`)
//! untouched while providing a dedicated visual wizard for QD-OLED / HDR displays:
//! 1. **Black Floor & Shadows (`Brightness 0–7`):** True `0.000 nit` surround with a faint
//!    Silent Hill diamond/halo emblem + 16-step near-black ramp (`0%–8%`).
//! 2. **HDR Peak Specular Clipping (`400–1600 nits`):** HGIG split-luminance target (inner
//!    emblem inside bright surround) for tuning peak specular ceiling.
//! 3. **UI & Subtitles Paper-White (`100–300 nits`):** Dark corridor preview with SH2 subtitle
//!    text and low-health red cross to tune dark-room reading comfort.
//! 4. **Summary & QD-OLED Care:** Side-by-side overview with live `QD-OLED Care Mode` toggle and
//!    `[Save & Apply]`.

use sh2_core::config::video::{
    HDR_PAPER_WHITE_MAX, HDR_PAPER_WHITE_MIN, HDR_PAPER_WHITE_STEP, HDR_PEAK_NITS_MAX,
    HDR_PEAK_NITS_MIN, HDR_PEAK_NITS_STEP,
};
use sh2_core::config::{PS2_BRIGHTNESS_MULTIPLIERS, PS2_MAX_BRIGHTNESS_LEVEL};

use super::render::primitives::draw_polygon;
use super::subscreens::{draw_option_arrow, viewport_512_448, ArrowDir};
use super::OptionsMenu;
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

/// Active step inside [`super::OptionsSubScreen::HdrCalibrationWizard`] (`SH2-97`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HdrWizardStep {
    /// Step 1: True `0.000 nit` OLED black floor & near-black shadow detail (`brightness_level`).
    #[default]
    BlackFloor,
    /// Step 2: HDR peak specular clipping target (`hdr_peak_nits`, `400..=1600`).
    PeakClipping,
    /// Step 3: UI & subtitles paper-white comfort preview (`hdr_paper_white_nits`, `100..=300`).
    UiPaperWhite,
    /// Step 4: Calibrated summary & QD-OLED Care Mode toggle.
    Summary,
}

impl HdrWizardStep {
    /// 1-based step number (`1..=4`).
    #[must_use]
    pub const fn number(self) -> usize {
        match self {
            Self::BlackFloor => 1,
            Self::PeakClipping => 2,
            Self::UiPaperWhite => 3,
            Self::Summary => 4,
        }
    }

    /// Header title for this wizard step (strictly ASCII for PS2 `AtlasFont` glyph compatibility).
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::BlackFloor => "STEP 1 / 4  -  BLACK FLOOR & SHADOWS",
            Self::PeakClipping => "STEP 2 / 4  -  HDR PEAK SPECULAR CLIPPING",
            Self::UiPaperWhite => "STEP 3 / 4  -  UI & SUBTITLES PAPER-WHITE",
            Self::Summary => "STEP 4 / 4  -  CALIBRATION SUMMARY",
        }
    }

    /// Advances to the next step, or returns `None` from [`Self::Summary`].
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::BlackFloor => Some(Self::PeakClipping),
            Self::PeakClipping => Some(Self::UiPaperWhite),
            Self::UiPaperWhite => Some(Self::Summary),
            Self::Summary => None,
        }
    }

    /// Steps backward, or returns `None` from [`Self::BlackFloor`].
    #[must_use]
    pub const fn prev(self) -> Option<Self> {
        match self {
            Self::BlackFloor => None,
            Self::PeakClipping => Some(Self::BlackFloor),
            Self::UiPaperWhite => Some(Self::PeakClipping),
            Self::Summary => Some(Self::UiPaperWhite),
        }
    }
}

/// Adjusts the active wizard step's setting left/right (`direction < 0` = decrease, `> 0` = increase).
pub(crate) fn adjust_hdr_wizard_step(menu: &mut OptionsMenu, direction: i32) -> bool {
    let forward = direction > 0;
    match menu.hdr_wizard_step {
        HdrWizardStep::BlackFloor => {
            let cur = menu.draft_config.game.brightness_level;
            let next = if forward {
                (cur + 1).min(PS2_MAX_BRIGHTNESS_LEVEL)
            } else {
                cur.saturating_sub(1)
            };
            menu.draft_config.game.brightness_level = next;
            next != cur
        }
        HdrWizardStep::PeakClipping => {
            let cur = menu.draft_config.video.hdr_peak_nits;
            let next = if forward {
                (cur + HDR_PEAK_NITS_STEP).min(HDR_PEAK_NITS_MAX)
            } else {
                cur.saturating_sub(HDR_PEAK_NITS_STEP)
                    .max(HDR_PEAK_NITS_MIN)
            };
            menu.draft_config.video.hdr_peak_nits = next;
            next != cur
        }
        HdrWizardStep::UiPaperWhite => {
            let cur = menu.draft_config.video.hdr_paper_white_nits;
            let next = if forward {
                (cur + HDR_PAPER_WHITE_STEP).min(HDR_PAPER_WHITE_MAX)
            } else {
                cur.saturating_sub(HDR_PAPER_WHITE_STEP)
                    .max(HDR_PAPER_WHITE_MIN)
            };
            menu.draft_config.video.hdr_paper_white_nits = next;
            next != cur
        }
        HdrWizardStep::Summary => {
            menu.draft_config.video.oled_care_mode = !menu.draft_config.video.oled_care_mode;
            true
        }
    }
}

/// Draws a centered diamond emblem at `(cx, cy)` with half-radius `r` pixels.
fn draw_diamond(rast: &mut TextRasterizer, cx: i32, cy: i32, r: i32, color: [u8; 4]) {
    if r <= 0 {
        return;
    }
    for dy in -r..=r {
        let half_w = r - dy.abs();
        let y = cy + dy;
        let x0 = cx - half_w;
        if y >= 0 && (y as usize) < rast.height {
            let start = x0.max(0) as usize;
            let end = (cx + half_w + 1).max(0).min(rast.width as i32) as usize;
            if end > start {
                rast.fill_rect(start, y as usize, end - start, 1, color);
            }
        }
    }
}

/// Draws a progress gauge bar inside the wizard panel.
#[allow(clippy::too_many_arguments)]
fn draw_wizard_bar(
    rast: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    frac: f32,
    fill_color: [u8; 4],
) {
    rast.fill_rect(x, y, w, h, [0x1c, 0x1e, 0x24, 0xff]);
    let fill_w = ((w as f32) * frac.clamp(0.0, 1.0)).round() as usize;
    if fill_w > 0 {
        rast.fill_rect(x, y, fill_w, h, fill_color);
    }
    rast.fill_rect(x, y, w, 1, [0x60, 0x68, 0x78, 0xff]);
    rast.fill_rect(x, y + h.saturating_sub(1), w, 1, [0x60, 0x68, 0x78, 0xff]);
}

/// Renders the 4-step Brightness, Contrast & HDR Visual Calibration Wizard (`SH2-97`).
pub fn draw_hdr_calibration_wizard(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let (x_off, scale_x, scale_y) = viewport_512_448(rast);
    let to_c = |cx: f32, cy: f32| -> (i32, i32) {
        (
            (x_off + (cx + 256.0) * scale_x).round() as i32,
            ((cy + 224.0) * scale_y).round() as i32,
        )
    };
    let center_x = (x_off + 256.0 * scale_x).round() as usize;

    // Outer chamfered dark frame with a transparent live-scene preview cutout on Steps 1-3 so
    // the player calibrates directly against the live 3D game scene (or title backdrop) in real time!
    let panel = [
        to_c(-210.0, -172.0),
        to_c(210.0, -172.0),
        to_c(227.0, -152.0),
        to_c(227.0, 184.0),
        to_c(210.0, 200.0),
        to_c(-210.0, 200.0),
        to_c(-227.0, 184.0),
        to_c(-227.0, -152.0),
    ];
    draw_polygon(
        rast,
        &panel,
        Some([0x0d, 0x0e, 0x11, 0xee]),
        Some([0x4c, 0x52, 0x64, 0xff]),
    );

    // Header title
    let title_sz = (18.5 * scale_y).round().max(12.0) as usize;
    font.draw_line_centered(
        rast,
        menu.hdr_wizard_step.title(),
        (center_x, (64.0 * scale_y).round() as usize),
        title_sz,
        Sh2TextColor::White,
        true,
    );

    // Live game scene preview window (x: -180..+180, y: -120..+48 in centered 512×448 space)
    let (bx0, by0) = to_c(-180.0, -120.0);
    let (bx1, by1) = to_c(180.0, 48.0);
    let bx = bx0.max(0) as usize;
    let by = by0.max(0) as usize;
    let bw = (bx1 - bx0).max(1) as usize;
    let bh = (by1 - by0).max(1) as usize;

    // Punch a clean transparent window through the panel on Steps 1-3 so the live 3D game scene
    // shows through at 100% undimmed brightness/HDR while the user adjusts sliders.
    if menu.hdr_wizard_step != HdrWizardStep::Summary {
        for py in by..(by + bh).min(rast.height) {
            let row_start = (py * rast.width + bx) * 4;
            let row_end = (py * rast.width + (bx + bw).min(rast.width)) * 4;
            if row_end <= rast.pixels.len() {
                rast.pixels[row_start..row_end].fill(0);
            }
        }
    }
    // Crisp 1px frame border around the live scene viewport
    let border = [0x68, 0x70, 0x84, 0xff];
    rast.fill_rect(bx, by, bw, 1, border);
    rast.fill_rect(bx, by + bh.saturating_sub(1), bw, 1, border);
    rast.fill_rect(bx, by, 1, bh, border);
    rast.fill_rect(bx + bw.saturating_sub(1), by, 1, bh, border);

    let body_sz = (16.0 * scale_y).round().max(11.0) as usize;
    let val_sz = (20.0 * scale_y).round().max(13.0) as usize;
    let bar_x = (x_off + 116.0 * scale_x).round() as usize;
    let bar_y = (336.0 * scale_y).round() as usize;
    let bar_w = (280.0 * scale_x).round() as usize;
    let bar_h = (12.0 * scale_y).round().max(6.0) as usize;

    match menu.hdr_wizard_step {
        HdrWizardStep::BlackFloor => {
            let lvl = menu
                .draft_config
                .game
                .brightness_level
                .min(PS2_MAX_BRIGHTNESS_LEVEL);
            let mult = PS2_BRIGHTNESS_MULTIPLIERS[lvl as usize];
            // Compact true-black reference badge (bottom strip of live scene viewport)
            let strip_h = (bh * 24) / 100;
            let strip_y = by + bh.saturating_sub(strip_h + 1);
            rast.fill_rect(
                bx + 1,
                strip_y,
                bw.saturating_sub(2),
                strip_h,
                [0, 0, 0, 255],
            );

            let emblem_v = ((14.0 * mult).round() as u32).clamp(4, 48) as u8;
            let er = ((strip_h as f32) * 0.34).round() as i32;
            draw_diamond(
                rast,
                (bx + 14 + er as usize) as i32,
                (strip_y + strip_h / 2) as i32,
                er,
                [emblem_v, emblem_v, emblem_v, 255],
            );

            // 16-step near-black luminance strip (0%..8% sRGB) beside the reference emblem
            let ramp_x = bx + 28 + (er as usize) * 2;
            let ramp_w = bw.saturating_sub(ramp_x.saturating_sub(bx) + 12);
            let seg_w = ramp_w.max(16) / 16;
            let ramp_h = (strip_h * 55) / 100;
            let ramp_y = strip_y + (strip_h.saturating_sub(ramp_h)) / 2;
            for i in 0..16usize {
                let raw = ((i as f32) * 1.5 * mult).round() as u32;
                let c = raw.min(48) as u8;
                rast.fill_rect(
                    ramp_x + i * seg_w,
                    ramp_y,
                    seg_w.saturating_sub(2),
                    ramp_h,
                    [c, c, c, 255],
                );
            }

            font.draw_line_centered(
                rast,
                "Check live scene shadows & adjust until the dark emblem is barely visible",
                (center_x, (292.0 * scale_y).round() as usize),
                body_sz,
                Sh2TextColor::SilverUnselected,
                true,
            );
            let lbl = format!("Brightness Level: {} / 7  ({:.2}x)", lvl, mult);
            font.draw_line_centered(
                rast,
                &lbl,
                (center_x, (314.0 * scale_y).round() as usize),
                val_sz,
                Sh2TextColor::GoldSelected,
                true,
            );
            draw_wizard_bar(
                rast,
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                lvl as f32 / PS2_MAX_BRIGHTNESS_LEVEL as f32,
                [0xc8, 0xb8, 0x70, 0xff],
            );
        }
        HdrWizardStep::PeakClipping => {
            let peak = menu.draft_config.video.hdr_peak_nits;
            let frac = (peak.saturating_sub(HDR_PEAK_NITS_MIN) as f32)
                / (HDR_PEAK_NITS_MAX - HDR_PEAK_NITS_MIN) as f32;
            // Compact HGIG split-luminance badge in top-right corner of the live scene viewport
            let badge_w = (bw * 24) / 100;
            let badge_h = (bh * 36) / 100;
            let badge_x = bx + bw.saturating_sub(badge_w + 10);
            let badge_y = by + 10;
            let surr = (190.0 + frac * 55.0).round().clamp(180.0, 248.0) as u8;
            let inner = surr.saturating_add(((1.0 - frac) * 18.0 + 4.0) as u8);
            rast.fill_rect(badge_x, badge_y, badge_w, badge_h, [surr, surr, surr, 255]);
            let er = ((badge_h as f32) * 0.34).round() as i32;
            draw_diamond(
                rast,
                (badge_x + badge_w / 2) as i32,
                (badge_y + badge_h / 2) as i32,
                er,
                [inner, inner, inner, 255],
            );

            let hint = if menu.draft_config.video.hdr_output {
                "Watch live specular highlights & tune Peak Nits to your OLED ceiling"
            } else {
                "Enable HDR Output (scRGB) to drive live >80-nit specular highlights"
            };
            font.draw_line_centered(
                rast,
                hint,
                (center_x, (292.0 * scale_y).round() as usize),
                body_sz,
                Sh2TextColor::SilverUnselected,
                true,
            );
            let lbl = format!("HDR Peak Brightness: {} nits", peak);
            font.draw_line_centered(
                rast,
                &lbl,
                (center_x, (314.0 * scale_y).round() as usize),
                val_sz,
                Sh2TextColor::GoldSelected,
                true,
            );
            draw_wizard_bar(
                rast,
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                frac,
                [0xff, 0xc8, 0x50, 0xff],
            );
        }
        HdrWizardStep::UiPaperWhite => {
            // Live SH2 subtitle + red low-health cross directly overlaid on the live game scene
            let pw = menu.draft_config.video.hdr_paper_white_nits;
            let frac = (pw.saturating_sub(HDR_PAPER_WHITE_MIN) as f32)
                / (HDR_PAPER_WHITE_MAX - HDR_PAPER_WHITE_MIN) as f32;
            let lum = (165.0 + frac * 90.0).round().clamp(160.0, 255.0) as u8;
            let cx = bx + bw.saturating_sub((34.0 * scale_x).round() as usize);
            let cy = by + (16.0 * scale_y).round() as usize;
            let arm = (16.0 * scale_y).round().max(8.0) as usize;
            let thick = (arm / 3).max(3);
            let red = [lum, (lum / 9), (lum / 9), 255];
            rast.fill_rect(cx + (arm - thick) / 2, cy, thick, arm, red);
            rast.fill_rect(cx, cy + (arm - thick) / 2, arm, thick, red);

            font.draw_line_centered(
                rast,
                "In my restless dreams, I see that town...",
                (center_x, by + (bh * 78) / 100),
                (17.5 * scale_y).round().max(11.0) as usize,
                Sh2TextColor::Custom {
                    top: [lum, lum, lum, 255],
                    bottom: [
                        lum.saturating_sub(24),
                        lum.saturating_sub(24),
                        lum.saturating_sub(24),
                        255,
                    ],
                },
                true,
            );
            font.draw_line_centered(
                rast,
                "Tune subtitle & HUD brightness directly over the live scene",
                (center_x, (292.0 * scale_y).round() as usize),
                body_sz,
                Sh2TextColor::SilverUnselected,
                true,
            );
            let lbl = format!("HDR UI Paper-White: {} nits", pw);
            font.draw_line_centered(
                rast,
                &lbl,
                (center_x, (314.0 * scale_y).round() as usize),
                val_sz,
                Sh2TextColor::GoldSelected,
                true,
            );
            draw_wizard_bar(
                rast,
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                frac,
                [0xc0, 0xd8, 0xff, 0xff],
            );
        }
        HdrWizardStep::Summary => {
            rast.fill_rect(bx, by, bw, bh, [0x11, 0x13, 0x18, 0xdc]);
            let v = &menu.draft_config.video;
            let rows = [
                format!(
                    "Brightness Level:  {} / 7",
                    menu.draft_config.game.brightness_level
                ),
                format!(
                    "HDR Output (scRGB):  {}",
                    if v.hdr_output {
                        "ON (16-bit HDR)"
                    } else {
                        "OFF (SDR 8-bit)"
                    }
                ),
                format!("HDR Peak Brightness:  {} nits", v.hdr_peak_nits),
                format!("HDR UI Paper-White:  {} nits", v.hdr_paper_white_nits),
                format!(
                    "QD-OLED Care Mode:  {}",
                    if v.oled_care_mode {
                        "ON (Auto-Dim + Orbit)"
                    } else {
                        "OFF (PS2 1:1)"
                    }
                ),
            ];
            let step_y = (bh / (rows.len() + 1)).max(16);
            for (i, row) in rows.iter().enumerate() {
                let col = if i == 4 {
                    Sh2TextColor::GoldSelected
                } else {
                    Sh2TextColor::White
                };
                font.draw_line_centered(
                    rast,
                    row,
                    (center_x, by + (i + 1) * step_y),
                    body_sz,
                    col,
                    true,
                );
            }
            font.draw_line_centered(
                rast,
                "Press Left/Right to toggle QD-OLED Care Mode, or Confirm to Save",
                (center_x, (310.0 * scale_y).round() as usize),
                body_sz,
                Sh2TextColor::SilverUnselected,
                true,
            );
        }
    }

    // Pulsing PS2 selection arrows flanking the calibration readout
    draw_option_arrow(rast, -162.0, 102.0, ArrowDir::Left, menu.anim_frame, false);
    draw_option_arrow(rast, 162.0, 102.0, ArrowDir::Right, menu.anim_frame, false);

    // Footer controls hint
    let footer_hint = match menu.hdr_wizard_step {
        HdrWizardStep::Summary => {
            "[L/R] Toggle OLED Care   [Confirm] Save & Exit   [Back] Previous"
        }
        _ => "[L/R] Adjust   [Confirm] Next Step   [Back] Previous / Exit",
    };
    font.draw_line_centered(
        rast,
        footer_hint,
        (center_x, (392.0 * scale_y).round() as usize),
        (15.0 * scale_y).round().max(10.0) as usize,
        Sh2TextColor::Custom {
            top: [0x90, 0x96, 0xa8, 0xff],
            bottom: [0x70, 0x76, 0x88, 0xff],
        },
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::OptionsSubScreen;

    #[test]
    fn hdr_wizard_steps_adjust_and_render_all_four_screens() {
        let font = AtlasFont::load_embedded();
        let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
        menu.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
        menu.hdr_wizard_step = HdrWizardStep::BlackFloor;

        let mut rast = TextRasterizer::new(1280, 720);
        for (idx, expected) in [
            HdrWizardStep::BlackFloor,
            HdrWizardStep::PeakClipping,
            HdrWizardStep::UiPaperWhite,
            HdrWizardStep::Summary,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(menu.hdr_wizard_step, expected);
            assert_eq!(expected.number(), idx + 1);
            assert!(adjust_hdr_wizard_step(&mut menu, 1));
            rast.clear();
            draw_hdr_calibration_wizard(&menu, &font, &mut rast);
            let non_zero = rast
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0)
                .count();
            assert!(
                non_zero > 50_000,
                "Wizard step {expected:?} must render visible UI"
            );
            if let Ok(dir) = std::env::var("SH2_97_WIZARD_PROOF_DIR") {
                let path =
                    std::path::Path::new(&dir).join(format!("hdr_wizard_step_{}.png", idx + 1));
                let _ = std::fs::create_dir_all(&dir);
                image::save_buffer(&path, &rast.pixels, 1280, 720, image::ColorType::Rgba8)
                    .expect("save wizard PNG");
            }
            if let Some(next) = expected.next() {
                menu.hdr_wizard_step = next;
            }
        }
    }
}
