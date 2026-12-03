//! Stage 4 (`stg_forest.c`) `ev_prog[1..=7]` state machine runner (`sh2pc.exe` `0x0059f2b0..0x005a0804`).

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::{
    STG4_ANGELA_GRAVE_DEMO_NO, STG4_ANGELA_TALK_DEMO_NO, STG4_CHAINSAW_SE_POS,
    STG4_FLAG_CHAINSAW_TAKEN, STG4_FLAG_FIRST_SAVE_EXPLAINED, STG4_FLAG_LEAVE_ENDING_DONE,
    STG4_FLAG_LEAVE_ENDING_REQ, STG4_ITEM_CHAINSAW, STG4_JAMES_DEMO3_YAW,
    STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_POST_PROG3_POS, STG4_JAMES_POST_PROG3_YAW,
    STG4_JAMES_POST_PROG4_POS, STG4_JAMES_POST_PROG4_YAW, STG4_LEAVE_ENDING_DEMO_NO,
    STG4_MSG_GET_CHAINSAW, STG4_MSG_WELL_SAVE, STG4_SE_CHAINSAW_IDLE, STG4_SE_CHAINSAW_PICKUP,
    STG4_SE_LEAVE_LETTER_A, STG4_SE_LEAVE_LETTER_B, STG4_SE_SAVE_CHIME, STG4_SE_TRIAL_GATE_EXIT,
    STG4_WELL_PICTURE, STG4_WELL_SAVE_POINT_ID,
};

/// Per-frame output returned by [`tick_stage4_prog`].
#[derive(Debug, Default)]
pub(in crate::events) struct Stage4TickOut {
    pub finished: bool,
    pub active_message_id: Option<i32>,
    pub sound_effects: Vec<u32>,
    pub stop_sound_effects: Vec<u32>,
    pub positional_sound_effects: Vec<(u32, [f32; 3])>,
    pub requested_demo: Option<u32>,
    pub requested_demo_id: Option<&'static str>,
    pub requested_demo_post_pose: Option<([f32; 3], f32)>,
    pub open_save_point_id: Option<u16>,
    pub triggered_ending: Option<u8>,
}

/// Advances one of `stg_forest.c`'s `ev_prog[1..=7]` state machines by a single frame.
#[allow(clippy::too_many_arguments)]
pub(in crate::events) fn tick_stage4_prog(
    p: &mut ProgContext,
    down: u32,
    active_message_id: Option<i32>,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
) -> Stage4TickOut {
    let mut out = Stage4TickOut {
        active_message_id,
        ..Stage4TickOut::default()
    };

    match p.prog_no {
        // Stage 4 #1 (`0x0059f2b0`): Well Save Point (`ACT1_FOREST_EVENT_LIST[11]`).
        // Retail `0x0059f2b0` jump-table flow:
        //   step 0 (`0x59f2cf`): lock player, open `data/pic/out/p_redpaper.tex` (`out_p_redpaper`)
        //   step 1 (`0x59f353`): wait for A/B -> open stage message `0` (`0x59f3b9`)
        //   step 2 (`0x59f3a2`): wait for A/B to dismiss stage message `0` -> play `SeCall(0x2743)`,
        //                        set `flag(5)` (`0x59f411`), `SavePointSet(2)` (`0x59f41a`),
        //                        open Save Menu (`mode = 9`, `0x59f42f`), close picture, unlock.
        1 => match p.step {
            0 => {
                p.locked = true;
                p.flag_set = false;
                overlay.set_picture(Some(STG4_WELL_PICTURE), flags);
                p.step = 1;
            }
            1 => {
                if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                    out.active_message_id = Some(STG4_MSG_WELL_SAVE);
                    p.step = 2;
                }
            }
            2 => {
                if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                    out.active_message_id = None;
                    out.sound_effects.push(STG4_SE_SAVE_CHIME);
                    flags.set(STG4_FLAG_FIRST_SAVE_EXPLAINED, true);
                    out.open_save_point_id = Some(STG4_WELL_SAVE_POINT_ID);
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                }
            }
            _ => out.finished = true,
        },
        // Stage 4 #2 (`0x005a0570`): Angela Orosco Graveyard cutscene (`demo_no = 3`, `haka_agl`).
        // Requests `demo_no = 3` WITHOUT setting `flag(36)` prematurely so `pick_bgm_page(4, ...)`
        // stays on Page `47` (`forest/bgm_114_b.aix`) during playback; `CampaignOrchestrator` runs
        // real `.dds` playback, snaps James to `STG4_JAMES_POST_DEMO3_POS` / `STG4_JAMES_DEMO3_YAW`,
        // and writes `flag(36)` + 50% RNG `flag(37)` (`0x005a07a0..0x005a07fe`) on completion.
        2 => {
            p.locked = true;
            p.flag_set = false;
            out.requested_demo = Some(STG4_ANGELA_GRAVE_DEMO_NO);
            out.requested_demo_id = Some("haka_agl");
            out.requested_demo_post_pose = Some((STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_DEMO3_YAW));
            p.locked = false;
            out.finished = true;
        }
        // Stage 4 #3 (`0x0059f4a0`): `EvProgGraveSureQuiet` (`flag(36) && flag(37)`).
        // Plays `demo_no = 4` (`haka_agl_h.dds`, voice `0xea96`); on completion, snaps James to
        // `STG4_JAMES_POST_PROG3_POS` / `STG4_JAMES_POST_PROG3_YAW` (`0x008e7700`) and re-rolls
        // `flag(37)` via `shRand() & 1` (`0x0059f52e..0x0059f553`).
        3 => {
            p.locked = true;
            p.flag_set = false;
            out.requested_demo = Some(STG4_ANGELA_TALK_DEMO_NO);
            out.requested_demo_id = Some("haka_agl_h");
            out.requested_demo_post_pose =
                Some((STG4_JAMES_POST_PROG3_POS, STG4_JAMES_POST_PROG3_YAW));
            p.locked = false;
            out.finished = true;
        }
        // Stage 4 #4 (`0x0059f5c0`): `EvProgGraveLookingFor` (`flag(36) && !flag(37)`).
        // Plays `demo_no = 4` (`haka_agl_i.dds`, voice `0xea97`); on completion, snaps James to
        // `STG4_JAMES_POST_PROG4_POS` / `STG4_JAMES_POST_PROG4_YAW` (`0x008e7748`) and re-rolls
        // `flag(37)` via `shRand() & 1` (`0x0059f64e..0x0059f673`).
        4 => {
            p.locked = true;
            p.flag_set = false;
            out.requested_demo = Some(STG4_ANGELA_TALK_DEMO_NO);
            out.requested_demo_id = Some("haka_agl_i");
            out.requested_demo_post_pose =
                Some((STG4_JAMES_POST_PROG4_POS, STG4_JAMES_POST_PROG4_YAW));
            p.locked = false;
            out.finished = true;
        }
        // Stage 4 #5 (`0x0059fac0`): NG+ Chainsaw pickup (`flag(12) && !flag(38)`).
        // `EvSubGetItem(0x10, 4)` -> grants Chainsaw (`16`), shows stage message `4`,
        // stops idle loop SE `0x4268`, plays positional SE `0x426b` at `STG4_CHAINSAW_SE_POS`,
        // and sets completion `flag(38)` (`0x26`).
        5 => match p.step {
            0 => {
                p.locked = true;
                inventory.item_get_now(STG4_ITEM_CHAINSAW);
                out.active_message_id = Some(STG4_MSG_GET_CHAINSAW);
                out.stop_sound_effects.push(STG4_SE_CHAINSAW_IDLE);
                out.positional_sound_effects
                    .push((STG4_SE_CHAINSAW_PICKUP, STG4_CHAINSAW_SE_POS));
                p.step = 1;
            }
            1 => {
                if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                    out.active_message_id = None;
                    flags.set(STG4_FLAG_CHAINSAW_TAKEN, true);
                    p.locked = false;
                    out.finished = true;
                }
            }
            _ => out.finished = true,
        },
        // Stage 4 #6 (`0x0059f6e0`): Leave Ending (`flag(512) && !flag(513)`).
        // Requests `demo_no = 90` (`0x5a`), queues Mary's letter SEs (`0x3f4`, `0xeae1`),
        // records Leave Ending bit `0x01`, sets `flag(513)`.
        6 => {
            p.locked = true;
            if flags.get(STG4_FLAG_LEAVE_ENDING_REQ) && !flags.get(STG4_FLAG_LEAVE_ENDING_DONE) {
                out.requested_demo = Some(STG4_LEAVE_ENDING_DEMO_NO);
                out.sound_effects.push(STG4_SE_LEAVE_LETTER_A);
                out.sound_effects.push(STG4_SE_LEAVE_LETTER_B);
                out.triggered_ending = Some(0x01);
                flags.set(STG4_FLAG_LEAVE_ENDING_DONE, true);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
        }
        // Stage 4 #7 (`0x0059fb00`): Trial/demo gate exit (`flag(662)`).
        // Plays `SeCall(0x2744)` and completes.
        7 => {
            p.flag_set = false;
            out.sound_effects.push(STG4_SE_TRIAL_GATE_EXIT);
            out.finished = true;
        }
        _ => {
            out.finished = true;
        }
    }

    out
}
