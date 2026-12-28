//! Thin `sh2-app` runtime wiring for the in-game `[4] QA LAUNCHER` tab (`SH2-383`):
//! - Executes [`QaLauncherAction`] against `qa_tour_hud`, `repro_hud`, `dev_assists`, and background sweeps
//! - Runs `--campaign-sweep`, `--ui-sweep`, and `--enemy-sweep` on named background worker threads
//! - Routes mouse click, scroll wheel, and gamepad navigation into the open Developer Console GUI.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::mpsc::{self, Receiver, Sender};

use winit::event::MouseButton;

use sh2_core::GamepadSnapshot;
use sh2_debug::{
    DevCommand, DevConsoleState, DevConsoleTab, QaLauncherAction, QaLauncherContext,
    QaLauncherSection, QaLauncherState, QaSweepKind, QaSweepStatus, QaTourPlaylistKind,
    QaTourSession,
};
use sh2_ui::menu::MenuNavAction;
use sh2_ui::{
    hit_test_dev_console, window_to_dev_console_coords, DevConsoleHitTarget,
    DEV_CONSOLE_QA_VISIBLE_ROWS, DEV_CONSOLE_VISIBLE_ROWS,
};

use crate::stage_sweep::{
    run_campaign_sweep, run_enemy_sweep, run_ui_sweep, CampaignSweepConfig, EnemySweepConfig,
    UiSweepConfig,
};
use crate::state::AppState;

use super::exec::execute_dev_command;

/// Owns [`QaLauncherState`] plus the non-blocking background sweep worker channel (`SH2-383`).
pub(crate) struct QaLauncherRuntime {
    pub launcher: QaLauncherState,
    tx: Option<Sender<(QaSweepKind, QaSweepStatus)>>,
    rx: Option<Receiver<(QaSweepKind, QaSweepStatus)>>,
}

impl Default for QaLauncherRuntime {
    fn default() -> Self {
        Self {
            launcher: QaLauncherState::new(),
            tx: None,
            rx: None,
        }
    }
}

impl QaLauncherRuntime {
    /// Spawns a background worker thread to run `kind` asynchronously, returning its output
    /// directory on launch or an error if that sweep is already running.
    pub(crate) fn start_sweep(&mut self, kind: QaSweepKind) -> Result<PathBuf, &'static str> {
        if self.launcher.sweep_status(kind).is_running() {
            return Err("Sweep is already running in the background.");
        }
        let out_dir = PathBuf::from(kind.default_out_dir());
        if self.tx.is_none() || self.rx.is_none() {
            let (tx, rx) = mpsc::channel();
            self.tx = Some(tx);
            self.rx = Some(rx);
        }
        let Some(tx) = self.tx.clone() else {
            return Err("Failed to initialize sweep worker channel.");
        };

        *self.launcher.sweep_status_mut(kind) = QaSweepStatus::Running {
            out_dir: out_dir.clone(),
        };

        let worker_out = out_dir.clone();
        let thread_name = format!("sh2-qa-sweep-{}", kind.cli_flag().trim_start_matches('-'));
        let spawn_res = std::thread::Builder::new()
            .name(thread_name)
            .spawn(move || {
                let status = run_sweep_blocking(kind, worker_out);
                let _ = tx.send((kind, status));
            });

        if let Err(err) = spawn_res {
            *self.launcher.sweep_status_mut(kind) = QaSweepStatus::Error {
                message: format!("Failed to spawn sweep thread: {err}"),
            };
            return Err("Failed to spawn background sweep thread.");
        }
        Ok(out_dir)
    }

    /// Drains any completed background sweeps non-blockingly and updates status badges + console log.
    pub(crate) fn poll_completed_sweeps(&mut self, dev_console: &mut DevConsoleState) {
        let Some(ref rx) = self.rx else {
            return;
        };
        let mut updated = false;
        while let Ok((kind, status)) = rx.try_recv() {
            let log_line = match &status {
                QaSweepStatus::Finished {
                    passed,
                    failed,
                    total,
                    elapsed_secs,
                    report_html,
                } => {
                    let verdict = if *failed == 0 { "PASS" } else { "FAIL" };
                    format!(
                        "[Sweep] {} {verdict} ({passed}/{total}, {elapsed_secs:.1}s) -> {}",
                        kind.label(),
                        report_html.display()
                    )
                }
                QaSweepStatus::Error { message } => {
                    format!("ERR: [Sweep] {} failed: {message}", kind.label())
                }
                _ => format!("[Sweep] {} updated.", kind.label()),
            };
            *self.launcher.sweep_status_mut(kind) = status;
            dev_console.push_log(log_line);
            updated = true;
        }
        if updated {
            dev_console.mark_dirty();
        }
    }
}

fn run_sweep_blocking(kind: QaSweepKind, out_dir: PathBuf) -> QaSweepStatus {
    let report_html = out_dir.join("index.html");
    match kind {
        QaSweepKind::Campaign => {
            let cfg = CampaignSweepConfig {
                out_dir,
                enable_gpu_check: false,
            };
            match run_campaign_sweep(&cfg) {
                Ok(s) => {
                    let passed =
                        s.doors.passed_count + s.cutscenes.passed_count + s.flags.passed_count;
                    let failed = s.total_failed();
                    QaSweepStatus::Finished {
                        passed,
                        failed,
                        total: passed + failed,
                        elapsed_secs: s.elapsed_seconds,
                        report_html,
                    }
                }
                Err(message) => QaSweepStatus::Error { message },
            }
        }
        QaSweepKind::Ui => {
            let cfg = UiSweepConfig {
                out_dir,
                ..UiSweepConfig::default()
            };
            match run_ui_sweep(&cfg) {
                Ok(s) => {
                    let passed = s.passed_variants + s.passed_sfx_checks;
                    let failed = s.flagged_variants + s.failed_sfx_checks;
                    QaSweepStatus::Finished {
                        passed,
                        failed,
                        total: passed + failed,
                        elapsed_secs: s.elapsed_seconds,
                        report_html,
                    }
                }
                Err(message) => QaSweepStatus::Error { message },
            }
        }
        QaSweepKind::Enemy => {
            let cfg = EnemySweepConfig {
                out_dir,
                ..EnemySweepConfig::default()
            };
            match run_enemy_sweep(&cfg) {
                Ok(s) => QaSweepStatus::Finished {
                    passed: s.passed_clips,
                    failed: s.flagged_clips,
                    total: s.total_clips,
                    elapsed_secs: s.elapsed_seconds,
                    report_html,
                },
                Err(message) => QaSweepStatus::Error { message },
            }
        }
    }
}

/// Builds a read-only [`QaLauncherContext`] snapshot from live [`AppState`].
pub(crate) fn build_qa_launcher_context(state: &AppState) -> QaLauncherContext<'_> {
    QaLauncherContext {
        dev_enabled: state.dev_console.enabled,
        active_tour: state.qa_tour.as_ref(),
        active_repro: state.repro_hud.active_summary(),
        assists: &state.dev_assists,
        cutscene_active: state.drama_demo_session.is_some(),
    }
}

/// Returns the active list row count and visible row count for the current Dev Console tab.
pub(crate) fn active_console_list_metrics(state: &AppState) -> (usize, usize) {
    if state.dev_console.active_tab == DevConsoleTab::QaLauncher {
        let ctx = build_qa_launcher_context(state);
        let len = state.qa_launcher.launcher.build_rows(&ctx).len();
        (len, DEV_CONSOLE_QA_VISIBLE_ROWS)
    } else {
        (
            state.dev_console.current_list_len(),
            DEV_CONSOLE_VISIBLE_ROWS,
        )
    }
}

/// Activates the currently highlighted row on `[4] QA LAUNCHER`.
pub(crate) fn activate_selected_qa_row(state: &mut AppState) {
    let action = {
        let ctx = build_qa_launcher_context(state);
        let rows = state.qa_launcher.launcher.build_rows(&ctx);
        rows.get(state.dev_console.selected_index)
            .map(|r| r.action.clone())
    };
    if let Some(action) = action {
        execute_qa_launcher_action(state, action);
    }
}

/// Switches QA Launcher sub-section and resets list selection/scroll cleanly.
pub(crate) fn set_qa_launcher_section(state: &mut AppState, section: QaLauncherSection) {
    if section == QaLauncherSection::Repro {
        state.qa_launcher.launcher.refresh_repro_folders();
    }
    state.qa_launcher.launcher.set_section(section);
    state.dev_console.selected_index = 0;
    state.dev_console.scroll_offset = 0;
    state.dev_console.mark_dirty();
}

/// Executes a [`QaLauncherAction`] against live [`AppState`].
pub(crate) fn execute_qa_launcher_action(state: &mut AppState, action: QaLauncherAction) {
    match action {
        QaLauncherAction::StartTour(kind) => {
            state.qa_tour = Some(QaTourSession::new(kind));
            crate::qa_tour_hud::load_current_qa_tour_stop(state);
            state.dev_console.push_log(format!(
                "[QA Tour] Started '{}' ({} stops).",
                kind.display_name(),
                kind.stops().len()
            ));
        }
        QaLauncherAction::TourPrev => {
            if let Some(ref mut tour) = state.qa_tour {
                tour.prev();
                crate::qa_tour_hud::load_current_qa_tour_stop(state);
            }
        }
        QaLauncherAction::TourNext => {
            if let Some(ref mut tour) = state.qa_tour {
                tour.next();
                crate::qa_tour_hud::load_current_qa_tour_stop(state);
            }
        }
        QaLauncherAction::TourJumpStop(idx) => {
            let jumped = state
                .qa_tour
                .as_mut()
                .is_some_and(|tour| tour.jump(idx).is_some());
            if jumped {
                crate::qa_tour_hud::load_current_qa_tour_stop(state);
            }
        }
        QaLauncherAction::TourStop => {
            state.qa_tour = None;
            state.qa_tour_surface = None;
            state.qa_tour_pending_post_load = false;
            state.qa_tour_pending_cutscene_fade_in = false;
            state.dev_console.push_log("[QA Tour] Stopped active tour.");
        }
        QaLauncherAction::RefreshReproFolders => {
            state.qa_launcher.launcher.refresh_repro_folders();
            let count = state.qa_launcher.launcher.repro_folders.len();
            state.dev_console.push_log(format!(
                "[Repro] Found {count} session folder(s) under {}.",
                state.qa_launcher.launcher.repro_root.display()
            ));
        }
        QaLauncherAction::StartReproQueue(path) => {
            match crate::repro_hud::load_repro_queue_from_path(state, &path) {
                Ok(count) => {
                    state.dev_console.is_open = false;
                    state.dev_console_surface = None;
                    state.clear_held_gameplay_keys();
                    state.sync_cursor_grab_for_camera();
                    state.dev_console.push_log(format!(
                        "[Repro] Loaded {count} bundle(s) from {}.",
                        path.display()
                    ));
                }
                Err(err) => {
                    state.dev_console.push_log(format!("ERR: [Repro] {err}"));
                }
            }
        }
        QaLauncherAction::ReproPrev => {
            crate::repro_hud::step_repro_queue(state, false);
            state.dev_console.is_open = false;
            state.dev_console_surface = None;
            state.sync_cursor_grab_for_camera();
        }
        QaLauncherAction::ReproNext => {
            crate::repro_hud::step_repro_queue(state, true);
            state.dev_console.is_open = false;
            state.dev_console_surface = None;
            state.sync_cursor_grab_for_camera();
        }
        QaLauncherAction::ReproStop => {
            state.repro_hud.clear();
            state
                .dev_console
                .push_log("[Repro] Stopped active repro queue.");
        }
        QaLauncherAction::ToggleSkeletonKey => {
            execute_dev_command(state, DevCommand::SkeletonKey(None));
        }
        QaLauncherAction::SetSimSpeed(mult) => {
            execute_dev_command(state, DevCommand::Speed(Some(mult)));
        }
        QaLauncherAction::ToggleGodMode => {
            execute_dev_command(state, DevCommand::GodMode(None));
        }
        QaLauncherAction::ToggleOneHitKill => {
            execute_dev_command(state, DevCommand::OneHitKill(None));
        }
        QaLauncherAction::CutsceneJumpToEnd => {
            execute_dev_command(state, DevCommand::CutsceneEnd);
        }
        QaLauncherAction::RunSweep(kind) => match state.qa_launcher.start_sweep(kind) {
            Ok(out_dir) => {
                state.dev_console.push_log(format!(
                    "[Sweep] Started {} in background -> {}/index.html",
                    kind.label(),
                    out_dir.display()
                ));
            }
            Err(err) => {
                state
                    .dev_console
                    .push_log(format!("ERR: [Sweep] {}: {err}", kind.label()));
            }
        },
    }
    let (len, vis) = active_console_list_metrics(state);
    state.dev_console.clamp_selection(len, vis);
    state.dev_console.mark_dirty();
}

/// Handles typed `tour <arg>` console commands.
pub(crate) fn execute_tour_text_command(state: &mut AppState, arg: &str) {
    match arg.trim().to_ascii_lowercase().as_str() {
        "next" => execute_qa_launcher_action(state, QaLauncherAction::TourNext),
        "prev" => execute_qa_launcher_action(state, QaLauncherAction::TourPrev),
        "stop" | "off" => execute_qa_launcher_action(state, QaLauncherAction::TourStop),
        other => match QaTourPlaylistKind::from_str(other) {
            Ok(kind) => execute_qa_launcher_action(state, QaLauncherAction::StartTour(kind)),
            Err(err) => state.dev_console.push_log(format!("ERR: {err}")),
        },
    }
}

/// Handles typed `repro <arg>` console commands.
pub(crate) fn execute_repro_text_command(state: &mut AppState, arg: &str) {
    match arg.trim().to_ascii_lowercase().as_str() {
        "next" => execute_qa_launcher_action(state, QaLauncherAction::ReproNext),
        "prev" => execute_qa_launcher_action(state, QaLauncherAction::ReproPrev),
        "stop" | "off" => execute_qa_launcher_action(state, QaLauncherAction::ReproStop),
        "refresh" => execute_qa_launcher_action(state, QaLauncherAction::RefreshReproFolders),
        _ => execute_qa_launcher_action(
            state,
            QaLauncherAction::StartReproQueue(PathBuf::from(arg.trim())),
        ),
    }
}

/// Handles left mouse clicks inside the open Developer Console GUI (tabs, QA sub-tabs, rows).
pub(crate) fn handle_dev_console_mouse_click(
    state: &mut AppState,
    button: MouseButton,
    pressed: bool,
) -> bool {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return false;
    }
    if !pressed || button != MouseButton::Left {
        return true;
    }
    let Some((mx, my)) = state.last_cursor_pos else {
        return true;
    };
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let Some((lx, ly)) = window_to_dev_console_coords(mx as f32, my as f32, win_w, win_h) else {
        return true;
    };
    let (list_len, vis_rows) = active_console_list_metrics(state);
    let Some(target) = hit_test_dev_console(&state.dev_console, list_len, lx, ly) else {
        return true;
    };

    match target {
        DevConsoleHitTarget::MainTab(tab) => {
            if tab == DevConsoleTab::QaLauncher {
                state.qa_launcher.launcher.refresh_repro_folders();
            }
            state.dev_console.set_tab(tab);
        }
        DevConsoleHitTarget::QaSection(sec) => {
            set_qa_launcher_section(state, sec);
        }
        DevConsoleHitTarget::ListRow(row_idx) => {
            state.dev_console.selected_index = row_idx;
            state.dev_console.clamp_selection(list_len, vis_rows);
            state.dev_console.mark_dirty();
            if state.dev_console.active_tab == DevConsoleTab::QaLauncher {
                activate_selected_qa_row(state);
            } else if let Some(res) = state.dev_console.submit() {
                match res {
                    Ok(cmd) => execute_dev_command(state, cmd),
                    Err(err) => state.dev_console.push_log(format!("ERR: {err}")),
                }
            }
        }
    }
    true
}

/// Handles mouse wheel scrolling inside the open Developer Console GUI.
pub(crate) fn handle_dev_console_mouse_wheel(state: &mut AppState, delta_lines: f32) -> bool {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return false;
    }
    let step = if delta_lines > 0.0 { -1 } else { 1 };
    let (list_len, vis_rows) = active_console_list_metrics(state);
    state
        .dev_console
        .move_selection_with_len(step, vis_rows, list_len);
    true
}

/// Routes gamepad navigation (`D-Pad`/`Stick` Up/Down/Left/Right, `L1`/`R1` main tabs,
/// `Cross` Confirm, `Circle` Close) into the open Developer Console GUI (`SH2-383`).
pub(crate) fn handle_dev_console_gamepad(state: &mut AppState, gp: &GamepadSnapshot, dt_sec: f32) {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return;
    }

    if gp.l1_triggered {
        state.dev_console.cycle_tab_prev();
        if state.dev_console.active_tab == DevConsoleTab::QaLauncher {
            state.qa_launcher.launcher.refresh_repro_folders();
        }
        return;
    }
    if gp.r1_triggered {
        state.dev_console.cycle_tab();
        if state.dev_console.active_tab == DevConsoleTab::QaLauncher {
            state.qa_launcher.launcher.refresh_repro_folders();
        }
        return;
    }

    let (list_len, vis_rows) = active_console_list_metrics(state);
    for nav in state.pad_menu_repeat.step(gp, dt_sec) {
        match nav {
            MenuNavAction::Up => state
                .dev_console
                .move_selection_with_len(-1, vis_rows, list_len),
            MenuNavAction::Down => state
                .dev_console
                .move_selection_with_len(1, vis_rows, list_len),
            MenuNavAction::Left if state.dev_console.active_tab == DevConsoleTab::QaLauncher => {
                let prev = state.qa_launcher.launcher.active_section.prev();
                set_qa_launcher_section(state, prev);
            }
            MenuNavAction::Right if state.dev_console.active_tab == DevConsoleTab::QaLauncher => {
                let next = state.qa_launcher.launcher.active_section.next();
                set_qa_launcher_section(state, next);
            }
            _ => {}
        }
    }

    if gp.action_triggered {
        if state.dev_console.active_tab == DevConsoleTab::QaLauncher {
            activate_selected_qa_row(state);
        } else if let Some(res) = state.dev_console.submit() {
            match res {
                Ok(cmd) => execute_dev_command(state, cmd),
                Err(err) => state.dev_console.push_log(format!("ERR: {err}")),
            }
        }
    } else if gp.cancel_triggered {
        state.dev_console.is_open = false;
        state.dev_console_surface = None;
        state.dev_console.mark_dirty();
        state.clear_held_gameplay_keys();
        state.sync_cursor_grab_for_camera();
    }
}
