//! Headless live combat, grapple, and boss encounter sweep (`--combat-sweep`).
//!
//! Exercises the live 60 Hz runtime combat & AI pipeline (`AiSubsystem::update`,
//! `AiSubsystem::apply_hit_to_enemy`, `AiSubsystem::consume_boss_events`, `select_auto_aim_target`,
//! `generate_shotgun_cone_rays`, `GrappleSession`, and all 6 boss fights) checking finite state,
//! `is_attacking() == active_attack_id().is_some()` invariants, and expected boss event transitions.

pub mod bosses;
pub mod flesh_lips_capture;
pub mod report;
pub mod scenarios;

use std::path::PathBuf;
use std::time::Instant;

use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::AiSubsystem;

pub use report::{write_combat_sweep_reports, CombatAuditEntry, CombatSweepSummary};

/// Shared per-tick invariant check across all combat and boss scenarios:
/// verifies finite position/yaw/HP and `is_attacking() == active_attack_id().is_some()` for all
/// creatures with `SH2_ATTACK_LIST` IDs (`RoomInsect` has `active_attack_id() == None` by design
/// because Mary's moth swarm uses `SPEC_MARY_MOTH_SWARM` directly).
pub(crate) fn check_ai_invariants(ai: &AiSubsystem, notes: &mut Vec<String>) -> bool {
    for e in &ai.enemies {
        if !e.position().is_finite() || !e.yaw().is_finite() || !e.stats().health.is_finite() {
            notes.push(format!("non-finite enemy state for {:?}", e.species()));
            return false;
        }
        if !matches!(e.species(), EnemySpecies::RoomInsect)
            && e.is_attacking() != e.active_attack_id().is_some()
        {
            notes.push(format!(
                "is_attacking() desynced from active_attack_id() for {:?}",
                e.species()
            ));
            return false;
        }
    }
    true
}

/// Configuration for [`run_combat_sweep`].
#[derive(Debug, Clone)]
pub struct CombatSweepConfig {
    /// Output directory for `report.json` and `index.html`.
    pub out_dir: PathBuf,
    /// When `true`, also captures 90 real 3D `wgpu` frames (30 fps) of the live Brookhaven
    /// Hospital (`hp37`) Flesh Lips x3 boss fight into `<out_dir>/flesh_lips_hp37/`.
    pub enable_gpu_capture: bool,
}

impl Default for CombatSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/combat_sweep"),
            enable_gpu_capture: false,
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
    if config.enable_gpu_capture {
        let frames = flesh_lips_capture::capture_flesh_lips_boss_room_frames(&config.out_dir)?;
        tracing::info!(
            "Captured {frames} live 3D GPU frames of Flesh Lips boss fight in {}/flesh_lips_hp37/",
            config.out_dir.display()
        );
    }
    Ok(summary)
}
