//! Act 1A Blue Creek Apartments & Wood Side Courtyard (`Stages 10..=13`) bespoke `ev_prog` handlers.
//!
//! Disassembled 1:1 from retail `sh2pc.exe` (`0x00595810..0x00598c80`):
//! - Stage 10 `#1` (`0x005986a0`): Blue Creek Room 105 5-Hole Coin Desk inspect (`apt_p_desk_coin`, `flag 609`).
//! - Stage 10 `#2` (`0x00598a60`): Blue Creek Room 105 5-Hole Coin Desk interactive puzzle (`tick_coin_desk`).
//! - Stage 11 `#5` (`0x00597540`): Blue Creek Room 203 Toilet Wallet (`EvProgWalletInToilet`, `demo 17` `kitanai`).
//! - Stage 11 `#6` (`0x005977d0`): Blue Creek Room 203 Toilet Wallet re-examine (`EvProgWalletOutToilet`, `msg 4`).
//! - Stage 11 `#7` (`0x00597930`): Blue Creek Room 203 Safe Dial (`tick_safe_dial`).
//! - Stage 12 `#5` (`0x00596050`): Blue Creek Stairwell PH Boss intro (`demo 19` `ap_boss`, spawns Boss PH & Lying Figure).
//! - Stage 12 `#6` (`0x005962f0`): Blue Creek Stairwell water drain SE `0x2716`.
//! - Stage 12 `#7` (`0x00596310`): Blue Creek Stairwell post-boss PH retreat & water drain (`flags 148, 149`).
//! - Stage 13 `#2` (`0x00595810`): Wood Side Courtyard Trash Chute `Coin [Old Man]` (`item 51`, `flags 96, 118`).
//! - Stage 13 `#4`/`#5` (`0x00595bc0`/`0x00595d80`): Courtyard Fire-Escape jump (`demo 16` `tobira_a`/`tobira_b`/`tobira_c`).

use crate::campaign::{ScriptedEnemyDespawn, ScriptedEnemySpawn};
use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::{
    act1_interact_toilet_wallet, act1_pickup_old_man_coin_courtyard,
    ACT1_FLAG_CANNED_JUICE_DROPPED, ACT1_FLAG_WALLET_PULLED_FROM_TOILET,
};
use crate::events::{EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B};
use crate::inventory::InventoryManager;

use super::super::cutaway_helpers::{tick_cutaway_msg_prog, CutawayMsgSpec};
use super::super::{puzzles_act1, ProgTickOut};

/// Blue Creek Stairwell PH Boss (`0x0208`, `sub_type = 6`) spawn position (`sh2pc.exe` `0x008df310`).
const STAIR_PH_BOSS_POS_MM: [f32; 3] = [99_846.15, -2_202.74, -100_531.95];
/// Blue Creek Stairwell PH Boss spawn yaw (`sh2pc.exe` `0x008df324`).
const STAIR_PH_BOSS_YAW_RAD: f32 = -1.374_44;
/// Blue Creek Stairwell Lying Figure (`0x0200`, `sub_type = 13`) spawn position (`sh2pc.exe` `0x008df330`).
const STAIR_SCU_POS_MM: [f32; 3] = [100_242.95, -1_731.02, -100_380.95];
/// Blue Creek Stairwell water drain SE (`sh2pc.exe` `0x005962f6`).
const SE_STAIR_WATER_DRAIN: u32 = 0x2716;
/// Blue Creek 2F Room 209 locked-door SE (`sh2pc.exe` `0x00596a7b`).
const SE_BLUE_CREEK_ROOM209_LOCKED: u32 = 0x4a3c;
/// Blue Creek 2F Room 209 locked-door 3D SE position (`sh2pc.exe` `.data` `0x008dfa7c`).
const BLUE_CREEK_ROOM209_SE_POS_MM: [f32; 3] = [99_584.99, -500.0, -12_452.445];
/// Blue Creek 2F Room 209 locked-door map mark flag (`sh2pc.exe` `0x00596a73`: `0x01f7aab4 |= 0x4`,
/// `(0x01f7aab4 - 0x01f7a9e0) * 8 + 2 = 1698`).
const FLAG_BLUE_CREEK_ROOM209_LOCKED_MARK: usize = 1698;

/// Bespoke interactive handlers for Blue Creek Apartments & Courtyard (`Stages 10..=13`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_blue_creek_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 10 #7 (`sh2pc.exe` `0x00598300`): Blue Creek 1F family photo cutaway
        // (`data/pic/apt/p_family.tex` at `0x007cf468`, crouch `0x4e21`, `pre_msg 0`).
        (10, 7) => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "apt_p_family",
                    pre_msg: Some(0),
                    cancel_aborts_pre_msg: false,
                    post_msg: None,
                    pickup_anim: Some(0x4e21),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        // Stage 10 #1 (`0x005986a0`): Blue Creek Room 105 5-Hole Coin Desk inspect (`flag 609`).
        // Matches `EvSubPictureDisplay` (`SLUS_202.28` `0x001aca00` / `sh2pc.exe` `0x004a3600`):
        // step `0` opens unobstructed cutaway, step `1` waits for Confirm/Cancel to display riddle
        // message (`1`/`2`/`3`), step `2` dismisses message & closes cutaway.
        (10, 1) => {
            match p.step {
                0 => {
                    p.locked = true;
                    flags.set(609, true);
                    overlay.set_picture(Some("apt_p_desk_coin"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        let riddle_msg = match riddle {
                            RiddleDifficulty::Easy => 1,
                            RiddleDifficulty::Normal => 2,
                            RiddleDifficulty::Hard | RiddleDifficulty::Extra => 3,
                        };
                        out.active_message_id = Some(riddle_msg);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 10 #2 (`0x00598a60` / `0x00597cd0`): Blue Creek Room 105 5-Hole Coin Desk puzzle.
        (10, 2) => {
            puzzles_act1::tick_coin_desk(p, down, flags, inventory, overlay, riddle, out);
            true
        }
        // Stage 11 #1 (`sh2pc.exe` `0x00596a40..0x00596b64`): Blue Creek 2F Room 209 locked door
        // & attached note (`ap96`, `Event_List` `flag_set = 111` Memo; retail SH2 has no 2D
        // cutaway `.tex` for this note):
        // - Step `0` (`0x00596a58`): lock player (`FUN_005389c0`), set locked-door map mark
        //   `flag(1698)` (`0x01f7aab4 |= 0x4`), play 3D SE `0x4a3c` at `0x008dfa7c`, show
        //   `common_msg[4]` (`FUN_00480800(&0x01f4f380, 4)`).
        // - Step `1` (`0x00596ab1`, `ev_step = 0x1e`): wait for `fontGetStatus() == -2` (Confirm
        //   or Cancel); on dismiss clear `common_msg[4]` and advance to `stage_apart_w2f_msg[0]`
        //   ("There's a note stuck on the door."). Note: `DAT_01f7ae84` checked at `0x00596abb` is
        //   the enemy-damage interrupt flag (`FUN_0048ba20`), not Cancel.
        // - Step `2` (`0x00596b00`, `ev_step = 0x1f`): `EvSubMessage(0)` -> advance to
        //   `stage_apart_w2f_msg[1]` (full Room 209 note text).
        // - Step `3` (`0x00596b25`, `ev_step = 0x20`): `EvSubMessage(1)` -> unlock player
        //   (`0x00596b4e`) and finish so `StageProgramRunner` commits `flag(111)` (Memo).
        (11, 1) => {
            match p.step {
                0 => {
                    p.locked = true;
                    flags.set(FLAG_BLUE_CREEK_ROOM209_LOCKED_MARK, true);
                    out.positional_sound_effects
                        .push((SE_BLUE_CREEK_ROOM209_LOCKED, BLUE_CREEK_ROOM209_SE_POS_MM));
                    out.active_common_message_id = Some(4);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_common_message_id = None;
                        out.active_message_id = Some(0);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = Some(1);
                        p.step = 3;
                    }
                    out.finished = false;
                }
                3 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 11 #5 (`sh2pc.exe` `0x00597540..0x00597787`): Blue Creek Room 203 Toilet Wallet
        // (`EvProgWalletInToilet`, `demo 17` `kitanai`):
        // - Step `0` (`0x0059755b`): lock player, standing anim `0x65`, show `EvSubQuestion(2)` (`0x005975a0`).
        // - Step `1` (`0x005975ae`):
        //   - Yes (`PROG_KEY_A`, `0x005975ec..0x00597636`): clear `msg 2` and play `kitanai.dds`
        //     (`demo 17`) BEFORE setting `flag(102)` or displaying the safe combination (`msg 3`).
        //   - No (`PROG_KEY_B`, `0x005975cb`): clear `msg 2`, cancel `p.flag_set`, unlock & finish.
        // - Step `2` (resumes on the first `ActiveGameplay` tick after `kitanai.dds` finishes or
        //   skips; `0x005976c9..0x00597716`): display the wallet safe-code message (`msg 3`) via
        //   `0x004a2870` while keeping `flag(102)` unset until dismissal.
        // - Step `3` (`0x0059771b..0x00597787`): on A/B dismiss (`0x0047ed70 != -1`), clear message,
        //   set `flag(102)` (`0x1f7a9ec |= 0x40` at `0x00597734`), unlock player, finish.
        (11, 5) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = Some(2);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = None;
                        out.requested_demo = Some(17);
                        p.step = 2;
                        out.finished = false;
                    } else if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        p.flag_set = false;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                2 => {
                    p.locked = true;
                    let msg_id = if flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET) {
                        4
                    } else {
                        3
                    };
                    out.active_message_id = Some(msg_id);
                    p.step = 3;
                    out.finished = false;
                }
                3 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        flags.set(ACT1_FLAG_WALLET_PULLED_FROM_TOILET, true);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 11 #6 (`0x005977d0`): Blue Creek Room 203 Toilet Wallet re-examine (`msg 4`).
        (11, 6) => {
            match p.step {
                0 => {
                    p.locked = true;
                    let res = act1_interact_toilet_wallet(true, riddle, puzzle, flags);
                    out.active_message_id = Some(i32::from(res.message_id));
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
                _ => out.finished = true,
            }
            true
        }
        // Stage 11 #7 (`0x00597930` / `0x005971a0`): Blue Creek Room 203 Safe Dial.
        (11, 7) => {
            puzzles_act1::tick_safe_dial(p, down, flags, puzzle, inventory, overlay, out);
            true
        }
        // Stage 12 #5 (`0x00596050`): Blue Creek Stairwell PH Boss intro (`demo 19` `ap_boss`,
        // clears `DAT_0079b830 = 0` at `0x00596076`).
        (12, 5) => {
            out.requested_demo = Some(19);
            out.sound_effects.push(0x03f4);
            out.sound_effects.push(0xeae3);
            out.set_can_quicksave = Some(false);
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0208,
                id: 8,
                position_mm: STAIR_PH_BOSS_POS_MM,
                yaw_rad: STAIR_PH_BOSS_YAW_RAD,
                sub_type: 6,
            });
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0200,
                id: 9,
                position_mm: STAIR_SCU_POS_MM,
                yaw_rad: 0.0,
                sub_type: 13,
            });
            out.finished = true;
            true
        }
        // Stage 12 #6 (`0x005962f0`): Blue Creek Stairwell water drain SE `0x2716`.
        (12, 6) => {
            out.sound_effects.push(SE_STAIR_WATER_DRAIN);
            out.finished = true;
            true
        }
        // Stage 12 #7 (`0x00596310`): Blue Creek Stairwell post-boss PH retreat & water drain
        // (restores `DAT_0079b830 = 1` at `0x00596365`).
        // Retail `0x005963d5` sets `flag(147)` (`0x1f7a9f0 |= 0x80000`), triggering `HH_Class_Water_30`
        // (`SLUS_202.28` `0x00267940:534`, `sh2pc.exe` `0x004e317f`) to drain the flooded stairwell
        // at `150.0` mm/s down to `1700.0` mm before raising `flag(148)` (`0x1f7a9f0 |= 0x100000`).
        // `flag(149)` is raised separately by the Room `0x21` all-time hook (`0x005964d7..0x005964f4`)
        // when `flag(148) && !flag(149)`.
        (12, 7) => {
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: 0x0208,
                id: 8,
            });
            out.sound_effects.push(0x4a4f);
            out.sound_effects.push(0x3e95);
            flags.set(147, true);
            out.set_can_quicksave = Some(true);
            out.finished = true;
            true
        }
        // Stage 13 #2 (`0x00595810`): Courtyard Trash Chute `Coin [Old Man]` cutaway & pickup (`item 51`).
        // Matches `EvSubPictureDisplay` (`SLUS_202.28` `0x001aca00` / `sh2pc.exe` `0x004a3600`):
        // step `0` opens unobstructed cutaway, step `1` waits for Confirm/Cancel to award coin/show
        // message (`7` or `0`), step `2` dismisses message & closes cutaway.
        (13, 2) => {
            match p.step {
                0 => {
                    p.locked = true;
                    let pic = if flags.get(ACT1_FLAG_CANNED_JUICE_DROPPED) {
                        "apt_p_dust_out_coin"
                    } else {
                        "apt_p_dust_out"
                    };
                    overlay.set_picture(Some(pic), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        if act1_pickup_old_man_coin_courtyard(flags, inventory) {
                            out.active_message_id = Some(7);
                        } else {
                            out.active_message_id = Some(0);
                            p.flag_set = false;
                        }
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 13 #4 (`sh2pc.exe` `0x00595bc0..0x00595d48`, Wood Side -> Blue Creek):
        // - First crossing (`!flag(97)`, `0x01f7a9ec & 2 == 0` at `0x00595c24`):
        //   plays `tobira_a.dds` (`0x008dea1c`) -> `EvSubMessage(4)` (`0x00595c9a`, *"There is no
        //   fire escape outside the door."*) -> `tobira_b.dds` (`0x008dea44`) -> sets `flag(97)`.
        //   (Note: `0x00595c5f..0x00595c84` short-circuits to step `0xd` if the player cancels
        //   `tobira_a` mid-cutscene; `StageProgramRunner` does not yet receive a cutscene-skipped
        //   signal so step `1` always proceeds to `EvSubMessage(4)` after `tobira_a` returns.)
        // - Repeat crossing (`flag(97)` already set): plays `tobira_b.dds` directly (`SH2-353`).
        (13, 4) => {
            match p.step {
                0 => {
                    p.locked = true;
                    if !flags.get(97) {
                        out.requested_demo = Some(16);
                        out.requested_demo_id = Some("tobira_a");
                        p.step = 1;
                        out.finished = false;
                    } else {
                        out.requested_demo = Some(16);
                        out.requested_demo_id = Some("tobira_b");
                        p.locked = false;
                        out.finished = true;
                    }
                }
                1 => {
                    out.active_message_id = Some(4);
                    p.step = 2;
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        out.requested_demo = Some(16);
                        out.requested_demo_id = Some("tobira_b");
                        flags.set(97, true);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 13 #5 (`sh2pc.exe` `0x00595d80..0x00595e79`, Blue Creek -> Wood Side):
        // Plays `tobira_c.dds` (`0x008dea98`, `demo_no = 16`, `stream_no = 60124`, `stream_start = 18`).
        (13, 5) => {
            out.requested_demo = Some(16);
            out.requested_demo_id = Some("tobira_c");
            out.finished = true;
            true
        }
        _ => false,
    }
}
