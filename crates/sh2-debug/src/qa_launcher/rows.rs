//! Row builder and action types for the in-game `[4] QA LAUNCHER` Dev Console tab (`SH2-383`).

use std::path::PathBuf;

use crate::dev_assists::{DevPlaytestAssists, DEV_ASSIST_SPEED_LEVELS};
use crate::qa_tour::{QaTourPlaylistKind, QaTourSession, ALL_QA_TOUR_PLAYLISTS};

use super::{QaLauncherSection, QaLauncherState, QaSweepKind, ALL_QA_SWEEPS};

/// Semantic color tone for QA Launcher row badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QaBadgeTone {
    Muted,
    Accent,
    Green,
    Red,
    Cyan,
}

/// Action emitted when a tester activates a row in the `[4] QA LAUNCHER` tab.
#[derive(Debug, Clone, PartialEq)]
pub enum QaLauncherAction {
    /// Start (or restart) a guided QA tour playlist from Stop 1.
    StartTour(QaTourPlaylistKind),
    /// Advance active QA tour to the previous stop.
    TourPrev,
    /// Advance active QA tour to the next stop.
    TourNext,
    /// Jump directly to stop index `0..N` in the active QA tour.
    TourJumpStop(usize),
    /// Stop and clear the active QA tour session.
    TourStop,
    /// Re-scan `reports/` for newly created F10 playtest session folders.
    RefreshReproFolders,
    /// Load and boot into a `--repro` verification queue from the given session folder.
    StartReproQueue(PathBuf),
    /// Step active repro queue backward.
    ReproPrev,
    /// Step active repro queue forward.
    ReproNext,
    /// Stop and clear the active repro queue.
    ReproStop,
    /// Toggle Skeleton Key locked-door bypass (`SH2-380`).
    ToggleSkeletonKey,
    /// Set simulation speed multiplier (`1.0`, `2.0`, `3.0`, or `4.0`; `SH2-380`).
    SetSimSpeed(f32),
    /// Toggle God Mode invincibility (`SH2-380`).
    ToggleGodMode,
    /// Toggle 1-Hit Kill combat assist (`SH2-380`).
    ToggleOneHitKill,
    /// Jump active `DramaDemo` cutscene to the final ~2 seconds (`End`; `SH2-380`).
    CutsceneJumpToEnd,
    /// Launch a headless QA sweep asynchronously on a background worker thread (`SH2-381`/`SH2-382`).
    RunSweep(QaSweepKind),
}

/// Single interactive row rendered in the `[4] QA LAUNCHER` left pane.
#[derive(Debug, Clone, PartialEq)]
pub struct QaLauncherRow {
    /// Display text for the row.
    pub label: String,
    /// Optional right-aligned status pill (`[ACTIVE]`, `[ON]`, `[PASS 42/42]`, etc.).
    pub badge: Option<String>,
    /// Semantic color tone for [`Self::badge`].
    pub badge_tone: QaBadgeTone,
    /// Action executed when the row is clicked or activated via Enter/Gamepad Confirm.
    pub action: QaLauncherAction,
}

/// Compact read-only summary of an active `--repro` verification queue for the QA Launcher UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproActiveSummary {
    /// Source session folder or bundle path.
    pub source_path: PathBuf,
    /// 0-based current entry index.
    pub current_index: usize,
    /// Total entries in the queue.
    pub total_entries: usize,
    /// One-line banner summary (e.g. `REPRO [1/4] Stage 6 ap10`).
    pub banner_line: String,
    /// Short tester note for the active entry.
    pub current_note: String,
}

/// Read-only live runtime snapshot supplied to [`QaLauncherState::build_rows`] and `sh2-ui`.
#[derive(Debug, Clone)]
pub struct QaLauncherContext<'a> {
    /// Whether `--dev` / Developer Console mode is currently enabled.
    pub dev_enabled: bool,
    /// Active guided QA tour session, if any.
    pub active_tour: Option<&'a QaTourSession>,
    /// Active `--repro` queue summary, if any.
    pub active_repro: Option<ReproActiveSummary>,
    /// Current `--dev` playtest assists state.
    pub assists: &'a DevPlaytestAssists,
    /// Whether a real-time `DramaDemo` cutscene is currently playing.
    pub cutscene_active: bool,
}

impl QaLauncherState {
    /// Builds the ordered list of interactive rows for [`Self::active_section`].
    #[must_use]
    pub fn build_rows(&self, ctx: &QaLauncherContext<'_>) -> Vec<QaLauncherRow> {
        match self.active_section {
            QaLauncherSection::Tours => self.build_tour_rows(ctx),
            QaLauncherSection::Repro => self.build_repro_rows(ctx),
            QaLauncherSection::Assists => self.build_assist_rows(ctx),
            QaLauncherSection::Sweeps => self.build_sweep_rows(),
        }
    }

    fn build_tour_rows(&self, ctx: &QaLauncherContext<'_>) -> Vec<QaLauncherRow> {
        let mut rows = Vec::new();
        if let Some(tour) = ctx.active_tour {
            rows.push(QaLauncherRow {
                label: "Prev Stop  (PgUp / L1+R1+Left)".to_string(),
                badge: Some("[PREV]".to_string()),
                badge_tone: QaBadgeTone::Cyan,
                action: QaLauncherAction::TourPrev,
            });
            rows.push(QaLauncherRow {
                label: "Next Stop  (PgDn / L1+R1+Right)".to_string(),
                badge: Some("[NEXT]".to_string()),
                badge_tone: QaBadgeTone::Cyan,
                action: QaLauncherAction::TourNext,
            });
            rows.push(QaLauncherRow {
                label: format!("Stop Active Tour ({})", tour.playlist.display_name()),
                badge: Some("[STOP]".to_string()),
                badge_tone: QaBadgeTone::Red,
                action: QaLauncherAction::TourStop,
            });
            for (idx, stop) in tour.stops().iter().enumerate() {
                let is_cur = idx == tour.current_index;
                rows.push(QaLauncherRow {
                    label: format!(
                        "Stop {:02}/{:02}: {} (Stg {})",
                        idx + 1,
                        tour.len(),
                        stop.title,
                        stop.stage_id
                    ),
                    badge: is_cur.then(|| "[HERE]".to_string()),
                    badge_tone: QaBadgeTone::Green,
                    action: QaLauncherAction::TourJumpStop(idx),
                });
            }
        }

        let active_kind = ctx.active_tour.map(|t| t.playlist);
        for &kind in ALL_QA_TOUR_PLAYLISTS {
            let is_active = active_kind == Some(kind);
            rows.push(QaLauncherRow {
                label: format!(
                    "Playlist: {} ({} stops)",
                    kind.display_name(),
                    kind.stops().len()
                ),
                badge: Some(if is_active {
                    "[ACTIVE]".to_string()
                } else {
                    "[LAUNCH]".to_string()
                }),
                badge_tone: if is_active {
                    QaBadgeTone::Green
                } else {
                    QaBadgeTone::Accent
                },
                action: QaLauncherAction::StartTour(kind),
            });
        }
        rows
    }

    fn build_repro_rows(&self, ctx: &QaLauncherContext<'_>) -> Vec<QaLauncherRow> {
        let mut rows = vec![QaLauncherRow {
            label: format!("Refresh reports/ ({})", self.repro_root.display()),
            badge: Some("[SCAN]".to_string()),
            badge_tone: QaBadgeTone::Cyan,
            action: QaLauncherAction::RefreshReproFolders,
        }];

        if let Some(ref active) = ctx.active_repro {
            rows.push(QaLauncherRow {
                label: "Prev Repro Entry  (PgUp / LB+Select)".to_string(),
                badge: Some("[PREV]".to_string()),
                badge_tone: QaBadgeTone::Cyan,
                action: QaLauncherAction::ReproPrev,
            });
            rows.push(QaLauncherRow {
                label: "Next Repro Entry  (PgDn / RB+Select)".to_string(),
                badge: Some("[NEXT]".to_string()),
                badge_tone: QaBadgeTone::Cyan,
                action: QaLauncherAction::ReproNext,
            });
            rows.push(QaLauncherRow {
                label: format!(
                    "Stop Active Repro ({}/{})",
                    active.current_index + 1,
                    active.total_entries
                ),
                badge: Some("[STOP]".to_string()),
                badge_tone: QaBadgeTone::Red,
                action: QaLauncherAction::ReproStop,
            });
        }

        let active_path = ctx.active_repro.as_ref().map(|r| r.source_path.as_path());
        for folder in &self.repro_folders {
            let is_active = active_path == Some(folder.path.as_path());
            let plural = if folder.bundle_count == 1 {
                "bundle"
            } else {
                "bundles"
            };
            rows.push(QaLauncherRow {
                label: format!(
                    "Session {} ({} {plural})",
                    folder.label, folder.bundle_count
                ),
                badge: Some(if is_active {
                    "[ACTIVE]".to_string()
                } else {
                    "[LOAD]".to_string()
                }),
                badge_tone: if is_active {
                    QaBadgeTone::Green
                } else {
                    QaBadgeTone::Accent
                },
                action: QaLauncherAction::StartReproQueue(folder.path.clone()),
            });
        }
        rows
    }

    fn build_assist_rows(&self, ctx: &QaLauncherContext<'_>) -> Vec<QaLauncherRow> {
        let dev = ctx.dev_enabled;
        let skel = ctx.assists.skeleton_key_active(dev);
        let god = ctx.assists.god_mode_active(dev);
        let ohk = ctx.assists.one_hit_kill_active(dev);
        let speed = ctx.assists.sim_speed_multiplier;

        let mut rows = vec![QaLauncherRow {
            label: "Skeleton Key (Bypass Locked Doors)".to_string(),
            badge: Some(if skel { "[ON]" } else { "[OFF]" }.to_string()),
            badge_tone: if skel {
                QaBadgeTone::Green
            } else {
                QaBadgeTone::Muted
            },
            action: QaLauncherAction::ToggleSkeletonKey,
        }];

        for &mult in &DEV_ASSIST_SPEED_LEVELS {
            let active = (speed - mult).abs() < 0.05;
            let suffix = if (mult - 1.0).abs() < 0.05 {
                " (Vanilla 1:1)"
            } else {
                ""
            };
            rows.push(QaLauncherRow {
                label: format!("Sim Speed: {mult:.0}x{suffix}"),
                badge: Some(if active { "[ACTIVE]" } else { "[SET]" }.to_string()),
                badge_tone: if active {
                    QaBadgeTone::Accent
                } else {
                    QaBadgeTone::Muted
                },
                action: QaLauncherAction::SetSimSpeed(mult),
            });
        }

        rows.push(QaLauncherRow {
            label: "God Mode (Invincible / Full HP)  [F6]".to_string(),
            badge: Some(if god { "[ON]" } else { "[OFF]" }.to_string()),
            badge_tone: if god {
                QaBadgeTone::Green
            } else {
                QaBadgeTone::Muted
            },
            action: QaLauncherAction::ToggleGodMode,
        });
        rows.push(QaLauncherRow {
            label: "1-Hit Kill (Combat Assist)".to_string(),
            badge: Some(if ohk { "[ON]" } else { "[OFF]" }.to_string()),
            badge_tone: if ohk {
                QaBadgeTone::Red
            } else {
                QaBadgeTone::Muted
            },
            action: QaLauncherAction::ToggleOneHitKill,
        });
        rows.push(QaLauncherRow {
            label: "Cutscene Jump-to-End (~2s left)  [End]".to_string(),
            badge: Some(
                if ctx.cutscene_active {
                    "[JUMP]"
                } else {
                    "[NO CS]"
                }
                .to_string(),
            ),
            badge_tone: if ctx.cutscene_active {
                QaBadgeTone::Cyan
            } else {
                QaBadgeTone::Muted
            },
            action: QaLauncherAction::CutsceneJumpToEnd,
        });
        rows
    }

    fn build_sweep_rows(&self) -> Vec<QaLauncherRow> {
        ALL_QA_SWEEPS
            .iter()
            .map(|&kind| {
                let status = self.sweep_status(kind);
                QaLauncherRow {
                    label: format!("{} ({})", kind.label(), kind.cli_flag()),
                    badge: Some(status.badge()),
                    badge_tone: status.badge_tone(),
                    action: QaLauncherAction::RunSweep(kind),
                }
            })
            .collect()
    }
}
