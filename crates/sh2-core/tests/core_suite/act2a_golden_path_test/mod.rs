//! Act 2A (`Stages 28..=38`) Headless Golden-Path & 1:1 Parity Integration Tests (`SH2-250`).
//!
//! Decomposed into focused submodules (`AGENTS.md` §2):
//! - [`puzzles_and_pickups`]: All 13 pickups, Stage 30 `prog[2,3,4,5,7]` exact 1:1 parity, Prison
//!   Gallows & Trapdoor, Labyrinth Cube/Wire Cutter/6 Hanged Men (all 4 riddle difficulties +
//!   `room 0x8b` reset)/Key of Persecuted, and Toluca Lake Rebirth/UFO.
//! - [`bosses_and_campaign`]: Abstract Daddy & Eddie 2-room boss spawns/despawns/flags (`334`,
//!   `373`, `374`, `626`), `GoldenPathRunner` Stages `28 -> 39` + `savepack` checkpoints, and
//!   all 23 `ACT2A_DRAMA_DEMO_CATALOG` `.dds`/`.mes`/`.map` retail asset checks.

mod bosses_and_campaign;
mod puzzles_and_pickups;

use std::path::Path;

use sh2_assets::AssetPathResolver;
use sh2_core::config::RiddleDifficulty;
use sh2_core::events::{
    EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_DOWN, PROG_KEY_RIGHT,
};
use sh2_core::inventory::InventoryManager;

pub(super) const RETAIL_ROOT: &str =
    "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";

pub(super) fn retail_resolver() -> Option<AssetPathResolver> {
    if !Path::new(&format!("{RETAIL_ROOT}/data/bg/ps/ps01.map")).exists() {
        return None;
    }
    Some(AssetPathResolver::resolve())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_prog_to_completion(
    stage: u8,
    prog_no: u8,
    completion_flag: Option<u16>,
    inputs: &[u32],
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inv: &mut InventoryManager,
    riddle: RiddleDifficulty,
) -> (StageProgramRunner, Vec<u32>) {
    let mut runner = StageProgramRunner::new();
    let mut overlay = sh2_core::cutaway::CutawayOverlayEngine::new();
    let mut all_ses = Vec::new();
    runner.start(stage, prog_no, completion_flag.unwrap_or(0));
    for &down in inputs {
        if !runner.is_running() {
            break;
        }
        runner.tick_with_campaign(
            down,
            down,
            1.0 / 60.0,
            flags,
            puzzle,
            inv,
            &mut overlay,
            riddle,
            None,
            None,
            None,
        );
        all_ses.extend_from_slice(runner.sound_effects());
    }
    for _ in 0..8 {
        if !runner.is_running() {
            break;
        }
        runner.tick_with_campaign(
            PROG_KEY_A,
            PROG_KEY_A,
            1.0 / 60.0,
            flags,
            puzzle,
            inv,
            &mut overlay,
            riddle,
            None,
            None,
            None,
        );
        all_ses.extend_from_slice(runner.sound_effects());
    }
    assert!(
        !runner.is_running(),
        "Stage {stage} prog[{prog_no}] did not finish cleanly"
    );
    (runner, all_ses)
}

pub(super) fn move_3x3_inputs(from: u8, to: u8) -> Vec<u32> {
    let mut out = Vec::new();
    let (fr, fc) = (from / 3, from % 3);
    let (tr, tc) = (to / 3, to % 3);
    let dr = (tr + 3 - fr) % 3;
    let dc = (tc + 3 - fc) % 3;
    out.extend(std::iter::repeat_n(PROG_KEY_DOWN, usize::from(dr)));
    out.extend(std::iter::repeat_n(PROG_KEY_RIGHT, usize::from(dc)));
    out.push(PROG_KEY_A);
    out
}
