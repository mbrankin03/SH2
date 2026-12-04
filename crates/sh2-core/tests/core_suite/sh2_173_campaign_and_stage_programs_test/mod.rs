//! SH2-173 Parity & Integration Test Suite:
//! - `connectStageInit` (`0x0020bd60`) & `connectRoomInit` (`0x0020be10`) hooks
//! - `run_prologue` NG+ `ClearData`, `effective_riddle` propagation, RNG seed, & `BornFromAWish` flags 5/24
//! - Live `EndingPointTracker` (`EvProgEndingJudge` `0x00576490`) campaign wiring
//! - `MultiFloorElevatorPanel` & `PushableObjectKind` runtime wiring
//! - Full 58-stage `ev_prog` VA parity & coroutine execution across all 8 modular act/region files.

use sh2_core::campaign::room_name::{room_name, room_name_for_stage_pos};
use sh2_core::campaign::stage_hooks::{eval_room_init_hook, eval_stage_init_hook};
use sh2_core::campaign::{
    CampaignOrchestrator, CampaignPhase, CampaignTickInput, ConnectStep, RoomLoadTarget,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::endings::{
    EndingPointTracker, MainEndingKind, PlayingInfo, FLAG_ENDING_IN_WATER, FLAG_ENDING_LEAVE,
    FLAG_ENDING_MARIA, FLAG_ENDING_REBIRTH, FLAG_HOSPITAL_ROOF_DIARY,
    FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK, FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE,
    REBIRTH_RITUAL_ITEM_IDS,
};
use sh2_core::events::horror_triggers::StageEventDispatcher;
use sh2_core::events::stage_programs::endings::DOG_ENDING_DEMO_NO;
use sh2_core::events::stage_programs::find_static_prog_spec;
use sh2_core::events::{
    ClearData, EventFlags, PuzzleState, Sh2Rng, StageProgramRunner, PROG_KEY_B, PROG_KEY_DOWN,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_core::world::{
    ElevatorKind, FLAG_APART_CLOCK_PUSHED, FLAG_APART_CLOCK_SOLVED, FLAG_HOSPITAL_B1_SHELF_PUSHED,
};

mod prologue_and_endings;
mod stage_runners_and_vas;
