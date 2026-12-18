use std::path::PathBuf;

use sh2_debug::{
    DevConsoleState, DevConsoleTab, DevPlaytestAssists, QaLauncherContext, QaLauncherSection,
    QaLauncherState, QaSweepStatus, QaTourPlaylistKind, QaTourSession, ReproActiveSummary,
    ReproSessionFolder,
};

use super::*;

#[test]
fn renders_dev_console_gui_non_empty_and_optional_preview_png() {
    let mut console = DevConsoleState::new(true);
    console.is_open = true;
    console.cheats.god_mode = true;
    console.cheats.speed_multiplier = 2.0;
    console.move_selection(4, DEV_CONSOLE_VISIBLE_ROWS);
    console.input_buffer = "cp hospital-1f".to_string();

    let mut rast = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
    let assists = DevPlaytestAssists::default();
    draw_dev_console_gui(&console, &assists, Some(6), "ap01", &mut rast);

    let non_zero = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert_eq!(non_zero, DEV_CONSOLE_WIDTH * DEV_CONSOLE_HEIGHT);

    if let Ok(out_path) = std::env::var("SH2_DEV_CONSOLE_PREVIEW_OUT") {
        let img = image::RgbaImage::from_raw(
            DEV_CONSOLE_WIDTH as u32,
            DEV_CONSOLE_HEIGHT as u32,
            rast.pixels,
        )
        .expect("valid RGBA image");
        img.save(&out_path).expect("save dev console preview PNG");
    }
}

#[test]
fn renders_qa_launcher_tab_and_optional_visual_proof_png() {
    let mut console = DevConsoleState::new(true);
    console.is_open = true;
    console.set_tab(DevConsoleTab::QaLauncher);
    console.push_log("[QA] Campaign Sweep finished: PASS 54/54 (target/campaign_sweep/index.html)");

    let mut qa = QaLauncherState::new();
    qa.set_section(QaLauncherSection::Tours);
    qa.repro_folders = vec![ReproSessionFolder {
        label: "2026-12-18".to_string(),
        path: PathBuf::from("reports/2026-12-18"),
        bundle_count: 3,
    }];
    qa.campaign_sweep = QaSweepStatus::Finished {
        passed: 54,
        failed: 0,
        total: 54,
        elapsed_secs: 1.8,
        report_html: PathBuf::from("target/campaign_sweep/index.html"),
    };
    qa.ui_sweep = QaSweepStatus::Running {
        out_dir: PathBuf::from("target/ui_sweep"),
    };

    let tour = QaTourSession::new(QaTourPlaylistKind::Bosses);
    let assists = DevPlaytestAssists {
        skeleton_key: true,
        sim_speed_multiplier: 2.0,
        fast_forward_held: false,
        god_mode: true,
        one_hit_kill: false,
    };
    let ctx = QaLauncherContext {
        dev_enabled: true,
        active_tour: Some(&tour),
        active_repro: Some(ReproActiveSummary {
            source_path: PathBuf::from("reports/2026-12-18"),
            current_index: 0,
            total_entries: 3,
            banner_line: "REPRO [1/3] Stage 6 (ap10)".to_string(),
            current_note: "Camera snap on door entry".to_string(),
        }),
        assists: &assists,
        cutscene_active: false,
    };

    let mut rast = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
    draw_dev_console_gui_with_qa(&console, &qa, &ctx, Some(6), "ap10", &mut rast);

    let non_zero = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert_eq!(non_zero, DEV_CONSOLE_WIDTH * DEV_CONSOLE_HEIGHT);

    if let Ok(out_path) = std::env::var("SH2_QA_LAUNCHER_PREVIEW_OUT") {
        let img = image::RgbaImage::from_raw(
            DEV_CONSOLE_WIDTH as u32,
            DEV_CONSOLE_HEIGHT as u32,
            rast.pixels,
        )
        .expect("valid RGBA image");
        img.save(&out_path).expect("save QA launcher preview PNG");
    }

    if let Ok(out_path) = std::env::var("SH2_QA_LAUNCHER_ASSISTS_PREVIEW_OUT") {
        qa.set_section(QaLauncherSection::Assists);
        console.selected_index = 2;
        let mut rast_assists = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
        draw_dev_console_gui_with_qa(&console, &qa, &ctx, Some(6), "ap10", &mut rast_assists);
        let img = image::RgbaImage::from_raw(
            DEV_CONSOLE_WIDTH as u32,
            DEV_CONSOLE_HEIGHT as u32,
            rast_assists.pixels,
        )
        .expect("valid RGBA image");
        img.save(&out_path)
            .expect("save QA launcher assists preview PNG");
    }

    if let Ok(out_path) = std::env::var("SH2_QA_LAUNCHER_SWEEPS_PREVIEW_OUT") {
        qa.set_section(QaLauncherSection::Sweeps);
        console.selected_index = 0;
        let mut rast_sweeps = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
        draw_dev_console_gui_with_qa(&console, &qa, &ctx, Some(6), "ap10", &mut rast_sweeps);
        let img = image::RgbaImage::from_raw(
            DEV_CONSOLE_WIDTH as u32,
            DEV_CONSOLE_HEIGHT as u32,
            rast_sweeps.pixels,
        )
        .expect("valid RGBA image");
        img.save(&out_path)
            .expect("save QA launcher sweeps preview PNG");
    }
}

#[test]
fn hit_test_resolves_main_tabs_qa_sections_and_rows() {
    let mut console = DevConsoleState::new(true);
    console.set_tab(DevConsoleTab::QaLauncher);

    // Clicking tab 1 (`x = 12..188, y = 42`)
    assert_eq!(
        hit_test_dev_console(&console, 10, 40, TAB_Y + 2),
        Some(DevConsoleHitTarget::MainTab(DevConsoleTab::Checkpoints))
    );
    // Clicking QA Launcher sub-tab `TOURS` (`x = 20..74, y = BODY_Y + 10`)
    assert_eq!(
        hit_test_dev_console(&console, 10, 32, BODY_Y + 10),
        Some(DevConsoleHitTarget::QaSection(QaLauncherSection::Tours))
    );
    // Clicking first list row on QA Launcher tab
    assert_eq!(
        hit_test_dev_console(&console, 10, 40, BODY_Y + 36),
        Some(DevConsoleHitTarget::ListRow(0))
    );
    // Clicking second list row on QA Launcher tab
    assert_eq!(
        hit_test_dev_console(&console, 10, 40, BODY_Y + 36 + ROW_H),
        Some(DevConsoleHitTarget::ListRow(1))
    );
}
