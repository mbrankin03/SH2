//! JSON and HTML report writer for `--cutscene-sweep`.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::stage_sweep::report::escape_html;
use serde::{Deserialize, Serialize};
use sh2_core::cutscene::DramaDemoPlayInfo;

/// Per-cutscene playback audit record emitted by `--cutscene-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutscenePlaybackAuditEntry {
    /// Engine cutscene ID (`demo_no`).
    pub demo_no: u16,
    /// Short cutscene ID.
    pub id: String,
    /// Human-readable cutscene title.
    pub title: String,
    /// Relative `.dds` path.
    pub dds_path: String,
    /// Total 30 FPS frames in `.dds` header.
    pub dds_total_frames: u32,
    /// Actor track count.
    pub actor_count: usize,
    /// Number of 60 Hz ticks simulated.
    pub ticks_simulated: usize,
    /// Number of hard camera cuts observed.
    pub camera_cut_count: usize,
    /// Number of distinct subtitle message IDs displayed.
    pub subtitle_window_count: usize,
    /// Minimum `fade_alpha` observed.
    pub fade_min: f32,
    /// Maximum `fade_alpha` observed.
    pub fade_max: f32,
    /// Whether `DramaDemoStep::Finished` was reached within the safety tick cap.
    pub finished_cleanly: bool,
    /// Whether all camera snapshots were finite and valid.
    pub camera_ok: bool,
    /// Whether all actor transforms and animation frames were finite.
    pub actors_ok: bool,
    /// Whether `fade_alpha` stayed finite within `[0.0, 1.0]`.
    pub fade_ok: bool,
    /// Whether voice preload/start/stop lifecycle matched expectations.
    pub voice_lifecycle_ok: bool,
    /// Optional headless GPU non-void frame verdict.
    pub gpu_non_void_ok: Option<bool>,
    /// Overall pass verdict.
    pub passed: bool,
    /// Diagnostic notes.
    pub notes: Vec<String>,
}

impl CutscenePlaybackAuditEntry {
    /// Constructs a failed entry when the `.dds` file could not be loaded or parsed.
    pub fn failed_load(info: &DramaDemoPlayInfo, notes: Vec<String>) -> Self {
        Self {
            demo_no: info.demo_no,
            id: info.id.to_string(),
            title: info.title.to_string(),
            dds_path: info.dds_path.to_string(),
            dds_total_frames: 0,
            actor_count: 0,
            ticks_simulated: 0,
            camera_cut_count: 0,
            subtitle_window_count: 0,
            fade_min: 0.0,
            fade_max: 0.0,
            finished_cleanly: false,
            camera_ok: false,
            actors_ok: false,
            fade_ok: false,
            voice_lifecycle_ok: false,
            gpu_non_void_ok: None,
            passed: false,
            notes,
        }
    }
}

/// Top-level summary written to `report.json` by `--cutscene-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutsceneSweepSummary {
    /// Total cataloged cutscenes audited.
    pub total_cutscenes: usize,
    /// Cutscenes passing all checks.
    pub passed_count: usize,
    /// Cutscenes failing one or more checks.
    pub failed_count: usize,
    /// Total 60 Hz ticks simulated across all cutscenes.
    pub total_ticks_simulated: usize,
    /// Total hard camera cuts observed.
    pub total_camera_cuts: usize,
    /// Total subtitle windows triggered.
    pub total_subtitle_windows: usize,
    /// Whether optional GPU non-void frame checking was enabled.
    pub gpu_check_enabled: bool,
    /// Wall-clock duration in seconds.
    pub elapsed_seconds: f64,
    /// Output directory.
    pub out_dir: String,
    /// Per-cutscene records.
    pub entries: Vec<CutscenePlaybackAuditEntry>,
}

impl fmt::Display for CutsceneSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "SH2 Cutscene Sweep: {}/{} passed ({} failed) | {} ticks | {} cam cuts | {} subtitles | {:.2}s",
            self.passed_count,
            self.total_cutscenes,
            self.failed_count,
            self.total_ticks_simulated,
            self.total_camera_cuts,
            self.total_subtitle_windows,
            self.elapsed_seconds
        )?;
        for entry in self.entries.iter().filter(|e| !e.passed).take(15) {
            writeln!(
                f,
                "  FAIL demo {:>3} ({}): {}",
                entry.demo_no,
                entry.id,
                entry.notes.join("; ")
            )?;
        }
        writeln!(f, "  Report: {}/report.json", self.out_dir)
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_cutscene_sweep_reports(
    out_dir: &Path,
    summary: &CutsceneSweepSummary,
) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed to serialize cutscene sweep report: {e}"))?;
    fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed to write report.json: {e}"))?;

    let mut rows = String::new();
    for e in &summary.entries {
        let status = if e.passed { "PASS" } else { "FAIL" };
        let cls = if e.passed { "pass" } else { "fail" };
        rows.push_str(&format!(
            "<tr class=\"{cls}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.2}..{:.2}</td><td>{status}</td><td>{}</td></tr>\n",
            e.demo_no,
            escape_html(&e.id),
            e.dds_total_frames,
            e.actor_count,
            e.ticks_simulated,
            e.camera_cut_count,
            e.subtitle_window_count,
            e.fade_min,
            e.fade_max,
            escape_html(&e.notes.join("; "))
        ));
    }

    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>SH2 Cutscene Sweep</title>\
<style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:16px}}\
table{{border-collapse:collapse;width:100%;font-size:13px}}th,td{{border:1px solid #333;padding:4px 8px;text-align:left}}\
tr.pass td:nth-child(9){{color:#6f6}}tr.fail{{background:#311}}tr.fail td:nth-child(9){{color:#f66}}</style></head>\
<body><h1>SH2 Cutscene Sweep ({}/{} passed, {:.2}s)</h1>\
<table><thead><tr><th>Demo</th><th>ID</th><th>Frames</th><th>Actors</th><th>Ticks</th><th>Cam Cuts</th><th>Subtitles</th><th>Fade</th><th>Status</th><th>Notes</th></tr></thead>\
<tbody>{rows}</tbody></table></body></html>",
        summary.passed_count, summary.total_cutscenes, summary.elapsed_seconds
    );
    fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed to write index.html: {e}"))?;
    Ok(())
}
