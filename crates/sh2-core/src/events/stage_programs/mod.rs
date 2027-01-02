//! Modular `ev_prog` stage coroutine library covering all 58 retail stages (`Stages 1..=58`).
//!
//! Decomposed into cohesive act/region submodules (`AGENTS.md` §2):
//! - [`act1_intro_town`]: Stages `1, 2, 4, 5, 14` (Stage `3` handled by `super::runner_stage3`).
//! - [`act1_apartments`]: Stages `6..=13` (Wood Side & Blue Creek Apartments + clock/pushables).
//! - [`act1_bowling_hospital`]: Stages `15..=27` (Bowling, Heaven's Night, Brookhaven Normal/Otherworld).
//! - [`act2_society_prison`]: Stages `28..=33` (Historical Society, Delusion, Toluca Prison).
//! - [`act2_labyrinth_lake`]: Stages `34..=38` (Labyrinth, Eddie Boss, Toluca Lake).
//! - [`act2_hotel`]: Stages `39..=47` (Lakeview Hotel Normal/Otherworld + `EvProgEndingJudge` `0x00576490`).
//! - [`endings`]: Stages `48..=52` (Leave, Maria, In Water, Rebirth, Dog Ending `0x00574430`).
//! - [`bfw`]: Stages `53..=58` (*Born from a Wish* sub-scenario).

pub mod act1_apartments;
pub mod act1_bowling_hospital;
pub mod act1_intro_town;
pub mod act2_hotel;
pub mod act2_labyrinth_lake;
pub mod act2_society_prison;
pub mod bfw;
mod cutaway_helpers;
pub mod elevator;
pub mod endings;
pub mod puzzles_act1;
pub mod puzzles_act2;
pub mod static_runner;
#[cfg(test)]
mod tests_puzzles_elevator;
#[cfg(test)]
mod tests_sh2_521;

pub use elevator::{
    build_active_puzzle_hud, elevator_cutaway_picture, elevator_dest_stage_flag,
    elevator_floor_mask, ActivePuzzleHudSnapshot, ELEVATOR_TRAVEL_DURATION_SECS,
    FLAG_ELEVATOR_DEST_1F, FLAG_ELEVATOR_DEST_2F, FLAG_ELEVATOR_DEST_3F, SE_ELEVATOR_ARRIVAL_CHIME,
    SE_ELEVATOR_BUTTON_PRESS, SE_ELEVATOR_MOTOR_LOOP,
};
pub use static_runner::{retail_item_to_chara, RETAIL_ITEM_TO_CHARA};

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::{EndingPointTracker, MainEndingKind, PlayingInfo};
use crate::inventory::InventoryManager;
use crate::world::MultiFloorElevatorPanel;

use super::{EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B};
use crate::events::engine::PlayerAnimSignal;

/// Live player pickup animation telemetry threaded from `SimulationCore` into
/// `EvSubItemGetAndAnim` (`SLUS_202.28` `0x001ac470`, `sh2pc.exe` `0x004a2440`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickupAnimContext {
    /// Live player Y in PS2 world mm (`_sh2jms + 0x24` PS2 / `+ 0x20` PC).
    pub player_y: f32,
    /// Live player world position `[x, y, z]` in PS2 mm (saved/restored by 3D closeup puzzles
    /// such as `EvProgControlCube` `sh2pc.exe` `0x00581d69`, `SH2-521`).
    pub player_pos: [f32; 3],
    /// Live player yaw in radians (`_sh2jms + 0x30` PC, saved/restored by `EvProgControlCube`).
    pub player_yaw: f32,
    /// `true` when `PlayerEventAnimeSuccessFrame()` (`0x002838c0`) has reached frame `9`.
    pub anim_success_frame: bool,
    /// `true` when `shCharacterAnimeIsEnd(_sh2jms)` has finished frame `19`.
    pub anim_ended: bool,
    /// `true` when driven by live `SimulationCore` frame stepping; `false` in headless
    /// unit tests that tick `StageProgramRunner` directly without stepping `SimulationCore`.
    pub live_sim: bool,
}

impl Default for PickupAnimContext {
    fn default() -> Self {
        Self {
            player_y: 0.0,
            player_pos: [0.0; 3],
            player_yaw: 0.0,
            anim_success_frame: true,
            anim_ended: true,
            live_sim: false,
        }
    }
}

/// Binary-verified `EvSubItemGet` (`sh2pc.exe` `0x004a23a0`) or `EvSubItemGetAndAnim`
/// (`sh2pc.exe` `0x004a2440`) descriptor embedded in [`StaticProgSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticItemGetSpec {
    /// Retail PC item ID passed to `ItemGet` (`0x0049e7a0`).
    pub item_id: u8,
    /// `true` for `EvSubItemGetAndAnim` (`0x004a2440`: crouch `0x4e21` / stand `0x0065` anim +
    /// player lock); `false` for `EvSubItemGet` (`0x004a23a0`).
    pub and_anim: bool,
}

/// Binary-verified `EvSubItemUse0` (`sh2pc.exe` `0x004a33b0`) descriptor embedded in
/// [`StaticProgSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticItemUseSpec {
    /// Retail PC item ID consumed via `ItemUse` (`0x0049e970`).
    pub item_id: u8,
    /// Sound effect ID (`0` = none), played before or after message dismiss per `ItemUseSeTiming`
    /// (`SLUS_202.28` `0x001ac310` / `sh2pc.exe` `0x004a33b0`, delayed for retail Prison Tablets
    /// `0x3b..=0x3d`).
    pub se_id: i16,
    /// Whether player movement is locked (`param_6 != 0` in `EvSubItemUse0`).
    pub lock_player: bool,
}

/// Binary-verified descriptor for a standard `sh2pc.exe` `ev_prog` coroutine (`event_sub.c`
/// patterns: `EvSubDemo` `0x4a2110`, `EvSubMessage` `0x4a22d0`, `EvSubQuestion` `0x4a2330`,
/// `EvSubItemGet` `0x4a23a0`, `EvSubItemGetAndAnim` `0x4a2440`, `EvSubItemUse0` `0x4a33b0`,
/// `EvSubPictureDisplay` `0x4a3600`, `EvSubMapGet` `0x4a3800`, `SeCall` `0x515580`,
/// `ClearDataRecordEnding` `0x48d330`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticProgSpec {
    /// Retail stage number (`1..=58`).
    pub stage: u8,
    /// 1-based `ev_prog` index in `Stage_Data::ev_prog`.
    pub prog_no: u8,
    /// Exact `sh2pc.exe` virtual address of the `ev_prog` function.
    pub va: u32,
    /// Optional `DramaDemo` number (`0x4a2110` / `0x1f7a7c4`) requested by this program.
    pub demo_no: Option<u32>,
    /// Optional stage `.mes` message ID (`0x4a22d0` / `0x4a2330` / `0x4a23a0` / `0x4a2440` /
    /// `0x4a33b0` / `0x4a3600` / `0x4a3800`).
    pub msg_id: Option<i32>,
    /// Sound effect IDs triggered via `SeCall` (`0x515580`) / `shSdCall` (`0x515110`).
    pub se_ids: &'static [u32],
    /// Event flag indices set (`orl ..., 0x1f7a9e0+`) by this program.
    pub flags_set: &'static [u16],
    /// Event flag indices cleared (`andl ..., 0x1f7a9e0+`) by this program.
    pub flags_clr: &'static [u16],
    /// Optional `ClearData` ending bit recorded via `0x48d330`.
    pub ending_bit: Option<u8>,
    /// `true` when the program clears `ev_prog_flag_set` (`0x1f7a954 = 0`) so `completion_flag` is not set.
    pub clears_flag_set: bool,
    /// `true` when the program locks player movement (`JmsEventMode` `0x5389c0`).
    pub locks_player: bool,
    /// Optional `EvSubItemGet` (`0x004a23a0`) / `EvSubItemGetAndAnim` (`0x004a2440`) descriptor.
    pub item_get: Option<StaticItemGetSpec>,
    /// Optional `EvSubItemUse0` (`0x004a33b0`) descriptor.
    pub item_use: Option<StaticItemUseSpec>,
    /// Optional cutaway picture key (`"<dir>_<stem>"`) for `EvSubPictureDisplay` (`0x004a3600`)
    /// or `EvSubMapGet` (`0x004a3800`).
    pub cutaway_pic: Option<&'static str>,
    /// `true` when `cutaway_pic` is driven by retail PC `EvSubMapGet` (`0x004a3800`), which plays
    /// map-rustle `SE_ID_MAP_GET` (`0x2b17`) on A/B confirm.
    pub is_map_get: bool,
    /// Optional write to `item.light_switch` (`sh2pc.exe` `0x01f7a806`: `Some(true)` turns the
    /// pocket flashlight ON, e.g. Room 205 Flashlight Stage 7 #14 `0x0059b2f0`; `Some(false)` turns
    /// it OFF).
    pub enable_flashlight: Option<bool>,
    /// Optional enemy wake signal `(kind, arg)` emitted via `FUN_004a8be0(kind, arg)` (e.g.,
    /// `Some((2, 1))` waking the dormant Room 205 Mannequin in Stage 7 #14 `0x0059b2f0`).
    pub enemy_wake_kind: Option<(u8, u8)>,
    /// Prerequisite flags that must all be set for `cond_flags_set` to be raised on completion
    /// (e.g., `&[66, 67]` in Stage 7 #14 `0x0059b30f`).
    pub cond_flags_all: &'static [u16],
    /// Event flags raised on completion when every flag in `cond_flags_all` is set (e.g., `&[68]`
    /// in Stage 7 #14 `0x0059b31c`).
    pub cond_flags_set: &'static [u16],
    /// Optional retail PC `DAT_0079b830` (`can_quicksave`) write applied on completion
    /// (e.g., `Some(false)` in Stage 21 `#6` `0x0058d0eb`, Stage 22 `#1` `0x0058b505`,
    /// Stage 38 `#1` `0x0057dbff`; `Some(true)` in Stage 22 `#4` `0x0058b922`).
    pub set_can_quicksave: Option<bool>,
}

impl StaticProgSpec {
    /// Default empty [`StaticProgSpec`] for concise `const` table initialization (`..StaticProgSpec::BASE`).
    pub const BASE: Self = Self {
        stage: 0,
        prog_no: 0,
        va: 0,
        demo_no: None,
        msg_id: None,
        se_ids: &[],
        flags_set: &[],
        flags_clr: &[],
        ending_bit: None,
        clears_flag_set: false,
        locks_player: false,
        item_get: None,
        item_use: None,
        cutaway_pic: None,
        is_map_get: false,
        enable_flashlight: None,
        enemy_wake_kind: None,
        cond_flags_all: &[],
        cond_flags_set: &[],
        set_can_quicksave: None,
    };
}

/// Per-frame output returned by [`dispatch_stage_program`].
#[derive(Debug, Default)]
pub(crate) struct ProgTickOut {
    pub finished: bool,
    pub active_message_id: Option<i32>,
    /// Active shared `common_msg_<lang>.mes` index displayed via `fontMessageNum(&common_msg, id)`
    /// (`sh2pc.exe` `0x00480800(&0x01f4f380, id)`), e.g., Stage 11 `ev_prog[1]` (`0x00596a8b`)
    /// showing `common_msg[4]` before `stage_apart_w2f_msg[0..=1]`.
    pub active_common_message_id: Option<u16>,
    /// Dynamic `fontSetMes(0..=9, str)` (`SLUS_202.28` `0x001b9850` / `sh2pc.exe` `0x0047f8c0`)
    /// variable substitution slots emitted for `0xFFE0..=0xFFE9` placeholders.
    pub message_var_slots: Option<[Option<String>; 10]>,
    pub sound_effects: Vec<u32>,
    pub looping_se_starts: Vec<(u32, f32)>,
    pub looping_se_volumes: Vec<(u32, f32)>,
    pub stop_sound_effects: Vec<u32>,
    pub positional_sound_effects: Vec<(u32, [f32; 3])>,
    pub requested_demo: Option<u32>,
    pub requested_demo_id: Option<&'static str>,
    pub requested_demo_post_pose: Option<([f32; 3], f32)>,
    pub open_save_point_id: Option<u16>,
    /// Area Map sheet ID requested by a stage program (`sh2pc.exe` `FUN_0049c580` `0x0049c580`
    /// and `FUN_0049e060` `0x0049e060`, e.g., Stage 2 `ev_prog[4]` `0x005a1830` opening Town East
    /// `map_id = 2` for Neely's Bar POI marking).
    pub open_map_id: Option<u8>,
    pub walkback_delta: Option<[f32; 3]>,
    pub player_teleport: Option<([f32; 3], f32)>,
    pub event_move_target: Option<[f32; 3]>,
    pub camera_override: Option<super::CameraOverrideCommand>,
    pub scripted_enemy_spawns: Vec<crate::campaign::ScriptedEnemySpawn>,
    pub scripted_enemy_despawns: Vec<crate::campaign::ScriptedEnemyDespawn>,
    pub triggered_ending: Option<u8>,
    pub evaluated_main_ending: Option<MainEndingKind>,
    /// Flashlight switch write (`sh2pc.exe` `0x01f7a806`: `Some(true)` -> ON, `Some(false)` -> OFF).
    pub enable_flashlight: Option<bool>,
    /// Player pickup animation ID (`0x4e21` crouch / `0x0065` stand) emitted by `EvSubItemGetAndAnim`.
    pub player_pickup_anim: Option<u16>,
    /// Pause/Restart signal (`shCharacterAnimePause` / `shCharacterAnimeRestart`) emitted by
    /// `EvSubItemGetAndAnim` (`0x001ac470` / `0x004a2440`).
    pub player_anim_signal: Option<PlayerAnimSignal>,
    /// World pickup sub-character ID (`item_to_chara[id]` at `0x0088fa58`) deleted on item pickup.
    pub deleted_item_model: Option<i32>,
    /// Enemy wake command `(kind, arg)` emitted by `FUN_004a8be0(kind, arg)`.
    pub enemy_wake_kind: Option<(u8, u8)>,
    /// Stage 21 `#3` (`EvProgTriheadOnRoof` `0x0058cad0`): apply 1:1 roof push HP drop (`0.7`/`0.05`).
    pub apply_roof_ph_push: bool,
    /// Scripted player damage & knockback (`FUN_00545330` `0x00545330`, e.g. Stage 47 `ev_prog[2]`).
    pub scripted_player_damage: Option<crate::campaign::ScriptedPlayerDamage>,
    /// Optional retail PC `DAT_0079b830` (`can_quicksave`) lock/unlock write.
    pub set_can_quicksave: Option<bool>,
}

/// Looks up the binary-verified [`StaticProgSpec`] for `(stage, prog_no)` across all 58 stages.
#[must_use]
pub fn find_static_prog_spec(stage: u8, prog_no: u8) -> Option<&'static StaticProgSpec> {
    let slice: &'static [StaticProgSpec] = match stage {
        1 | 2 | 4 | 5 | 14 => act1_intro_town::specs_for_stage(stage),
        6..=13 => act1_apartments::specs_for_stage(stage),
        15..=27 => act1_bowling_hospital::specs_for_stage(stage),
        28..=33 => act2_society_prison::specs_for_stage(stage),
        34..=38 => act2_labyrinth_lake::specs_for_stage(stage),
        39..=47 => act2_hotel::specs_for_stage(stage),
        48..=52 => endings::ENDINGS_SPECS,
        53..=58 => bfw::BFW_SPECS,
        _ => return None,
    };
    slice
        .iter()
        .find(|s| s.stage == stage && s.prog_no == prog_no)
}

/// Executes a 1:1 retail progression-blocking boundary turn-back coroutine (`0x005a0cb0`,
/// `0x005a0de0`, `0x0059d720`, `0x00592550`):
/// - Step `0`: `JmsEventMode(jms, 1)`, `PlayerEventAnimeSet(0x65)`, show `EvSubMessage(msg_id)`.
/// - Step `1`: Wait for A/B dismiss -> clear message, emit `walkback_offset` to start
///   `PlayerEventMove` (`0x00283d10` / `0x0053b3c0`), keep player locked in Step `2`.
/// - Step `2`: Wait for `PlayerEventMoveIsEnd()` (`0x00283ed0` / `0x0053b6d0`) -> unlock player
///   (`JmsEventMode(jms, 0)`) and finish.
pub(crate) fn tick_boundary_walkback_prog(
    p: &mut ProgContext,
    down: u32,
    msg_id: i32,
    walkback_offset: [f32; 3],
    clears_flag_set: bool,
    event_move_finished: bool,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            if clears_flag_set {
                p.flag_set = false;
            }
            out.active_message_id = Some(msg_id);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                out.walkback_delta = Some(walkback_offset);
                p.step = 2;
                out.finished = false;
            } else {
                out.finished = false;
            }
        }
        2 => {
            if event_move_finished {
                p.locked = false;
                out.finished = true;
            } else {
                p.locked = true;
                out.finished = false;
            }
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Dispatches a running `(p.stage, p.prog_no)` coroutine for one frame.
///
/// Bespoke interactive puzzles, pushable objects, multi-floor elevators, `EvProgEndingJudge`,
/// and the Dog Ending lever sequence are handled by their respective module's `tick_*` hook
/// before falling back to the 1:1 binary-verified [`StaticProgSpec`] table for that act.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch_stage_program(
    p: &mut ProgContext,
    down: u32,
    held: u32,
    dt: f32,
    active_message_id: Option<i32>,
    active_common_message_id: Option<u16>,
    event_move_finished: bool,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    playing_info: Option<&PlayingInfo>,
    ending_tracker: Option<&EndingPointTracker>,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    hotel_cupboard: &mut super::stages_act2::ElevatorCupboardState,
    ufo_slideshow: &mut Option<crate::endings::UfoSlideShowPlayer>,
    enable_sh2ee_world_fixes: bool,
    pickup_anim_ctx: PickupAnimContext,
) -> ProgTickOut {
    let mut out = ProgTickOut {
        active_message_id,
        active_common_message_id,
        ..ProgTickOut::default()
    };

    // Stage 3 (`stg_ovservation.c` #1..=#6) uses its dedicated 1:1 runner.
    if p.stage == 3 && (1..=6).contains(&p.prog_no) {
        let s3 = super::runner_stage3::tick_stage3_prog(
            p,
            down,
            dt,
            active_message_id,
            event_move_finished,
            flags,
            overlay,
        );
        out.finished = s3.finished;
        out.active_message_id = s3.active_message_id;
        if let Some(se) = s3.sound_effect {
            out.sound_effects.push(se);
        }
        out.requested_demo = s3.requested_demo;
        out.walkback_delta = s3.walkback_delta;
        out.triggered_ending = s3.triggered_ending;
        return out;
    }

    // Stage 4 (`stg_forest.c` #1..=#7) uses its dedicated 1:1 runner (`sh2pc.exe` `0x0059f2b0..0x005a0804`).
    if p.stage == 4 && (1..=7).contains(&p.prog_no) {
        let s4 = super::runner_stage4::tick_stage4_prog(
            p,
            down,
            active_message_id,
            flags,
            inventory,
            overlay,
        );
        out.finished = s4.finished;
        out.active_message_id = s4.active_message_id;
        out.sound_effects = s4.sound_effects;
        out.stop_sound_effects = s4.stop_sound_effects;
        out.positional_sound_effects = s4.positional_sound_effects;
        out.requested_demo = s4.requested_demo;
        out.requested_demo_id = s4.requested_demo_id;
        out.requested_demo_post_pose = s4.requested_demo_post_pose;
        out.open_save_point_id = s4.open_save_point_id;
        out.triggered_ending = s4.triggered_ending;
        return out;
    }

    // Check bespoke interactive / puzzle / ending handlers first.
    let handled = match p.stage {
        1 | 2 | 4 | 5 | 14 => act1_intro_town::tick_bespoke(
            p,
            down,
            dt,
            event_move_finished,
            flags,
            inventory,
            overlay,
            &mut out,
        ),
        6..=13 => act1_apartments::tick_bespoke(
            p,
            down,
            held,
            dt,
            flags,
            puzzle,
            inventory,
            overlay,
            riddle,
            pickup_anim_ctx,
            &mut out,
        ),
        15..=27 => act1_bowling_hospital::tick_bespoke(
            p,
            down,
            dt,
            flags,
            puzzle,
            inventory,
            overlay,
            riddle,
            active_elevator,
            enable_sh2ee_world_fixes,
            &mut out,
        ),
        28..=33 => {
            act2_society_prison::tick_bespoke(p, down, flags, puzzle, inventory, overlay, &mut out)
        }
        34..=38 => act2_labyrinth_lake::tick_bespoke(
            p,
            down,
            flags,
            puzzle,
            inventory,
            overlay,
            riddle,
            pickup_anim_ctx,
            &mut out,
        ),
        39..=47 => act2_hotel::tick_bespoke(
            p,
            down,
            dt,
            flags,
            puzzle,
            inventory,
            overlay,
            riddle,
            playing_info,
            ending_tracker,
            active_elevator,
            hotel_cupboard,
            ufo_slideshow,
            enable_sh2ee_world_fixes,
            &mut out,
        ),
        48..=52 => endings::tick_bespoke(p, down, flags, &mut out),
        53..=58 => bfw::tick_bespoke(p, down, dt, flags, inventory, overlay, &mut out),
        _ => false,
    };

    if handled {
        return out;
    }

    if let Some(spec) = find_static_prog_spec(p.stage, p.prog_no) {
        static_runner::tick_static_prog_spec(
            spec,
            p,
            down,
            pickup_anim_ctx,
            flags,
            inventory,
            overlay,
            &mut out,
        );
        return out;
    }

    let _ = riddle;
    out.finished = true;
    out
}
