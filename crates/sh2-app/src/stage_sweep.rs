//! Automated 58-Stage Headless Smoke & Visual Diagnostic Sweep (`--smoke-sweep-all-stages`).
//!
//! Iterates over all 58 retail stages (`1..=58`), resolves each stage's [`RoomLoadManifest`] and
//! binary-derived entry pose (`resolve_canonical_stage_entry_pose`), parses the retail `.map`,
//! `.cld`, and `.cam` files on disk, ticks [`CampaignOrchestrator`] + [`SimulationCore`] for 15
//! frames asserting zero panics and strictly finite transforms, and writes:
//! - `<out_dir>/report.json`: machine-readable per-stage metrics & error list.
//! - `<out_dir>/index.html`: interactive visual gallery with top-down SVG collision/spawn
//!   floorplans and asset/event/enemy/pickup badges for all 58 stages.

use std::fmt;
use std::path::Path;

use sh2_assets::{parse_cam, parse_cld, parse_map, AssetPathResolver, CldFile};
use sh2_core::campaign::{
    collect_stage_key_items, resolve_canonical_stage_entry_pose, resolve_room_id_for_stage_pos,
    resolve_stage_manifest, CampaignOrchestrator, CampaignTickInput,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::simulation::SimulationCore;

/// Per-stage smoke sweep metrics written to `report.json` and rendered in `index.html`.
#[derive(Debug, Clone)]
pub struct StageSweepEntry {
    pub stage_id: u16,
    pub stage_name: String,
    pub room_id: String,
    pub spawn_pos_mm: [f32; 3],
    pub spawn_yaw_rad: f32,
    pub map_loaded: bool,
    pub map_vertex_count: usize,
    pub cld_loaded: bool,
    pub cld_wall_count: usize,
    pub cam_loaded: bool,
    pub cam_volume_count: usize,
    pub event_count: usize,
    pub enemy_count: usize,
    pub pickup_count: usize,
    pub key_item_count: usize,
    pub sim_transforms_finite: bool,
    pub notes: Vec<String>,
}

impl StageSweepEntry {
    /// Returns `true` when simulation transforms stayed finite and all required retail assets
    /// loaded cleanly. Stage `38` (`Toluca Lake` rowboat, `bg/qt/qt01`) has no `.cld` file on the
    /// retail disc (open-water boat physics in `sh2_core::boat::physics`).
    #[must_use]
    pub fn passed(&self) -> bool {
        let cld_ok = self.cld_loaded || self.stage_id == 38;
        self.sim_transforms_finite
            && self.map_loaded
            && self.map_vertex_count > 0
            && cld_ok
            && self.cam_loaded
    }
}

/// Aggregate summary of the 58-stage sweep.
#[derive(Debug, Clone)]
pub struct StageSweepSummary {
    pub total_stages: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub out_dir: String,
    pub entries: Vec<StageSweepEntry>,
}

impl fmt::Display for StageSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SH2 58-Stage Smoke Sweep: {}/{} passed ({} failed). Report: {}/index.html",
            self.passed_count, self.total_stages, self.failed_count, self.out_dir
        )
    }
}

/// Runs the automated 58-stage headless smoke & SVG floorplan visual sweep into `out_dir`.
pub fn run_all_58_stages_smoke_sweep(out_dir: &Path) -> Result<StageSweepSummary, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create sweep dir {}: {e}", out_dir.display()))?;

    let resolver = AssetPathResolver::resolve();
    let mut entries = Vec::with_capacity(58);
    let mut svg_cards = Vec::with_capacity(58);

    for stage_id in 1..=58u16 {
        let (spawn_pos, spawn_yaw) = resolve_canonical_stage_entry_pose(stage_id);
        let resolved_room = resolve_room_id_for_stage_pos(stage_id, spawn_pos);
        let manifest = resolve_stage_manifest(stage_id, resolved_room.as_deref(), false, false);
        let key_items = collect_stage_key_items(stage_id);
        let mut notes = Vec::new();

        // 1. Parse retail .map
        let map_path = resolver.data_dir.join(&manifest.map_rel_path);
        let (map_loaded, map_vertex_count) = match std::fs::read(&map_path) {
            Ok(bytes) => match parse_map(&bytes, &manifest.room_id) {
                Ok(m) => {
                    let verts: usize = m.batches.iter().map(|b| b.positions.len()).sum();
                    (true, verts)
                }
                Err(e) => {
                    notes.push(format!("MAP parse err: {e}"));
                    (false, 0)
                }
            },
            Err(_) => {
                notes.push(format!("MAP missing: {}", manifest.map_rel_path));
                (false, 0)
            }
        };

        // 2. Parse retail .cld
        let cld_path = resolver.data_dir.join(&manifest.cld_rel_path);
        let (cld_loaded, cld_wall_count, cld_opt) = match std::fs::read(&cld_path) {
            Ok(bytes) => match parse_cld(&bytes) {
                Ok(c) => {
                    let walls = c.walls.len();
                    (true, walls, Some(c))
                }
                Err(e) => {
                    notes.push(format!("CLD parse err: {e}"));
                    (false, 0, None)
                }
            },
            Err(_) => {
                notes.push(format!("CLD missing: {}", manifest.cld_rel_path));
                (false, 0, None)
            }
        };

        // 3. Parse retail .cam
        let cam_path = resolver.data_dir.join(&manifest.cam_rel_path);
        let (cam_loaded, cam_volume_count) = match std::fs::read(&cam_path) {
            Ok(bytes) => match parse_cam(&bytes) {
                Ok(c) => (true, c.records.len()),
                Err(e) => {
                    notes.push(format!("CAM parse err: {e}"));
                    (false, 0)
                }
            },
            Err(_) => {
                notes.push(format!("CAM missing: {}", manifest.cam_rel_path));
                (false, 0)
            }
        };

        // 4. Boot CampaignOrchestrator + SimulationCore for 15 frames
        let scenario = if stage_id >= 53 {
            sh2_core::scenario::ScenarioKind::BornFromAWish
        } else {
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven
        };
        let mut sim = SimulationCore::new(scenario);
        let mut orch = CampaignOrchestrator::from_saved_stage(
            stage_id,
            Some(manifest.room_id.clone()),
            spawn_pos,
            spawn_yaw,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );
        let mut sim_finite = true;
        for _ in 0..15 {
            let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
            if eff.load_room.is_some() {
                orch.notify_room_assets_loaded();
            }
            let p = sim.scenario.player_position;
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                sim_finite = false;
            }
        }

        let entry = StageSweepEntry {
            stage_id,
            stage_name: manifest.stage_name.to_string(),
            room_id: manifest.room_id.clone(),
            spawn_pos_mm: spawn_pos,
            spawn_yaw_rad: spawn_yaw,
            map_loaded,
            map_vertex_count,
            cld_loaded,
            cld_wall_count,
            cam_loaded,
            cam_volume_count,
            event_count: manifest.event_count,
            enemy_count: manifest.enemy_spawns.len(),
            pickup_count: manifest.room_pickups.len(),
            key_item_count: key_items.len(),
            sim_transforms_finite: sim_finite,
            notes,
        };

        svg_cards.push(render_stage_svg_card(&entry, cld_opt.as_ref()));
        entries.push(entry);
    }

    let passed_count = entries.iter().filter(|e| e.passed()).count();
    let failed_count = entries.len() - passed_count;
    let summary = StageSweepSummary {
        total_stages: entries.len(),
        passed_count,
        failed_count,
        out_dir: out_dir.display().to_string(),
        entries,
    };

    let json = format_report_json(&summary);
    std::fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed writing report.json: {e}"))?;

    let html = build_gallery_html(&summary, &svg_cards);
    std::fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed writing index.html: {e}"))?;

    Ok(summary)
}

fn format_report_json(summary: &StageSweepSummary) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!(
        "  \"total_stages\": {},\n  \"passed_count\": {},\n  \"failed_count\": {},\n  \"entries\": [\n",
        summary.total_stages, summary.passed_count, summary.failed_count
    ));
    for (idx, e) in summary.entries.iter().enumerate() {
        let comma = if idx + 1 < summary.entries.len() {
            ","
        } else {
            ""
        };
        let name_esc = e.stage_name.replace('"', "\\\"");
        let notes_joined = e.notes.join("; ").replace('"', "\\\"");
        out.push_str(&format!(
            "    {{\"stage_id\": {}, \"stage_name\": \"{name_esc}\", \"room_id\": \"{}\", \
             \"spawn_pos_mm\": [{:.1}, {:.1}, {:.1}], \"spawn_yaw_rad\": {:.4}, \"map_loaded\": {}, \"map_vertex_count\": {}, \
             \"cld_loaded\": {}, \"cld_wall_count\": {}, \"cam_loaded\": {}, \"cam_volume_count\": {}, \
             \"event_count\": {}, \"enemy_count\": {}, \"pickup_count\": {}, \"key_item_count\": {}, \
             \"sim_transforms_finite\": {}, \"passed\": {}, \"notes\": \"{notes_joined}\"}}{comma}\n",
            e.stage_id,
            e.room_id,
            e.spawn_pos_mm[0],
            e.spawn_pos_mm[1],
            e.spawn_pos_mm[2],
            e.spawn_yaw_rad,
            e.map_loaded,
            e.map_vertex_count,
            e.cld_loaded,
            e.cld_wall_count,
            e.cam_loaded,
            e.cam_volume_count,
            e.event_count,
            e.enemy_count,
            e.pickup_count,
            e.key_item_count,
            e.sim_transforms_finite,
            e.passed()
        ));
    }
    out.push_str("  ]\n}\n");
    out
}

fn render_stage_svg_card(entry: &StageSweepEntry, cld: Option<&CldFile>) -> String {
    let mut min_x = entry.spawn_pos_mm[0] - 2_000.0;
    let mut max_x = entry.spawn_pos_mm[0] + 2_000.0;
    let mut min_z = entry.spawn_pos_mm[2] - 2_000.0;
    let mut max_z = entry.spawn_pos_mm[2] + 2_000.0;

    if let Some(c) = cld {
        for seg in &c.walls {
            for p in [seg.start, seg.end] {
                if p[0].is_finite() && p[1].is_finite() {
                    min_x = min_x.min(p[0]);
                    max_x = max_x.max(p[0]);
                    min_z = min_z.min(p[1]);
                    max_z = max_z.max(p[1]);
                }
            }
        }
    }

    let span_x = (max_x - min_x).max(100.0);
    let span_z = (max_z - min_z).max(100.0);
    let to_svg = |x: f32, z: f32| -> (f32, f32) {
        let sx = 10.0 + ((x - min_x) / span_x) * 200.0;
        let sy = 10.0 + ((z - min_z) / span_z) * 140.0;
        (sx, sy)
    };

    let mut lines = String::new();
    if let Some(c) = cld {
        for seg in c.walls.iter().take(600) {
            let (x1, y1) = to_svg(seg.start[0], seg.start[1]);
            let (x2, y2) = to_svg(seg.end[0], seg.end[1]);
            lines.push_str(&format!(
                "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"#6fa8dc\" stroke-width=\"1\"/>"
            ));
        }
    }
    let (px, py) = to_svg(entry.spawn_pos_mm[0], entry.spawn_pos_mm[2]);
    let status_cls = if entry.passed() { "ok" } else { "fail" };

    format!(
        "<div class=\"card {status_cls}\">\
         <div class=\"hdr\"><strong>Stage {:02}</strong>: {} <code>[{}]</code></div>\
         <svg viewBox=\"0 0 220 160\" width=\"220\" height=\"160\">\
           <rect width=\"220\" height=\"160\" fill=\"#0b0e14\"/>\
           {lines}\
           <circle cx=\"{px:.1}\" cy=\"{py:.1}\" r=\"4\" fill=\"#ffd666\"/>\
         </svg>\
         <div class=\"meta\">MAP:{}v | CLD:{}w | CAM:{} | EV:{} | EN:{} | IT:{} | KEYS:{}</div>\
         </div>",
        entry.stage_id,
        entry.stage_name,
        entry.room_id,
        entry.map_vertex_count,
        entry.cld_wall_count,
        entry.cam_volume_count,
        entry.event_count,
        entry.enemy_count,
        entry.pickup_count,
        entry.key_item_count,
    )
}

fn build_gallery_html(summary: &StageSweepSummary, cards: &[String]) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>SH2 58-Stage Smoke Sweep</title>\
         <style>\
         body{{background:#0e1218;color:#e8eef5;font-family:monospace;margin:16px;}}\
         .grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:12px;}}\
         .card{{background:#151c27;border:1px solid #35465c;border-radius:6px;padding:8px;}}\
         .card.fail{{border-color:#ff6b6b;}}\
         .hdr{{font-size:12px;margin-bottom:6px;}}\
         .meta{{font-size:11px;color:#9db2c8;margin-top:6px;}}\
         </style></head><body>\
         <h2>Silent Hill 2 — 58-Stage Automated Smoke &amp; Floorplan Sweep ({}/{} passed)</h2>\
         <div class=\"grid\">{}</div></body></html>",
        summary.passed_count,
        summary.total_stages,
        cards.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retail_58_stage_smoke_sweep_succeeds_when_assets_present() {
        let resolver = AssetPathResolver::resolve();
        if !resolver.data_dir.join("bg/er/er01.map").exists() {
            return;
        }
        let out_dir = std::env::temp_dir().join("sh2_stage_sweep_test");
        let summary =
            run_all_58_stages_smoke_sweep(&out_dir).expect("58-stage smoke sweep should run");
        assert_eq!(summary.total_stages, 58);
        assert!(
            summary.entries.iter().all(|e| e.sim_transforms_finite),
            "All 58 stages must produce finite simulation transforms"
        );
        assert_eq!(
            summary.passed_count, 58,
            "Expected all 58 retail stages to load cleanly, got {}/58",
            summary.passed_count
        );
        assert!(out_dir.join("index.html").exists());
        assert!(out_dir.join("report.json").exists());
    }
}
