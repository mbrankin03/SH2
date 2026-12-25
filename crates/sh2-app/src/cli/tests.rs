use super::CliArgs;

#[test]
fn parses_visual_sweep_flags_and_ignores_invalid_values() {
    let parsed = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--visual-sweep-all-rooms",
        "reports/custom_sweep",
        "--sweep-rooms",
        "er01,ob01,ap22",
        "--sweep-max-rooms",
        "12",
        "--sweep-mode",
        "enhanced",
    ]);
    assert_eq!(
        parsed.visual_sweep_out_dir.as_deref(),
        Some("reports/custom_sweep")
    );
    assert_eq!(parsed.visual_sweep_rooms, vec!["er01", "ob01", "ap22"]);
    assert_eq!(parsed.visual_sweep_max_rooms, Some(12));
    assert_eq!(parsed.visual_sweep_mode.as_deref(), Some("enhanced"));

    let default_dir = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--visual-sweep-all-rooms",
        "--sweep-max-rooms=not_a_num",
        "--sweep-mode=bogus",
    ]);
    assert_eq!(
        default_dir.visual_sweep_out_dir.as_deref(),
        Some("reports/sweep")
    );
    assert_eq!(default_dir.visual_sweep_max_rooms, None);
    assert_eq!(default_dir.visual_sweep_mode, None);
}

#[test]
fn parses_repro_flag_space_and_equals_forms() {
    let space_form = CliArgs::parse_from_slice(&["sh2-app", "--repro", "reports/2026-12-18"]);
    assert_eq!(space_form.repro_path.as_deref(), Some("reports/2026-12-18"));

    let equals_form = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--repro=reports/2026-12-18/note_20261218_001203_memo",
    ]);
    assert_eq!(
        equals_form.repro_path.as_deref(),
        Some("reports/2026-12-18/note_20261218_001203_memo")
    );

    let missing_value = CliArgs::parse_from_slice(&["sh2-app", "--repro", "--dev"]);
    assert_eq!(missing_value.repro_path, None);
    assert!(missing_value.enable_dev_console);

    let empty_equals = CliArgs::parse_from_slice(&["sh2-app", "--repro="]);
    assert_eq!(empty_equals.repro_path, None);
}

#[test]
fn parses_campaign_sweep_flags() {
    let explicit = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--campaign-sweep",
        "reports/campaign",
        "--campaign-sweep-gpu",
    ]);
    assert_eq!(
        explicit.campaign_sweep_out_dir.as_deref(),
        Some("reports/campaign")
    );
    assert!(explicit.campaign_sweep_gpu);

    let eq_form = CliArgs::parse_from_slice(&["sh2-app", "--campaign-sweep=target/out_dir"]);
    assert_eq!(
        eq_form.campaign_sweep_out_dir.as_deref(),
        Some("target/out_dir")
    );
    assert!(!eq_form.campaign_sweep_gpu);

    let default_form = CliArgs::parse_from_slice(&["sh2-app", "--campaign-sweep"]);
    assert_eq!(
        default_form.campaign_sweep_out_dir.as_deref(),
        Some("target/campaign_sweep")
    );
    assert!(!default_form.campaign_sweep_gpu);
}

#[test]
fn parses_qa_tour_flags_and_list_option() {
    let spaced = CliArgs::parse_from_slice(&["sh2-app", "--qa-tour", "bosses"]);
    assert_eq!(spaced.qa_tour_playlist.as_deref(), Some("bosses"));
    assert!(spaced.enable_dev_console);
    assert!(!spaced.qa_tour_list);

    let eq_form = CliArgs::parse_from_slice(&["sh2-app", "--qa-tour=cutscenes"]);
    assert_eq!(eq_form.qa_tour_playlist.as_deref(), Some("cutscenes"));
    assert!(eq_form.enable_dev_console);

    let list_only = CliArgs::parse_from_slice(&["sh2-app", "--qa-tour-list"]);
    assert!(list_only.qa_tour_list);
    assert_eq!(list_only.qa_tour_playlist, None);
}

#[test]
fn parses_ui_sweep_and_enemy_sweep_flags() {
    let defaults = CliArgs::parse_from_slice(&["sh2-app", "--ui-sweep", "--enemy-sweep"]);
    assert_eq!(
        defaults.ui_sweep_out_dir.as_deref(),
        Some("reports/ui_sweep")
    );
    assert_eq!(
        defaults.enemy_sweep_out_dir.as_deref(),
        Some("reports/enemy_sweep")
    );

    let explicit = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--ui-sweep",
        "target/ui_out",
        "--enemy-sweep=target/enemy_out",
    ]);
    assert_eq!(explicit.ui_sweep_out_dir.as_deref(), Some("target/ui_out"));
    assert_eq!(
        explicit.enemy_sweep_out_dir.as_deref(),
        Some("target/enemy_out")
    );
}

#[test]
fn parses_mirror_retail_port_variants() {
    let def = CliArgs::parse_from_slice(&["sh2-app", "--mirror-retail"]);
    assert_eq!(def.mirror_retail_port, Some(47_202));
    assert!(def.enable_dev_console);
    let spaced = CliArgs::parse_from_slice(&["sh2-app", "--mirror-retail", "48000"]);
    assert_eq!(spaced.mirror_retail_port, Some(48_000));
    let eq = CliArgs::parse_from_slice(&["sh2-app", "--mirror-retail=49000"]);
    assert_eq!(eq.mirror_retail_port, Some(49_000));
}

#[test]
fn parses_diff_trace_flags_and_tolerances() {
    let parsed = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--diff-trace",
        "traces/woodside.jsonl",
        "--diff-json=reports/diff.json",
        "--diff-config",
        "vanilla.json",
        "--diff-pos-tol",
        "2.5",
        "--diff-yaw-tol=1.0",
        "--diff-cam-tol",
        "10.0",
    ]);
    assert_eq!(
        parsed.diff_trace_path.as_deref(),
        Some("traces/woodside.jsonl")
    );
    assert_eq!(
        parsed.diff_trace_json_out.as_deref(),
        Some("reports/diff.json")
    );
    assert_eq!(
        parsed.diff_trace_config_path.as_deref(),
        Some("vanilla.json")
    );
    assert_eq!(parsed.diff_trace_pos_tol_mm.as_deref(), Some("2.5"));
    assert_eq!(parsed.diff_trace_yaw_tol_deg.as_deref(), Some("1.0"));
    assert_eq!(parsed.diff_trace_cam_tol_mm.as_deref(), Some("10.0"));
}

#[test]
fn parses_system_sweep_flags_with_defaults_and_overrides() {
    let defaults = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--cutscene-sweep",
        "--cutscene-sweep-gpu",
        "--puzzle-sweep",
        "--combat-sweep",
        "--combat-sweep-gpu",
        "--audio-sweep",
        "--save-ending-sweep",
    ]);
    assert_eq!(
        defaults.system_sweeps.cutscene_sweep_out_dir.as_deref(),
        Some("reports/cutscene_sweep")
    );
    assert!(defaults.system_sweeps.cutscene_sweep_gpu);
    assert_eq!(
        defaults.system_sweeps.puzzle_sweep_out_dir.as_deref(),
        Some("reports/puzzle_sweep")
    );
    assert_eq!(
        defaults.system_sweeps.combat_sweep_out_dir.as_deref(),
        Some("reports/combat_sweep")
    );
    assert!(defaults.system_sweeps.combat_sweep_gpu);
    assert_eq!(
        defaults.system_sweeps.audio_sweep_out_dir.as_deref(),
        Some("reports/audio_sweep")
    );
    assert_eq!(
        defaults.system_sweeps.save_ending_sweep_out_dir.as_deref(),
        Some("reports/save_ending_sweep")
    );

    let explicit = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--cutscene-sweep",
        "out/cs",
        "--puzzle-sweep=out/pz",
        "--combat-sweep=",
        "--audio-sweep",
        "out/au",
        "--save-ending-sweep=out/se",
    ]);
    assert_eq!(
        explicit.system_sweeps.cutscene_sweep_out_dir.as_deref(),
        Some("out/cs")
    );
    assert!(!explicit.system_sweeps.cutscene_sweep_gpu);
    assert_eq!(
        explicit.system_sweeps.puzzle_sweep_out_dir.as_deref(),
        Some("out/pz")
    );
    assert_eq!(
        explicit.system_sweeps.combat_sweep_out_dir.as_deref(),
        Some("reports/combat_sweep")
    );
    assert_eq!(
        explicit.system_sweeps.audio_sweep_out_dir.as_deref(),
        Some("out/au")
    );
    assert_eq!(
        explicit.system_sweeps.save_ending_sweep_out_dir.as_deref(),
        Some("out/se")
    );
}

#[test]
fn parses_headless_gameplay_flags() {
    let default_out =
        CliArgs::parse_from_slice(&["sh2-app", "--headless-gameplay", "er01_restroom_explore"]);
    assert_eq!(
        default_out.system_sweeps.headless_gameplay_route.as_deref(),
        Some("er01_restroom_explore")
    );
    assert_eq!(
        default_out
            .system_sweeps
            .headless_gameplay_out_dir
            .as_deref(),
        Some("reports/gameplay_er01_restroom_explore")
    );

    let custom_out = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--headless-gameplay",
        "hp_brookhaven_combat",
        "reports/custom_hp",
    ]);
    assert_eq!(
        custom_out.system_sweeps.headless_gameplay_route.as_deref(),
        Some("hp_brookhaven_combat")
    );
    assert_eq!(
        custom_out
            .system_sweeps
            .headless_gameplay_out_dir
            .as_deref(),
        Some("reports/custom_hp")
    );

    let eq_form =
        CliArgs::parse_from_slice(&["sh2-app", "--headless-gameplay=ap_woodside_apartments"]);
    assert_eq!(
        eq_form.system_sweeps.headless_gameplay_route.as_deref(),
        Some("ap_woodside_apartments")
    );
    assert_eq!(
        eq_form.system_sweeps.headless_gameplay_out_dir.as_deref(),
        Some("reports/gameplay_ap_woodside_apartments")
    );

    let eq_with_dir = CliArgs::parse_from_slice(&[
        "sh2-app",
        "--headless-gameplay=ob01_observation_deck",
        "reports/custom_ob01",
    ]);
    assert_eq!(
        eq_with_dir.system_sweeps.headless_gameplay_route.as_deref(),
        Some("ob01_observation_deck")
    );
    assert_eq!(
        eq_with_dir
            .system_sweeps
            .headless_gameplay_out_dir
            .as_deref(),
        Some("reports/custom_ob01")
    );

    let missing_route = CliArgs::parse_from_slice(&["sh2-app", "--headless-gameplay", "--dev"]);
    assert_eq!(missing_route.system_sweeps.headless_gameplay_route, None);
    assert_eq!(missing_route.system_sweeps.headless_gameplay_out_dir, None);
    assert!(missing_route.enable_dev_console);

    let empty_eq = CliArgs::parse_from_slice(&["sh2-app", "--headless-gameplay="]);
    assert_eq!(empty_eq.system_sweeps.headless_gameplay_route, None);
    assert_eq!(empty_eq.system_sweeps.headless_gameplay_out_dir, None);
}
