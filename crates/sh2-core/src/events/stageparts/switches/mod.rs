//! Story, puzzle, and SH2:EE `MapMeshToggle` / `FixTownGateEvents` map part switches.
//!
//! Dispatched across three focused submodules (`act1`, `act2`, `bfw`) verified 1:1 against
//! retail PC `sh2pc.exe` (`shDisplayControlEntry` `0x004a2f10`, `flag_work` base `0x01f7a9e0`)
//! and SH2:EE `Patches/MapMeshToggle.cpp` & `Patches/Langs.cpp`.

mod act1;
mod act2;
mod bfw;

#[cfg(test)]
mod tests;

use crate::events::stageparts::{DisplayControlList, StagePartsContext};

/// Flag `0x31` (49): James entered the Wood Side Apartments gate (`sh2pc.exe` `0x01f7a9e4 & 0x20000`
/// at `0x0059f026`, SH2:EE `kEnteredApartmentGate` in `Patches/MapMeshToggle.cpp:186`).
pub const FLAG_ENTERED_APARTMENT_GATE: usize = 0x31;
/// Flag `0x55` (85): James met Eddie in Wood Side Room 101 (`sh2pc.exe` `flag_work` `0x01f7a9e0`,
/// bit 85, SH2:EE `kMetEddieGameFlag` in `Patches/MapMeshToggle.cpp:56`).
pub const FLAG_MET_EDDIE: usize = 0x55;
/// Flag `0x5f` (95): Canned juice / Wood Side gate event flag (`0x01f7a9e8` bit 31 at `sh2pc.exe` `0x00595ea5`
/// and `kCannedJuiceGameFlag` in `Patches/OldManCoinFix.cpp:24`).
pub const FLAG_CANNED_JUICE_USED: usize = 0x5f;
/// Alias for Flag `95` (`0x5f`), tested at `sh2pc.exe` `0x00595ea5` (`0x01f7a9e8` bit 31) in `TownEastGateLockDisplay`.
pub const FLAG_WOODSIDE_GATE_UNLOCKED: usize = 0x5f;
/// Flag `0xe3` (227): Copper Ring placed on Otherworld Hospital 3F door (`kPlacedCopperRingGameFlag`).
pub const FLAG_PLACED_COPPER_RING: usize = 0xe3;
/// Flag `0xe4` (228): Lead Ring placed on Otherworld Hospital 3F door (`kPlacedLeadRingGameFlag`).
pub const FLAG_PLACED_LEAD_RING: usize = 0xe4;
/// Flag `252` (`0xfc`): `0x01f7a9fc` bit `0x10000000`, tested at `sh2pc.exe` `0x00593e61` for room `0x12`.
pub const FLAG_TOWN_WEST_ROOM12_ALT: usize = 252;
/// Flag `258` (`0x102`): `0x01f7aa00` bit `0x04`, tested at `sh2pc.exe` `0x00593e40` for room `0x12`.
pub const FLAG_TOWN_WEST_ROOM12_MAIN: usize = 258;
/// Flag `283` (`0x11b`): `0x01f7aa00` bit `0x08000000`, tested at `sh2pc.exe` `0x005859f5` for prison room `0x2d`.
pub const FLAG_PRISON_ROOM2D_SWITCH: usize = 283;
/// Flag `0x1db` (475): James watched the videotape in Lakeview Hotel Room 312 (`kUsedVideoTapeGameFlag`).
pub const FLAG_USED_VIDEO_TAPE: usize = 0x1db;
/// Flag `0x2d5` (725): Blue Gem used first time in Hospital Garden (`kUsedBlueGemFirstTimeGameFlag`).
pub const FLAG_USED_BLUE_GEM_FIRST: usize = 0x2d5;
/// Flag `0x2d6` (726): Blue Gem used second time at Toluca Lake dock (`kUsedBlueGemSecondTimeGameFlag`).
pub const FLAG_USED_BLUE_GEM_SECOND: usize = 0x2d6;

/// Cutscene ID: Otherworld Hospital Lobby post-chase elevator (`sh2pc.exe` `demo_number()`
/// `0x004a02b0`, SH2:EE `CS_HSP_ALT_RPT_CHASE_3` in `Patches/MapMeshToggle.cpp:45`).
pub const CS_HSP_ALT_RPT_CHASE_3: u16 = 0x3b;
/// Cutscene ID: Toluca Lake Rebirth ending epilogue (`sh2pc.exe` `demo_number()` `0x004a02b0`,
/// SH2:EE `CS_END_REBIRTH_EPILOGUE` in `Patches/MapMeshToggle.cpp:97`).
pub const CS_END_REBIRTH_EPILOGUE: u16 = 0x54;

/// Room ID: Texxon Gas / Neely's Motorhome (`sh2pc.exe` `GetRoomNo()` `0x00494d70`,
/// SH2:EE `R_MOTORHOME` in `Patches/MapMeshToggle.cpp:188`).
pub const R_MOTORHOME: u16 = 0x05;
/// Room ID: Toluca Prison South cell block (`0x66`, `sh2pc.exe` `0x005859f0`).
pub const R_PRISON_SOUTH_CELLS: u16 = 0x66;
/// Room ID: Otherworld Hospital 1F Lobby (`R_HSP_ALT_LOBBY`, `Patches/MapMeshToggle.cpp:47`).
pub const R_HSP_ALT_LOBBY: u16 = 0x97;

/// Applies stage-specific story/puzzle switches and SH2:EE `MapMeshToggle` / `FixTownGateEvents`
/// display control entries across all Act 1, Act 2, and Born From a Wish stages.
///
/// Returns the updated `HotelRoom312MemoFlag` (`0x02d6` while the Room 312 Blue Gem hint is active,
/// `0` otherwise — `Patches/MapMeshToggle.cpp:125`).
pub fn apply_stage_switches(ctx: &StagePartsContext<'_>, list: &mut DisplayControlList) -> u16 {
    match ctx.stage_id {
        1..=27 => {
            act1::apply_act1_switches(ctx, list);
            0
        }
        28..=51 => act2::apply_act2_switches(ctx, list),
        52..=58 => {
            bfw::apply_bfw_switches(ctx, list);
            0
        }
        _ => 0,
    }
}
