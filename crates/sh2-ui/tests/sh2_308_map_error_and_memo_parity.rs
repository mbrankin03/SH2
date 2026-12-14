//! Layer 3 & Layer 4 1:1 parity tests for `SH2-308`:
//! 1. Inventory `"It's too dark to read the map."` (`sh2pc.exe` `cur_step` `0x00473fc0`
//!    `DAT_009419f4 = 9` -> `font_print` `0x00472a20` `kage_font(&common_msg, 2, 0x2d, 0x154)`).
//! 2. `ChizuMain` `"I don't have a map of this area."` (`SLUS_202.28` `0x001c6b90:66-94` /
//!    `sh2pc.exe` `0x0049e2e0:8617-8645` `fontMessageNum(&common_msg, 3)` on black screen).
//! 3. Memo Reader GPU-composited foreground fingerprinting & rendering (`SH2-308` #27) so
//!    `MemoSelect` scrolling, `MemoDisplay` dimming (`0x80 -> 0x40`), and `screen_fade_alpha`
//!    avoid per-frame 4K CPU backdrop resampling.

use std::path::PathBuf;

use sh2_assets::formats::mes::load_localized_mes_table;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::events::EventFlags;
use sh2_core::InventoryManager;
use sh2_ui::inventory::{
    draw_inventory_screen, inventory_render_fingerprint, CornerButton, InventoryAction,
    InventoryFadeTransition, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
};
use sh2_ui::map::{
    draw_no_map_message, paper_map_render_fingerprint, PaperMapAction, PaperMapPlayerState,
    PaperMapTextures, PaperMapViewer,
};
use sh2_ui::memo::{
    draw_memo_reader, draw_memo_reader_foreground, memo_foreground_render_fingerprint, MemoPhase,
    MemoReader, MemoRenderTextures, DEFAULT_MEMO_BACKDROP_TEX, MEMO_CATALOG,
};
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};
use sh2_ui::{AtlasFont, TextRasterizer};

fn retail_roots() -> [PathBuf; 2] {
    let resolver = AssetPathResolver::resolve();
    let fallback = PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    [resolver.game_root, fallback]
}

fn load_retail_common_msg(msg_id: usize, fallback: &str) -> String {
    let roots = retail_roots();
    let root_refs = [roots[0].as_path(), roots[1].as_path()];
    load_localized_mes_table(&root_refs, "etc/message/common_msg_e.mes", 'e', false)
        .and_then(|t| t.get_text(msg_id).map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

fn sample_snapshot(has_any_memo: bool) -> InventoryPlayerSnapshot {
    InventoryPlayerSnapshot {
        hp: 100.0,
        max_hp: 100.0,
        equipped_weapon_item_id: Some(4),
        equipped_magazine_rounds: Some(10),
        equipped_magazine_capacity: Some(10),
        equipped_reserve_ammo: Some(20),
        flashlight_on: false,
        radio_on: true,
        radio_volume: 12,
        has_any_memo,
    }
}

#[test]
fn test_sh2_308_retail_common_msg_map_error_strings() {
    let roots = retail_roots();
    let root_refs = [roots[0].as_path(), roots[1].as_path()];
    let Some(table) =
        load_localized_mes_table(&root_refs, "etc/message/common_msg_e.mes", 'e', false)
    else {
        return;
    };
    let too_dark = table
        .get_text(2)
        .expect("common_msg_e.mes[2] must exist")
        .trim();
    let no_map = table
        .get_text(3)
        .expect("common_msg_e.mes[3] must exist")
        .trim();
    assert_eq!(too_dark, "It's too dark to read the map.");
    assert_eq!(no_map, "I don't have a map of this area.");
}

#[test]
fn test_sh2_308_inventory_map_too_dark_inline_kage_font_parity() {
    let mut inv = InventoryManager::new();
    inv.give_raw(18, 1); // Letter from Mary
    inv.give_raw(4, 1); // Handgun
    let snap = sample_snapshot(true);

    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    screen.focus = InventoryFocus::Corner(CornerButton::Map);
    screen.map_too_dark = true;

    // 1. Confirming Map in a dark room emits OpenMap immediately without 0.5s fade-to-black
    // (`sh2pc.exe` `cur_step` `case 4` `0x00473fc0`, `sh2pc_00470000.c:3516-3534`).
    let (cue, action) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::None);
    assert_eq!(action, InventoryAction::OpenMap);
    assert_eq!(screen.fade_transition, InventoryFadeTransition::None);

    let fp_before = inventory_render_fingerprint(&screen, &inv, &snap, None, None, (960, 720));

    let too_dark_msg = load_retail_common_msg(2, "It's too dark to read the map.");
    screen.show_map_too_dark_message(&too_dark_msg);
    assert_eq!(
        screen.status_toast, None,
        "must never use green status_toast"
    );
    assert_eq!(
        screen.map_too_dark_message.as_deref(),
        Some(too_dark_msg.as_str())
    );

    let fp_after = inventory_render_fingerprint(&screen, &inv, &snap, None, None, (960, 720));
    assert_ne!(
        fp_before, fp_after,
        "inventory render fingerprint must change when map_too_dark_message is active"
    );

    // 2. Render onto a 4:3 buffer and verify white kage_font pixels in the (45, 340) band
    // and ZERO bright green toast pixels in the bottom-left (y ≈ 395) band.
    let font = AtlasFont::shared(None);
    let mut raster = TextRasterizer::new(960, 720);
    draw_inventory_screen(&screen, &inv, &snap, None, None, font, &mut raster);

    // Band around y = 324..360 in 512x448 -> y ≈ 505..595 in 960x720
    let mut white_msg_px = 0usize;
    for y in 495..590 {
        for x in 75..620 {
            let i = (y * 960 + x) * 4;
            let [r, g, b, a] = [
                raster.pixels[i],
                raster.pixels[i + 1],
                raster.pixels[i + 2],
                raster.pixels[i + 3],
            ];
            if a > 200 && r > 180 && g > 180 && b > 180 {
                white_msg_px += 1;
            }
        }
    }
    assert!(
        white_msg_px > 100,
        "expected white kage_font pixels for map_too_dark_message at (45, 340), got {white_msg_px}"
    );

    // Bottom-left toast band (y = 385..405 in 512x448 -> y ≈ 618..650 in 960x720) must have
    // zero green toast pixels (g > r + 40 && g > b + 40).
    let mut green_toast_px = 0usize;
    for y in 615..652 {
        for x in 60..420 {
            let i = (y * 960 + x) * 4;
            let [r, g, b, _] = [
                raster.pixels[i],
                raster.pixels[i + 1],
                raster.pixels[i + 2],
                raster.pixels[i + 3],
            ];
            if g > r.saturating_add(40) && g > b.saturating_add(40) {
                green_toast_px += 1;
            }
        }
    }
    assert_eq!(
        green_toast_px, 0,
        "bottom-left toast area must contain zero green toast pixels"
    );

    // 3. Moving focus away from Map clears map_too_dark_message immediately
    // (`sh2pc.exe` `font_print` `sh2pc_00470000.c:2244-2246`).
    let _ = screen.handle_nav(MenuNavAction::Left, &inv, &snap);
    assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Memo));
    assert_eq!(screen.map_too_dark_message, None);
}

#[test]
fn test_sh2_308_chizu_no_map_owned_black_screen_parity() {
    let flags = EventFlags::new();
    let player = PaperMapPlayerState {
        room_id: 2,
        pos_ps2: (0.0, 0.0),
        yaw_rad: 0.0,
    };
    let mut viewer = PaperMapViewer::new();
    let fp_closed = paper_map_render_fingerprint(
        &viewer,
        &flags,
        player,
        PaperMapTextures::default(),
        (1280, 720),
    );

    let no_map_msg = load_retail_common_msg(3, "I don't have a map of this area.");
    viewer.open_no_map_message(&no_map_msg, true);
    assert!(viewer.is_open);
    assert!(viewer.opened_from_inventory);
    assert_eq!(viewer.no_map_message.as_deref(), Some(no_map_msg.as_str()));

    let fp_msg = paper_map_render_fingerprint(
        &viewer,
        &flags,
        player,
        PaperMapTextures::default(),
        (1280, 720),
    );
    assert_ne!(
        fp_closed, fp_msg,
        "paper_map_render_fingerprint must reflect no_map_message"
    );

    // Render bottom-centered white message on solid black background (`ChizuMain` `0x001c6b90:66-70`
    // -> `fontMessageNum` -> `fontPrintStrMain` `0x001b4a10:809-815`: `y_480 = 385` for 1 line).
    let font = AtlasFont::shared(None);
    let mut raster = TextRasterizer::new(1280, 720);
    draw_no_map_message(&no_map_msg, font, &mut raster);

    // Corners and vertical center must be solid black (NOT vertically centered).
    assert_eq!(&raster.pixels[0..4], &[0, 0, 0, 255]);
    let mut middle_white_px = 0usize;
    for y in 310..410 {
        for x in 260..1020 {
            let i = (y * 1280 + x) * 4;
            if raster.pixels[i] > 180 && raster.pixels[i + 1] > 180 && raster.pixels[i + 2] > 180 {
                middle_white_px += 1;
            }
        }
    }
    assert_eq!(
        middle_white_px, 0,
        "ChizuMain does not call fontAllCenter2On; vertical center must remain black"
    );

    // Bottom subtitle band (`y_480 = 385 -> 578 px` at 720p) must have crisp white glyphs.
    let mut subtitle_white_px = 0usize;
    for y in 568..640 {
        for x in 260..1020 {
            let i = (y * 1280 + x) * 4;
            if raster.pixels[i] > 180 && raster.pixels[i + 1] > 180 && raster.pixels[i + 2] > 180 {
                subtitle_white_px += 1;
            }
        }
    }
    assert!(
        subtitle_white_px > 150,
        "expected bottom-centered white glyphs at y=385/480 on black screen, got {subtitle_white_px}"
    );

    // Directional keys do not dismiss; Confirm dismisses and returns to Inventory
    assert_eq!(
        viewer.handle_nav(MenuNavAction::Up, &flags),
        (MenuSoundCue::None, PaperMapAction::None)
    );
    assert!(viewer.is_open);
    assert_eq!(
        viewer.handle_nav(MenuNavAction::Confirm, &flags),
        (MenuSoundCue::None, PaperMapAction::Close)
    );
    assert!(!viewer.is_open);
    assert_eq!(viewer.no_map_message, None);

    // Two-step fallback (`ChizuMain` `case 3..4 -> case 5`, `0x001c6b90:82-89` / `0x0049e2e0:8636-8642`):
    // when Town Overall (flag 24) is owned, dismissing common_msg[3] opens Map 1 (James) or Map 3 (Maria).
    viewer.open_no_map_message_with_fallback(&no_map_msg, true, Some(1), 4, false);
    assert!(viewer.is_open);
    assert_eq!(viewer.fallback_map_id, Some(1));
    assert_eq!(
        viewer.handle_nav(MenuNavAction::Confirm, &flags),
        (MenuSoundCue::None, PaperMapAction::MapSheetChanged(1))
    );
    assert!(viewer.is_open);
    assert_eq!(viewer.no_map_message, None);
    assert_eq!(viewer.current_map_id, 1);
    assert!(viewer.opened_from_inventory);

    viewer.open_no_map_message_with_fallback(&no_map_msg, false, Some(3), 36, true);
    assert_eq!(
        viewer.handle_nav(MenuNavAction::Cancel, &flags),
        (MenuSoundCue::None, PaperMapAction::MapSheetChanged(3))
    );
    assert!(viewer.is_open);
    assert_eq!(viewer.current_map_id, 3);
    assert!(!viewer.opened_from_inventory);
}

#[test]
fn test_sh2_308_memo_foreground_fingerprint_skips_fade_and_dim_redraws() {
    let mut flags = EventFlags::new();
    for entry in MEMO_CATALOG.iter().take(15) {
        flags.set(entry.flag_id as usize, true);
    }
    let mut reader = MemoReader::new();
    reader.open(&flags);
    reader.start_fade_in();
    assert_eq!(reader.entries.len(), 15);
    assert_eq!(reader.phase, MemoPhase::List);

    // 1. Fade-in (`screen_fade_alpha: 1.0 -> 0.5 -> 0.0`) must NOT invalidate foreground fingerprint
    let fp_fade_1 = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    reader.tick(0.25);
    let fp_fade_mid = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    reader.tick(0.5);
    let fp_fade_0 = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    assert_eq!(fp_fade_1, fp_fade_mid);
    assert_eq!(fp_fade_mid, fp_fade_0);

    // 2. Scrolling updates selected_index, disp_point, and foreground fingerprint
    let (cue, _) = reader.handle_nav(MenuNavAction::Down, &flags, None);
    assert_eq!(cue, MenuSoundCue::CursorMove);
    assert_eq!(reader.selected_index, 1);
    assert_eq!(reader.disp_point, -1);
    let fp_scroll = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    assert_ne!(fp_fade_0, fp_scroll);

    // 3. Dimming (`dim_alpha: 1.0 -> 0.0` in ViewingText) must NOT invalidate foreground
    // fingerprint when no puzzle layer texture is active (GPU modulates the 4K backdrop tint).
    reader.phase = MemoPhase::ViewingText;
    reader.dim_alpha = 1.0;
    let fp_dim_start = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    reader.tick(0.4);
    let fp_dim_mid = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    reader.tick(0.7);
    let fp_dim_end = memo_foreground_render_fingerprint(&reader, false, None, None, (960, 720));
    assert_eq!(fp_dim_start, fp_dim_mid);
    assert_eq!(fp_dim_mid, fp_dim_end);

    // 4. draw_memo_reader_foreground leaves outer pixels transparent (alpha == 0) while drawing
    // the green selection bar and white memo list titles.
    reader.phase = MemoPhase::List;
    let font = AtlasFont::shared(None);
    let mut raster = TextRasterizer::new(960, 720);
    draw_memo_reader_foreground(&reader, None, None, None, font, &mut raster);
    assert_eq!(
        raster.pixels[3], 0,
        "foreground-only Memo pass must keep transparent backdrop alpha for GPU compositing"
    );
    let green_bar_px = raster
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 100 && px[1] > px[0].saturating_add(30))
        .count();
    assert!(
        green_bar_px > 200,
        "expected MemoSelectBarDraw green selection bar pixels, got {green_bar_px}"
    );
}

/// Optional Layer 4 visual proof generator (runs when `SH2_VISUAL_PROOF_DIR` is set).
#[test]
fn test_sh2_308_render_visual_proof_pngs() {
    let Ok(out_dir) = std::env::var("SH2_VISUAL_PROOF_DIR") else {
        return;
    };
    let out_dir = PathBuf::from(out_dir);
    let font = AtlasFont::shared(None);
    let roots = retail_roots();
    let root_refs = [roots[0].as_path(), roots[1].as_path()];
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    // 1. Inventory with "It's too dark to read the map." (`sh2pc.exe` `0x00472a20`, `(45, 340)`)
    let mut inv = InventoryManager::new();
    for id in [18u8, 19, 4, 5, 1, 20, 21] {
        inv.give_raw(id, 1);
    }
    let snap = sample_snapshot(true);
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    screen.focus = InventoryFocus::Corner(CornerButton::Map);
    screen.map_too_dark = true;
    screen.localized_messages =
        load_localized_mes_table(&root_refs, "etc/message/item_x_msg_e.mes", 'e', false)
            .or_else(|| {
                load_localized_mes_table(&root_refs, "etc/message/item_msg_e.mes", 'e', false)
            })
            .map(std::sync::Arc::new);
    let too_dark_msg = load_retail_common_msg(2, "It's too dark to read the map.");
    screen.show_map_too_dark_message(&too_dark_msg);

    let item_atlas = loader
        .load_texture_for_quality("pic/etc/itemmenu2.tex", false, false)
        .ok();
    let atlas_ref = item_atlas
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));

    let mut inv_raster = TextRasterizer::new(960, 720);
    inv_raster.fill_rect(0, 0, 960, 720, [0, 0, 0, 255]);
    draw_inventory_screen(&screen, &inv, &snap, atlas_ref, None, font, &mut inv_raster);
    image::save_buffer(
        out_dir.join("sh2_308_inventory_map_too_dark.png"),
        &inv_raster.pixels,
        inv_raster.width as u32,
        inv_raster.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_308_inventory_map_too_dark.png");

    // 2. ChizuMain "I don't have a map of this area." (`0x001c6b90:68` / `0x0049e2e0:8624`)
    let no_map_msg = load_retail_common_msg(3, "I don't have a map of this area.");
    let mut map_raster = TextRasterizer::new(1280, 720);
    draw_no_map_message(&no_map_msg, font, &mut map_raster);
    image::save_buffer(
        out_dir.join("sh2_308_map_no_map_owned.png"),
        &map_raster.pixels,
        map_raster.width as u32,
        map_raster.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_308_map_no_map_owned.png");

    // 3. MemoSelect screen with real retail `p_memo.tex` backdrop and `memo_x_msg_e.mes`
    let mut flags = EventFlags::new();
    for entry in MEMO_CATALOG.iter().take(14) {
        flags.set(entry.flag_id as usize, true);
    }
    let mut reader = MemoReader::new();
    reader.open(&flags);
    reader.screen_fade_alpha = 0.0;
    let _ = reader.handle_nav(MenuNavAction::Down, &flags, None);
    let _ = reader.handle_nav(MenuNavAction::Down, &flags, None);

    let memo_mes = load_localized_mes_table(&root_refs, "etc/message/memo_x_msg_e.mes", 'e', false)
        .or_else(|| load_localized_mes_table(&root_refs, "etc/message/memo_msg_e.mes", 'e', false));
    let memo_bg = loader
        .load_texture_for_quality(DEFAULT_MEMO_BACKDROP_TEX, false, false)
        .ok();
    let memo_textures = MemoRenderTextures {
        backdrop_rgba: memo_bg
            .as_ref()
            .map(|t| (t.rgba.as_slice(), t.width, t.height)),
        layer_rgba: None,
    };
    let mut memo_raster = TextRasterizer::new(1280, 720);
    draw_memo_reader(
        &reader,
        memo_mes.as_ref(),
        memo_textures,
        None,
        font,
        &mut memo_raster,
    );
    image::save_buffer(
        out_dir.join("sh2_308_memo_list_scrolling.png"),
        &memo_raster.pixels,
        memo_raster.width as u32,
        memo_raster.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_308_memo_list_scrolling.png");
}
