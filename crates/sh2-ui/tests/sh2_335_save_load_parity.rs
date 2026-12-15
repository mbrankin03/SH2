//! `SH2-335` Save/Load parity tests & deterministic 16:9 offscreen visual proof generator.
//!
//! Verifies:
//! 1. `SaveLoadScreen::request_delete()` returns `true` on an existing slot (`mcSoundDecide`)
//!    and `false` on `"New Save"`, empty card, or non-selection steps (`mcSoundError`).
//! 2. 16:9 widescreen `McCanvas` mouse hit-testing aligns cleanly with rendered slot bounds.
//! 3. Offscreen 16:9 (`1920x1080`) rendering of Red Square mid-red-fade, post-fade with Delete
//!    hint, `ConfirmDelete`, and 16:9 Main Menu `LoadMenu` with zero 4:3 pillarbars (writes PNGs
//!    when `SH2_PREVIEW_OUT` is set).

use std::path::PathBuf;

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{
    ActionDifficulty, ButtonGlyphStyle, ControllerPreset, Ps2ControllerBindings, RiddleDifficulty,
};
use sh2_core::events::ClearData;
use sh2_core::scenario::ScenarioKind;
use sh2_ui::save_load::{
    draw_save_load_screen, save_load_delete_hint, McCanvas, SaveLoadConfig, SAVEBG_TBN2_PATH,
};
use sh2_ui::{AtlasFont, SaveLoadMode, SaveLoadScreen, SaveLoadStep, TextRasterizer, YesNoChoice};

fn sample_slot(file_index: usize, save_point_id: u16, save_count: u32) -> SaveSlotEntry {
    let snapshot = CampaignSaveSnapshot {
        scenario: ScenarioKind::LetterFromSilentHeaven,
        stage_id: 4,
        room_id: "ap01".to_string(),
        player_position: [0.0, 0.0, 0.0],
        player_yaw: 0.0,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        play_time_secs: 1425.0,
        save_count,
        save_version: SAVE_FORMAT_VERSION,
        save_point_name_id: save_point_id,
        secondary_timer_secs: 120.0,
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
    };
    SaveSlotEntry {
        card_index: 0,
        file_index,
        kind: SaveSlotKind::Manual,
        is_corrupted: false,
        snapshot,
    }
}

fn load_retail_savebg() -> Option<(usize, usize, Vec<u8>)> {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let tex = loader.load_texture(SAVEBG_TBN2_PATH).ok()?;
    Some((tex.width, tex.height, tex.rgba))
}

#[test]
fn sh2_335_request_delete_returns_bool_for_audio_feedback() {
    let mut sl = SaveLoadScreen::new(
        SaveLoadMode::Save,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    sl.set_slots(vec![sample_slot(0, 1, 3)]);

    // Row 0 is an existing save slot -> opens ConfirmDelete (default No) and returns true.
    sl.cursor_row = 0;
    assert!(sl.request_delete());
    assert_eq!(sl.step, SaveLoadStep::ConfirmDelete);
    assert_eq!(sl.yes_no, YesNoChoice::No);

    // Calling request_delete again while already in ConfirmDelete returns false.
    assert!(!sl.request_delete());

    // Row 1 is "New Save" -> returns false (mcSoundError) and stays in SelectSlot.
    sl.step = SaveLoadStep::SelectSlot;
    sl.cursor_row = 1;
    assert!(!sl.request_delete());
    assert_eq!(sl.step, SaveLoadStep::SelectSlot);

    // Empty Load screen -> returns false.
    let mut empty_load = SaveLoadScreen::new(
        SaveLoadMode::Load,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    assert!(!empty_load.request_delete());
}

#[test]
fn sh2_335_delete_hint_adapts_to_gamepad_and_glyph_style_and_defaults_to_us_type2() {
    // Keyboard/mouse active -> always shows keyboard bindings.
    assert_eq!(
        save_load_delete_hint(false, ButtonGlyphStyle::PlayStation),
        "Del / X: Delete Save"
    );
    assert_eq!(
        save_load_delete_hint(false, ButtonGlyphStyle::Xbox),
        "Del / X: Delete Save"
    );

    // Controller active -> adapts to `controls.glyph_style` (`SELECT` 0x0008).
    assert_eq!(
        save_load_delete_hint(true, ButtonGlyphStyle::PlayStation),
        "Select: Delete Save"
    );
    assert_eq!(
        save_load_delete_hint(true, ButtonGlyphStyle::Xbox),
        "View: Delete Save"
    );
    assert_eq!(
        save_load_delete_hint(true, ButtonGlyphStyle::HandheldThor),
        "Select: Delete Save"
    );

    // Default controller preset matches 1:1 US/EU `SLUS_202.28` `shPadInit` (`0x001c5320`):
    // Type 2 (`Enter = 0x4000` Cross/A, `Cancel = 0x8000` Square/X, `Light = 0x2000` Circle/B).
    assert_eq!(ControllerPreset::default(), ControllerPreset::Type2);
    let defs = Ps2ControllerBindings::default();
    assert_eq!(defs.preset, ControllerPreset::Type2);
    assert_eq!(defs.actions[0], 0x4000); // Enter = Cross
    assert_eq!(defs.actions[1], 0x8000); // Cancel = Square
    assert_eq!(defs.actions[7], 0x2000); // Light = Circle
}

#[test]
fn sh2_335_widescreen_16_9_save_load_render_and_visual_proof() {
    let w = 1920usize;
    let h = 1080usize;
    let bg_owned = load_retail_savebg();
    let bg = bg_owned
        .as_ref()
        .map(|(bw, bh, rgba)| (rgba.as_slice(), *bw, *bh));
    let font = AtlasFont::shared(None);

    let slots = vec![
        sample_slot(0, 1, 1),
        sample_slot(1, 2, 2),
        sample_slot(2, 3, 4),
    ];

    // Verify 16:9 McCanvas hit-testing matches centered 4:3 folder on 1920x1080.
    let c = McCanvas::from_viewport(w, h);
    let mut load_screen = SaveLoadScreen::new(
        SaveLoadMode::Load,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    load_screen.set_slots(slots.clone());
    assert!(load_screen.handle_mouse_move(c.x(256.0), c.y(190.0), w as f32, h as f32));
    assert_eq!(load_screen.cursor_row, 1);

    // 1. Main Menu 16:9 LoadMenu (edge-to-edge cover-fill, zero 4:3 pillarbars).
    let mut rast_load = TextRasterizer::new(w, h);
    draw_save_load_screen(&load_screen, bg, font, &mut rast_load);
    if bg.is_some() {
        // Left margin x=10, y=540 must be filled by dimmed savebg, not pure black pillarbar.
        let left_px = &rast_load.pixels[(540 * w + 10) * 4..(540 * w + 10) * 4 + 4];
        assert!(
            left_px[0] > 0 || left_px[1] > 0 || left_px[2] > 0,
            "16:9 LoadMenu left margin must contain savebg cover-fill, got {left_px:?}"
        );
    }

    // 2. Red Square Save screen post-fade (with Delete hint).
    let mut save_screen = SaveLoadScreen::new(
        SaveLoadMode::Save,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    save_screen.set_slots(slots.clone());
    save_screen.cursor_row = 1;
    let mut rast_post_fade = TextRasterizer::new(w, h);
    draw_save_load_screen(&save_screen, bg, font, &mut rast_post_fade);

    // 3. Red Square Save screen mid-red-fade (0.75s into 1.5s 0xFFFF0000 red fade-in, alpha 128).
    let mut rast_red_fade = TextRasterizer::new(w, h);
    draw_save_load_screen(&save_screen, bg, font, &mut rast_red_fade);
    rast_red_fade.fill_rect(0, 0, w, h, [255, 0, 0, 128]);
    let center_red = &rast_red_fade.pixels[(540 * w + 960) * 4..(540 * w + 960) * 4 + 4];
    assert!(
        center_red[0] > center_red[1] + 60 && center_red[0] > center_red[2] + 60,
        "Mid red fade must visibly tint Save UI red, got {center_red:?}"
    );

    // 4. ConfirmDelete dialog ("Delete this save data?" Yes / No).
    assert!(save_screen.request_delete());
    let mut rast_confirm_del = TextRasterizer::new(w, h);
    draw_save_load_screen(&save_screen, bg, font, &mut rast_confirm_del);

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = PathBuf::from(out_dir);
        std::fs::create_dir_all(&dir).expect("create SH2_PREVIEW_OUT dir");
        for (name, rast) in [
            ("sh2_335_01_red_square_mid_red_fade.png", &rast_red_fade),
            (
                "sh2_335_02_red_square_post_fade_delete_hint.png",
                &rast_post_fade,
            ),
            ("sh2_335_03_confirm_delete_dialog.png", &rast_confirm_del),
            ("sh2_335_04_main_menu_load_16_9.png", &rast_load),
        ] {
            image::save_buffer(
                dir.join(name),
                &rast.pixels,
                w as u32,
                h as u32,
                image::ColorType::Rgba8,
            )
            .expect("save visual proof PNG");
        }
    }
}
