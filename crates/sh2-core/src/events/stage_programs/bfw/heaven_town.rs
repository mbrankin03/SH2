//! *Born from a Wish* Heaven's Night & Town West/Ending (`Stages 53..=54`) bespoke `ev_prog` handlers.
//!
//! Verified 1:1 against retail PC `sh2pc.exe`:
//! - Stage 53 `#1`: `0x00573ef0` (`demo_no 99` `geki.dds`, post-pose `0x008c5ee4`, yaw `-PI/2`).
//! - Stage 54 `#1`: `0x00573890` (`demo_no 105` `nageru.dds` -> `end_wish.bik` -> `ClearDataRecordEnding(0x40)`
//!   at `0x00573b8b`, sets flag `728` = `0x01f7aa38 |= 0x0100_0000` at `0x00573b9f`).

use std::f32::consts::FRAC_PI_2;

use crate::events::{EventFlags, ProgContext};
use crate::inventory::InventoryManager;

use super::super::ProgTickOut;

/// Post-cutscene Maria spawn position after `demo_no 99` (`geki.dds`, `sh2pc.exe` `0x008c5ee4`).
pub const S53_POST_INTRO_POS: [f32; 3] = [59622.3, 0.0, 20308.75];
/// Post-cutscene Maria yaw after `demo_no 99` (`sh2pc.exe` `0x00574355`: `0xbfc90fdb` = `-PI/2`).
pub const S53_POST_INTRO_YAW: f32 = -FRAC_PI_2;
/// Flag `728` (`0x01f7aa38` bit `24`): Born from a Wish ending completed (`sh2pc.exe` `0x00573b9f`).
pub const FLAG_WISH_ENDING_COMPLETE: usize = 728;

/// Handles Stage `53..=54` bespoke `ev_prog` coroutines.
///
/// Returns `true` if `(p.stage, p.prog_no)` was handled, or `false` to fall through to
/// `BFW_SPECS` via `tick_static_prog_spec` (e.g. `(53, 2)` Chinese Cleaver `EvSubItemGetAndAnim`).
pub(super) fn tick(
    p: &mut ProgContext,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 53 #1: Born from a Wish start (`sh2pc.exe` `0x00573ef0`, `demo_no 99` `geki.dds`).
        (53, 1) => {
            if !inventory.has_item(10) {
                inventory.item_get_now(10); // Revolver
                inventory.item_get_now(11); // Revolver bullets x2 boxes
                inventory.item_get_now(11);
            }
            if !inventory.has_item(2) {
                inventory.item_get_now(2); // First-aid kit
            }
            out.requested_demo = Some(99);
            out.requested_demo_post_pose = Some((S53_POST_INTRO_POS, S53_POST_INTRO_YAW));
            out.finished = true;
            true
        }
        // Stage 54 #1: Born from a Wish ending (`sh2pc.exe` `0x00573890`, `demo_no 105` `nageru.dds`
        // -> `end_wish.bik` -> `ClearDataRecordEnding(0x40)` at `0x00573b8b`).
        (54, 1) => {
            out.requested_demo = Some(105);
            out.triggered_ending = Some(0x40);
            flags.set(FLAG_WISH_ENDING_COMPLETE, true);
            out.finished = true;
            true
        }
        _ => false,
    }
}
