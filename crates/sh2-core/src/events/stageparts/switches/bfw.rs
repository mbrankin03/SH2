//! Born From a Wish (`Stages 52..=58`) `shDisplayControlEntry` (`0x004a2f10`) map part switches.
//!
//! Verified 1:1 against retail PC `sh2pc.exe` (`flag_work` base `0x01f7a9e0`):
//! - Stage 53 (`0x005743f0`): Heaven's Night (`0x0d` -> `0x01`, Flag `669`)
//! - Stage 54 (`0x00573d80`): BFW Town (3x3 tile neighborhood around `floor(pos * 5e-5 + 16.0)` + `x > -20000 && z > -20000`)
//! - Stage 55 (`0x00572b10`): Baldwin Mansion 1F (`0xc6` -> `0x01..0x04` Flag `722` & cutscene `0x68`; `0xc1` -> `0x2b` Flags `672`, `670`)
//! - Stage 56 (`0x005718f0`): Baldwin Mansion 2F (`0xc7` -> `0x48`, Flag `709`)
//! - Stage 58 (`0x00570d30`): Baldwin Mansion Basement (`0x22` -> `0x4e`, `0x27` -> `0x43`, `0x20` -> `0x6e` Flag `26`)

use crate::events::stageparts::{DisplayControlList, StagePartsContext};

/// Outdoor tile coordinate scale `1.0 / 20000.0` (`sh2pc.exe` `.rdata` `0x006ac094`).
const OUTDOOR_TILE_SCALE: f32 = 5.0e-5;
/// Outdoor tile grid origin offset (`sh2pc.exe` `.rdata` `0x006315f8`).
const OUTDOOR_TILE_OFFSET: f32 = 16.0;

/// Applies Born From a Wish (`Stages 52..=58`) display-control switches.
pub(super) fn apply_bfw_switches(ctx: &StagePartsContext<'_>, list: &mut DisplayControlList) {
    match ctx.stage_id {
        // Stage 53: BFW Heaven's Night (`sh2pc.exe` `0x005743f0..0x0057441d`)
        // `0x01f7aa30 >> 29 & 1` (Flag 669)
        53 if ctx.room_id == 0x0d => {
            list.entry(53, 0x01, i32::from(ctx.flags.get(669)));
        }

        // Stage 54: BFW Town (`sh2pc.exe` `0x00573d80..0x00573e99`)
        // 3x3 outdoor grid loop around `(gx, gz)` with jump table `0x00573ea8`/`0x00573ec0`
        // (`(tx=16, tz=16)` -> `entry(0x0c, 0)`, `(tx=16, tz=17)` -> `entry(0x0b, 1)`),
        // plus fallback at `0x00573e50` (`x > -20000.0 && z > -20000.0`, `.rdata` `0x006a91f8`).
        54 => {
            let [px, pz] = ctx.player_pos_xz;
            let gx = (px * OUTDOOR_TILE_SCALE + OUTDOOR_TILE_OFFSET).floor() as i32;
            let gz = (pz * OUTDOOR_TILE_SCALE + OUTDOOR_TILE_OFFSET).floor() as i32;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    match (gx + dx, gz + dz) {
                        (16, 16) => list.entry(54, 0x0c, 0),
                        (16, 17) => list.entry(54, 0x0b, 1),
                        _ => {}
                    }
                }
            }
            if px > -20_000.0 && pz > -20_000.0 {
                list.entry(54, 0x0b, 1);
                list.entry(54, 0x0c, 0);
            }
        }

        // Stage 55: Baldwin Mansion 1F (`sh2pc.exe` `0x00572b10..0x00572cd6`)
        55 => match ctx.room_id {
            // `0x00572b2b..0x00572c45`: Flag 722 (`0x01f7aa38 & 0x40000`) & cutscene `0x68`
            0xc6 => {
                if ctx.flags.get(722) {
                    list.entry(55, 0x01, -1);
                    list.entry(55, 0x02, 1);
                    list.entry(55, 0x03, 0);
                    list.entry(55, 0x04, 1);
                } else {
                    list.entry(55, 0x01, 1);
                    list.entry(55, 0x02, 3);
                    list.entry(55, 0x03, 1);
                    list.entry(55, 0x04, 0);
                    list.entry(55, 0x02, 0);
                }
                if ctx.cutscene_id == 0x68 {
                    list.entry(55, 0x01, 0);
                    list.entry(55, 0x02, 2);
                    list.entry(55, 0x03, 2);
                }
            }
            // `0x00572c90..0x00572cd6`: Flag 672 (`0x01f7aa34 & 0x01`) & Flag 670 (`0x01f7aa30 & 0x4000_0000`)
            0xc1 => {
                list.entry(55, 0x2b, if ctx.flags.get(672) { 0 } else { 1 });
                if !ctx.flags.get(670) {
                    list.entry(55, 0x2b, 2);
                }
            }
            _ => {}
        },

        // Stage 56: Baldwin Mansion 2F (`sh2pc.exe` `0x005718f0..0x00571944`)
        // `0x01f7aa38 & 0x20` (Flag 709)
        56 if ctx.room_id == 0xc7 => {
            list.entry(56, 0x48, if ctx.flags.get(709) { 0 } else { 1 });
        }

        // Stage 58: Baldwin Mansion Basement (`sh2pc.exe` `0x00570d30..0x00570d80`)
        58 => match ctx.room_id {
            0x22 => list.entry(58, 0x4e, 1),
            0x27 => list.entry(58, 0x43, 1),
            // `0x00570d63`: `0x01f7a9e0 & 0x0400_0000` (Flag 26)
            0x20 => list.entry(58, 0x6e, if ctx.flags.get(26) { -1 } else { 0 }),
            _ => {}
        },

        _ => {}
    }
}
