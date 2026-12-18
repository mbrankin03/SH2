//! JSON + single-page HTML visual contact sheet writer for `--ui-sweep` (`SH2-382`).

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::checks::{FramingBorderMetrics, SfxDispatchCheckEntry, UiAnomalyFlag};

/// Single rendered resolution variant of a UI / cutaway screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiVariantAuditEntry {
    /// Viewport aspect label (e.g. `"4:3 (640x480)"` or `"16:9 (640x360)"`).
    pub aspect_label: String,
    /// Rendered viewport width in pixels.
    pub width: u32,
    /// Rendered viewport height in pixels.
    pub height: u32,
    /// Relative PNG path from `<out_dir>` (e.g. `"pngs/map_town_east_640x480.png"`).
    pub png_rel_path: String,
    /// Measured border thicknesses and luminance stats.
    pub metrics: FramingBorderMetrics,
    /// Anomaly flags raised on this variant.
    pub anomalies: Vec<UiAnomalyFlag>,
    /// Whether this variant passed all automated framing checks.
    pub passed: bool,
}

/// Audit record for one UI / cutaway screen across all tested aspect ratios.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiScreenAuditEntry {
    /// Machine-safe screen identifier (e.g. `"memo_list"`, `"map_town_east"`).
    pub screen_id: String,
    /// Category label (`"Memo"`, `"Map"`, `"Puzzle"`, `"Inventory"`, `"Save/Load"`).
    pub category: String,
    /// Human-readable screen title.
    pub title: String,
    /// Retail asset path(s) used to render this screen.
    pub source_asset: String,
    /// Per-aspect-ratio rendered variants (`4:3` and `16:9`).
    pub variants: Vec<UiVariantAuditEntry>,
    /// Whether every variant for this screen passed cleanly.
    pub passed: bool,
    /// Optional diagnostic note (e.g. missing optional texture).
    pub note: Option<String>,
}

/// Top-level JSON summary written to `<out_dir>/report.json` by `--ui-sweep`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSweepSummary {
    /// Total distinct UI / cutaway screens audited.
    pub total_screens: usize,
    /// Total `(screen, resolution)` PNG frames rendered.
    pub total_variants: usize,
    /// Variants passing all automated framing checks.
    pub passed_variants: usize,
    /// Variants flagged with framing / blank-frame anomalies.
    pub flagged_variants: usize,
    /// Total menu SFX dispatch & resolution checks executed.
    pub total_sfx_checks: usize,
    /// Menu SFX checks passed.
    pub passed_sfx_checks: usize,
    /// Menu SFX checks failed.
    pub failed_sfx_checks: usize,
    /// Wall-clock duration in seconds.
    pub elapsed_seconds: f64,
    /// Output directory containing `report.json`, `index.html`, and `pngs/`.
    pub out_dir: String,
    /// Per-screen audit records.
    pub screens: Vec<UiScreenAuditEntry>,
    /// Menu SFX resolution & single-dispatch audit records.
    pub sfx_checks: Vec<SfxDispatchCheckEntry>,
}

impl UiSweepSummary {
    /// Returns `true` when every UI framing check and every SFX check passed.
    #[must_use]
    pub const fn all_passed(&self) -> bool {
        self.flagged_variants == 0 && self.failed_sfx_checks == 0
    }
}

impl fmt::Display for UiSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SH2 UI Sweep: {}/{} screen variants passed ({} flagged) across {} screens | \
             SFX checks: {}/{} passed | Elapsed: {:.2}s. Gallery: {}/index.html",
            self.passed_variants,
            self.total_variants,
            self.flagged_variants,
            self.total_screens,
            self.passed_sfx_checks,
            self.total_sfx_checks,
            self.elapsed_seconds,
            self.out_dir
        )
    }
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_ui_sweep_reports(out_dir: &Path, summary: &UiSweepSummary) -> Result<(), String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed creating {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed serializing ui_sweep report.json: {e}"))?;
    std::fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed writing ui_sweep report.json: {e}"))?;

    let html = build_ui_contact_sheet_html(summary);
    std::fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed writing ui_sweep index.html: {e}"))?;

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

fn build_ui_contact_sheet_html(summary: &UiSweepSummary) -> String {
    let mut cards = String::new();
    for screen in &summary.screens {
        let status_cls = if screen.passed { "pass" } else { "fail" };
        let badge_txt = if screen.passed { "PASS" } else { "FLAGGED" };
        let note_html = screen.note.as_deref().map_or_else(String::new, |n| {
            format!("<div class=\"note\">{}</div>", escape_html(n))
        });

        let mut variant_html = String::new();
        for v in &screen.variants {
            let flags = if v.anomalies.is_empty() {
                "OK".to_string()
            } else {
                v.anomalies
                    .iter()
                    .map(|a| format!("{a:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let v_cls = if v.passed { "v-ok" } else { "v-bad" };
            variant_html.push_str(&format!(
                "<div class=\"variant {v_cls}\">\
                   <div class=\"lbl\">{} — <span>{}</span></div>\
                   <img src=\"{}\" loading=\"lazy\"/>\
                   <div class=\"meta\">borders T/B/L/R={}/{}/{}/{}px | non_black={:.1}% | luma={:.1}</div>\
                 </div>",
                escape_html(&v.aspect_label),
                escape_html(&flags),
                escape_html(&v.png_rel_path),
                v.metrics.top_black_px,
                v.metrics.bottom_black_px,
                v.metrics.left_black_px,
                v.metrics.right_black_px,
                v.metrics.non_black_ratio * 100.0,
                v.metrics.mean_luma,
            ));
        }

        cards.push_str(&format!(
            "<div class=\"card {status_cls}\">\
               <div class=\"hdr\"><span class=\"cat\">[{}]</span> <strong>{}</strong> \
               (<code>{}</code>) — <span class=\"badge-{status_cls}\">{badge_txt}</span></div>\
               <div class=\"src\">Asset: <code>{}</code></div>\
               {note_html}\
               <div class=\"variants\">{variant_html}</div>\
             </div>\n",
            escape_html(&screen.category),
            escape_html(&screen.title),
            escape_html(&screen.screen_id),
            escape_html(&screen.source_asset),
        ));
    }

    let mut sfx_rows = String::new();
    for s in &summary.sfx_checks {
        let cls = if s.passed { "badge-pass" } else { "badge-fail" };
        let status = if s.passed { "PASS" } else { "FAIL" };
        sfx_rows.push_str(&format!(
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td class=\"{cls}\">{status}</td></tr>\n",
            escape_html(&s.check_name),
            escape_html(&s.expected_cue),
            escape_html(&s.observed),
        ));
    }

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>SH2 UI &amp; Cutaway Visual Contact Sheet</title>\
         <style>\
         body{{background:#0d1117;color:#e6edf3;font-family:monospace;margin:20px;}}\
         .stats{{background:#161b22;border:1px solid #30363d;border-radius:6px;padding:12px;margin-bottom:16px;}}\
         .card{{background:#161b22;border:1px solid #30363d;border-radius:6px;padding:12px;margin-bottom:14px;}}\
         .card.fail{{border-color:#f85149;}}\
         .hdr{{font-size:13px;margin-bottom:4px;}}\
         .cat{{color:#79c0ff;}}\
         .src{{font-size:11px;color:#8b949e;margin-bottom:8px;}}\
         .note{{font-size:11px;color:#ffa657;margin-bottom:8px;}}\
         .badge-pass{{color:#3fb950;font-weight:bold;}}\
         .badge-fail{{color:#ff7b72;font-weight:bold;}}\
         .variants{{display:flex;flex-wrap:wrap;gap:14px;align-items:flex-start;}}\
         .variant{{background:#0d1117;border:1px solid #30363d;border-radius:4px;padding:8px;}}\
         .variant.v-bad{{border-color:#f85149;}}\
         .variant img{{display:block;max-width:480px;height:auto;border:1px solid #21262d;margin:4px 0;}}\
         .lbl{{font-size:11px;color:#c9d1d9;}}\
         .meta{{font-size:10px;color:#8b949e;}}\
         table{{border-collapse:collapse;width:100%;max-width:920px;background:#161b22;margin-bottom:18px;}}\
         th,td{{border:1px solid #30363d;padding:6px 10px;text-align:left;font-size:12px;}}\
         th{{background:#21262d;}}\
         </style></head><body>\
         <h2>Silent Hill 2 — UI, Cutaway &amp; Menu SFX Visual Contact Sheet (--ui-sweep)</h2>\
         <div class=\"stats\">Screens: <strong>{}</strong> | Variants: <strong>{}/{}</strong> passed \
         (Flagged: <strong>{}</strong>) | Menu SFX Checks: <strong>{}/{}</strong> passed | \
         Elapsed: <strong>{:.2}s</strong></div>\
         <h3>Menu SFX Dispatch &amp; Bank Resolution</h3>\
         <table><thead><tr><th>Check</th><th>Expected</th><th>Observed</th><th>Status</th></tr></thead>\
         <tbody>{sfx_rows}</tbody></table>\
         <h3>Rendered UI &amp; Cutaway Screens (4:3 vs 16:9)</h3>\
         {cards}</body></html>",
        summary.total_screens,
        summary.passed_variants,
        summary.total_variants,
        summary.flagged_variants,
        summary.passed_sfx_checks,
        summary.total_sfx_checks,
        summary.elapsed_seconds,
    )
}

#[cfg(test)]
mod tests {
    use super::{write_ui_sweep_reports, UiScreenAuditEntry, UiSweepSummary, UiVariantAuditEntry};
    use crate::stage_sweep::ui_sweep::checks::{FramingBorderMetrics, SfxDispatchCheckEntry};

    #[test]
    fn writes_ui_sweep_json_and_html_gallery() {
        let dir =
            std::env::temp_dir().join(format!("sh2_ui_sweep_report_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let summary = UiSweepSummary {
            total_screens: 1,
            total_variants: 2,
            passed_variants: 2,
            flagged_variants: 0,
            total_sfx_checks: 1,
            passed_sfx_checks: 1,
            failed_sfx_checks: 0,
            elapsed_seconds: 0.42,
            out_dir: dir.display().to_string(),
            screens: vec![UiScreenAuditEntry {
                screen_id: "map_town_east".to_string(),
                category: "Map".to_string(),
                title: "Town East Paper Map".to_string(),
                source_asset: "pic/map/map1.tex".to_string(),
                variants: vec![
                    UiVariantAuditEntry {
                        aspect_label: "4:3 (640x480)".to_string(),
                        width: 640,
                        height: 480,
                        png_rel_path: "pngs/map_town_east_640x480.png".to_string(),
                        metrics: FramingBorderMetrics {
                            non_black_ratio: 0.95,
                            mean_luma: 112.0,
                            ..Default::default()
                        },
                        anomalies: Vec::new(),
                        passed: true,
                    },
                    UiVariantAuditEntry {
                        aspect_label: "16:9 (640x360)".to_string(),
                        width: 640,
                        height: 360,
                        png_rel_path: "pngs/map_town_east_640x360.png".to_string(),
                        metrics: FramingBorderMetrics {
                            left_black_px: 80,
                            right_black_px: 80,
                            non_black_ratio: 0.72,
                            mean_luma: 84.0,
                            ..Default::default()
                        },
                        anomalies: Vec::new(),
                        passed: true,
                    },
                ],
                passed: true,
                note: None,
            }],
            sfx_checks: vec![SfxDispatchCheckEntry {
                check_name: "title:Down".to_string(),
                expected_se_id: None,
                expected_cue: "CursorMove".to_string(),
                observed: "CursorMove".to_string(),
                passed: true,
                flag: None,
            }],
        };

        write_ui_sweep_reports(&dir, &summary).expect("write ui sweep reports");
        let json_raw = std::fs::read_to_string(dir.join("report.json")).expect("read report.json");
        let html_raw = std::fs::read_to_string(dir.join("index.html")).expect("read index.html");
        assert!(json_raw.contains("\"map_town_east\""));
        assert!(html_raw.contains("Town East Paper Map"));
        assert!(html_raw.contains("map_town_east_640x480.png"));
        assert!(html_raw.contains("title:Down"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
