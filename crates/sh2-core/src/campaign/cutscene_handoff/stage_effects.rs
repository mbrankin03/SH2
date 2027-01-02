//! Stage-specific mid-cutscene hooks and post-cutscene flag / entity side effects (`sh2pc.exe`).

use glam::Vec3;

use crate::cutscene::{CS_APT_RPT_CLOSET_DEMO_NO, CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO};
use crate::events::stage_programs::act2_hotel::{
    STG44_FLAG_TWIN_PH_DEFEATED, STG44_ITEM_MARYS_LETTER, STG44_TWIN_PH_BOSS_SPAWNS,
    STG44_TWIN_PH_DEAD_SPAWNS,
};
use crate::events::EventFlags;
use crate::simulation::SimulationCore;

use super::{
    TENBOU_BGM_SWITCH_FLAG, TENBOU_BGM_SWITCH_FRAME, TENBOU_POST_FLAG_A, TENBOU_POST_FLAG_B,
};

/// Stage 9 (`stg_apart_e3fe.c`) `ev_prog[1]` (`0x0059926d..0x0059927a`) completion flag (`flag(91)`,
/// `0x01f7a9e8 |= 0x08000000`) set when `sankaku1` (`demo_no == 14`, Room 307 Closet Cutscene) ends.
///
/// Setting `flag(91)`:
/// - Prevents `sankaku1` from re-triggering on Room 307 re-entry
/// - Enables `ACT1_APART_E3FE_ENEMY_LIST[6..=7]` (`condition == 0x0100`, `FUN_0048f100:9447`)
/// - Switches Stage 9 BGM from Page `6` (`apart/bgm_103.aix`) to Page `9` (`apart/bgm_101.aix`)
///   in `SeBgmChange` (`sh2pc.exe` `0x005160c0` case `9`).
pub const STG9_FLAG_CLOSET_CUTSCENE_DONE: usize = 91;

/// Retail `sh2pc.exe` Stage 9 `ev_prog[1]` (`0x00599200..0x00599219`, `0x008e0f20`/`0x008e0f30`)
/// dead Mannequin corpse #1 (`kind=0x201`, `id=6`, `status=13`) spawned in Room 307 (`ap18`).
pub const STG9_CLOSET_DEAD_MKN_1_POS_MM: [f32; 3] = [-21_548.1, -66.19, -97_828.0];

/// Retail `sh2pc.exe` Stage 9 `ev_prog[1]` (`0x0059921a..0x00599233`, `0x008e0f40`/`0x008e0f50`)
/// dead Mannequin corpse #2 (`kind=0x201`, `id=7`, `status=14`) spawned in Room 307 (`ap18`).
pub const STG9_CLOSET_DEAD_MKN_2_POS_MM: [f32; 3] = [-21_832.35, -43.685, -99_490.0];

/// Retail `sh2pc.exe` `0x008e0f30` / `0x008e0f50` yaw (`pi` rad) for both Room 307 dead Mannequins.
pub const STG9_CLOSET_DEAD_MKN_YAW_RAD: f32 = std::f32::consts::PI;

/// Stage 22 (`stg_hospital_1fw_b`) `go_to_ura_a` (`demo_no = 42`, `sh2pc.exe` `0x0058b740`,
/// info `0x008d7350`). Disambiguated from Stage 5 `machi.dds` by checking `current_stage == 22`.
pub const STG22_GO_TO_URA_A_DEMO_NO: u32 = 42;

/// Stage 22 (`stg_hospital_1fw_b`) `go_to_ura_b` (`demo_no = 43`, `sh2pc.exe` `0x0058b8b0`,
/// info `0x008d737c`).
pub const STG22_GO_TO_URA_B_DEMO_NO: u32 = 43;

/// Stage 22 `Event_List[4]` (`0x80d300d4`) completion flag (`flag(212)`) preventing `go_to_ura_b`
/// from re-firing in `hp170` after `SEQ_GO_TO_URA` chains directly out of `go_to_ura_a`.
pub const STG22_FLAG_GO_TO_URA_B_EVENT_DONE: usize = 212;

/// Stage 22 `ev_prog[3]` (`sh2pc.exe` `0x0058b868`: `0x01f7a9f8 |= 0x200000`) flag (`flag(213)`).
pub const STG22_FLAG_GO_TO_URA_A_DONE: usize = 213;

/// Stage 22 `ev_prog[4]` (`sh2pc.exe` `0x0058b8ca` / `0x0058b9e2`: `0x01f7a9f8 |= 0x400000`)
/// completion flag (`flag(214)`), set when `go_to_ura_b` passes frame `430.0` (`0x006388e8`) or ends.
pub const STG22_FLAG_GO_TO_URA_B_DONE: usize = 214;

/// Stage 22 `ev_prog[3]` (`sh2pc.exe` `0x0058b78f`: `0x01f7a9f8 |= 0x800000`) flag (`flag(215)`).
pub const STG22_FLAG_FLESH_LIPS_DESPAWNED: usize = 215;

/// Stage 22 `ev_prog[4]` (`sh2pc.exe` `0x0058b90d..0x0058b913`, `0x008d73a4`) post-`go_to_ura_b`
/// James wake-up position in Otherworld 1F Garden (`hp170`, PS2 mm: `[-68146.0, 0.0, -299992.0625]`).
pub const STG22_GO_TO_URA_B_POST_POS_MM: [f32; 3] = [-68_146.0, 0.0, f32::from_bits(0xc892_7b02)];

/// Stage 22 `ev_prog[4]` (`sh2pc.exe` `0x0058b908`: `0xbfc90fdb`) post-`go_to_ura_b` yaw (`-PI/2`).
pub const STG22_GO_TO_URA_B_POST_YAW_RAD: f32 = -std::f32::consts::FRAC_PI_2;

/// Stage 22 `ev_prog[3]` (`sh2pc.exe` `0x0058b850..0x0058b881`, `0x007307d0` = `132.0f`):
/// mid-cutscene frame threshold where `go_to_ura_a` (`demo_no == 42`) raises `flag(213)`
/// (`0x01f7a9f8 |= 0x200000`).
pub const STG22_GO_TO_URA_A_FLAG213_FRAME: f32 = 132.0;

/// Stage 22 `ev_prog[4]` (`sh2pc.exe` `0x0058b9cf..0x0058b9e9`, `0x006388e8` = `430.0f`):
/// mid-cutscene frame threshold where `go_to_ura_b` (`demo_no == 43`) raises `flag(214)`
/// (`0x01f7a9f8 |= 0x400000`), triggering Room `0x49` stagepart `0xab`, siren `0x2716` fade-out,
/// rain SE `0x4db8` fade-in, and rain particle ramp (`EvMain` `0x0058c005..0x0058c0c6`).
pub const STG22_GO_TO_URA_B_FLAG214_FRAME: f32 = 430.0;

/// Stage 22 Otherworld 1F Garden room ID corresponding to [`STG22_GO_TO_URA_B_POST_POS_MM`].
pub const STG22_GO_TO_URA_B_ROOM_ID: &str = "hp170";

/// Evaluates per-frame mid-cutscene stage hooks during an active `DramaDemo`.
///
/// - `tenbou` (`demo_no == 2`, `stg_ovservation.c` `0x005a0936..0x005a0955`): sets `flag(517)`
///   (`0x01f7aa20 |= 0x20`) once `demo_frame > 1400.0` (`0x006b61d8`), switching `EvBgmControl`
///   (`0x005a1390`) from `0x04` to `0x0e`.
/// - Stage 22 `go_to_ura_a` (`demo_no == 42`, `sh2pc.exe` `0x0058b850..0x0058b881`): sets
///   `flag(213)` (`0x01f7a9f8 |= 0x200000`) once `demo_frame > 132.0` (`0x007307d0`). Guarded by
///   `stage_id == 22` so Stage 5 `machi.dds` (`demo_no == 42`) is never affected.
/// - Stage 22 `go_to_ura_b` (`demo_no == 43`, `sh2pc.exe` `0x0058b9cf..0x0058b9e9`): sets
///   `flag(214)` (`0x01f7a9f8 |= 0x400000`) once `demo_frame > 430.0` (`0x006388e8`), enabling
///   Room `0x49` stagepart `0xab`, siren `0x2716` fade-out, and rain SE `0x4db8` / particle ramp.
pub fn tick_demo_stage_hooks(
    stage_id: u16,
    demo_no: u32,
    demo_frame: Option<f32>,
    flags: &mut EventFlags,
) {
    let Some(frame) = demo_frame else {
        return;
    };
    if demo_no == CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO as u32 && frame > TENBOU_BGM_SWITCH_FRAME {
        flags.set(TENBOU_BGM_SWITCH_FLAG, true);
    } else if stage_id == 22
        && demo_no == STG22_GO_TO_URA_A_DEMO_NO
        && frame > STG22_GO_TO_URA_A_FLAG213_FRAME
    {
        flags.set(STG22_FLAG_GO_TO_URA_A_DONE, true);
    } else if stage_id == 22
        && demo_no == STG22_GO_TO_URA_B_DEMO_NO
        && frame > STG22_GO_TO_URA_B_FLAG214_FRAME
    {
        flags.set(STG22_FLAG_GO_TO_URA_B_DONE, true);
    }
}

/// Applies stage-specific post-cutscene flag writes when a `DramaDemo` finishes or is skipped.
///
/// - `tenbou` (`demo_no == 2`, `stg_ovservation.c` `0x005a08b7..0x005a08d8`): sets
///   `flag(1504)` (`0x01f7aa9c |= 0x1`) and `flag(1553)` (`0x01f7aaa0 |= 0x20000`).
/// - `haka_agl` (`demo_no == 3`, `stg_forest.c` `0x005a07a0..0x005a07b0`): sets `flag(36)`
///   (`ACT1_FOREST_EVENT_LIST[12..=17]` completion flag).
/// - `sankaku1` (`demo_no == 14`, `stg_apart_e3fe.c` `0x0059926d..0x0059927a`): sets `flag(91)`
///   (`0x01f7a9e8 |= 0x08000000`).
pub fn apply_post_demo_stage_flags(demo_no: u32, flags: &mut EventFlags) {
    if demo_no == CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO as u32 {
        flags.set(TENBOU_POST_FLAG_A, true);
        flags.set(TENBOU_POST_FLAG_B, true);
    } else if demo_no == crate::events::STG4_ANGELA_GRAVE_DEMO_NO {
        flags.set(crate::events::STG4_FLAG_ANGELA_MET, true);
    } else if demo_no == crate::events::STG5_FIRST_BATTLE_DEMO_NO {
        // `sh2pc.exe` `stg_town_east.c` `ev_prog[5]` (`0x0059d948..0x0059d953`):
        // sets `flag(40)` (`Event_List[21]` completion) and `flag(518)` (`0x01f7aa20 |= 0x40`).
        flags.set(crate::events::STG5_FLAG_FIRST_BATTLE_STARTED, true);
        flags.set(crate::events::STG5_FLAG_FIRST_BATTLE_ACTIVE, true);
    } else if demo_no == crate::events::STG5_FIRST_BATTLE_AFTER_DEMO_NO {
        // `sh2pc.exe` `stg_town_east.c` `ev_prog[6]` (`0x0059db0b..0x0059db27`):
        // clears `flag(518)` (`0x01f7aa20 &= ~0x40`), sets `flag(41)` (`0x01f7a9e4 |= 0x200`)
        // and `flag(42)` (`Event_List[22]` completion -> lifts tunnel exit barrier).
        flags.set(crate::events::STG5_FLAG_FIRST_BATTLE_ACTIVE, false);
        flags.set(crate::events::STG5_FLAG_FIRST_SCU_DEFEATED, true);
        flags.set(crate::events::STG5_FLAG_FIRST_BATTLE_AFTER_DONE, true);
    } else if demo_no == crate::events::STG5_FIRST_BATTLE_EXIT_DEMO_NO {
        // `sh2pc.exe` `stg_town_east.c` `ev_prog[7]` (`0x0059db70`):
        // sets `flag(43)` (`Event_List[18]` completion -> unlocks shutter warps & street enemies).
        flags.set(crate::events::STG5_FLAG_TUNNEL_EXIT_DONE, true);
    } else if demo_no == 9 {
        // `sh2pc.exe` `stg_apart_e3fw.c` `ev_prog[1]` step `0x06` (`0x00599cdd..0x00599cf1`):
        // `kagikeri` (Laura kicks key in `ap104`) sets `flag(67)` (`0x1f7a9e8 |= 0x8`, hiding the
        // pre-kick key `0x0732` and disabling `Event_List[0]`) and calls `FUN_00599a60` (`flag(68)`)
        // when `flag(66)` (Handgun) is already set.
        flags.set(67, true);
        if flags.get(66) {
            flags.set(68, true);
        }
    } else if demo_no == CS_APT_RPT_CLOSET_DEMO_NO as u32 {
        // `sh2pc.exe` `stg_apart_e3fe.c` `ev_prog[1]` (`0x0059926d..0x0059927a`):
        // `sankaku1` (Room 307 PH Closet Cutscene) sets `flag(91)` (`0x1f7a9e8 |= 0x08000000`).
        flags.set(STG9_FLAG_CLOSET_CUTSCENE_DONE, true);
    } else if demo_no == STG22_GO_TO_URA_B_DEMO_NO {
        // `sh2pc.exe` Stage 22 `ev_prog[4]` (`0x0058b8ca` / `0x0058b9e2`):
        // `go_to_ura_b` sets `flag(214)` (`0x01f7a9f8 |= 0x400000`).
        flags.set(STG22_FLAG_GO_TO_URA_B_DONE, true);
    } else if demo_no == 85 {
        // `sh2pc.exe` Stage 44 `ev_prog[2]` (`0x00576030`, `STAGE_HOTEL_1F_B_EV[8]` `comp_flag`):
        // `red_ceo` completion sets `flag(484)` (`0x01e4`). `flag(483)` is raised earlier by
        // `enONICtrlSuicide` (`0x004bc737`), NOT after `demo_no == 84`.
        flags.set(STG44_FLAG_TWIN_PH_DEFEATED, true);
    }
}

/// Applies non-flag post-cutscene gameplay side effects (inventory item grants, weapon auto-equip,
/// radio activation, and scripted enemy spawns) when a `DramaDemo` finishes or is skipped.
///
/// - Stage 5 `ev_prog[5]` (`demo_no == 6`, `saisho_c.dds`, `sh2pc.exe` `0x0059d86e..0x0059d962`):
///   - `FUN_0049e7a0(0x0d)` (`0x0059d89a`): grants Wooden Plank (`13`)
///   - `FUN_0049e7a0(0x13)` (`0x0059d8a1`): grants Pocket Radio (`19`) and turns radio on
///   - `mov byte ptr [0x01f7a809], 0x0d` (`0x0059d8c2`): auto-equips Wooden Plank
///   - `FUN_0048f890(0x200, 4, 0, 0x8e6c28, 0x8e6c38, 0x10)` (`0x0059d939`): spawns hostile
///     First Lying Figure (`id=4, sub_type=0x10`) at `(47239.11, 0.0, 51215.22)`, yaw `-2.7488914`.
/// - Stage 9 `ev_prog[1]` (`demo_no == 14`, `sankaku.dds`, `sh2pc.exe` `0x00599200..0x00599233`):
///   - `FUN_0048f890(0x201, 6, 0, 0x8e0f20, 0x8e0f30, 0xd)`: spawns dead Mannequin `id=6, status=13`.
///   - `FUN_0048f890(0x201, 7, 1, 0x8e0f40, 0x8e0f50, 0xe)`: spawns dead Mannequin `id=7, status=14`.
pub fn apply_post_demo_stage_effects(
    demo_no: u32,
    sim: &mut SimulationCore,
    effects: &mut super::super::io::CampaignEffects,
) {
    if demo_no == crate::events::STG5_FIRST_BATTLE_DEMO_NO {
        if !sim
            .scenario
            .inventory_mgr
            .has_item(crate::events::STG5_ITEM_WOODEN_PLANK)
        {
            sim.scenario.add_item(
                u16::from(crate::events::STG5_ITEM_WOODEN_PLANK),
                "Wooden plank",
                1,
            );
        }
        if !sim
            .scenario
            .inventory_mgr
            .has_item(crate::events::STG5_ITEM_RADIO)
        {
            sim.scenario
                .add_item(u16::from(crate::events::STG5_ITEM_RADIO), "Radio", 1);
        }
        sim.scenario.radio_on = true;
        effects.equip_weapon = Some(crate::combat::WeaponGrip::WoodenPlank);
        effects
            .scripted_enemy_spawns
            .push(super::super::io::ScriptedEnemySpawn {
                kind: crate::events::STG5_FIRST_SCU_KIND,
                id: crate::events::STG5_FIRST_SCU_ID,
                position_mm: crate::events::STG5_FIRST_SCU_SPAWN_POS,
                yaw_rad: crate::events::STG5_FIRST_SCU_SPAWN_YAW,
                sub_type: crate::events::STG5_FIRST_SCU_SUBTYPE,
            });
    } else if demo_no == CS_APT_RPT_CLOSET_DEMO_NO as u32 {
        // `sh2pc.exe` Stage 9 `ev_prog[1]` (`0x00599200..0x00599233`): spawn the 2 dead Mannequins
        // (`kind=0x201`, `id=6/7`, `status=13/14`) in Room 307 (`ap18`) immediately after the cutscene.
        effects
            .scripted_enemy_spawns
            .push(super::super::io::ScriptedEnemySpawn {
                kind: 0x0201,
                id: 6,
                position_mm: STG9_CLOSET_DEAD_MKN_1_POS_MM,
                yaw_rad: STG9_CLOSET_DEAD_MKN_YAW_RAD,
                sub_type: 13,
            });
        effects
            .scripted_enemy_spawns
            .push(super::super::io::ScriptedEnemySpawn {
                kind: 0x0201,
                id: 7,
                position_mm: STG9_CLOSET_DEAD_MKN_2_POS_MM,
                yaw_rad: STG9_CLOSET_DEAD_MKN_YAW_RAD,
                sub_type: 14,
            });
    } else if demo_no == STG22_GO_TO_URA_A_DEMO_NO && sim.scenario.current_stage == 22 {
        // `sh2pc.exe` Stage 22 `ev_prog[3]` (`0x0058b75a..0x0058b7a3`, `0x0058b868`):
        // despawn Flesh Lips (`0x0203`, IDs `0x0a..=0x0c`), set `flag(213)` + `flag(215)`,
        // and clear boss-active `flag(521)`. Guarded by `current_stage == 22` so Stage 5
        // `machi.dds` (`demo_no == 42`) is never affected.
        for id in [0x0a, 0x0b, 0x0c] {
            effects
                .scripted_enemy_despawns
                .push(super::super::io::ScriptedEnemyDespawn { kind: 0x0203, id });
        }
        sim.scenario.flags.set(STG22_FLAG_GO_TO_URA_A_DONE, true);
        sim.scenario
            .flags
            .set(STG22_FLAG_FLESH_LIPS_DESPAWNED, true);
        sim.scenario.flags.set(521, false);
    } else if demo_no == STG22_GO_TO_URA_B_DEMO_NO && sim.scenario.current_stage == 22 {
        // `sh2pc.exe` Stage 22 `ev_prog[4]` (`0x0058b8ca..0x0058b922`, `0x008d73a4`):
        // set `flag(214)` (`0x01f7a9f8 |= 0x400000`) + `Event_List[4]` `comp_flag` `flag(212)`,
        // restore `DAT_0079b830 = 1` (`can_quicksave`), and place James in `hp170` Garden.
        sim.scenario
            .flags
            .set(STG22_FLAG_GO_TO_URA_B_EVENT_DONE, true);
        sim.scenario.flags.set(STG22_FLAG_GO_TO_URA_B_DONE, true);
        sim.scenario.can_quicksave = true;
        sim.snap_player_transform(
            Vec3::from_array(STG22_GO_TO_URA_B_POST_POS_MM),
            STG22_GO_TO_URA_B_POST_YAW_RAD,
        );
    } else if demo_no == 76 && sim.scenario.current_stage == super::super::boat_state::STAGE_LAKE_ID
    {
        // Stage 38 `ev_prog[1]` (`sh2pc.exe` `0x0057db50` step `0xd`): after boarding demo `76`,
        // clear `DAT_0079b830 = 0` (`0x0057dbff`), set `flag(379)` + `flag(654)`, and snap James &
        // rowboat onto Toluca Lake (`0x008cc9b8`).
        sim.scenario.can_quicksave = false;
        sim.scenario
            .flags
            .set(super::super::boat_state::FLAG_LAKE_BOARDED_BOAT, true);
        sim.scenario
            .flags
            .set(crate::boat::FLAG_ENTERED_ROWBOAT, true);
        let pos = Vec3::from_array(super::super::boat_state::LAKE_BOAT_ROW_START_POS_MM);
        let yaw = super::super::boat_state::LAKE_BOAT_ROW_START_YAW_RAD;
        sim.snap_player_transform(pos, yaw);
        sim.rowboat = crate::boat::RowboatController::new(pos, yaw);
    } else if demo_no == 77 && sim.scenario.current_stage == super::super::boat_state::STAGE_LAKE_ID
    {
        // Stage 38 `ev_prog[2]` (`sh2pc.exe` `0x0057dc70` step `0xd`): after hotel dock demo `77`,
        // restore `DAT_0079b830 = 1` (`0x0057dd27`), set `flag(381)`, disembark James onto Hotel
        // dock (`0x008cca1c`), park boat (`0x008cca0c`).
        sim.scenario.can_quicksave = true;
        sim.scenario
            .flags
            .set(super::super::boat_state::FLAG_LAKE_ARRIVED_HOTEL, true);
        let james_pos =
            Vec3::from_array(super::super::boat_state::LAKE_JAMES_HOTEL_DISEMBARK_POS_MM);
        let james_yaw = super::super::boat_state::LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD;
        sim.snap_player_transform(james_pos, james_yaw);
        let boat_pos = Vec3::from_array(super::super::boat_state::LAKE_BOAT_HOTEL_PARKED_POS_MM);
        sim.rowboat = crate::boat::RowboatController::new(
            boat_pos,
            super::super::boat_state::LAKE_BOAT_HOTEL_PARKED_YAW_RAD,
        );
    } else if demo_no == 84 {
        // `sh2pc.exe` Stage 44 `ev_prog[1]` (`0x00575e80`): spawn Twin PH bosses #15/#16
        // (`sub_type = 6`, `0x008c8380..0x008c83b0`), remove Mary's Letter (`0x15`, `0x00575f5c`),
        // and lock `DAT_0079b830 = 0` (`can_quicksave`, `0x00575f7b`).
        effects
            .scripted_enemy_spawns
            .extend(STG44_TWIN_PH_BOSS_SPAWNS);
        sim.scenario
            .inventory_mgr
            .item_lose(STG44_ITEM_MARYS_LETTER);
        sim.scenario.can_quicksave = false;
        sim.scenario.sync_legacy_views();
    } else if demo_no == 85 {
        // `sh2pc.exe` Stage 44 `ev_prog[2]` (`0x00576030`): replace with dead Twin PH corpses
        // #15/#16 (`sub_type = 13`, `0x008c83ec`/`0x008c83fc`, zero rot) and restore
        // `DAT_0079b830 = 1` (`can_quicksave`, `0x005760e6`).
        effects
            .scripted_enemy_spawns
            .extend(STG44_TWIN_PH_DEAD_SPAWNS);
        sim.scenario.can_quicksave = true;
    }
}

/// Applies stage-specific post-cutscene flag writes including RNG-driven flags:
/// - All deterministic writes in [`apply_post_demo_stage_flags`], plus
/// - `haka_agl` (`demo_no == 3`, `stg_forest.c` `0x005a07a0..0x005a07a9`): 50% RNG coin flip
///   (`(rand() & 1) != 0`) setting `flag(37)` (`0x01f7a9e4 |= 0x20`) to pick Angela's next
///   post-cutscene graveyard conversation branch (`ev_prog[3]` vs `ev_prog[4]`).
/// - `haka_agl_h` / `haka_agl_i` (`demo_no == 4`, `stg_forest.c` `0x0059f52e..0x0059f553` &
///   `0x0059f64e..0x0059f673`): re-rolls `flag(37)` (`(rand() & 1) != 0`, setting or clearing bit 5).
pub fn apply_post_demo_stage_flags_with_rng(
    demo_no: u32,
    flags: &mut EventFlags,
    rng: &mut crate::events::Sh2Rng,
) {
    apply_post_demo_stage_flags(demo_no, flags);
    if demo_no == crate::events::STG4_ANGELA_GRAVE_DEMO_NO {
        if (rng.next_i32() & 1) != 0 {
            flags.set(crate::events::STG4_FLAG_ANGELA_TALK_VARIANT, true);
        }
    } else if demo_no == crate::events::STG4_ANGELA_TALK_DEMO_NO {
        flags.set(
            crate::events::STG4_FLAG_ANGELA_TALK_VARIANT,
            (rng.next_i32() & 1) != 0,
        );
    }
}
