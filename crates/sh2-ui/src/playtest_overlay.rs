//! Compact high-contrast Playtest Debug Overlay corner HUD rasterizer (`SH2-201`).
//!
//! Renders a [`PlaytestOverlaySnapshot`] into any [`TextRasterizer`] with a dark semi-transparent
//! backdrop, double contrast border (dark outer halo + light inner hairline), and drop-shadowed
//! color-coded text so it remains crisp and legible over both pitch-black indoor rooms (`er01`)
//! and bright outdoor fog (`ob01`, `wp01`, `ca12`).

use sh2_debug::{PlaytestLineTone, PlaytestOverlayLine, PlaytestOverlaySnapshot};

use crate::font::TextRasterizer;

/// Default top-left screen margin (in rasterizer pixels) used by [`draw_playtest_overlay`].
pub const PLAYTEST_OVERLAY_MARGIN_PX: usize = 10;

/// Horizontal padding inside the overlay panel border (in pixels at `scale = 1`).
const PANEL_PAD_X: usize = 8;

/// Vertical padding inside the overlay panel border (in pixels at `scale = 1`).
const PANEL_PAD_Y: usize = 6;

/// Vertical pitch between consecutive text lines (in pixels at `scale = 1`: 8px glyph + 4px gap).
const LINE_STEP_Y: usize = 12;

/// Semi-transparent deep charcoal backdrop (`~85%` opacity) ensuring legibility over bright fog.
const PANEL_BG_COLOR: [u8; 4] = [10, 13, 18, 218];

/// Outer 1px dark halo framing the panel cleanly over bright outdoor fog.
const PANEL_OUTER_BORDER_COLOR: [u8; 4] = [0, 0, 0, 225];

/// Inner 1px crisp cool-slate border framing the panel cleanly over pitch-black indoor rooms.
const PANEL_INNER_BORDER_COLOR: [u8; 4] = [175, 195, 215, 185];

/// Subtle horizontal divider separating the header (title + FPS) from telemetry rows.
const HEADER_DIVIDER_COLOR: [u8; 4] = [120, 140, 165, 140];

/// Bounding rectangle (in rasterizer pixels) occupied by the rendered Playtest Debug Overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaytestOverlayRect {
    /// Left X coordinate in pixels.
    pub x: usize,
    /// Top Y coordinate in pixels.
    pub y: usize,
    /// Panel width in pixels.
    pub width: usize,
    /// Panel height in pixels.
    pub height: usize,
}

/// Computes the exact pixel `(width, height)` required to draw `lines` at integer glyph `scale`.
#[must_use]
pub fn measure_playtest_overlay(lines: &[PlaytestOverlayLine], scale: usize) -> (usize, usize) {
    let s = scale.max(1);
    let max_chars = lines
        .iter()
        .map(|l| l.text.chars().count())
        .max()
        .unwrap_or(0);
    let text_w = max_chars * 8 * s;
    let line_count = lines.len();
    let header_extra = if line_count > 1 { 4 * s } else { 0 };
    let text_h = if line_count == 0 {
        0
    } else {
        (line_count - 1) * LINE_STEP_Y * s + 8 * s + header_extra
    };
    let width = text_w + (PANEL_PAD_X * 2 + 4) * s;
    let height = text_h + (PANEL_PAD_Y * 2 + 4) * s;
    (width, height)
}

/// Renders the Playtest Debug Overlay at the default top-left corner margin (`10, 10`) of `rasterizer`.
///
/// Automatically chooses integer glyph scale `1` for standard/compact buffers (`width < 2200`) and
/// `2` for ultra-high-resolution (`>= 2200px` wide) buffers.
pub fn draw_playtest_overlay(
    snapshot: &PlaytestOverlaySnapshot,
    rasterizer: &mut TextRasterizer,
) -> PlaytestOverlayRect {
    let scale = if rasterizer.width >= 2200 { 2 } else { 1 };
    draw_playtest_overlay_at(
        snapshot,
        PLAYTEST_OVERLAY_MARGIN_PX,
        PLAYTEST_OVERLAY_MARGIN_PX,
        scale,
        rasterizer,
    )
}

/// Renders the Playtest Debug Overlay at an explicit `(origin_x, origin_y)` position and integer
/// glyph `scale` into `rasterizer`, returning the drawn [`PlaytestOverlayRect`].
pub fn draw_playtest_overlay_at(
    snapshot: &PlaytestOverlaySnapshot,
    origin_x: usize,
    origin_y: usize,
    scale: usize,
    rasterizer: &mut TextRasterizer,
) -> PlaytestOverlayRect {
    let s = scale.max(1);
    let lines = snapshot.format_lines();
    let (raw_w, raw_h) = measure_playtest_overlay(&lines, s);

    if rasterizer.width == 0
        || rasterizer.height == 0
        || origin_x >= rasterizer.width
        || origin_y >= rasterizer.height
    {
        return PlaytestOverlayRect {
            x: origin_x,
            y: origin_y,
            width: 0,
            height: 0,
        };
    }

    let panel_w = raw_w.min(rasterizer.width.saturating_sub(origin_x));
    let panel_h = raw_h.min(rasterizer.height.saturating_sub(origin_y));

    // 1. Dark semi-transparent backdrop
    rasterizer.fill_rect(origin_x, origin_y, panel_w, panel_h, PANEL_BG_COLOR);

    // 2. Dual-contrast frame: dark outer halo + bright inner hairline
    rasterizer.draw_rect_outline(
        origin_x,
        origin_y,
        panel_w,
        panel_h,
        1,
        PANEL_OUTER_BORDER_COLOR,
    );
    if panel_w > 2 && panel_h > 2 {
        rasterizer.draw_rect_outline(
            origin_x + 1,
            origin_y + 1,
            panel_w - 2,
            panel_h - 2,
            1,
            PANEL_INNER_BORDER_COLOR,
        );
    }

    // 3. Draw color-coded lines with drop shadow, clipped cleanly to panel interior
    let text_x = origin_x + (PANEL_PAD_X + 2) * s;
    let mut cursor_y = origin_y + (PANEL_PAD_Y + 2) * s;
    let max_text_chars = panel_w.saturating_sub((PANEL_PAD_X * 2 + 4) * s) / (8 * s);

    for (idx, line) in lines.iter().enumerate() {
        if cursor_y + 8 * s > origin_y + panel_h {
            break;
        }
        let clipped: String = line.text.chars().take(max_text_chars).collect();
        rasterizer.draw_text(&clipped, text_x, cursor_y, s, tone_color(line.tone), true);

        if idx == 0 && lines.len() > 1 {
            let div_y = cursor_y + 9 * s;
            let div_w = panel_w.saturating_sub((PANEL_PAD_X * 2 + 4) * s);
            if div_y < origin_y + panel_h && div_w > 0 {
                rasterizer.fill_rect(text_x, div_y, div_w, s, HEADER_DIVIDER_COLOR);
            }
            cursor_y += (LINE_STEP_Y + 4) * s;
        } else {
            cursor_y += LINE_STEP_Y * s;
        }
    }

    PlaytestOverlayRect {
        x: origin_x,
        y: origin_y,
        width: panel_w,
        height: panel_h,
    }
}

/// Maps each [`PlaytestLineTone`] to a high-contrast RGBA8 color readable on `PANEL_BG_COLOR`.
const fn tone_color(tone: PlaytestLineTone) -> [u8; 4] {
    match tone {
        PlaytestLineTone::Header => [252, 218, 92, 255],
        PlaytestLineTone::Stage => [242, 246, 252, 255],
        PlaytestLineTone::Player => [142, 242, 172, 255],
        PlaytestLineTone::Camera => [132, 226, 252, 255],
        PlaytestLineTone::Fog => [222, 214, 248, 255],
        PlaytestLineTone::Audio => [252, 198, 138, 255],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::collision::SurfaceMaterial;
    use sh2_debug::PlaytestCameraMode;

    fn sample_snapshot() -> PlaytestOverlaySnapshot {
        PlaytestOverlaySnapshot {
            stage_id: Some(4),
            stage_name: "Forest Trail & Graveyard".to_string(),
            room_id: "ca12".to_string(),
            loaded_outdoor_tiles: vec!["ca11".to_string(), "ca12".to_string()],
            player_pos_mm: [-1234.5, 0.0, 5678.9],
            player_yaw_deg: 45.0,
            floor_material: SurfaceMaterial::Gravel,
            player_hp: 100.0,
            player_max_hp: 100.0,
            player_life_state: sh2_debug::PlaytestPlayerLifeState::Alive,
            camera_eye_mm: [-1500.0, -1800.0, 6200.0],
            camera_mode: PlaytestCameraMode::Ps2Rail,
            cam_slot_index: Some(7),
            fcl_env_zone: Some(1),
            fog_near_mm: 19000.0,
            fog_far_mm: 33000.0,
            bgm_page: 4,
            bgm_track: Some("bgm_101.aix".to_string()),
            playing_ambient_se_ids: vec![0x3E80],
            frame_time_ms: 16.67,
            frame_phases_ms: sh2_debug::PlaytestFramePhasesMs::default(),
            present_mode: "AutoNoVsync".to_string(),
            active_dev_assists: Vec::new(),
        }
    }

    #[test]
    fn overlay_is_high_contrast_over_both_pure_black_and_pure_white() {
        let snap = sample_snapshot();

        for (label, bg) in [
            ("black", [0u8, 0, 0, 255]),
            ("white", [255u8, 255, 255, 255]),
        ] {
            let mut r = TextRasterizer::new(640, 360);
            r.fill_rect(0, 0, 640, 360, bg);
            let rect = draw_playtest_overlay(&snap, &mut r);

            assert!(
                rect.width > 200 && rect.width <= 630,
                "{label}: bad width {}",
                rect.width
            );
            assert!(
                rect.height > 70 && rect.height <= 160,
                "{label}: bad height {}",
                rect.height
            );

            // Count bright glyph pixels and dark backdrop pixels inside the panel rect
            let mut bright_glyph_px = 0usize;
            let mut dark_backdrop_px = 0usize;
            for y in rect.y..rect.y + rect.height {
                for x in rect.x..rect.x + rect.width {
                    let o = (y * r.width + x) * 4;
                    let lum = (u32::from(r.pixels[o])
                        + u32::from(r.pixels[o + 1])
                        + u32::from(r.pixels[o + 2]))
                        / 3;
                    if lum >= 150 {
                        bright_glyph_px += 1;
                    } else if lum <= 70 {
                        dark_backdrop_px += 1;
                    }
                }
            }
            assert!(
                bright_glyph_px > 500,
                "{label}: expected legible bright text pixels, got {bright_glyph_px}"
            );
            assert!(
                dark_backdrop_px > 5000,
                "{label}: expected dark backdrop contrast pixels, got {dark_backdrop_px}"
            );

            // Pixels outside the panel must remain completely untouched
            let outside_ofs = (350 * r.width + 630) * 4;
            assert_eq!(&r.pixels[outside_ofs..outside_ofs + 4], &bg);
        }
    }

    #[test]
    fn overlay_clips_safely_on_tiny_buffers_without_panicking() {
        let snap = sample_snapshot();
        let mut tiny = TextRasterizer::new(32, 20);
        let rect = draw_playtest_overlay(&snap, &mut tiny);
        assert!(rect.width <= 22);
        assert!(rect.height <= 10);

        let mut zero = TextRasterizer::new(0, 0);
        let zrect = draw_playtest_overlay(&snap, &mut zero);
        assert_eq!(zrect.width, 0);
        assert_eq!(zrect.height, 0);
    }

    #[test]
    fn worst_case_long_lines_fit_measured_canvas_without_clipping() {
        let snap = PlaytestOverlaySnapshot {
            stage_id: Some(7),
            stage_name: "Blue Creek Apartments (2F)".to_string(),
            room_id: "ap102".to_string(),
            loaded_outdoor_tiles: (0..9).map(|i| format!("ca{i:02}")).collect(),
            player_pos_mm: [-98765.4, -12345.6, -54321.0],
            player_yaw_deg: -179.9,
            floor_material: SurfaceMaterial::Concrete,
            player_hp: 42.5,
            player_max_hp: 100.0,
            player_life_state: sh2_debug::PlaytestPlayerLifeState::Alive,
            camera_eye_mm: [-99999.9, -24500.0, -55555.5],
            camera_mode: PlaytestCameraMode::OverTheShoulder { shoulder: "Right" },
            cam_slot_index: Some(128),
            fcl_env_zone: Some(12),
            fog_near_mm: 19000.0,
            fog_far_mm: 33000.0,
            bgm_page: 47,
            bgm_track: Some("bgm_hotel_otherworld_long_track.aix".to_string()),
            playing_ambient_se_ids: vec![0x3E80, 0x3E81, 0x3E82, 0x3E83, 0x3E84, 0x3E85],
            frame_time_ms: 16.67,
            frame_phases_ms: sh2_debug::PlaytestFramePhasesMs {
                sim_ms: 1.25,
                encode_3d_ms: 3.45,
                hud_ui_ms: 0.15,
                acquire_ms: 0.40,
                submit_present_ms: 0.90,
            },
            present_mode: "AutoNoVsync".to_string(),
            active_dev_assists: Vec::new(),
        };
        let lines = snap.format_lines();
        let (measured_w, measured_h) = measure_playtest_overlay(&lines, 1);
        let mut r = TextRasterizer::new(measured_w, measured_h);
        let rect = draw_playtest_overlay_at(&snap, 0, 0, 1, &mut r);

        assert_eq!(rect.width, measured_w);
        assert_eq!(rect.height, measured_h);
        let max_chars = lines
            .iter()
            .map(|l| l.text.chars().count())
            .max()
            .unwrap_or(0);
        let capacity_chars = rect.width.saturating_sub(PANEL_PAD_X * 2 + 4) / 8;
        assert!(
            capacity_chars >= max_chars,
            "measured canvas capacity {capacity_chars} < longest line {max_chars}"
        );
    }
}
