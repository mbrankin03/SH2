//! Regression tests & optional visual-proof generator for `SH2-368` (Save Folder GPU bg,
//! controller prompts, Memo no-toast parity) and `SH2-370` (Video Settings `[Display / Monitor]`
//! selector).

use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, AppConfig, ButtonGlyphStyle, RiddleDifficulty};
use sh2_core::events::ClearData;
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_ui::atlas_font::AtlasFont;
use sh2_ui::font::TextRasterizer;
use sh2_ui::inventory::{
    draw_inventory_screen, CornerButton, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
};
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};
use sh2_ui::options::{draw_options_screen, OptionsMenu, OptionsTab};
use sh2_ui::save_load::{
    draw_save_load_foreground, draw_save_load_screen, save_load_control_hint, savebg_cover_uv_rect,
    SaveLoadConfig, SaveLoadMode, SaveLoadScreen, SaveLoadStep, SAVEBG_TBN2_PATH,
};

fn sample_slot(file_index: usize, save_point_id: u16, save_count: u32) -> SaveSlotEntry {
    SaveSlotEntry {
        card_index: 0,
        file_index,
        kind: SaveSlotKind::Manual,
        is_corrupted: false,
        snapshot: CampaignSaveSnapshot {
            scenario: ScenarioKind::LetterFromSilentHeaven,
            stage_id: 4,
            room_id: "ca12".to_string(),
            player_position: [0.0, 0.0, 0.0],
            player_yaw: 0.0,
            action_difficulty: ActionDifficulty::Normal,
            riddle_difficulty: RiddleDifficulty::Normal,
            play_time_secs: 104.0,
            save_count,
            save_version: SAVE_FORMAT_VERSION,
            save_point_name_id: save_point_id,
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
fn sh2_368_save_load_control_hints_include_confirm_cancel_and_delete() {
    let xbox_save = save_load_control_hint(
        true,
        ButtonGlyphStyle::Xbox,
        SaveLoadMode::Save,
        SaveLoadStep::SelectSlot,
        true,
    );
    assert_eq!(xbox_save, "A: Save   B: Back   X: Delete");

    let ps_load = save_load_control_hint(
        true,
        ButtonGlyphStyle::PlayStation,
        SaveLoadMode::Load,
        SaveLoadStep::SelectSlot,
        true,
    );
    assert_eq!(ps_load, "Cross: Load   Circle: Back   Square: Delete");

    let xbox_empty = save_load_control_hint(
        true,
        ButtonGlyphStyle::Xbox,
        SaveLoadMode::Save,
        SaveLoadStep::SelectSlot,
        false,
    );
    assert_eq!(xbox_empty, "A: Save   B: Back");

    let confirm_ps = save_load_control_hint(
        true,
        ButtonGlyphStyle::PlayStation,
        SaveLoadMode::Save,
        SaveLoadStep::ConfirmOverwrite,
        false,
    );
    assert_eq!(confirm_ps, "Cross: Confirm   Circle: Cancel");

    let kb_save = save_load_control_hint(
        false,
        ButtonGlyphStyle::Xbox,
        SaveLoadMode::Save,
        SaveLoadStep::SelectSlot,
        true,
    );
    assert_eq!(kb_save, "Enter: Save   Esc: Back   Del: Delete");
}

#[test]
fn sh2_368_savebg_cover_uv_rect_preserves_aspect_and_foreground_keeps_bg_transparent() {
    let uv_16_9 = savebg_cover_uv_rect(1920, 1080, 512, 512);
    assert!((uv_16_9[0] - 0.0).abs() < 1e-5);
    assert!((uv_16_9[2] - 1.0).abs() < 1e-5);
    let vis_v = 1080.0 / 1920.0;
    let expected_v0 = (1.0 - vis_v) * 0.5;
    assert!((uv_16_9[1] - expected_v0).abs() < 1e-5);
    assert!((uv_16_9[3] - (expected_v0 + vis_v)).abs() < 1e-5);

    let font = AtlasFont::shared(None);
    let mut screen = SaveLoadScreen::new(
        SaveLoadMode::Save,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    screen.gamepad_active = true;
    screen.glyph_style = ButtonGlyphStyle::Xbox;
    let mut rast = TextRasterizer::new(1280, 720);
    draw_save_load_foreground(&screen, font, &mut rast);
    assert_eq!(
        rast.pixels[3], 0,
        "top-left corner must stay transparent for GPU savebg blit"
    );
    let opaque_count = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert!(opaque_count > 5_000, "expected foreground UI pixels");
}

#[test]
fn sh2_368_inventory_memo_confirm_without_memos_emits_cancel_only_with_no_toast() {
    let mut screen = InventoryScreen::new();
    let inv = InventoryManager::new();
    let snapshot = InventoryPlayerSnapshot {
        has_any_memo: false,
        ..Default::default()
    };
    screen.open(&inv);
    screen.focus = InventoryFocus::Corner(CornerButton::Memo);

    let (cue, _action) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snapshot);
    assert_eq!(cue, MenuSoundCue::Cancel);
    assert_eq!(
        screen.status_toast, None,
        "must not display invented 'No memos collected yet.' toast"
    );
}

#[test]
fn sh2_370_display_monitor_selector_cycles_and_persists_in_config() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.video.display_monitor, None);

    let mut menu = OptionsMenu::new(cfg.clone());
    menu.set_display_monitors(vec!["DP-1".into(), "HDMI-A-1".into()]);
    assert_eq!(
        menu.display_monitors,
        vec!["Auto (Primary)", "DP-1", "HDMI-A-1"]
    );

    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 39;
    let (label, val) = menu.item_display(39).expect("row 39 Display / Monitor");
    assert_eq!(label, "Display / Monitor");
    assert_eq!(val, "Auto (Primary)");

    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.display_monitor.as_deref(),
        Some("DP-1")
    );
    assert_eq!(menu.item_display(39).unwrap().1, "DP-1");

    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.display_monitor.as_deref(),
        Some("HDMI-A-1")
    );

    menu.adjust_value(1);
    assert_eq!(menu.draft_config.video.display_monitor, None);

    // Clicking directly on the `<` left arrow (`ps2_x = 258.0`, just left of value column `268.0`)
    // on row 39 (`scroll_offset = 30`, visible row 9 -> `ps2_y = 81 + 9 * 27 = 324.0`) must cycle
    // backward (`Auto (Primary) -> HDMI-A-1 -> DP-1`), while clicking `>= 268.0` cycles forward (`SH2-385`).
    menu.scroll_offset = 30;
    menu.selected_index = 39;
    menu.handle_mouse_click(258.0, 328.0);
    assert_eq!(
        menu.draft_config.video.display_monitor.as_deref(),
        Some("HDMI-A-1")
    );
    menu.handle_mouse_click(258.0, 328.0);
    assert_eq!(
        menu.draft_config.video.display_monitor.as_deref(),
        Some("DP-1")
    );
    menu.handle_mouse_click(320.0, 328.0);
    assert_eq!(
        menu.draft_config.video.display_monitor.as_deref(),
        Some("HDMI-A-1")
    );

    // Disk persistence round-trip via AppConfig::save_to_file / load_from_file
    cfg.video.display_monitor = Some("DP-1".into());
    let tmp = std::env::temp_dir().join("sh2_370_monitor_config_test.json");
    cfg.save_to_file(&tmp).expect("save AppConfig");
    let decoded = AppConfig::load_from_file(&tmp);
    let _ = std::fs::remove_file(&tmp);
    assert_eq!(decoded.video.display_monitor.as_deref(), Some("DP-1"));
}

#[test]
fn sh2_368_370_export_visual_proof_snapshots_when_requested() {
    let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") else {
        return;
    };
    let out_path = std::path::PathBuf::from(out_dir);
    std::fs::create_dir_all(&out_path).expect("create preview dir");
    let font = AtlasFont::shared(None);

    // 1. SH2-368 Save Folder with Xbox controller prompts + retail savebg.tbn2 (if present).
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let loader = sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let savebg = loader
        .load_texture_for_quality(SAVEBG_TBN2_PATH, true, false)
        .ok();
    let bg_ref = savebg
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));

    let mut sl = SaveLoadScreen::new(
        SaveLoadMode::Save,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    sl.slots.push(sample_slot(0, 2, 1));
    sl.gamepad_active = true;
    sl.glyph_style = ButtonGlyphStyle::Xbox;
    let mut sl_rast = TextRasterizer::new(1280, 720);
    draw_save_load_screen(&sl, bg_ref, font, &mut sl_rast);
    image::save_buffer(
        out_path.join("sh2_368_save_folder_xbox.png"),
        &sl_rast.pixels,
        1280,
        720,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_368_save_folder_xbox.png");

    // 2. SH2-368 Inventory with Memo highlighted & confirmed (no memos -> zero toast text).
    let mut inv_screen = InventoryScreen::new();
    let mut inv = InventoryManager::new();
    inv.item_get_now(21); // Letter from Mary
    inv.item_get_now(16); // Wooden Plank
    let snap = InventoryPlayerSnapshot {
        has_any_memo: false,
        ..Default::default()
    };
    inv_screen.open(&inv);
    inv_screen.tick(1.0, &snap);
    inv_screen.focus = InventoryFocus::Corner(CornerButton::Memo);
    let _ = inv_screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    let mut inv_rast = TextRasterizer::new(960, 720);
    draw_inventory_screen(&inv_screen, &inv, &snap, None, None, font, &mut inv_rast);
    image::save_buffer(
        out_path.join("sh2_368_inventory_memo_no_toast.png"),
        &inv_rast.pixels,
        960,
        720,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_368_inventory_memo_no_toast.png");

    // 3. SH2-370 Video Settings showing Display / Monitor row.
    let mut opt = OptionsMenu::new(AppConfig::default());
    opt.set_display_monitors(vec!["DP-1 (Philips Evnia 4K)".into(), "HDMI-A-1".into()]);
    opt.active_tab = OptionsTab::Video;
    opt.selected_index = 39;
    opt.scroll_offset = 30;
    opt.adjust_value(1);
    let mut opt_rast = TextRasterizer::new(1280, 720);
    draw_options_screen(&opt, font, &mut opt_rast);
    image::save_buffer(
        out_path.join("sh2_370_video_monitor_selector.png"),
        &opt_rast.pixels,
        1280,
        720,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_370_video_monitor_selector.png");
}
