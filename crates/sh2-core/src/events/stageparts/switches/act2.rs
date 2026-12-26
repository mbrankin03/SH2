//! Act 2 (`Stages 28..=51`) `shDisplayControlEntry` (`0x004a2f10`) map part switches.
//!
//! Verified 1:1 against retail PC `sh2pc.exe` (`flag_work` base `0x01f7a9e0`):
//! - Stage 30 (`0x005875b0`): Historical Society (`0x62` -> `0x37`, `0x64` -> `0x35`)
//! - Stage 32 (`0x00584620`): Toluca Prison South (`0x68` -> `0x1d`, item `0x070d` flag `285`)
//! - Stage 33 (`0x005859e0`): Toluca Prison room `0x2d` switch
//! - Stage 34 (`0x00583790`): Labyrinth West (`0x89` -> `0x56`, `0x84` -> `0x7d`, `0x87` -> `0x79..0x7b`)
//! - Stage 35 (`0x005813b0`): Labyrinth East (`0x8a` -> `0x63`, `0x64`, cutscenes `0x43`/`0x44`)
//! - Stage 36 (`0x00580390`): Labyrinth North (`0x8b` -> `0x6d`, `0x86` -> `0x6a`, `0x89` -> `0x55`/`0x56`)
//! - Stage 38: SH2:EE `TownLakeDisplayControl` (`MapMeshToggle.cpp:97`)
//! - Stage 39 (`0x0057d930`): Lakeview Hotel 1F (`0xa5` -> `0x04`, `0xa6` -> `0x07`)
//! - Stage 40 (`0x0057c1a0`): Lakeview Hotel 2F (`0x98` -> `0x2c`, `0x9a` -> `0x23`, `0x99` -> `0x20`)
//! - Stage 41 (`0x0057a2d0`): Lakeview Hotel 3F (`0x9d` -> `0x4b`/`0x4c`/`0x4e`, `0x9e` -> `0x55`/`0x56`)
//! - Stage 42 (`0x00578780`): Lakeview Hotel 312/Employee (`0xa2` -> `0x5c`/`0x5d`, `0xa3` -> `0x5a`) + SH2:EE
//! - Stage 43 (`0x005774c0`): Otherworld Hotel 1F (`0xb6` -> `0x04`, `0xb7` -> `0x07`)
//! - Stage 45 (`0x00575d60`): Otherworld Hotel 3F (cutscene `0x56` -> `0x37`)
//! - Stages 48..=51 (`0x00440968..0x00440a8a`): Final Boss `ru73` (`0x49`) & `ru74` (`0x4c`) Y-altitude layers

use crate::events::stageparts::{DisplayControlList, StagePartsContext};

use super::{
    CS_END_REBIRTH_EPILOGUE, FLAG_PRISON_ROOM2D_SWITCH, FLAG_USED_BLUE_GEM_FIRST,
    FLAG_USED_BLUE_GEM_SECOND, FLAG_USED_VIDEO_TAPE, R_PRISON_SOUTH_CELLS,
};

/// Applies Act 2 (`Stages 28..=51`) display-control switches and returns `hotel_312_memo_flag`.
pub(super) fn apply_act2_switches(
    ctx: &StagePartsContext<'_>,
    list: &mut DisplayControlList,
) -> u16 {
    let mut hotel_312_memo_flag = 0u16;

    match ctx.stage_id {
        // Stage 30: Historical Society (`sh2pc.exe` `0x005875b0..0x005876b6`)
        30 => match ctx.room_id {
            // `0x005875d3`: `0x01f7aa00 & 0x1000` (Flag 268)
            0x62 => list.entry(30, 0x37, if ctx.flags.get(268) { 0 } else { 1 }),
            // `0x0058767b`: `0x01f7aa00 & 0x8000` (Flag 271)
            0x64 => list.entry(30, 0x35, if ctx.flags.get(271) { 0 } else { 1 }),
            _ => {}
        },

        // Stage 32: Toluca Prison South (`sh2pc.exe` `0x00584684..0x005846a5`)
        // `shCharacterSearch(0x70d, 0)`: item `0x070d` is spawned in `ACT2_PRISON_S_MODEL_LIST`
        // (`0x008d2568`) while `!flags.get(285)` -> `variant = 0`, else `-1`.
        32 if ctx.room_id == 0x68 => {
            list.entry(32, 0x1d, if !ctx.flags.get(285) { 0 } else { -1 });
        }

        // Stage 33: Toluca Prison — Room `0x2d` switch when `room_id == 0x66` (`sh2pc.exe` `0x005859e0..0x00585a3f`)
        33 if ctx.room_id == R_PRISON_SOUTH_CELLS => {
            let variant = if ctx.flags.get(FLAG_PRISON_ROOM2D_SWITCH) {
                0
            } else {
                1
            };
            list.entry(33, 0x2d, variant);
        }

        // Stage 34: Labyrinth West (`sh2pc.exe` `0x00583790..0x005839b6`)
        34 => match ctx.room_id {
            // `0x0058381c`
            0x89 => list.entry(34, 0x56, 1),
            // `0x0058387a`: `0x01f7aa08 & 0x0400` (Flag 330)
            0x84 => list.entry(34, 0x7d, if ctx.flags.get(330) { 0 } else { 1 }),
            // `0x00583907`: Flags 325 (`0x1f7aa08 & 0x20`) & 327 (`0x1f7aa08 & 0x80`)
            0x87 => {
                list.entry(34, 0x79, -1);
                list.entry(34, 0x7b, -1);
                if !ctx.flags.get(325) {
                    list.entry(34, 0x79, 0);
                    list.entry(34, 0x7b, 1);
                } else {
                    list.entry(34, 0x7b, 0);
                }
                list.entry(34, 0x7a, if ctx.flags.get(327) { 0 } else { 1 });
            }
            _ => {}
        },

        // Stage 35: Labyrinth East (`sh2pc.exe` `0x005813b0..0x0058148f`, Room `0x8a`)
        // `.rdata` `0x0071d398 = 951.0`, `0x0071d394 = 1651.0`.
        35 if ctx.room_id == 0x8a => {
            let show = ctx.cutscene_id == 0x43
                || (ctx.cutscene_id == 0x44
                    && ctx.cutscene_frame >= 951.0
                    && ctx.cutscene_frame <= 1651.0);
            if show {
                list.entry(35, 0x63, 0);
                list.entry(35, 0x63, 1);
                for v in 0..=5 {
                    list.entry(35, 0x64, v);
                }
            } else {
                list.entry(35, 0x63, -1);
                list.entry(35, 0x64, -1);
            }
        }

        // Stage 36: Labyrinth North (`sh2pc.exe` `0x00580390..0x00580612`)
        36 => match ctx.room_id {
            // `0x005804b8..0x0058056f`: Hangman 6-noose puzzle (Flags 343..=348 -> `0x6d`)
            0x8b => {
                list.entry(36, 0x6d, -1);
                if ctx.flags.get(343) {
                    list.entry(36, 0x6d, 2);
                }
                if ctx.flags.get(344) {
                    list.entry(36, 0x6d, 1);
                }
                if ctx.flags.get(345) {
                    list.entry(36, 0x6d, 0);
                }
                if ctx.flags.get(346) {
                    list.entry(36, 0x6d, 5);
                }
                if ctx.flags.get(347) {
                    list.entry(36, 0x6d, 4);
                }
                if ctx.flags.get(348) {
                    list.entry(36, 0x6d, 3);
                }
            }
            // `0x00580574`: `0x01f7aa0c & 0x8000` (Flag 367)
            0x86 => list.entry(36, 0x6a, if ctx.flags.get(367) { 0 } else { 1 }),
            // `0x005805e3`: `DAT_01d83548` set at `0x0058006e` when cutscene frame >= `830.0` (`0x006cf7d8`)
            0x89 => {
                if ctx.cutscene_id != 0 && ctx.cutscene_frame >= 830.0 {
                    list.entry(36, 0x56, 0);
                }
                list.entry(36, 0x55, 0);
            }
            _ => {}
        },

        // Stage 38: Toluca Lake (`MapMeshToggle.cpp:97` — TownLakeDisplayControl)
        38 if ctx.enable_sh2ee_fixes => {
            let dock_hint = if ctx.flags.get(FLAG_USED_BLUE_GEM_FIRST) {
                0
            } else {
                -1
            };
            list.entry(38, 0x01, dock_hint);

            let rebirth_water = if ctx.cutscene_id == CS_END_REBIRTH_EPILOGUE {
                3
            } else {
                -1
            };
            list.entry(38, 0x0b, rebirth_water);
        }

        // Stage 39: Lakeview Hotel 1F (`sh2pc.exe` `0x0057d930..0x0057da48`)
        39 => match ctx.room_id {
            // `0x0057d991`: `0x01f7aa10 & 0x04` (Flag 386)
            0xa5 => {
                if ctx.flags.get(386) {
                    list.entry(39, 0x04, 3);
                    list.entry(39, 0x04, 0);
                } else {
                    list.entry(39, 0x04, 2);
                    list.entry(39, 0x04, 1);
                }
            }
            // `0x0057d9fb`: `0x01f7aa10 & 0x02` (Flag 385)
            0xa6 => list.entry(39, 0x07, if ctx.flags.get(385) { 1 } else { 0 }),
            _ => {}
        },

        // Stage 40: Lakeview Hotel 2F (`sh2pc.exe` `0x0057c1a0..0x0057c21b`)
        40 => match ctx.room_id {
            // `0x0057c1b0`: `0x01f7aa0c & 0x8000_0000` (Flag 383)
            0x98 => list.entry(40, 0x2c, if ctx.flags.get(383) { 0 } else { 1 }),
            // `0x0057c1d6`: `0x01f7a9e0 & 0x8000_0000` (Flag 31)
            0x9a => list.entry(40, 0x23, if ctx.flags.get(31) { -1 } else { 0 }),
            // `0x0057c1f7`: `0x01f7a9e0 & 0x4000_0000` (Flag 30)
            0x99 => list.entry(40, 0x20, if ctx.flags.get(30) { -1 } else { 0 }),
            _ => {}
        },

        // Stage 41: Lakeview Hotel 3F (`sh2pc.exe` `0x0057a4f1..0x0057a5ae`)
        41 => match ctx.room_id {
            // `0x0057a4f1`: `0x01f7aa10 & 0x0004_0000` (Flag 402)
            0x9d => {
                if ctx.flags.get(402) {
                    list.entry(41, 0x4b, -1);
                    list.entry(41, 0x4c, -1);
                    list.entry(41, 0x4e, 0);
                } else {
                    list.entry(41, 0x4b, 0);
                    list.entry(41, 0x4c, 0);
                    list.entry(41, 0x4e, -1);
                }
            }
            // `0x0057a573`: Flag 413 (`0x1f7aa10 >> 29 & 1`) & Flag 412 (`~0x1f7aa10 >> 28 & 1`)
            0x9e => {
                list.entry(41, 0x55, i32::from(ctx.flags.get(413)));
                list.entry(41, 0x56, i32::from(!ctx.flags.get(412)));
            }
            _ => {}
        },

        // Stage 42: Lakeview Hotel Room 312 & Employee Section (`sh2pc.exe` `0x00578780..0x00578861` + SH2:EE)
        42 => {
            match ctx.room_id {
                // `0x00578788`: `0x01f7aa18 & 0x0800_0000` (Flag 475 = `FLAG_USED_VIDEO_TAPE`)
                0xa2 => {
                    if ctx.flags.get(FLAG_USED_VIDEO_TAPE) {
                        list.entry(42, 0x5c, -1);
                        list.entry(42, 0x5d, 1);
                    } else {
                        list.entry(42, 0x5c, 0);
                        list.entry(42, 0x5d, 0);
                    }
                }
                // `0x00578811`: `0x01f7aa18 & 0x0200_0000` (Flag 473)
                0xa3 => {
                    list.entry(42, 0x5a, if ctx.flags.get(473) { 1 } else { 0 });
                }
                _ => {}
            }
            if ctx.enable_sh2ee_fixes {
                let show_hint = ctx.flags.get(FLAG_USED_BLUE_GEM_SECOND)
                    && !ctx.flags.get(FLAG_USED_VIDEO_TAPE);
                list.entry(42, 0x5b, if show_hint { 0 } else { -1 });
                if show_hint {
                    hotel_312_memo_flag = FLAG_USED_BLUE_GEM_SECOND as u16;
                }
            }
        }

        // Stage 43: Otherworld Hotel 1F (`sh2pc.exe` `0x005774c0..0x0057750b`)
        43 => match ctx.room_id {
            0xb6 => list.entry(43, 0x04, 0),
            0xb7 => list.entry(43, 0x07, 1),
            _ => {}
        },

        // Stage 45: Otherworld Hotel 3F (`sh2pc.exe` `0x00575d60..0x00575d97`)
        // `DAT_00932194 & 0x40` (cutscene active) && `demo_number() == 0x56`
        45 => {
            list.entry(45, 0x37, if ctx.cutscene_id == 0x56 { 0 } else { -1 });
        }

        // Stages 48..=51: Lakeview Hotel Final Boss (`stg_end_recovery` `EvAllTime` `sh2pc.exe`
        // `0x00440968..0x00440a8a`): player Y-altitude visibility for Room `0x49` (`ru73`,
        // bits `0..=4`) and Room `0x4c` (`ru74`, bit `0` vs `-1`).
        // With SH2:EE `RunFinalBossRoomFix` (`FinalBossRoomFix.cpp:28-41`, patching `0x006388f8`
        // & `0x006388f4` to `-30000.0` when `y < -14600.0`), bottom floor `geo[3]` (`Y = +4000`)
        // and bottom walkway `geo[2]` stay spawned on the rooftop so looking down through the
        // metal grating never reveals clear-color void. Strict Vanilla PS2 preserves `-4000.0` / `-8000.0`.
        48..=51 => {
            let y = ctx.player_y_mm;
            let (bottom_floor_y, bottom_walkway_y) = if ctx.enable_sh2ee_fixes {
                let fix = crate::cutscene::FinalBossRoomFixState::evaluate(
                    crate::cutscene::R_FINAL_BOSS_RM_ID,
                    y,
                );
                (fix.bottom_floor_spawn_y, fix.bottom_walkway_spawn_y)
            } else {
                (-4000.0, -8000.0)
            };
            if y > bottom_floor_y {
                list.entry(ctx.stage_id, 0x49, 3);
            }
            if y > bottom_walkway_y {
                list.entry(ctx.stage_id, 0x49, 2);
            }
            if y > -14_000.0 && y < 0.0 {
                list.entry(ctx.stage_id, 0x49, 1);
            }
            if y > -16_000.0 && y < -4000.0 {
                list.entry(ctx.stage_id, 0x49, 0);
            }
            if y < -8000.0 {
                list.entry(ctx.stage_id, 0x49, 4);
            }
            if y > -16_000.0 && y < -13_000.0 {
                list.entry(ctx.stage_id, 0x4c, 0);
            } else {
                list.entry(ctx.stage_id, 0x4c, -1);
            }
        }

        _ => {}
    }

    hotel_312_memo_flag
}
