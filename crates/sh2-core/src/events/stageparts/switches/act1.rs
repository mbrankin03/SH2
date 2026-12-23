//! Act 1 (`Stages 1..=27`) `shDisplayControlEntry` (`0x004a2f10`) map part switches.
//!
//! Verified 1:1 against retail PC `sh2pc.exe` (`flag_work` base `0x01f7a9e0`):
//! - Stage 2: SH2:EE `MotorhomeDisplayControl` (`MapMeshToggle.cpp:186`)
//! - Stage 5: Town East gate lock (`0x00595e90` + SH2:EE `PatchTownGateEvents`)
//! - Stage 9: `stg_apart_w` `EvAllTime` (`0x00599320`, Room `0x13`, Flag `91`)
//! - Stage 10: SH2:EE `BlueCreek1FDisplayControl` (`MapMeshToggle.cpp:56`)
//! - Stage 13: `stg_apart_out` `EvAllTime` (`0x00595e90`, Room != `0x07`, Flag `95`)
//! - Stage 14: Town West Room `0x12` (`0x00593e40..0x00593e7e`, Flags `258`, `252`)
//! - Stage 22: `stg_hospital_garden` `EvAllTime` (`0x0058be70`, Rooms `0x30`, `0x49`, Flags `213`, `214`) + SH2:EE
//! - Stage 23: SH2:EE `Hospital1FDisplayControl` (`MapMeshToggle.cpp:45`)
//! - Stage 25: SH2:EE `Hospital3FDisplayControl` (`MapMeshToggle.cpp:145`)
//! - Stage 26: `stg_hospital_alt_roof` `EvAllTime` (`0x00588a20`, Room `0x46`, Flags `21`, `22`, `23`)

use crate::events::stageparts::{DisplayControlList, StagePartsContext};

use super::{
    CS_HSP_ALT_RPT_CHASE_3, FLAG_ENTERED_APARTMENT_GATE, FLAG_MET_EDDIE, FLAG_PLACED_COPPER_RING,
    FLAG_PLACED_LEAD_RING, FLAG_TOWN_WEST_ROOM12_ALT, FLAG_TOWN_WEST_ROOM12_MAIN,
    FLAG_WOODSIDE_GATE_UNLOCKED, R_HSP_ALT_LOBBY, R_MOTORHOME,
};

/// Flag `91` (`0x01f7a9e8 & 0x0800_0000`, `sh2pc.exe` `0x00599415`): Stage 9 Room `0x13` toggle.
const FLAG_APART_STAGE9_ROOM13: usize = 91;
/// Flag `213` (`0x01f7a9f8 & 0x0020_0000`, `sh2pc.exe` `0x0058be89`): Stage 22 Room `0x30` -> `0x27`.
const FLAG_HOSPITAL_GARDEN_ROOM30: usize = 213;
/// Flag `214` (`0x01f7a9f8 & 0x0040_0000`, `sh2pc.exe` `0x0058c005`): Stage 22 Room `0x49` -> `0xab`.
const FLAG_HOSPITAL_GARDEN_ROOM49: usize = 214;
/// Flag `21` (`0x01f7a9e0 & 0x0020_0000`, `sh2pc.exe` `0x00588bf7`): Stage 26 Room `0x46` -> `0x9e` (5 vs 2).
const FLAG_HOSPITAL_ALT_ROOM46_A: usize = 21;
/// Flag `22` (`0x01f7a9e0 & 0x0040_0000`, `sh2pc.exe` `0x00588c2a`): Stage 26 Room `0x46` -> `0x9e` (4 vs 1).
const FLAG_HOSPITAL_ALT_ROOM46_B: usize = 22;
/// Flag `23` (`0x01f7a9e0 & 0x0080_0000`, `sh2pc.exe` `0x00588c58`): Stage 26 Room `0x46` -> `0x9e` (3 vs 0).
const FLAG_HOSPITAL_ALT_ROOM46_C: usize = 23;

/// Applies Act 1 (`Stages 1..=27`) display-control switches.
pub(super) fn apply_act1_switches(ctx: &StagePartsContext<'_>, list: &mut DisplayControlList) {
    match ctx.stage_id {
        // Stage 2: Opening Restroom / Motorhome (`MapMeshToggle.cpp:186` — MotorhomeDisplayControl)
        2 if ctx.enable_sh2ee_fixes && ctx.room_id == R_MOTORHOME => {
            let variant = if ctx.flags.get(FLAG_ENTERED_APARTMENT_GATE) {
                -1
            } else {
                0
            };
            list.entry(2, 0x05, variant);
        }

        // Stage 5: Town East — Wood Side Apartments gate lock (`sh2pc.exe` `0x00595e90` + SH2:EE `PatchTownGateEvents`)
        5 => {
            if ctx.flags.get(FLAG_WOODSIDE_GATE_UNLOCKED) {
                list.entry(5, 0x2e, 2);
            }
            list.entry(5, 0x2e, if ctx.enable_sh2ee_fixes { 0 } else { 1 });
        }

        // Stage 9: `stg_apart_w` `EvAllTime` (`sh2pc.exe` `0x00599320..0x005994f6`)
        9 if ctx.room_id == 0x13 => {
            let variant = if ctx.flags.get(FLAG_APART_STAGE9_ROOM13) {
                0
            } else {
                -1
            };
            list.entry(9, 0x13, variant);
        }

        // Stage 10: Blue Creek Apartments 1F (`MapMeshToggle.cpp:56` — BlueCreek1FDisplayControl)
        10 if ctx.enable_sh2ee_fixes => {
            let variant = if ctx.flags.get(FLAG_MET_EDDIE) { 1 } else { 0 };
            list.entry(10, 0x5c, variant);
        }

        // Stage 13: Wood Side Apartments Outside (`sh2pc.exe` `0x00595e90..0x00595ecd`)
        13 if ctx.room_id != 0x07 => {
            if ctx.flags.get(FLAG_WOODSIDE_GATE_UNLOCKED) {
                list.entry(13, 0x2e, 2);
            }
            list.entry(13, 0x2e, if ctx.enable_sh2ee_fixes { 0 } else { 1 });
        }

        // Stage 14: Town West — Room `0x12` display switch (`sh2pc.exe` `0x00593e40..0x00593e7e`)
        14 => {
            if ctx.flags.get(FLAG_TOWN_WEST_ROOM12_MAIN) {
                list.entry(14, 0x12, 0);
                list.entry(14, 0x12, 1);
            } else if ctx.flags.get(FLAG_TOWN_WEST_ROOM12_ALT) {
                list.entry(14, 0x12, 3);
            } else {
                list.entry(14, 0x12, 2);
            }
        }

        // Stage 22: Brookhaven Hospital Garden (`sh2pc.exe` `0x0058be70..0x0058c13d` + SH2:EE)
        22 => {
            match ctx.room_id {
                0x30 => {
                    let v = if ctx.flags.get(FLAG_HOSPITAL_GARDEN_ROOM30) {
                        -1
                    } else {
                        0
                    };
                    list.entry(22, 0x27, v);
                }
                0x49 => {
                    let v = if ctx.flags.get(FLAG_HOSPITAL_GARDEN_ROOM49) {
                        0
                    } else {
                        -1
                    };
                    list.entry(22, 0xab, v);
                }
                _ => {}
            }
            if ctx.enable_sh2ee_fixes {
                let variant = if ctx.has_blue_gem { 0 } else { -1 };
                list.entry(22, 0xaa, variant);
            }
        }

        // Stage 23: Otherworld Hospital Lobby (`MapMeshToggle.cpp:45` — Hospital1FDisplayControl)
        23 if ctx.enable_sh2ee_fixes && ctx.room_id == R_HSP_ALT_LOBBY => {
            let variant = if ctx.cutscene_id == CS_HSP_ALT_RPT_CHASE_3 {
                1
            } else {
                0
            };
            list.entry(23, 0x97, variant);
        }

        // Stage 25: Otherworld Hospital 3F ring door (`MapMeshToggle.cpp:145` — Hospital3FDisplayControl)
        25 if ctx.enable_sh2ee_fixes => {
            let has_copper = ctx.flags.get(FLAG_PLACED_COPPER_RING);
            let has_lead = ctx.flags.get(FLAG_PLACED_LEAD_RING);
            if has_copper {
                list.entry(25, 0xd6, 0);
            }
            if has_lead {
                list.entry(25, 0xd6, 1);
            }
            if !has_copper && !has_lead {
                list.entry(25, 0xd6, -1);
            }
        }

        // Stage 26: Otherworld Hospital (`sh2pc.exe` `0x00588bee..0x00588c7e`, Room `0x46` -> `0x9e`)
        26 if ctx.room_id == 0x46 => {
            list.entry(
                26,
                0x9e,
                if ctx.flags.get(FLAG_HOSPITAL_ALT_ROOM46_A) {
                    5
                } else {
                    2
                },
            );
            list.entry(
                26,
                0x9e,
                if ctx.flags.get(FLAG_HOSPITAL_ALT_ROOM46_B) {
                    4
                } else {
                    1
                },
            );
            list.entry(
                26,
                0x9e,
                if ctx.flags.get(FLAG_HOSPITAL_ALT_ROOM46_C) {
                    3
                } else {
                    0
                },
            );
        }

        _ => {}
    }
}
