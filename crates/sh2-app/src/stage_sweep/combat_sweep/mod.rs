//! Headless live combat, grapple, and boss encounter sweep (`--combat-sweep`).
//!
//! Exercises the live 60 Hz runtime combat & AI pipeline (`AiSubsystem::update`,
//! `AiSubsystem::apply_hit_to_enemy`, `AiSubsystem::consume_boss_events`, `select_auto_aim_target`,
//! `generate_shotgun_cone_rays`, `GrappleSession`, and all 6 boss fights) checking finite state,
//! `is_attacking() == active_attack_id().is_some()` invariants, and expected boss event transitions.

pub mod bosses;
pub mod report;
pub mod scenarios;

use std::path::PathBuf;
use std::time::Instant;

pub use report::{write_combat_sweep_reports, CombatAuditEntry, CombatSweepSummary};

/// Configuration for [`run_combat_sweep`].
#[derive(Debug, Clone)]
pub struct CombatSweepConfig {
    /// Output directory for `report.json` and `index.html`.
    pub out_dir: PathBuf,
}

impl Default for CombatSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/combat_sweep"),
        }
    }
}

/// Runs all headless combat, grapple, and boss scenarios and writes `report.json` + `index.html`.
pub fn run_combat_sweep(config: &CombatSweepConfig) -> Result<CombatSweepSummary, String> {
    let t0 = Instant::now();
    let mut entries = Vec::new();
    entries.extend(scenarios::run_core_combat_scenarios());
    entries.extend(bosses::run_all_boss_scenarios());

    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);
    let total_ticks: usize = entries.iter().map(|e| e.ticks_simulated).sum();

    let summary = CombatSweepSummary {
        total_scenarios: entries.len(),
        passed_count,
        failed_count,
        total_ticks_simulated: total_ticks,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        entries,
    };

    write_combat_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
