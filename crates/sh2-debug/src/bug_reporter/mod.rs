//! In-engine one-key bug & crash reporting state machine (`SH2-43`).
//!
//! Pure data and state module with zero `wgpu`, `winit`, or rendering dependencies (`AGENTS.md` §1).
//! Designed for zero-friction playtesting: press `F10` (or `F8` when Dev Mode is off) to freeze
//! simulation, capture an unobstructed screenshot + full telemetry + recent log ring buffer,
//! type an optional 1-sentence note, and save a structured local bundle under `reports/`.

pub mod bundle;
pub mod log_buffer;
pub mod multipart;
pub mod sanitize;
pub mod telemetry;
pub mod upload;

use std::path::PathBuf;

pub use bundle::{
    resolve_reports_root, write_bug_report_bundle, write_crash_report_bundle, BugReportError,
    SavedBugReport, DEFAULT_REPORTS_DIR, SH2_REPORTS_DIR_ENV,
};
pub use log_buffer::{
    recent_log_lines, record_log_line, try_recent_log_lines, LogRingBuffer,
    LOG_RING_BUFFER_CAPACITY,
};
pub use multipart::encode_multipart_form;
pub use sanitize::{sanitize_logs, sanitize_telemetry, sanitize_text};
pub use telemetry::{
    cached_crash_telemetry, try_cached_crash_telemetry, update_cached_crash_telemetry,
    BugReportCategory, BugReportKind, BugReportTelemetry, UtcTimestamp,
};
pub use upload::{
    build_sanitized_payload, mark_pending_crash_upload, resolve_endpoint_url, resolve_ingest_token,
    resolve_public_key, resolve_reports_root_cross_platform, spawn_async_report_upload,
    spawn_pending_crash_sweep, validate_endpoint_url, EncryptedBundlePayload, ReportUploadConfig,
    UploadError, UploadOutcome, DEFAULT_REPORT_ENDPOINT_URL, PENDING_UPLOAD_MARKER,
    REPORT_TOKEN_FILENAME, SH2_REPORT_ENDPOINT_ENV, SH2_REPORT_PUBKEY_ENV, SH2_REPORT_TOKEN_ENV,
};

/// Maximum printable ASCII characters accepted in the 1-line playtest note input box.
pub const BUG_REPORT_MAX_NOTE_LEN: usize = 240;

/// Default duration (in seconds) that the post-save confirmation toast stays visible.
pub const BUG_REPORT_TOAST_DURATION_SECS: f32 = 3.5;

/// Interactive modal & toast state for the in-engine bug/playtest reporter (`SH2-43`).
#[derive(Debug, Clone)]
pub struct BugReporterModalState {
    /// Whether the note input modal is currently open (pausing gameplay simulation).
    pub is_open: bool,
    /// Current user-typed note text (pure printable ASCII).
    pub note_buffer: String,
    /// Caret insertion index inside [`Self::note_buffer`] (`0..=note_buffer.len()`).
    pub cursor_pos: usize,
    /// Selected subsystem category tag (cycled via `Tab`).
    pub category: BugReportCategory,
    /// Monotonic revision counter incremented on any visual state change to avoid idle redraws.
    pub dirty_revision: u64,
    /// Set to `true` on hotkey press so the renderer captures an unobstructed frame before
    /// drawing the modal overlay on the next present.
    pub pending_screenshot: bool,
    /// Dimensions (`width, height`) of the captured screenshot for the active modal, if ready.
    pub screenshot_dimensions: Option<(u32, u32)>,
    /// Telemetry snapshot frozen at the exact frame the reporter was triggered.
    pub telemetry_preview: Option<BugReportTelemetry>,
    /// Number of playtest reports saved during this application session.
    pub session_report_count: u32,
    /// Transient confirmation or error toast shown after saving a report.
    pub status_toast: Option<String>,
    /// Remaining visibility time for [`Self::status_toast`] in seconds.
    pub toast_remaining_secs: f32,
    /// Directory path of the most recently saved bundle.
    pub last_saved_dir: Option<PathBuf>,
    /// Optional homelab webhook endpoint URL (Phase 2; unused when `None`).
    pub webhook_url: Option<String>,
}

impl Default for BugReporterModalState {
    fn default() -> Self {
        Self::new()
    }
}

impl BugReporterModalState {
    /// Creates a closed [`BugReporterModalState`] with zero overhead while unused.
    #[must_use]
    pub fn new() -> Self {
        Self {
            is_open: false,
            note_buffer: String::new(),
            cursor_pos: 0,
            category: BugReportCategory::Rendering,
            dirty_revision: 0,
            pending_screenshot: false,
            screenshot_dimensions: None,
            telemetry_preview: None,
            session_report_count: 0,
            status_toast: None,
            toast_remaining_secs: 0.0,
            last_saved_dir: None,
            webhook_url: None,
        }
    }

    /// Marks the modal surface dirty so `sh2-ui` re-rasterizes on the next frame.
    pub fn mark_dirty(&mut self) {
        self.dirty_revision = self.dirty_revision.wrapping_add(1);
    }

    /// Opens the modal with a frozen telemetry snapshot and requests a clean frame screenshot.
    pub fn open(&mut self, telemetry: BugReportTelemetry) {
        self.is_open = true;
        self.note_buffer.clear();
        self.cursor_pos = 0;
        self.pending_screenshot = true;
        self.screenshot_dimensions = None;
        self.telemetry_preview = Some(telemetry);
        self.mark_dirty();
    }

    /// Cancels and closes the modal without saving.
    pub fn cancel(&mut self) {
        self.is_open = false;
        self.pending_screenshot = false;
        self.note_buffer.clear();
        self.cursor_pos = 0;
        self.screenshot_dimensions = None;
        self.telemetry_preview = None;
        self.mark_dirty();
    }

    /// Records that the unobstructed frame screenshot has been captured.
    pub fn set_screenshot_ready(&mut self, width: u32, height: u32) {
        self.pending_screenshot = false;
        self.screenshot_dimensions = Some((width, height));
        self.mark_dirty();
    }

    /// Inserts a printable ASCII character at [`Self::cursor_pos`] (clamped to
    /// [`BUG_REPORT_MAX_NOTE_LEN`]).
    pub fn push_char(&mut self, ch: char) {
        if !ch.is_ascii() || ch.is_ascii_control() {
            return;
        }
        if self.note_buffer.len() < BUG_REPORT_MAX_NOTE_LEN {
            let pos = self.cursor_pos.min(self.note_buffer.len());
            self.note_buffer.insert(pos, ch);
            self.cursor_pos = pos + 1;
            self.mark_dirty();
        }
    }

    /// Removes the character immediately before [`Self::cursor_pos`].
    pub fn backspace(&mut self) {
        let pos = self.cursor_pos.min(self.note_buffer.len());
        if pos > 0 {
            self.note_buffer.remove(pos - 1);
            self.cursor_pos = pos - 1;
            self.mark_dirty();
        }
    }

    /// Removes the character at [`Self::cursor_pos`] (`Delete` key).
    pub fn delete_forward(&mut self) {
        let pos = self.cursor_pos.min(self.note_buffer.len());
        if pos < self.note_buffer.len() {
            self.note_buffer.remove(pos);
            self.cursor_pos = pos;
            self.mark_dirty();
        }
    }

    /// Moves [`Self::cursor_pos`] one character left.
    pub fn move_cursor_left(&mut self) {
        let pos = self.cursor_pos.min(self.note_buffer.len());
        if pos > 0 {
            self.cursor_pos = pos - 1;
            self.mark_dirty();
        }
    }

    /// Moves [`Self::cursor_pos`] one character right.
    pub fn move_cursor_right(&mut self) {
        let pos = self.cursor_pos.min(self.note_buffer.len());
        if pos < self.note_buffer.len() {
            self.cursor_pos = pos + 1;
            self.mark_dirty();
        }
    }

    /// Moves [`Self::cursor_pos`] to the start of the note (`Home` key).
    pub fn move_cursor_home(&mut self) {
        if self.cursor_pos != 0 {
            self.cursor_pos = 0;
            self.mark_dirty();
        }
    }

    /// Moves [`Self::cursor_pos`] to the end of the note (`End` key).
    pub fn move_cursor_end(&mut self) {
        let end = self.note_buffer.len();
        if self.cursor_pos != end {
            self.cursor_pos = end;
            self.mark_dirty();
        }
    }

    /// Sets [`Self::cursor_pos`] directly (e.g., from a mouse click), clamping to valid bounds.
    pub fn set_cursor_pos(&mut self, pos: usize) {
        let clamped = pos.min(self.note_buffer.len());
        if self.cursor_pos != clamped {
            self.cursor_pos = clamped;
            self.mark_dirty();
        }
    }

    /// Selects a specific subsystem category (e.g., from clicking a category pill).
    pub fn set_category(&mut self, category: BugReportCategory) {
        if self.category != category {
            self.category = category;
            self.mark_dirty();
        }
    }

    /// Cycles the active subsystem category forward (`Tab`) or backward (`Shift+Tab`).
    pub fn cycle_category(&mut self, forward: bool) {
        self.category = if forward {
            self.category.next()
        } else {
            self.category.prev()
        };
        self.mark_dirty();
    }

    /// Finalizes the modal after saving a report and displays a confirmation toast.
    pub fn finish_saved(&mut self, saved: &SavedBugReport) {
        self.is_open = false;
        self.pending_screenshot = false;
        self.note_buffer.clear();
        self.cursor_pos = 0;
        self.screenshot_dimensions = None;
        self.telemetry_preview = None;
        self.session_report_count = self.session_report_count.saturating_add(1);
        self.last_saved_dir = Some(saved.bundle_dir.clone());
        let shot = match saved
            .screenshot_path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
        {
            Some("jpg" | "jpeg") => "+JPG",
            Some(_) => "+PNG",
            None => "no-IMG",
        };
        self.set_toast(
            format!(
                "SAVED #{} [{}]: {} ({})",
                self.session_report_count,
                self.category.label(),
                saved.report_id,
                shot
            ),
            BUG_REPORT_TOAST_DURATION_SECS,
        );
    }

    /// Displays a transient status/error toast banner for `duration_secs` seconds.
    pub fn set_toast(&mut self, msg: impl Into<String>, duration_secs: f32) {
        self.status_toast = Some(msg.into());
        self.toast_remaining_secs = duration_secs.max(0.5);
        self.mark_dirty();
    }

    /// Advances the transient toast countdown; clears the toast once expired.
    pub fn tick_toast(&mut self, dt_secs: f32) {
        if self.status_toast.is_some() {
            self.toast_remaining_secs -= dt_secs.max(0.0);
            if self.toast_remaining_secs <= 0.0 {
                self.status_toast = None;
                self.toast_remaining_secs = 0.0;
                self.mark_dirty();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_state_input_and_toast_lifecycle() {
        let mut state = BugReporterModalState::new();
        assert!(!state.is_open);

        state.open(BugReportTelemetry::default());
        assert!(state.is_open);
        assert!(state.pending_screenshot);

        state.set_screenshot_ready(1920, 1080);
        assert!(!state.pending_screenshot);
        assert_eq!(state.screenshot_dimensions, Some((1920, 1080)));

        for ch in "Fog seam".chars() {
            state.push_char(ch);
        }
        state.push_char('\n'); // control char ignored
        assert_eq!(state.note_buffer, "Fog seam");

        state.backspace();
        assert_eq!(state.note_buffer, "Fog sea");
        assert_eq!(state.cursor_pos, 7);

        // Move cursor to start and insert prefix, then test Delete/Arrow/set_cursor_pos
        state.move_cursor_home();
        assert_eq!(state.cursor_pos, 0);
        state.push_char('!');
        assert_eq!(state.note_buffer, "!Fog sea");
        assert_eq!(state.cursor_pos, 1);
        state.move_cursor_left();
        state.delete_forward();
        assert_eq!(state.note_buffer, "Fog sea");
        state.set_cursor_pos(3);
        state.push_char('_');
        assert_eq!(state.note_buffer, "Fog_ sea");
        state.move_cursor_end();
        assert_eq!(state.cursor_pos, 8);

        state.cycle_category(true);
        assert_eq!(state.category, BugReportCategory::Camera);

        state.set_toast("Saved!", 2.0);
        assert!(state.status_toast.is_some());
        state.tick_toast(1.0);
        assert!(state.status_toast.is_some());
        state.tick_toast(1.5);
        assert!(state.status_toast.is_none());
    }
}
