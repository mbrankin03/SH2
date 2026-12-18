//! Headless CPU UI & cutaway renderer for `--ui-sweep` (`SH2-382`).
//!
//! Renders retail Silent Hill 2 Memo cutaways, Paper Maps, Interactive Puzzle overlays,
//! Inventory, and Save/Load screens at both `4:3` (`640×480`) and `16:9` (`640×360`) using the
//! exact `sh2-ui` draw routines and retail `.tex`/`.tbn2`/`.mes` assets on disk.

use std::path::Path;

use sh2_assets::formats::mes::load_localized_mes_table;
use sh2_assets::{AssetPathResolver, CutawayTextureAsset, DecodedTexture, TextureLoader};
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
use sh2_ui::map::{
    draw_paper_map, map_spec, PaperMapPlayerState, PaperMapTextures, PaperMapViewer,
    CHIZU_CURSOR_TEX_PATH,
};
use sh2_ui::memo::{
    draw_memo_reader, resolve_memo_textures, MemoPhase, MemoReader, MemoRenderContext,
    MemoRenderTextures, DEFAULT_MEMO_BACKDROP_TEX,
};
use sh2_ui::puzzle_hud::{
    draw_elevator_panel_hud, draw_puzzle_hud, CutawayCursorRect, CARSOL_TEX_PATH,
};
use sh2_ui::save_load::{
    draw_save_load_screen, SaveLoadConfig, SaveLoadMode, SaveLoadScreen, SAVEBG_TBN2_PATH,
};

use crate::rooms::campaign_room::cutaway::has_baked_ps2_letterbox_bars;
use crate::stage_sweep::report::save_rgba_png;

use super::checks::{analyze_frame_borders, evaluate_ui_framing, UiAnomalyFlag};
use super::report::{UiScreenAuditEntry, UiVariantAuditEntry};

/// Helper to load a retail `.tex` or `.tbn2` image from `data/` (strict Vanilla PS2 / retail PC).
fn load_retail_tex(loader: &TextureLoader, rel_path: &str) -> Option<DecodedTexture> {
    loader.load_texture_for_quality(rel_path, false, false).ok()
}

/// Loads the retail `font000.png` atlas if present, falling back to the embedded atlas.
pub(super) fn load_sweep_font(resolver: &AssetPathResolver) -> AtlasFont {
    let candidates = [
        AtlasFont::retail_font_path(&resolver.game_root),
        resolver.data_dir.join("etc/font/font000.png"),
    ];
    for p in candidates {
        if p.is_file() {
            if let Some(f) = AtlasFont::load_png(&p) {
                return f;
            }
        }
    }
    AtlasFont::load_embedded()
}

fn aspect_label(w: u32, h: u32) -> String {
    let ratio = (w as f32) / (h.max(1) as f32);
    if (ratio - 4.0 / 3.0).abs() < 0.02 {
        format!("4:3 ({w}x{h})")
    } else if (ratio - 16.0 / 9.0).abs() < 0.02 {
        format!("16:9 ({w}x{h})")
    } else {
        format!("{w}x{h}")
    }
}

/// Renders one screen across all requested `(width, height)` resolutions, writes PNGs, and runs
/// automated framing checks.
#[allow(clippy::too_many_arguments)]
fn audit_screen_variants<F>(
    screen_id: &str,
    category: &str,
    title: &str,
    source_asset: &str,
    allow_four_sided_margins: bool,
    note: Option<String>,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
    mut render_fn: F,
) -> UiScreenAuditEntry
where
    F: FnMut(&mut TextRasterizer),
{
    let mut variants = Vec::with_capacity(resolutions.len());
    let mut all_ok = true;

    for &(w, h) in resolutions {
        let mut rast = TextRasterizer::new(w as usize, h as usize);
        rast.fill_rect(0, 0, w as usize, h as usize, [0, 0, 0, 255]);
        render_fn(&mut rast);

        let png_rel = format!("pngs/{screen_id}_{w}x{h}.png");
        let png_abs = out_dir.join(&png_rel);
        let save_err = save_rgba_png(&png_abs, w, h, &rast.pixels).err();

        let metrics = analyze_frame_borders(&rast.pixels, w, h);
        let mut anomalies = evaluate_ui_framing(&metrics, w, h, allow_four_sided_margins);
        if save_err.is_some() {
            anomalies.push(UiAnomalyFlag::AssetLoadFailed);
        }
        let passed = anomalies.is_empty();
        if !passed {
            all_ok = false;
        }
        variants.push(UiVariantAuditEntry {
            aspect_label: aspect_label(w, h),
            width: w,
            height: h,
            png_rel_path: png_rel,
            metrics,
            anomalies,
            passed,
        });
    }

    UiScreenAuditEntry {
        screen_id: screen_id.to_string(),
        category: category.to_string(),
        title: title.to_string(),
        source_asset: source_asset.to_string(),
        variants,
        passed: all_ok,
        note,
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

/// Renders all curated retail UI & cutaway screens (Memos, Maps, Puzzles, Inventory, Save/Load)
/// at each resolution in `resolutions` and returns their audit records.
pub(super) fn render_all_ui_screens(
    resolver: &AssetPathResolver,
    font: &AtlasFont,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
) -> Vec<UiScreenAuditEntry> {
    let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    let mut entries = Vec::new();

    let carsol_tex = load_retail_tex(&loader, CARSOL_TEX_PATH);
    let carsol_ref = carsol_tex
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));

    // 1. Memo Cutaways (List + Hospital Box Numbers with overlay layer)
    let memo_mes = load_localized_mes_table(
        &[resolver.game_root.as_path()],
        "data/etc/message/memo_x_msg_e.mes",
        'e',
        false,
    );
    let mut memo_flags = EventFlags::new();
    for fid in [50usize, 52, 54, 74, 102, 192] {
        memo_flags.set(fid, true);
    }
    let memo_puzzle = PuzzleState::new();
    let memo_ctx = MemoRenderContext {
        flags: &memo_flags,
        puzzle: &memo_puzzle,
        riddle: RiddleDifficulty::Normal,
    };

    let default_memo_bg = load_retail_tex(&loader, DEFAULT_MEMO_BACKDROP_TEX);
    let mut memo_list = MemoReader::default();
    memo_list.open(&memo_flags);
    memo_list.screen_fade_alpha = 0.0;
    // `p_memo.tex` is an authentic centered notebook floating on a pure-black background.
    entries.push(audit_screen_variants(
        "memo_list",
        "Memo",
        "Memo List (MemoSelect)",
        DEFAULT_MEMO_BACKDROP_TEX,
        true,
        None,
        resolutions,
        out_dir,
        |rast| {
            let texs = MemoRenderTextures {
                backdrop_rgba: default_memo_bg
                    .as_ref()
                    .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                layer_rgba: None,
            };
            draw_memo_reader(
                &memo_list,
                memo_mes.as_ref(),
                texs,
                Some(memo_ctx),
                font,
                rast,
            );
        },
    ));

    // Memo cutaway still: Hospital Box Numbers (`pic/hsp/p_boxnumber.tex` + `p_boxnumber_2.tex`)
    let mut memo_box = MemoReader::default();
    memo_box.open(&memo_flags);
    memo_box.screen_fade_alpha = 0.0;
    if let Some(pos) = memo_box.entries.iter().position(|e| e.index == 32) {
        memo_box.selected_index = pos;
        memo_box.phase = MemoPhase::ViewingImage;
        memo_box.dim_alpha = 1.0;
    }
    let (bg_path, layer_path) = memo_box
        .selected_entry()
        .map(|e| resolve_memo_textures(e, &memo_flags))
        .unwrap_or((DEFAULT_MEMO_BACKDROP_TEX, None));
    let box_bg = load_retail_tex(&loader, bg_path);
    let box_layer = layer_path.and_then(|p| load_retail_tex(&loader, p));
    entries.push(audit_screen_variants(
        "memo_hsp_boxnumber",
        "Memo",
        "Memo Cutaway: Hospital Box Numbers",
        bg_path,
        false,
        None,
        resolutions,
        out_dir,
        |rast| {
            let texs = MemoRenderTextures {
                backdrop_rgba: box_bg
                    .as_ref()
                    .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                layer_rgba: box_layer
                    .as_ref()
                    .map(|t| (t.rgba.as_slice(), t.width, t.height)),
            };
            draw_memo_reader(
                &memo_box,
                memo_mes.as_ref(),
                texs,
                Some(memo_ctx),
                font,
                rast,
            );
        },
    ));

    // 2. Retail Paper Maps (Town East = 1, Wood Side Apts = 2, Brookhaven Hospital = 3, Hotel = 4)
    let cursor_map_tex = load_retail_tex(&loader, CHIZU_CURSOR_TEX_PATH);
    let cursor_map_ref = cursor_map_tex
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));
    let map_targets: [(u8, &str, &str); 4] = [
        (1, "map_town_east", "Paper Map: Town East (map1)"),
        (2, "map_woodside", "Paper Map: Wood Side Apartments (map2)"),
        (3, "map_hospital", "Paper Map: Brookhaven Hospital (map3)"),
        (4, "map_hotel", "Paper Map: Lakeview Hotel (map4)"),
    ];
    for (map_id, sid, title) in map_targets {
        let Some(spec) = map_spec(map_id) else {
            continue;
        };
        let sheet = load_retail_tex(&loader, spec.base_tex_path);
        let mark = load_retail_tex(&loader, spec.mark_tex_path);
        let mut viewer = PaperMapViewer::default();
        viewer.open(map_id, false);
        viewer.screen_fade_alpha = 0.0;
        let player = PaperMapPlayerState {
            room_id: 0,
            pos_ps2: (0.0, 0.0),
            yaw_rad: 0.0,
        };
        entries.push(audit_screen_variants(
            sid,
            "Map",
            title,
            spec.base_tex_path,
            false,
            None,
            resolutions,
            out_dir,
            |rast| {
                let texs = PaperMapTextures {
                    sheet_rgba: sheet
                        .as_ref()
                        .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                    mark_atlas_rgba: mark
                        .as_ref()
                        .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                    cursor_rgba: cursor_map_ref,
                };
                draw_paper_map(&viewer, &memo_flags, player, texs, rast);
            },
        ));
    }

    // 3. Puzzle Cutaways & Overlays (Clock, Coin Desk + Cursor, Elevator)
    render_puzzle_cutaways(&loader, carsol_ref, resolutions, out_dir, &mut entries);

    // 4. Inventory Screen
    render_inventory_screen(&loader, font, resolutions, out_dir, &mut entries);

    // 5. Save / Load Screens
    render_save_load_screens(&loader, font, resolutions, out_dir, &mut entries);

    entries
}

fn render_puzzle_cutaways(
    loader: &TextureLoader,
    carsol_ref: Option<(&[u8], usize, usize)>,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
    entries: &mut Vec<UiScreenAuditEntry>,
) {
    let flags = EventFlags::new();
    let puzzle = PuzzleState::new();

    // 3a. Apt 208 Clock (`apt_clock_close` + `apt/clock_hari`)
    if let Ok(base) = loader.load_cutaway_texture("apt_clock_close", false) {
        let mut ov = CutawayOverlayEngine::new();
        ov.set_picture(Some("apt_clock_close"), &flags);
        ov.evaluate_frame(&flags, &puzzle, 1, 0);
        let sheet = ov
            .sheet_name()
            .and_then(|s| loader.load_cutaway_texture(s, false).ok());
        entries.push(audit_screen_variants(
            "puzzle_apt_clock",
            "Puzzle",
            "Puzzle Cutaway: Apt 208 Clock",
            "pic/apt/clock_close.tex",
            false,
            None,
            resolutions,
            out_dir,
            |rast| {
                blit_cutaway_still(rast, &base, Some(&ov), sheet.as_ref());
            },
        ));
    }

    // 3b. Apt 105 Coin Desk (`apt_p_desk_coin` + `carsol.tex` pointer)
    if let Ok(base) = loader.load_cutaway_texture("apt_p_desk_coin", false) {
        let mut ov = CutawayOverlayEngine::new();
        ov.set_picture(Some("apt_p_desk_coin"), &flags);
        ov.evaluate_frame(&flags, &puzzle, 1, 0);
        let sheet = ov
            .sheet_name()
            .and_then(|s| loader.load_cutaway_texture(s, false).ok());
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
                let rect = CutawayCursorRect::for_ps2_4x3_viewport(rast.width, rast.height);
                draw_puzzle_hud(&snap, carsol_ref, Some(rect), rast);
            },
        ));
    }

    // 3c. Hospital Elevator Panel (`hsp_p_h_elevator` + `carsol.tex` pointer)
    if let Ok(base) = loader.load_cutaway_texture("hsp_p_h_elevator", false) {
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
}

fn render_inventory_screen(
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
        |rast| {
            draw_inventory_screen(&screen, &inv, &snapshot, atlas_ref, None, font, rast);
        },
    ));
}

fn render_save_load_screens(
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
            |rast| {
                draw_save_load_screen(&screen, savebg_ref, font, rast);
            },
        ));
    }
}
