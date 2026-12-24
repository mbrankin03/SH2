//! Triage report & anomaly gallery writer for the autonomous 214-room visual sweep (`SH2-290`).
//!
//! Writes `<out_dir>/report.json` and `<out_dir>/index.html`, and emits a 4-frame contact strip
//! PNG plus an amplified magenta diff-heatmap PNG **only for flagged rooms** so clean sweeps
//! stay lightweight and anomalies are immediately inspectable.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::metrics::{AnomalyFlag, LuminanceStats, SpatialInvariants, TILE_SIZE};

/// Visual rendering mode audited by the sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisualSweepMode {
    /// Strict 1:1 Vanilla PS2 baseline (`OriginalPs2` textures, `ClassicPs2` fog, no SMAA/GTAO).
    VanillaPs2,
    /// Enhanced mode (`Enhanced4K` textures when available, volumetric fog, SMAA, Contact GTAO).
    Enhanced,
}

impl VisualSweepMode {
    /// Short filename-safe lowercase tag.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::VanillaPs2 => "vanilla",
            Self::Enhanced => "enhanced",
        }
    }
}

/// Result record for a single `(room, mode)` sweep evaluation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomVisualAuditEntry {
    pub target_id: String,
    pub room_id: String,
    pub stage_id: u16,
    pub room_name_id: u16,
    pub is_outdoor: bool,
    #[serde(default)]
    pub spawn_pos_mm: [f32; 3],
    #[serde(default)]
    pub initial_yaw_rad: f32,
    pub mode: VisualSweepMode,
    pub passed: bool,
    pub max_tile_oscillation: f32,
    pub max_tile_coords: (u32, u32),
    pub flagged_tile_count: usize,
    pub worst_frame_idx: usize,
    pub luminance: LuminanceStats,
    pub spatial: SpatialInvariants,
    pub anomalies: Vec<AnomalyFlag>,
    pub allowlisted_anomalies: Vec<AnomalyFlag>,
    pub strip_png: Option<String>,
    pub heatmap_png: Option<String>,
    pub elapsed_ms: f64,
    pub note: Option<String>,
}

/// Top-level JSON summary written to `<out_dir>/report.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualSweepSummary {
    pub total_rooms: usize,
    pub total_audits: usize,
    pub passed_audits: usize,
    pub flagged_audits: usize,
    pub allowlisted_audits: usize,
    pub total_frames_rendered: usize,
    pub elapsed_seconds: f64,
    pub out_dir: String,
    pub entries: Vec<RoomVisualAuditEntry>,
}

impl fmt::Display for VisualSweepSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SH2 Visual Sweep: {}/{} room-mode audits passed ({} flagged, {} allowlisted) \
             across {} rooms ({} frames) in {:.2}s. Report: {}/index.html",
            self.passed_audits,
            self.total_audits,
            self.flagged_audits,
            self.allowlisted_audits,
            self.total_rooms,
            self.total_frames_rendered,
            self.elapsed_seconds,
            self.out_dir
        )
    }
}

/// Renders a 4-frame side-by-side contact strip (`frames[0, 5, 10, 15]` or evenly spaced) into
/// a tightly-packed RGBA8 buffer of size `(width * 4, height)`.
#[must_use]
pub fn build_four_frame_contact_strip(
    frames: &[Vec<u8>],
    width: u32,
    height: u32,
) -> (u32, u32, Vec<u8>) {
    let n = frames.len();
    let indices = if n >= 4 {
        [0, n / 3, (2 * n) / 3, n - 1]
    } else if n > 0 {
        [0, (1).min(n - 1), (2).min(n - 1), n - 1]
    } else {
        return (
            width * 4,
            height,
            vec![0; (width * 4 * height * 4) as usize],
        );
    };

    let strip_w = width * 4;
    let mut out = vec![0u8; (strip_w * height * 4) as usize];
    let row_bytes = (width * 4) as usize;
    let strip_row_bytes = (strip_w * 4) as usize;

    for (slot, &fi) in indices.iter().enumerate() {
        let src = &frames[fi];
        if src.len() < (width * height * 4) as usize {
            continue;
        }
        let x_off = slot * row_bytes;
        for y in 0..height as usize {
            let src_start = y * row_bytes;
            let dst_start = y * strip_row_bytes + x_off;
            out[dst_start..dst_start + row_bytes]
                .copy_from_slice(&src[src_start..src_start + row_bytes]);
        }
    }
    (strip_w, height, out)
}

/// Renders an amplified magenta diff-heatmap over a darkened grayscale copy of `base_rgba`,
/// highlighting the worst `16x16` tile (`highlight_tile`) with a bright red 1px border.
#[must_use]
pub fn render_amplified_magenta_heatmap(
    base_rgba: &[u8],
    per_pixel_osc: &[f32],
    width: u32,
    height: u32,
    highlight_tile: (u32, u32),
) -> Vec<u8> {
    let npix = (width as usize) * (height as usize);
    let mut out = vec![0u8; npix * 4];
    let chunks = base_rgba.as_chunks::<4>().0;

    for i in 0..npix.min(chunks.len()).min(per_pixel_osc.len()) {
        let px = chunks[i];
        let gray =
            (0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])) * 0.35;
        // Amplify oscillation by 4x so subtle flicker is unmistakably visible in magenta.
        let heat = (per_pixel_osc[i] * 4.0 / 255.0).clamp(0.0, 1.0);
        let r = (gray * (1.0 - heat) + 255.0 * heat).clamp(0.0, 255.0) as u8;
        let g = (gray * (1.0 - heat)).clamp(0.0, 255.0) as u8;
        let b = (gray * (1.0 - heat) + 255.0 * heat).clamp(0.0, 255.0) as u8;
        let o = i * 4;
        out[o] = r;
        out[o + 1] = g;
        out[o + 2] = b;
        out[o + 3] = 255;
    }

    // Draw 1px bright red border around the worst 16x16 tile.
    let x0 = highlight_tile.0 * TILE_SIZE;
    let y0 = highlight_tile.1 * TILE_SIZE;
    let x1 = (x0 + TILE_SIZE).min(width).saturating_sub(1);
    let y1 = (y0 + TILE_SIZE).min(height).saturating_sub(1);
    for x in x0..=x1 {
        for y in [y0, y1] {
            let o = ((y * width + x) as usize) * 4;
            if o + 3 < out.len() {
                out[o] = 255;
                out[o + 1] = 48;
                out[o + 2] = 48;
                out[o + 3] = 255;
            }
        }
    }
    for y in y0..=y1 {
        for x in [x0, x1] {
            let o = ((y * width + x) as usize) * 4;
            if o + 3 < out.len() {
                out[o] = 255;
                out[o + 1] = 48;
                out[o + 2] = 48;
                out[o + 3] = 255;
            }
        }
    }

    out
}

/// Saves a tightly-packed RGBA8 buffer as a PNG file.
pub fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    image::save_buffer(path, rgba, width, height, image::ColorType::Rgba8)
        .map_err(|e| format!("save png {}: {e}", path.display()))
}

/// Writes `report.json` and `index.html` into `out_dir`.
pub fn write_visual_sweep_reports(
    out_dir: &Path,
    summary: &VisualSweepSummary,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed creating {}: {e}", out_dir.display()))?;

    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("Failed serializing report.json: {e}"))?;
    std::fs::write(out_dir.join("report.json"), json)
        .map_err(|e| format!("Failed writing report.json: {e}"))?;

    let html = build_anomaly_gallery_html(summary);
    std::fs::write(out_dir.join("index.html"), html)
        .map_err(|e| format!("Failed writing index.html: {e}"))?;

    Ok(())
}

/// Escapes HTML special characters (`&`, `<`, `>`, `"`, `'`) for safe embedding in sweep galleries.
pub(crate) fn escape_html(raw: &str) -> String {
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

fn build_anomaly_gallery_html(summary: &VisualSweepSummary) -> String {
    let mut cards = String::new();
    for e in summary.entries.iter().filter(|e| !e.passed) {
        let flags: Vec<String> = e.anomalies.iter().map(|f| format!("{f:?}")).collect();
        let target_esc = escape_html(&e.target_id);
        let room_esc = escape_html(&e.room_id);
        let note_html = e.note.as_deref().map_or_else(String::new, |n| {
            format!("<div class=\"note\">{}</div>", escape_html(n))
        });
        let imgs = match (&e.strip_png, &e.heatmap_png) {
            (Some(strip), Some(heat)) => format!(
                "<div class=\"imgs\">\
                   <div><div class=\"lbl\">4-Frame Contact Strip</div><img src=\"{}\" loading=\"lazy\"/></div>\
                   <div><div class=\"lbl\">Amplified Magenta Diff-Heatmap (worst tile {:?})</div><img src=\"{}\" loading=\"lazy\"/></div>\
                 </div>",
                escape_html(strip),
                e.max_tile_coords,
                escape_html(heat),
            ),
            _ => String::new(),
        };
        cards.push_str(&format!(
            "<div class=\"card fail\">\
               <div class=\"hdr\"><strong>{target_esc}</strong> (<code>{room_esc}</code>, stg {:02}, {:?}) — \
               <span class=\"badge\">{}</span></div>\
               <div class=\"meta\">max_tile_osc={:.2} (flagged_tiles={}) | luma p5={:.1} p50={:.1} p95={:.1} | \
               void={:.1}% | floor_dy={:?} | wall_occ={} | finite={}</div>\
               {note_html}{imgs}\
             </div>\n",
            e.stage_id,
            e.mode,
            escape_html(&flags.join(", ")),
            e.max_tile_oscillation,
            e.flagged_tile_count,
            e.luminance.p5,
            e.luminance.p50,
            e.luminance.p95,
            e.luminance.clear_void_ratio * 100.0,
            e.spatial.player_floor_delta_mm,
            e.spatial.camera_wall_occluded,
            e.spatial.matrices_finite,
        ));
    }

    if cards.is_empty() {
        cards.push_str("<p class=\"ok\">Zero flagged rooms — all audited rooms passed visual, luminance, void, and 16×16-tile oscillation checks.</p>");
    }

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>SH2 Visual &amp; Flicker Sweep Anomaly Gallery</title>\
         <style>\
         body{{background:#0d1117;color:#e6edf3;font-family:monospace;margin:20px;}}\
         .stats{{background:#161b22;border:1px solid #30363d;border-radius:6px;padding:12px;margin-bottom:16px;}}\
         .card{{background:#161b22;border:1px solid #f85149;border-radius:6px;padding:12px;margin-bottom:14px;}}\
         .hdr{{font-size:13px;margin-bottom:6px;}}\
         .badge{{color:#ff7b72;font-weight:bold;}}\
         .meta{{font-size:11px;color:#8b949e;margin-bottom:8px;}}\
         .note{{font-size:11px;color:#ffa657;margin-bottom:8px;}}\
         .imgs{{display:flex;flex-wrap:wrap;gap:12px;}}\
         .imgs img{{max-width:100%;height:auto;border:1px solid #30363d;}}\
         .lbl{{font-size:11px;color:#c9d1d9;margin-bottom:4px;}}\
         .ok{{color:#3fb950;font-size:14px;}}\
         </style></head><body>\
         <h2>Silent Hill 2 — Autonomous Visual, Luminance &amp; 16×16-Tile Flicker Sweep</h2>\
         <div class=\"stats\">Rooms: <strong>{}</strong> | Audits: <strong>{}/{}</strong> passed | \
         Flagged: <strong>{}</strong> | Allowlisted: <strong>{}</strong> | \
         Frames: <strong>{}</strong> | Elapsed: <strong>{:.2}s</strong></div>\
         {cards}</body></html>",
        summary.total_rooms,
        summary.passed_audits,
        summary.total_audits,
        summary.flagged_audits,
        summary.allowlisted_audits,
        summary.total_frames_rendered,
        summary.elapsed_seconds,
    )
}
