//! Thin `sh2-app` runtime wiring for `SH2-313` strictly opt-in E2E-encrypted report uploads.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use sh2_core::config::DebugOptions;
use sh2_debug::{
    resolve_endpoint_url, resolve_ingest_token, resolve_public_key,
    resolve_reports_root_cross_platform, spawn_async_report_upload, spawn_pending_crash_sweep,
    BugReportTelemetry, ReportUploadConfig, SavedBugReport, UploadOutcome,
    BUG_REPORT_TOAST_DURATION_SECS,
};

use crate::save_paths::{android_external_data_dir, android_files_dir};
use crate::state::AppState;

/// Lock-free flag read by the `panic = "abort"` crash hook to decide whether to write `.pending_upload`.
static CRASH_UPLOAD_OPTED_IN: AtomicBool = AtomicBool::new(false);

/// Updates the lock-free crash-upload opt-in flag from `DebugOptions`.
pub(crate) fn sync_crash_upload_opt_in(debug: &DebugOptions) {
    CRASH_UPLOAD_OPTED_IN.store(debug.crash_upload_enabled, Ordering::Relaxed);
}

/// Returns whether the player explicitly opted into next-launch crash dump uploads.
#[must_use]
pub(crate) fn is_crash_upload_opted_in() -> bool {
    CRASH_UPLOAD_OPTED_IN.load(Ordering::Relaxed)
}

/// Resolves a writable `reports/` root across Linux, macOS, Windows, and Android.
#[must_use]
pub(crate) fn resolve_platform_reports_root() -> PathBuf {
    let android_dir = android_external_data_dir().or_else(android_files_dir);
    resolve_reports_root_cross_platform(android_dir)
}

/// Builds a [`ReportUploadConfig`] from active `DebugOptions`, env vars, and `report_token.txt`.
/// Returns `None` if either the ingest token or the `age` X25519 public key is not configured.
#[must_use]
pub(crate) fn build_upload_config(debug: &DebugOptions) -> Option<ReportUploadConfig> {
    let config_dir = android_external_data_dir().or_else(android_files_dir);
    let token = resolve_ingest_token(config_dir)?;
    let public_key = resolve_public_key(debug.report_public_key.as_deref())?;
    let endpoint_url = resolve_endpoint_url(debug.report_endpoint_url.as_deref());

    Some(ReportUploadConfig {
        endpoint_url,
        token,
        public_key,
        tester_name: debug.report_tester_name.clone(),
        keep_local_after_upload: debug.keep_local_reports_after_upload,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        build_sha: option_env!("SH2_GIT_SHA").map(String::from),
    })
}

/// Dispatches an asynchronous background upload for `saved` if the player opted in.
pub(crate) fn maybe_dispatch_async_upload(
    state: &mut AppState,
    saved: SavedBugReport,
    telemetry: BugReportTelemetry,
    logs: Vec<String>,
    screenshot_bytes: Option<Vec<u8>>,
) {
    let debug = &state.menu_ctrl.options_menu.original_config.debug;
    if !debug.report_upload_enabled {
        return;
    }
    let Some(cfg) = build_upload_config(debug) else {
        tracing::warn!(
            "[SH2-313] Report upload enabled, but SH2_REPORT_TOKEN or SH2_REPORT_PUBKEY is missing; kept local only"
        );
        state.bug_reporter.set_toast(
            "SAVED LOCALLY (SET TOKEN & PUBKEY TO UPLOAD)",
            BUG_REPORT_TOAST_DURATION_SECS,
        );
        return;
    };

    let rx = spawn_async_report_upload(saved, telemetry, logs, screenshot_bytes, cfg);
    state.bug_reporter_hud.pending_upload_rx = Some(rx);
}

/// Polls any in-flight background upload and triggers the one-time next-launch crash sweep.
pub(crate) fn poll_pending_report_upload(state: &mut AppState) {
    let debug = &state.menu_ctrl.options_menu.original_config.debug;
    sync_crash_upload_opt_in(debug);

    if !state.bug_reporter_hud.crash_sweep_started {
        state.bug_reporter_hud.crash_sweep_started = true;
        if debug.crash_upload_enabled {
            if let Some(cfg) = build_upload_config(debug) {
                let root = resolve_platform_reports_root();
                spawn_pending_crash_sweep(root, cfg);
            }
        }
    }

    let Some(ref rx) = state.bug_reporter_hud.pending_upload_rx else {
        return;
    };
    match rx.try_recv() {
        Ok(UploadOutcome::Uploaded {
            report_id,
            local_deleted,
        }) => {
            let short_id: String = report_id.chars().take(8).collect();
            let suffix = if local_deleted { " (LOCAL PRUNED)" } else { "" };
            tracing::info!("[SH2-313] Uploaded report #{report_id}{suffix}");
            state.bug_reporter.set_toast(
                format!("UPLOADED #{short_id}{suffix}"),
                BUG_REPORT_TOAST_DURATION_SECS,
            );
            state.bug_reporter_hud.pending_upload_rx = None;
        }
        Ok(UploadOutcome::Failed(err)) => {
            tracing::warn!("[SH2-313] Report upload failed (preserved locally): {err}");
            state.bug_reporter.set_toast(
                "SAVED LOCALLY (UPLOAD FAILED)",
                BUG_REPORT_TOAST_DURATION_SECS,
            );
            state.bug_reporter_hud.pending_upload_rx = None;
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => {}
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            state.bug_reporter_hud.pending_upload_rx = None;
        }
    }
}
