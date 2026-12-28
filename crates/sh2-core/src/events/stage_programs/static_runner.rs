//! Standard `event_sub.c` coroutine runner for [`StaticProgSpec`] entries across Stages 1–58.
//!
//! Executes binary-verified `sh2pc.exe` `ev_prog` patterns using the 1:1 `events/sub` state
//! machines (`EvSubItemGet` `0x004a23a0`, `EvSubItemGetAndAnim` `0x004a2440`, `EvSubItemUse0`
//! `0x004a33b0`, `EvSubPictureDisplay` `0x004a3600`, `EvSubMapGet` `0x004a3800`, `EvSubMessage`
//! `0x004a22d0`, `EvSubDramaDemo` `0x004a2110`).

use crate::cutaway::CutawayOverlayEngine;
use crate::events::engine::{EventEngineEffects, EventStepState};
use crate::events::sub::{
    ev_sub_item_get, ev_sub_item_get_and_anim, ev_sub_item_use0, EvSubItemGetAndAnimInput,
    EvSubItemUseParams, SE_ID_MAP_GET,
};
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::{PickupAnimContext, ProgTickOut, StaticProgSpec};

/// Retail PC `item_to_chara` sub-character lookup table (`sh2pc.exe` `0x0088fa58`, 86 `u16`
/// entries covering item IDs `0x00..=0x55`).
///
/// Indexed by `item_id` inside `EvSubItemGet` (`0x004a23a0`) and `EvSubItemGetAndAnim`
/// (`0x004a2440`) to locate and delete the corresponding 3D pickup sub-character via
/// `shCharacter_Manage_Delete` (`0x0053a700`).
pub const RETAIL_ITEM_TO_CHARA: [u16; 86] = [
    0x0000, 0x0700, 0x0701, 0x0733, 0x0702, 0x0703, 0x0743, 0x0724, // 0x00..=0x07
    0x073b, 0x0723, 0x0751, 0x0749, 0x0744, 0x0704, 0x0745, 0x050c, // 0x08..=0x0f
    0x0746, 0x074a, 0x0705, 0x0706, 0x070c, 0x070b, 0x0000, 0x070e, // 0x10..=0x17
    0x0000, 0x0000, 0x0722, 0x072f, 0x041f, 0x072c, 0x0732, 0x0731, // 0x18..=0x1f
    0x0730, 0x0000, 0x0729, 0x0707, 0x0728, 0x070a, 0x072a, 0x071b, // 0x20..=0x27
    0x0726, 0x073f, 0x0742, 0x073d, 0x0000, 0x073e, 0x0735, 0x0736, // 0x28..=0x2f
    0x0747, 0x072d, 0x071d, 0x071f, 0x071c, 0x0708, 0x0709, 0x072b, // 0x30..=0x37
    0x0712, 0x0711, 0x0710, 0x0738, 0x0737, 0x0739, 0x073a, 0x073c, // 0x38..=0x3f
    0x070d, 0x0714, 0x070f, 0x0719, 0x071a, 0x0718, 0x0720, 0x0734, // 0x40..=0x47
    0x0000, 0x0000, 0x0721, 0x0713, 0x0717, 0x071e, 0x074b, 0x074e, // 0x48..=0x4f
    0x074c, 0x074d, 0x074f, 0x0750, 0x0748, 0x0717, // 0x50..=0x55
];

/// Resolves the retail PC sub-character ID (`item_to_chara[item_id]` at `sh2pc.exe` `0x0088fa58`)
/// for `item_id`, or `0` if out of range / no world pickup model exists.
#[must_use]
pub const fn retail_item_to_chara(item_id: u8) -> i32 {
    let idx = item_id as usize;
    if idx < RETAIL_ITEM_TO_CHARA.len() {
        RETAIL_ITEM_TO_CHARA[idx] as i32
    } else {
        0
    }
}

/// Applies one-shot completion side effects (flags, conditional flags, flashlight switch, enemy
/// wake, demo/ending triggers, extra SEs) when a [`StaticProgSpec`] finishes.
fn apply_completion_side_effects(
    spec: &StaticProgSpec,
    flags: &mut EventFlags,
    out: &mut ProgTickOut,
) {
    for &se in spec.se_ids {
        out.sound_effects.push(se);
    }
    for &f in spec.flags_set {
        flags.set(usize::from(f), true);
    }
    for &f in spec.flags_clr {
        flags.set(usize::from(f), false);
    }
    if !spec.cond_flags_set.is_empty()
        && spec
            .cond_flags_all
            .iter()
            .all(|&f| flags.get(usize::from(f)))
    {
        for &f in spec.cond_flags_set {
            flags.set(usize::from(f), true);
        }
    }
    if let Some(on) = spec.enable_flashlight {
        out.enable_flashlight = Some(on);
    }
    if let Some(wake) = spec.enemy_wake_kind {
        out.enemy_wake_kind = Some(wake);
    }
    if let Some(demo_no) = spec.demo_no {
        out.requested_demo = Some(demo_no);
    }
    if let Some(ending_bit) = spec.ending_bit {
        out.triggered_ending = Some(ending_bit);
    }
    if let Some(allow) = spec.set_can_quicksave {
        out.set_can_quicksave = Some(allow);
    }
}

/// Forwards low-level [`EventEngineEffects`] from `events/sub` coroutines into [`ProgTickOut`].
fn forward_sub_effects(fx: EventEngineEffects, p: &mut ProgContext, out: &mut ProgTickOut) {
    if let Some(lock) = fx.player_lock_change {
        p.locked = lock;
    }
    if let Some(msg) = fx.stage_message {
        out.active_message_id = Some(i32::from(msg));
    }
    if fx.clear_message {
        out.active_message_id = None;
    }
    out.sound_effects.extend(fx.sound_effects);
    for ps in fx.positional_sounds {
        out.positional_sound_effects.push((ps.se_id as u32, ps.pos));
    }
    if let Some(anim) = fx.player_pickup_anim {
        out.player_pickup_anim = Some(anim);
    }
    if let Some(sig) = fx.player_anim_signal {
        out.player_anim_signal = Some(sig);
    }
    if let Some((chr_id, _)) = fx.deleted_item_model {
        out.deleted_item_model = Some(chr_id);
    }
}

/// Looks up the live world Y coordinate (in PS2 mm, `+Y` down) of a stage pickup sub-character
/// (`shCharacterGetSubCharacter(item_to_chara[item_id])` in `SLUS_202.28` `EvSubItemGetAndAnim`
/// `0x001ac470` / `sh2pc.exe` `FUN_004a2440`) from `Stage_Data::mdl_list`.
///
/// Prefers an entry currently visible under `flags` (`model_list_entry_visible`), falling back
/// to the first matching `kind == item_chara_id` entry if visibility flags already toggled on
/// dismiss, or `None` when `item_chara_id == 0` or the stage has no matching sub-character.
pub(crate) fn lookup_stage_item_y(
    stage: u8,
    item_chara_id: i32,
    flags: &EventFlags,
) -> Option<f32> {
    if item_chara_id == 0 {
        return None;
    }
    let entries = crate::campaign::stage_props::stage_model_list(u16::from(stage));
    let mut fallback_y: Option<f32> = None;
    for entry in entries {
        if i32::from(entry.kind as u16) == item_chara_id {
            if crate::campaign::stage_props::model_list_entry_visible(entry, flags) {
                return Some(entry.pos[1]);
            }
            if fallback_y.is_none() {
                fallback_y = Some(entry.pos[1]);
            }
        }
    }
    fallback_y
}

/// Runs one frame of `EvSubItemGetAndAnim` (`SLUS_202.28` `0x001ac470`, `sh2pc.exe` `0x004a2440`)
/// using live [`PickupAnimContext`] and stage `Model_List` Y coordinates, returning `true` once
/// the full crouch/stand pickup sequence (`0 -> 9 -> 10 -> 3 -> 8 -> 11` or `0 -> 10 -> 3 -> 11`)
/// completes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_item_get_and_anim(
    p: &mut ProgContext,
    item_id: u8,
    msg_id: u16,
    dismissed: bool,
    pickup_anim_ctx: PickupAnimContext,
    flags: &EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) -> bool {
    let item_chara_id = retail_item_to_chara(item_id);
    let item_y = lookup_stage_item_y(p.stage, item_chara_id, flags);
    let mut state = EventStepState {
        ev_s_step: p.sub,
        ev_prog_flag_set: p.flag_set,
        ..EventStepState::new()
    };
    let mut fx = EventEngineEffects::default();
    let input = EvSubItemGetAndAnimInput {
        item_id,
        msg_id,
        item_chara_id,
        player_y: pickup_anim_ctx.player_y,
        item_y,
        anim_success_frame: pickup_anim_ctx.anim_success_frame,
        anim_ended: pickup_anim_ctx.anim_ended,
        message_dismissed: dismissed,
    };
    let mut done = ev_sub_item_get_and_anim(&input, &mut state, inventory, &mut fx);
    // Headless unit tests (`!live_sim`) advance immediately through step 9 when `anim_success_frame`
    // is pre-satisfied; live gameplay strictly waits for `SimulationCore` frame 9 (`0x002838c0`).
    if !done && !pickup_anim_ctx.live_sim && state.ev_s_step == 9 && input.anim_success_frame {
        done = ev_sub_item_get_and_anim(&input, &mut state, inventory, &mut fx);
    }
    // Step `0 -> 10` (standing) or `9 -> 10` (crouch reached frame 9) immediately displays the
    // message + plays `SE_ID_ITEM_GET` (`0x2b21`) on the same tick.
    if !done && state.ev_s_step == 10 {
        done = ev_sub_item_get_and_anim(&input, &mut state, inventory, &mut fx);
    }
    // Headless unit tests (`!live_sim`) also advance `8 -> 11` cleanly when `anim_ended` is true,
    // leaving step `0xb` to complete on the next tick just like `EvSubItemGetAndAnim` (`0x001ac470`).
    if !done && !pickup_anim_ctx.live_sim && state.ev_s_step == 8 && input.anim_ended {
        done = ev_sub_item_get_and_anim(&input, &mut state, inventory, &mut fx);
    }
    p.sub = state.ev_s_step;
    p.flag_set = state.ev_prog_flag_set;
    forward_sub_effects(fx, p, out);
    done
}

/// Executes a [`StaticProgSpec`] coroutine for one frame using Team Silent's standard
/// `event_sub.c` step flows (`SLUS_202.28` `0x001abf50..0x001accc0`, `sh2pc.exe`
/// `0x004a22d0..0x004a3800`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_static_prog_spec(
    spec: &StaticProgSpec,
    p: &mut ProgContext,
    down: u32,
    pickup_anim_ctx: PickupAnimContext,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    if spec.clears_flag_set {
        p.flag_set = false;
    }
    let dismissed = (down & (PROG_KEY_A | PROG_KEY_B)) != 0;

    // 1. `EvSubItemGet` (`0x004a23a0`) / `EvSubItemGetAndAnim` (`0x004a2440`).
    if let Some(ig) = spec.item_get {
        let msg_id = spec.msg_id.unwrap_or(0).max(0) as u16;
        let done = if ig.and_anim {
            tick_item_get_and_anim(
                p,
                ig.item_id,
                msg_id,
                dismissed,
                pickup_anim_ctx,
                flags,
                inventory,
                out,
            )
        } else {
            let item_chara_id = retail_item_to_chara(ig.item_id);
            let mut state = EventStepState {
                ev_s_step: p.sub,
                ev_prog_flag_set: p.flag_set,
                ..EventStepState::new()
            };
            let mut fx = EventEngineEffects::default();
            let d = ev_sub_item_get(
                ig.item_id,
                item_chara_id,
                msg_id,
                dismissed,
                &mut state,
                inventory,
                &mut fx,
            );
            p.sub = state.ev_s_step;
            p.flag_set = state.ev_prog_flag_set;
            forward_sub_effects(fx, p, out);
            d
        };
        if done {
            apply_completion_side_effects(spec, flags, out);
            p.locked = false;
            out.finished = true;
        } else {
            if ig.and_anim || spec.locks_player {
                p.locked = true;
            }
            out.finished = false;
        }
        return;
    }

    // 2. `EvSubItemUse0` (`0x004a33b0`) with retail PC Prison Tablet delayed-SFX timing (`0x3b..=0x3d`).
    if let Some(iu) = spec.item_use {
        let msg_id = spec.msg_id.unwrap_or(0).max(0) as u16;
        let params = EvSubItemUseParams {
            item_id: iu.item_id,
            msg_id,
            se_id: iu.se_id,
            se_pos: None,
            lock_player: iu.lock_player,
            retail_ids: true,
        };
        let mut state = EventStepState {
            ev_s_step: p.sub,
            ev_prog_flag_set: p.flag_set,
            ..EventStepState::new()
        };
        let mut fx = EventEngineEffects::default();
        let done = ev_sub_item_use0(&params, dismissed, &mut state, inventory, &mut fx);
        p.sub = state.ev_s_step;
        p.flag_set = state.ev_prog_flag_set;
        forward_sub_effects(fx, p, out);
        if done {
            apply_completion_side_effects(spec, flags, out);
            p.locked = false;
            out.finished = true;
        } else {
            out.finished = false;
        }
        return;
    }

    // 3. `EvSubPictureDisplay` (`0x004a3600`) / `EvSubMapGet` (`0x004a3800`).
    if let Some(pic) = spec.cutaway_pic {
        match p.step {
            0 => {
                p.locked = true;
                overlay.set_picture(Some(pic), flags);
                p.step = 1;
                out.finished = false;
            }
            1 => {
                if dismissed {
                    if spec.is_map_get {
                        out.sound_effects.push(SE_ID_MAP_GET);
                    }
                    if let Some(msg_id) = spec.msg_id {
                        out.active_message_id = Some(msg_id);
                        p.step = 2;
                        out.finished = false;
                    } else {
                        overlay.set_picture(None, flags);
                        apply_completion_side_effects(spec, flags, out);
                        p.locked = false;
                        out.finished = true;
                    }
                } else {
                    out.finished = false;
                }
            }
            2 => {
                if dismissed {
                    out.active_message_id = None;
                    overlay.set_picture(None, flags);
                    apply_completion_side_effects(spec, flags, out);
                    p.locked = false;
                    out.finished = true;
                } else {
                    out.finished = false;
                }
            }
            _ => {
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
            }
        }
        return;
    }

    // 4. Standard `EvSubMessage` / `EvSubDemo` / flag-only program.
    match p.step {
        0 => {
            if spec.locks_player || spec.msg_id.is_some() || spec.demo_no.is_some() {
                p.locked = true;
            }
            apply_completion_side_effects(spec, flags, out);
            if let Some(msg_id) = spec.msg_id {
                out.active_message_id = Some(msg_id);
                p.step = 1;
                out.finished = false;
            } else {
                p.locked = false;
                out.finished = true;
            }
        }
        1 => {
            if dismissed {
                out.active_message_id = None;
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
    }
}
