//! Action dispatch for [`super::InGameMenuState`].

use winit::keyboard::KeyCode;

use crate::ingame_menus::{open_map_direct, open_memo_reader};
use crate::menu_events::{emit_menu_sound, sync_audio_config};
use crate::state::AppState;
use sh2_core::combat::{CombatController, WeaponGrip};
use sh2_ui::inventory::{InventoryAction, InventoryFadeTransition, InventoryPlayerSnapshot};
use sh2_ui::memo::memo_command_check;
use sh2_ui::menu::MenuSoundCue;
use sh2_ui::options::OptionsSoundCue;

pub(super) use super::assets::ensure_savebg_loaded;

/// Builds a fresh [`InventoryPlayerSnapshot`] from `AppState`.
pub(crate) fn build_player_snapshot(state: &AppState) -> InventoryPlayerSnapshot {
    let weapon_item_id = CombatController::weapon_grip_to_item_id(state.combat_arena.player.weapon);
    let (mag_rounds, mag_cap, reserve_ammo) = match state.combat_arena.player.weapon {
        WeaponGrip::Handgun => (
            Some(state.combat_arena.player.loaded_ammo()),
            Some(WeaponGrip::Handgun.magazine_capacity()),
            Some(state.sim_core.scenario.inventory_mgr.count(5)),
        ),
        WeaponGrip::Shotgun => (
            Some(state.combat_arena.player.loaded_ammo()),
            Some(WeaponGrip::Shotgun.magazine_capacity()),
            Some(state.sim_core.scenario.inventory_mgr.count(7)),
        ),
        WeaponGrip::HuntingRifle => (
            Some(state.combat_arena.player.loaded_ammo()),
            Some(WeaponGrip::HuntingRifle.magazine_capacity()),
            Some(state.sim_core.scenario.inventory_mgr.count(9)),
        ),
        WeaponGrip::MariaRevolver => (
            Some(state.combat_arena.player.loaded_ammo()),
            Some(WeaponGrip::MariaRevolver.magazine_capacity()),
            Some(state.sim_core.scenario.inventory_mgr.count(11)),
        ),
        _ => (None, None, None),
    };

    InventoryPlayerSnapshot {
        hp: state.sim_core.scenario.health,
        max_hp: state.sim_core.scenario.max_health,
        equipped_weapon_item_id: weapon_item_id,
        equipped_magazine_rounds: mag_rounds,
        equipped_magazine_capacity: mag_cap,
        equipped_reserve_ammo: reserve_ammo,
        flashlight_on: state.sim_core.scenario.is_flashlight_active(),
        radio_on: state.sim_core.scenario.radio_on,
        radio_volume: state.ingame_menus.inventory.radio_volume,
        has_any_memo: memo_command_check(&state.sim_core.scenario.flags),
    }
}

/// `SLUS_202.28` `Item/otn_option.c:405, 414, 429, 438` (`SeCall(1.0, 0x4a49)`): volume slider preview SFX.
pub(crate) const OPTION_VOLUME_SE_ID: u32 = 0x4a49;

/// Plays `SeCall(1.0, 0x4a49)` when adjusting an Options volume slider, falling back to
/// `MenuSoundCue::CursorMove` if the bank cannot resolve `0x4a49`.
pub(crate) fn play_options_volume_or_cursor_sfx(state: &mut AppState) {
    let is_volume_row = match state.menu_ctrl.options_menu.active_tab {
        sh2_ui::options::OptionsTab::Root => {
            matches!(state.menu_ctrl.options_menu.selected_index, 8..=10)
        }
        sh2_ui::options::OptionsTab::Audio => {
            matches!(state.menu_ctrl.options_menu.selected_index, 0..=3)
        }
        _ => false,
    };
    if is_volume_row {
        if let (Some(ref mut eng), Some(ref bank)) = (&mut state.audio_engine, &state.audio_bank) {
            if matches!(bank.play_se_id(eng, OPTION_VOLUME_SE_ID, 1.0), Ok(Some(_))) {
                return;
            }
        }
    }
    emit_menu_sound(state, MenuSoundCue::CursorMove, "Inventory Options");
}

pub(crate) fn handle_options_from_inventory_key(state: &mut AppState, key_code: KeyCode) {
    if state.ingame_menus.options_closing_to_inventory {
        return;
    }
    let sound = match key_code {
        KeyCode::KeyW | KeyCode::ArrowUp => {
            state.menu_ctrl.options_menu.navigate_vertical(-1);
            MenuSoundCue::CursorMove
        }
        KeyCode::KeyS | KeyCode::ArrowDown => {
            state.menu_ctrl.options_menu.navigate_vertical(1);
            MenuSoundCue::CursorMove
        }
        KeyCode::KeyA | KeyCode::ArrowLeft => {
            let cue = state.menu_ctrl.options_menu.adjust_value(-1);
            state.menu_ctrl.queue_audio_preview_if_needed();
            crate::menu_events::apply_pending_audio_preview(state);
            if cue == OptionsSoundCue::ValueChange {
                play_options_volume_or_cursor_sfx(state);
                return;
            }
            MenuSoundCue::None
        }
        KeyCode::KeyD | KeyCode::ArrowRight => {
            let cue = state.menu_ctrl.options_menu.adjust_value(1);
            state.menu_ctrl.queue_audio_preview_if_needed();
            crate::menu_events::apply_pending_audio_preview(state);
            if cue == OptionsSoundCue::ValueChange {
                play_options_volume_or_cursor_sfx(state);
                return;
            }
            MenuSoundCue::None
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            if let Some(choice) = state.menu_ctrl.options_menu.confirm_unsaved_prompt() {
                match choice {
                    sh2_ui::options::UnsavedPromptChoice::SaveAndApply => {
                        let cue = state.menu_ctrl.commit_options_and_save();
                        if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
                            sync_audio_config(state, &cfg);
                        }
                        state.ingame_menus.options_closing_to_inventory = true;
                        return emit_menu_sound(state, cue, "Inventory Options");
                    }
                    sh2_ui::options::UnsavedPromptChoice::Discard => {
                        state.menu_ctrl.discard_options_and_restore_audio();
                        crate::menu_events::apply_pending_audio_preview(state);
                        state.ingame_menus.options_closing_to_inventory = true;
                        return emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
                    }
                    sh2_ui::options::UnsavedPromptChoice::Cancel => {
                        return emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
                    }
                }
            }
            if let Some(sub_cue) = state.menu_ctrl.options_menu.handle_subscreen_confirm() {
                let cue = if sub_cue == OptionsSoundCue::None {
                    MenuSoundCue::None
                } else {
                    MenuSoundCue::Confirm
                };
                return emit_menu_sound(state, cue, "Inventory Options");
            }
            if state.menu_ctrl.options_menu.enter_submenu() {
                return emit_menu_sound(state, MenuSoundCue::Confirm, "Inventory Options");
            }
            let cue = state.menu_ctrl.commit_options_and_save();
            if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
                sync_audio_config(state, &cfg);
            }
            cue
        }
        KeyCode::Escape | KeyCode::Backspace => {
            if state.menu_ctrl.options_menu.close_sub_screen() {
                return emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
            }
            if state.menu_ctrl.options_menu.exit_to_root() {
                return emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
            }
            if state.menu_ctrl.options_menu.request_exit_with_prompt() {
                return emit_menu_sound(state, MenuSoundCue::CursorMove, "Inventory Options");
            }
            // `otn_option.c:2056` (`fade_out`): fade Options to black over `1.0` s before
            // re-opening Inventory.
            state.ingame_menus.options_closing_to_inventory = true;
            MenuSoundCue::Cancel
        }
        _ => MenuSoundCue::None,
    };
    emit_menu_sound(state, sound, "Inventory Options");
}

/// Returns any secondary [`MenuSoundCue`] emitted by `apply_inventory_action` after
/// `InventoryScreen::handle_nav` already emitted its primary cue (`ingame_menus/mod.rs:280`).
///
/// Shared between `open_memo_reader` and `--ui-sweep` SFX dispatch auditing (`SH2-382`) so
/// duplicate-emission regressions like `SH2-372` are detected through the live dispatch path.
///
/// Ground truth (`SLUS_202.28` `Item/otn_itemmain.c:529-533`, `Event/memo.c` `MemoInit`
/// `0x002305f0` / `sh2pc.exe` `FUN_0049a0c0` `0x0049a0c0`): selecting `MEMO` in Inventory plays
/// a single Confirm SE (`DAT_0116e65e = 0`) and `MemoInit` emits no sound on entry.
pub(crate) const fn inventory_action_secondary_sound(
    _action: &InventoryAction,
) -> Option<MenuSoundCue> {
    None
}

/// Executes one `InventoryScreen::handle_nav` step through the exact `ingame_menus` sound
/// dispatch sequence (`input.rs:142-148` + `apply_inventory_action`), collecting every non-`None`
/// [`MenuSoundCue`] emitted for a single navigation action (`SH2-382`).
#[cfg(feature = "dev-tools")]
pub(crate) fn trace_inventory_nav_sfx_dispatch(
    inventory: &mut sh2_ui::inventory::InventoryScreen,
    inv_mgr: &sh2_core::InventoryManager,
    snapshot: &sh2_ui::inventory::InventoryPlayerSnapshot,
    nav: sh2_ui::menu::MenuNavAction,
) -> (Vec<MenuSoundCue>, InventoryAction) {
    let (primary_cue, action) = inventory.handle_nav(nav, inv_mgr, snapshot);
    let mut emitted = Vec::new();
    if primary_cue != MenuSoundCue::None {
        emitted.push(primary_cue);
    }
    if let Some(secondary) = inventory_action_secondary_sound(&action) {
        if secondary != MenuSoundCue::None {
            emitted.push(secondary);
        }
    }
    (emitted, action)
}

pub(crate) fn apply_inventory_action(state: &mut AppState, action: InventoryAction) {
    match action {
        InventoryAction::None => {}
        InventoryAction::Close => {
            // `SLUS_202.28` `otn_itemmain.c:471-473` (`DAT_0116e65d = 1`) -> `PlayableMain` `case 3`
            // (`gamemain.c:448`: `ScreenEffectFadeStart(0x3f99999a, 4)`): fade gameplay back in from black.
            if let Some(ref mut orch) = state.campaign_orchestrator {
                if state.campaign_pending_input.item_use_id == 0
                    && matches!(
                        orch.phase,
                        sh2_core::campaign::CampaignPhase::OverlayMenu(
                            sh2_core::campaign::OverlayMenuKind::Inventory
                        )
                    )
                {
                    orch.phase = sh2_core::campaign::CampaignPhase::ActiveGameplay;
                }
                orch.fade.start_fade_in(
                    sh2_core::campaign::PS2_DEFAULT_FADE_SPEED,
                    orch.delayed_fade_in_fix,
                );
            }
        }
        InventoryAction::OpenMap => open_map_direct(state, true),
        InventoryAction::OpenMemo => open_memo_reader(state, true),
        InventoryAction::OpenOptions => {
            state.ingame_menus.inventory.close();
            state.menu_ctrl.reopen_options_menu();
            state.ingame_menus.options_from_inventory = true;
            state.ingame_menus.options_closing_to_inventory = false;
            state.ingame_menus.options_fade_alpha = 1.0;
        }
        InventoryAction::UseHealing(item_id) => {
            dispatch_use_healing(
                item_id,
                &mut state.sim_core.scenario,
                &mut state.ingame_menus.inventory,
            );
            // Mirror restored HP back into live `CombatController` and clear any stale
            // gradual recovery pool so instant inventory healing cannot double-heal (`SH2-226`).
            state.combat_arena.player.health = state.sim_core.scenario.health;
            state.combat_arena.player.max_health = state.sim_core.scenario.max_health;
            state.combat_arena.player.health_recovery_pool = 0.0;
        }
        InventoryAction::ExamineItem(item_id) => {
            // `sh2pc.exe` `otn_itemmain` (`0x00471ca6..0x0047219b`): examining Photo of Mary (`20`),
            // Letter from Mary (`21`), or Angela's Knife (`24`) updates `EndingPointTracker`
            // (and sets `Flag 630` for Angela's Knife).
            state
                .sim_core
                .scenario
                .ending_tracker
                .record_item_examined(item_id);
            if item_id == sh2_core::endings::ITEM_ANGELAS_KNIFE {
                state
                    .sim_core
                    .scenario
                    .flags
                    .set(sh2_core::endings::FLAG_ANGELAS_KNIFE_EXAMINED, true);
            }
        }
        InventoryAction::EquipWeapon(item_id) => {
            if let Some(grip) = CombatController::weapon_grip_from_item_id(item_id) {
                if state.combat_arena.player.equip_weapon_from_inventory(grip) {
                    state.sim_core.animation_locked = false;
                    state.upper_body_split_active = false;
                    state.combat_arena.prev_blade_tip = None;
                    state.combat_arena.attack_hit_registered = false;
                }
            }
        }
        InventoryAction::UnequipWeapon => {
            if state
                .combat_arena
                .player
                .equip_weapon_from_inventory(WeaponGrip::None)
            {
                state.sim_core.animation_locked = false;
                state.upper_body_split_active = false;
                state.combat_arena.prev_blade_tip = None;
                state.combat_arena.attack_hit_registered = false;
            }
        }
        InventoryAction::ReloadFirearm {
            ammo_id,
            firearm_id,
        } => {
            if let Some(grip) = CombatController::weapon_grip_from_item_id(firearm_id) {
                let avail = state.sim_core.scenario.inventory_mgr.count(ammo_id) as u32;
                let loaded = state.combat_arena.player.load_magazine_rounds(grip, avail);
                if loaded > 0 {
                    state
                        .sim_core
                        .scenario
                        .inventory_mgr
                        .give_raw(ammo_id, -(loaded as i32));
                    state.sim_core.scenario.sync_legacy_views();
                    state
                        .ingame_menus
                        .inventory
                        .refresh_owned_items(&state.sim_core.scenario.inventory_mgr);
                }
            }
        }
        InventoryAction::ToggleFlashlight => {
            dispatch_toggle_flashlight(&mut state.sim_core.scenario);
        }
        InventoryAction::ToggleRadio => {
            dispatch_toggle_radio(&mut state.sim_core.scenario);
        }
        InventoryAction::SetRadioVolume(vol) => {
            let clamped = vol.min(15);
            state.ingame_menus.inventory.radio_volume = clamped;
            // Forward discrete radio volume (`DAT_01126900`, `0..=15`) to AI radio evaluator
            // (`SLUS_202.28` `command_main` `case 7` `0x001cf9e0`, `otn_itemmain.c:980-989`).
            state.combat_arena.ai.radio_evaluator.volume_level = clamped;
            // `SLUS_202.28` `otn_itemmain.c:981, 988`: `SeCall(((float)DAT_01126900 + 4.0) / 20.0, 0x4a49)`.
            let gain = (f32::from(clamped) + 4.0) / 20.0;
            if let (Some(ref mut eng), Some(ref bank)) =
                (&mut state.audio_engine, &state.audio_bank)
            {
                let _ = bank.play_se_id(eng, OPTION_VOLUME_SE_ID, gain);
            }
        }
        InventoryAction::UseKeyOrPuzzleItem(item_id) => {
            // `SLUS_202.28` `event_item_use` (`0x001d3840`, `Item/otn_itemmain.c:1599-1617`):
            // evaluate `ItemEventCheck` (`0x001ae1f0`) BEFORE closing Inventory.
            let can_use_here = state
                .campaign_orchestrator
                .as_ref()
                .is_some_and(|orch| orch.can_use_item_here(&state.sim_core, item_id));
            dispatch_use_key_or_puzzle_item(
                item_id,
                can_use_here,
                &mut state.campaign_pending_input,
                &mut state.ingame_menus.inventory,
            );
        }
        InventoryAction::CombinedItems {
            first_id,
            second_id,
            third_id,
            result_id,
        } => {
            // `SLUS_202.28` `combine_item_use` (`0x001d38d0`, `Item/otn_itemmain.c:1624-1656`):
            // evaluate `ItemEventCheck` (`0x001ae1f0`) for the combined pseudo-item BEFORE
            // closing Inventory.
            let has_campaign = state.campaign_orchestrator.is_some();
            let can_use_here = state
                .campaign_orchestrator
                .as_ref()
                .is_some_and(|orch| orch.can_use_item_here(&state.sim_core, result_id));
            dispatch_combined_items(
                first_id,
                second_id,
                third_id,
                result_id,
                has_campaign,
                can_use_here,
                &mut state.sim_core.scenario,
                &mut state.campaign_pending_input,
                &mut state.ingame_menus.inventory,
            );
        }
    }
}

/// Dispatches `InventoryAction::UseHealing` (`SLUS_202.28` `otn_itemmain.c:768-777`,
/// `sh2pc.exe` `ItemMedicineUse` `0x0049ecf5`): restores HP, records overheal ratio, and
/// refreshes inventory without emitting any non-retail text toast.
pub(crate) fn dispatch_use_healing(
    item_id: u8,
    scenario: &mut sh2_core::scenario::ScenarioState,
    inventory_screen: &mut sh2_ui::inventory::InventoryScreen,
) {
    let hp = scenario.health;
    let max_hp = scenario.max_health;
    if let Some(res) = scenario.inventory_mgr.use_healing_item(item_id, hp, max_hp) {
        scenario.ending_tracker.overheal_ratio_sum += res.overheal_fraction;
        scenario.health = res.new_hp;
        scenario.sync_legacy_views();
        inventory_screen.refresh_owned_items(&scenario.inventory_mgr);
    }
}

/// Dispatches `InventoryAction::ToggleFlashlight` (`SLUS_202.28` `otn_itemmain.c`: no text toast).
pub(crate) fn dispatch_toggle_flashlight(scenario: &mut sh2_core::scenario::ScenarioState) -> bool {
    scenario.toggle_flashlight()
}

/// Dispatches `InventoryAction::ToggleRadio` (`SLUS_202.28` `otn_itemmain.c`: no text toast).
pub(crate) fn dispatch_toggle_radio(scenario: &mut sh2_core::scenario::ScenarioState) -> bool {
    scenario.toggle_radio()
}

/// Dispatches `InventoryAction::UseKeyOrPuzzleItem` (`SLUS_202.28` `event_item_use` `0x001d3840`,
/// `otn_itemmain.c:1599-1617`): queues `item_id` on `campaign_pending_input.item_use_id` and begins
/// closing inventory ONLY when `ItemEventCheck` (`0x001ae1f0`) matched a stage trigger
/// (`can_use_here == true`); otherwise stays in Inventory and displays `item_msg_e.mes[0x10]`
/// (`"It looks like I can't use that here."`, `DAT_0116e620 = 1`).
pub(crate) fn dispatch_use_key_or_puzzle_item(
    item_id: u8,
    can_use_here: bool,
    pending_input: &mut sh2_core::campaign::CampaignTickInput,
    inventory_screen: &mut sh2_ui::inventory::InventoryScreen,
) {
    if can_use_here {
        pending_input.item_use_id = item_id;
        inventory_screen.fade_transition = InventoryFadeTransition::ClosingToGameplay;
    } else {
        inventory_screen.show_system_message(sh2_ui::inventory::ITEM_MSG_CANT_USE_HERE);
    }
}

/// Dispatches `InventoryAction::CombinedItems` (`SLUS_202.28` `combine_item_use` `0x001d38d0`,
/// `otn_itemmain.c:1624-1656`): checks `ItemEventCheck` (`can_use_here`) in campaign mode before
/// closing inventory, staying in Inventory with `item_msg_e.mes[0x10]` (`DAT_0116e620 = 1`) when
/// unmatched; in sandbox rooms without a campaign orchestrator, grants `result_id` directly.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch_combined_items(
    first_id: u8,
    second_id: u8,
    third_id: Option<u8>,
    result_id: u8,
    has_campaign: bool,
    can_use_here: bool,
    scenario: &mut sh2_core::scenario::ScenarioState,
    pending_input: &mut sh2_core::campaign::CampaignTickInput,
    inventory_screen: &mut sh2_ui::inventory::InventoryScreen,
) {
    let _ = (first_id, second_id, third_id);
    if has_campaign {
        if can_use_here {
            inventory_screen.active_combo_id = Some(result_id);
            pending_input.item_use_id = result_id;
            inventory_screen.fade_transition = InventoryFadeTransition::ClosingToGameplay;
        } else {
            inventory_screen.show_system_message(sh2_ui::inventory::ITEM_MSG_CANT_USE_HERE);
        }
    } else {
        inventory_screen.active_combo_id = Some(result_id);
        scenario.inventory_mgr.item_lose(result_id);
        scenario.inventory_mgr.give_raw(result_id, 1);
        scenario.sync_legacy_views();
        inventory_screen.refresh_owned_items(&scenario.inventory_mgr);
    }
}
