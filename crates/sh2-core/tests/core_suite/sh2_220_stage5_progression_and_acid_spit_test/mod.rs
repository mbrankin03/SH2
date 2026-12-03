//! Golden-vector & retail-asset parity tests for `SH2-220`:
//! 1. `cb54` `saisho` trilogy `.dds` paths and concatenated `.anm`/`.cls` per-actor frame offsets.
//! 2. Stage 5 `ev_prog[8..=11]` (`sh2pc.exe` `0x0059dc80`, `0x0059dcd0`, `0x0059dcf0`, `0x0059dd10`).
//! 3. Mid-stage dynamic street enemy spawning (`sync_manifest_spawns_with_flags`) on `flag(43)`.
//! 4. Lying Figure acid spit (`enSCUAnimeExec` `0x001642f0` -> `enEfctSetPoisonFog` `0x0014e9b0`
//!    -> `enEfctMovePoisonFog` `0x0014eb70`).

use std::path::PathBuf;

use glam::Vec3;
use sh2_core::ai::creatures::anim::{CreatureAnimStateKind, LyingFigureAnimClips};
use sh2_core::ai::creatures::lying_figure::ScuState;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{DifficultyLevel, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::{CampaignOrchestrator, CampaignTickInput};
use sh2_core::config::{OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::cutscene::{find_drama_demo_by_no, DramaDemoPlayer};
use sh2_core::events::{
    EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, SE_ID_ITEM_GET,
    STG5_APARTMENT_GATE_SE_POS, STG5_FIRST_BATTLE_AFTER_DEMO_NO, STG5_FIRST_BATTLE_DEMO_NO,
    STG5_FIRST_BATTLE_EXIT_DEMO_NO, STG5_FLAG_APARTMENT_GATE_CHECKED,
    STG5_FLAG_APARTMENT_KEY_MAP_MARK, STG5_FLAG_SWAMP_ALT_CONDITION, STG5_FLAG_SWAMP_ALT_SEEN,
    STG5_FLAG_SWAMP_MONUMENT_SEEN, STG5_FLAG_TUNNEL_EXIT_DONE, STG5_ITEM_APARTMENT_GATE_KEY,
    STG5_MSG_APARTMENT_GATE_KEY_GET, STG5_MSG_APARTMENT_GATE_UNLOCK, STG5_PIC_SWAMP_ALT,
    STG5_PIC_SWAMP_DEFAULT, STG5_SE_APARTMENT_GATE_UNLOCK,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::lighting::{
    HyperSprayEmitter, POISON_FOG_GRAVITY_MM_S, POISON_FOG_MAX_ALPHA, POISON_FOG_PHASE0_TICKS_30HZ,
    POISON_FOG_PHASE1_TICKS_30HZ, POISON_FOG_PHASE2_TICKS_30HZ, POISON_FOG_RADIUS_SCALE,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()?
        .parent()?
        .join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip")
        .join("Silent Hill 2")
        .join("data");
    root.is_dir().then_some(root)
}

mod enemies_and_poison_spit;
mod stage5_progression;
