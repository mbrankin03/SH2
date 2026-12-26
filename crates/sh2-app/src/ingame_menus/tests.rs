use super::actions::*;
use sh2_core::campaign::CampaignTickInput;
use sh2_core::scenario::{ScenarioKind, ScenarioState};
use sh2_ui::inventory::InventoryFadeTransition;
use sh2_ui::inventory::InventoryScreen;

#[test]
fn test_sh2_166_use_key_and_combined_items_dispatch() {
    let mut pending = CampaignTickInput::default();
    let mut inv_screen = InventoryScreen::new();
    inv_screen.is_open = true;

    // When `ItemEventCheck` fails (`can_use_here == false`): stays in Inventory and shows
    // `item_msg_e.mes[0x10]` ("It looks like I can't use that here."), no `item_use_id` queued.
    dispatch_use_key_or_puzzle_item(35, false, &mut pending, &mut inv_screen);
    assert_eq!(pending.item_use_id, 0);
    assert_eq!(inv_screen.fade_transition, InventoryFadeTransition::None);
    assert_eq!(
        inv_screen.system_message_id,
        Some(sh2_ui::inventory::ITEM_MSG_CANT_USE_HERE)
    );
    assert_eq!(
        inv_screen.active_system_message_text(),
        Some("It looks like I can't use that here.")
    );
    inv_screen.system_message_id = None;

    // When `ItemEventCheck` succeeds (`can_use_here == true`): queues `item_use_id` and starts
    // `ClosingToGameplay` fade.
    dispatch_use_key_or_puzzle_item(35, true, &mut pending, &mut inv_screen);
    assert_eq!(pending.item_use_id, 35);
    assert_eq!(
        inv_screen.fade_transition,
        InventoryFadeTransition::ClosingToGameplay
    );

    // CombinedItems (3-item Toluca Prison Hatch: 64 + 62 + 63 -> 96) in campaign mode:
    // unmatched location stays in Inventory with `item_msg_e.mes[0x10]`.
    let mut scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    scenario.inventory_mgr.item_get_now(62);
    scenario.inventory_mgr.item_get_now(63);
    scenario.inventory_mgr.item_get_now(64);
    let mut pending_combo = CampaignTickInput::default();
    inv_screen.fade_transition = InventoryFadeTransition::None;
    dispatch_combined_items(
        64,
        62,
        Some(63),
        96,
        true,
        false,
        &mut scenario,
        &mut pending_combo,
        &mut inv_screen,
    );
    assert_eq!(pending_combo.item_use_id, 0);
    assert_eq!(inv_screen.fade_transition, InventoryFadeTransition::None);
    assert_eq!(
        inv_screen.system_message_id,
        Some(sh2_ui::inventory::ITEM_MSG_CANT_USE_HERE)
    );
    inv_screen.system_message_id = None;

    // Matched location in campaign mode: queues `result_id` and starts `ClosingToGameplay`.
    dispatch_combined_items(
        64,
        62,
        Some(63),
        96,
        true,
        true,
        &mut scenario,
        &mut pending_combo,
        &mut inv_screen,
    );
    assert_eq!(inv_screen.active_combo_id, Some(96));
    assert_eq!(pending_combo.item_use_id, 96);
    assert_eq!(
        inv_screen.fade_transition,
        InventoryFadeTransition::ClosingToGameplay
    );

    // CombinedItems outside campaign: consumes parts and grants pseudo-item directly
    dispatch_combined_items(
        64,
        62,
        Some(63),
        96,
        false,
        false,
        &mut scenario,
        &mut pending_combo,
        &mut inv_screen,
    );
    assert_eq!(scenario.inventory_mgr.count(62), 0);
    assert_eq!(scenario.inventory_mgr.count(63), 0);
    assert_eq!(scenario.inventory_mgr.count(64), 0);
    assert_eq!(scenario.inventory_mgr.count(96), 1);
}

#[test]
fn test_sh2_224_no_green_toasts_on_heal_flashlight_radio_combine() {
    let mut scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    scenario.health = 50.0;
    scenario.max_health = 100.0;
    // Health Drink (item ID 1)
    scenario.inventory_mgr.give_raw(1, 1);
    // Flashlight (item ID 12) and Radio (item ID 13)
    scenario.inventory_mgr.give_raw(12, 1);
    scenario.inventory_mgr.give_raw(13, 1);
    // Combine parts (62, 63, 64 -> 96)
    scenario.inventory_mgr.item_get_now(62);
    scenario.inventory_mgr.item_get_now(63);
    scenario.inventory_mgr.item_get_now(64);

    let mut inv_screen = InventoryScreen::new();
    inv_screen.is_open = true;

    // 1. UseHealing must restore HP and emit zero toast (`SLUS_202.28` `otn_itemmain.c:768-777`)
    dispatch_use_healing(1, &mut scenario, &mut inv_screen);
    assert!(scenario.health > 50.0);
    assert_eq!(inv_screen.status_toast, None);

    // 2. ToggleFlashlight must emit zero toast
    let _ = dispatch_toggle_flashlight(&mut scenario);
    assert_eq!(inv_screen.status_toast, None);

    // 3. ToggleRadio must emit zero toast
    let _ = dispatch_toggle_radio(&mut scenario);
    assert_eq!(inv_screen.status_toast, None);

    // 4. CombinedItems must emit zero toast
    let mut pending = CampaignTickInput::default();
    dispatch_combined_items(
        64,
        62,
        Some(63),
        96,
        true,
        true,
        &mut scenario,
        &mut pending,
        &mut inv_screen,
    );
    assert_eq!(inv_screen.status_toast, None);
}

#[test]
fn invalidate_texture_caches_and_close_all_clear_item_atlas_and_red_cross() {
    let mut menus = super::InGameMenuState {
        item_atlas_loaded: true,
        cached_item_atlas: Some((4, 4, vec![255; 64])),
        red_cross_tex_loaded: true,
        cached_red_cross_tex: Some((4, 4, vec![255; 64])),
        gameover_tex_loaded: true,
        cached_gameover_tex: Some((4, 4, vec![255; 64])),
        cached_examine_tex: Some((1, 0, 4, 4, vec![255; 64])),
        cached_map_sheet: Some((1, 4, 4, vec![255; 64])),
        cached_map_marks: Some((1, 4, 4, vec![255; 64])),
        cached_map_cursor: Some((4, 4, vec![255; 64])),
        cached_memo_backdrop: Some(("bg", 4, 4, vec![255; 64])),
        cached_memo_layer: Some(("layer", 4, 4, vec![255; 64])),
        savebg_tex_loaded: Some(sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven),
        cached_savebg_tex: Some((4, 4, vec![255; 64])),
        ..Default::default()
    };

    menus.invalidate_texture_caches();
    assert!(!menus.item_atlas_loaded);
    assert!(menus.cached_item_atlas.is_none());
    assert!(!menus.red_cross_tex_loaded);
    assert!(menus.cached_red_cross_tex.is_none());
    assert!(!menus.gameover_tex_loaded);
    assert!(menus.cached_gameover_tex.is_none());
    assert!(menus.cached_examine_tex.is_none());
    assert!(menus.cached_map_sheet.is_none());
    assert!(menus.cached_map_marks.is_none());
    assert!(menus.cached_map_cursor.is_none());
    assert!(menus.cached_memo_backdrop.is_none());
    assert!(menus.cached_memo_layer.is_none());
    assert!(menus.savebg_tex_loaded.is_none());
    assert!(menus.cached_savebg_tex.is_none());

    // Re-populate and verify `close_all()` also clears `cached_item_atlas` & `cached_red_cross_tex`.
    menus.item_atlas_loaded = true;
    menus.cached_item_atlas = Some((4, 4, vec![1; 64]));
    menus.red_cross_tex_loaded = true;
    menus.cached_red_cross_tex = Some((4, 4, vec![1; 64]));
    menus.close_all();
    assert!(!menus.item_atlas_loaded);
    assert!(menus.cached_item_atlas.is_none());
    assert!(!menus.red_cross_tex_loaded);
    assert!(menus.cached_red_cross_tex.is_none());
    assert!(menus.cached_examine_backdrop_gpu.is_none());
}

#[test]
fn sh2_410_examine_backdrop_linear_tint_tracks_dim_and_hdr_paper_white() {
    use super::render_examine::compute_examine_backdrop_linear_tint;
    use sh2_ui::inventory::{ExaminePhase, InventoryFocus};

    let mut scr = InventoryScreen::new();
    scr.is_open = true;
    scr.focus = InventoryFocus::ExamineOverlay;
    scr.examine_phase = ExaminePhase::FullscreenInspect;
    scr.examine_rgb = 128.0;

    // SDR FullscreenInspect (`128/128`): 1.0 linear
    assert!((compute_examine_backdrop_linear_tint(&scr, false, 200) - 1.0).abs() < 1e-6);

    // HDR FullscreenInspect (`200 nits`): `200 / 80 = 2.5` scRGB linear
    assert!((compute_examine_backdrop_linear_tint(&scr, true, 200) - 2.5).abs() < 1e-5);

    // SDR FullscreenReading dimmed to `0x45 = 69`: `(69 / 128)^2.2`
    scr.examine_phase = ExaminePhase::FullscreenReading;
    scr.examine_rgb = 69.0;
    let expected_sdr = (69.0_f32 / 128.0).powf(2.2);
    assert!((compute_examine_backdrop_linear_tint(&scr, false, 200) - expected_sdr).abs() < 1e-6);
    assert!(
        (compute_examine_backdrop_linear_tint(&scr, true, 200) - expected_sdr * 2.5).abs() < 1e-5
    );
}
