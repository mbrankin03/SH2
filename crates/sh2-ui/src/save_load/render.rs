//! Renderer for `MC/mc_menu.c` (`mcDrawMenu`, `mcDrawBG`, `mcDrawBGWord`, `mcDrawFrame`,
//! `mcDrawSlot`, `mcDrawPlace`, `mcDrawAddInfo`, `mcDrawStatus`).
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):** `MC/mc_menu.c` (`0x00245620..0x002477a0`),
//!   `tag_curve1` (`0x0034f270`), `tag_curve2` (`0x0034f280`), `fontSetColor(10)` (`0x002baf10`).
//! - **Retail PC (`sh2pc.exe`):** `FUN_0044b490` (`savebg` `0x40` dimming), `FUN_0044de20`
//!   (folder/tabs), `FUN_0044fc40` / `FUN_00452150` (`mcDrawBGWord`), `FUN_00450770` (selection
//!   bar), `FUN_00450ab0` (list-boundary corner triangles), `FUN_00450e70` (Yes/No highlight box).

use super::canvas::{gs_channel_to_u8, McCanvas};
use super::render_slots::draw_slots;
use super::render_status::draw_status;
use super::state::{mc_get_blink_alpha, save_point_location_name, SaveLoadMode, SaveLoadScreen};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

/// Retail PC Save/Load background for Main Scenario (`sh2pc.exe` `0x0044b3e0`).
pub const SAVEBG_TBN2_PATH: &str = "menu/mc/savebg.tbn2";
/// Retail PC Save/Load background for *Born from a Wish* (`sh2pc.exe` `0x0044b3e0`).
pub const SAVEBG2_TBN2_PATH: &str = "menu/mc/savebg2.tbn2";

/// `tag_curve1` (`SLUS_202.28` `0x0034f270`, `mcDrawFrame` `0x00245770`): tab top corner offsets.
pub const TAG_CURVE_1: [i8; 10] = [3, 18, 5, 10, 8, 5, 13, 1, 16, 0];
/// `tag_curve2` (`SLUS_202.28` `0x0034f280`, `mcDrawFrame` `0x00245770`): folder body corner offsets.
pub const TAG_CURVE_2: [i8; 8] = [0, 8, 1, 3, 3, 1, 8, 0];

/// `mcDrawFrame` (`0x00245770`): inactive tab fill `0x40000030` (`R=0x30, G=0, B=0, A=0x40/0x80`).
const COLOR_INACTIVE_TAB_FILL: [u8; 4] = [gs_channel_to_u8(0x30), 0, 0, gs_channel_to_u8(0x40)];
/// `mcDrawFrame` (`0x00245770`): folder outline `0x60000000` (75% alpha black).
const COLOR_FRAME_OUTLINE: [u8; 4] = [0, 0, 0, gs_channel_to_u8(0x60)];

/// `mcDrawFrame` (`0x00245770:1287, 1294`): active tab label `(0x80, 0x80, 0x60, 0x50)`.
const COLOR_TAB_ACTIVE: Sh2TextColor = Sh2TextColor::Custom {
    top: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x60),
        gs_channel_to_u8(0x50),
    ],
    bottom: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x60),
        gs_channel_to_u8(0x50),
    ],
};
/// `mcDrawFrame` (`0x00245770:1290, 1297`): inactive tab label `(0, 0, 0, 0x30)`.
const COLOR_TAB_INACTIVE: Sh2TextColor = Sh2TextColor::Custom {
    top: [0, 0, 0, gs_channel_to_u8(0x30)],
    bottom: [0, 0, 0, gs_channel_to_u8(0x30)],
};
/// `mcDrawBGWord` (`0x00247630:1880`): PS2 EN watermark `(0x80, 0x80, 0x80, 0x1c)`.
const COLOR_BG_WORD_EN: [u8; 4] = [
    gs_channel_to_u8(0x80),
    gs_channel_to_u8(0x80),
    gs_channel_to_u8(0x80),
    gs_channel_to_u8(0x1c),
];

/// Renders the 1:1 PS2 / Retail PC `MC/mc_menu.c` Save/Load screen onto `rasterizer`.
pub fn draw_save_load_screen(
    screen: &SaveLoadScreen,
    savebg_rgba: Option<(&[u8], usize, usize)>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    let c = McCanvas::from_viewport(rasterizer.width, rasterizer.height);

    // 1. `mcDrawBG` (`0x00247310`) / `FUN_0044b490`: dimmed `savebg.tbn2` cover-fill.
    draw_bg(rasterizer, savebg_rgba);

    // 2. `mcDrawBGWord` (`0x00247630`) + `mcPutBigFont` (`0x00245620`) / `FUN_00452150`.
    draw_bg_word(screen, &c, font, rasterizer);

    // 3. `mcDrawFrame` (`0x00245770`) / `FUN_0044de20`: curved folder tabs & outline.
    draw_frame(screen, &c, font, rasterizer);

    // 4. `mcDrawSlot` (`0x00245e30`), `mcDrawPlace` (`0x002467a0`), `mcDrawAddInfo` (`0x00246910`).
    let sel_alpha = blink_highlight_alpha(screen.blink_phase);
    draw_slots(screen, &c, font, rasterizer, sel_alpha);

    // 5. `mcDrawStatus` (`0x00246c30`) / `FUN_00450e70`: bottom stats or Yes/No confirmation.
    draw_status(screen, &c, font, rasterizer, sel_alpha);
}

/// Computes the blinking amber highlight alpha from `mcDrawSlot:1437-1439`
/// (`(mcGetBlinkAlpha() + 0x20) / 0x80`).
#[inline]
fn blink_highlight_alpha(blink_phase: f32) -> u8 {
    let blink = mc_get_blink_alpha(blink_phase);
    gs_channel_to_u8((blink + 0x20).clamp(0, 0x80) as u8)
}

/// `mcDrawBG` (`0x00247310:1845`: `0x3f80000080404040`) / `sh2pc.exe` `FUN_0044b490:6627`
/// (`0x404040`): aspect-preserving cover-fill across the full viewport with `0x40/0x80` (`0.5×`)
/// brightness modulation.
fn draw_bg(dst: &mut TextRasterizer, savebg_rgba: Option<(&[u8], usize, usize)>) {
    let Some((src_rgba, src_w, src_h)) = savebg_rgba else {
        dst.fill_rect(0, 0, dst.width, dst.height, [0, 0, 0, 255]);
        return;
    };
    if src_w == 0 || src_h == 0 || dst.width == 0 || dst.height == 0 {
        return;
    }
    let dst_aspect = dst.width as f32 / dst.height as f32;
    let src_aspect = src_w as f32 / src_h as f32;
    let (u0, u_span, v0, v_span) = if dst_aspect > src_aspect {
        let vis_v = src_aspect / dst_aspect;
        (0.0, 1.0, (1.0 - vis_v) * 0.5, vis_v)
    } else {
        let vis_u = dst_aspect / src_aspect;
        ((1.0 - vis_u) * 0.5, vis_u, 0.0, 1.0)
    };
    let dw = dst.width;
    let dh = dst.height;
    let src_stride = src_w * 4;
    let dst_stride = dw * 4;
    if src_rgba.len() < src_h * src_stride {
        return;
    }
    let du_dx = u_span / dw as f32;
    let src_w_f = src_w as f32;
    let src_w_max = src_w - 1;
    let src_h_f = src_h as f32;
    let src_h_max = src_h - 1;
    for py in 0..dh {
        let v = v0 + (py as f32 / dh as f32) * v_span;
        let sy = ((v * src_h_f) as usize).min(src_h_max);
        let src_row = &src_rgba[sy * src_stride..(sy + 1) * src_stride];
        let dst_row = &mut dst.pixels[py * dst_stride..(py + 1) * dst_stride];
        let mut u = u0;
        for px in 0..dw {
            let sx = ((u * src_w_f) as usize).min(src_w_max);
            u += du_dx;
            let si = sx * 4;
            let di = px * 4;
            // PS2 GS `0x40/0x80 = 0.5×` modulation (`mcDrawBG:1845` / `FUN_0044b490:6627`).
            dst_row[di] = src_row[si] >> 1;
            dst_row[di + 1] = src_row[si + 1] >> 1;
            dst_row[di + 2] = src_row[si + 2] >> 1;
            dst_row[di + 3] = 255;
        }
    }
}

/// `mcDrawBGWord` (`0x00247630`) + `mcPutBigFont` (`0x00245620`) / `FUN_00452150` + `FUN_0044fc40`:
/// renders up to 5 stacked (`i = -2..=2`) `180px`-tall translucent location watermarks centered at
/// `x_512 = 256` with vertical pitch `270` (`0x10e`) and `scroll_anim * 270.0` offset.
fn draw_bg_word(
    screen: &SaveLoadScreen,
    c: &McCanvas,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    let big_px = c.hi(180.0).max(24);
    let x_scale = c.font_x_scale();
    let cx = c.x_i32(256.0);
    for i in -2_isize..=2_isize {
        let slot_idx = screen.cursor_row as isize + i;
        if slot_idx < 0 {
            continue;
        }
        let Some(slot) = screen.active_card_slot(slot_idx as usize) else {
            continue;
        };
        if slot.is_corrupted {
            continue;
        }
        let loc =
            save_point_location_name(slot.snapshot.save_point_name_id, &slot.snapshot.room_id);
        // `0xa6 (166) - scroll_anim * (180 * 3 / 2) + i * 0x10e (270)` (`MC/mc_menu.c:1890`).
        let y_512 = 166.0 - screen.scroll_anim * 270.0 + (i as f32) * 270.0;
        font.draw_line_centered_signed_aspect(
            rasterizer,
            loc,
            (cx, c.y_i32(y_512)),
            big_px,
            x_scale,
            COLOR_BG_WORD_EN,
        );
    }
}

/// `mcDrawFrame` (`SLUS_202.28` `0x00245770`) / `sh2pc.exe` `FUN_0044de20`:
/// outer folder `x = 21..491` (`256 ± 235`), `y_512 = 100..370`, tabs `y_512 = 60..100`
/// using `tag_curve1` (`0x0034f270`) and `tag_curve2` (`0x0034f280`).
fn draw_frame(
    screen: &SaveLoadScreen,
    c: &McCanvas,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    let dir: f32 = if !screen.config.unlimited_slots && screen.active_card == 1 {
        1.0
    } else {
        -1.0
    };
    let pt = |vx: f32, vy: f32| (c.x(vx), c.y(vy));

    // 1. Inactive tab translucent red-tinted fill (`MC/mc_menu.c:1191-1231`, PS2 GS `0x40000030`).
    if !screen.config.unlimited_slots {
        let mut strip: [(f32, f32); 12] = [(0.0, 0.0); 12];
        let mut n = 0;
        for i in (0..5).rev() {
            let dx = f32::from(TAG_CURVE_1[i * 2]);
            let dy = f32::from(TAG_CURVE_1[i * 2 + 1]);
            strip[n] = pt(256.0 - dir * dx, 60.0 + dy);
            strip[n + 1] = pt(256.0 - dir * (235.0 - dx), 60.0 + dy);
            n += 2;
        }
        strip[10] = pt(256.0, 100.0);
        strip[11] = pt(256.0 - dir * 235.0, 100.0);
        for k in 0..10 {
            rasterizer.fill_triangle(
                [strip[k], strip[k + 1], strip[k + 2]],
                COLOR_INACTIVE_TAB_FILL,
            );
        }
        // Shoulder fillet triangle fan (`MC/mc_menu.c:1220-1231`).
        let pivot = strip[11];
        let mut fan: [(f32, f32); 4] = [(0.0, 0.0); 4];
        for (idx, i) in (0..4).rev().enumerate() {
            let dx = f32::from(TAG_CURVE_2[i * 2]);
            let dy = f32::from(TAG_CURVE_2[i * 2 + 1]);
            fan[idx] = pt(256.0 - dir * (235.0 - dx), 100.0 + dy);
        }
        for k in 0..3 {
            rasterizer.fill_triangle([pivot, fan[k], fan[k + 1]], COLOR_INACTIVE_TAB_FILL);
        }
    }

    // 2. Continuous folder + active tab outline (`MC/mc_menu.c:1232-1284`, PS2 GS `0x60000000`).
    let mut outline: Vec<(f32, f32)> = Vec::with_capacity(26);
    let start = pt(256.0 + dir * 235.0, 100.0);
    outline.push(start);
    for i in 0..5 {
        let dx = f32::from(TAG_CURVE_1[i * 2]);
        let dy = f32::from(TAG_CURVE_1[i * 2 + 1]);
        outline.push(pt(256.0 + dir * (235.0 - dx), 60.0 + dy));
    }
    for i in (0..5).rev() {
        let dx = f32::from(TAG_CURVE_1[i * 2]);
        let dy = f32::from(TAG_CURVE_1[i * 2 + 1]);
        outline.push(pt(256.0 + dir * dx, 60.0 + dy));
    }
    outline.push(pt(256.0, 100.0));
    for i in (0..4).rev() {
        let dx = f32::from(TAG_CURVE_2[i * 2]);
        let dy = f32::from(TAG_CURVE_2[i * 2 + 1]);
        outline.push(pt(256.0 - dir * (235.0 - dx), 100.0 + dy));
    }
    for i in 0..4 {
        let dx = f32::from(TAG_CURVE_2[i * 2]);
        let dy = f32::from(TAG_CURVE_2[i * 2 + 1]);
        outline.push(pt(256.0 - dir * (235.0 - dx), 370.0 - dy));
    }
    for i in (0..4).rev() {
        let dx = f32::from(TAG_CURVE_2[i * 2]);
        let dy = f32::from(TAG_CURVE_2[i * 2 + 1]);
        outline.push(pt(256.0 + dir * (235.0 - dx), 370.0 - dy));
    }
    outline.push(start);
    let stroke = c.sy.round().max(1.0) as usize;
    for seg in outline.windows(2) {
        rasterizer.draw_line(
            seg[0].0.round() as i32,
            seg[0].1.round() as i32,
            seg[1].0.round() as i32,
            seg[1].1.round() as i32,
            stroke,
            COLOR_FRAME_OUTLINE,
        );
    }

    // 3. Tab labels (`MC/mc_menu.c:1285-1300`: `fontCrushOn` 24px, h+v centered at y=80).
    let crush_px = c.hi(24.0).max(10);
    let x_scale = c.font_x_scale();
    let tab_y_top = c.yi(80.0).saturating_sub(crush_px / 2);
    if screen.config.unlimited_slots {
        let folder_title = match screen.mode {
            SaveLoadMode::Save => "Save Folder",
            SaveLoadMode::Load => "Load Folder",
        };
        font.draw_line_centered_aspect(
            rasterizer,
            folder_title,
            (c.xi(139.0), tab_y_top),
            crush_px,
            x_scale,
            COLOR_TAB_ACTIVE,
            false,
        );
    } else {
        let card1_col = if screen.active_card == 0 {
            COLOR_TAB_ACTIVE
        } else {
            COLOR_TAB_INACTIVE
        };
        let card2_col = if screen.active_card == 1 {
            COLOR_TAB_ACTIVE
        } else {
            COLOR_TAB_INACTIVE
        };
        font.draw_line_centered_aspect(
            rasterizer,
            "Memory Card 1",
            (c.xi(139.0), tab_y_top),
            crush_px,
            x_scale,
            card1_col,
            false,
        );
        font.draw_line_centered_aspect(
            rasterizer,
            "Memory Card 2",
            (c.xi(373.0), tab_y_top),
            crush_px,
            x_scale,
            card2_col,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_load::state::{SaveLoadConfig, SaveLoadMode, SaveLoadScreen};
    use sh2_core::campaign::{
        CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION,
    };
    use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
    use sh2_core::events::ClearData;
    use sh2_core::scenario::ScenarioKind;

    fn populated_sample_slot(file_index: usize) -> SaveSlotEntry {
        SaveSlotEntry {
            card_index: 0,
            file_index,
            kind: SaveSlotKind::Manual,
            is_corrupted: false,
            snapshot: CampaignSaveSnapshot {
                scenario: ScenarioKind::LetterFromSilentHeaven,
                stage_id: 2,
                room_id: "sh00".to_string(),
                player_position: [0.0, 0.0, 0.0],
                player_yaw: 0.0,
                action_difficulty: ActionDifficulty::Normal,
                riddle_difficulty: RiddleDifficulty::Normal,
                play_time_secs: 452.0,
                save_count: 3,
                save_version: SAVE_FORMAT_VERSION,
                save_point_name_id: 0,
                secondary_timer_secs: 0.0,
                player_hp: 100.0,
                player_max_hp: 100.0,
                clear_data: ClearData::default(),
                previous_total_rank: 0,
                spray_pow: 0,
                event_flags_words: Vec::new(),
                inventory_items: Vec::new(),
                thumbnail_rgba: None,
            },
        }
    }

    #[test]
    fn draw_save_load_screen_vanilla_ps2_and_pc_modes_and_optional_preview() {
        let font = AtlasFont::load_embedded();

        // Try loading retail `savebg.tbn2` if present for Layer 4 visual inspection.
        let savebg = [
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data",
            "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data",
        ]
        .iter()
        .find(|p| std::path::Path::new(p).join(SAVEBG_TBN2_PATH).is_file())
        .and_then(|data_dir| {
            let loader = sh2_assets::formats::texture::TextureLoader::new(data_dir, None::<&str>);
            loader
                .load_texture(SAVEBG_TBN2_PATH)
                .ok()
                .map(|tex| (tex.rgba, tex.width, tex.height))
        });
        let bg_ref = savebg
            .as_ref()
            .map(|(rgba, w, h)| (rgba.as_slice(), *w, *h));

        let resolutions = [(640, 480), (1280, 720), (2560, 1080), (720, 1280)];
        for &(w, h) in &resolutions {
            let mut raster = TextRasterizer::new(w, h);
            for (label, unlimited_slots) in [("vanilla_ps2", false), ("pc_sh2ee", true)] {
                let mut screen = SaveLoadScreen::new(
                    SaveLoadMode::Save,
                    ScenarioKind::default(),
                    SaveLoadConfig {
                        unlimited_slots,
                        ..SaveLoadConfig::default()
                    },
                );
                screen.set_slots(vec![populated_sample_slot(0)]);
                screen.blink_phase = 0.25;
                draw_save_load_screen(&screen, bg_ref, &font, &mut raster);

                let non_black = raster
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|px| px[0] > 8 || px[1] > 8 || px[2] > 8)
                    .count();
                assert!(
                    non_black > 5000,
                    "{label} {w}x{h} Save/Load screen must render visible frame, text, and highlight bar"
                );

                if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
                    let path = std::path::PathBuf::from(out_dir)
                        .join(format!("save_load_{label}_{w}x{h}.png"));
                    let img = image::RgbaImage::from_raw(w as u32, h as u32, raster.pixels.clone())
                        .expect("valid rgba buffer");
                    img.save(path).expect("write save_load preview png");
                }
            }
        }
    }
}
