//! Local-first bug & crash report bundle writer (`SH2-43`).
//!
//! Writes structured diagnostic bundles to `reports/<YYYY-MM-DD>/<report_id>/` containing:
//! - `telemetry.json`: full structured [`BugReportTelemetry`] snapshot
//! - `logs.txt`: recent engine log lines from [`crate::bug_reporter::log_buffer`]
//! - `note.txt`: concise human-readable summary & tester note
//! - `screenshot.png`: unobstructed PNG frame capture (when available)
//!
//! Also appends an indexed Markdown entry to `reports/<YYYY-MM-DD>/playtest_notes.md` so an
//! entire playtest session can be reviewed in one document.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use thiserror::Error;

use super::log_buffer::{try_recent_log_lines, LOG_RING_BUFFER_CAPACITY};
use super::telemetry::{
    try_cached_crash_telemetry, BugReportCategory, BugReportKind, BugReportTelemetry, UtcTimestamp,
};

/// Default relative directory where local playtest & crash bundles are stored.
pub const DEFAULT_REPORTS_DIR: &str = "reports";

/// Maximum ASCII length of the note slug appended to a playtest `report_id` / folder name.
pub const MAX_NOTE_SLUG_LEN: usize = 48;

/// Optional environment variable overriding [`DEFAULT_REPORTS_DIR`].
pub const SH2_REPORTS_DIR_ENV: &str = "SH2_REPORTS_DIR";

/// Resolves the root directory for local bug and crash bundles, honoring `SH2_REPORTS_DIR` if
/// set and non-empty, otherwise falling back to [`DEFAULT_REPORTS_DIR`] (relative to CWD,
/// consistent with `config.json`).
#[must_use]
pub fn resolve_reports_root() -> PathBuf {
    if let Ok(raw) = std::env::var(SH2_REPORTS_DIR_ENV) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    PathBuf::from(DEFAULT_REPORTS_DIR)
}

/// Errors produced when writing a local bug or crash report bundle.
#[derive(Debug, Error)]
pub enum BugReportError {
    /// Filesystem I/O failure while creating directories or writing bundle files.
    #[error("bug report I/O error at {path}: {source}")]
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Failed to serialize [`BugReportTelemetry`] to JSON.
    #[error("failed to serialize bug report telemetry JSON: {0}")]
    Json(#[from] serde_json::Error),
}

/// Paths written for a single saved bug or crash report bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedBugReport {
    /// Final unique bundle ID (matching the directory name).
    pub report_id: String,
    /// Directory containing all bundle files (`reports/<date>/<report_id>/`).
    pub bundle_dir: PathBuf,
    /// Path to `telemetry.json`.
    pub telemetry_path: PathBuf,
    /// Path to `logs.txt`.
    pub logs_path: PathBuf,
    /// Path to `note.txt`.
    pub note_path: PathBuf,
    /// Path to `screenshot.png`, if a screenshot was attached.
    pub screenshot_path: Option<PathBuf>,
    /// Path to the daily session markdown summary (`reports/<date>/playtest_notes.md`).
    pub session_log_path: PathBuf,
}

/// Writes a complete diagnostic bundle under `reports_root/<YYYY-MM-DD>/<report_id>/` and
/// appends a summary entry to `reports_root/<YYYY-MM-DD>/playtest_notes.md`.
pub fn write_bug_report_bundle(
    reports_root: &Path,
    telemetry: &BugReportTelemetry,
    logs: &[String],
    screenshot_png: Option<&[u8]>,
) -> Result<SavedBugReport, BugReportError> {
    let now = UtcTimestamp::now();
    let date_folder = parse_valid_date_folder(&telemetry.timestamp_utc)
        .map(ToString::to_string)
        .unwrap_or_else(|| now.date_folder());

    let day_dir = reports_root.join(&date_folder);
    fs::create_dir_all(&day_dir).map_err(|source| BugReportError::Io {
        path: day_dir.clone(),
        source,
    })?;

    let mut base_id = if telemetry.report_id.trim().is_empty() {
        let prefix = match telemetry.kind {
            BugReportKind::PlaytestNote => "note",
            BugReportKind::Crash => "crash",
        };
        format!("{prefix}_{}", now.compact())
    } else {
        sanitize_id(&telemetry.report_id)
    };

    if telemetry.kind == BugReportKind::PlaytestNote {
        let slug = slugify_note_key(&telemetry.note);
        if !slug.is_empty() {
            let suffix = format!("_{slug}");
            if !base_id.ends_with(&suffix) {
                base_id.push_str(&suffix);
            }
        }
    }

    let (report_id, bundle_dir) = allocate_unique_bundle_dir(&day_dir, &base_id)?;

    let mut final_telemetry = telemetry.clone();
    final_telemetry.report_id = report_id.clone();
    if final_telemetry.timestamp_utc.is_empty() {
        final_telemetry.timestamp_utc = now.iso8601();
    }

    // 1. telemetry.json
    let telemetry_path = bundle_dir.join("telemetry.json");
    let json = serde_json::to_string_pretty(&final_telemetry)?;
    fs::write(&telemetry_path, json).map_err(|source| BugReportError::Io {
        path: telemetry_path.clone(),
        source,
    })?;

    // 1b. retail_snapshot.json (Parity-Aware F10 bundle when --mirror-retail is active, SH2-402)
    if let Some(ref retail_parity) = final_telemetry.retail_parity {
        let retail_path = bundle_dir.join("retail_snapshot.json");
        let retail_json = serde_json::to_string_pretty(retail_parity)?;
        fs::write(&retail_path, retail_json).map_err(|source| BugReportError::Io {
            path: retail_path,
            source,
        })?;
    }

    // 2. logs.txt
    let logs_path = bundle_dir.join("logs.txt");
    let logs_body = if logs.is_empty() {
        "(no log lines recorded)\n".to_string()
    } else {
        let mut s = logs.join("\n");
        s.push('\n');
        s
    };
    fs::write(&logs_path, logs_body).map_err(|source| BugReportError::Io {
        path: logs_path.clone(),
        source,
    })?;

    // 3. screenshot.jpg (JPEG) or screenshot.png (PNG) — detected from magic bytes
    let screenshot_filename = screenshot_png.map(detect_screenshot_filename);
    let screenshot_path =
        if let (Some(img_bytes), Some(filename)) = (screenshot_png, screenshot_filename) {
            let path = bundle_dir.join(filename);
            fs::write(&path, img_bytes).map_err(|source| BugReportError::Io {
                path: path.clone(),
                source,
            })?;
            Some(path)
        } else {
            None
        };

    // 4. note.txt
    let note_path = bundle_dir.join("note.txt");
    let note_body = format_note_txt(&final_telemetry, screenshot_filename);
    fs::write(&note_path, note_body).map_err(|source| BugReportError::Io {
        path: note_path.clone(),
        source,
    })?;

    // 5. Append to daily playtest_notes.md
    let session_log_path = day_dir.join("playtest_notes.md");
    append_session_markdown(
        &session_log_path,
        &date_folder,
        &final_telemetry,
        screenshot_filename,
    )?;

    Ok(SavedBugReport {
        report_id,
        bundle_dir,
        telemetry_path,
        logs_path,
        note_path,
        screenshot_path,
        session_log_path,
    })
}

/// Writes an automatic crash report bundle from a Rust panic payload/location using the most
/// recently cached runtime telemetry and the process-wide log ring buffer.
pub fn write_crash_report_bundle(
    reports_root: &Path,
    panic_message: &str,
    panic_location: Option<&str>,
) -> Result<SavedBugReport, BugReportError> {
    let now = UtcTimestamp::now();
    let mut telemetry = try_cached_crash_telemetry().unwrap_or_default();
    telemetry.report_id = format!("crash_{}", now.compact());
    telemetry.timestamp_utc = now.iso8601();
    telemetry.kind = BugReportKind::Crash;
    telemetry.category = BugReportCategory::Crash;
    telemetry.note = format!("Unhandled panic: {panic_message}");
    telemetry.panic_message = Some(panic_message.to_string());
    telemetry.panic_location = panic_location.map(ToString::to_string);

    let logs = try_recent_log_lines(LOG_RING_BUFFER_CAPACITY);
    write_bug_report_bundle(reports_root, &telemetry, &logs, None)
}

/// Validates that `timestamp_utc` starts with a strict ASCII `YYYY-MM-DD` prefix so slicing
/// never panics on multi-byte UTF-8 boundaries or allows path traversal (`../`).
fn parse_valid_date_folder(timestamp_utc: &str) -> Option<&str> {
    let b = timestamp_utc.as_bytes();
    if b.len() < 10 {
        return None;
    }
    let valid = b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4] == b'-'
        && b[5].is_ascii_digit()
        && b[6].is_ascii_digit()
        && b[7] == b'-'
        && b[8].is_ascii_digit()
        && b[9].is_ascii_digit();
    if valid {
        timestamp_utc.get(..10)
    } else {
        None
    }
}

fn allocate_unique_bundle_dir(
    day_dir: &Path,
    base_id: &str,
) -> Result<(String, PathBuf), BugReportError> {
    for suffix in 0u32..1000 {
        let candidate_id = if suffix == 0 {
            base_id.to_string()
        } else {
            format!("{base_id}_{suffix:02}")
        };
        let candidate_path = day_dir.join(&candidate_id);
        match fs::create_dir(&candidate_path) {
            Ok(()) => return Ok((candidate_id, candidate_path)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(BugReportError::Io {
                    path: candidate_path,
                    source,
                });
            }
        }
    }
    let fallback = day_dir.join(format!("{base_id}_overflow"));
    fs::create_dir_all(&fallback).map_err(|source| BugReportError::Io {
        path: fallback.clone(),
        source,
    })?;
    Ok((format!("{base_id}_overflow"), fallback))
}

fn sanitize_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "report".to_string()
    } else {
        cleaned
    }
}

/// Converts a tester note into a lowercase, filesystem-safe ASCII key slug (capped at
/// [`MAX_NOTE_SLUG_LEN`] chars, collapsing punctuation/whitespace runs into single `_`).
#[must_use]
pub fn slugify_note_key(note: &str) -> String {
    let mut slug = String::new();
    let mut prev_sep = true;
    for ch in note.chars() {
        if ch.is_ascii_alphanumeric() {
            if slug.len() >= MAX_NOTE_SLUG_LEN {
                break;
            }
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            if slug.len() >= MAX_NOTE_SLUG_LEN {
                break;
            }
            slug.push('_');
            prev_sep = true;
        }
    }
    while slug.ends_with('_') {
        slug.pop();
    }
    slug
}

fn detect_screenshot_filename(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        "screenshot.jpg"
    } else {
        "screenshot.png"
    }
}

fn format_note_txt(telemetry: &BugReportTelemetry, screenshot_filename: Option<&str>) -> String {
    let note_display = if telemetry.note.trim().is_empty() {
        "(no comment entered)"
    } else {
        telemetry.note.trim()
    };
    let driver = telemetry.gpu_driver.trim();
    let driver_info = telemetry.gpu_driver_info.trim();
    let driver_suffix = match (driver.is_empty(), driver_info.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!(" [{driver}]"),
        (true, false) => format!(" [{driver_info}]"),
        (false, false) => format!(" [{driver} / {driver_info}]"),
    };
    let mut out = format!(
        "Report ID:  {}\nTimestamp:  {}\nKind:       {:?}\nCategory:   {}\nLocation:   {}\nFog:        zone={:?} near={:.0}mm far={:.0}mm\nAudio:      bgm_page={:?} bgm_track={:?} se={:?}\nPerf:       {:.1} FPS ({:.2} ms) | {} | {} ({}){}\nScreenshot: {}\n\nNote:\n{}\n",
        telemetry.report_id,
        telemetry.timestamp_utc,
        telemetry.kind,
        telemetry.category.label(),
        telemetry.compact_location_summary(),
        telemetry.fcl_env_zone,
        telemetry.fog_near_mm,
        telemetry.fog_far_mm,
        telemetry.bgm_page,
        telemetry.bgm_track,
        telemetry.playing_se_ids,
        telemetry.fps,
        telemetry.frame_time_ms,
        telemetry.present_mode,
        telemetry.gpu_adapter,
        telemetry.wgpu_backend,
        driver_suffix,
        screenshot_filename.unwrap_or("none"),
        note_display,
    );
    if let Some(ref panic_msg) = telemetry.panic_message {
        out.push_str(&format!("\nPanic:\n{panic_msg}\n"));
        if let Some(ref loc) = telemetry.panic_location {
            out.push_str(&format!("Location: {loc}\n"));
        }
    }
    out
}

fn append_session_markdown(
    session_log_path: &Path,
    date_folder: &str,
    telemetry: &BugReportTelemetry,
    screenshot_filename: Option<&str>,
) -> Result<(), BugReportError> {
    let needs_header = !session_log_path.exists();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(session_log_path)
        .map_err(|source| BugReportError::Io {
            path: session_log_path.to_path_buf(),
            source,
        })?;

    if needs_header {
        writeln!(file, "# Silent Hill 2 Playtest Notes — {date_folder}\n").map_err(|source| {
            BugReportError::Io {
                path: session_log_path.to_path_buf(),
                source,
            }
        })?;
    }

    let note_display = if telemetry.note.trim().is_empty() {
        "*(no comment)*"
    } else {
        telemetry.note.trim()
    };
    let screenshot_link = if let Some(filename) = screenshot_filename {
        format!(" | [screenshot]({}/{filename})", telemetry.report_id)
    } else {
        String::new()
    };

    writeln!(
        file,
        "## [{}] `{}` — {}\n- **Note:** {}\n- **Location:** {}\n- **Fog:** zone `{:?}`, near `{:.0}mm`, far `{:.0}mm` | **HP:** `{:.0}/{:.0}` ({})\n- **Bundle:** [telemetry.json]({}/telemetry.json) | [logs.txt]({}/logs.txt){}\n",
        telemetry.category.label(),
        telemetry.report_id,
        telemetry.timestamp_utc,
        note_display,
        telemetry.compact_location_summary(),
        telemetry.fcl_env_zone,
        telemetry.fog_near_mm,
        telemetry.fog_far_mm,
        telemetry.player_hp,
        telemetry.player_max_hp,
        telemetry.player_life_state,
        telemetry.report_id,
        telemetry.report_id,
        screenshot_link,
    )
    .map_err(|source| BugReportError::Io {
        path: session_log_path.to_path_buf(),
        source,
    })?;

    Ok(())
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
