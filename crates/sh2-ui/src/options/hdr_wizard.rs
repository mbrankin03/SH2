//! 3-Column Split-Scene Brightness & HDR Calibration Wizard (`native-upgrade`, `SH2-97`).
//!
//! Keeps the authentic 1:1 PS2 20-bar `BrightnessCalibration` (`bright_main` `0x00212ec0`)
//! untouched while providing a dedicated Silent Hill 2–styled 3-scene calibration screen:
//! - **Left 1/3 (Daytime Fog):** Silent Hill Town East foggy street (before the Lying Figure alley).
//! - **Center 1/3 (Dim Indoor + Doorway):** Wood Side Apartments entrance facing the front door.
//! - **Right 1/3 (Darkness & Highlights):** Toluca Prison dark corridor with specular highlights.
//!
//! `sh2-app` injects real 3D offscreen renders via [`set_custom_wizard_scenes`]; headless unit
//! tests and fallback environments decode retail `.tex` stills automatically.

use std::sync::{Mutex, OnceLock, RwLock};

use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::video::{
    HDR_CONTRAST_MAX, HDR_CONTRAST_MIN, HDR_PAPER_WHITE_MAX, HDR_PAPER_WHITE_MIN,
    HDR_PEAK_NITS_MAX, HDR_PEAK_NITS_MIN,
};
use sh2_core::config::{PS2_BRIGHTNESS_MULTIPLIERS, PS2_MAX_BRIGHTNESS_LEVEL};

use super::subscreens::viewport_512_448;
use super::OptionsMenu;
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

/// Number of interactive rows in the 3-column HDR Calibration Wizard (`0..=6`).
pub const HDR_WIZARD_ROW_COUNT: usize = 7;

/// Decoded RGBA8 reference scene for one column of the HDR calibration triptych.
#[derive(Clone)]
pub struct WizardSceneImage {
    /// Image width in pixels.
    pub width: usize,
    /// Image height in pixels.
    pub height: usize,
    /// Packed RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
    /// True for square PS2 `.tex` stills with 13% baked top/bottom letterbox bars; false for 3D renders.
    pub has_baked_letterbox: bool,
}

/// Cached 3-scene calibration triptych (3D in-engine renders or fallback `.tex` stills).
#[derive(Clone, Default)]
pub struct WizardSceneTriptych {
    /// Left 1/3: Silent Hill Town East daytime fog street.
    pub outdoor_fog: Option<WizardSceneImage>,
    /// Center 1/3: Wood Side Apartments entrance facing the front door.
    pub dim_indoor: Option<WizardSceneImage>,
    /// Right 1/3: Toluca Prison darkness and specular highlights.
    pub dark_night: Option<WizardSceneImage>,
}

static WIZARD_SCENES: OnceLock<WizardSceneTriptych> = OnceLock::new();
static CUSTOM_WIZARD_SCENES: RwLock<Option<WizardSceneTriptych>> = RwLock::new(None);
static CACHED_WIZARD_BG: Mutex<Option<CachedWizardBg>> = Mutex::new(None);

struct CachedWizardBg {
    key: (usize, usize, u8, u32, u16, bool, bool),
    pixels: Vec<u8>,
}

/// Registers real 3D in-engine rendered Silent Hill 2 scenes for the HDR calibration wizard.
pub fn set_custom_wizard_scenes(scenes: WizardSceneTriptych) {
    if let Ok(mut guard) = CUSTOM_WIZARD_SCENES.write() {
        *guard = Some(scenes);
    }
    if let Ok(mut bg) = CACHED_WIZARD_BG.lock() {
        *bg = None;
    }
}

/// Returns `true` if real 3D rendered scenes have already been registered.
#[must_use]
pub fn has_custom_wizard_scenes() -> bool {
    CUSTOM_WIZARD_SCENES
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false)
}

fn load_retail_scene(loader: &TextureLoader, candidates: &[&str]) -> Option<WizardSceneImage> {
    for rel in candidates {
        if let Ok(tex) = loader.load_texture(rel) {
            if tex.width > 0 && tex.height > 0 && tex.rgba.len() == tex.width * tex.height * 4 {
                return Some(WizardSceneImage {
                    width: tex.width,
                    height: tex.height,
                    rgba: tex.rgba,
                    has_baked_letterbox: true,
                });
            }
        }
    }
    None
}

fn wizard_scenes() -> &'static WizardSceneTriptych {
    WIZARD_SCENES.get_or_init(|| {
        let resolver = AssetPathResolver::resolve();
        let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
        WizardSceneTriptych {
            outdoor_fog: load_retail_scene(
                &loader,
                &[
                    "pic/out/p_swamp.tex",
                    "pic/out/p_incar.tex",
                    "pic/out/p_statue_box.tex",
                ],
            ),
            dim_indoor: load_retail_scene(
                &loader,
                &[
                    "pic/apt/clock_close.tex",
                    "pic/etc/savebg1.tex",
                    "pic/htl/p_video.tex",
                ],
            ),
            dark_night: load_retail_scene(
                &loader,
                &[
                    "pic/dls/p_sankaku.tex",
                    "pic/apt/p_safe_close.tex",
                    "pic/etc/savebg1.tex",
                ],
            ),
        }
    })
}

pub(crate) use super::hdr_wizard_input::{adjust_hdr_wizard_row, reset_hdr_wizard_defaults};

/// Builds a 256-entry byte LUT for live exposure, Gamma 2.2 contrast, HDR headroom, and dimming.
fn build_channel_lut(
    exposure: f32,
    peak_boost: f32,
    hdr_contrast: f32,
    hdr_output: bool,
    center_dim: f32,
) -> [u8; 256] {
    let mut lut = [0u8; 256];
    let c_pow = hdr_contrast.clamp(HDR_CONTRAST_MIN, HDR_CONTRAST_MAX);
    for (i, slot) in lut.iter_mut().enumerate() {
        let base = (i as f32 / 255.0).powf(c_pow);
        let lit = base * exposure;
        let graded = if hdr_output {
            // Smooth highlight headroom expansion starting above shadow floor (`0.18`) so
            // adjusting `HDR Peak Nits` (`400..1600`) visibly lifts sky, lights, and pools
            // while keeping deep shadows (`<= 0.18`) anchored near true OLED black.
            if lit > 0.18 {
                let excess = lit - 0.18;
                0.18 + excess * (1.0 + (peak_boost - 1.0) * (excess / (excess + 0.22)))
            } else {
                lit
            }
        } else {
            // Standard SDR roll-off ceiling (`0.84`) so toggling HDR ON/OFF is visibly distinct
            lit.min(0.84) + (lit - 0.84).max(0.0) * 0.25
        };
        *slot = ((graded * center_dim).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    lut
}

/// Blits one calibration scene column into `[col_x0..col_x1)` using a precomputed 256-entry LUT.
#[allow(clippy::too_many_arguments)]
fn blit_scene_column(
    rast: &mut TextRasterizer,
    scene: Option<&WizardSceneImage>,
    col_x0: usize,
    col_x1: usize,
    lut: &[u8; 256],
    fallback_mode: u8,
) {
    let w = rast.width;
    let h = rast.height;
    let x_end = col_x1.min(w);
    let col_w = x_end.saturating_sub(col_x0).max(1);

    if let Some(img) = scene {
        // Zero-math 1:1 fast path for native `640x1080` 3D renders
        if !img.has_baked_letterbox && img.width == col_w && img.height == h {
            for py in 0..h {
                let src_row = &img.rgba[(py * col_w * 4)..((py + 1) * col_w * 4)];
                let dst_row = &mut rast.pixels[((py * w + col_x0) * 4)..((py * w + x_end) * 4)];
                for (s, d) in src_row
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
                {
                    d[0] = lut[s[0] as usize];
                    d[1] = lut[s[1] as usize];
                    d[2] = lut[s[2] as usize];
                    d[3] = 255;
                }
            }
            return;
        }
        let (v_pad, v_span) = if img.has_baked_letterbox {
            (0.13_f32, 0.74_f32)
        } else {
            (0.0_f32, 1.0_f32)
        };
        let target_aspect = col_w as f32 / h.max(1) as f32;
        let active_src_aspect = img.width as f32 / (img.height as f32 * v_span).max(1.0);
        let sx_map: Vec<usize> = (0..col_w)
            .map(|dx| {
                let u_norm = dx as f32 / col_w as f32;
                let su = if active_src_aspect > target_aspect {
                    let span = target_aspect / active_src_aspect;
                    0.5 - span * 0.5 + u_norm * span
                } else {
                    u_norm
                };
                ((su * (img.width - 1) as f32).round() as usize).min(img.width - 1)
            })
            .collect();
        for py in 0..h {
            let v_norm = py as f32 / h.max(1) as f32;
            let sv = if active_src_aspect > target_aspect {
                v_pad + v_norm * v_span
            } else {
                let span = active_src_aspect / target_aspect;
                0.5 - span * (v_span * 0.5) + v_norm * span * v_span
            };
            let sy = ((sv * (img.height - 1) as f32).round() as usize).min(img.height - 1);
            let row_off = sy * img.width * 4;
            let dst_row = &mut rast.pixels[((py * w + col_x0) * 4)..((py * w + x_end) * 4)];
            for (&sx, d) in sx_map.iter().zip(dst_row.as_chunks_mut::<4>().0.iter_mut()) {
                let idx = row_off + sx * 4;
                d[0] = lut[img.rgba[idx] as usize];
                d[1] = lut[img.rgba[idx + 1] as usize];
                d[2] = lut[img.rgba[idx + 2] as usize];
                d[3] = 255;
            }
        }
        return;
    }

    // Atmospheric fallback when retail assets are absent (CI / headless unit tests)
    for py in 0..h {
        let v_norm = py as f32 / h.max(1) as f32;
        for px in col_x0..x_end {
            let u_norm = (px - col_x0) as f32 / col_w as f32;
            let [sr, sg, sb] = match fallback_mode {
                0 => {
                    let f = (0.28 + (1.0 - v_norm) * 0.45 + u_norm * 0.12).clamp(0.0, 1.0);
                    [f * 0.90, f * 0.93, f * 0.92]
                }
                1 => {
                    let v = if (0.35..0.65).contains(&u_norm) && (0.22..0.48).contains(&v_norm) {
                        0.85
                    } else {
                        0.12 * (1.0 - v_norm * 0.5)
                    };
                    [v, v * 0.96, v * 0.92]
                }
                _ => {
                    let (dx, dy) = (u_norm - 0.72, v_norm - 0.32);
                    let s = (1.0 - (dx * dx + dy * dy).sqrt() * 3.8).max(0.0).powi(3);
                    [s * 1.15, s * 0.85, s * 0.55]
                }
            };
            let dst = (py * w + px) * 4;
            rast.pixels[dst] = lut[(sr.clamp(0.0, 1.0) * 255.0) as usize];
            rast.pixels[dst + 1] = lut[(sg.clamp(0.0, 1.0) * 255.0) as usize];
            rast.pixels[dst + 2] = lut[(sb.clamp(0.0, 1.0) * 255.0) as usize];
            rast.pixels[dst + 3] = 255;
        }
    }
}

/// Draws a single SH2-styled horizontal slider track + thumb tick inside the center column.
#[allow(clippy::too_many_arguments)]
fn draw_slider_track(
    rast: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    frac: f32,
    selected: bool,
) {
    let track_h = (h / 4).max(2);
    let track_y = y + (h.saturating_sub(track_h)) / 2;
    let track_col = if selected {
        [0xd8, 0xc8, 0x88, 0xff]
    } else {
        [0x5c, 0x62, 0x6c, 0xff]
    };
    let fill_col = if selected {
        [0xf5, 0xe4, 0xa8, 0xff]
    } else {
        [0x88, 0x90, 0x9c, 0xff]
    };
    rast.fill_rect(x, track_y, w, track_h, [0x2a, 0x2c, 0x32, 0xff]);
    let fill_w = ((w as f32) * frac.clamp(0.0, 1.0)).round() as usize;
    if fill_w > 0 {
        rast.fill_rect(x, track_y, fill_w, track_h, fill_col);
    }
    // Vertical thumb marker
    let thumb_w = (track_h * 2).max(4);
    let thumb_x = x + fill_w.min(w.saturating_sub(thumb_w));
    rast.fill_rect(thumb_x, y, thumb_w, h, track_col);
}

/// Renders the 3-column Silent Hill 2 Brightness & HDR Calibration Wizard (`SH2-97`).
pub fn draw_hdr_calibration_wizard(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let w = rast.width;
    let h = rast.height;
    let (_, _, scale_y) = viewport_512_448(rast);

    let lvl = menu
        .draft_config
        .game
        .brightness_level
        .min(PS2_MAX_BRIGHTNESS_LEVEL);
    let exposure = PS2_BRIGHTNESS_MULTIPLIERS[lvl as usize];
    let peak = menu.draft_config.video.hdr_peak_nits;
    let peak_frac = (peak.saturating_sub(HDR_PEAK_NITS_MIN) as f32)
        / (HDR_PEAK_NITS_MAX - HDR_PEAK_NITS_MIN) as f32;
    let peak_boost = 0.70 + peak_frac * 1.45;
    let hdr_contrast = menu
        .draft_config
        .video
        .hdr_contrast
        .clamp(HDR_CONTRAST_MIN, HDR_CONTRAST_MAX);
    let contrast_frac = (hdr_contrast - HDR_CONTRAST_MIN) / (HDR_CONTRAST_MAX - HDR_CONTRAST_MIN);
    let contrast_key = (hdr_contrast * 100.0).round() as u16;
    let hdr_output = menu.draft_config.video.hdr_output;
    let pw = menu.draft_config.video.hdr_paper_white_nits;
    let pw_frac = (pw.saturating_sub(HDR_PAPER_WHITE_MIN) as f32)
        / (HDR_PAPER_WHITE_MAX - HDR_PAPER_WHITE_MIN) as f32;

    let col1_end = w / 3;
    let col2_end = (w * 2) / 3;
    let center_w = col2_end.saturating_sub(col1_end);
    let custom_loaded = has_custom_wizard_scenes();
    let bg_key = (w, h, lvl, peak, contrast_key, hdr_output, custom_loaded);

    // 1. Reuse cached 3-scene backdrop + scrim washes when only row focus or mouse cursor changed
    let mut cache_hit = false;
    if let Ok(guard) = CACHED_WIZARD_BG.lock() {
        if let Some(ref bg) = *guard {
            if bg.key == bg_key && bg.pixels.len() == rast.pixels.len() {
                rast.pixels.copy_from_slice(&bg.pixels);
                cache_hit = true;
            }
        }
    }
    if !cache_hit {
        let custom_guard = CUSTOM_WIZARD_SCENES.read().ok();
        let custom_ref = custom_guard.as_ref().and_then(|g| g.as_ref());
        let fallback_ref = if custom_ref.is_none() {
            Some(wizard_scenes())
        } else {
            None
        };
        let scenes = custom_ref
            .or(fallback_ref)
            .expect("wizard scenes available");
        let full_lut = build_channel_lut(exposure, peak_boost, hdr_contrast, hdr_output, 1.0);
        let center_lut = build_channel_lut(exposure, peak_boost, hdr_contrast, hdr_output, 0.85);
        blit_scene_column(rast, scenes.outdoor_fog.as_ref(), 0, col1_end, &full_lut, 0);
        blit_scene_column(
            rast,
            scenes.dim_indoor.as_ref(),
            col1_end,
            col2_end,
            &center_lut,
            1,
        );
        blit_scene_column(rast, scenes.dark_night.as_ref(), col2_end, w, &full_lut, 2);

        // Crisp vertical dividers + dark washes over top/lower center column for slider legibility
        rast.fill_rect(col1_end, 0, 2, h, [0x14, 0x16, 0x1a, 0xff]);
        rast.fill_rect(col2_end, 0, 2, h, [0x14, 0x16, 0x1a, 0xff]);
        let wash_y = (h * 42) / 100;
        rast.fill_rect(
            col1_end + 2,
            wash_y,
            center_w.saturating_sub(2),
            h - wash_y,
            [0x09, 0x0a, 0x0d, 0xba],
        );
        rast.fill_rect(
            col1_end + 2,
            0,
            center_w.saturating_sub(2),
            (h * 24) / 100,
            [0x09, 0x0a, 0x0d, 0xaa],
        );
        if let Ok(mut guard) = CACHED_WIZARD_BG.lock() {
            *guard = Some(CachedWizardBg {
                key: bg_key,
                pixels: rast.pixels.clone(),
            });
        }
    }

    let center_x = col1_end + center_w / 2;

    // 2. Top SH2 instructional header inside the center column
    let hdr_sz = (14.5 * scale_y).round().max(11.0) as usize;
    let hdr_lines = [
        "ADJUST THE BRIGHTNESS & HDR SETTINGS.",
        "DO NOT LOSE DETAIL IN THE SHADOWS AND",
        "AVOID OVER-BRIGHTENING THE IMAGE.",
    ];
    for (i, line) in hdr_lines.iter().enumerate() {
        font.draw_line_centered(
            rast,
            line,
            (center_x, (h * (6 + i * 5)) / 100),
            hdr_sz,
            Sh2TextColor::White,
            true,
        );
    }

    // Subtle column captions along the bottom-left / bottom-right corners
    let tag_sz = (12.5 * scale_y).round().max(10.0) as usize;
    font.draw_line_centered(
        rast,
        "DAYTIME FOG",
        (col1_end / 2, (h * 93) / 100),
        tag_sz,
        Sh2TextColor::SilverUnselected,
        true,
    );
    font.draw_line_centered(
        rast,
        "DARKNESS & HIGHLIGHTS",
        (col2_end + (w - col2_end) / 2, (h * 93) / 100),
        tag_sz,
        Sh2TextColor::SilverUnselected,
        true,
    );

    // Live UI Paper-White subtitle preview at bottom of Right column (scaled by `hdr_paper_white_nits`)
    let pw_lum = (165.0 + pw_frac * 90.0).round().clamp(160.0, 255.0) as u8;
    font.draw_line_centered(
        rast,
        "In my restless dreams...",
        (col2_end + (w - col2_end) / 2, (h * 84) / 100),
        (14.0 * scale_y).round().max(10.0) as usize,
        Sh2TextColor::Custom {
            top: [pw_lum, pw_lum, pw_lum, 255],
            bottom: [
                pw_lum.saturating_sub(24),
                pw_lum.saturating_sub(24),
                pw_lum.saturating_sub(24),
                255,
            ],
        },
        true,
    );

    // Subtle peak-clipping calibration target label in upper-right corner (the live GPU scRGB
    // pass overlays true `peak_nits` vs `0.90 * peak_nits` squares directly inside this box).
    let right_cx = col2_end + (w - col2_end) / 2;
    let box_sz = (h * 11) / 100;
    let box_x = right_cx.saturating_sub(box_sz / 2);
    let box_y = (h * 6) / 100;
    rast.fill_rect(
        box_x.saturating_sub(2),
        box_y.saturating_sub(2),
        box_sz + 4,
        box_sz + 4,
        [0x50, 0x54, 0x5c, 0xff],
    );
    rast.fill_rect(box_x, box_y, box_sz, box_sz, [0xf2, 0xf2, 0xf2, 0xff]);
    let inner_pad = (box_sz / 4).max(6);
    rast.fill_rect(
        box_x + inner_pad,
        box_y + inner_pad,
        box_sz.saturating_sub(inner_pad * 2),
        box_sz.saturating_sub(inner_pad * 2),
        [0xd8, 0xd8, 0xd8, 0xff],
    );
    font.draw_line_centered(
        rast,
        &format!("PEAK CLIP TARGET ({peak} NITS)"),
        (right_cx, box_y + box_sz + (h * 2) / 100),
        (11.0 * scale_y).round().max(9.0) as usize,
        Sh2TextColor::SilverUnselected,
        true,
    );

    // 3. Seven live interactive rows in the center column (SH2-style gold/crimson highlight + sliders)
    let row_h = ((h * 62) / 1000).max(24);
    let rows_top_y = (h * 44) / 100;
    let label_x = col1_end + (center_w * 5) / 100;
    let val_x = col1_end + (center_w * 50) / 100;
    let track_x = col1_end + (center_w * 70) / 100;
    let track_w = (center_w * 25) / 100;
    let row_sz = (13.0 * scale_y).round().max(10.0) as usize;

    let rows: [(&str, String, Option<f32>); HDR_WIZARD_ROW_COUNT] = [
        (
            "HDR Output (scRGB)",
            if menu.draft_config.video.hdr_output {
                "ON".to_string()
            } else {
                "OFF".to_string()
            },
            Some(if menu.draft_config.video.hdr_output {
                1.0
            } else {
                0.0
            }),
        ),
        ("HDR Peak Nits", format!("{peak}"), Some(peak_frac)),
        (
            "Brightness",
            format!("{lvl} ({exposure:.2}x)"),
            Some(lvl as f32 / PS2_MAX_BRIGHTNESS_LEVEL as f32),
        ),
        (
            "HDR Contrast",
            format!("{hdr_contrast:.2}"),
            Some(contrast_frac),
        ),
        ("UI Paper-White", format!("{pw}"), Some(pw_frac)),
        (
            "QD-OLED Care",
            if menu.draft_config.video.oled_care_mode {
                "ON".to_string()
            } else {
                "OFF".to_string()
            },
            Some(if menu.draft_config.video.oled_care_mode {
                1.0
            } else {
                0.0
            }),
        ),
        ("Reset to Default", String::new(), None),
    ];

    for (idx, (label, val, slider_frac)) in rows.iter().enumerate() {
        let ry = rows_top_y + idx * row_h;
        let selected = idx == menu.hdr_wizard_row;
        let is_action_btn = slider_frac.is_none();
        let (bx, bw) = if is_action_btn {
            let bw = (center_w * 46) / 100;
            (center_x.saturating_sub(bw / 2), bw)
        } else {
            (col1_end + 8, center_w.saturating_sub(16))
        };
        if selected {
            rast.fill_rect(
                bx,
                ry.saturating_sub(2),
                bw,
                row_h.saturating_sub(2),
                [0x6e, 0x1e, 0x1c, 0xc8],
            );
            rast.fill_rect(bx, ry.saturating_sub(2), bw, 1, [0xc8, 0xb0, 0x70, 0xd0]);
        } else if is_action_btn {
            rast.fill_rect(
                bx,
                ry.saturating_sub(2),
                bw,
                row_h.saturating_sub(2),
                [0x18, 0x1a, 0x20, 0xc8],
            );
            rast.fill_rect(bx, ry.saturating_sub(2), bw, 1, [0x4c, 0x52, 0x5c, 0xd0]);
        }
        let text_col = if selected {
            Sh2TextColor::GoldSelected
        } else {
            Sh2TextColor::SilverUnselected
        };
        let text_y = ry + (row_h.saturating_sub(row_sz)) / 2;
        if is_action_btn {
            font.draw_line_centered(rast, label, (center_x, text_y), row_sz, text_col, true);
        } else {
            font.draw_line_styled(rast, label, (label_x, text_y), row_sz, text_col, true);
            font.draw_line_styled(rast, val, (val_x, text_y), row_sz, text_col, true);
            if let Some(frac) = slider_frac {
                draw_slider_track(
                    rast,
                    track_x,
                    ry + (row_h / 4),
                    track_w,
                    (row_h / 2).max(10),
                    *frac,
                    selected,
                );
            }
        }
    }

    // 4. Bottom controls prompt bar inside center column
    font.draw_line_centered(
        rast,
        "[Up/Down] Select  [L/R] Adjust  [Confirm] Save  [Back] Cancel",
        (center_x, (h * 93) / 100),
        tag_sz,
        Sh2TextColor::White,
        true,
    );
}
