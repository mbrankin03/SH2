//! Lakeview Hotel Otherworld (`Stages 43..=47`) bespoke `ev_prog` coroutine handlers (`SH2-251`).
//!
//! Verified 1:1 against retail PC `sh2pc.exe` `Stage_Data::ev_prog`:
//! - Stage 43 `#1` (`0x00577620`): Flooded Basement Employee Elevator panel (`flags 478, 479, 22`).
//! - Stage 44 `#3` (`0x005761a0`): Twin PH Rust-Colored Egg pickup (`item 72`, `msg 43`).
//! - Stage 44 `#4` (`0x00576270`): Twin PH Scarlet Egg pickup (`item 73`, `msg 43`).
//! - Stage 44 `#5` (`0x005768c0`): `EvProgEggHoleOnDoor` (mount eggs `72`/`73`, `SE 0x44c7`/`0x4a3c`).
//! - Stage 44 `#6` (`0x00576490`): `EvProgEndingJudge` (sets `618`=Leave, `619`=Maria, `620`=In Water, `621`=Rebirth).
//! - Stage 45 `#1` (`0x005759b0`): Reading Room headphones (`EvProgNotifyDeath`, `demo 86`, `flag 500`).
//!   Note: Stage 45 `#2` (`0x00575aa0`) is `EvSubItemGet(75)` (Book: "Crimson Ceremony", handled
//!   by `HOTEL_OTHERWORLD_SPECS`), while Rooms 202/219 non-Euclidean corridor teleport
//!   (`is_hotel_2f_teleport_corridor_room` / `HOTEL_2F_OTHERWORLD_TELEPORT_MASK`, `sh2pc.exe`
//!   `0x00575dd2`) is driven by Stage 45's `EvAllTime` / `Event_List` door transitions rather than `ev_prog[2]`.
//! - Stage 46 `#1` (`0x00575910`): 3F Observation Room Dog Key (`EvProgUseDogKey`, `item 25`, `flag 516`, `SE 0x4270`).
//! - Stage 47 `#2` (`0x00575580`): Angela Fire Staircase flame-wall hit (`0x008c6ed0` = `(0, 0, -250.0)` mm
//!   knockback + `0x0069f3d4 = 0.05f * max_hp` fire damage, attack kind `0x3e` via `0x00545330`).

use crate::campaign::{ScriptedEnemyDespawn, ScriptedPlayerDamage};
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::{
    EndingEvalFlags, EndingPointTracker, MainEndingKind, PlayingInfo, FLAG_ENDING_IN_WATER,
    FLAG_ENDING_LEAVE, FLAG_ENDING_MARIA, FLAG_ENDING_REBIRTH, REBIRTH_RITUAL_ITEM_IDS,
};
use crate::events::stages_act2::{
    apply_hotel_dog_key, apply_otherworld_hotel_egg, trigger_reading_room_headphones,
    FLAG_EGG_RUST_PLACED_LEFT, FLAG_EGG_SCARLET_PLACED_LEFT, ITEM_RUST_COLORED_EGG,
    ITEM_SCARLET_EGG,
};
use crate::events::{EventFlags, ProgContext};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::super::{elevator, ProgTickOut};
use super::hotel_otherworld::{
    STG44_TWIN_PH_ID_LEFT, STG44_TWIN_PH_ID_RIGHT, STG44_TWIN_PH_KIND,
    STG44_TWIN_PH_POST_INTRO_JAMES_POSE,
};

/// Dog Key door unlock SFX (`sh2pc.exe` `0x00575922`: `0x4270` = `17008`).
const SE_DOG_KEY_DOOR: u32 = 0x4270;
/// Flooded Basement Elevator power/arrival flags (`sh2pc.exe` `0x005777f3` & `0x00577c2c`).
const FLAG_HOTEL_BF_B_ELEVATOR_ACTIVE: usize = 478;
const FLAG_HOTEL_BF_B_ELEVATOR_DONE: usize = 479;
/// Angela Fire Staircase flame-wall knockback vector Z magnitude in PS2 mm
/// (`sh2pc.exe` `0x0057558b`: `push $0x8c6ed0`, where `*(f32[4]*)0x008c6ed0 == [0.0, 0.0, -250.0, 0.0]`).
const FIRE_WALL_PUSHBACK_MM: f32 = 250.0;
/// Angela Fire Staircase flame-wall HP damage fraction (`sh2pc.exe` `0x00575590`: `fmuls 0x69f3d4` = `0.05f`
/// times `player->max_hp` at `+0x140`, passed with attack kind `0x3e` to `0x00545330`).
pub const FIRE_WALL_DAMAGE_HP_RATIO: f32 = 0.05;
/// Angela Fire Staircase flame-wall attack kind (`sh2pc.exe` `0x0057559a`: `push $0x3e; call 0x545330`).
pub const FIRE_WALL_ATTACK_KIND: u8 = 0x3e;

/// Dispatches bespoke Lakeview Hotel Otherworld (`Stages 43..=47`) `ev_prog` coroutines.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_otherworld(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    playing_info: Option<&PlayingInfo>,
    ending_tracker: Option<&EndingPointTracker>,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 43 #1 (`0x00577620`): Flooded Basement Employee Elevator panel.
        (43, 1) => {
            flags.set(FLAG_HOTEL_BF_B_ELEVATOR_ACTIVE, true);
            let handled = elevator::tick_elevator_panel_prog(
                p,
                down,
                dt,
                ElevatorKind::HotelEmployee,
                ElevatorFloor::Basement1,
                enable_sh2ee_world_fixes,
                flags,
                inventory,
                overlay,
                active_elevator,
                out,
            );
            if out.finished && p.flag_set {
                flags.set(FLAG_HOTEL_BF_B_ELEVATOR_DONE, true);
            }
            handled
        }
        // Stage 44 #1 (`0x00575e80`): Twin Pyramid Head lobby intro (`demo_no = 84` `red_taiketsu.dds`,
        // post-demo James pose `0x008c8370`; clears `DAT_0079b830 = 0` at `0x00575f7b`; boss spawn
        // & Mary's Letter removal run in `apply_post_demo_stage_effects`).
        (44, 1) => {
            out.requested_demo = Some(84);
            out.requested_demo_post_pose = Some(STG44_TWIN_PH_POST_INTRO_JAMES_POSE);
            out.set_can_quicksave = Some(false);
            out.finished = true;
            true
        }
        // Stage 44 #2 (`0x00576030`): Despawn live Twin PH #15/#16 (`0x0057613f`/`0x0057614d`),
        // play `demo_no = 85` (`red_ceo.dds`), then spawn dead corpses & set `flag(484)`.
        (44, 2) => {
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: STG44_TWIN_PH_KIND,
                id: STG44_TWIN_PH_ID_LEFT,
            });
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: STG44_TWIN_PH_KIND,
                id: STG44_TWIN_PH_ID_RIGHT,
            });
            out.requested_demo = Some(85);
            out.finished = true;
            true
        }
        // Stage 44 #3 (`0x005761a0`): Twin PH Rust-Colored Egg (`72`) pickup (`EvSubItemGet(0x48, 4)`).
        (44, 3) => {
            p.locked = true;
            if !inventory.has_item(ITEM_RUST_COLORED_EGG) {
                inventory.give_raw(ITEM_RUST_COLORED_EGG, 1);
            }
            out.active_message_id = Some(43);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 44 #4 (`0x00576270`): Twin PH Scarlet Egg (`73`) pickup (`EvSubItemGet(0x49, 5)`).
        (44, 4) => {
            p.locked = true;
            if !inventory.has_item(ITEM_SCARLET_EGG) {
                inventory.give_raw(ITEM_SCARLET_EGG, 1);
            }
            out.active_message_id = Some(43);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 44 #5 (`0x005768c0`): `EvProgEggHoleOnDoor` — mount Rust-Colored (`72`) & Scarlet (`73`) Eggs.
        // Match `p.completion_flag` (`498` -> Scarlet Egg `73`, `497` -> Rust Egg `72`) so using
        // Scarlet Egg while carrying both eggs consumes `73` + sets `498` without double-setting `497`.
        (44, 5) => {
            p.locked = true;
            let left_occupied =
                flags.get(FLAG_EGG_RUST_PLACED_LEFT) || flags.get(FLAG_EGG_SCARLET_PLACED_LEFT);
            let preferred_egg = p
                .triggered_item_id
                .or(match usize::from(p.completion_flag) {
                    crate::events::stages_act2::FLAG_SCARLET_EGG_INSERTED => Some(ITEM_SCARLET_EGG),
                    crate::events::stages_act2::FLAG_RUST_EGG_INSERTED => {
                        Some(ITEM_RUST_COLORED_EGG)
                    }
                    _ => None,
                });
            let result = p.with_pre_consumed_item(inventory, |inv| {
                let egg_id = preferred_egg.filter(|&id| inv.has_item(id)).or_else(|| {
                    if inv.has_item(ITEM_RUST_COLORED_EGG) {
                        Some(ITEM_RUST_COLORED_EGG)
                    } else if inv.has_item(ITEM_SCARLET_EGG) {
                        Some(ITEM_SCARLET_EGG)
                    } else {
                        None
                    }
                });
                egg_id.and_then(|id| apply_otherworld_hotel_egg(id, left_occupied, flags, inv))
            });
            if let Some((_both_placed, se_id)) = result {
                out.sound_effects.push(se_id);
                out.active_message_id = Some(1);
            } else {
                out.active_message_id = Some(1);
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 44 #6 (`0x00576490..0x0057672a`): `EvProgEndingJudge`.
        // Sets ending-selection flag (`618`=Leave, `619`=Maria, `620`=In Water, `621`=Rebirth)
        // WITHOUT triggering `EndingCredits` directly (the rooftop final boss runs after this).
        (44, 6) => {
            if let (Some(info), Some(tracker)) = (playing_info, ending_tracker) {
                let rebirth_count = REBIRTH_RITUAL_ITEM_IDS
                    .iter()
                    .filter(|&&id| inventory.has_item(id))
                    .count() as u8;
                let eval_flags = EndingEvalFlags::from_event_flags(flags, rebirth_count);
                let report = tracker.evaluate(info, eval_flags);
                out.evaluated_main_ending = Some(report.selected_ending);
                let ending_flag = match report.selected_ending {
                    MainEndingKind::Leave => FLAG_ENDING_LEAVE,
                    MainEndingKind::Maria => FLAG_ENDING_MARIA,
                    MainEndingKind::InWater => FLAG_ENDING_IN_WATER,
                    MainEndingKind::Rebirth => FLAG_ENDING_REBIRTH,
                };
                flags.set(ending_flag, true);
            }
            out.finished = true;
            true
        }
        // Stage 45 #1 (`0x005759b0`): Reading Room headphones (`EvProgNotifyDeath`, `demo 86`, `flag 500`).
        (45, 1) => {
            p.locked = true;
            if trigger_reading_room_headphones(flags) {
                out.requested_demo = Some(86);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 46 #1 (`0x00575910`): 3F Observation Room Dog Key (`EvProgUseDogKey`, `item 25`, `flag 516`).
        (46, 1) => {
            p.locked = true;
            if p.with_pre_consumed_item(inventory, |inv| apply_hotel_dog_key(flags, inv)) {
                out.sound_effects.push(SE_DOG_KEY_DOOR);
                out.active_message_id = Some(3);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 47 #2 (`sh2pc.exe` `0x00575580`): Angela Fire Staircase flame-wall hit —
        // calls `FUN_00545330(0x3e, max_hp * 0.05, &[0.0, 0.0, -250.0, 0.0])` (`0x008c6ed0`,
        // `0x0069f3d4`), triggering retail PC recoil `0x4e41`/`0x4e42` (`CombatController::apply_damage_with_attack_id`
        // currently plays `CombatMode::Hurt` without distinct `0x4e41`/`0x4e42` clip dispatch)
        // and hurt vocal `0x2b0c..=0x2b0e` (or fatal `0x2b10`).
        (47, 2) => {
            p.flag_set = false;
            out.scripted_player_damage = Some(ScriptedPlayerDamage {
                attack_kind: FIRE_WALL_ATTACK_KIND,
                hp_ratio: FIRE_WALL_DAMAGE_HP_RATIO,
                knockback_mm: [0.0, 0.0, -FIRE_WALL_PUSHBACK_MM],
            });
            out.finished = true;
            true
        }
        _ => false,
    }
}
