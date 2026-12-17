//! Bespoke `ev_prog` coroutine handlers for Brookhaven Hospital Otherworld (`Stages 22..=27`).
//!
//! Verified 1:1 against retail PC `sh2pc.exe`:
//! - `(22, 2)` (`0x0058b580`): Flesh Lips intro (`demo_no = 41`), spawns 3 Flesh Lips (`0x0203`,
//!   IDs `0x0a/0x0b/0x0c` at `0x008d72d0..0x008d7320`), SE `0x2716`, `flag(521)`.
//! - `(22, 3)` (`0x0058b740`): Flesh Lips outro (`demo_no = 42`, `id = "go_to_ura_a"`).
//! - `(24, 1..=2)` (`0x0058a6d0`/`0x0058aa50`): 2F Day Room Refrigerator (`act1_interact_hospital_refrigerator`).
//! - `(25, 1)` `EvProgPictureOfAngel` (`0x0058a090`): Consumes Copper (`56`) / Lead (`57`) / Combo (`88`)
//!   Rings via `act1_place_ring_on_angel_door`, SE `0x4a51`.
//! - `(25, 2)` (`0x005895c0`): Quiz Chest pre-message (`flag(231)` -> `msg 1`, else `msg 0`).
//! - `(25, 3)` `EvProgSubAnswer` (`0x0058a510`): 3F Store Room Quiz Chest (`puzzles_act1::tick_quiz_chest`).
//! - `(26, 2)` `EvProgMoveEmptyShelf` (`0x00588220`): B1 Storeroom shelf push (`flag(223)`, `demo_no = 44`).
//! - `(26, 5)` (`0x00588c90`): Otherworld Elevator Panel + Trick-or-Treat Radio Quiz (`0xeacb`, `flag(232)`,
//!   42 subtitle windows `32..=73`, floor transitions `flags 21..=23`).
//! - `(27, 1)` (`0x00587be0`): Spawns Basement Chase Pyramid Head (`0x0209` at `0x008d4be4`).
//! - `(27, 2..=5)` (`0x00587c10..0x00587d00`): `EnSubState(4, 0..=3)` PH chase speed tier.
//! - `(27, 6)` (`0x00587d40`): Basement Corridor elevator escape (`demo_no = 48`, clears `flag(15)`, sets `flag(522)`).

use std::f32::consts::{FRAC_PI_2, PI};

use crate::campaign::{ScriptedEnemyDespawn, ScriptedEnemySpawn};
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::{
    act1_complete_hospital_pass_escape, act1_interact_hospital_refrigerator,
    act1_place_ring_on_angel_door, act1_should_trigger_elevator_radio_quiz,
    act1_step_elevator_radio_quiz, Act1RefrigeratorOutcome, ACT1_COMBO_COPPER_AND_LEAD_RINGS,
    ACT1_FLAG_ANGEL_COPPER_PLACED, ACT1_FLAG_ANGEL_LEAD_PLACED, ACT1_ITEM_COPPER_RING,
    ACT1_ITEM_LEAD_RING, ACT1_SE_ANGEL_DOOR_UNLOCK, ACT1_STREAM_TRICK_OR_TREAT_RADIO,
};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel, PushableObjectKind};

use super::super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::super::{
    elevator, puzzles_act1, ProgTickOut, FLAG_ELEVATOR_DEST_1F, FLAG_ELEVATOR_DEST_2F,
    FLAG_ELEVATOR_DEST_3F,
};

/// Retail PC creature kind ID for Flesh Lips (`0x0203`, `sh2pc.exe` `0x0058b619`).
pub const CHARA_KIND_FLESH_LIPS: i16 = 0x0203;

/// Retail PC creature kind ID for Basement Chase Pyramid Head (`0x0209`, `sh2pc.exe` `0x00587bee`).
pub const CHARA_KIND_PYRAMID_HEAD_CHASE: i16 = 0x0209;

/// Exact 3 Flesh Lips scripted spawns from `sh2pc.exe` Stage 22 `#2` (`0x0058b609..0x0058b653`,
/// vectors at `0x008d72d0..0x008d7320`).
pub const STAGE22_FLESH_LIPS_SPAWNS: [ScriptedEnemySpawn; 3] = [
    ScriptedEnemySpawn {
        kind: CHARA_KIND_FLESH_LIPS,
        id: 0x0a,
        position_mm: [-140_000.0, -1_650.0, -19_450.0],
        yaw_rad: PI,
        sub_type: 0,
    },
    ScriptedEnemySpawn {
        kind: CHARA_KIND_FLESH_LIPS,
        id: 0x0b,
        position_mm: [-140_500.0, -1_600.0, -21_400.0],
        yaw_rad: 0.0,
        sub_type: 1,
    },
    ScriptedEnemySpawn {
        kind: CHARA_KIND_FLESH_LIPS,
        id: 0x0c,
        position_mm: [-139_600.0, -3_200.0, -20_400.0],
        yaw_rad: 0.0,
        sub_type: 0,
    },
];

/// Exact Basement Corridor Pyramid Head scripted spawn from `sh2pc.exe` Stage 27 `#1` (`0x00587be0`,
/// pos `0x008d4be4`, rot `0x008d4bf4`).
pub const STAGE27_PH_CHASE_SPAWN: ScriptedEnemySpawn = ScriptedEnemySpawn {
    kind: CHARA_KIND_PYRAMID_HEAD_CHASE,
    id: 0,
    position_mm: [19_600.0, 0.0, -260_400.0],
    yaw_rad: -FRAC_PI_2,
    sub_type: 0,
};

/// Dispatches bespoke handlers for Brookhaven Hospital Otherworld (`Stages 22..=27`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_otherworld_bespoke(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 22 #2 (`0x0058b580`): Flesh Lips boss intro (`demo_no = 41`), spawns 3 Flesh Lips,
        // emits SE `0x2716`, and sets `flag(521)` (`0x01f7aa20 |= 0x200`).
        (22, 2) => {
            p.locked = true;
            out.requested_demo = Some(41);
            out.sound_effects.push(0x2716);
            flags.set(521, true);
            out.scripted_enemy_spawns
                .extend_from_slice(&STAGE22_FLESH_LIPS_SPAWNS);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 22 #3 (`0x0058b740`): Flesh Lips outro -> Otherworld transition Part 1 (`go_to_ura_a.dds`).
        // Despawns all 3 Flesh Lips (`0x0203`, IDs `0x0a/0x0b/0x0c`), raises `flag(213)` & `flag(215)`,
        // clears boss-active `flag(521)`, and explicitly provides `requested_demo_id = Some("go_to_ura_a")`
        // to disambiguate `demo_no = 42` from Stage 5's `machi.dds`.
        (22, 3) => {
            p.locked = true;
            for id in [0x0a, 0x0b, 0x0c] {
                out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                    kind: CHARA_KIND_FLESH_LIPS,
                    id,
                });
            }
            flags.set(213, true);
            flags.set(215, true);
            flags.set(521, false);
            out.requested_demo = Some(42);
            out.requested_demo_id = Some("go_to_ura_a");
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 24 #1 / #2 (`0x0058a6d0` / `0x0058aa50`): 2F Day Room Refrigerator.
        (24, 1) | (24, 2) => {
            tick_refrigerator(p, down, flags, inventory, out);
            true
        }
        // Stage 25 #1 (`0x0058a090`): 3F Basement Angel Door (`EvProgPictureOfAngel`).
        // Checks & consumes Copper (`56`), Lead (`57`), or Combo (`88`) Rings; never sets `227`/`228` blindly.
        (25, 1) => {
            p.locked = true;
            let mut unlocked_now = false;
            p.with_pre_consumed_item(inventory, |inv| {
                for item_id in [
                    ACT1_COMBO_COPPER_AND_LEAD_RINGS,
                    ACT1_ITEM_COPPER_RING,
                    ACT1_ITEM_LEAD_RING,
                ] {
                    let (_, unlocked) = act1_place_ring_on_angel_door(item_id, flags, inv);
                    unlocked_now |= unlocked;
                }
            });
            if unlocked_now {
                out.sound_effects.push(ACT1_SE_ANGEL_DOOR_UNLOCK);
            }
            if !(flags.get(ACT1_FLAG_ANGEL_COPPER_PLACED) && flags.get(ACT1_FLAG_ANGEL_LEAD_PLACED))
            {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 25 #2 (`0x005895c0`): 3F Quiz Chest pre-inspection message (`flag(231)` -> `msg 1`, else `msg 0`).
        (25, 2) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.active_message_id = Some(if flags.get(231) { 1 } else { 0 });
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    out.active_message_id = None;
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 25 #3 (`0x0058a510` / `0x00589650`): Brookhaven 3F Otherworld Quiz Chest (`EvProgSubAnswer`).
        (25, 3) => {
            puzzles_act1::tick_quiz_chest(p, down, flags, overlay, out);
            true
        }
        // Stage 26 #2 (`0x00588220` / `0x00588370`): Brookhaven Otherworld B1 Storeroom shelf push (`flag(223)`).
        (26, 2) => {
            p.locked = true;
            if PushableObjectKind::HospitalB1StoreroomShelf.trigger_push(flags) {
                out.requested_demo = Some(44);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 26 #5 (`0x00588c90` / `0x00588420`): Otherworld Elevator Panel + Trick-or-Treat Radio Quiz.
        (26, 5) => tick_otherworld_elevator_with_quiz(
            p,
            down,
            dt,
            enable_sh2ee_world_fixes,
            flags,
            inventory,
            overlay,
            active_elevator,
            out,
        ),
        // Stage 27 #1 (`0x00587be0`): Spawns Basement Chase Pyramid Head (`0x0209`).
        (27, 1) => {
            out.scripted_enemy_spawns.push(STAGE27_PH_CHASE_SPAWN);
            out.finished = true;
            true
        }
        // Stage 27 #2..=#5 (`0x00587c10..0x00587d00`): `EnSubState(4, 0..=3)` PH chase speed tier.
        // In `sh2pc.exe`, each trigger box fires once James enters the corridor zone and checks PH's
        // world position (`0x0209`) against `0x729168` (`-258800.0`), `0x72916c` (`-257600.0`),
        // `0x729170` (`19200.0`), `0x6b9a14` (`-256000.0`), `0x6b9a10` (`-255200.0`), and `0x729174`
        // (`-252400.0`) (exact pure predicate in `act1_eval_hospital_pass_ph_speed_tier`) before
        // calling `FUN_004a8be0(4, zone)`.
        (27, 2..=5) => {
            let zone = p.prog_no - 2;
            out.enemy_wake_kind = Some((4, zone));
            out.finished = true;
            true
        }
        // Stage 27 #6 (`0x00587d40`): Basement Corridor elevator escape (`demo_no = 48`, clears `flag(15)`, sets `flag(522)`).
        (27, 6) => {
            p.locked = true;
            act1_complete_hospital_pass_escape(flags);
            out.requested_demo = Some(48);
            p.locked = false;
            out.finished = true;
            true
        }
        _ => false,
    }
}

/// Stage 24 `#1`/`#2`: 2F Day Room Refrigerator (`0x0058a6d0` / `0x0058aa50`).
fn tick_refrigerator(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            out.active_message_id = Some(0);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_A) != 0 {
                match act1_interact_hospital_refrigerator(true, flags, inventory) {
                    Act1RefrigeratorOutcome::OpenedWithMaria => {
                        out.active_message_id = None;
                        out.requested_demo = Some(47);
                        p.locked = false;
                        out.finished = true;
                    }
                    Act1RefrigeratorOutcome::TooHeavyAlone => {
                        p.flag_set = false;
                        out.active_message_id = Some(2);
                        p.step = 2;
                        out.finished = false;
                    }
                    Act1RefrigeratorOutcome::Declined | Act1RefrigeratorOutcome::AlreadyOpened => {
                        p.flag_set = false;
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    }
                }
            } else if (down & PROG_KEY_B) != 0 {
                let _ = act1_interact_hospital_refrigerator(false, flags, inventory);
                p.flag_set = false;
                out.active_message_id = None;
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        2 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            out.active_message_id = None;
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 26 `#5` (`sh2pc.exe` `0x00588c90`): Otherworld Elevator Panel + Trick-or-Treat Radio Quiz
/// (`0x00588ff0..0x005893ba`: `from_basement && flag(15) && !flag(232)` -> stream `0xeacb`,
/// 42 subtitle windows `32..=73` at `0x008d5618`, sets `flag(232)` at `0x00589389` before floor
/// transition; note `0x005892b9` also preloads/fires `demo_no = 46` `quiz.dds` for the radio quiz
/// camera beat, registered in `cutscene/catalog_act1b.rs`).
#[allow(clippy::too_many_arguments)]
fn tick_otherworld_elevator_with_quiz(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    enable_sh2ee_world_fixes: bool,
    flags: &mut EventFlags,
    inventory: &InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    out: &mut ProgTickOut,
) -> bool {
    if p.step == 3 {
        p.locked = true;
        let skip = (down & (PROG_KEY_A | PROG_KEY_B)) != 0 && p.timer > 0.0;
        p.timer += dt.max(0.0) * 30.0;
        let (active_msg, finished) = act1_step_elevator_radio_quiz(p.timer, skip, flags);
        out.active_message_id = active_msg.map(i32::from);
        if finished {
            out.active_message_id = None;
            p.locked = false;
            out.finished = true;
        } else {
            out.finished = false;
        }
        return true;
    }

    let handled = elevator::tick_elevator_panel_prog(
        p,
        down,
        dt,
        ElevatorKind::HospitalOtherworld,
        ElevatorFloor::Basement1,
        enable_sh2ee_world_fixes,
        flags,
        inventory,
        overlay,
        active_elevator,
        out,
    );
    if !handled {
        return false;
    }

    let traveling = flags.get(FLAG_ELEVATOR_DEST_1F)
        || flags.get(FLAG_ELEVATOR_DEST_2F)
        || flags.get(FLAG_ELEVATOR_DEST_3F);
    if out.finished && traveling && act1_should_trigger_elevator_radio_quiz(true, flags) {
        out.sound_effects.push(ACT1_STREAM_TRICK_OR_TREAT_RADIO);
        p.locked = true;
        p.timer = 0.0;
        p.step = 3;
        out.finished = false;
    }
    true
}
