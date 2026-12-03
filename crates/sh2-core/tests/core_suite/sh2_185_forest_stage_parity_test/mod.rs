//! SH2-185: Deterministic 1:1 parity and real retail-asset integration tests for
//! `stg_forest.c` (Stage 4: Forest Trail & Graveyard `ca11..ca28`, `sh2pc.exe` `0x0059f2b0..0x005a0804`).
//!
//! Verifies:
//! - Complete `ACT1_FOREST_EVENT_LIST` (22 entries, `0x008e6ff8`), `ACT1_FOREST_EV_POS` (`0x008e6e88`),
//!   `ACT1_FOREST_EV_PROGS` (`0x008e7438`), and `ACT1_FOREST_MODEL_LIST` (`0x008e7470`: `0x0300`, `0x0303`,
//!   `0x0746`, `0x055d`).
//! - All 7 `ev_prog` coroutines (`0x0059f2b0`, `0x005a0570`, `0x0059f4a0`, `0x0059f5c0`,
//!   `0x0059fac0`, `0x0059f6e0`, `0x0059fb00`).
//! - `EvRoomInit` (`0x0059fb60`), `EvSoundCallAfterLoad` (`0x0059fc70`), `EvAllTime` (`0x0059fcf0`),
//!   and `EvBgmControl` (`0x005a0260`).
//! - End-to-end progression `ob01 (Stage 3) -> ca11 (Stage 4) -> Well Save -> Angela Graveyard cutscene
//!   (real retail haka_agl.dds frame-by-frame playback) -> Ranch -> cb54 (Stage 5 Town East)` plus
//!   `ca11 -> ob01` return transition and real retail `.cld` footstep materials / `.mes` / `.mdl` / `.aix`.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::{decode_aix, parse_cld, parse_demo_dds, parse_mdl, parse_mes};
use sh2_core::campaign::cutscene_handoff::apply_post_demo_stage_flags_with_rng;
use sh2_core::campaign::{
    resolve_stage_manifest, CampaignOrchestrator, CampaignPhase, CampaignTickInput, OverlayMenuKind,
};
use sh2_core::collision::SurfaceMaterial;
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::cutscene::{find_drama_demo_by_no, DramaDemoPlayer, DramaDemoStep};
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, act1_eval_bgm_control_with_demo_no, act1_stage_descriptor,
    Act1StageId, Act1VanillaFixesConfig,
};
use sh2_core::events::{
    stage4_eval_room_init_angela, stage4_eval_sound_call_after_load, EventFlags,
    ForestAmbientState, Sh2Rng, StageProgramRunner, PROG_KEY_A, STG4_ANGELA_ANIM_AFTER_DEMO,
    STG4_ANGELA_ANIM_BEFORE_DEMO, STG4_ANGELA_GRAVE_DEMO_NO, STG4_ANGELA_POS_AFTER_DEMO,
    STG4_ANGELA_POS_BEFORE_DEMO, STG4_ANGELA_TALK_DEMO_NO, STG4_ANGELA_YAW, STG4_CHAINSAW_SE_POS,
    STG4_CHARA_ANGELA, STG4_FLAG_AMBIENT_MUTE, STG4_FLAG_ANGELA_MET, STG4_FLAG_ANGELA_TALK_VARIANT,
    STG4_FLAG_CHAINSAW_TAKEN, STG4_FLAG_FIRST_SAVE_EXPLAINED, STG4_FLAG_LEAVE_ENDING_DONE,
    STG4_FLAG_LEAVE_ENDING_REQ, STG4_FLAG_NG_PLUS, STG4_ITEM_CHAINSAW, STG4_JAMES_DEMO3_YAW,
    STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_POST_PROG3_POS, STG4_JAMES_POST_PROG3_YAW,
    STG4_JAMES_POST_PROG4_POS, STG4_JAMES_POST_PROG4_YAW, STG4_LEAVE_ENDING_DEMO_NO,
    STG4_MSG_GET_CHAINSAW, STG4_MSG_WELL_SAVE, STG4_RUSTLE_RADIUS_MM, STG4_SE_AMBIENT_CROW,
    STG4_SE_AMBIENT_PASSER, STG4_SE_AMBIENT_RUSTLE, STG4_SE_CHAINSAW_IDLE, STG4_SE_CHAINSAW_PICKUP,
    STG4_SE_FOREST_WIND, STG4_SE_LEAVE_LETTER_A, STG4_SE_LEAVE_LETTER_B, STG4_SE_SAVE_CHIME,
    STG4_SE_TRIAL_GATE_EXIT, STG4_WELL_PICTURE, STG4_WELL_SAVE_POINT_ID, STG4_WIND_MIN_VOLUME,
};
use sh2_core::scenario::{ScenarioKind, ScenarioState};
use sh2_core::simulation::SimulationCore;

fn retail_data_root() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("SH2_DATA_DIR") {
        let path = PathBuf::from(env_dir);
        if path.is_dir() {
            return Some(path);
        }
    }
    let workspace_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data");
    workspace_path.is_dir().then_some(workspace_path)
}

mod bgm_and_retail_e2e;
mod stage4_programs;
