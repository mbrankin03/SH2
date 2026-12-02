//! Action dispatch & lazy retail asset loaders for [`super::InGameMenuState`].

use winit::keyboard::KeyCode;

use crate::ingame_menus::{open_map_direct, open_memo_reader};
use crate::menu_events::{emit_menu_sound, sync_audio_config};
use crate::state::AppState;
use sh2_assets::formats::mes::parse_mes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::combat::{CombatController, WeaponGrip};
use sh2_ui::inventory::{InventoryAction, InventoryFadeTransition, InventoryPlayerSnapshot};
use sh2_ui::map::{map_spec, CHIZU_CURSOR_TEX_PATH};
use sh2_ui::memo::{memo_command_check, DEFAULT_MEMO_BACKDROP_TEX};
use sh2_ui::menu::MenuSoundCue;
use sh2_ui::options::{OptionsMenu, OptionsSoundCue};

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
            if bank.play_se_id(eng, OPTION_VOLUME_SE_ID, 1.0).is_ok() {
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
            let draft = state.menu_ctrl.options_menu.draft_config.clone();
            sync_audio_config(state, &draft);
            if cue == OptionsSoundCue::ValueChange {
                play_options_volume_or_cursor_sfx(state);
                return;
            }
            MenuSoundCue::None
        }
        KeyCode::KeyD | KeyCode::ArrowRight => {
            let cue = state.menu_ctrl.options_menu.adjust_value(1);
            let draft = state.menu_ctrl.options_menu.draft_config.clone();
            sync_audio_config(state, &draft);
            if cue == OptionsSoundCue::ValueChange {
                play_options_volume_or_cursor_sfx(state);
                return;
            }
            MenuSoundCue::None
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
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
            let (saved, cue) = state.menu_ctrl.options_menu.commit_changes();
            state.menu_ctrl.config_applied_pending = Some(saved.clone());
            sync_audio_config(state, &saved);
            let _ = saved.save_to_file(&state.menu_ctrl.config_path);
            state.menu_ctrl.refresh_save_dir(&saved);
            if cue == OptionsSoundCue::ConfirmSave {
                MenuSoundCue::Confirm
            } else {
                MenuSoundCue::None
            }
        }
        KeyCode::Escape | KeyCode::Backspace => {
            if state.menu_ctrl.options_menu.exit_to_root() {
                return emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
            }
            // `otn_option.c:2056` (`fade_out`): fade Options to black over `1.0` s before
            // discarding unsaved changes and re-opening Inventory.
            state.ingame_menus.options_closing_to_inventory = true;
            MenuSoundCue::Cancel
        }
        _ => MenuSoundCue::None,
    };
    emit_menu_sound(state, sound, "Inventory Options");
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
            let fresh_devices = sh2_audio::AudioEngine::enumerate_output_devices();
            state.menu_ctrl.options_menu = OptionsMenu::new_with_audio_packs(
                state.menu_ctrl.options_menu.original_config.clone(),
                state.menu_ctrl.audio_pack_status,
            );
            state
                .menu_ctrl
                .options_menu
                .set_audio_devices(fresh_devices);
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
            dispatch_use_key_or_puzzle_item(
                item_id,
                state.campaign_orchestrator.is_some(),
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
            dispatch_combined_items(
                first_id,
                second_id,
                third_id,
                result_id,
                state.campaign_orchestrator.is_some(),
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
/// closing inventory when a campaign orchestrator is active; otherwise displays the authentic
/// `"It looks like I can't use that here."` message (`ITEM_SYSTEM_MESSAGES[16]`).
pub(crate) fn dispatch_use_key_or_puzzle_item(
    item_id: u8,
    has_campaign: bool,
    pending_input: &mut sh2_core::campaign::CampaignTickInput,
    inventory_screen: &mut sh2_ui::inventory::InventoryScreen,
) {
    if has_campaign {
        pending_input.item_use_id = item_id;
        inventory_screen.fade_transition = InventoryFadeTransition::ClosingToGameplay;
    } else {
        inventory_screen.show_toast(sh2_core::inventory::ITEM_SYSTEM_MESSAGES[16]);
    }
}

/// Dispatches `InventoryAction::CombinedItems` (`SLUS_202.28` `combine_item_use` `0x001d38d0`,
/// `otn_itemmain.c:1624-1656`): records `active_combo_id` directly without checking `has_item` on
/// unadded pseudo-items (`86..=96`), queuing `result_id` for campaign event evaluation when in a
/// campaign, or consuming constituent parts and granting `result_id` directly in sandbox rooms.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch_combined_items(
    first_id: u8,
    second_id: u8,
    third_id: Option<u8>,
    result_id: u8,
    has_campaign: bool,
    scenario: &mut sh2_core::scenario::ScenarioState,
    pending_input: &mut sh2_core::campaign::CampaignTickInput,
    inventory_screen: &mut sh2_ui::inventory::InventoryScreen,
) {
    let _ = (first_id, second_id, third_id);
    inventory_screen.active_combo_id = Some(result_id);
    if has_campaign {
        pending_input.item_use_id = result_id;
        inventory_screen.fade_transition = InventoryFadeTransition::ClosingToGameplay;
    } else {
        scenario.inventory_mgr.item_lose(result_id);
        scenario.inventory_mgr.give_raw(result_id, 1);
        scenario.sync_legacy_views();
        inventory_screen.refresh_owned_items(&scenario.inventory_mgr);
    }
}

fn mod_aware_loader(state: &AppState) -> TextureLoader {
    let resolver = AssetPathResolver::resolve();
    TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref())
        .with_mod_vfs(std::sync::Arc::clone(&state.menu_ctrl.mod_vfs))
}

fn quality_flags(state: &AppState) -> (bool, bool) {
    let q = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality;
    (
        q != sh2_core::config::WorldTextureQuality::OriginalPs2,
        q.uses_4k_albedo(),
    )
}

pub(crate) fn ensure_map_sheet_loaded(state: &mut AppState, map_id: u8) {
    let Some(spec) = map_spec(map_id) else {
        return;
    };
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);

    if !state
        .ingame_menus
        .cached_map_sheet
        .as_ref()
        .is_some_and(|(id, _, _, _)| *id == map_id)
    {
        if let Ok(tex) = loader.load_texture_for_quality(spec.base_tex_path, prefer_sh2ee, apply_4k)
        {
            state.ingame_menus.cached_map_sheet = Some((map_id, tex.width, tex.height, tex.rgba));
        }
    }
    if !state
        .ingame_menus
        .cached_map_marks
        .as_ref()
        .is_some_and(|(id, _, _, _)| *id == map_id)
    {
        if let Ok(tex) = loader.load_texture_for_quality(spec.mark_tex_path, prefer_sh2ee, apply_4k)
        {
            state.ingame_menus.cached_map_marks = Some((map_id, tex.width, tex.height, tex.rgba));
        }
    }
    if state.ingame_menus.cached_map_cursor.is_none() {
        if let Ok(tex) =
            loader.load_texture_for_quality(CHIZU_CURSOR_TEX_PATH, prefer_sh2ee, apply_4k)
        {
            state.ingame_menus.cached_map_cursor = Some((tex.width, tex.height, tex.rgba));
        }
    }
}

pub(crate) fn ensure_memo_assets_loaded(
    state: &mut AppState,
    backdrop_path: &'static str,
    layer_path: Option<&'static str>,
) {
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let resolver = AssetPathResolver::resolve();
    if !state.ingame_menus.memo_mes_loaded {
        state.ingame_menus.memo_mes_loaded = true;
        let candidates = [
            resolver.data_dir.join("etc/message/memo_x_msg_e.mes"),
            resolver.data_dir.join("etc/message/memo_msg_e.mes"),
        ];
        for path in candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(table) = parse_mes(&bytes) {
                    state.ingame_menus.memo_messages = Some(table);
                    break;
                }
            }
        }
    }
    let loader = mod_aware_loader(state);
    if !state
        .ingame_menus
        .cached_memo_backdrop
        .as_ref()
        .is_some_and(|(p, _, _, _)| *p == backdrop_path)
    {
        if let Ok(tex) = loader
            .load_texture_for_quality(backdrop_path, prefer_sh2ee, apply_4k)
            .or_else(|_| {
                loader.load_texture_for_quality(DEFAULT_MEMO_BACKDROP_TEX, prefer_sh2ee, apply_4k)
            })
        {
            state.ingame_menus.cached_memo_backdrop =
                Some((backdrop_path, tex.width, tex.height, tex.rgba));
        }
    }
    match layer_path {
        Some(lp) => {
            if !state
                .ingame_menus
                .cached_memo_layer
                .as_ref()
                .is_some_and(|(p, _, _, _)| *p == lp)
            {
                if let Ok(tex) = loader.load_texture_for_quality(lp, prefer_sh2ee, apply_4k) {
                    state.ingame_menus.cached_memo_layer =
                        Some((lp, tex.width, tex.height, tex.rgba));
                }
            }
        }
        None => {
            state.ingame_menus.cached_memo_layer = None;
        }
    }
}

/// Lazily loads `pic/etc/itemmenu2.tex` (honoring active `WorldTextureQuality`)
/// for the 1:1 PS2 `TgsItemPitureDraw` item carousel.
pub(crate) fn ensure_item_atlas_loaded(state: &mut AppState) {
    if state.ingame_menus.item_atlas_loaded {
        return;
    }
    state.ingame_menus.item_atlas_loaded = true;
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) =
        loader.load_texture_for_quality("pic/etc/itemmenu2.tex", prefer_sh2ee, apply_4k)
    {
        tracing::info!(
            "Loaded authentic itemmenu2.tex sprite atlas ({}x{}).",
            tex.width,
            tex.height
        );
        state.ingame_menus.cached_item_atlas = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads the close-up 2D inspection still (`meta.inspect_texture_path`, or retail PC
/// `data/pic/item/x_coin*_ura.tex` back-side texture when `coin_side == 1` per `sh2pc_00460000.c:4874-4876`).
pub(crate) fn ensure_examine_tex_loaded(state: &mut AppState, item_id: u8, coin_side: u8) {
    if state
        .ingame_menus
        .cached_examine_tex
        .as_ref()
        .is_some_and(|(id, side, _, _, _)| *id == item_id && *side == coin_side)
    {
        return;
    }
    let back_coin_path = if coin_side == 1 {
        match item_id {
            0x32 => Some("pic/item/x_coinsnake_ura.tex"),
            0x33 => Some("pic/item/x_coinelder_ura.tex"),
            0x34 => Some("pic/item/x_coinprisoner_ura.tex"),
            _ => None,
        }
    } else {
        None
    };
    let Some(tex_path) = back_coin_path
        .or_else(|| sh2_core::item_metadata(item_id).and_then(|m| m.inspect_texture_path))
    else {
        return;
    };
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(cut) = loader.load_cutaway_texture_for_quality(tex_path, prefer_sh2ee, apply_4k) {
        state.ingame_menus.cached_examine_tex = Some((
            item_id,
            coin_side,
            cut.texture.width,
            cut.texture.height,
            cut.texture.rgba,
        ));
    }
}

/// Lazily loads `pic/etc/gameover1.tex` for `GameoverMain` (`0x001c4c70` / `0x00497ad0`).
pub(crate) fn ensure_gameover_tex_loaded(state: &mut AppState) {
    if state.ingame_menus.gameover_tex_loaded {
        return;
    }
    state.ingame_menus.gameover_tex_loaded = true;
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) =
        loader.load_texture_for_quality(sh2_ui::GAMEOVER_TEX_PATH, prefer_sh2ee, apply_4k)
    {
        state.ingame_menus.cached_gameover_tex = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads `pic/etc/RedCrossIcon.png` (`sh2pc.exe` `0x004f6380`).
pub(crate) fn ensure_red_cross_tex_loaded(state: &mut AppState) {
    if state.ingame_menus.red_cross_tex_loaded {
        return;
    }
    state.ingame_menus.red_cross_tex_loaded = true;
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) =
        loader.load_texture_for_quality(sh2_ui::RED_CROSS_ICON_PATH, prefer_sh2ee, apply_4k)
    {
        state.ingame_menus.cached_red_cross_tex = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads `menu/mc/savebg.tbn2` (Main) or `menu/mc/savebg2.tbn2` (Born from a Wish, `0x0044b3e0`).
pub(crate) fn ensure_savebg_loaded(
    state: &mut AppState,
    scenario: sh2_core::scenario::ScenarioKind,
) {
    if state.ingame_menus.savebg_tex_loaded == Some(scenario) {
        return;
    }
    state.ingame_menus.savebg_tex_loaded = Some(scenario);
    let path = match scenario {
        sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven => sh2_ui::SAVEBG_TBN2_PATH,
        sh2_core::scenario::ScenarioKind::BornFromAWish => sh2_ui::SAVEBG2_TBN2_PATH,
    };
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) = loader.load_texture_for_quality(path, prefer_sh2ee, apply_4k) {
        state.ingame_menus.cached_savebg_tex = Some((tex.width, tex.height, tex.rgba));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::campaign::CampaignTickInput;
    use sh2_core::scenario::{ScenarioKind, ScenarioState};
    use sh2_ui::inventory::InventoryScreen;

    #[test]
    fn test_sh2_166_use_key_and_combined_items_dispatch() {
        let mut pending = CampaignTickInput::default();
        let mut inv_screen = InventoryScreen::new();
        inv_screen.is_open = true;

        // Outside campaign: authentic PS2 toast, no item_use_id queued
        dispatch_use_key_or_puzzle_item(35, false, &mut pending, &mut inv_screen);
        assert_eq!(pending.item_use_id, 0);
        assert_eq!(
            inv_screen.status_toast.as_deref(),
            Some("It looks like I can't use that here.")
        );

        // Inside campaign: queues item_use_id and starts ClosingToGameplay fade
        dispatch_use_key_or_puzzle_item(35, true, &mut pending, &mut inv_screen);
        assert_eq!(pending.item_use_id, 35);
        assert_eq!(
            inv_screen.fade_transition,
            InventoryFadeTransition::ClosingToGameplay
        );

        // CombinedItems (3-item Toluca Prison Hatch: 64 + 62 + 63 -> 96) in campaign mode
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
            &mut scenario,
            &mut pending,
            &mut inv_screen,
        );
        assert_eq!(inv_screen.status_toast, None);
    }
}
