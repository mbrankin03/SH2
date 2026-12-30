//! Headless stage & 214-room visual, luminance, and 16×16-tile oscillation sweep subsystem
//! (`--smoke-sweep-all-stages` and `--visual-sweep-all-rooms`, `SH2-290`).

pub mod allowlist;
pub mod audio_sweep;
pub mod campaign_sweep;
pub mod catalog;
pub mod combat_sweep;
pub mod cutscene_sweep;
pub mod dispatch;
pub mod enemy_sweep;
pub mod gameplay_capture;
pub mod harness;
pub mod metrics;
pub mod oscillation;
mod pipelined;
mod prefetch;
pub mod puzzle_sweep;
pub mod report;
pub mod save_ending_sweep;
pub mod smoke;
pub mod ui_sweep;

use std::path::PathBuf;
use std::time::Instant;

use sh2_assets::AssetPathResolver;

pub use audio_sweep::{run_audio_sweep, AudioAuditEntry, AudioSweepConfig, AudioSweepSummary};
pub use campaign_sweep::{run_campaign_sweep, CampaignSweepConfig, CampaignSweepSummary};
pub use catalog::{
    enumerate_retail_sweep_catalog, CatalogFilter, SweepRoomTarget, SweepTargetKind,
};
pub use combat_sweep::{run_combat_sweep, CombatAuditEntry, CombatSweepConfig, CombatSweepSummary};
pub use cutscene_sweep::{
    run_cutscene_sweep, CutscenePlaybackAuditEntry, CutsceneSweepConfig, CutsceneSweepSummary,
};
pub use enemy_sweep::{run_enemy_sweep, EnemyClipAuditEntry, EnemySweepConfig, EnemySweepSummary};
pub use gameplay_capture::{run_headless_gameplay_capture, HeadlessGameplaySummary};
pub use harness::{HeadlessRoomHarness, DEFAULT_SWEEP_FRAMES};
pub use metrics::{
    compute_luminance_and_void, evaluate_anomalies, rgba_to_luma_bt601, AnomalyFlag,
    LuminanceStats, ScreenRect, SpatialInvariants, SweepThresholds, TileOscillationResult,
    SWEEP_FRAME_COUNT, SWEEP_HEIGHT, SWEEP_WIDTH, TILE_SIZE,
};
pub use oscillation::{
    compute_tile_oscillation, compute_tile_oscillation_with_reprojection, RotationReprojection,
};
pub use pipelined::{
    MICRO_PAN_DEG_PER_TICK, MICRO_WALK_MM_PER_TICK, SWEEP_MIN_WALL_CLEARANCE_MM,
    SWEEP_NEAR_WALL_PROBE_MM,
};
pub use puzzle_sweep::{run_puzzle_sweep, PuzzleAuditEntry, PuzzleSweepConfig, PuzzleSweepSummary};
pub use report::{
    build_four_frame_contact_strip, render_amplified_magenta_heatmap, save_rgba_png,
    write_visual_sweep_reports, RoomVisualAuditEntry, VisualSweepMode, VisualSweepSummary,
};
pub use save_ending_sweep::{
    run_save_ending_sweep, SaveEndingAuditEntry, SaveEndingSweepConfig, SaveEndingSweepSummary,
};
pub use smoke::{run_all_58_stages_smoke_sweep, StageSweepEntry, StageSweepSummary};
pub use ui_sweep::{run_ui_sweep, UiScreenAuditEntry, UiSweepConfig, UiSweepSummary};

/// Configuration for [`run_visual_sweep_all_rooms`].
#[derive(Debug, Clone)]
pub struct VisualSweepConfig {
    /// Output directory for `report.json`, `index.html`, and flagged anomaly PNGs.
    pub out_dir: PathBuf,
    /// Rendering modes to audit per room (default: `[VanillaPs2, Enhanced]`).
    pub modes: Vec<VisualSweepMode>,
    /// Consecutive pure yaw-pan frames per `(room, mode)` (default: `16`).
    pub frame_count: usize,
    /// Optional room filter / cap.
    pub filter: CatalogFilter,
    /// Anomaly detection thresholds.
    pub thresholds: SweepThresholds,
    /// Optional directory to save 1–2 clean room sample PNGs for visual proof artifacts.
    pub sample_png_dir: Option<PathBuf>,
    /// When `true`, saves frame 0 for every audited `(room, mode)` to
    /// `<out_dir>/<target_id>_<mode>.png` so `sh2-retail-bridge compare-sweep` can diff all rooms.
    pub save_all_frames: bool,
}

impl Default for VisualSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/sweep"),
            modes: vec![VisualSweepMode::VanillaPs2, VisualSweepMode::Enhanced],
            frame_count: DEFAULT_SWEEP_FRAMES,
            filter: CatalogFilter::default(),
            thresholds: SweepThresholds::default(),
            sample_png_dir: None,
            save_all_frames: false,
        }
    }
}

/// Runs the autonomous headless `wgpu` visual, luminance & `16x16`-tile oscillation sweep across
/// all cataloged retail rooms and writes `report.json` + `index.html` into `config.out_dir`.
pub fn run_visual_sweep_all_rooms(
    config: &VisualSweepConfig,
) -> Result<VisualSweepSummary, String> {
    let t0 = Instant::now();
    let resolver = AssetPathResolver::resolve();
    let targets = enumerate_retail_sweep_catalog(&resolver, &config.filter);
    if targets.is_empty() {
        return Err(format!(
            "No retail rooms discovered under {} (filter={:?})",
            resolver.data_dir.display(),
            config.filter
        ));
    }

    let mut harness = HeadlessRoomHarness::new(resolver)
        .ok_or_else(|| "No headless wgpu GPU adapter available for visual sweep".to_string())?;

    let (entries, total_frames_rendered) = harness.sweep_targets(
        &targets,
        &config.modes,
        config.frame_count,
        &config.thresholds,
        Some(&config.out_dir),
        config.sample_png_dir.as_deref(),
        config.save_all_frames,
    );

    let passed_audits = entries.iter().filter(|e| e.passed).count();
    let flagged_audits = entries.len().saturating_sub(passed_audits);
    let allowlisted_audits = entries
        .iter()
        .filter(|e| !e.allowlisted_anomalies.is_empty())
        .count();

    let summary = VisualSweepSummary {
        total_rooms: targets.len(),
        total_audits: entries.len(),
        passed_audits,
        flagged_audits,
        allowlisted_audits,
        total_frames_rendered,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        entries,
    };

    write_visual_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
