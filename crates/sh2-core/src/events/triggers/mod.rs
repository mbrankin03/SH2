//! Spatial Event Trigger Volumes, Look/Touch Geometry Evaluators, and `EventCheck` Selection
//! (`SLUS_202.28` `src/Event/event.c` at `0x001a7ed0..0x001a9be0`, `sh2pc.exe` `0x0048e070`).

pub mod look_raycast;
pub mod shapes;

pub use look_raycast::{
    event_check_look, event_check_look_line, event_check_look_point, item_check_look_point,
    EVENT_LOOK_BACK_OFFSET_MM, EVENT_LOOK_HALF_ANGLE_RAD, EVENT_LOOK_RADIUS_MM,
    EVENT_LOOK_RADIUS_SQ_MM2, ITEM_LOOK_MAX_DY_MM, ITEM_LOOK_MIN_DY_MM,
};
pub use shapes::{
    decode_ev_pos_shape, event_check_in, event_position_set, event_result_move_position,
    player_height_matches_event_y, EvPosShape,
};

use crate::config::ActionDifficulty;
use crate::inventory::InventoryManager;
use crate::lighting::{sh2gfw_check_chara_dark_or_bright, DrawEnvData};
use crate::types::{
    EventListEntry, EventResultKind, EventShapeKind, EventTriggerKind, ItemListEntry,
};

use super::EventFlags;

/// Index offset in `ev_active` (`SLUS_202.28` `0x001a7ed0` / `sh2pc.exe` `0x0048e525`)
/// distinguishing `Item_List` pickups (`>= 0x400`) from `Event_List` entries (`0..0x400`).
pub const EVENT_ITEM_INDEX_BASE: usize = 0x400;

/// Sentinel Y threshold (`45000.0`, `0x472fc800`): any `ev_pos` with `y >= 45000.0`
/// ignores the vertical floor height window check (`EventCheckLook` `0x001a8780`, `EventCheckIn` `0x001a8d70`).
pub const EVENT_IGNORE_HEIGHT_Y: f32 = 45_000.0;

/// Applies the secondary flag toggle side effects of `EventExecSubFlagSet`
/// (`SLUS_202.28` `0x001a9a90`).
///
/// When `toggle_on_exec` (selector `2` / `5`) is set, `EventExecSubFlagSet` sets the flag if its
/// required condition was CLEAR (`selector 1 / 4 == 0`), or clears it if its required condition
/// was SET (`selector 1 / 4 == 1`).
pub fn event_exec_sub_flag_set(entry: &EventListEntry, flags: &mut EventFlags) {
    let f0 = entry.flag_0() as usize;
    if f0 != 0 && entry.flag_0_toggle_on_exec() {
        flags.set(f0, !entry.flag_0_expected_set());
    }
    let f1 = entry.flag_1() as usize;
    if f1 != 0 && entry.flag_1_toggle_on_exec() {
        flags.set(f1, !entry.flag_1_expected_set());
    }
}

/// Evaluates whether the two flag conditions (`flag_0` and `flag_1`) on `entry` are satisfied
/// (`EventCheck` at `SLUS_202.28` `0x001a7ed0` / `sh2pc.exe` `0x0048e070`).
///
/// Bit 31 (`flag_0_expected_set`) and Bit 15 (`flag_1_expected_set`) encode the required boolean
/// state: `false` (`0`) requires the flag to be CLEAR (`!flag`), `true` (`1`) requires it SET.
pub fn check_event_flag_conditions(entry: &EventListEntry, flags: &EventFlags) -> bool {
    let f0 = entry.flag_0() as usize;
    let f1 = entry.flag_1() as usize;
    (f0 == 0 || flags.get(f0) == entry.flag_0_expected_set())
        && (f1 == 0 || flags.get(f1) == entry.flag_1_expected_set())
}

/// Evaluates `EventItemConditionCheck` (`SLUS_202.28` `0x001ab1a0`, `Event/event.c:1804-1834`;
/// `sh2pc.exe` `FUN_0048c670` `0x0048c670`, `sh2pc_00480000.c:7594-7650`) for a stage `Item_List`
/// entry.
///
/// Exact difficulty rejection rules (`DAT_0122b384` / `DAT_01dbbff4`):
/// - `0` (`Beginner`): matches none of the rejection branches -> rejects zero `cond_diff` values.
/// - `1` (`Easy`): rejects `{2, 3, 6}`.
/// - `2` (`Normal`): rejects `{1, 3, 5}`.
/// - `3` (`Hard`): rejects `{1, 2, 4}`.
pub fn event_item_condition_check(
    item: &ItemListEntry,
    action_difficulty: ActionDifficulty,
    flags: &EventFlags,
) -> bool {
    let cond_diff = item.difficulty_condition();
    let diff_blocked = match action_difficulty {
        ActionDifficulty::Beginner => false,
        ActionDifficulty::Easy => matches!(cond_diff, 2 | 3 | 6),
        ActionDifficulty::Normal => matches!(cond_diff, 1 | 3 | 5),
        ActionDifficulty::Hard => matches!(cond_diff, 1 | 2 | 4),
    };
    if diff_blocked {
        return false;
    }

    match item.extra_condition() {
        1 => flags.get(219),
        2 => flags.get(108),
        3 => flags.get(208),
        _ => true,
    }
}

/// Per-frame input context for `EventCheck` (`SLUS_202.28` `0x001a7ed0`, `sh2pc.exe` `0x0048e070`).
#[derive(Debug, Clone, Copy)]
pub struct EventEvalInput {
    /// Player world position `[x, y, z]` in PS2 millimeters (`_sh2jms + 0x20..0x28`).
    pub player_pos: [f32; 3],
    /// Player yaw rotation in radians (`_sh2jms + 0x34`).
    pub player_rot_y: f32,
    /// `true` if the Action/Search button (`PlayerEventButtonCheck(0)`) was pressed this frame.
    pub action_pressed: bool,
    /// Currently used inventory item ID (`param_2 != 0` when using an item from the menu).
    pub used_item_id: Option<u8>,
    /// `true` when in a dark / night area (`sh2gfw_Get_NightOrDay() != 0`, `SLUS_202.28` `0x001a80a8`).
    pub is_dark_room: bool,
    /// `true` when James's flashlight is on (`LightSpotOnOffCheck() != 0`, `SLUS_202.28` `0x001aad70`).
    pub flashlight_on: bool,
    /// Active room [`DrawEnvData`] used for `sh2gfw_Check_CharaDarkOrBright` (`SLUS_202.28`
    /// `0x0012f6d0`, `EventCheck` `0x001a7ed0:664-666`) on `Item_List` pickups in dark rooms.
    pub draw_env: Option<&'static DrawEnvData>,
    /// `true` when the active room's `DrawEnvData` BG spotlight (`+0x08`) is currently active
    /// (e.g., Wood Side Room 205 mannequin beam before flashlight pickup).
    pub bg_spot_active: bool,
    /// Current action difficulty (for `Item_List` filtering in `EventItemConditionCheck`).
    pub action_difficulty: ActionDifficulty,
    /// `true` if player controls/stamina allow search interactions (`param_1 != 0`).
    pub player_can_search: bool,
    /// `--dev` Skeleton Key playtest assist (`SH2-380`): when `true`, action-pressing a locked
    /// progression door falls back to any spatially matching `Move` / `MovePlusProgram` entry
    /// regardless of flag/key requirements. Always `false` in Vanilla PS2 gameplay.
    pub dev_skeleton_key: bool,
}

impl Default for EventEvalInput {
    fn default() -> Self {
        Self {
            player_pos: [0.0, 0.0, 0.0],
            player_rot_y: 0.0,
            action_pressed: false,
            used_item_id: None,
            is_dark_room: false,
            flashlight_on: true,
            draw_env: None,
            bg_spot_active: false,
            action_difficulty: ActionDifficulty::Normal,
            player_can_search: true,
            dev_skeleton_key: false,
        }
    }
}

impl EventEvalInput {
    /// Returns `true` when light-gated events (`(cond >> 2) & 1 != 0`) are allowed to trigger
    /// (`SLUS_202.28` `0x001a80a8..0x001a80ec`, `sh2pc.exe` `0x0048e150..0x0048e1a9`):
    /// either `sh2gfw_Get_NightOrDay() == 0` (`!is_dark_room`) or `LightSpotOnOffCheck() != 0` (`flashlight_on`).
    #[inline]
    pub const fn has_light(&self) -> bool {
        !self.is_dark_room || self.flashlight_on
    }

    /// Returns `true` when an `Item_List` pickup is sufficiently lit to be collected
    /// (`SLUS_202.28` `EventCheck` `0x001a7ed0:640-666`, `sh2pc.exe` `FUN_0048e070` `0x0048e070:8843-8865`):
    /// either [`Self::has_light`] is `true`, or `sh2gfw_Check_CharaDarkOrBright` (`0x0012f6d0`)
    /// returns `true` for the item's world position under the active room's `DrawEnvData` lights.
    #[inline]
    pub fn is_item_lit(&self, item: &ItemListEntry) -> bool {
        if self.has_light() {
            return true;
        }
        self.draw_env.is_some_and(|env| {
            sh2gfw_check_chara_dark_or_bright(
                glam::Vec3::from_array(item.position()),
                env,
                self.bg_spot_active,
            )
        })
    }
}

#[inline]
const fn is_area_shape(shape: EventShapeKind) -> bool {
    matches!(
        shape,
        EventShapeKind::Rectangle | EventShapeKind::Triangle | EventShapeKind::Quad
    )
}

/// Evaluates a single `EventListEntry` against authentic `EventCheck` (`SLUS_202.28` `0x001a7ed0`,
/// `sh2pc.exe` `0x0048e070`) rules.
///
/// Returns `true` if this entry matches on the current frame.
pub fn evaluate_event_entry(
    entry: &EventListEntry,
    ev_pos: &[u8],
    flags: &EventFlags,
    inventory: &InventoryManager,
    input: &EventEvalInput,
) -> bool {
    if entry.is_sentinel() {
        return false;
    }
    // `SLUS_202.28` `0x001a80ec`, `sh2pc.exe` `0x0048e1a9`: dark-room light gating `(cond >> 2) & 1`.
    if !input.has_light() && entry.requires_light() {
        return false;
    }

    let Some(trigger_kind) = entry.trigger_kind() else {
        return false;
    };

    let action_active = input.action_pressed && input.player_can_search;
    let req_item = entry.required_item_id();

    // Button / used-item / carried-item pre-filter (`SLUS_202.28` `0x001a8108..0x001a81a8`,
    // `sh2pc.exe` `0x0048e1af..0x0048e218`).
    let prefilter_ok = if let Some(used_id) = input.used_item_id {
        matches!(
            trigger_kind,
            EventTriggerKind::UseItemLook
                | EventTriggerKind::UseItemIn
                | EventTriggerKind::ActionHasItemOrUseItem
        ) && used_id == req_item
    } else {
        match trigger_kind {
            EventTriggerKind::Unconditional0
            | EventTriggerKind::Unconditional1
            | EventTriggerKind::PassiveLook
            | EventTriggerKind::PassiveIn => true,
            EventTriggerKind::Action => action_active,
            EventTriggerKind::UseItemLook | EventTriggerKind::UseItemIn => false,
            EventTriggerKind::ActionHasItem | EventTriggerKind::ActionHasItemOrUseItem => {
                action_active && inventory.has_item(req_item)
            }
            EventTriggerKind::PassiveHasItemLook | EventTriggerKind::PassiveHasItemIn => {
                inventory.has_item(req_item)
            }
        }
    };
    if !prefilter_ok {
        return false;
    }

    // Condition flags (`SLUS_202.28` `0x001a81a8..0x001a82e0`, `sh2pc.exe` `0x0048e220..0x0048e2d0`).
    if !check_event_flag_conditions(entry, flags) {
        return false;
    }

    // Spatial shape check (`SLUS_202.28` `0x001a82e4..0x001a8520`, `sh2pc.exe` `0x0048e2d8..0x0048e356`).
    let offset = entry.ev_pos_offset();
    match trigger_kind {
        EventTriggerKind::Unconditional0 | EventTriggerKind::Unconditional1 => true,
        EventTriggerKind::Action
        | EventTriggerKind::ActionHasItem
        | EventTriggerKind::ActionHasItemOrUseItem => {
            let Some(shape) = entry.shape_kind() else {
                return false;
            };
            if is_area_shape(shape) {
                event_check_in(ev_pos, offset, shape, input.player_pos)
            } else {
                event_check_look(ev_pos, offset, shape, input.player_pos, input.player_rot_y)
            }
        }
        EventTriggerKind::PassiveLook
        | EventTriggerKind::UseItemLook
        | EventTriggerKind::PassiveHasItemLook => {
            let Some(shape) = entry.shape_kind() else {
                return false;
            };
            if is_area_shape(shape) {
                return false;
            }
            event_check_look(ev_pos, offset, shape, input.player_pos, input.player_rot_y)
        }
        EventTriggerKind::PassiveIn
        | EventTriggerKind::UseItemIn
        | EventTriggerKind::PassiveHasItemIn => {
            let Some(shape) = entry.shape_kind() else {
                return false;
            };
            if !is_area_shape(shape) {
                return false;
            }
            event_check_in(ev_pos, offset, shape, input.player_pos)
        }
    }
}

/// Evaluates `EventCheck` (`SLUS_202.28` `0x001a7ed0`, `sh2pc.exe` `0x0048e070`) across the stage's
/// `Event_List` and `Item_List` using authentic first-match-wins semantics.
///
/// Returns `Some(work_no)` for the first matching candidate:
/// - `0..0x400`: index into `ev_list`
/// - `0x400..`: `0x400 + index` into `item_list`
pub fn event_check(
    ev_list: &[EventListEntry],
    item_list: &[ItemListEntry],
    ev_pos: &[u8],
    flags: &EventFlags,
    inventory: &InventoryManager,
    input: &EventEvalInput,
) -> Option<usize> {
    let mut matched: Option<usize> = None;
    for (idx, entry) in ev_list.iter().enumerate() {
        if entry.is_sentinel() {
            break;
        }
        if evaluate_event_entry(entry, ev_pos, flags, inventory, input) {
            matched = Some(idx);
            break;
        }
    }

    // `--dev` Skeleton Key (`SH2-380`): when enabled and the player presses Action on a locked
    // progression door (whose normal match is `DoorLocked`/`DoorBroken`/`DoorUnlocked`/`Message`
    // or `None`), bypass flag/key requirements if a spatially matching `Move`/`MovePlusProgram`
    // entry exists at the same door volume. Completely skipped when `!input.dev_skeleton_key`.
    if input.dev_skeleton_key
        && input.action_pressed
        && input.player_can_search
        && input.used_item_id.is_none()
    {
        let already_move = matched.and_then(|idx| ev_list.get(idx)).is_some_and(|e| {
            matches!(
                e.result_kind(),
                Some(EventResultKind::Move | EventResultKind::MovePlusProgram)
            )
        });
        if !already_move {
            if let Some(move_idx) = find_skeleton_key_move_entry(ev_list, ev_pos, input) {
                return Some(move_idx);
            }
        }
    }

    if matched.is_some() {
        return matched;
    }

    if input.used_item_id.is_none() && input.action_pressed && input.player_can_search {
        for (idx, item) in item_list.iter().enumerate() {
            if item.is_sentinel() {
                break;
            }
            let base_flag = item.flag_id() as usize;
            // `SLUS_202.28` `0x001a7ed0` lines 634-635 & `sh2pc.exe` `0x0048e3b0`:
            // available only when both `flag(base_flag) == 0` and `flag(base_flag + 1) == 0`.
            if flags.get(base_flag) || flags.get(base_flag + 1) {
                continue;
            }
            if !event_item_condition_check(item, input.action_difficulty, flags) {
                continue;
            }
            if item_check_look_point(item, input.player_pos, input.player_rot_y)
                && input.is_item_lit(item)
            {
                return Some(EVENT_ITEM_INDEX_BASE + idx);
            }
        }
    }

    None
}

/// Scans `ev_list` for an action-triggered `Move` / `MovePlusProgram` entry whose spatial trigger
/// shape matches the player's current pose, ignoring flag and key-item requirements (`SH2-380`).
fn find_skeleton_key_move_entry(
    ev_list: &[EventListEntry],
    ev_pos: &[u8],
    input: &EventEvalInput,
) -> Option<usize> {
    for (idx, entry) in ev_list.iter().enumerate() {
        if entry.is_sentinel() {
            break;
        }
        if !matches!(
            entry.result_kind(),
            Some(EventResultKind::Move | EventResultKind::MovePlusProgram)
        ) {
            continue;
        }
        if !matches!(
            entry.trigger_kind(),
            Some(
                EventTriggerKind::Action
                    | EventTriggerKind::ActionHasItem
                    | EventTriggerKind::ActionHasItemOrUseItem
            )
        ) {
            continue;
        }
        let Some(shape) = entry.shape_kind() else {
            continue;
        };
        let offset = entry.ev_pos_offset();
        let spatial_ok = if is_area_shape(shape) {
            event_check_in(ev_pos, offset, shape, input.player_pos)
        } else {
            event_check_look(ev_pos, offset, shape, input.player_pos, input.player_rot_y)
        };
        if spatial_ok {
            return Some(idx);
        }
    }
    None
}

#[cfg(test)]
mod skeleton_key_tests {
    use super::*;

    /// Encodes a 10-byte `EventShapeKind::Point` record (`f32 x0, i16 y_hi16, f32 z0`).
    fn make_point_ev_pos(x0: f32, z0: f32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(10);
        bytes.extend_from_slice(&x0.to_le_bytes());
        bytes.extend_from_slice(&0i16.to_le_bytes());
        bytes.extend_from_slice(&z0.to_le_bytes());
        bytes
    }

    #[test]
    fn skeleton_key_bypasses_locked_door_only_when_enabled() {
        // `EventShapeKind::Point` (`0`) at `(0, 0, 200)` mm directly in front of player at origin.
        let ev_pos = make_point_ev_pos(0.0, 200.0);
        // Entry 0: DoorLocked when flag 42 is CLEAR (trigger=2 Action, shape=0 Point, rslt=7 DoorLocked).
        let locked_door = EventListEntry {
            flag: 42 << 16, // flag_0 = 42, expected_set = false
            cond: (EventTriggerKind::Action as u32) << 28,
            rslt0: (EventResultKind::DoorLocked as u32) << 28,
            rslt1: 0,
        };
        // Entry 1: Move when flag 42 is SET (trigger=2 Action, shape=0 Point, rslt=4 Move).
        let unlocked_move = EventListEntry {
            flag: (1u32 << 31) | (42 << 16), // flag_0 = 42, expected_set = true
            cond: (EventTriggerKind::Action as u32) << 28,
            rslt0: (EventResultKind::Move as u32) << 28,
            rslt1: 0,
        };
        let ev_list = [locked_door, unlocked_move];
        let flags = EventFlags::new();
        let inv = InventoryManager::new();

        // Vanilla (`dev_skeleton_key == false`): hits DoorLocked (index 0).
        let vanilla_input = EventEvalInput {
            player_pos: [0.0, 0.0, 0.0],
            player_rot_y: 0.0,
            action_pressed: true,
            dev_skeleton_key: false,
            ..EventEvalInput::default()
        };
        assert_eq!(
            event_check(&ev_list, &[], &ev_pos, &flags, &inv, &vanilla_input),
            Some(0)
        );

        // `--dev` Skeleton Key (`dev_skeleton_key == true`): bypasses to Move (index 1).
        let skel_input = EventEvalInput {
            dev_skeleton_key: true,
            ..vanilla_input
        };
        assert_eq!(
            event_check(&ev_list, &[], &ev_pos, &flags, &inv, &skel_input),
            Some(1)
        );
    }
}
