use std::path::PathBuf;

use crate::dev_assists::DevPlaytestAssists;
use crate::qa_tour::{QaTourPlaylistKind, QaTourSession, ALL_QA_TOUR_PLAYLISTS};

use super::*;

#[test]
fn qa_launcher_section_cycles_both_directions() {
    let mut s = QaLauncherSection::Tours;
    s = s.next();
    assert_eq!(s, QaLauncherSection::Repro);
    s = s.next();
    assert_eq!(s, QaLauncherSection::Assists);
    s = s.next();
    assert_eq!(s, QaLauncherSection::Sweeps);
    s = s.next();
    assert_eq!(s, QaLauncherSection::Tours);

    assert_eq!(QaLauncherSection::Tours.prev(), QaLauncherSection::Sweeps);
    assert_eq!(QaLauncherSection::Sweeps.prev(), QaLauncherSection::Assists);
    assert_eq!(QaLauncherSection::Assists.prev(), QaLauncherSection::Repro);
    assert_eq!(QaLauncherSection::Repro.prev(), QaLauncherSection::Tours);
}

#[test]
fn tours_section_lists_all_11_playlists_and_live_controls_when_active() {
    let launcher = QaLauncherState::new();
    let assists = DevPlaytestAssists::default();
    let idle_ctx = QaLauncherContext {
        dev_enabled: true,
        active_tour: None,
        active_repro: None,
        assists: &assists,
        cutscene_active: false,
    };

    let idle_rows = launcher.build_rows(&idle_ctx);
    assert_eq!(idle_rows.len(), ALL_QA_TOUR_PLAYLISTS.len());
    assert_eq!(
        idle_rows[0].action,
        QaLauncherAction::StartTour(QaTourPlaylistKind::Campaign)
    );
    assert_eq!(
        idle_rows[9].action,
        QaLauncherAction::StartTour(QaTourPlaylistKind::Bosses)
    );
    assert_eq!(
        idle_rows[10].action,
        QaLauncherAction::StartTour(QaTourPlaylistKind::Cutaways)
    );

    let mut tour = QaTourSession::new(QaTourPlaylistKind::Bosses);
    tour.next();
    let active_ctx = QaLauncherContext {
        dev_enabled: true,
        active_tour: Some(&tour),
        active_repro: None,
        assists: &assists,
        cutscene_active: false,
    };
    let active_rows = launcher.build_rows(&active_ctx);
    assert_eq!(
        active_rows.len(),
        3 + tour.len() + ALL_QA_TOUR_PLAYLISTS.len()
    );
    assert_eq!(active_rows[0].action, QaLauncherAction::TourPrev);
    assert_eq!(active_rows[1].action, QaLauncherAction::TourNext);
    assert_eq!(active_rows[2].action, QaLauncherAction::TourStop);
    assert_eq!(active_rows[3].action, QaLauncherAction::TourJumpStop(0));
    assert_eq!(active_rows[4].action, QaLauncherAction::TourJumpStop(1));
    assert_eq!(active_rows[4].badge.as_deref(), Some("[HERE]"));
}

#[test]
fn discover_repro_session_folders_sorts_newest_first_and_skips_empty_dirs() {
    let tmp = std::env::temp_dir().join(format!("sh2_383_repro_scan_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("2026-12-16/note_1")).unwrap();
    std::fs::write(tmp.join("2026-12-16/note_1/telemetry.json"), "{}").unwrap();
    std::fs::create_dir_all(tmp.join("2026-12-18/note_a")).unwrap();
    std::fs::write(tmp.join("2026-12-18/note_a/telemetry.json"), "{}").unwrap();
    std::fs::create_dir_all(tmp.join("2026-12-18/note_b")).unwrap();
    std::fs::write(tmp.join("2026-12-18/note_b/telemetry.json"), "{}").unwrap();
    std::fs::create_dir_all(tmp.join("empty_folder")).unwrap();

    let found = discover_repro_session_folders(&tmp);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].label, "2026-12-18");
    assert_eq!(found[0].bundle_count, 2);
    assert_eq!(found[1].label, "2026-12-16");
    assert_eq!(found[1].bundle_count, 1);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn assists_section_exposes_all_toggles_speed_levels_and_cutscene_jump() {
    let mut launcher = QaLauncherState::new();
    launcher.set_section(QaLauncherSection::Assists);
    let assists = DevPlaytestAssists {
        skeleton_key: true,
        sim_speed_multiplier: 3.0,
        fast_forward_held: false,
        god_mode: true,
        one_hit_kill: false,
    };
    let ctx = QaLauncherContext {
        dev_enabled: true,
        active_tour: None,
        active_repro: None,
        assists: &assists,
        cutscene_active: true,
    };
    let rows = launcher.build_rows(&ctx);
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[0].action, QaLauncherAction::ToggleSkeletonKey);
    assert_eq!(rows[0].badge.as_deref(), Some("[ON]"));
    assert_eq!(rows[1].action, QaLauncherAction::SetSimSpeed(1.0));
    assert_eq!(rows[2].action, QaLauncherAction::SetSimSpeed(2.0));
    assert_eq!(rows[3].action, QaLauncherAction::SetSimSpeed(3.0));
    assert_eq!(rows[3].badge.as_deref(), Some("[ACTIVE]"));
    assert_eq!(rows[4].action, QaLauncherAction::SetSimSpeed(4.0));
    assert_eq!(rows[5].action, QaLauncherAction::ToggleGodMode);
    assert_eq!(rows[5].badge.as_deref(), Some("[ON]"));
    assert_eq!(rows[6].action, QaLauncherAction::ToggleOneHitKill);
    assert_eq!(rows[6].badge.as_deref(), Some("[OFF]"));
    assert_eq!(rows[7].action, QaLauncherAction::CutsceneJumpToEnd);
    assert_eq!(rows[7].badge.as_deref(), Some("[JUMP]"));
}

#[test]
fn sweeps_section_reflects_live_status_badges_and_html_paths() {
    let mut launcher = QaLauncherState::new();
    launcher.set_section(QaLauncherSection::Sweeps);
    launcher.campaign_sweep = QaSweepStatus::Running {
        out_dir: PathBuf::from("target/campaign_sweep"),
    };
    launcher.ui_sweep = QaSweepStatus::Finished {
        passed: 24,
        failed: 0,
        total: 24,
        elapsed_secs: 3.2,
        report_html: PathBuf::from("target/ui_sweep/index.html"),
    };
    launcher.enemy_sweep = QaSweepStatus::Finished {
        passed: 18,
        failed: 2,
        total: 20,
        elapsed_secs: 5.1,
        report_html: PathBuf::from("target/enemy_sweep/index.html"),
    };

    assert!(launcher.any_sweep_running());
    assert_eq!(
        launcher.ui_sweep.report_html_path(),
        Some(Path::new("target/ui_sweep/index.html"))
    );

    let assists = DevPlaytestAssists::default();
    let ctx = QaLauncherContext {
        dev_enabled: true,
        active_tour: None,
        active_repro: None,
        assists: &assists,
        cutscene_active: false,
    };
    let rows = launcher.build_rows(&ctx);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].badge.as_deref(), Some("[RUNNING...]"));
    assert_eq!(rows[1].badge.as_deref(), Some("[PASS 24/24]"));
    assert_eq!(rows[2].badge.as_deref(), Some("[FAIL 2/20]"));
}
