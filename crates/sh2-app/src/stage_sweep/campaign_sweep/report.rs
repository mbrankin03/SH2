//! JSON and HTML report writer for `--campaign-sweep` (`SH2-381`).
//!
//! Writes `<out_dir>/report.json` (full machine-readable [`CampaignSweepSummary`]) and
//! `<out_dir>/index.html` (dark-themed browsable dashboard with pass/fail summary cards and
//! detailed diagnostic tables for door/warp transitions, DramaDemo cutscene exits, and
//! progression flag assertions).

use std::path::Path;

use super::CampaignSweepSummary;

/// Escapes minimal HTML special characters for safe table rendering.
fn html_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_campaign_sweep_reports(
    out_dir: &Path,
    summary: &CampaignSweepSummary,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| {
        format!(
            "Failed to create campaign sweep dir {}: {e}",
            out_dir.display()
        )
    })?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed serializing campaign sweep report.json: {e}"))?;
    std::fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed writing campaign sweep report.json: {e}"))?;

    let html = build_campaign_sweep_html(summary);
    std::fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed writing campaign sweep index.html: {e}"))?;

    Ok(())
}

/// Builds the standalone browsable HTML dashboard for `summary`.
#[must_use]
pub fn build_campaign_sweep_html(summary: &CampaignSweepSummary) -> String {
    let mut door_fail_rows = String::new();
    for e in summary.doors.entries.iter().filter(|e| !e.passed) {
        let notes = html_escape(&e.notes.join("; "));
        let floor_txt = match (e.sampled_floor_y_mm, e.floor_valid, e.within_step_snap) {
            (Some(y), _, true) => format!("OK ({y:.1}, snap)"),
            (Some(y), _, false) => format!("OK ({y:.1}, >100mm)"),
            (None, true, _) => "EXEMPT".to_string(),
            (None, false, _) => "MISS".to_string(),
        };
        let cam_txt = match (e.cam_loaded, e.cam_road_index) {
            (false, _) => "N/A".to_string(),
            (true, Some(idx)) => format!("slot #{idx}"),
            (true, None) => "MISS".to_string(),
        };
        door_fail_rows.push_str(&format!(
            "<tr class=\"fail\">\
             <td>Stg {:02} [ev {}]</td>\
             <td>Stg {:02} ({})</td>\
             <td><code>{}</code></td>\
             <td>({:.1}, {:.1}, {:.1})</td>\
             <td>{}</td>\
             <td>{}</td>\
             <td>{}</td>\
             </tr>\n",
            e.source_stage_id,
            e.event_index,
            e.dest_stage_id,
            html_escape(&e.dest_stage_name),
            html_escape(&e.dest_room_id),
            e.dest_pos_mm[0],
            e.dest_pos_mm[1],
            e.dest_pos_mm[2],
            floor_txt,
            cam_txt,
            notes
        ));
    }
    if door_fail_rows.is_empty() {
        door_fail_rows.push_str(
            "<tr><td colspan=\"7\" class=\"ok-msg\">All door &amp; warp transitions passed!</td></tr>",
        );
    }

    let mut cutscene_rows = String::new();
    for c in &summary.cutscenes.entries {
        let cls = if c.passed { "ok" } else { "fail" };
        let status = if c.passed { "PASS" } else { "FAIL" };
        let post_txt = match c.post_pose_floor_ok {
            Some(true) => "OK",
            Some(false) => "MISS",
            None => "—",
        };
        let notes = html_escape(&c.notes.join("; "));
        cutscene_rows.push_str(&format!(
            "<tr class=\"{cls}\">\
             <td>{}</td>\
             <td><code>{}</code></td>\
             <td>{}</td>\
             <td>{} ({}f)</td>\
             <td>{}/{} mdl, {} anm</td>\
             <td>{}</td>\
             <td>{}</td>\
             <td>{}</td>\
             </tr>\n",
            c.demo_no,
            html_escape(&c.id),
            status,
            if c.dds_parsed { "OK" } else { "FAIL" },
            c.dds_total_frames,
            c.mdl_ok_count,
            c.actor_count,
            c.anm_ok_count,
            post_txt,
            if c.exit_handoff_ok { "OK" } else { "FAIL" },
            notes
        ));
    }

    let mut flag_rows = String::new();
    for f in &summary.flags.entries {
        let cls = if f.passed { "ok" } else { "fail" };
        let status = if f.passed { "PASS" } else { "FAIL" };
        flag_rows.push_str(&format!(
            "<tr class=\"{cls}\">\
             <td><code>{}</code></td>\
             <td>{}</td>\
             <td>{}</td>\
             <td>{}</td>\
             </tr>\n",
            html_escape(&f.check_id),
            status,
            html_escape(&f.description),
            html_escape(&f.detail)
        ));
    }

    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>SH2 Campaign Sweep Report</title>\
         <style>\
         body{{background:#0d1117;color:#e6edf3;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;margin:20px;}}\
         h1,h2{{color:#f0f6fc;}}\
         .cards{{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:12px;margin:16px 0;}}\
         .card{{background:#161b22;border:1px solid #30363d;border-radius:8px;padding:12px;}}\
         .card.fail{{border-color:#f85149;}}\
         .card.ok{{border-color:#3fb950;}}\
         .big{{font-size:22px;font-weight:bold;margin:6px 0;}}\
         .sub{{font-size:12px;color:#8b949e;}}\
         table{{width:100%;border-collapse:collapse;margin:12px 0 28px 0;font-size:12px;}}\
         th,td{{border:1px solid #30363d;padding:6px 8px;text-align:left;}}\
         th{{background:#161b22;color:#c9d1d9;}}\
         tr.fail{{background:rgba(248,81,73,0.12);}}\
         tr.ok{{background:rgba(63,185,80,0.06);}}\
         .ok-msg{{color:#3fb950;text-align:center;padding:12px;}}\
         </style></head><body>\
         <h1>Silent Hill 2 — Automated Campaign Sweep (SH2-381)</h1>\
         <div class=\"sub\">Elapsed: {:.2}s | Output: <code>{}</code></div>\
         <div class=\"cards\">\
           <div class=\"card {}\"><div>Door &amp; Warp Transitions</div><div class=\"big\">{}/{} passed</div><div class=\"sub\">{} failed (floor: {}, cam: {}, gpu checked: {})</div></div>\
           <div class=\"card {}\"><div>DramaDemo Cutscenes</div><div class=\"big\">{}/{} passed</div><div class=\"sub\">{} failed (dds: {}, actors: {}, exit: {})</div></div>\
           <div class=\"card {}\"><div>Progression Flags</div><div class=\"big\">{}/{} passed</div><div class=\"sub\">{} failed</div></div>\
         </div>\
         <h2>Flagged Door &amp; Warp Transitions ({} failed of {})</h2>\
         <table><thead><tr><th>Source</th><th>Destination</th><th>Room</th><th>Pos (mm)</th><th>CLD Floor</th><th>CAM Slot</th><th>Diagnostics</th></tr></thead>\
         <tbody>{}</tbody></table>\
         <h2>DramaDemo Cutscene Audit ({}/{} passed)</h2>\
         <table><thead><tr><th>Demo #</th><th>ID</th><th>Status</th><th>DDS</th><th>Actors</th><th>Post Floor</th><th>Exit Handoff</th><th>Diagnostics</th></tr></thead>\
         <tbody>{}</tbody></table>\
         <h2>Progression Flag Assertions ({}/{} passed)</h2>\
         <table><thead><tr><th>Check ID</th><th>Status</th><th>Description</th><th>Details</th></tr></thead>\
         <tbody>{}</tbody></table>\
         </body></html>",
        summary.elapsed_seconds,
        html_escape(&summary.out_dir),
        if summary.doors.failed_count == 0 { "ok" } else { "fail" },
        summary.doors.passed_count,
        summary.doors.total_transitions,
        summary.doors.failed_count,
        summary.doors.floor_failure_count,
        summary.doors.cam_failure_count,
        summary.doors.gpu_checked_count,
        if summary.cutscenes.failed_count == 0 { "ok" } else { "fail" },
        summary.cutscenes.passed_count,
        summary.cutscenes.total_cutscenes,
        summary.cutscenes.failed_count,
        summary.cutscenes.dds_failure_count,
        summary.cutscenes.actor_failure_count,
        summary.cutscenes.exit_failure_count,
        if summary.flags.failed_count == 0 { "ok" } else { "fail" },
        summary.flags.passed_count,
        summary.flags.total_checks,
        summary.flags.failed_count,
        summary.doors.failed_count,
        summary.doors.total_transitions,
        door_fail_rows,
        summary.cutscenes.passed_count,
        summary.cutscenes.total_cutscenes,
        cutscene_rows,
        summary.flags.passed_count,
        summary.flags.total_checks,
        flag_rows,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage_sweep::campaign_sweep::{
        CutsceneAuditSummary, DoorAuditSummary, ProgressionFlagSummary,
    };

    #[test]
    fn report_writer_emits_valid_json_and_html() {
        let out_dir = std::env::temp_dir().join("sh2_campaign_sweep_report_unit_test");
        let summary = CampaignSweepSummary {
            elapsed_seconds: 0.42,
            out_dir: out_dir.display().to_string(),
            doors: DoorAuditSummary {
                total_transitions: 10,
                passed_count: 10,
                failed_count: 0,
                floor_failure_count: 0,
                cam_failure_count: 0,
                gpu_checked_count: 0,
                entries: Vec::new(),
            },
            cutscenes: CutsceneAuditSummary {
                total_cutscenes: 5,
                passed_count: 5,
                failed_count: 0,
                dds_failure_count: 0,
                actor_failure_count: 0,
                exit_failure_count: 0,
                entries: Vec::new(),
            },
            flags: ProgressionFlagSummary {
                total_checks: 6,
                passed_count: 6,
                failed_count: 0,
                entries: Vec::new(),
            },
        };

        write_campaign_sweep_reports(&out_dir, &summary).expect("report write should succeed");
        let json_str =
            std::fs::read_to_string(out_dir.join("report.json")).expect("report.json readable");
        let parsed: CampaignSweepSummary =
            serde_json::from_str(&json_str).expect("report.json must round-trip");
        assert_eq!(parsed.doors.total_transitions, 10);
        assert_eq!(parsed.cutscenes.total_cutscenes, 5);
        assert_eq!(parsed.flags.total_checks, 6);

        let html =
            std::fs::read_to_string(out_dir.join("index.html")).expect("index.html readable");
        assert!(html.contains("SH2 Campaign Sweep Report"));
        assert!(html.contains("All door &amp; warp transitions passed!"));
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}
