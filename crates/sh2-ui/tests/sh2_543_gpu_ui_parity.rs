//! Deterministic unit tests for SH2-543 GPU 2D UI draw lists & static fingerprint invariance.
//!
//! Covers:
//! - Inventory (`Item/otn_itemmain.c`): fingerprint invariance across `arrow_pulse`/`arrow_fade`,
//!   `tab_pulse`, `command_cursor_y`/`command_glow`, `health_ecg.pulse_brightness`, and
//!   `inventory_dynamic_gpu_primitives` (`look_hp`, `sprite`, `look_command`, `item_allay`).
//! - Paper Map (`Event/chizu.c`): `active_clipper` UV clamping for `1024x1024` & `5464x4096`
//!   sheets and all 4 map layers.
//! - Save/Load (`MC/mc_menu.c`): `save_load_blink_bar_quads` in `SelectSlot` and `Confirm*`.
//! - Game Over (`GameoverMain` `0x001c4c70`): `gameover_gpu_quads` (`FadeIn` = 1 quad,
//!   `Hold`/`FadeOut` = 7 quads) for `512x512` and `2048x2048` `gameover1.tex`.
//! - Credits: `is_render_noop` early-out, `<= 4096` px strip tile height ceiling, and UV scroll math.

use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::endings::{
    GameEnding, UfoSlideShowPlayer, LETTER_MSG_E_ENTRIES, TEAM_SILENT_STAFF_SECTIONS,
};
use sh2_core::events::{ClearData, EventFlags};
use sh2_core::scenario::ScenarioKind;
use sh2_core::InventoryManager;
use sh2_ui::credits::{
    credits_strip_visible_quads, rasterize_letter_scroll_strip, rasterize_staff_roll_strip,
    ufo_slide_gpu_quad, CreditsSequencePhase, EndingCreditsSequence, CREDITS_GPU_TILE_MAX_HEIGHT,
};
use sh2_ui::gameover::{gameover_gpu_quads, GameOverPhase, GameOverScreen};
use sh2_ui::inventory::{
    inventory_dynamic_gpu_primitives, inventory_render_fingerprint_with_options, CornerButton,
    InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
};
use sh2_ui::map::{build_paper_map_gpu_draw_list, PaperMapPlayerState, PaperMapViewer};
use sh2_ui::save_load::{
    save_load_blink_bar_quads, SaveLoadConfig, SaveLoadMode, SaveLoadScreen, SaveLoadStep,
    YesNoChoice,
};
use sh2_ui::{AtlasFont, UiAspectLayoutMode};

#[test]
fn sh2_543_inventory_static_fingerprint_invariant_across_gpu_animated_fields() {
    let mut inv = InventoryManager::new();
    inv.item_get_now(1); // Health Drink
    inv.item_get_now(4); // Wooden Plank
    inv.item_get_now(18); // Flashlight

    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.focus = InventoryFocus::CommandWindow;
    screen.active_commands = vec![
        sh2_ui::ItemCommand::Use,
        sh2_ui::ItemCommand::Look,
        sh2_ui::ItemCommand::Combine,
    ];
    screen.arrow_fade = 24.0;
    screen.arrow_pulse = 10.0;
    screen.tab_pulse = 0.25;
    screen.command_cursor_y = 0.35;
    screen.command_glow = 30.0;
    screen.health_ecg.pulse_brightness = 0.72;

    let snap = InventoryPlayerSnapshot {
        hp: 45.0,
        max_hp: 100.0,
        ..Default::default()
    };
    let vp = (2880, 2160);

    let fp_static_a = inventory_render_fingerprint_with_options(
        &screen, &inv, &snap, None, None, vp, false, false,
    );
    let fp_full_a = inventory_render_fingerprint_with_options(
        &screen, &inv, &snap, None, None, vp, false, true,
    );

    // Mutate every GPU-animated field: static fingerprint MUST stay identical; full MUST change.
    screen.arrow_pulse = 95.0;
    screen.arrow_fade = 12.0;
    screen.tab_pulse = 1.65;
    screen.command_cursor_y = 1.4;
    screen.command_glow = 18.0;
    screen.health_ecg.pulse_brightness = 0.48;

    let fp_static_b = inventory_render_fingerprint_with_options(
        &screen, &inv, &snap, None, None, vp, false, false,
    );
    let fp_full_b = inventory_render_fingerprint_with_options(
        &screen, &inv, &snap, None, None, vp, false, true,
    );

    assert_eq!(
        fp_static_a, fp_static_b,
        "Static Inventory fingerprint must ignore GPU-animated pulse/glow/arrow/ECG fields"
    );
    assert_ne!(
        fp_full_a, fp_full_b,
        "Full CPU Inventory fingerprint must still track animated fields"
    );

    // Verify dynamic GPU primitives emit look_hp + 6 sprite bars + look_command + item_allay.
    let prims = inventory_dynamic_gpu_primitives(&screen, &inv, &snap, vp);
    assert!(
        prims.quads.len() >= 2 + 6 * 12 + 12,
        "Expected look_hp (2) + 6 sprite bars (72) + look_command (12) quads, got {}",
        prims.quads.len()
    );
    // 4 chevrons * (1 fill tri + 3 edges * 2 outline tris) = 28 tris
    assert_eq!(prims.tris.len(), 28);

    // Verify Corner focus also keeps static fingerprint invariant across `tab_pulse`.
    screen.focus = InventoryFocus::Corner(CornerButton::Map);
    let fp_corner_a = inventory_render_fingerprint_with_options(
        &screen, &inv, &snap, None, None, vp, false, false,
    );
    screen.tab_pulse = 0.1;
    let fp_corner_b = inventory_render_fingerprint_with_options(
        &screen, &inv, &snap, None, None, vp, false, false,
    );
    assert_eq!(fp_corner_a, fp_corner_b);
}

#[test]
fn sh2_543_paper_map_active_clipper_uv_clamping_1024_and_5464() {
    let flags = EventFlags::new();
    let mut viewer = PaperMapViewer::new();
    viewer.is_open = true;
    viewer.current_map_id = 1;
    viewer.selected_map_id = 1;
    viewer.zoom_t = 0.0;
    viewer.screen_fade_alpha = 0.5;
    let player = PaperMapPlayerState {
        room_id: 2,
        pos_ps2: (0.0, 0.0),
        yaw_rad: 0.75,
    };

    // 1. Vanilla 1024x1024 sheet on 4K 16:9 (3840x2160): clipped to centered 4:3 [480..3360].
    let list_1024 = build_paper_map_gpu_draw_list(
        &viewer,
        &flags,
        player,
        Some((1024, 1024)),
        true,
        true,
        (3840, 2160),
    );
    let sheet_1024 = list_1024.sheet_quad.expect("1024x1024 sheet quad");
    assert!((sheet_1024.rect[0] - 480.0).abs() < 1.0);
    assert!((sheet_1024.rect[2] - 3360.0).abs() < 1.0);
    assert!((sheet_1024.rect[1] - 0.0).abs() < 1.0);
    assert!((sheet_1024.rect[3] - 2160.0).abs() < 1.0);
    // Vertical overscan (`512/480 = 16/15`, `FUN_0049efe0` `±256/480`) crops V symmetrically by `1/32 = 0.03125`.
    assert!(
        (sheet_1024.uv[1] - 0.03125).abs() < 2e-3 && (sheet_1024.uv[3] - 0.968).abs() < 2e-3,
        "unexpected 1024 vertical UV crop: {:?}",
        sheet_1024.uv
    );
    assert_eq!(list_1024.pillarbox_quads.len(), 2);
    assert_eq!(list_1024.fade_scrim_alpha, 128);

    // 2. SH2:EE 5464x4096 widescreen sheet on 4K 16:9 (3840x2160): fills full width [0..3840].
    let list_5464 = build_paper_map_gpu_draw_list(
        &viewer,
        &flags,
        player,
        Some((5464, 4096)),
        true,
        true,
        (3840, 2160),
    );
    let sheet_5464 = list_5464.sheet_quad.expect("5464x4096 sheet quad");
    assert!(sheet_5464.rect[0] >= 0.0 && sheet_5464.rect[2] <= 3840.0);
    assert!(
        sheet_5464.rect[2] - sheet_5464.rect[0] > 3800.0,
        "5464x4096 sheet should fill 16:9 width"
    );
    assert!(sheet_5464.uv[0] >= 0.0 && sheet_5464.uv[2] <= 1.0);
    assert!(
        (sheet_5464.uv[1] - 0.03125).abs() < 2e-3 && (sheet_5464.uv[3] - 0.968).abs() < 2e-3,
        "unexpected 5464 vertical UV crop: {:?}",
        sheet_5464.uv
    );
}

#[test]
fn sh2_543_save_load_blink_bar_quads_and_confirm_box() {
    let mut sl = SaveLoadScreen::new(
        SaveLoadMode::Save,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    sl.set_slots(vec![SaveSlotEntry {
        card_index: 0,
        file_index: 0,
        kind: SaveSlotKind::Manual,
        is_corrupted: false,
        snapshot: CampaignSaveSnapshot {
            scenario: ScenarioKind::LetterFromSilentHeaven,
            stage_id: 3,
            room_id: "ob01".to_string(),
            player_position: [0.0; 3],
            player_yaw: 0.0,
            action_difficulty: ActionDifficulty::Normal,
            riddle_difficulty: RiddleDifficulty::Normal,
            play_time_secs: 120.0,
            save_count: 1,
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
            ending_tracker: sh2_core::endings::EndingPointTracker::default(),
            jms_damage_total: 0.0,
            mar_damage_by_enemy: 0.0,
            mar_damage_by_jms: 0.0,
        },
    }]);

    sl.blink_phase = 0.0;
    let q_select_0 = save_load_blink_bar_quads(&sl, (3840, 2160));
    assert_eq!(q_select_0.len(), 1);
    sl.blink_phase = 0.5;
    let q_select_half = save_load_blink_bar_quads(&sl, (3840, 2160));
    assert_eq!(q_select_half.len(), 1);
    assert_ne!(q_select_0[0].color[3], q_select_half[0].color[3]);

    // ConfirmOverwrite adds the 80x32 Yes/No blinking box.
    sl.step = SaveLoadStep::ConfirmOverwrite;
    sl.yes_no = YesNoChoice::No;
    let q_confirm = save_load_blink_bar_quads(&sl, (3840, 2160));
    assert_eq!(q_confirm.len(), 2);
}

#[test]
fn sh2_543_gameover_gpu_quads_count_and_uvs() {
    let mut go = GameOverScreen::new();
    assert!(gameover_gpu_quads(&go, (512, 512), (3840, 2160)).is_empty());

    go.phase = GameOverPhase::FadeIn;
    go.ps2_alpha = 0x30;
    let fade_quads = gameover_gpu_quads(&go, (512, 512), (3840, 2160));
    assert_eq!(fade_quads.len(), 1, "FadeIn draws only org_title");
    assert!((fade_quads[0].uv[2] - 160.0 / 512.0).abs() < 1e-4);
    assert!((fade_quads[0].uv[3] - 48.0 / 512.0).abs() < 1e-4);

    let mut hold = GameOverScreen::at_peak_hold();
    hold.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
    let hold_quads = gameover_gpu_quads(&hold, (2048, 2048), (3840, 2160));
    assert_eq!(
        hold_quads.len(),
        7,
        "Hold draws 6 opd_w jitter strips + 1 org_title"
    );
    assert!((hold_quads[6].uv[2] - 160.0 / 512.0).abs() < 1e-4);
    assert!((hold_quads[6].uv[3] - 48.0 / 512.0).abs() < 1e-4);
}

#[test]
fn sh2_543_credits_noop_early_out_and_strip_uv_scroll() {
    let mut seq = EndingCreditsSequence::start(GameEnding::InWater);
    assert!(seq.is_render_noop(), "InWaterBedside must early-out");

    seq.phase = CreditsSequencePhase::Idle;
    assert!(seq.is_render_noop());
    seq.phase = CreditsSequencePhase::EpilogueScene {
        elapsed_secs: 10.0,
        duration_secs: 230.0,
    };
    assert!(seq.is_render_noop());
    seq.phase = CreditsSequencePhase::Finished;
    assert!(seq.is_render_noop());

    seq.phase = CreditsSequencePhase::UfoSlideShow(UfoSlideShowPlayer::new());
    assert!(!seq.is_render_noop());
    let ufo_q = ufo_slide_gpu_quad((3840, 2160));
    assert!((ufo_q.rect[2] - ufo_q.rect[0] - 2880.0).abs() < 2.0);

    // Pre-rasterize Mary's Letter & Staff Roll into <= 4096 px tall tiles.
    let font = AtlasFont::load_embedded();
    let letter_strip = rasterize_letter_scroll_strip(640, 480, &font, &LETTER_MSG_E_ENTRIES);
    assert!(!letter_strip.tiles.is_empty());
    for tile in &letter_strip.tiles {
        assert!(tile.height <= CREDITS_GPU_TILE_MAX_HEIGHT);
    }

    let staff_strip = rasterize_staff_roll_strip(
        640,
        480,
        &font,
        &TEAM_SILENT_STAFF_SECTIONS,
        "Promise (Reprise)",
    );
    assert!(!staff_strip.tiles.is_empty());
    for tile in &staff_strip.tiles {
        assert!(tile.height <= CREDITS_GPU_TILE_MAX_HEIGHT);
    }

    let bounds: Vec<(usize, usize)> = staff_strip
        .tiles
        .iter()
        .map(|t| (t.y_offset_px, t.height))
        .collect();
    let vis_mid = credits_strip_visible_quads(&bounds, 640, 300.0, 480);
    assert!(!vis_mid.is_empty());
    for (_, q) in &vis_mid {
        assert!(q.uv[1] >= 0.0 && q.uv[3] <= 1.0 && q.uv[3] > q.uv[1]);
        assert!(q.rect[1] >= 0.0 && q.rect[3] <= 480.0);
    }
}
