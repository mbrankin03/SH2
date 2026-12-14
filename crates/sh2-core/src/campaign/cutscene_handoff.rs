//! Automatic `.dds` real-time cutscene (`DramaDemoMain` `0x001b0f00`) and `.bik`/`.pss` FMV
//! (`EvSubMovieStart` `0x001ad780`) trigger evaluation & zero-smear post-cutscene camera handoff
//! (`shCharacterSetPosAfterDemo` `0x0011f770` + `VC_RD_WARP_IN_F`).

use std::collections::HashSet;

use glam::Vec3;

use crate::cutscene::{
    find_drama_demo_by_no, CutsceneSequenceStep, CS_INTRO_BATHROOM_DEMO_NO,
    CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO,
};
use crate::event_camera::{EventCameraSystem, PostSequenceRestorePolicy, VC_ALL_WARP_FLAGS};
use crate::events::EventFlags;
use crate::simulation::SimulationCore;

/// Request emitted by [`CampaignOrchestrator`](super::CampaignOrchestrator) to start a `.dds`
/// real-time 3D cutscene (`DramaDemoInit` `0x001b1130`).
#[derive(Debug, Clone, PartialEq)]
pub struct DramaDemoTrigger {
    /// Retail drama demo number in `DRAMA_DEMO_CATALOG` (e.g. `1` = `first_toilet`, `2` = `tenbou`).
    pub demo_no: u32,
    /// Optional catalog short ID if present in `DRAMA_DEMO_CATALOG`.
    pub demo_id: Option<&'static str>,
    /// Optional post-cutscene `CharaSetPos` (`shCharacterSetPosAfterDemo` `0x0011f770`) position.
    pub post_pos: Option<[f32; 3]>,
    /// Optional post-cutscene player yaw in radians.
    pub post_yaw: Option<f32>,
    /// Camera rail restoration policy when returning to gameplay.
    pub restore_policy: PostSequenceRestorePolicy,
}

/// Request emitted by [`CampaignOrchestrator`](super::CampaignOrchestrator) to start a pre-rendered
/// `.bik`/`.pss` FMV (`PlayableMain` steps `13..=14` `0x0020bb28..0x0020bc73`).
#[derive(Debug, Clone, PartialEq)]
pub struct FmvTrigger {
    /// Canonical retail movie identifier (e.g. `"toilet"`, `"open"`, `"hakaba"`, `"deai"`, `"murder"`, `"end"`).
    pub movie_id: &'static str,
    /// Optional destination stage to transition into once the FMV finishes.
    pub post_stage: Option<u16>,
    /// Optional destination player position after the FMV finishes.
    pub post_pos: Option<[f32; 3]>,
    /// Optional destination player yaw after the FMV finishes.
    pub post_yaw: Option<f32>,
    /// Optional real-time `.dds` [`DramaDemoTrigger`] to run after natural FMV completion
    /// (e.g. `toilet.bik` -> `first_toilet` `0x005a1534`, `hakaba.bik` -> `haka_agl` `0x005a0638`).
    pub post_demo: Option<Box<DramaDemoTrigger>>,
    /// Optional chained follow-up [`FmvTrigger`] to play after natural completion (e.g.
    /// `korosu_a` -> `korosu_b` `0x00584f0d`/`0x00584fda`, `water` -> `end` -> `credits` `0x0043efae`).
    pub post_fmv: Option<Box<FmvTrigger>>,
    /// Optional explicit Bink audio track index override (`sh2pc.exe` `0x0043d754..0x0043d809`:
    /// `end.bik` track `0` Maria, `1` Rebirth, `2` In Water, `3` Leave).
    pub audio_track: Option<usize>,
    /// Optional ending stage ID (`48..=52`, `54`) to enter when this ending FMV chain finishes.
    pub post_ending_stage: Option<u16>,
    /// Optional event flag to set when the FMV completes or is skipped (`0x0020` for `stg_toilet`).
    pub completion_flag: Option<usize>,
    /// Target `sequence_chain` cursor for `post_demo` (`0` for pre-demo FMVs such as `deai.bik`
    /// before `demo 21`; `chain_cursor + 2` for mid-chain FMVs such as `flash.bik` -> `demo 22`).
    pub chain_cursor: usize,
}

/// Retail pre-demo FMV rule (`sh2pc.exe` `EvSubMovieReady` `0x004a2fc0` called BEFORE `EvSubDemo`
/// `0x004a2110` inside the stage `ev_prog` coroutine).
///
/// When `movieGetLastExitStatus()` (`0x0043dc10`) returns `1` (natural EOF), the paired `.dds`
/// `DramaDemo` starts immediately; when `0` (player skipped), the `.dds` is skipped and the
/// post-demo flags/pose cleanup still executes (`0x005a069c -> 0x005a0748`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreDemoFmvRule {
    /// Retail `DramaDemo` number (`0x01f7a7c4`) preceded by this FMV.
    pub demo_no: u32,
    /// Canonical `FMV_CATALOG` movie identifier (`.bik` stem).
    pub movie_id: &'static str,
    /// Exact `sh2pc.exe` `ev_prog` function VA.
    pub ev_prog_va: u32,
    /// Exact `sh2pc.exe` `EvSubMovieReady` (`0x004a2fc0`) call-site VA.
    pub movie_ready_call_va: u32,
}

/// Complete table of all 6 retail pre-demo (FMV-first) cutscenes verified 1:1 from `sh2pc.exe`:
/// - `1` (`first_toilet`, Stage 2 `ev_prog[1]` `0x005a14a0`): `toilet.bik` (`0x005a1534`)
/// - `3` (`haka_agl`, Stage 4 `ev_prog[2]` `0x005a0570`): `hakaba.bik` (`0x005a0638`)
/// - `13` (`gero_edi`, Stage 6 `ev_prog[1]` `0x0059ca20`): `gero.bik` (`0x0059ca97`)
/// - `18` (`knife_agl`, Stage 10 `ev_prog[3]` `0x00597fb0`): `knife.bik` (`0x00598031`)
/// - `21` (`mar_deai_c`, Stage 14 `ev_prog[7]` `0x00592710`): `deai.bik` (`0x005927a7`)
/// - `45` (`mar_saikai`, Stage 26 `ev_prog[1]` `0x00587fd0`): `saikai.bik` (`0x00588046`)
pub const PRE_DEMO_FMV_RULES: &[PreDemoFmvRule] = &[
    PreDemoFmvRule {
        demo_no: 1,
        movie_id: "toilet",
        ev_prog_va: 0x005a14a0,
        movie_ready_call_va: 0x005a1534,
    },
    PreDemoFmvRule {
        demo_no: 3,
        movie_id: "hakaba",
        ev_prog_va: 0x005a0570,
        movie_ready_call_va: 0x005a0638,
    },
    PreDemoFmvRule {
        demo_no: 13,
        movie_id: "gero",
        ev_prog_va: 0x0059ca20,
        movie_ready_call_va: 0x0059ca97,
    },
    PreDemoFmvRule {
        demo_no: 18,
        movie_id: "knife",
        ev_prog_va: 0x00597fb0,
        movie_ready_call_va: 0x00598031,
    },
    PreDemoFmvRule {
        demo_no: 21,
        movie_id: "deai",
        ev_prog_va: 0x00592710,
        movie_ready_call_va: 0x005927a7,
    },
    PreDemoFmvRule {
        demo_no: 45,
        movie_id: "saikai",
        ev_prog_va: 0x00587fd0,
        movie_ready_call_va: 0x00588046,
    },
];

/// Looks up the retail pre-demo FMV that plays BEFORE `demo_no` (`sh2pc.exe` `EvSubMovieReady`
/// `0x004a2fc0` preceding `EvSubDemo` `0x004a2110`).
#[must_use]
pub fn pre_demo_fmv_for_demo_no(demo_no: u32) -> Option<&'static PreDemoFmvRule> {
    PRE_DEMO_FMV_RULES.iter().find(|r| r.demo_no == demo_no)
}

/// Returns the retail `end.bik` muxed Bink audio track index for a terminal epilogue `demo_no`
/// (`sh2pc.exe` `FUN_0043d5b0` `0x0043d754..0x0043d809`: `0` = Maria `93`, `1` = Rebirth `97`,
/// `2` = In Water `95`, `3` = Leave `90`).
///
/// Pre-boss rooftop demos (`88` Leave, `91` Maria, `94` In Water, `96` Rebirth) intentionally
/// return `None` so they resume `ActiveGameplay` for the Mary/Maria Final Boss fight.
#[must_use]
pub const fn end_bik_audio_track_for_demo_no(demo_no: u32) -> Option<usize> {
    match demo_no {
        90 => Some(3),
        93 => Some(0),
        95 => Some(2),
        97 => Some(1),
        _ => None,
    }
}

/// Maps a terminal epilogue `demo_no` (`90` Leave, `93` Maria, `95` In Water, `97` Rebirth,
/// `98` Dog, `105` Born from a Wish) to its `EndingCredits` stage ID (`48..=52`, `54`).
#[must_use]
pub const fn ending_stage_for_demo_no(demo_no: u32) -> Option<u16> {
    match demo_no {
        90 => Some(48),
        93 => Some(49),
        95 => Some(50),
        97 => Some(51),
        98 => Some(52),
        105 => Some(54),
        _ => None,
    }
}

/// Builds a chained [`FmvTrigger`] starting at `chain[start_idx]` when `chain[start_idx]` is a
/// [`CutsceneSequenceStep::FmvMovie`], preserving any subsequent chained FMVs (e.g.
/// `water -> end -> credits`, `korosu_a -> korosu_b`, `end -> credits`) or follow-up `.dds`
/// `DramaDemo` (e.g. `flash -> demo 22`, `murder -> demo 82`).
#[must_use]
pub fn build_fmv_trigger_from_chain(
    source_demo_no: u32,
    chain: &[CutsceneSequenceStep],
    start_idx: usize,
    post_pos: Option<[f32; 3]>,
    post_yaw: Option<f32>,
    restore_policy: PostSequenceRestorePolicy,
) -> Option<FmvTrigger> {
    let CutsceneSequenceStep::FmvMovie { movie_id } = *chain.get(start_idx)? else {
        return None;
    };
    let next_idx = start_idx + 1;
    let (post_demo, post_fmv) = match chain.get(next_idx).copied() {
        Some(CutsceneSequenceStep::InEngineDemo { demo_no: next_demo }) => (
            Some(Box::new(DramaDemoTrigger {
                demo_no: u32::from(next_demo),
                demo_id: find_drama_demo_by_no(next_demo).map(|d| d.id),
                post_pos,
                post_yaw,
                restore_policy,
            })),
            None,
        ),
        Some(CutsceneSequenceStep::FmvMovie { .. }) => (
            None,
            build_fmv_trigger_from_chain(
                source_demo_no,
                chain,
                next_idx,
                post_pos,
                post_yaw,
                restore_policy,
            )
            .map(Box::new),
        ),
        _ => (None, None),
    };
    let audio_track = if movie_id == "end" {
        end_bik_audio_track_for_demo_no(source_demo_no)
    } else {
        None
    };
    Some(FmvTrigger {
        movie_id,
        post_stage: None,
        post_pos,
        post_yaw,
        post_demo,
        post_fmv,
        audio_track,
        post_ending_stage: ending_stage_for_demo_no(source_demo_no),
        completion_flag: None,
        chain_cursor: next_idx,
    })
}

/// Stage-entry / flag-driven automatic cutscene rule matching `Stage_Data.p_demo`
/// (`EventMain` `0x001a7aa4`) and `Event_List` `Always` triggers (`stg_toilet.c`,
/// `stg_ovservation.c`, `stg_end_*.c`).
#[derive(Debug, Clone, Copy)]
pub struct AutoDemoRule {
    /// Retail stage ID (`1..=58`).
    pub stage_id: u16,
    /// Required flag that must be `false` (unset) to fire, and is set upon completion.
    pub completion_flag: usize,
    /// Drama demo number in `DRAMA_DEMO_CATALOG`.
    pub demo_no: u32,
    /// Optional post-cutscene `CharaSetPos` `[x, y, z]` in PS2 mm.
    pub post_pos: Option<[f32; 3]>,
    /// Optional post-cutscene facing yaw in radians.
    pub post_yaw: Option<f32>,
}

/// Post-`tenbou` spawn position `[x, y, z]` in PS2 mm (`sh2pc.exe` `0x008e7b38`, passed to
/// `CharaSetPos` `0x005396c0` at `0x005a08b2`).
pub const TENBOU_POST_POS: [f32; 3] = [19_350.25, 0.0, -507.74];
/// Post-`tenbou` player facing yaw in radians (`sh2pc.exe` `0x005a08aa`: `push 0x0` -> `0.0f`
/// written to `chara + 0x30` & `chara + 0xe0` in `FUN_005396c0`).
pub const TENBOU_POST_YAW: f32 = 0.0;
/// `tenbou` mid-cutscene frame threshold (`1400.0`, `sh2pc.exe` `0x006b61d8`) compared against
/// `drama_demo_frame` (`0x01f7a7b8`) at `0x005a0936..0x005a0955` to switch Observation Deck BGM.
pub const TENBOU_BGM_SWITCH_FRAME: f32 = 1400.0;
/// Event flag `517` (`0x01f7aa20 |= 0x20` at `sh2pc.exe` `0x005a094e`) set once `tenbou` passes
/// frame `1400.0`, switching `EvBgmControl` (`0x005a1390`) from `0x04` to `0x0e`.
pub const TENBOU_BGM_SWITCH_FLAG: usize = 517;
/// Post-`tenbou` flag `1504` (`0x5e0`, `sh2pc.exe` `0x005a08c8`: `0x01f7aa9c |= 0x1`).
pub const TENBOU_POST_FLAG_A: usize = 1504;
/// Post-`tenbou` flag `1553` (`0x611`, `sh2pc.exe` `0x005a08c2`: `0x01f7aaa0 |= 0x20000`).
pub const TENBOU_POST_FLAG_B: usize = 1553;

/// Verified stage-entry automatic `DramaDemo` rules from `SLUS_202.28` / `sh2pc.exe`:
/// - Stage `2` (`stg_toilet.c` `0x008e7ce8` entry 0: flag `0x0020` = 32, `demo_no = 1` `first_toilet`,
///   preceded by `toilet.bik` via [`evaluate_auto_stage_fmv`]).
/// - Stage `3` (`stg_ovservation.c` `0x008e7948` entry 0: flag `0x0021` = 33, `demo_no = 2` `tenbou`,
///   post-demo `CharaSetPos` `0x005a08b2` -> `0x008e7b38` `(19350.25, 0.0, -507.74)`, yaw `0.0`).
pub const AUTO_STAGE_DEMO_RULES: &[AutoDemoRule] = &[
    AutoDemoRule {
        stage_id: 2,
        completion_flag: 0x0020,
        demo_no: CS_INTRO_BATHROOM_DEMO_NO as u32,
        // Post-mirror spawn in `er01.map` (`ScenarioState::new` / `stg_toilet.c`).
        post_pos: Some([-19_606.6, 0.0, 20_429.55]),
        post_yaw: Some(-std::f32::consts::FRAC_PI_2),
    },
    AutoDemoRule {
        stage_id: 3,
        completion_flag: 0x0021,
        demo_no: CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO as u32,
        post_pos: Some(TENBOU_POST_POS),
        post_yaw: Some(TENBOU_POST_YAW),
    },
];

/// Evaluates per-frame mid-cutscene stage hooks during an active `DramaDemo`.
///
/// For `tenbou` (`demo_no == 2`, `stg_ovservation.c` `0x005a0936..0x005a0955`), sets
/// `flag(517)` (`0x01f7aa20 |= 0x20`) as soon as `demo_frame > 1400.0` (`0x006b61d8`),
/// causing `EvBgmControl` (`0x005a1390`) to switch from `0x04` to `0x0e`.
pub fn tick_demo_stage_hooks(demo_no: u32, demo_frame: Option<f32>, flags: &mut EventFlags) {
    if demo_no == CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO as u32
        && demo_frame.is_some_and(|frame| frame > TENBOU_BGM_SWITCH_FRAME)
    {
        flags.set(TENBOU_BGM_SWITCH_FLAG, true);
    }
}

/// Applies stage-specific post-cutscene flag writes when a `DramaDemo` finishes or is skipped.
///
/// - `tenbou` (`demo_no == 2`, `stg_ovservation.c` `0x005a08b7..0x005a08d8`): sets
///   `flag(1504)` (`0x01f7aa9c |= 0x1`) and `flag(1553)` (`0x01f7aaa0 |= 0x20000`).
/// - `haka_agl` (`demo_no == 3`, `stg_forest.c` `0x005a07a0..0x005a07b0`): sets `flag(36)`
///   (`ACT1_FOREST_EVENT_LIST[12..=17]` completion flag).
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
pub fn apply_post_demo_stage_effects(
    demo_no: u32,
    sim: &mut SimulationCore,
    effects: &mut super::io::CampaignEffects,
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
            .push(super::io::ScriptedEnemySpawn {
                kind: crate::events::STG5_FIRST_SCU_KIND,
                id: crate::events::STG5_FIRST_SCU_ID,
                position_mm: crate::events::STG5_FIRST_SCU_SPAWN_POS,
                yaw_rad: crate::events::STG5_FIRST_SCU_SPAWN_YAW,
                sub_type: crate::events::STG5_FIRST_SCU_SUBTYPE,
            });
    } else if demo_no == 76 && sim.scenario.current_stage == super::boat_state::STAGE_LAKE_ID {
        // Stage 38 `ev_prog[1]` (`sh2pc.exe` `0x0057db50` step `0xd`): after boarding demo `76`,
        // set `flag(379)` + `flag(654)` and snap James & rowboat onto Toluca Lake (`0x008cc9b8`).
        sim.scenario
            .flags
            .set(super::boat_state::FLAG_LAKE_BOARDED_BOAT, true);
        sim.scenario
            .flags
            .set(crate::boat::FLAG_ENTERED_ROWBOAT, true);
        let pos = Vec3::from_array(super::boat_state::LAKE_BOAT_ROW_START_POS_MM);
        let yaw = super::boat_state::LAKE_BOAT_ROW_START_YAW_RAD;
        sim.snap_player_transform(pos, yaw);
        sim.rowboat = crate::boat::RowboatController::new(pos, yaw);
    } else if demo_no == 77 && sim.scenario.current_stage == super::boat_state::STAGE_LAKE_ID {
        // Stage 38 `ev_prog[2]` (`sh2pc.exe` `0x0057dc70` step `0xd`): after hotel dock demo `77`,
        // set `flag(381)`, disembark James onto Hotel dock (`0x008cca1c`), park boat (`0x008cca0c`).
        sim.scenario
            .flags
            .set(super::boat_state::FLAG_LAKE_ARRIVED_HOTEL, true);
        let james_pos = Vec3::from_array(super::boat_state::LAKE_JAMES_HOTEL_DISEMBARK_POS_MM);
        let james_yaw = super::boat_state::LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD;
        sim.snap_player_transform(james_pos, james_yaw);
        let boat_pos = Vec3::from_array(super::boat_state::LAKE_BOAT_HOTEL_PARKED_POS_MM);
        sim.rowboat = crate::boat::RowboatController::new(
            boat_pos,
            super::boat_state::LAKE_BOAT_HOTEL_PARKED_YAW_RAD,
        );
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

/// Evaluates whether the current `stage_id` has an unplayed automatic stage-entry FMV
/// (`sh2pc.exe` `0x005a14a0` `stg_toilet` `ev_prog[1]`: plays `toilet.bik` before `first_toilet`).
#[must_use]
pub fn evaluate_auto_stage_fmv(
    stage_id: u16,
    flags: &EventFlags,
    triggered_demos: &HashSet<u32>,
) -> Option<FmvTrigger> {
    if stage_id == 2
        && !flags.get(0x0020)
        && !triggered_demos.contains(&(CS_INTRO_BATHROOM_DEMO_NO as u32))
    {
        let post_pos = Some([-19_606.6, 0.0, 20_429.55]);
        let post_yaw = Some(-std::f32::consts::FRAC_PI_2);
        return Some(FmvTrigger {
            movie_id: "toilet",
            post_stage: None,
            post_pos,
            post_yaw,
            post_demo: Some(Box::new(DramaDemoTrigger {
                demo_no: CS_INTRO_BATHROOM_DEMO_NO as u32,
                demo_id: find_drama_demo_by_no(CS_INTRO_BATHROOM_DEMO_NO).map(|d| d.id),
                post_pos,
                post_yaw,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            })),
            post_fmv: None,
            audio_track: None,
            post_ending_stage: None,
            completion_flag: Some(0x0020),
            chain_cursor: 0,
        });
    }
    None
}

/// Evaluates whether the current `stage_id` has an unplayed automatic stage-entry `DramaDemo`
/// (`EventMain` `0x001a7aa4` / `Event_List` `Always` entry).
#[must_use]
pub fn evaluate_auto_stage_demo(
    stage_id: u16,
    flags: &EventFlags,
    triggered_demos: &HashSet<u32>,
) -> Option<DramaDemoTrigger> {
    for rule in AUTO_STAGE_DEMO_RULES {
        if rule.stage_id == stage_id
            && !flags.get(rule.completion_flag)
            && !triggered_demos.contains(&rule.demo_no)
        {
            let demo_id = find_drama_demo_by_no(rule.demo_no as u16).map(|d| d.id);
            return Some(DramaDemoTrigger {
                demo_no: rule.demo_no,
                demo_id,
                post_pos: rule.post_pos,
                post_yaw: rule.post_yaw,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            });
        }
    }
    None
}

/// Applies the post-cutscene `shCharacterSetPosAfterDemo` (`SLUS_202.28` `0x0011f770`) and
/// `VC_RD_WARP_IN_F` / `VC_ALL_WARP_FLAGS` camera rail reset so gameplay resumes with zero
/// sub-frame interpolation smear across the cutscene-to-gameplay cut.
pub fn apply_post_cutscene_handoff(
    sim: &mut SimulationCore,
    event_camera: &mut EventCameraSystem,
    post_pos: Option<[f32; 3]>,
    post_yaw: Option<f32>,
    restore_policy: PostSequenceRestorePolicy,
) {
    let target_pos = post_pos.map_or(sim.scenario.player_position, Vec3::from_array);
    let target_yaw = post_yaw.unwrap_or(sim.scenario.player_yaw);

    // 1. Reset locomotion velocity & animation to Stand (`sh2pc.exe` `0x005395a0`, called at
    //    `0x005a078a`, `0x0059f4da`, `0x0059f5fa`) and `shCharacterSetPosAfterDemo` (`0x0011f770`
    //    / `0x005396c0`): snap player + prev_player + flashlight sweep.
    sim.reset_locomotion_to_idle();
    sim.snap_player_transform(target_pos, target_yaw);

    // 2. Exit cutscene handoff cleanly and assert `VC_ALL_WARP_FLAGS` (`VC_RD_WARP_IN_F` semantics)
    //    so both PS2 `.cam` rail camera and modern OTS/FPS cameras snap with `prev == curr`.
    event_camera.script_camera.vc_flags |= VC_ALL_WARP_FLAGS;
    let _ = restore_policy;
    sim.camera.reset_to_player(target_pos, target_yaw);
    sim.camera.prev_snapshot = sim.camera.curr_snapshot;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        target_pos,
        target_yaw,
        &sim.camera.curr_snapshot,
    );
}
