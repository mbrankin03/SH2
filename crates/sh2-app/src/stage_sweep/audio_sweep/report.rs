//! JSON and HTML report writer for `--audio-sweep`.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::stage_sweep::report::escape_html;
use serde::{Deserialize, Serialize};

/// Single offline audio check record emitted by `--audio-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioAuditEntry {
    /// Machine-readable check ID.
    pub check_id: String,
    /// Human-readable check title.
    pub title: String,
    /// Total stereo PCM frames rendered/analyzed.
    pub frames_rendered: usize,
    /// Peak absolute sample amplitude observed.
    pub peak_amplitude: f32,
    /// RMS signal level observed.
    pub rms_level: f32,
    /// `true` when all samples were finite and within safe amplitude bounds.
    pub signal_clean: bool,
    /// `true` when non-silent audio output was verified.
    pub non_silent: bool,
    /// Overall pass verdict.
    pub passed: bool,
    /// Diagnostic notes.
    pub notes: Vec<String>,
}

impl AudioAuditEntry {
    /// Constructs an [`AudioAuditEntry`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        check_id: &str,
        title: &str,
        frames_rendered: usize,
        peak_amplitude: f32,
        rms_level: f32,
        signal_clean: bool,
        non_silent: bool,
        notes: Vec<String>,
    ) -> Self {
        let passed = signal_clean && non_silent && notes.is_empty();
        Self {
            check_id: check_id.to_string(),
            title: title.to_string(),
            frames_rendered,
            peak_amplitude,
            rms_level,
            signal_clean,
            non_silent,
            passed,
            notes,
        }
    }
}

/// Top-level summary written to `report.json` by `--audio-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSweepSummary {
    /// Total audio checks run.
    pub total_checks: usize,
    /// Checks passing all invariants.
    pub passed_count: usize,
    /// Checks failing one or more invariants.
    pub failed_count: usize,
    /// Total stereo PCM frames analyzed.
    pub total_frames_rendered: usize,
    /// Wall-clock duration in seconds.
    pub elapsed_seconds: f64,
    /// Output directory.
    pub out_dir: String,
    /// Per-check records.
    pub entries: Vec<AudioAuditEntry>,
}

impl fmt::Display for AudioSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "SH2 Audio PCM Sweep: {}/{} passed ({} failed) | {} frames | {:.2}s",
            self.passed_count,
            self.total_checks,
            self.failed_count,
            self.total_frames_rendered,
            self.elapsed_seconds
        )?;
        for e in self.entries.iter().filter(|e| !e.passed) {
            writeln!(f, "  FAIL {}: {}", e.check_id, e.notes.join("; "))?;
        }
        writeln!(f, "  Report: {}/report.json", self.out_dir)
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_audio_sweep_reports(
    out_dir: &Path,
    summary: &AudioSweepSummary,
) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed to serialize audio sweep report: {e}"))?;
    fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed to write report.json: {e}"))?;

    let mut rows = String::new();
    for e in &summary.entries {
        let status = if e.passed { "PASS" } else { "FAIL" };
        let cls = if e.passed { "pass" } else { "fail" };
        rows.push_str(&format!(
            "<tr class=\"{cls}\"><td>{}</td><td>{}</td><td>{}</td><td>{:.4}</td><td>{:.4}</td><td>{}</td><td>{status}</td><td>{}</td></tr>\n",
            escape_html(&e.check_id),
            escape_html(&e.title),
            e.frames_rendered,
            e.peak_amplitude,
            e.rms_level,
            e.signal_clean,
            escape_html(&e.notes.join("; "))
        ));
    }

    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>SH2 Audio PCM Sweep</title>\
<style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:16px}}\
table{{border-collapse:collapse;width:100%;font-size:13px}}th,td{{border:1px solid #333;padding:4px 8px;text-align:left}}\
tr.pass td:nth-child(7){{color:#6f6}}tr.fail{{background:#311}}tr.fail td:nth-child(7){{color:#f66}}</style></head>\
<body><h1>SH2 Audio PCM Sweep ({}/{} passed, {:.2}s)</h1>\
<table><thead><tr><th>ID</th><th>Check</th><th>Frames</th><th>Peak</th><th>RMS</th><th>Clean</th><th>Status</th><th>Notes</th></tr></thead>\
<tbody>{rows}</tbody></table></body></html>",
        summary.passed_count, summary.total_checks, summary.elapsed_seconds
    );
    fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed to write index.html: {e}"))?;
    Ok(())
}
