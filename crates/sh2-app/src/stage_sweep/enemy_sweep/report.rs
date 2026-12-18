//! JSON + single-page HTML motion-strip gallery writer for `--enemy-sweep` (`SH2-382`).

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::gliding::GlidingCheckResult;

/// Audit record for one `(enemy, animation_clip)` 6-frame motion strip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnemyClipAuditEntry {
    /// Short retail folder code (`scu`, `mkn`, `nse`, `red`, `arm`, `tyu`, etc.).
    pub enemy_code: String,
    /// Human-readable enemy display name.
    pub enemy_name: String,
    /// Retail `.mdl` relative path.
    pub mdl_rel_path: String,
    /// Retail `.anm` relative path.
    pub anm_rel_path: String,
    /// Clip label (e.g. `"walk"`, `"acid_spray"`, `"recovery"`).
    pub clip_label: String,
    /// Inclusive start/end frame range in the `.anm` file.
    pub frame_range: (u32, u32),
    /// Whether this clip is a locomotion clip subject to gliding detection.
    pub is_locomotion: bool,
    /// Relative PNG path from `<out_dir>` (e.g. `"strips/scu_walk.png"`).
    pub strip_png_rel: String,
    /// Gliding-enemy invariant measurement.
    pub gliding: GlidingCheckResult,
    /// Whether this clip rendered cleanly and passed the gliding invariant.
    pub passed: bool,
    /// Optional diagnostic note (e.g. error or gliding alert).
    pub note: Option<String>,
}

/// Top-level JSON summary written to `<out_dir>/report.json` by `--enemy-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnemySweepSummary {
    /// Total distinct enemy models audited.
    pub total_enemies: usize,
    /// Total enemy animation clips rendered into 6-frame motion strips.
    pub total_clips: usize,
    /// Clips passing all checks.
    pub passed_clips: usize,
    /// Clips flagged for gliding or render/load errors.
    pub flagged_clips: usize,
    /// Wall-clock duration in seconds.
    pub elapsed_seconds: f64,
    /// Output directory containing `report.json`, `index.html`, and `strips/`.
    pub out_dir: String,
    /// Per-clip audit records.
    pub clips: Vec<EnemyClipAuditEntry>,
}

impl EnemySweepSummary {
    /// Returns `true` when every audited enemy clip passed cleanly.
    #[must_use]
    pub const fn all_passed(&self) -> bool {
        self.flagged_clips == 0
    }
}

impl fmt::Display for EnemySweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SH2 Enemy Motion Sweep: {}/{} clips passed ({} flagged) across {} enemies \
             in {:.2}s. Gallery: {}/index.html",
            self.passed_clips,
            self.total_clips,
            self.flagged_clips,
            self.total_enemies,
            self.elapsed_seconds,
            self.out_dir
        )
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_enemy_sweep_reports(
    out_dir: &Path,
    summary: &EnemySweepSummary,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed creating {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed serializing enemy_sweep report.json: {e}"))?;
    std::fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed writing enemy_sweep report.json: {e}"))?;

    let html = build_enemy_motion_gallery_html(summary);
    std::fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed writing enemy_sweep index.html: {e}"))?;

    Ok(())
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_enemy_motion_gallery_html(summary: &EnemySweepSummary) -> String {
    let mut cards = String::new();
    for c in &summary.clips {
        let cls = if c.passed { "pass" } else { "fail" };
        let badge = if c.gliding.is_gliding {
            "GLIDING DETECTED"
        } else if c.passed {
            "PASS"
        } else {
            "FLAGGED"
        };
        let role = if c.is_locomotion {
            "LOCOMOTION"
        } else {
            "ACTION"
        };
        let note_html = c.note.as_deref().map_or_else(String::new, |n| {
            format!("<div class=\"note\">{}</div>", escape_html(n))
        });

        cards.push_str(&format!(
            "<div class=\"card {cls}\">\
               <div class=\"hdr\"><strong>{}</strong> (<code>{}</code>) — \
               <span class=\"clip\">{}</span> [frames {}..={}] \
               <span class=\"role\">[{role}]</span> — \
               <span class=\"badge-{cls}\">{badge}</span></div>\
               <div class=\"meta\">assets: <code>{}</code> + <code>{}</code> | \
               root_disp={:.1}mm | max_bone_delta={:.2} | mean_bone_delta={:.2}</div>\
               {note_html}\
               <img src=\"{}\" loading=\"lazy\"/>\
             </div>\n",
            escape_html(&c.enemy_name),
            escape_html(&c.enemy_code),
            escape_html(&c.clip_label),
            c.frame_range.0,
            c.frame_range.1,
            escape_html(&c.mdl_rel_path),
            escape_html(&c.anm_rel_path),
            c.gliding.total_root_displacement_mm,
            c.gliding.max_bone_delta,
            c.gliding.mean_bone_delta,
            escape_html(&c.strip_png_rel),
        ));
    }

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>SH2 Enemy Motion Strip Gallery (--enemy-sweep)</title>\
         <style>\
         body{{background:#0d1117;color:#e6edf3;font-family:monospace;margin:20px;}}\
         .stats{{background:#161b22;border:1px solid #30363d;border-radius:6px;padding:12px;margin-bottom:16px;}}\
         .card{{background:#161b22;border:1px solid #30363d;border-radius:6px;padding:12px;margin-bottom:14px;}}\
         .card.fail{{border-color:#f85149;}}\
         .hdr{{font-size:13px;margin-bottom:4px;}}\
         .clip{{color:#d2a8ff;font-weight:bold;}}\
         .role{{color:#79c0ff;}}\
         .meta{{font-size:11px;color:#8b949e;margin-bottom:8px;}}\
         .note{{font-size:11px;color:#ffa657;margin-bottom:8px;}}\
         .badge-pass{{color:#3fb950;font-weight:bold;}}\
         .badge-fail{{color:#ff7b72;font-weight:bold;}}\
         .card img{{display:block;max-width:100%;height:auto;border:1px solid #30363d;}}\
         </style></head><body>\
         <h2>Silent Hill 2 — Enemy 6-Frame Motion Strip Gallery &amp; Gliding Audit (--enemy-sweep)</h2>\
         <div class=\"stats\">Enemies: <strong>{}</strong> | Clips: <strong>{}/{}</strong> passed \
         (Flagged: <strong>{}</strong>) | Elapsed: <strong>{:.2}s</strong></div>\
         {cards}</body></html>",
        summary.total_enemies,
        summary.passed_clips,
        summary.total_clips,
        summary.flagged_clips,
        summary.elapsed_seconds,
    )
}

#[cfg(test)]
mod tests {
    use super::{write_enemy_sweep_reports, EnemyClipAuditEntry, EnemySweepSummary};
    use crate::stage_sweep::enemy_sweep::gliding::GlidingCheckResult;

    #[test]
    fn writes_enemy_sweep_json_and_html_gallery() {
        let dir = std::env::temp_dir().join(format!(
            "sh2_enemy_sweep_report_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let summary = EnemySweepSummary {
            total_enemies: 1,
            total_clips: 1,
            passed_clips: 1,
            flagged_clips: 0,
            elapsed_seconds: 1.23,
            out_dir: dir.display().to_string(),
            clips: vec![EnemyClipAuditEntry {
                enemy_code: "scu".to_string(),
                enemy_name: "Lying Figure".to_string(),
                mdl_rel_path: "data/chr/scu/scu.mdl".to_string(),
                anm_rel_path: "data/chr/scu/scu.anm".to_string(),
                clip_label: "walk".to_string(),
                frame_range: (15, 45),
                is_locomotion: true,
                strip_png_rel: "strips/scu_walk.png".to_string(),
                gliding: GlidingCheckResult {
                    total_root_displacement_mm: 389.5,
                    max_bone_delta: 42.1,
                    mean_bone_delta: 28.4,
                    frames_evaluated: 8,
                    is_gliding: false,
                },
                passed: true,
                note: None,
            }],
        };

        write_enemy_sweep_reports(&dir, &summary).expect("write enemy sweep reports");
        let json_raw = std::fs::read_to_string(dir.join("report.json")).expect("read report.json");
        let html_raw = std::fs::read_to_string(dir.join("index.html")).expect("read index.html");
        assert!(json_raw.contains("\"scu\""));
        assert!(html_raw.contains("Lying Figure"));
        assert!(html_raw.contains("strips/scu_walk.png"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
