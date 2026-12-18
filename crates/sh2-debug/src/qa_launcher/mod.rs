//! In-game `--dev` QA Launcher state model, `reports/` session discovery, and sweep status
//! tracking (`SH2-383`).
//!
//! Pure, UI-independent state in `sh2-debug` (`AGENTS.md` §1); rendered by `sh2-ui::dev_console`
//! and wired to live `AppState` and background sweep workers in `sh2-app::dev_console_hud`.

mod rows;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use crate::bug_reporter::resolve_reports_root;
use crate::repro_queue::REPRO_TELEMETRY_FILENAME;

pub use rows::{
    QaBadgeTone, QaLauncherAction, QaLauncherContext, QaLauncherRow, ReproActiveSummary,
};

/// Sub-section inside the Dev Console `[4] QA LAUNCHER` tab (`SH2-383`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QaLauncherSection {
    /// Guided QA tour playlists (`SH2-379`), live stop picker, and Prev/Next/Stop controls.
    #[default]
    Tours,
    /// Auto-discovered `reports/YYYY-MM-DD/` F10 repro session folders (`SH2-378`).
    Repro,
    /// Interactive `--dev` speed-playtest assist toggles and cutscene jump-to-end (`SH2-380`).
    Assists,
    /// Asynchronous headless sweep runner for `--campaign-sweep`, `--ui-sweep`, `--enemy-sweep`
    /// (`SH2-381` & `SH2-382`).
    Sweeps,
}

/// All QA Launcher sub-sections in canonical left-to-right display order.
pub const ALL_QA_LAUNCHER_SECTIONS: &[QaLauncherSection] = &[
    QaLauncherSection::Tours,
    QaLauncherSection::Repro,
    QaLauncherSection::Assists,
    QaLauncherSection::Sweeps,
];

impl QaLauncherSection {
    /// Cycles forward (`Tours -> Repro -> Assists -> Sweeps -> Tours`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Tours => Self::Repro,
            Self::Repro => Self::Assists,
            Self::Assists => Self::Sweeps,
            Self::Sweeps => Self::Tours,
        }
    }

    /// Cycles backward (`Tours -> Sweeps -> Assists -> Repro -> Tours`).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Tours => Self::Sweeps,
            Self::Repro => Self::Tours,
            Self::Assists => Self::Repro,
            Self::Sweeps => Self::Assists,
        }
    }

    /// Short uppercase label rendered in the QA Launcher sub-tab strip.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tours => "TOURS",
            Self::Repro => "REPRO",
            Self::Assists => "ASSISTS",
            Self::Sweeps => "SWEEPS",
        }
    }
}

/// Automated headless QA sweep executable from the in-game Sweep Runner (`SH2-381` & `SH2-382`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QaSweepKind {
    /// `--campaign-sweep`: door/warp transitions, DramaDemo cutscene exits, progression flags.
    Campaign,
    /// `--ui-sweep`: UI screens, cutaways, and menu SFX contact sheets.
    Ui,
    /// `--enemy-sweep`: 6-frame enemy motion strips and gliding invariants.
    Enemy,
}

/// All sweep kinds in canonical display order.
pub const ALL_QA_SWEEPS: &[QaSweepKind] =
    &[QaSweepKind::Campaign, QaSweepKind::Ui, QaSweepKind::Enemy];

impl QaSweepKind {
    /// Canonical CLI flag corresponding to this sweep.
    #[must_use]
    pub const fn cli_flag(self) -> &'static str {
        match self {
            Self::Campaign => "--campaign-sweep",
            Self::Ui => "--ui-sweep",
            Self::Enemy => "--enemy-sweep",
        }
    }

    /// Short display title for the launcher row and status card.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Campaign => "Campaign Sweep",
            Self::Ui => "UI & Cutaway Sweep",
            Self::Enemy => "Enemy Motion Sweep",
        }
    }

    /// Concise summary of what this sweep verifies.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Campaign => "Doors, DramaDemo exits & progression flags",
            Self::Ui => "UI screens, cutaways & menu SFX galleries",
            Self::Enemy => "6-frame enemy motion strips & gliding check",
        }
    }

    /// Default output directory matching `CliArgs` defaults (`SH2-381` & `SH2-382`).
    #[must_use]
    pub const fn default_out_dir(self) -> &'static str {
        match self {
            Self::Campaign => "target/campaign_sweep",
            Self::Ui => "target/ui_sweep",
            Self::Enemy => "target/enemy_sweep",
        }
    }

    /// Parses a short sweep keyword (`campaign`, `ui`, `enemy`) for console commands.
    #[must_use]
    pub fn parse_keyword(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "campaign" | "camp" | "--campaign-sweep" => Some(Self::Campaign),
            "ui" | "cutaway" | "--ui-sweep" => Some(Self::Ui),
            "enemy" | "enemies" | "--enemy-sweep" => Some(Self::Enemy),
            _ => None,
        }
    }
}

/// Live execution status of a background headless QA sweep (`SH2-383`).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum QaSweepStatus {
    /// Never launched in this session.
    #[default]
    Idle,
    /// Currently executing on a background worker thread.
    Running {
        /// Output directory where `index.html` and `report.json` will be written.
        out_dir: PathBuf,
    },
    /// Completed cleanly (check `failed == 0` for full pass).
    Finished {
        /// Number of passing checks.
        passed: usize,
        /// Number of failing checks.
        failed: usize,
        /// Total checks executed (`passed + failed`).
        total: usize,
        /// Wall-clock runtime in seconds.
        elapsed_secs: f64,
        /// Path to the generated `index.html` report.
        report_html: PathBuf,
    },
    /// Sweep worker encountered a fatal setup or I/O error.
    Error {
        /// Human-readable failure reason.
        message: String,
    },
}

impl QaSweepStatus {
    /// Returns `true` while the sweep worker thread is actively executing.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    /// Compact badge text rendered on the sweep row and right-hand status card.
    #[must_use]
    pub fn badge(&self) -> String {
        match self {
            Self::Idle => "[IDLE]".to_string(),
            Self::Running { .. } => "[RUNNING...]".to_string(),
            Self::Finished {
                passed,
                failed,
                total,
                ..
            } => {
                if *failed == 0 {
                    format!("[PASS {passed}/{total}]")
                } else {
                    format!("[FAIL {failed}/{total}]")
                }
            }
            Self::Error { .. } => "[ERR]".to_string(),
        }
    }

    /// Semantic color tone for [`Self::badge`].
    #[must_use]
    pub const fn badge_tone(&self) -> QaBadgeTone {
        match self {
            Self::Idle => QaBadgeTone::Muted,
            Self::Running { .. } => QaBadgeTone::Accent,
            Self::Finished { failed, .. } => {
                if *failed == 0 {
                    QaBadgeTone::Green
                } else {
                    QaBadgeTone::Red
                }
            }
            Self::Error { .. } => QaBadgeTone::Red,
        }
    }

    /// Path to the generated `index.html` report if the sweep has finished.
    #[must_use]
    pub fn report_html_path(&self) -> Option<&Path> {
        match self {
            Self::Finished { report_html, .. } => Some(report_html.as_path()),
            _ => None,
        }
    }
}

/// Discovered `reports/YYYY-MM-DD/` session folder (or direct bundle folder) containing valid
/// `SH2-43` F10 playtest/crash bundles (`SH2-383`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproSessionFolder {
    /// Directory name (e.g. `"2026-12-18"`).
    pub label: String,
    /// Full path passed to [`crate::ReproQueue::load`].
    pub path: PathBuf,
    /// Number of valid `telemetry.json` bundles inside this folder.
    pub bundle_count: usize,
}

/// Scans `reports_root` (e.g. `reports/` or `$SH2_REPORTS_DIR`) for session folders containing
/// one or more `SH2-43` `telemetry.json` bundles, sorted newest-first by directory name.
#[must_use]
pub fn discover_repro_session_folders(reports_root: &Path) -> Vec<ReproSessionFolder> {
    let Ok(entries) = std::fs::read_dir(reports_root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let bundle_count = count_repro_bundles_in_dir(&path);
        if bundle_count == 0 {
            continue;
        }
        let label = entry.file_name().to_string_lossy().into_owned();
        found.push(ReproSessionFolder {
            label,
            path,
            bundle_count,
        });
    }
    // Reverse lexicographical sort puts newest `YYYY-MM-DD` session folders at the top.
    found.sort_by(|a, b| b.label.cmp(&a.label));
    found
}

fn count_repro_bundles_in_dir(dir: &Path) -> usize {
    if dir.join(REPRO_TELEMETRY_FILENAME).is_file() {
        return 1;
    }
    let Ok(children) = std::fs::read_dir(dir) else {
        return 0;
    };
    children
        .flatten()
        .filter(|child| {
            let p = child.path();
            p.is_dir() && p.join(REPRO_TELEMETRY_FILENAME).is_file()
        })
        .count()
}

/// Persistent state for the in-game `[4] QA LAUNCHER` Dev Console tab (`SH2-383`).
#[derive(Debug, Clone)]
pub struct QaLauncherState {
    /// Active sub-section (`Tours`, `Repro`, `Assists`, `Sweeps`).
    pub active_section: QaLauncherSection,
    /// Cached reports root directory used by [`Self::refresh_repro_folders`].
    pub repro_root: PathBuf,
    /// Auto-discovered `reports/YYYY-MM-DD/` folders containing valid F10 bundles.
    pub repro_folders: Vec<ReproSessionFolder>,
    /// Live status for `--campaign-sweep`.
    pub campaign_sweep: QaSweepStatus,
    /// Live status for `--ui-sweep`.
    pub ui_sweep: QaSweepStatus,
    /// Live status for `--enemy-sweep`.
    pub enemy_sweep: QaSweepStatus,
}

impl Default for QaLauncherState {
    fn default() -> Self {
        Self::new()
    }
}

impl QaLauncherState {
    /// Creates a new [`QaLauncherState`] without performing disk I/O until opened or refreshed.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_section: QaLauncherSection::Tours,
            repro_root: resolve_reports_root(),
            repro_folders: Vec::new(),
            campaign_sweep: QaSweepStatus::Idle,
            ui_sweep: QaSweepStatus::Idle,
            enemy_sweep: QaSweepStatus::Idle,
        }
    }

    /// Switches the active QA Launcher sub-section.
    pub fn set_section(&mut self, section: QaLauncherSection) {
        self.active_section = section;
    }

    /// Re-scans the configured reports root (`SH2_REPORTS_DIR` or `./reports`) for F10 session folders.
    pub fn refresh_repro_folders(&mut self) {
        self.repro_root = resolve_reports_root();
        self.repro_folders = discover_repro_session_folders(&self.repro_root);
    }

    /// Re-scans an explicit reports root directory (useful for deterministic unit tests).
    pub fn refresh_repro_folders_from(&mut self, root: &Path) {
        self.repro_root = root.to_path_buf();
        self.repro_folders = discover_repro_session_folders(root);
    }

    /// Returns the live status for the requested sweep kind.
    #[must_use]
    pub const fn sweep_status(&self, kind: QaSweepKind) -> &QaSweepStatus {
        match kind {
            QaSweepKind::Campaign => &self.campaign_sweep,
            QaSweepKind::Ui => &self.ui_sweep,
            QaSweepKind::Enemy => &self.enemy_sweep,
        }
    }

    /// Mutable access to the live status for the requested sweep kind.
    pub fn sweep_status_mut(&mut self, kind: QaSweepKind) -> &mut QaSweepStatus {
        match kind {
            QaSweepKind::Campaign => &mut self.campaign_sweep,
            QaSweepKind::Ui => &mut self.ui_sweep,
            QaSweepKind::Enemy => &mut self.enemy_sweep,
        }
    }

    /// Returns `true` if any background sweep worker is currently running.
    #[must_use]
    pub const fn any_sweep_running(&self) -> bool {
        self.campaign_sweep.is_running()
            || self.ui_sweep.is_running()
            || self.enemy_sweep.is_running()
    }
}
