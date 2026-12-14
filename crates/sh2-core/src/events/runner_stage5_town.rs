//! Stage 5 (`stg_town_east.c`, Silent Hill Town East) exploration & progression programs
//! `ev_prog[8..=11]`: Swamp Monument cutaway, Martin St Apartment Gate Key pickup, Wood Side
//! Apartments gate unlock, and Town East corpse memos.
//!
//! Disassembled 1:1 from retail `sh2pc.exe`:
//! - `ev_prog[8]` (`0x0059dc80`): Swamp Monument `EvSubPicture` (`p_swamp.tex` / `p_swamp2.tex`)
//! - `ev_prog[9]` (`0x0059dcd0`): Martin St corpse Apartment Gate Key `EvSubItemGet(0x1a, 0x12)`
//! - `ev_prog[10]` (`0x0059dcf0`): Wood Side Apartments gate `EvSubItemUse(0x1a, 0x13, 0x4076, ...)`
//! - `ev_prog[11]` (`0x0059dd10`): Town East corpse memo reader (`EvSubMessage` `0x14..=0x1b`)

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::stage_programs::ProgTickOut;
use super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B, SE_ID_ITEM_GET};

/// Retail inventory item ID for Apartment Gate Key (`0x1a` = `26`, `sh2pc.exe` `0x0059dce5`
/// `ev_prog[9]` `EvSubItemGet(0x1a, 0x12)` and `0x0059dd00` `ev_prog[10]` `EvSubItemUse`).
pub const STG5_ITEM_APARTMENT_GATE_KEY: u8 = 0x1a;

/// Stage 5 `stage_town_east_msg_e.mes` index `0x12` (`18`, `sh2pc.exe` `0x0059dce3`):
/// Apartment Gate Key pickup message at the Martin St corpse (`cb18`).
pub const STG5_MSG_APARTMENT_GATE_KEY_GET: i32 = 0x12;

/// Stage 5 `stage_town_east_msg_e.mes` index `0x13` (`19`, `sh2pc.exe` `0x0059dcfe`):
/// Wood Side Apartments gate unlock message (`EvSubItemUse`).
pub const STG5_MSG_APARTMENT_GATE_UNLOCK: i32 = 0x13;

/// Retail 3D positional SE ID played when unlocking the Wood Side Apartments gate (`0x4076`,
/// `sh2pc.exe` `0x0059dcf9` `ev_prog[10]`).
pub const STG5_SE_APARTMENT_GATE_UNLOCK: u32 = 0x4076;

/// World position `[x, y, z]` in PS2 mm for the Wood Side Apartments gate unlock SE (`sh2pc.exe`
/// `0x008e6d38`: `0xc7d1b97a, 0xc431387b, 0x4579fbb2`, pushed at `0x0059dcf2`).
pub const STG5_APARTMENT_GATE_SE_POS: [f32; 3] = [
    f32::from_bits(0xc7d1_b97a),
    f32::from_bits(0xc431_387b),
    f32::from_bits(0x4579_fbb2),
];

/// Cutaway picture key for Swamp Monument default state (`sh2pc.exe` `0x007dcd18` -> `0x0065bb9c`
/// `"data/pic/out/p_swamp.tex"` at `0x0059dca2`).
pub const STG5_PIC_SWAMP_DEFAULT: &str = "out_p_swamp";

/// Cutaway picture key for Swamp Monument alternate state (`sh2pc.exe` `0x007dcd28` -> `0x0065bb80`
/// `"data/pic/out/p_swamp2.tex"` at `0x0059dc96`).
pub const STG5_PIC_SWAMP_ALT: &str = "out_p_swamp2";

/// Event flag `251` (`0x01f7a9fc` word `7` bit `27` `0x0800_0000`, `sh2pc.exe` `0x0059dc80`):
/// switches Swamp Monument cutaway from `p_swamp.tex` to `p_swamp2.tex`.
pub const STG5_FLAG_SWAMP_ALT_CONDITION: usize = 251;

/// Event flag `628` (`0x01f7aa2c` word `19` bit `20` `0x0010_0000`, `sh2pc.exe` `0x0059dc91`):
/// set when inspecting the alternate Swamp Monument (`p_swamp2.tex`).
pub const STG5_FLAG_SWAMP_ALT_SEEN: usize = 628;

/// Event flag `44` (`0x01f7a9e4` word `1` bit `12` `0x0000_1000`, `sh2pc.exe` `0x0059dcac`):
/// selects Swamp Monument message `5` (`flag(44)` set) vs `4` (`flag(44)` clear).
pub const STG5_FLAG_SWAMP_MONUMENT_SEEN: usize = 44;

/// Event flag `1510` (`0x01f7aa9c` word `47` bit `6` `0x40`, `sh2pc.exe` `0x0059dcd0`):
/// player previously checked the locked Wood Side Apartments gate.
pub const STG5_FLAG_APARTMENT_GATE_CHECKED: usize = 1510;

/// Event flag `1511` (`0x01f7aa9c` word `47` bit `7` `0x80`, `sh2pc.exe` `0x0059dcd9`):
/// map/memo update flag set in `ev_prog[9]` if `flag(1510)` is already set when grabbing the key.
pub const STG5_FLAG_APARTMENT_KEY_MAP_MARK: usize = 1511;

/// Stage 5 `ev_prog[11]` (`0x0059dd10`) corpse-memo trigger flag -> message ID table in exact
/// retail evaluation order (`0x0059de3a..0x0059dee5`):
/// - `flag(51)` (`0x01f7a9e4 & 0x0008_0000`) -> `msg 0x14` (`20`)
/// - `flag(53)` (`0x01f7a9e4 & 0x0020_0000`) -> `msg 0x15` (`21`)
/// - `flag(55)` (`0x01f7a9e4 & 0x0080_0000`) -> `msg 0x16` (`22`)
/// - `flag(57)` (`0x01f7a9e4 & 0x0200_0000`) -> `msg 0x17` (`23`)
/// - `flag(59)` (`0x01f7a9e4 & 0x0800_0000`) -> `msg 0x18` (`24`)
/// - `flag(611)` (`0x01f7aa2c & 0x0000_0008`) -> `msg 0x19` (`25`)
const STG5_CORPSE_MEMO_TABLE: [(usize, i32); 6] = [
    (51, 0x14),
    (53, 0x15),
    (55, 0x16),
    (57, 0x17),
    (59, 0x18),
    (611, 0x19),
];

/// Stage 5 `ev_prog[11]` (`0x0059dd9e`) flag `50` (`0x01f7a9e4 & 0x0004_0000`):
/// already-read bit for the first corpse memo (`flag(51)`).
const STG5_FLAG_CORPSE_MEMO_FIRST_READ: usize = 50;

/// Stage 5 `ev_prog[11]` (`0x0059ddc7..0x0059ddde`) already-read flags for corpse memos 2..=6:
/// - `0x01f7a9e4 & 0x0450_0000` -> flags `52` (bit 20), `54` (bit 22), `58` (bit 26)
/// - `0x01f7a9e7 & 0x01` -> flag `56` (word 1 bit 24)
/// - `0x01f7aa2c & 0x04` -> flag `610` (word 19 bit 2)
const STG5_CORPSE_MEMO_OTHER_READ_FLAGS: [usize; 5] = [52, 54, 56, 58, 610];

/// Stage 5 `ev_prog[11]` (`0x0059de14`) first-time intro message `0x1a` (`26`) when `flag(51)` is set.
const STG5_MSG_CORPSE_INTRO_FIRST: i32 = 0x1a;

/// Stage 5 `ev_prog[11]` (`0x0059de18`) first-time intro message `0x1b` (`27`) for other corpse memos.
const STG5_MSG_CORPSE_INTRO_OTHER: i32 = 0x1b;

/// Advances Stage 5 (`stg_town_east.c`) `ev_prog[8..=11]` (`sh2pc.exe` `0x0059dc80`, `0x0059dcd0`,
/// `0x0059dcf0`, `0x0059dd10`).
///
/// Returns `true` if `p.prog_no` was handled (`8..=11`), `false` otherwise.
pub(crate) fn tick_stage5_town_prog(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    let pressed = (down & (PROG_KEY_A | PROG_KEY_B)) != 0;
    match p.prog_no {
        // `ev_prog[8]` (`sh2pc.exe` `0x0059dc80`): Swamp Monument `EvSubPictureDisplay`
        // (`SLUS_202.28` `0x001aca00` / `sh2pc.exe` `FUN_004a3600` `0x004a3600`):
        // step `0` opens unobstructed cutaway, step `1` waits for Confirm/Cancel to display `msg 4/5`,
        // step `2` dismisses message & closes cutaway.
        8 => {
            match p.step {
                0 => {
                    p.locked = true;
                    let pic_key = if flags.get(STG5_FLAG_SWAMP_ALT_CONDITION) {
                        flags.set(STG5_FLAG_SWAMP_ALT_SEEN, true);
                        STG5_PIC_SWAMP_ALT
                    } else {
                        STG5_PIC_SWAMP_DEFAULT
                    };
                    overlay.set_picture(Some(pic_key), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if pressed {
                        // `sh2pc.exe` `0x0059dca7..0x0059dcb9`: `((flag[1] & 0x1000) | 0x4000) >> 12`
                        let msg_id = if flags.get(STG5_FLAG_SWAMP_MONUMENT_SEEN) {
                            5
                        } else {
                            4
                        };
                        out.active_message_id = Some(msg_id);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if pressed {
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
        // `ev_prog[9]` (`sh2pc.exe` `0x0059dcd0`): Martin St corpse Apartment Gate Key pickup
        // (`EvSubItemGet(0x1a, 0x12)` at `0x004a2440`).
        9 => {
            match p.step {
                0 => {
                    p.locked = true;
                    if flags.get(STG5_FLAG_APARTMENT_GATE_CHECKED) {
                        flags.set(STG5_FLAG_APARTMENT_KEY_MAP_MARK, true);
                    }
                    inventory.item_get_now(STG5_ITEM_APARTMENT_GATE_KEY);
                    out.sound_effects.push(SE_ID_ITEM_GET);
                    out.active_message_id = Some(STG5_MSG_APARTMENT_GATE_KEY_GET);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if pressed {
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
        // `ev_prog[10]` (`sh2pc.exe` `0x0059dcf0`): Wood Side Apartments gate unlock
        // (`EvSubItemUse(0x1a, 0x13, 0x4076, 0, 0x8e6d38, 1)` at `0x004a33b0`).
        10 => {
            match p.step {
                0 => {
                    p.locked = true;
                    inventory.item_lose(STG5_ITEM_APARTMENT_GATE_KEY);
                    out.positional_sound_effects
                        .push((STG5_SE_APARTMENT_GATE_UNLOCK, STG5_APARTMENT_GATE_SE_POS));
                    out.active_message_id = Some(STG5_MSG_APARTMENT_GATE_UNLOCK);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if pressed {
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
        // `ev_prog[11]` (`sh2pc.exe` `0x0059dd10`): Town East corpse memo inspection sequence.
        11 => {
            tick_stage5_corpse_memos(p, pressed, flags, out);
            true
        }
        _ => false,
    }
}

/// Advances `ev_prog[11]` (`sh2pc.exe` `0x0059dd10` jump table `0x0059df80`):
/// - Step `0`: lock player, evaluate intro (`0x1a`/`0x1b`) vs direct memo display (`0x14..=0x19`).
/// - Step `0x1e`: wait for intro message dismissal, then advance into active memo messages (`0x1f`).
/// - Step `0x1f`: sequentially display each flagged memo message (`p.work[0]` cursor `0..6`).
/// - Cleanup (`0x0059df59..0x0059df6a`): clear temporary memo trigger flags (`51, 53, 55, 57, 59,
///   611`), unlock player, and finish.
fn tick_stage5_corpse_memos(
    p: &mut ProgContext,
    pressed: bool,
    flags: &mut EventFlags,
    out: &mut ProgTickOut,
) {
    let finish_cleanup = |p: &mut ProgContext, flags: &mut EventFlags, out: &mut ProgTickOut| {
        for &(flag_idx, _) in &STG5_CORPSE_MEMO_TABLE {
            flags.set(flag_idx, false);
        }
        out.active_message_id = None;
        p.locked = false;
        p.step = 0x0d;
        out.finished = true;
    };

    let next_memo_from = |start_idx: usize, flags: &EventFlags| -> Option<(usize, i32)> {
        STG5_CORPSE_MEMO_TABLE
            .iter()
            .enumerate()
            .skip(start_idx)
            .find_map(|(idx, &(flag_idx, msg_id))| flags.get(flag_idx).then_some((idx, msg_id)))
    };

    match p.step {
        0 => {
            p.locked = true;
            p.work[0] = 0;
            // `sh2pc.exe` `0x0059dd97..0x0059de18`: decide whether to show first-time intro `0x1a`
            // (`flag(51) && !flag(50)`) or `0x1b` (`!flag(51) && none of flags 52/54/56/58/610`).
            let show_intro = if flags.get(51) {
                !flags.get(STG5_FLAG_CORPSE_MEMO_FIRST_READ)
            } else {
                !STG5_CORPSE_MEMO_OTHER_READ_FLAGS
                    .iter()
                    .any(|&f| flags.get(f))
            };
            if show_intro {
                let intro_msg = if flags.get(51) {
                    STG5_MSG_CORPSE_INTRO_FIRST
                } else {
                    STG5_MSG_CORPSE_INTRO_OTHER
                };
                out.active_message_id = Some(intro_msg);
                p.step = 0x1e;
                out.finished = false;
            } else if let Some((idx, msg_id)) = next_memo_from(0, flags) {
                p.work[0] = (idx + 1) as i32;
                out.active_message_id = Some(msg_id);
                p.step = 0x1f;
                out.finished = false;
            } else {
                finish_cleanup(p, flags, out);
            }
        }
        0x1e => {
            if pressed {
                if let Some((idx, msg_id)) = next_memo_from(0, flags) {
                    p.work[0] = (idx + 1) as i32;
                    out.active_message_id = Some(msg_id);
                    p.step = 0x1f;
                    out.finished = false;
                } else {
                    finish_cleanup(p, flags, out);
                }
            } else {
                out.finished = false;
            }
        }
        0x1f => {
            if pressed {
                let cursor = p.work[0].max(0) as usize;
                if let Some((idx, msg_id)) = next_memo_from(cursor, flags) {
                    p.work[0] = (idx + 1) as i32;
                    out.active_message_id = Some(msg_id);
                    out.finished = false;
                } else {
                    finish_cleanup(p, flags, out);
                }
            } else {
                out.finished = false;
            }
        }
        _ => finish_cleanup(p, flags, out),
    }
}
