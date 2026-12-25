//! JSON and HTML report writer for `--puzzle-sweep`.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::stage_sweep::report::escape_html;
use serde::{Deserialize, Serialize};
use sh2_core::config::RiddleDifficulty;

/// Single `(puzzle, riddle_difficulty)` audit record emitted by `--puzzle-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzleAuditEntry {
    /// Machine-readable puzzle ID.
    pub puzzle_id: String,
    /// Human-readable puzzle name.
    pub title: String,
    /// Riddle difficulty tier tested (`Easy`, `Normal`, `Hard`, `Extra`).
    pub riddle_difficulty: String,
    /// `true` when wrong/incomplete input was cleanly rejected without unlocking.
    pub wrong_input_rejected: bool,
    /// `true` when the authentic solution sequence unlocked the puzzle.
    pub solved: bool,
    /// `true` when expected event flags and reward items were granted.
    pub reward_verified: bool,
    /// Number of interactive steps/inputs driven.
    pub input_steps: usize,
    /// Overall pass verdict.
    pub passed: bool,
    /// Diagnostic notes.
    pub notes: Vec<String>,
}

impl PuzzleAuditEntry {
    /// Builds a [`PuzzleAuditEntry`] and computes its aggregate `passed` flag.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        puzzle_id: &str,
        title: &str,
        riddle: RiddleDifficulty,
        wrong_input_rejected: bool,
        solved: bool,
        reward_verified: bool,
        input_steps: usize,
        notes: Vec<String>,
    ) -> Self {
        let passed = wrong_input_rejected && solved && reward_verified && notes.is_empty();
        Self {
            puzzle_id: puzzle_id.to_string(),
            title: title.to_string(),
            riddle_difficulty: format!("{riddle:?}"),
            wrong_input_rejected,
            solved,
            reward_verified,
            input_steps,
            passed,
            notes,
        }
    }
}

/// Top-level summary written to `report.json` by `--puzzle-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzleSweepSummary {
    /// Total `(puzzle, difficulty)` cases tested.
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
    pub entries: Vec<PuzzleAuditEntry>,
}

impl fmt::Display for PuzzleSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "SH2 Puzzle Sweep: {}/{} passed ({} failed) across Easy/Normal/Hard/Extra | {:.3}s",
            self.passed_count, self.total_cases, self.failed_count, self.elapsed_seconds
        )?;
        for e in self.entries.iter().filter(|e| !e.passed) {
            writeln!(
                f,
                "  FAIL {} [{}]: {}",
                e.puzzle_id,
                e.riddle_difficulty,
                e.notes.join("; ")
            )?;
        }
        writeln!(f, "  Report: {}/report.json", self.out_dir)
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_puzzle_sweep_reports(
    out_dir: &Path,
    summary: &PuzzleSweepSummary,
) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed to serialize puzzle sweep report: {e}"))?;
    fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed to write report.json: {e}"))?;

    let mut rows = String::new();
    for e in &summary.entries {
        let status = if e.passed { "PASS" } else { "FAIL" };
        let cls = if e.passed { "pass" } else { "fail" };
        rows.push_str(&format!(
            "<tr class=\"{cls}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{status}</td><td>{}</td></tr>\n",
            escape_html(&e.puzzle_id),
            escape_html(&e.title),
            escape_html(&e.riddle_difficulty),
            e.wrong_input_rejected,
            e.solved,
            e.reward_verified,
            e.input_steps,
            escape_html(&e.notes.join("; "))
        ));
    }

    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>SH2 Puzzle Sweep</title>\
<style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:16px}}\
table{{border-collapse:collapse;width:100%;font-size:13px}}th,td{{border:1px solid #333;padding:4px 8px;text-align:left}}\
tr.pass td:nth-child(8){{color:#6f6}}tr.fail{{background:#311}}tr.fail td:nth-child(8){{color:#f66}}</style></head>\
<body><h1>SH2 Puzzle Sweep ({}/{} passed, {:.3}s)</h1>\
<table><thead><tr><th>ID</th><th>Puzzle</th><th>Difficulty</th><th>Wrong Rejected</th><th>Solved</th><th>Reward</th><th>Steps</th><th>Status</th><th>Notes</th></tr></thead>\
<tbody>{rows}</tbody></table></body></html>",
        summary.passed_count, summary.total_cases, summary.elapsed_seconds
    );
    fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed to write index.html: {e}"))?;
    Ok(())
}
