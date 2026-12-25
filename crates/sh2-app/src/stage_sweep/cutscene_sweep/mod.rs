//! Headless DramaDemo (`.dds`) full-playback cutscene sweep (`--cutscene-sweep`).
//!
//! Steps every cataloged retail `.dds` cutscene through `DramaDemoPlayer` at 60 Hz from frame 0
//! to `DramaDemoStep::Finished`, verifying camera cuts, actor transforms, `fade_alpha` bounds,
//! subtitle window triggers, voice-sync lifecycle, and optional headless GPU non-void rendering.

pub mod report;
pub mod runner;

use std::path::PathBuf;
use std::time::Instant;

use sh2_assets::AssetPathResolver;

pub use report::{write_cutscene_sweep_reports, CutscenePlaybackAuditEntry, CutsceneSweepSummary};
pub use runner::audit_all_cutscenes_playback;

/// Configuration for [`run_cutscene_sweep`].
#[derive(Debug, Clone)]
pub struct CutsceneSweepConfig {
    /// Output directory for `report.json` and `index.html`.
    pub out_dir: PathBuf,
    /// Optional headless GPU non-void frame check on each cutscene's stage room.
    pub enable_gpu_check: bool,
}

impl Default for CutsceneSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/cutscene_sweep"),
            enable_gpu_check: false,
        }
    }
}

/// Runs the headless DramaDemo cutscene playback sweep and writes `report.json` + `index.html`.
pub fn run_cutscene_sweep(config: &CutsceneSweepConfig) -> Result<CutsceneSweepSummary, String> {
    let t0 = Instant::now();
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return Err(format!(
            "Retail Silent Hill 2 data/ directory not found at {}",
            resolver.data_dir.display()
        ));
    }

    let entries = audit_all_cutscenes_playback(&resolver, config.enable_gpu_check)?;
    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);
    let total_ticks_simulated: usize = entries.iter().map(|e| e.ticks_simulated).sum();
    let total_camera_cuts: usize = entries.iter().map(|e| e.camera_cut_count).sum();
    let total_subtitle_windows: usize = entries.iter().map(|e| e.subtitle_window_count).sum();

    let summary = CutsceneSweepSummary {
        total_cutscenes: entries.len(),
        passed_count,
        failed_count,
        total_ticks_simulated,
        total_camera_cuts,
        total_subtitle_windows,
        gpu_check_enabled: config.enable_gpu_check,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        entries,
    };

    write_cutscene_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
