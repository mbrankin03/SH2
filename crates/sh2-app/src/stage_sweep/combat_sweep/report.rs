//! JSON and HTML report writer for `--combat-sweep`.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::stage_sweep::report::escape_html;
use serde::{Deserialize, Serialize};

/// Single combat/boss scenario audit record emitted by `--combat-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatAuditEntry {
    /// Machine-readable scenario ID.
    pub scenario_id: String,
    /// Human-readable title.
    pub title: String,
    /// Number of 60 Hz ticks simulated.
    pub ticks_simulated: usize,
    /// `true` when finite-transform & `is_attacking()` invariants held on every tick.
    pub invariants_ok: bool,
    /// `true` when the expected combat/boss goal state was reached.
    pub goal_reached: bool,
    /// Overall pass verdict.
    pub passed: bool,
    /// Diagnostic notes.
    pub notes: Vec<String>,
}

impl CombatAuditEntry {
    /// Constructs a [`CombatAuditEntry`].
    pub fn new(
        scenario_id: &str,
        title: &str,
        ticks_simulated: usize,
        invariants_ok: bool,
        goal_reached: bool,
        notes: Vec<String>,
    ) -> Self {
        let passed = invariants_ok && goal_reached && notes.is_empty();
        Self {
            scenario_id: scenario_id.to_string(),
            title: title.to_string(),
            ticks_simulated,
            invariants_ok,
            goal_reached,
            passed,
            notes,
        }
    }
}

/// Top-level summary written to `report.json` by `--combat-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatSweepSummary {
    /// Total combat & boss scenarios run.
    pub total_scenarios: usize,
    /// Scenarios passing all checks.
    pub passed_count: usize,
    /// Scenarios failing one or more checks.
    pub failed_count: usize,
    /// Total 60 Hz ticks simulated.
    pub total_ticks_simulated: usize,
    /// Wall-clock duration in seconds.
    pub elapsed_seconds: f64,
    /// Output directory.
    pub out_dir: String,
    /// Per-scenario records.
    pub entries: Vec<CombatAuditEntry>,
}

impl fmt::Display for CombatSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "SH2 Combat & Boss Sweep: {}/{} passed ({} failed) | {} ticks | {:.3}s",
            self.passed_count,
            self.total_scenarios,
            self.failed_count,
            self.total_ticks_simulated,
            self.elapsed_seconds
        )?;
        for e in self.entries.iter().filter(|e| !e.passed) {
            writeln!(f, "  FAIL {}: {}", e.scenario_id, e.notes.join("; "))?;
        }
        writeln!(f, "  Report: {}/report.json", self.out_dir)
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_combat_sweep_reports(
    out_dir: &Path,
    summary: &CombatSweepSummary,
) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed to serialize combat sweep report: {e}"))?;
    fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed to write report.json: {e}"))?;

    let mut rows = String::new();
    for e in &summary.entries {
        let status = if e.passed { "PASS" } else { "FAIL" };
        let cls = if e.passed { "pass" } else { "fail" };
        rows.push_str(&format!(
            "<tr class=\"{cls}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{status}</td><td>{}</td></tr>\n",
            escape_html(&e.scenario_id),
            escape_html(&e.title),
            e.ticks_simulated,
            e.invariants_ok,
            e.goal_reached,
            escape_html(&e.notes.join("; "))
        ));
    }

    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>SH2 Combat &amp; Boss Sweep</title>\
<style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:16px}}\
table{{border-collapse:collapse;width:100%;font-size:13px}}th,td{{border:1px solid #333;padding:4px 8px;text-align:left}}\
tr.pass td:nth-child(6){{color:#6f6}}tr.fail{{background:#311}}tr.fail td:nth-child(6){{color:#f66}}</style></head>\
<body><h1>SH2 Combat &amp; Boss Sweep ({}/{} passed, {:.3}s)</h1>\
<table><thead><tr><th>ID</th><th>Scenario</th><th>Ticks</th><th>Invariants</th><th>Goal</th><th>Status</th><th>Notes</th></tr></thead>\
<tbody>{rows}</tbody></table></body></html>",
        summary.passed_count, summary.total_scenarios, summary.elapsed_seconds
    );
    fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed to write index.html: {e}"))?;
    Ok(())
}
