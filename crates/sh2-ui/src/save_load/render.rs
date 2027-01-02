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
use super::state::{
    mc_get_blink_alpha, SaveLoadScreen, SaveLoadStep, YesNoChoice, MC_VISIBLE_ROWS,
};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use crate::gpu_primitives::Ui2dQuad;

/// Retail PC Save/Load background for Main Scenario (`sh2pc.exe` `0x0044b3e0`).
pub const SAVEBG_TBN2_PATH: &str = "menu/mc/savebg.tbn2";
/// Retail PC Save/Load background for *Born from a Wish* (`sh2pc.exe` `0x0044b3e0`).
pub const SAVEBG2_TBN2_PATH: &str = "menu/mc/savebg2.tbn2";

/// `tag_curve1` (`SLUS_202.28` `0x0034f270`, `mcDrawFrame` `0x00245770`): tab top corner offsets.
pub const TAG_CURVE_1: [i8; 10] = [3, 18, 5, 10, 8, 5, 13, 1, 16, 0];
/// `tag_curve2` (`SLUS_202.28` `0x0034f280`, `mcDrawFrame` `0x00245770`): folder body corner offsets.
pub const TAG_CURVE_2: [i8; 8] = [0, 8, 1, 3, 3, 1, 8, 0];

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

/// Renders the 1:1 Retail PC `MC/mc_menu.c` Save/Load screen onto `rasterizer`, including
/// software CPU resampling of `savebg.tbn2` (used by headless/offline snapshot tests).
pub fn draw_save_load_screen(
    screen: &SaveLoadScreen,
    savebg_rgba: Option<(&[u8], usize, usize)>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    // 1. `mcDrawBG` (`0x00247310`) / `FUN_0044b490`: dimmed `savebg.tbn2` cover-fill.
    draw_bg(rasterizer, savebg_rgba);
    // 2-4. Foreground folder frame, slots, and bottom status/prompts.
    draw_save_load_foreground(screen, font, rasterizer);
}

/// Renders ONLY the Save/Load foreground (folder frame, save slots, blinking amber highlight,
/// status metadata, and control prompts) onto a transparent `rasterizer` (`SH2-368`).
///
/// Pair this with a GPU-blitted `savebg.tbn2` background (`mcDrawBG` `0x00247310` /
/// `sh2pc.exe` `FUN_0044b490`, using [`savebg_cover_uv_rect`]) so 4K Save/Load browsing runs
/// at full swapchain FPS without per-frame 8.3M-pixel CPU background resampling.
pub fn draw_save_load_foreground(
    screen: &SaveLoadScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    draw_save_load_foreground_with_options(screen, font, rasterizer, true);
}

/// Renders the Save/Load foreground onto `rasterizer`, optionally excluding the blinking amber
/// selection highlight bar(s) (`mcDrawSlot` `0x00245e30` / `FUN_00450e70`) when `sh2-app`
/// composites them on the GPU via [`save_load_blink_bar_quads`] (`SH2-543`).
pub fn draw_save_load_foreground_with_options(
    screen: &SaveLoadScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    include_blink_bar: bool,
) {
    let c = McCanvas::from_viewport_with_mode(
        rasterizer.width,
        rasterizer.height,
        screen.ui_layout_mode,
    );

    // 2. `mcDrawFrame` (`0x00245770`) / `FUN_0044de20`: single PC folder tab & outline.
    draw_frame(screen, &c, font, rasterizer);

    // 3. `mcDrawSlot` (`0x00245e30`), `mcDrawPlace` (`0x002467a0`), `mcDrawAddInfo` (`0x00246910`).
    let sel_alpha = blink_highlight_alpha(screen.blink_phase);
    draw_slots(screen, &c, font, rasterizer, sel_alpha, include_blink_bar);

    // 4. `mcDrawStatus` (`0x00246c30`) / `FUN_00450e70`: bottom stats or Yes/No confirmation.
    draw_status(screen, &c, font, rasterizer, sel_alpha, include_blink_bar);
}

/// Computes the GPU [`Ui2dQuad`]s for the blinking amber Save/Load highlight bar(s)
/// (`mcDrawSlot:1430-1448` / `FUN_00450770` slot bar and `mcDrawStatus:1766-1780` /
/// `FUN_00450e70` `80 × 32` Yes/No confirmation box) in `viewport` pixel coordinates (`SH2-543`).
///
/// Must be rendered **after** `present_hud_overlay` so the translucent amber bar blends over
/// the slot/Yes-No text in exact `MC/mc_menu.c` Z-order.
#[must_use]
pub fn save_load_blink_bar_quads(
    screen: &SaveLoadScreen,
    viewport: (usize, usize),
) -> Vec<Ui2dQuad> {
    let mut quads = Vec::with_capacity(2);
    if viewport.0 == 0 || viewport.1 == 0 {
        return quads;
    }
    let c = McCanvas::from_viewport_with_mode(viewport.0, viewport.1, screen.ui_layout_mode);
    let sel_alpha = blink_highlight_alpha(screen.blink_phase);
    let color = [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x20),
        sel_alpha,
    ];

    if screen.total_selectable_rows() > 0
        && screen.cursor_row >= screen.scroll_top
        && screen.cursor_row < screen.scroll_top + MC_VISIBLE_ROWS
    {
        let vis_cursor = (screen.cursor_row - screen.scroll_top) as f32;
        let bar_y_512 = 150.0 + vis_cursor * 40.0 + screen.scroll_anim * 40.0;
        let x0 = c.xi(36.0) as f32;
        let y0 = c.yi(bar_y_512) as f32;
        let w = c.wi(440.0) as f32;
        let h = c.hi(39.0) as f32;
        quads.push(Ui2dQuad::solid(x0, y0, x0 + w, y0 + h, color));
    }

    if matches!(
        screen.step,
        SaveLoadStep::ConfirmOverwrite | SaveLoadStep::ConfirmDelete
    ) {
        let yes_no_y = if screen.step == SaveLoadStep::ConfirmDelete {
            458.0
        } else {
            448.0
        };
        let cx = if screen.yes_no == YesNoChoice::Yes {
            200.0
        } else {
            312.0
        };
        let x0 = c.xi(cx - 40.0) as f32;
        let y0 = c.yi(yes_no_y - 14.0) as f32;
        let w = c.wi(80.0) as f32;
        let h = c.hi(32.0) as f32;
        quads.push(Ui2dQuad::solid(x0, y0, x0 + w, y0 + h, color));
    }

    quads
}

/// Computes the aspect-preserving cover-fill UV rect `[u_min, v_min, u_max, v_max]` for
/// `savebg.tbn2` (`mcDrawBG` `0x00247310` / `FUN_0044b490`), shared between CPU `draw_bg`
/// and GPU `SurfaceBlitter` (`SH2-368`).
#[must_use]
pub fn savebg_cover_uv_rect(dst_w: usize, dst_h: usize, src_w: usize, src_h: usize) -> [f32; 4] {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let dst_aspect = dst_w as f32 / dst_h as f32;
    let src_aspect = src_w as f32 / src_h as f32;
    if dst_aspect > src_aspect {
        let vis_v = src_aspect / dst_aspect;
        let v0 = (1.0 - vis_v) * 0.5;
        [0.0, v0, 1.0, v0 + vis_v]
    } else {
        let vis_u = dst_aspect / src_aspect;
        let u0 = (1.0 - vis_u) * 0.5;
        [u0, 0.0, u0 + vis_u, 1.0]
    }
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
    let [u0, v0, u1, v1] = savebg_cover_uv_rect(dst.width, dst.height, src_w, src_h);
    let u_span = u1 - u0;
    let v_span = v1 - v0;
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

/// `sh2pc.exe` `FUN_0044de20` (`MC/mc_menu.c` `mcDrawFrame` `0x00245770`):
/// retail PC single-tab folder (`x = 21..491` = `256 ± 235`, `y_512 = 100..370`,
/// single left tab `y_512 = 60..100`) using `tag_curve1` (`0x0034f270`) and
/// `tag_curve2` (`0x0034f280`), with tab label `m_card_x_msg_e.mes[0x67]`
/// (`"Saved Games"` retail PC / `"Save Folder"` SH2:EE).
fn draw_frame(
    screen: &SaveLoadScreen,
    c: &McCanvas,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    // Retail PC `FUN_0044de20` always renders the single left-hand folder tab (`dir = -1.0`).
    let dir: f32 = -1.0;
    let pt = |vx: f32, vy: f32| (c.x(vx), c.y(vy));

    // 1. Continuous folder + single active tab outline (`MC/mc_menu.c:1232-1284`, PS2 GS `0x60000000`).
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

    // 2. Single PC folder tab label (`m_card_x_msg_e.mes[0x67]`: `fontCrushOn` 24px, centered at `(139, 80)`).
    let crush_px = c.hi(24.0).max(10);
    let x_scale = c.font_x_scale();
    let tab_y_top = c.yi(80.0).saturating_sub(crush_px / 2);
    font.draw_line_centered_aspect(
        rasterizer,
        screen.folder_tab_label(),
        (c.xi(139.0), tab_y_top),
        crush_px,
        x_scale,
        COLOR_TAB_ACTIVE,
        false,
    );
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

    fn populated_sample_slot(
        file_index: usize,
        stage_id: u16,
        save_point_name_id: u16,
        kind: SaveSlotKind,
    ) -> SaveSlotEntry {
        SaveSlotEntry {
            card_index: 0,
            file_index,
            kind,
            is_corrupted: false,
            snapshot: CampaignSaveSnapshot {
                scenario: ScenarioKind::LetterFromSilentHeaven,
                stage_id,
                room_id: "ob01".to_string(),
                player_position: [0.0, 0.0, 0.0],
                player_yaw: 0.0,
                action_difficulty: ActionDifficulty::Normal,
                riddle_difficulty: RiddleDifficulty::Normal,
                play_time_secs: 452.0,
                save_count: 3,
                save_version: SAVE_FORMAT_VERSION,
                save_point_name_id,
                secondary_timer_secs: 0.0,
                player_hp: 100.0,
                player_max_hp: 100.0,
                clear_data: ClearData::default(),
                previous_total_rank: 0,
                spray_pow: 0,
                event_flags_words: Vec::new(),
                inventory_items: Vec::new(),
                thumbnail_rgba: None,
                ending_tracker: sh2_core::endings::EndingPointTracker::default(),
                jms_damage_total: 0.0,
                mar_damage_by_enemy: 0.0,
                mar_damage_by_jms: 0.0,
            },
        }
    }

    #[test]
    fn draw_save_load_screen_vanilla_ps2_and_pc_modes_and_optional_preview() {
        let font = AtlasFont::load_embedded();

        let data_dir = [
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data",
            "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data",
        ]
        .iter()
        .copied()
        .find(|p| std::path::Path::new(p).join(SAVEBG_TBN2_PATH).is_file());

        // Try loading retail `savebg.tbn2` and `m_card_x_msg_e.mes` if present for Layer 4 visual inspection.
        let savebg = data_dir.and_then(|dir| {
            let loader = sh2_assets::formats::texture::TextureLoader::new(dir, None::<&str>);
            loader
                .load_texture(SAVEBG_TBN2_PATH)
                .ok()
                .map(|tex| (tex.rgba, tex.width, tex.height))
        });
        let mc_messages = data_dir.and_then(|dir| {
            let bytes =
                std::fs::read(std::path::Path::new(dir).join(super::super::MC_MSG_REL_PATH))
                    .ok()?;
            let table = sh2_assets::formats::mes::parse_mes(&bytes).ok()?;
            Some(
                table
                    .messages
                    .into_iter()
                    .map(|m| m.text)
                    .collect::<Vec<_>>(),
            )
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
                if let Some(ref msgs) = mc_messages {
                    screen.set_mc_messages(msgs.clone());
                }
                screen.set_slots(vec![
                    populated_sample_slot(0, 3, 0, SaveSlotKind::Manual),
                    populated_sample_slot(1, 4, 2, SaveSlotKind::Manual),
                    populated_sample_slot(2, 3, 0, SaveSlotKind::Quicksave),
                ]);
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
                    let _ = std::fs::create_dir_all(&out_dir);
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
