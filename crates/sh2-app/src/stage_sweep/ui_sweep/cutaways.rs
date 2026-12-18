//! Puzzle cutaway, Inventory, and Save/Load screen rendering for `--ui-sweep` (`SH2-382`).
//!
//! Split out from `render.rs` to keep every file well under the 400 LOC modularity target and
//! ensure missing retail cutaway/overlay textures always emit a flagged
//! [`UiAnomalyFlag::AssetLoadFailed`] audit record instead of silently skipping screens.

use std::path::Path;

use sh2_assets::{CutawayTextureAsset, TextureLoader};
use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::stage_programs::ActivePuzzleHudSnapshot;
use sh2_core::events::{ClearData, EventFlags, PuzzleState};
use sh2_core::scenario::ScenarioKind;
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};
use sh2_core::{InventoryManager, PillarboxViewportLayout};
use sh2_ui::atlas_font::AtlasFont;
use sh2_ui::font::TextRasterizer;
use sh2_ui::inventory::{draw_inventory_screen, InventoryPlayerSnapshot, InventoryScreen};
use sh2_ui::puzzle_hud::{draw_elevator_panel_hud, draw_puzzle_hud, CutawayCursorRect};
use sh2_ui::save_load::{
    draw_save_load_screen, SaveLoadConfig, SaveLoadMode, SaveLoadScreen, SAVEBG_TBN2_PATH,
};

use crate::rooms::campaign_room::cutaway::has_baked_ps2_letterbox_bars;

use super::checks::{FramingBorderMetrics, UiAnomalyFlag};
use super::render::{aspect_label, audit_screen_variants, load_retail_tex};
use super::report::{UiScreenAuditEntry, UiVariantAuditEntry};

/// Builds a flagged [`UiScreenAuditEntry`] when a required retail asset fails to load, ensuring
/// `--ui-sweep` never silently drops a broken screen.
pub(super) fn make_asset_error_entry(
    screen_id: &str,
    category: &str,
    title: &str,
    source_asset: &str,
    resolutions: &[(u32, u32)],
    reason: String,
) -> UiScreenAuditEntry {
    let variants = resolutions
        .iter()
        .map(|&(w, h)| UiVariantAuditEntry {
            aspect_label: aspect_label(w, h),
            width: w,
            height: h,
            png_rel_path: String::new(),
            metrics: FramingBorderMetrics::default(),
            anomalies: vec![UiAnomalyFlag::AssetLoadFailed],
            passed: false,
        })
        .collect();
    UiScreenAuditEntry {
        screen_id: screen_id.to_string(),
        category: category.to_string(),
        title: title.to_string(),
        source_asset: source_asset.to_string(),
        variants,
        passed: false,
        note: Some(reason),
    }
}

/// Blits a retail [`CutawayTextureAsset`] onto `rast` with exact 4:3 PS2 cutaway framing
/// (cropping the baked `64/512` top/bottom padding on square `512×512` PS2 `.tex` stills just
/// like `campaign_room::cutaway` so active `512×384` art fills 100% of the 4:3 height) plus
/// optional [`CutawayOverlayEngine`] sprites and `SetBlackPillarBoxes` bars.
fn blit_cutaway_still(
    rast: &mut TextRasterizer,
    base_tex: &CutawayTextureAsset,
    overlay: Option<&CutawayOverlayEngine>,
    sheet_tex: Option<&CutawayTextureAsset>,
) {
    let vw = rast.width as f32;
    let vh = rast.height as f32;
    let pillar = PillarboxViewportLayout::for_aspect(vw, vh, 4.0 / 3.0);
    let cl = pillar.canvas_left;
    let ct = pillar.canvas_top;
    let cw = pillar.canvas_right - pillar.canvas_left;
    let ch = pillar.canvas_bottom - pillar.canvas_top;

    let baked_letterbox = has_baked_ps2_letterbox_bars(
        &base_tex.texture.rgba,
        base_tex.texture.width,
        base_tex.texture.height,
    );
    let (v0, v1) = if baked_letterbox {
        (0.125_f32, 0.875_f32)
    } else {
        (0.0_f32, 1.0_f32)
    };
    rast.blit_rgba_subrect_scaled(
        (cl, ct, cl + cw, ct + ch),
        (0.0, v0, 1.0, v1),
        &base_tex.texture.rgba,
        base_tex.texture.width,
        base_tex.texture.height,
        1.0,
    );

    if let (Some(ov), Some(sheet)) = (overlay, sheet_tex) {
        let (ov_y, ov_h) = if baked_letterbox {
            let full_h = ch * (512.0 / 384.0);
            (ct - (full_h - ch) * 0.5, full_h)
        } else {
            (ct, ch)
        };
        for quad in ov.frame_sprites() {
            let tris = quad.to_viewport_triangles(cl, ov_y, cw, ov_h);
            rast.blit_overlay_triangles(
                &tris,
                &sheet.texture.rgba,
                sheet.texture.width,
                sheet.texture.height,
                quad.alpha,
            );
        }
    }

    for bar in &pillar.black_bars {
        if bar.is_non_empty() {
            rast.fill_rect(
                bar.x0.floor().max(0.0) as usize,
                bar.y0.floor().max(0.0) as usize,
                bar.width().ceil() as usize,
                bar.height().ceil() as usize,
                [0, 0, 0, 255],
            );
        }
    }
}

/// Renders curated retail Puzzle Cutaways (Apt 208 Clock, Apt 105 Coin Desk, Brookhaven Elevator).
pub(super) fn render_puzzle_cutaways(
    loader: &TextureLoader,
    carsol_ref: Option<(&[u8], usize, usize)>,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
    entries: &mut Vec<UiScreenAuditEntry>,
) {
    let flags = EventFlags::new();
    let puzzle = PuzzleState::new();

    // 3a. Apt 208 Clock (`apt_clock_close` + `apt/clock_hari`)
    match loader.load_cutaway_texture("apt_clock_close", false) {
        Ok(base) => {
            let mut ov = CutawayOverlayEngine::new();
            ov.set_picture(Some("apt_clock_close"), &flags);
            ov.evaluate_frame(&flags, &puzzle, 1, 0);
            let sheet_res = ov
                .sheet_name()
                .map(|s| loader.load_cutaway_texture(s, false));
            match sheet_res {
                Some(Err(err)) => entries.push(make_asset_error_entry(
                    "puzzle_apt_clock",
                    "Puzzle",
                    "Puzzle Cutaway: Apt 208 Clock",
                    "pic/apt/clock_close.tex",
                    resolutions,
                    format!("Failed loading clock overlay sheet: {err:?}"),
                )),
                _ => {
                    let sheet = sheet_res.and_then(Result::ok);
                    entries.push(audit_screen_variants(
                        "puzzle_apt_clock",
                        "Puzzle",
                        "Puzzle Cutaway: Apt 208 Clock",
                        "pic/apt/clock_close.tex",
                        false,
                        None,
                        resolutions,
                        out_dir,
                        |rast| blit_cutaway_still(rast, &base, Some(&ov), sheet.as_ref()),
                    ));
                }
            }
        }
        Err(err) => entries.push(make_asset_error_entry(
            "puzzle_apt_clock",
            "Puzzle",
            "Puzzle Cutaway: Apt 208 Clock",
            "pic/apt/clock_close.tex",
            resolutions,
            format!("Failed loading apt_clock_close: {err:?}"),
        )),
    }

    // 3b. Apt 105 Coin Desk (`apt_p_desk_coin` + `carsol.tex` pointer)
    match loader.load_cutaway_texture("apt_p_desk_coin", false) {
        Ok(base) => {
            let mut ov = CutawayOverlayEngine::new();
            ov.set_picture(Some("apt_p_desk_coin"), &flags);
            ov.evaluate_frame(&flags, &puzzle, 1, 0);
            let sheet_res = ov
                .sheet_name()
                .map(|s| loader.load_cutaway_texture(s, false));
            match sheet_res {
                Some(Err(err)) => entries.push(make_asset_error_entry(
                    "puzzle_coin_desk",
                    "Puzzle",
                    "Puzzle Cutaway: Apt 105 Coin Desk + Cursor",
                    "pic/apt/p_desk_coin.tex",
                    resolutions,
                    format!("Failed loading coin desk overlay sheet: {err:?}"),
                )),
                _ => {
                    let sheet = sheet_res.and_then(Result::ok);
                    let snap = ActivePuzzleHudSnapshot::CoinDesk {
                        cursor_slot: 2,
                        selected_coin_id: 50,
                        placed: [50, 0, 0, 51, 0],
                    };
                    entries.push(audit_screen_variants(
                        "puzzle_coin_desk",
                        "Puzzle",
                        "Puzzle Cutaway: Apt 105 Coin Desk + Cursor",
                        "pic/apt/p_desk_coin.tex",
                        false,
                        None,
                        resolutions,
                        out_dir,
                        |rast| {
                            blit_cutaway_still(rast, &base, Some(&ov), sheet.as_ref());
                            let rect =
                                CutawayCursorRect::for_ps2_4x3_viewport(rast.width, rast.height);
                            draw_puzzle_hud(&snap, carsol_ref, Some(rect), rast);
                        },
                    ));
                }
            }
        }
        Err(err) => entries.push(make_asset_error_entry(
            "puzzle_coin_desk",
            "Puzzle",
            "Puzzle Cutaway: Apt 105 Coin Desk + Cursor",
            "pic/apt/p_desk_coin.tex",
            resolutions,
            format!("Failed loading apt_p_desk_coin: {err:?}"),
        )),
    }

    // 3c. Hospital Elevator Panel (`hsp_p_h_elevator` + `carsol.tex` pointer)
    match loader.load_cutaway_texture("hsp_p_h_elevator", false) {
        Ok(base) => {
            let panel = MultiFloorElevatorPanel::new(
                ElevatorKind::HospitalNormal,
                ElevatorFloor::Floor2,
                false,
            );
            entries.push(audit_screen_variants(
                "puzzle_hsp_elevator",
                "Puzzle",
                "Puzzle Cutaway: Brookhaven Elevator Panel",
                "pic/hsp/p_h_elevator.tex",
                false,
                None,
                resolutions,
                out_dir,
                |rast| {
                    blit_cutaway_still(rast, &base, None, None);
                    let rect = CutawayCursorRect::for_ps2_4x3_viewport(rast.width, rast.height);
                    draw_elevator_panel_hud(&panel, carsol_ref, Some(rect), rast);
                },
            ));
        }
        Err(err) => entries.push(make_asset_error_entry(
            "puzzle_hsp_elevator",
            "Puzzle",
            "Puzzle Cutaway: Brookhaven Elevator Panel",
            "pic/hsp/p_h_elevator.tex",
            resolutions,
            format!("Failed loading hsp_p_h_elevator: {err:?}"),
        )),
    }
}

/// Renders the Status & Inventory screen (`otn_itemmain`) with retail `itemmenu2.tex`.
pub(super) fn render_inventory_screen(
    loader: &TextureLoader,
    font: &AtlasFont,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
    entries: &mut Vec<UiScreenAuditEntry>,
) {
    let atlas = load_retail_tex(loader, "pic/etc/itemmenu2.tex");
    let atlas_ref = atlas
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));

    let mut inv = InventoryManager::new();
    inv.restore_items(&[(1, 1), (2, 1), (4, 1), (6, 1), (8, 1), (12, 1), (14, 1)]);
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    let snapshot = InventoryPlayerSnapshot {
        hp: 85.0,
        max_hp: 100.0,
        equipped_weapon_item_id: Some(6),
        equipped_magazine_rounds: Some(10),
        flashlight_on: true,
        radio_on: true,
        radio_volume: 10,
        has_any_memo: true,
        ..Default::default()
    };

    entries.push(audit_screen_variants(
        "inventory_main",
        "Inventory",
        "Status & Inventory Screen (otn_itemmain)",
        "pic/etc/itemmenu2.tex",
        true,
        None,
        resolutions,
        out_dir,
        |rast| draw_inventory_screen(&screen, &inv, &snapshot, atlas_ref, None, font, rast),
    ));
}

/// Renders the Save & Load screens (`mcSaveMenu` / `mcLoadMenu`) with retail `savebg.tbn2`.
pub(super) fn render_save_load_screens(
    loader: &TextureLoader,
    font: &AtlasFont,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
    entries: &mut Vec<UiScreenAuditEntry>,
) {
    let savebg = load_retail_tex(loader, SAVEBG_TBN2_PATH);
    let savebg_ref = savebg
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));

    let make_slot =
        |file_index: usize, stage_id: u16, loc_id: u16, play_time: f64, saves: u32| SaveSlotEntry {
            card_index: 0,
            file_index,
            kind: SaveSlotKind::Manual,
            is_corrupted: false,
            snapshot: CampaignSaveSnapshot {
                scenario: ScenarioKind::LetterFromSilentHeaven,
                stage_id,
                room_id: "ob01".to_string(),
                player_position: [0.0, 0.0, 0.0],
                player_yaw: 0.0,
                action_difficulty: ActionDifficulty::Normal,
                riddle_difficulty: RiddleDifficulty::Normal,
                play_time_secs: play_time,
                save_count: saves,
                save_version: SAVE_FORMAT_VERSION,
                save_point_name_id: loc_id,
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
        };

    let sample_slots = vec![
        make_slot(0, 1, 1, 2715.0, 3),
        make_slot(1, 10, 4, 6420.0, 7),
    ];

    for (mode, sid, title) in [
        (SaveLoadMode::Save, "save_menu", "Save Menu (mcSaveMenu)"),
        (SaveLoadMode::Load, "load_menu", "Load Menu (mcLoadMenu)"),
    ] {
        let mut screen = SaveLoadScreen::new(
            mode,
            ScenarioKind::LetterFromSilentHeaven,
            SaveLoadConfig::default(),
        );
        screen.slots = sample_slots.clone();
        screen.blink_phase = 0.25;
        entries.push(audit_screen_variants(
            sid,
            "Save/Load",
            title,
            SAVEBG_TBN2_PATH,
            false,
            None,
            resolutions,
            out_dir,
            |rast| draw_save_load_screen(&screen, savebg_ref, font, rast),
        ));
    }
}
