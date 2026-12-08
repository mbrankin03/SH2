//! Message (`EventExecMessage`), item pickup (`EventExecItem`), save point (`EventExecSave`),
//! and common fail message (`EventExecChizuFail` / `EventExecItemUseFail`) handlers
//! (`SLUS_202.28` `src/Event/event.c`).

use crate::inventory::InventoryManager;
use crate::types::{EventListEntry, ItemListEntry, ITEM_KIND_TABLE};

use super::super::triggers::event_exec_sub_flag_set;
use super::super::EventFlags;
use super::{EventEngineEffects, EventStepState, PlayerAnimSignal};

/// Executes one frame of `EventExecMessage` (`SLUS_202.28` `0x001a9cc0`, `sh2pc.exe` `FUN_0048bb90`
/// `0x0048bb90`).
///
/// On `ev_e_step == 0`, emits the stage message (`fontMessageNum` `0x001b9ba0` / `FUN_00480800`),
/// applies `result_flag` and `EventExecSubFlagSet` (`0x001a9a90`), locks player control
/// (`SCNowPlayableEventSwitch(_sh2jms, 1)`), advances `ev_e_step = 2`, and returns `false`
/// (matching PS2/PC where `fontMessage` `0x001b9bd0` -> `fontNextMessage` `0x001b9cb0` leaves
/// `fontGetStatus()` `0x001b9e30` / `FUN_0047ed70` at `-1` on the trigger frame).
///
/// On subsequent frames (`ev_e_step != 0`), returns `true` once `message_dismissed`
/// (`fontGetStatus() == -2`) or `state.ev_cancel` is set, clearing the message (`fontClear`)
/// and unlocking player control (`SCNowPlayableEventSwitch(_sh2jms, 0)`).
pub fn event_exec_message(
    entry: &EventListEntry,
    state: &mut EventStepState,
    flags: &mut EventFlags,
    message_dismissed: bool,
    effects: &mut EventEngineEffects,
) -> bool {
    if state.ev_e_step == 0 {
        effects.stage_message = Some(entry.message_or_save_id() as u16);
        let result_flag = entry.result_flag() as usize;
        if result_flag != 0 {
            flags.set(result_flag, true);
        }
        event_exec_sub_flag_set(entry, flags);
        effects.player_lock_change = Some(true);
        state.set_e_step(2);
        return false;
    }

    if message_dismissed || state.ev_cancel {
        effects.clear_message = true;
        effects.player_lock_change = Some(false);
        true
    } else {
        false
    }
}

/// Executes one frame of `EventExecItem` (`SLUS_202.28` `0x001aa260`) for a stage `Item_List` pickup.
#[allow(clippy::too_many_arguments)]
pub fn event_exec_item(
    item: &ItemListEntry,
    player_y: f32,
    anim_success_frame: bool,
    anim_ended: bool,
    message_dismissed: bool,
    state: &mut EventStepState,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    effects: &mut EventEngineEffects,
) -> bool {
    let item_y = item.pos_y_mm();
    let is_crouch_pickup = (player_y - item_y) < 100.0;

    match state.ev_e_step {
        0 => {
            effects.player_lock_change = Some(true);
            if is_crouch_pickup {
                effects.player_pickup_anim = Some(0x4e21);
                state.set_e_step(4);
            } else {
                effects.player_pickup_anim = Some(0x0065);
                state.set_e_step(1);
            }
            false
        }
        4 => {
            if state.ev_cancel {
                state.set_e_step(6);
            } else if anim_success_frame {
                // `shCharacterAnimePause(_sh2jms)` at `0x001aa260` (case 4)
                effects.player_anim_signal = Some(PlayerAnimSignal::Pause);
                state.set_e_step(1);
            }
            false
        }
        1 => {
            // `SLUS_202.28` `0x001aa390` / `sh2pc.exe` `0x0048bfba`: index directly by `uVar3 >> 0x1d`.
            let kind_idx = (item.item_kind_index() as usize).min(ITEM_KIND_TABLE.len() - 1);
            let kind = ITEM_KIND_TABLE[kind_idx];
            let base_flag = item.flag_id() as usize;
            flags.set(base_flag + 1, true);
            if kind.item_id > 0 {
                inventory.item_get_now(kind.item_id as u8);
            }
            effects.common_message = Some(kind.msg_id);
            state.set_e_step(2);
            false
        }
        2 => {
            if message_dismissed || state.ev_cancel {
                effects.clear_message = true;
                effects.sound_effects.push(0x2b21);
                let kind_idx = (item.item_kind_index() as usize).min(ITEM_KIND_TABLE.len() - 1);
                let kind = ITEM_KIND_TABLE[kind_idx];
                effects.deleted_item_model = Some((kind.chr_id, item.flag_id()));
                if is_crouch_pickup {
                    // `shCharacterAnimeRestart()` at `0x001aa260` (case 2)
                    effects.player_anim_signal = Some(PlayerAnimSignal::Restart);
                    state.set_e_step(5);
                } else {
                    state.set_e_step(6);
                }
            }
            false
        }
        5 => {
            if anim_ended || state.ev_cancel {
                state.set_e_step(6);
            }
            false
        }
        6 => {
            effects.player_lock_change = Some(false);
            true
        }
        _ => true,
    }
}

/// Executes one frame of `EventExecSave` (`SLUS_202.28` `0x001aab10`).
///
/// Checks `flag(5)` (`0x01126430` bit 5): on the player's first save interaction, displays
/// common message `8` before setting `flag(5)` and transitioning to the save screen (`step 7`).
pub fn event_exec_save(
    entry: &EventListEntry,
    state: &mut EventStepState,
    flags: &mut EventFlags,
    message_dismissed: bool,
    effects: &mut EventEngineEffects,
) -> bool {
    match state.ev_e_step {
        0 => {
            effects.player_lock_change = Some(true);
            if flags.get(5) {
                state.set_e_step(7);
            } else {
                effects.common_message = Some(8);
                state.set_e_step(1);
            }
            false
        }
        1 => {
            if message_dismissed || state.ev_cancel {
                effects.clear_message = true;
                if state.ev_cancel {
                    state.set_e_step(6);
                } else {
                    flags.set(5, true);
                    state.set_e_step(7);
                }
            }
            false
        }
        7 => {
            effects.fade_command = Some(11);
            effects.save_point_name_id = Some(entry.message_or_save_id());
            effects.sound_effects.push(0x2743);
            state.set_e_step(6);
            false
        }
        6 => {
            effects.fade_command = Some(4);
            effects.player_lock_change = Some(false);
            true
        }
        _ => false,
    }
}

/// Executes one frame of `EventExecChizuFail` (`SLUS_202.28` `0x001aae40`, `sh2pc.exe`
/// `FUN_0048c420` `0x0048c420`, `common_msg_e.mes[2]`) or PC switch-fail (`sh2pc.exe`
/// `FUN_0048c4a0` `0x0048c4a0`, `common_msg_e.mes[0x0f]`).
///
/// Returns `false` on the initial trigger frame (`ev_e_step == 0`) because `fontMessageNum`
/// (`0x001b9ba0`) leaves `fontGetStatus()` (`0x001b9e30` / `FUN_0047ed70`) at `-1` until a
/// subsequent frame dismisses the message.
pub fn event_exec_common_fail_message(
    common_msg_id: u16,
    state: &mut EventStepState,
    message_dismissed: bool,
    effects: &mut EventEngineEffects,
) -> bool {
    if state.ev_e_step == 0 {
        effects.common_message = Some(common_msg_id);
        effects.player_lock_change = Some(true);
        state.set_e_step(2);
        return false;
    }

    if message_dismissed || state.ev_cancel {
        effects.clear_message = true;
        effects.player_lock_change = Some(false);
        true
    } else {
        false
    }
}
