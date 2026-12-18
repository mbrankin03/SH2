//! Batch playtest & crash report reproduction queue (`SH2-378`).
//!
//! Parses either a single `F10` playtest/crash bundle directory containing `telemetry.json`
//! (or a direct `telemetry.json` file path) or a session directory (such as
//! `reports/2026-12-18/`) containing multiple bundle subdirectories, sorted chronologically.
//!
//! Pure data and filesystem module with zero GPU, windowing, or network dependencies
//! (`AGENTS.md` §1).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use sh2_core::config::AppConfig;
use sh2_core::modern_camera::{GameplayCameraMode, OtsShoulderSide};
use thiserror::Error;

use crate::bug_reporter::{BugReportCategory, BugReportKind};

/// Canonical telemetry filename inside every `SH2-43` playtest or crash report bundle.
pub const REPRO_TELEMETRY_FILENAME: &str = "telemetry.json";

/// Errors returned while loading a [`ReproQueue`] from disk.
#[derive(Debug, Error)]
pub enum ReproQueueError {
    /// The supplied `--repro` path does not exist on disk.
    #[error("repro path does not exist: {path}")]
    PathNotFound {
        /// Missing path supplied by the caller.
        path: PathBuf,
    },
    /// Reading a directory or `telemetry.json` file failed.
    #[error("failed to read repro path {path}: {source}")]
    Io {
        /// Filesystem path that failed to open or read.
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Parsing `telemetry.json` failed due to malformed JSON or incompatible field types.
    #[error("invalid telemetry JSON in {path}: {source}")]
    InvalidTelemetry {
        /// Path to the malformed `telemetry.json` file.
        path: PathBuf,
        /// Underlying `serde_json` parse error.
        #[source]
        source: serde_json::Error,
    },
    /// No `telemetry.json` bundles were found at the supplied path.
    #[error("no playtest report bundles containing telemetry.json found in {path}")]
    EmptyQueue {
        /// Directory or path that yielded zero valid bundles.
        path: PathBuf,
    },
}

/// Defensive partial-schema deserialization target for `telemetry.json`.
///
/// Every field carries `#[serde(default)]` so older, truncated, or hand-authored report
/// bundles with missing optional keys load cleanly without panicking or failing.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawReproTelemetry {
    report_id: String,
    timestamp_utc: String,
    kind: BugReportKind,
    category: BugReportCategory,
    note: String,
    stage_id: Option<u16>,
    stage_name: String,
    room_id: String,
    player_pos_mm: [f32; 3],
    player_yaw_deg: f32,
    camera_mode: String,
    active_cutscene: Option<String>,
    options: Option<serde_json::Value>,
    panic_message: Option<String>,
}

/// A single parsed `SH2-43` playtest or crash report bundle ready for live reproduction (`SH2-378`).
#[derive(Debug, Clone, PartialEq)]
pub struct ReproEntry {
    /// Directory containing this bundle's `telemetry.json` (and optional `screenshot.*` / `logs.txt`).
    pub bundle_dir: PathBuf,
    /// Unique bundle identifier (falls back to the bundle directory name when omitted).
    pub report_id: String,
    /// UTC timestamp in ISO-8601 format (`YYYY-MM-DDTHH:MM:SSZ`), if recorded.
    pub timestamp_utc: String,
    /// Report discriminator (`playtest_note` vs `crash`).
    pub kind: BugReportKind,
    /// Subsystem category tag (`Rendering`, `Camera`, `Audio`, etc.).
    pub category: BugReportCategory,
    /// Playtest note entered by the tester, if any.
    pub note: String,
    /// Active campaign stage ID (`1..=58`), if recorded in the bundle.
    pub stage_id: Option<u16>,
    /// Human-readable stage or room name.
    pub stage_name: String,
    /// Active room/tile ID (e.g. `"ap10"`, `"er01"`, `"ob01"`).
    pub room_id: String,
    /// Player world position in PS2 millimeters (`[X, Y, Z]`).
    pub player_pos_mm: [f32; 3],
    /// Player facing yaw in degrees (`0..360` or `-180..180`).
    pub player_yaw_deg: f32,
    /// Original camera mode string recorded in `telemetry.json` (e.g. `"PS2 Rail"`, `"FPS"`, `"OTS (Right)"`).
    pub camera_mode_raw: String,
    /// Parsed gameplay camera mode to apply on warp.
    pub camera_mode: GameplayCameraMode,
    /// Optional Over-the-Shoulder side when [`Self::camera_mode`] is [`GameplayCameraMode::OverTheShoulder`].
    pub ots_shoulder: Option<OtsShoulderSide>,
    /// Active cutscene/FMV identifier recorded in `telemetry.json`, if a cutscene was playing.
    pub active_cutscene: Option<String>,
    /// Full [`AppConfig`] snapshot captured in the bundle, if present.
    pub options: Option<AppConfig>,
    /// Panic message payload (populated for crash bundles).
    pub panic_message: Option<String>,
}

impl ReproEntry {
    /// Returns the non-empty human summary for this bundle: tester note, falling back to
    /// crash panic message, then `report_id`.
    #[must_use]
    pub fn display_note(&self) -> &str {
        let note = self.note.trim();
        if !note.is_empty() {
            return note;
        }
        if let Some(ref panic_msg) = self.panic_message {
            let trimmed = panic_msg.trim();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
        self.report_id.trim()
    }

    /// Formats the compact stage and room location segment (e.g. `STG 12 (ap10)`).
    #[must_use]
    pub fn location_label(&self) -> String {
        let room = self.room_id.trim();
        match (self.stage_id, room.is_empty()) {
            (Some(id), false) => format!("STG {id} ({room})"),
            (Some(id), true) => format!("STG {id}"),
            (None, false) => format!("({room})"),
            (None, true) => "STG ?".to_string(),
        }
    }
}

/// Parses a `telemetry.json` `camera_mode` label into a [`GameplayCameraMode`] and optional
/// [`OtsShoulderSide`].
///
/// Recognized labels match [`crate::PlaytestCameraMode::label`] (`"PS2 Rail"`, `"OTS (Right)"`,
/// `"OTS (Left)"`, `"FPS"`, `"Cutscene"`). Unknown or empty labels default safely to
/// [`GameplayCameraMode::ClassicPs2Rail`].
#[must_use]
pub fn parse_repro_camera_mode(raw: &str) -> (GameplayCameraMode, Option<OtsShoulderSide>) {
    let lower = raw.trim().to_ascii_lowercase();
    if lower == "fps"
        || lower == "firstperson"
        || lower == "first_person"
        || lower.contains("first")
    {
        return (GameplayCameraMode::FirstPerson, None);
    }
    if lower.contains("ots") || lower.contains("shoulder") {
        let shoulder = if lower.contains("left") {
            OtsShoulderSide::Left
        } else {
            OtsShoulderSide::Right
        };
        return (GameplayCameraMode::OverTheShoulder, Some(shoulder));
    }
    (GameplayCameraMode::ClassicPs2Rail, None)
}

/// Chronologically ordered batch verification queue of `SH2-43` report bundles (`SH2-378`).
#[derive(Debug, Clone, PartialEq)]
pub struct ReproQueue {
    entries: Vec<ReproEntry>,
    current_index: usize,
}

impl ReproQueue {
    /// Loads a [`ReproQueue`] from either:
    /// - a direct `telemetry.json` file path,
    /// - a single bundle directory containing `telemetry.json`, or
    /// - a session directory (e.g. `reports/2026-12-18/`) containing one or more bundle subdirectories.
    ///
    /// Entries are sorted chronologically by `(timestamp_utc, report_id, bundle_dir)`.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ReproQueueError> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(ReproQueueError::PathNotFound {
                path: path.to_path_buf(),
            });
        }

        let mut entries = Vec::new();
        if path.is_file() {
            let bundle_dir = path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            entries.push(load_single_telemetry(path, bundle_dir)?);
        } else if path.is_dir() {
            let direct_telemetry = path.join(REPRO_TELEMETRY_FILENAME);
            if direct_telemetry.is_file() {
                entries.push(load_single_telemetry(
                    &direct_telemetry,
                    path.to_path_buf(),
                )?);
            } else {
                let read_dir = std::fs::read_dir(path).map_err(|source| ReproQueueError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;
                let mut child_dirs: Vec<PathBuf> = Vec::new();
                for item in read_dir {
                    let entry = item.map_err(|source| ReproQueueError::Io {
                        path: path.to_path_buf(),
                        source,
                    })?;
                    let child_path = entry.path();
                    if child_path.is_dir() && child_path.join(REPRO_TELEMETRY_FILENAME).is_file() {
                        child_dirs.push(child_path);
                    }
                }
                child_dirs.sort();
                for bundle_dir in child_dirs {
                    let tel_path = bundle_dir.join(REPRO_TELEMETRY_FILENAME);
                    entries.push(load_single_telemetry(&tel_path, bundle_dir)?);
                }
            }
        }

        if entries.is_empty() {
            return Err(ReproQueueError::EmptyQueue {
                path: path.to_path_buf(),
            });
        }

        entries.sort_by(|a, b| {
            a.timestamp_utc
                .cmp(&b.timestamp_utc)
                .then_with(|| a.report_id.cmp(&b.report_id))
                .then_with(|| a.bundle_dir.cmp(&b.bundle_dir))
        });

        Ok(Self {
            entries,
            current_index: 0,
        })
    }

    /// Constructs a [`ReproQueue`] from pre-built entries, returning `None` if `entries` is empty.
    #[must_use]
    pub fn from_entries(entries: Vec<ReproEntry>) -> Option<Self> {
        if entries.is_empty() {
            return None;
        }
        Some(Self {
            entries,
            current_index: 0,
        })
    }

    /// Total number of report bundles in the queue (always `>= 1`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the queue contains no entries (always `false` for a loaded queue).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Zero-based index of the currently active bundle (`0..self.len()`).
    #[must_use]
    pub fn current_index(&self) -> usize {
        self.current_index
    }

    /// Immutable slice of all loaded report bundles in chronological order.
    #[must_use]
    pub fn entries(&self) -> &[ReproEntry] {
        &self.entries
    }

    /// Returns the currently active [`ReproEntry`].
    #[must_use]
    pub fn current(&self) -> &ReproEntry {
        &self.entries[self.current_index]
    }

    /// Advances to the next bundle (wrapping around from the last entry to index `0`).
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> &ReproEntry {
        self.current_index = (self.current_index + 1) % self.entries.len();
        &self.entries[self.current_index]
    }

    /// Steps to the previous bundle (wrapping around from index `0` to the last entry).
    pub fn prev(&mut self) -> &ReproEntry {
        let len = self.entries.len();
        self.current_index = (self.current_index + len - 1) % len;
        &self.entries[self.current_index]
    }

    /// Jumps directly to `idx` if `idx < self.len()`, returning `None` if out of bounds.
    pub fn jump(&mut self, idx: usize) -> Option<&ReproEntry> {
        if idx < self.entries.len() {
            self.current_index = idx;
            Some(&self.entries[self.current_index])
        } else {
            None
        }
    }

    /// Formats the canonical single-line banner string:
    /// `[1/N] STG X (room) — <note>`.
    #[must_use]
    pub fn banner_line(&self) -> String {
        let entry = self.current();
        let pos = self.current_index + 1;
        let total = self.entries.len();
        let loc = entry.location_label();
        let note = entry.display_note();
        if note.is_empty() {
            format!("[{pos}/{total}] {loc}")
        } else {
            format!("[{pos}/{total}] {loc} — {note}")
        }
    }

    /// Formats compact ASCII lines for the in-engine 8x8 bitmap repro banner overlay.
    ///
    /// Line 0: Header `[i/N] STG X (room) [CATEGORY]`
    /// Line 1: Original playtest note (sanitized to ASCII and truncated to `max_note_chars`)
    /// Line 2: Controls hint (`PgUp/PgDn or LB/RB+Select: Prev/Next`)
    #[must_use]
    pub fn hud_banner_lines(&self, max_note_chars: usize) -> [String; 3] {
        let entry = self.current();
        let pos = self.current_index + 1;
        let total = self.entries.len();
        let header = format!(
            "REPRO [{pos}/{total}] {} [{}]",
            sanitize_ascii_single_line(&entry.location_label()),
            entry.category.label()
        );
        let raw_note = sanitize_ascii_single_line(entry.display_note());
        let note_line = truncate_with_ellipsis(&raw_note, max_note_chars.max(16));
        let hint = format!(
            "Cam: {} | PgUp/PgDn or LB/RB+Select: Prev/Next",
            sanitize_ascii_single_line(if entry.camera_mode_raw.is_empty() {
                "PS2 Rail"
            } else {
                &entry.camera_mode_raw
            })
        );
        [header, note_line, hint]
    }
}

fn load_single_telemetry(
    telemetry_path: &Path,
    bundle_dir: PathBuf,
) -> Result<ReproEntry, ReproQueueError> {
    let raw_text =
        std::fs::read_to_string(telemetry_path).map_err(|source| ReproQueueError::Io {
            path: telemetry_path.to_path_buf(),
            source,
        })?;
    let parsed: RawReproTelemetry =
        serde_json::from_str(&raw_text).map_err(|source| ReproQueueError::InvalidTelemetry {
            path: telemetry_path.to_path_buf(),
            source,
        })?;

    let fallback_id = bundle_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repro_bundle")
        .to_string();
    let report_id = if parsed.report_id.trim().is_empty() {
        fallback_id
    } else {
        parsed.report_id
    };

    let (camera_mode, ots_shoulder) = parse_repro_camera_mode(&parsed.camera_mode);
    let pos = [
        sanitize_f32(parsed.player_pos_mm[0]),
        sanitize_f32(parsed.player_pos_mm[1]),
        sanitize_f32(parsed.player_pos_mm[2]),
    ];
    let yaw_deg = sanitize_f32(parsed.player_yaw_deg);

    let options = match parsed.options {
        Some(serde_json::Value::Null) | None => None,
        Some(val) => match serde_json::from_value::<AppConfig>(val) {
            Ok(cfg) => Some(cfg),
            Err(err) => {
                tracing::warn!(
                    "[Repro] Ignoring partial or legacy `options` block in {}: {}",
                    telemetry_path.display(),
                    err
                );
                None
            }
        },
    };

    let active_cutscene = parsed
        .active_cutscene
        .and_then(|s| (!s.trim().is_empty()).then_some(s));

    Ok(ReproEntry {
        bundle_dir,
        report_id,
        timestamp_utc: parsed.timestamp_utc,
        kind: parsed.kind,
        category: parsed.category,
        note: parsed.note,
        stage_id: parsed.stage_id,
        stage_name: parsed.stage_name,
        room_id: parsed.room_id,
        player_pos_mm: pos,
        player_yaw_deg: yaw_deg,
        camera_mode_raw: parsed.camera_mode,
        camera_mode,
        ots_shoulder,
        active_cutscene,
        options,
        panic_message: parsed.panic_message,
    })
}

fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn sanitize_ascii_single_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\n' | '\r' | '\t' => out.push(' '),
            '—' | '–' => out.push('-'),
            '‘' | '’' => out.push('\''),
            '“' | '”' => out.push('"'),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out.trim().to_string()
}

fn truncate_with_ellipsis(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let mut out: String = s.chars().take(keep).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests;
