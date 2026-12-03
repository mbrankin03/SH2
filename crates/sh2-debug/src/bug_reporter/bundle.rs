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
    let mut out = format!(
        "Report ID:  {}\nTimestamp:  {}\nKind:       {:?}\nCategory:   {}\nLocation:   {}\nFog:        zone={:?} near={:.0}mm far={:.0}mm\nAudio:      bgm_page={:?} bgm_track={:?} se={:?}\nPerf:       {:.1} FPS ({:.2} ms) | {} | {} ({})\nScreenshot: {}\n\nNote:\n{}\n",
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
mod tests {
    use super::*;

    #[test]
    fn write_bundle_creates_all_files_and_appends_session_markdown() {
        let tmp = std::env::temp_dir().join(format!("sh2_bug_report_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let mut options = sh2_core::config::AppConfig::default();
        options.video.fog_quality = sh2_core::config::FogQuality::ClassicPs2;
        options.video.texture_quality = sh2_core::config::WorldTextureQuality::OriginalPs2;
        let telemetry = BugReportTelemetry {
            report_id: "note_20261203_170000".to_string(),
            timestamp_utc: "2026-12-03T17:00:00Z".to_string(),
            kind: BugReportKind::PlaytestNote,
            category: BugReportCategory::Rendering,
            note: "Fog cuts off behind van in ca12".to_string(),
            stage_id: Some(12),
            stage_name: "South Vale East".to_string(),
            room_id: "ca12".to_string(),
            player_pos_mm: [1234.0, 0.0, -5678.0],
            player_yaw_deg: 90.0,
            fps: 60.0,
            frame_time_ms: 16.6,
            options,
            ..BugReportTelemetry::default()
        };

        let fake_png = b"\x89PNG\r\n\x1a\nfake";
        let logs = vec!["[INFO] entered ca12".to_string(), "[WARN] test".to_string()];

        let saved1 = write_bug_report_bundle(&tmp, &telemetry, &logs, Some(fake_png))
            .expect("first bundle write should succeed");
        assert_eq!(
            saved1.report_id,
            "note_20261203_170000_fog_cuts_off_behind_van_in_ca12"
        );
        assert!(saved1.telemetry_path.exists());
        assert!(saved1.logs_path.exists());
        assert!(saved1.note_path.exists());
        assert!(saved1.screenshot_path.as_ref().is_some_and(|p| p.exists()));
        assert!(saved1.session_log_path.exists());

        // Same report_id collision in the same second should auto-suffix `_01`.
        let saved2 = write_bug_report_bundle(&tmp, &telemetry, &logs, None)
            .expect("second bundle write should succeed with unique suffix");
        assert_eq!(
            saved2.report_id,
            "note_20261203_170000_fog_cuts_off_behind_van_in_ca12_01"
        );
        assert!(saved2.screenshot_path.is_none());

        let md = fs::read_to_string(&saved1.session_log_path).expect("read session md");
        assert!(md.contains("Fog cuts off behind van in ca12"));
        assert!(md.contains("note_20261203_170000_fog_cuts_off_behind_van_in_ca12/screenshot.png"));
        assert!(
            md.contains("note_20261203_170000_fog_cuts_off_behind_van_in_ca12_01/telemetry.json")
        );

        let parsed: BugReportTelemetry = serde_json::from_str(
            &fs::read_to_string(&saved1.telemetry_path).expect("read telemetry json"),
        )
        .expect("telemetry.json must deserialize cleanly");
        assert_eq!(parsed.room_id, "ca12");
        assert_eq!(parsed.stage_id, Some(12));
        assert_eq!(
            parsed.options.video.fog_quality,
            sh2_core::config::FogQuality::ClassicPs2
        );
        assert_eq!(
            parsed.options.video.texture_quality,
            sh2_core::config::WorldTextureQuality::OriginalPs2
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn malformed_and_non_ascii_timestamp_falls_back_safely_without_traversal() {
        let tmp =
            std::env::temp_dir().join(format!("sh2_bug_report_bad_ts_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        for bad_ts in ["../../evil/path", "éééééééééééé", "2026/12/03", "short"] {
            let telemetry = BugReportTelemetry {
                report_id: "note_bad_ts".to_string(),
                timestamp_utc: bad_ts.to_string(),
                ..BugReportTelemetry::default()
            };
            let saved = write_bug_report_bundle(&tmp, &telemetry, &[], None)
                .expect("malformed timestamp should fall back to current UTC date");
            assert!(saved.bundle_dir.starts_with(&tmp));
            assert!(saved.telemetry_path.exists());
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn write_crash_report_bundle_persists_panic_payload_and_location() {
        let tmp =
            std::env::temp_dir().join(format!("sh2_crash_report_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let saved = write_crash_report_bundle(
            &tmp,
            "simulated index out of bounds",
            Some("crates/sh2-core/src/lib.rs:42:9"),
        )
        .expect("crash report bundle should write cleanly");

        assert!(saved.report_id.starts_with("crash_"));
        assert!(saved.telemetry_path.exists());
        assert!(saved.logs_path.exists());
        assert!(saved.note_path.exists());
        assert!(saved.screenshot_path.is_none());

        let parsed: BugReportTelemetry = serde_json::from_str(
            &fs::read_to_string(&saved.telemetry_path).expect("read crash telemetry"),
        )
        .expect("crash telemetry must deserialize");
        assert_eq!(parsed.kind, BugReportKind::Crash);
        assert_eq!(parsed.category, BugReportCategory::Crash);
        assert_eq!(
            parsed.panic_message.as_deref(),
            Some("simulated index out of bounds")
        );
        assert_eq!(
            parsed.panic_location.as_deref(),
            Some("crates/sh2-core/src/lib.rs:42:9")
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn slugify_note_key_sanitizes_punctuation_traversal_and_caps_length() {
        assert_eq!(
            slugify_note_key("Fog cuts off behind van!"),
            "fog_cuts_off_behind_van"
        );
        assert_eq!(slugify_note_key("   "), "");
        assert_eq!(slugify_note_key("../../etc/passwd"), "etc_passwd");
        let long = slugify_note_key(
            "This is a very long playtest note describing a complex rendering artifact near Neely's Bar",
        );
        assert!(long.len() <= MAX_NOTE_SLUG_LEN);
        assert!(!long.ends_with('_'));
    }

    #[test]
    fn write_bundle_saves_jpeg_bytes_as_screenshot_jpg() {
        let tmp =
            std::env::temp_dir().join(format!("sh2_bug_report_jpg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let telemetry = BugReportTelemetry {
            report_id: "note_20261203_182000".to_string(),
            timestamp_utc: "2026-12-03T18:20:00Z".to_string(),
            note: "JPEG test".to_string(),
            ..BugReportTelemetry::default()
        };
        let fake_jpg = b"\xFF\xD8\xFF\xE0fakejpeg";
        let saved = write_bug_report_bundle(&tmp, &telemetry, &[], Some(fake_jpg))
            .expect("jpeg bundle write should succeed");
        let shot = saved.screenshot_path.expect("screenshot path expected");
        assert_eq!(
            shot.file_name().and_then(|n| n.to_str()),
            Some("screenshot.jpg")
        );
        assert!(shot.exists());
        let md = fs::read_to_string(&saved.session_log_path).expect("read md");
        assert!(md.contains("screenshot.jpg"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
