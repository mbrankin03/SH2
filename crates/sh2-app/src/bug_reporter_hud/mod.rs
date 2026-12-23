//! Thin `sh2-app` runtime wiring for the `SH2-43` Playtest Bug & Crash Reporter.
//!
//! Coordinates telemetry collection (reusing [`crate::playtest_hud::build_playtest_snapshot`]),
//! unobstructed swapchain screenshot readback, local bundle persistence under `reports/`,
//! the `F10`/`F8` interactive note modal, and automatic unhandled-panic crash dumps.

pub(crate) mod capture;
pub(crate) mod input;
pub(crate) mod render;
pub(crate) mod tracing_layer;
pub(crate) mod upload_dispatch;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use sh2_debug::{
    recent_log_lines, update_cached_crash_telemetry, write_bug_report_bundle, BugReportCategory,
    BugReportKind, BugReportTelemetry, UploadOutcome, UtcTimestamp, BUG_REPORT_TOAST_DURATION_SECS,
    LOG_RING_BUFFER_CAPACITY,
};

use crate::state::AppState;

use self::capture::{encode_frame_jpeg, CapturedFrame, BUG_REPORT_JPEG_QUALITY};
use self::render::{BugReporterModalSurface, BugReporterToastSurface};

pub(crate) use self::input::{
    handle_bug_reporter_global_hotkey, handle_bug_reporter_key_event,
    handle_bug_reporter_mouse_click,
};
pub(crate) use self::render::render_bug_reporter_if_active;
pub(crate) use self::tracing_layer::{init_tracing_with_ring_buffer, install_crash_panic_hook};
pub(crate) use self::upload_dispatch::poll_pending_report_upload;

/// Throttle interval (`500 ms` = 2 Hz) for updating the global crash-hook telemetry cache.
const CRASH_TELEMETRY_CACHE_INTERVAL: Duration = Duration::from_millis(500);

/// Per-app runtime resources for the Playtest Bug Reporter (all GPU surfaces are lazy).
#[derive(Default)]
pub(crate) struct BugReporterHudState {
    pub modal_surface: Option<BugReporterModalSurface>,
    pub toast_surface: Option<BugReporterToastSurface>,
    pub captured_frame: Option<CapturedFrame>,
    pub last_crash_cache_update: Option<Instant>,
    pub modifiers: winit::keyboard::ModifiersState,
    pub pending_upload_rxs: Vec<mpsc::Receiver<UploadOutcome>>,
    pub crash_sweep_started: bool,
}

/// Collects a full [`BugReportTelemetry`] snapshot from live [`AppState`].
pub(crate) fn build_bug_report_telemetry(
    state: &AppState,
    kind: BugReportKind,
    category: BugReportCategory,
    note: String,
) -> BugReportTelemetry {
    let playtest_snap = crate::playtest_hud::build_playtest_snapshot(state);
    let now = UtcTimestamp::now();
    let prefix = match kind {
        BugReportKind::PlaytestNote => "note",
        BugReportKind::Crash => "crash",
    };

    let mut telemetry = BugReportTelemetry::from_playtest_snapshot(&playtest_snap);
    telemetry.report_id = format!("{prefix}_{}", now.compact());
    telemetry.timestamp_utc = now.iso8601();
    telemetry.kind = kind;
    telemetry.category = category;
    telemetry.note = note;

    // Player animation state
    telemetry.active_anim_index =
        Some(state.sim_core.animation.current_clip().start_frame as usize);
    telemetry.active_anim_frame = Some(state.sim_core.animation.relative_frame_offset());

    // Active cutscene / FMV label
    telemetry.active_cutscene = if let Some(ref session) = state.drama_demo_session {
        if session.player.locks_gameplay_input() {
            Some(format!(
                "DramaDemo(frame={:.1})",
                session.player.scene_frame
            ))
        } else {
            None
        }
    } else if state.fmv_session.is_some() {
        Some("FMV".to_string())
    } else {
        None
    };

    telemetry.active_test_room = format!("{:?}", state.active_test_room);
    telemetry.in_game_active = state.menu_ctrl.in_game_active;

    let adapter_info = state.render_ctx.adapter.get_info();
    telemetry.gpu_adapter = adapter_info.name;
    telemetry.gpu_driver = adapter_info.driver;
    telemetry.gpu_driver_info = adapter_info.driver_info;
    telemetry.wgpu_backend = format!("{:?}", adapter_info.backend);
    telemetry.window_size = [state.surface_config.width, state.surface_config.height];
    telemetry.options = state.menu_ctrl.options_menu.original_config.clone();
    #[cfg(feature = "dev-tools")]
    {
        telemetry.retail_parity = crate::retail_mirror_hud::build_retail_parity_bundle_data(state);
    }

    telemetry
}

/// Periodically refreshes the global crash-hook telemetry cache (~2 Hz) so sudden panics have
/// up-to-date room, coordinate, camera, fog, and GPU context with zero frame-time overhead.
pub(crate) fn maybe_refresh_crash_telemetry_cache(state: &mut AppState) {
    let now = Instant::now();
    if let Some(last) = state.bug_reporter_hud.last_crash_cache_update {
        if now.duration_since(last) < CRASH_TELEMETRY_CACHE_INTERVAL {
            return;
        }
    }
    state.bug_reporter_hud.last_crash_cache_update = Some(now);
    let snap = build_bug_report_telemetry(
        state,
        BugReportKind::Crash,
        BugReportCategory::Crash,
        String::new(),
    );
    update_cached_crash_telemetry(snap);
}

/// Opens the interactive Playtest Bug Reporter modal, freezing telemetry and queueing an
/// unobstructed swapchain screenshot capture on the current frame.
pub(crate) fn open_bug_reporter_modal(state: &mut AppState) {
    let telemetry = build_bug_report_telemetry(
        state,
        BugReportKind::PlaytestNote,
        state.bug_reporter.category,
        String::new(),
    );
    state.bug_reporter_hud.captured_frame = None;
    state.bug_reporter.open(telemetry);
    state.clear_held_gameplay_keys();
    state.sync_cursor_grab_for_camera();
    tracing::info!("[SH2-43 BugReporter] Modal OPEN (capturing unobstructed frame)");
}

/// Cancels and closes the interactive Playtest Bug Reporter modal without saving.
pub(crate) fn cancel_bug_reporter_modal(state: &mut AppState) {
    state.bug_reporter.cancel();
    state.bug_reporter_hud.captured_frame = None;
    state.bug_reporter_hud.modal_surface = None;
    state.clear_held_gameplay_keys();
    state.sync_cursor_grab_for_camera();
    tracing::info!("[SH2-43 BugReporter] Modal CANCELLED");
}

/// Saves the active modal's telemetry, note, recent log lines, and captured PNG screenshot to
/// `reports/<YYYY-MM-DD>/<report_id>/` and appends to `playtest_notes.md`.
pub(crate) fn submit_active_bug_report(state: &mut AppState) {
    let note = state.bug_reporter.note_buffer.trim().to_string();
    let category = state.bug_reporter.category;

    let mut telemetry = state
        .bug_reporter
        .telemetry_preview
        .clone()
        .unwrap_or_else(|| {
            build_bug_report_telemetry(state, BugReportKind::PlaytestNote, category, note.clone())
        });
    telemetry.category = category;
    telemetry.note = note;

    let img_bytes = state
        .bug_reporter_hud
        .captured_frame
        .as_ref()
        .and_then(
            |frame| match encode_frame_jpeg(frame, BUG_REPORT_JPEG_QUALITY) {
                Ok(bytes) => Some(bytes),
                Err(err) => {
                    tracing::warn!("[SH2-43 BugReporter] JPEG encode failed: {err}");
                    None
                }
            },
        );

    let logs = recent_log_lines(LOG_RING_BUFFER_CAPACITY);
    let reports_root = self::upload_dispatch::resolve_platform_reports_root();
    match write_bug_report_bundle(&reports_root, &telemetry, &logs, img_bytes.as_deref()) {
        Ok(saved) => {
            tracing::info!(
                "[SH2-43 BugReporter] Saved playtest bundle to {}",
                saved.bundle_dir.display()
            );
            state.bug_reporter.finish_saved(&saved);
            self::upload_dispatch::maybe_dispatch_async_upload(
                state, saved, telemetry, logs, img_bytes,
            );
        }
        Err(err) => {
            tracing::error!("[SH2-43 BugReporter] Failed to save report bundle: {err}");
            state.bug_reporter.cancel();
            state.bug_reporter.set_toast(
                format!("SAVE FAILED: {err}"),
                BUG_REPORT_TOAST_DURATION_SECS,
            );
        }
    }

    state.bug_reporter_hud.captured_frame = None;
    state.bug_reporter_hud.modal_surface = None;
    state.clear_held_gameplay_keys();
    state.sync_cursor_grab_for_camera();
}

/// Saves a quick telemetry+logs playtest bundle directly from the Dev Console `report <note>`
/// command, or opens the modal if no inline note was provided.
pub(crate) fn handle_dev_console_report_command(state: &mut AppState, inline_note: Option<String>) {
    let Some(note) = inline_note.filter(|s| !s.trim().is_empty()) else {
        state.dev_console.is_open = false;
        state.dev_console_surface = None;
        open_bug_reporter_modal(state);
        return;
    };

    let telemetry = build_bug_report_telemetry(
        state,
        BugReportKind::PlaytestNote,
        state.bug_reporter.category,
        note,
    );
    let logs = recent_log_lines(LOG_RING_BUFFER_CAPACITY);
    let reports_root = self::upload_dispatch::resolve_platform_reports_root();
    match write_bug_report_bundle(&reports_root, &telemetry, &logs, None) {
        Ok(saved) => {
            state.bug_reporter.finish_saved(&saved);
            state.dev_console.push_log(format!(
                "Saved playtest report -> {}",
                saved.bundle_dir.display()
            ));
            self::upload_dispatch::maybe_dispatch_async_upload(state, saved, telemetry, logs, None);
        }
        Err(err) => {
            state
                .dev_console
                .push_log(format!("ERR saving playtest report: {err}"));
        }
    }
}
