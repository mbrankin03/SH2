//! Automated Campaign Sweep (`--campaign-sweep`, `SH2-381`) auditing:
//! - Door & stage-warp transitions across all 58 retail stages ([`doors`]),
//! - Cataloged DramaDemo cutscene assets & post-cutscene exit handoffs ([`cutscenes`]), and
//! - Declarative golden-path progression flag invariants ([`flags`]).
//!
//! Writes `<out_dir>/report.json` and `<out_dir>/index.html` ([`report`]).

pub mod cutscenes;
pub mod doors;
pub mod flags;
pub mod report;

use std::fmt;
use std::path::PathBuf;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use sh2_assets::AssetPathResolver;

pub use cutscenes::{
    audit_all_cutscenes, resolve_cutscene_post_pose, simulate_cutscene_exit_handoff,
    CutsceneAuditEntry, CutsceneAuditSummary,
};
pub use doors::{
    audit_all_door_transitions, evaluate_cam_slot, evaluate_floor_ground, ps2_floor_probe_bounds,
    DoorAuditSummary, DoorTransitionAuditEntry,
};
pub use flags::{audit_progression_flags, ProgressionFlagCheckEntry, ProgressionFlagSummary};
pub use report::{build_campaign_sweep_html, write_campaign_sweep_reports};

/// Configuration for [`run_campaign_sweep`].
#[derive(Debug, Clone)]
pub struct CampaignSweepConfig {
    /// Output directory where `report.json` and `index.html` will be written.
    pub out_dir: PathBuf,
    /// When `true`, also runs headless `wgpu` non-black/non-void frame checks on flagged and
    /// sampled door/warp destinations (`--campaign-sweep-gpu`).
    pub enable_gpu_check: bool,
}

impl Default for CampaignSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("target/campaign_sweep"),
            enable_gpu_check: false,
        }
    }
}

/// Top-level aggregate summary for `--campaign-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignSweepSummary {
    /// Total wall-clock elapsed time in seconds.
    pub elapsed_seconds: f64,
    /// Output directory containing `report.json` and `index.html`.
    pub out_dir: String,
    /// Door & stage-warp transition audit summary across all 58 stages.
    pub doors: DoorAuditSummary,
    /// DramaDemo cutscene asset & exit handoff audit summary.
    pub cutscenes: CutsceneAuditSummary,
    /// Declarative progression flag assertion summary.
    pub flags: ProgressionFlagSummary,
}

impl CampaignSweepSummary {
    /// Returns total failed audits across doors, cutscenes, and progression flags.
    #[must_use]
    pub fn total_failed(&self) -> usize {
        self.doors.failed_count + self.cutscenes.failed_count + self.flags.failed_count
    }
}

impl fmt::Display for CampaignSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SH2 Campaign Sweep ({:.2}s): Doors {}/{} passed ({} failed: {} floor, {} cam) | \
             Cutscenes {}/{} passed ({} failed) | Flags {}/{} passed ({} failed). \
             Report: {}/index.html",
            self.elapsed_seconds,
            self.doors.passed_count,
            self.doors.total_transitions,
            self.doors.failed_count,
            self.doors.floor_failure_count,
            self.doors.cam_failure_count,
            self.cutscenes.passed_count,
            self.cutscenes.total_cutscenes,
            self.cutscenes.failed_count,
            self.flags.passed_count,
            self.flags.total_checks,
            self.flags.failed_count,
            self.out_dir
        )
    }
}

/// Executes the full automated `--campaign-sweep` audit and writes `report.json` + `index.html`
/// into `config.out_dir`.
pub fn run_campaign_sweep(config: &CampaignSweepConfig) -> Result<CampaignSweepSummary, String> {
    let t0 = Instant::now();
    let resolver = AssetPathResolver::resolve();

    let doors = audit_all_door_transitions(&resolver, config.enable_gpu_check);
    let cutscenes = audit_all_cutscenes(&resolver);
    let flags = audit_progression_flags();

    let summary = CampaignSweepSummary {
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        doors,
        cutscenes,
        flags,
    };

    write_campaign_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
