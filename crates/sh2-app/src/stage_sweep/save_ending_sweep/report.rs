//! JSON and HTML report writer for `--save-ending-sweep`.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::stage_sweep::report::escape_html;
use serde::{Deserialize, Serialize};

/// Single save/load or ending audit record emitted by `--save-ending-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveEndingAuditEntry {
    /// Machine-readable case ID.
    pub case_id: String,
    /// Human-readable title.
    pub title: String,
    /// Overall pass verdict.
    pub passed: bool,
    /// Concise result detail string.
    pub detail: String,
    /// Diagnostic notes.
    pub notes: Vec<String>,
}

impl SaveEndingAuditEntry {
    /// Constructs a [`SaveEndingAuditEntry`].
    pub fn new(
        case_id: &str,
        title: &str,
        passed: bool,
        detail: String,
        notes: Vec<String>,
    ) -> Self {
        Self {
            case_id: case_id.to_string(),
            title: title.to_string(),
            passed: passed && notes.is_empty(),
            detail,
            notes,
        }
    }
}

/// Top-level summary written to `report.json` by `--save-ending-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveEndingSweepSummary {
    /// Total save/ending cases run.
    pub total_cases: usize,
    /// Cases passing all checks.
    pub passed_count: usize,
    /// Cases failing one or more checks.
    pub failed_count: usize,
    /// Wall-clock duration in seconds.
    pub elapsed_seconds: f64,
    /// Output directory.
    pub out_dir: String,
    /// Per-case records.
    pub entries: Vec<SaveEndingAuditEntry>,
}

impl fmt::Display for SaveEndingSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "SH2 Save/Load & Ending Sweep: {}/{} passed ({} failed) | {:.3}s",
            self.passed_count, self.total_cases, self.failed_count, self.elapsed_seconds
        )?;
        for e in self.entries.iter().filter(|e| !e.passed) {
            writeln!(f, "  FAIL {}: {}", e.case_id, e.notes.join("; "))?;
        }
        writeln!(f, "  Report: {}/report.json", self.out_dir)
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_save_ending_sweep_reports(
    out_dir: &Path,
    summary: &SaveEndingSweepSummary,
) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed to serialize save/ending sweep report: {e}"))?;
    fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed to write report.json: {e}"))?;

    let mut rows = String::new();
    for e in &summary.entries {
        let status = if e.passed { "PASS" } else { "FAIL" };
        let cls = if e.passed { "pass" } else { "fail" };
        rows.push_str(&format!(
            "<tr class=\"{cls}\"><td>{}</td><td>{}</td><td>{}</td><td>{status}</td><td>{}</td></tr>\n",
            escape_html(&e.case_id),
            escape_html(&e.title),
            escape_html(&e.detail),
            escape_html(&e.notes.join("; "))
        ));
    }

    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>SH2 Save/Load &amp; Ending Sweep</title>\
<style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:16px}}\
table{{border-collapse:collapse;width:100%;font-size:13px}}th,td{{border:1px solid #333;padding:4px 8px;text-align:left}}\
tr.pass td:nth-child(4){{color:#6f6}}tr.fail{{background:#311}}tr.fail td:nth-child(4){{color:#f66}}</style></head>\
<body><h1>SH2 Save/Load &amp; Ending Sweep ({}/{} passed, {:.3}s)</h1>\
<table><thead><tr><th>ID</th><th>Case</th><th>Detail</th><th>Status</th><th>Notes</th></tr></thead>\
<tbody>{rows}</tbody></table></body></html>",
        summary.passed_count, summary.total_cases, summary.elapsed_seconds
    );
    fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed to write index.html: {e}"))?;
    Ok(())
}
