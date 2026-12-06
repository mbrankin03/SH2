//! *Born from a Wish* Baldwin Mansion 2F/Attic, Basement & Blue Creek (`Stages 56..=58`)
//! bespoke `ev_prog` handlers.
//!
//! Verified 1:1 against retail PC `sh2pc.exe`:
//! - Stage 56 `#1` (`0x00570f50`): `demo_no 100` (`henjee.dds`), post-pose `0x008c358c` yaw `1.852627`,
//!   sets `flag 2436` (`0x01f7ab10 |= 0x10` at `0x00570fd1`).
//! - Stage 56 `#2` (`0x00571050`): `demo_no 101` (`no_answer.dds`), post-pose `0x008c35d4` yaw `-2.3561945`.
//! - Stage 56 `#6` (`0x00571160`): Attic candle lighting — SE `0x4293`, `flag 710` (`0x01f7aa38 |= 0x40`),
//!   pose `0x008c35f4` yaw `PI/2`.
//! - Stage 56 `#7` (`0x005711a0`): Birthday Card cutaway (`add_p_birthday`, `0x007db6f8`), msg `36`,
//!   then `EvSubItemGet(0x54 = 84, 0x25 = 37)` (`0x00571345`).
//! - Stage 56 `#8` (`0x00571410`): Encyclopedia cutaway (`add_p_zukan`, `0x007db738`), SE `0x428f`, msg `38`.
//! - Stage 56 `#9` (`0x00571620`): Positional SE `0x428d` at `0x008c3604` `(22000.0, 0.0, 56700.0)`.
//! - Stage 56 `#10` (`0x00571640`): Positional SE `0x428e` at `(20000.0, 0.0, 56700.0)`.
//! - Stage 56 `#11` (`0x00571690`): Voice `0xeaf1` (`60145`).
//! - Stage 56 `#12` (`0x005716b0`): Voice `0xeaf2` (`60146`).
//! - Stage 56 `#13` (`0x005716d0`): Lock + `shSdCall(0x3f4)` + voice `0xeaf3` (`60147`, msg `57`) +
//!   3.0 s timer (`0x0062ede0`) or confirm + `shSdCall(0x3f4)`.
//! - Stage 57 `#1` (`0x00570da0`): Basement ladder/door crouch (`0x4e21`) + msg `0`.
//! - Stage 58 `#2` (`0x00570c80`): Blue Creek gate — lock + `flag 1698` (`0x01f7aab4 |= 4`) +
//!   positional SE `0x4a3c` at `0x008c24a4` `(99584.99, -500.0, -12452.445)` + msg `3`.

use std::f32::consts::FRAC_PI_2;

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{FLAG_WISH_BIRTHDAY_CARD_FOUND, ITEM_BIRTHDAY_CARD};
use crate::events::sub::SE_ID_ITEM_GET;
use crate::events::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use crate::inventory::InventoryManager;

use super::super::ProgTickOut;
use super::mansion_1f::SE_WISH_BOOK_OPEN;

/// Post-cutscene pose after `demo_no 100` (`henjee.dds`, `sh2pc.exe` `0x008c358c` / `0x00570f94`).
pub const S56_POST_HENJEE_POS: [f32; 3] = [18031.8, -2000.0, 58766.5];
/// Post-cutscene yaw after `demo_no 100` (`sh2pc.exe` `0x00570f94`: `0x3fed22e2`).
pub const S56_POST_HENJEE_YAW: f32 = 1.852_627;
/// Post-cutscene pose after `demo_no 101` (`no_answer.dds`, `sh2pc.exe` `0x008c35d4` / `0x00571090`).
pub const S56_POST_NO_ANSWER_POS: [f32; 3] = [17853.1, -2000.0, 58846.5];
/// Post-cutscene yaw after `demo_no 101` (`sh2pc.exe` `0x00571090`: `0xc016cbe4` = `-3*PI/4`).
pub const S56_POST_NO_ANSWER_YAW: f32 = -2.356_194_5;
/// Maria pose after lighting the attic candle (`sh2pc.exe` `0x008c35f4` / `0x0057117c`).
pub const S56_CANDLE_POSE_POS: [f32; 3] = [58057.3, -2000.0, -17676.0];
/// Maria yaw after lighting the attic candle (`sh2pc.exe` `0x0057117c`: `0x3fc90fdb` = `PI/2`).
pub const S56_CANDLE_POSE_YAW: f32 = FRAC_PI_2;
/// Attic candle lighting SE (`sh2pc.exe` `0x00571167`: `push 0x4293`).
pub const SE_WISH_CANDLE_LIGHT: u32 = 0x4293;
/// Stage 56 `#9` positional SE `0x428d` & world position (`sh2pc.exe` `0x00571620`, `0x008c3604`).
pub const SE_WISH_S56_AMBIENT_A: u32 = 0x428d;
pub const POS_WISH_S56_AMBIENT_A: [f32; 3] = [22000.0, 0.0, 56700.0];
/// Stage 56 `#10` positional SE `0x428e` & world position (`sh2pc.exe` `0x00571640`).
pub const SE_WISH_S56_AMBIENT_B: u32 = 0x428e;
pub const POS_WISH_S56_AMBIENT_B: [f32; 3] = [20000.0, 0.0, 56700.0];
/// Stage 56 `#11/#12/#13` Ernest offscreen voice streams (`sh2pc.exe` `0x00571692`/`0x005716b2`/`0x00571765`).
pub const VOICE_WISH_ERNEST_1: u32 = 0xeaf1;
pub const VOICE_WISH_ERNEST_2: u32 = 0xeaf2;
pub const VOICE_WISH_ERNEST_3: u32 = 0xeaf3;
/// Stage 56 `#13` BGM/SE duck call (`sh2pc.exe` `0x00571700` & `0x005717e6`: `push 0x3f4`).
pub const SE_WISH_S56_VOICE_GATE: u32 = 0x03f4;
/// Stage 56 `#13` voice wait duration (`sh2pc.exe` `0x005717af`: `fcomp [0x0062ede0]` = `3.0`).
pub const S56_VOICE_WAIT_SECS: f32 = 3.0;
/// Stage 56 `#1` completion bit (`sh2pc.exe` `0x00570fd1`: `0x01f7ab10 |= 0x10` = flag `2436`).
pub const FLAG_WISH_ERNEST_2F_TALKED: usize = 2436;
/// Stage 58 `#2` Blue Creek door flag (`sh2pc.exe` `0x00570ced`: `0x01f7aab4 |= 4` = flag `1698`).
pub const FLAG_WISH_BLUE_CREEK_DOOR: usize = 1698;
/// Stage 58 `#2` positional SE `0x4a3c` & world position (`sh2pc.exe` `0x00570cf5`, `0x008c24a4`).
pub const SE_WISH_BLUE_CREEK_DOOR: u32 = 0x4a3c;
pub const POS_WISH_BLUE_CREEK_DOOR: [f32; 3] = [99584.99, -500.0, -12452.445];

/// Handles Stages `56..=58` bespoke `ev_prog` coroutines.
///
/// Returns `false` for pure `StaticProgSpec` programs (`(56,3)` White Board, `(56,4)` Acacia Key
/// SE `0x4a3b`, `(56,5)` Matches, `(58,1)` Blue Creek Map, `(58,3)` White Liquid) so
/// `tick_static_prog_spec` executes them 1:1.
pub(super) fn tick(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    let dismissed = (down & (PROG_KEY_A | PROG_KEY_B)) != 0;
    match (p.stage, p.prog_no) {
        // Stage 56 #1 (`0x00570f50`): Ernest 2F first dialogue (`demo_no 100` `henjee.dds`).
        (56, 1) => {
            flags.set(FLAG_WISH_ERNEST_2F_TALKED, true);
            out.requested_demo = Some(100);
            out.requested_demo_post_pose = Some((S56_POST_HENJEE_POS, S56_POST_HENJEE_YAW));
            out.finished = true;
            true
        }
        // Stage 56 #2 (`0x00571050`): Ernest 2F no answer (`demo_no 101` `no_answer.dds`).
        (56, 2) => {
            out.requested_demo = Some(101);
            out.requested_demo_post_pose = Some((S56_POST_NO_ANSWER_POS, S56_POST_NO_ANSWER_YAW));
            out.finished = true;
            true
        }
        // Stage 56 #6 (`0x00571160`): Attic candlestick lighting — SE `0x4293`, `flag 710`, yaw `PI/2`.
        (56, 6) => {
            out.sound_effects.push(SE_WISH_CANDLE_LIGHT);
            flags.set(FLAG_WISH_BIRTHDAY_CARD_FOUND, true);
            out.player_teleport = Some((S56_CANDLE_POSE_POS, S56_CANDLE_POSE_YAW));
            out.finished = true;
            true
        }
        // Stage 56 #7 (`0x005711a0`): Birthday Card cutaway (`add_p_birthday`) + msg `36` +
        // `EvSubItemGet(84, 37)`.
        (56, 7) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x4e21);
                    overlay.set_picture(Some("add_p_birthday"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if dismissed {
                        out.active_message_id = Some(36);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if dismissed {
                        overlay.set_picture(None, flags);
                        inventory.item_get_now(ITEM_BIRTHDAY_CARD);
                        out.sound_effects.push(SE_ID_ITEM_GET);
                        out.deleted_item_model = Some(0x0748);
                        out.active_message_id = Some(37);
                        p.step = 3;
                    }
                    out.finished = false;
                }
                3 => {
                    if dismissed {
                        out.active_message_id = None;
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
            true
        }
        // Stage 56 #8 (`0x00571410`): Encyclopedia cutaway (`add_p_zukan`) + SE `0x428f` + msg `38`.
        (56, 8) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("add_p_zukan"), flags);
                    out.sound_effects.push(SE_WISH_BOOK_OPEN);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if dismissed {
                        out.active_message_id = Some(38);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if dismissed {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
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
            true
        }
        // Stage 56 #9 (`0x00571620`): Positional SE `0x428d` at `(22000.0, 0.0, 56700.0)`.
        (56, 9) => {
            out.positional_sound_effects
                .push((SE_WISH_S56_AMBIENT_A, POS_WISH_S56_AMBIENT_A));
            out.finished = true;
            true
        }
        // Stage 56 #10 (`0x00571640`): Positional SE `0x428e` at `(20000.0, 0.0, 56700.0)`.
        (56, 10) => {
            out.positional_sound_effects
                .push((SE_WISH_S56_AMBIENT_B, POS_WISH_S56_AMBIENT_B));
            out.finished = true;
            true
        }
        // Stage 56 #11 (`0x00571690`): Ernest offscreen voice `0xeaf1`.
        (56, 11) => {
            out.sound_effects.push(VOICE_WISH_ERNEST_1);
            out.finished = true;
            true
        }
        // Stage 56 #12 (`0x005716b0`): Ernest offscreen voice `0xeaf2` + msg `56` (`0x38`).
        (56, 12) => {
            out.sound_effects.push(VOICE_WISH_ERNEST_2);
            out.active_message_id = Some(56);
            out.finished = true;
            true
        }
        // Stage 56 #13 (`0x005716d0`): Lock + `0x3f4` + voice `0xeaf3` (msg `57`) + 3.0s/confirm + `0x3f4`.
        (56, 13) => {
            match p.step {
                0 => {
                    p.locked = true;
                    p.timer = 0.0;
                    out.sound_effects.push(SE_WISH_S56_VOICE_GATE);
                    out.sound_effects.push(VOICE_WISH_ERNEST_3);
                    out.active_message_id = Some(57);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    p.timer += dt.max(0.0);
                    if p.timer >= S56_VOICE_WAIT_SECS || dismissed {
                        out.active_message_id = None;
                        out.sound_effects.push(SE_WISH_S56_VOICE_GATE);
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
            true
        }
        // Stage 57 #1 (`0x00570da0`): Basement ladder/door crouch `0x4e21` + msg `0`.
        (57, 1) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x4e21);
                    out.active_message_id = Some(0);
                    p.step = 1;
                    out.finished = false;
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
            true
        }
        // Stage 58 #2 (`0x00570c80`): Blue Creek gate — lock, `flag 1698`, pos SE `0x4a3c`, msg `3`.
        (58, 2) => {
            match p.step {
                0 => {
                    p.locked = true;
                    flags.set(FLAG_WISH_BLUE_CREEK_DOOR, true);
                    out.positional_sound_effects
                        .push((SE_WISH_BLUE_CREEK_DOOR, POS_WISH_BLUE_CREEK_DOOR));
                    out.active_message_id = Some(3);
                    p.step = 1;
                    out.finished = false;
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
            true
        }
        _ => false,
    }
}
