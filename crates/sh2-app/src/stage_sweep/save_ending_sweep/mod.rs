//! Headless Save/Load Round-Trip & Ending Matrix Sweep (`--save-ending-sweep`).
//!
//! Verifies:
//! 1. JSON & portable binary (`SH2S`) save/load round-trips across Main Scenario & Born From a
//!    Wish checkpoints (stages `1..=58`), plus `validate_save_data` (`CheckSaveData`) rejection of
//!    corrupted versions, out-of-range stages, negative play time, and invalid HP.
//! 2. All 6 Main Scenario endings (`Leave`, `InWater`, `Maria`, `Rebirth`, `Dog`, `Ufo`) plus
//!    `BornFromAWish`, 10-star ranking (`evaluate_star_ranking`), Hyper Spray tier mapping
//!    (`resolve_spray_power`), epilogue credits/letter-scroll/UFO-slideshow descriptors, and
//!    `ClearData` NG+ secret unlock carry-over (`evaluate_ngplus_secret_spawns`).

pub mod endings;
pub mod report;
pub mod saves;

use std::path::PathBuf;
use std::time::Instant;

pub use report::{write_save_ending_sweep_reports, SaveEndingAuditEntry, SaveEndingSweepSummary};

/// Configuration for [`run_save_ending_sweep`].
#[derive(Debug, Clone)]
pub struct SaveEndingSweepConfig {
    /// Output directory for `report.json` and `index.html`.
    pub out_dir: PathBuf,
}

impl Default for SaveEndingSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/save_ending_sweep"),
        }
    }
}

/// Runs the headless save/load & ending matrix sweep and writes `report.json` + `index.html`.
pub fn run_save_ending_sweep(
    config: &SaveEndingSweepConfig,
) -> Result<SaveEndingSweepSummary, String> {
    let t0 = Instant::now();
    let mut entries = Vec::new();
    entries.extend(saves::audit_save_load_roundtrips());
    entries.extend(endings::audit_ending_matrix_and_ngplus());

    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);

    let summary = SaveEndingSweepSummary {
        total_cases: entries.len(),
        passed_count,
        failed_count,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        entries,
    };

    write_save_ending_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
