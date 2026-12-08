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
