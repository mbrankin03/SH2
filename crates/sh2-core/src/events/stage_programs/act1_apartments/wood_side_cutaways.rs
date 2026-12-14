//! Wood Side Apartments (`Stages 6..=7`) cutaway `ev_prog` handlers (`sh2pc.exe` verified 1:1):
//! - Stage 6 `#3` (`0x0059cd30`): 1F tourist brochure (`data/pic/apt/p_tourist.tex`, `msg 1`, `msg 0`).
//! - Stage 7 `#2` (`0x00599f90`): Room 208 clock memo (`clock_memo.tex` / `clock_memo_2.tex`,
//!   riddle-branched `flag 75`/`78`, `msg 4`, `msg 9`/`5`).
//! - Stage 7 `#16, #17, #18` (`0x0059b360`, `0x0059b560`, `0x0059b760`): Ending hint memos
//!   (`data/pic/apt/p_endhint.tex`, `msg 26`, `msg 27`/`28`/`29`).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::super::{EventFlags, ProgContext};
use super::super::cutaway_helpers::{tick_cutaway_msg_prog, CutawayMsgSpec};
use super::super::ProgTickOut;

/// Dispatches Wood Side Apartments (`Stages 6..=7`) pure cutaway `ev_prog` handlers.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_wood_side_cutaways(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 6 #3 (`sh2pc.exe` `0x0059cd30`): Wood Side 1F tourist brochure (`p_tourist.tex`
        // at `0x007cf498`, `anim 0x65`, `pre_msg 1`, dimmed `post_msg 0`).
        (6, 3) => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "apt_p_tourist",
                    pre_msg: Some(1),
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(0),
                    pickup_anim: Some(0x0065),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        // Stage 7 #2 (`sh2pc.exe` `0x00599f90`): Room 208 clock riddle memo:
        // - `0x00599fd3`: `pre_msg 4` (Cancel clears `DAT_01f7a954 = 0` and exits without cutaway).
        // - `0x0059a015..0x0059a10b`: branches on `riddle_level` (`0x01dbbff5`):
        //   - Easy (`0`): `data/pic/apt/clock_memo_2.tex` (`0x007cf3a8`), sets `flag(75)`, `msg 9`.
        //   - Normal/Hard/Extra (`>0`): `data/pic/apt/clock_memo.tex` (`0x007cf398`), sets `flag(78)`, `msg 5`.
        (7, 2) => {
            let (pic, post_msg, done_flags): (&'static str, i32, &'static [usize]) =
                if riddle == RiddleDifficulty::Easy {
                    ("apt_clock_memo_2", 9, &[75])
                } else {
                    ("apt_clock_memo", 5, &[78])
                };
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic,
                    pre_msg: Some(4),
                    cancel_aborts_pre_msg: true,
                    post_msg: Some(post_msg),
                    pickup_anim: Some(0x0065),
                    pre_item_get: None,
                    complete_flags: done_flags,
                },
            );
            true
        }
        // Stage 7 #16..=#18 (`sh2pc.exe` `0x0059b360`, `0x0059b560`, `0x0059b760`): Wood Side 2F
        // ending hint notes (`data/pic/apt/p_endhint.tex` at `0x007cf458`, `anim 0x65`,
        // `pre_msg 26` / `0x1a`, dimmed `post_msg 27` / `28` / `29`).
        (7, 16..=18) => {
            let post_msg = match p.prog_no {
                16 => 27,
                17 => 28,
                _ => 29,
            };
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "apt_p_endhint",
                    pre_msg: Some(26),
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(post_msg),
                    pickup_anim: Some(0x0065),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        _ => false,
    }
}
