//! Headless interactive puzzle sweep across all 4 Riddle difficulties (`--puzzle-sweep`).
//!
//! Drives authentic input sequences (both wrong-input rejection and full solve + reward/flag
//! verification) through every Act 1 & Act 2 puzzle across `Easy`, `Normal`, `Hard`, and `Extra`.

pub mod act1;
pub mod act2;
pub mod report;

use std::path::PathBuf;
use std::time::Instant;

use sh2_core::config::RiddleDifficulty;

pub use report::{write_puzzle_sweep_reports, PuzzleAuditEntry, PuzzleSweepSummary};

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
