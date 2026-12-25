//! Headless interactive puzzle sweep across all 4 Riddle difficulties (`--puzzle-sweep`).
//!
//! Drives authentic input sequences (both wrong-input rejection and full solve + reward/flag
//! verification) through every Act 1 & Act 2 puzzle across `Easy`, `Normal`, `Hard`, and `Extra`.

pub mod act1;
pub mod act2;
pub mod report;

use std::path::PathBuf;
use std::time::Instant;

use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::events::{init_new_game, ClearData, EventFlags, PuzzleState, Sh2Rng};

pub use report::{write_puzzle_sweep_reports, PuzzleAuditEntry, PuzzleSweepSummary};

/// Initializes a fresh `(EventFlags, PuzzleState, Sh2Rng)` for `riddle` using authentic
/// `init_new_game` (`FlagInit` `0x0048aa20`), unlocking `Extra` Riddle via `ClearData` when requested.
pub(crate) fn make_riddle_state(
    riddle: RiddleDifficulty,
    seed: u32,
) -> (EventFlags, PuzzleState, Sh2Rng) {
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut rng = Sh2Rng::new(seed);
    let clear = if riddle == RiddleDifficulty::Extra {
        ClearData {
            endings_seen: 0x07,
            cleared_levels: ClearData::ALL_BASE_RIDDLES_CLEARED | 0x80,
            clear_count: 4,
        }
    } else {
        ClearData::default()
    };
    let req_riddle = if riddle == RiddleDifficulty::Extra {
        RiddleDifficulty::Hard
    } else {
        riddle
    };
    let _ = init_new_game(
        &mut flags,
        &mut puzzle,
        &mut rng,
        req_riddle,
        ActionDifficulty::Normal,
        clear,
    );
    (flags, puzzle, rng)
}

/// All 4 retail Riddle difficulty tiers audited by `--puzzle-sweep`.
pub const ALL_RIDDLE_DIFFICULTIES: [RiddleDifficulty; 4] = [
    RiddleDifficulty::Easy,
    RiddleDifficulty::Normal,
    RiddleDifficulty::Hard,
    RiddleDifficulty::Extra,
];

/// Configuration for [`run_puzzle_sweep`].
#[derive(Debug, Clone)]
pub struct PuzzleSweepConfig {
    /// Output directory for `report.json` and `index.html`.
    pub out_dir: PathBuf,
}

impl Default for PuzzleSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/puzzle_sweep"),
        }
    }
}

/// Runs the headless puzzle sweep across all 4 Riddle difficulties and writes reports.
pub fn run_puzzle_sweep(config: &PuzzleSweepConfig) -> Result<PuzzleSweepSummary, String> {
    let t0 = Instant::now();
    let mut entries = Vec::new();
    for riddle in ALL_RIDDLE_DIFFICULTIES {
        entries.extend(act1::audit_act1_puzzles(riddle));
        entries.extend(act2::audit_act2_puzzles(riddle));
    }

    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);

    let summary = PuzzleSweepSummary {
        total_cases: entries.len(),
        passed_count,
        failed_count,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        entries,
    };

    write_puzzle_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
