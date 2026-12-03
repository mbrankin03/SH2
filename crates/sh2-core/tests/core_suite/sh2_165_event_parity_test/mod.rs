//! Golden-vector 1:1 parity tests for `SH2-165`:
//! - `EventTriggerKind` (`0..=10`), first-match-wins, and `consume_item` (`5..=10`)
//!   (`SLUS_202.28` `EventCheck` `0x001a7ed0`, `sh2pc.exe` `0x0048e070`)
//! - `EventResultKind` (`3=Program, 4=Move, 5=MovePlusProgram, 6=Message`)
//!   (`SLUS_202.28` `EventMainStandard` `0x001a7b50`, `sh2pc.exe` `0x0048e610`)
//! - `EventListEntry::is_sentinel()` (`cond == 0 && rslt0 == 0` at `0x001a8020` / `0x0048e1a2`)
//! - `(cond >> 2) & 1` dark-room / `LightSpotOnOffCheck() == 0` gating (`0x001a80ec`)
//! - 3D `Item_List` (`gi_list`) `CharToFloat2` f16 (`pos_y`, `rot_y`) & bitfields
//!   (`ItemListElement` `0x001a9320` / `0x0048b480`, `EventItemConditionCheck` `0x001ab1a0`)
//! - `ClearData` ending bitmask (`sh2pc.exe` `0x0048d330` & `ClearEndKind`)
//! - Room 208 Grandfather Clock solved flag (`81`) & Campaign `PROG_KEY_LEFT/RIGHT` forwarding
//! - `EventMainStandard` 16-iteration same-frame chaining loop, `active_prog_completion_flag`,
//!   `MovePlusProgram` chaining, `Message` result flags, and authentic door open/close 3D SFX.

use sh2_core::campaign::retail_events::evaluate_retail_stage_events;
use sh2_core::campaign::{
    resolve_stage_manifest, CampaignOrchestrator, CampaignPhase, CampaignPickupSpawn,
    CampaignTickInput, ScreenFadeState,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode};
use sh2_core::endings::ClearEndKind;
use sh2_core::events::stages_act2::RetailItemSpawn;
use sh2_core::events::{
    evaluate_event_entry, event_check, ClearData, EventEngine, EventEvalInput, EventExecMode,
    EventFlags, StageProgramRunner, MAX_EVENT_CHAIN_ITERATIONS, PROG_KEY_A, PROG_KEY_LEFT,
    PROG_KEY_RIGHT, PZ_CLOCK,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_core::types::{
    char_to_float2, float_to_char2, EventDestShapeKind, EventListEntry, EventResultKind,
    EventShapeKind,
};
use sh2_core::world::{
    resolve_active_room_pickups, PushableObjectKind, FLAG_APART_CLOCK_PUSHED,
    FLAG_APART_CLOCK_SOLVED,
};

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f16(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&float_to_char2(v));
}

mod event_main_and_campaign;
mod triggers_and_items;
