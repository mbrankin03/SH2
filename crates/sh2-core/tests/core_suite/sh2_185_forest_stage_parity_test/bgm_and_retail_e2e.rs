use super::*;

#[test]
fn test_stage4_ev_all_time_and_ev_bgm_control() {
    let mut flags = EventFlags::new();
    let mut rng = Sh2Rng::new(0x1234_5678);
    let mut ambient = ForestAmbientState::init_from_rng(&mut rng);
    ambient.passer_timer = 0.01;

    // `EvBgmControl` (`0x005a0260`): `demo_no == 3` -> `4`, else `flag(36) ? 1 : 0`
    assert_eq!(
        act1_eval_bgm_control_with_demo_no(Act1StageId::Forest, &flags, 0, false, None),
        0
    );
    assert_eq!(
        act1_eval_bgm_control_with_demo_no(Act1StageId::Forest, &flags, 0, true, Some(3)),
        4
    );
    flags.set(STG4_FLAG_ANGELA_MET, true);
    assert_eq!(
        act1_eval_bgm_control_with_demo_no(Act1StageId::Forest, &flags, 0, false, None),
        1
    );

    // `EvAllTime` (`0x0059fcf0`): wind distance attenuation clamps to `0.001` at `(5000, 0, 5000)`
    let fx_atten = ambient.tick_all_time(
        [5000.0, 0.0, 5000.0],
        0.0,
        0.0,
        0.016,
        false,
        &flags,
        &mut rng,
    );
    assert!(!fx_atten.chainsaw_log_visible);
    assert!(!fx_atten.demo_prop_visible);
    assert!((fx_atten.wind_volume.unwrap() - STG4_WIND_MIN_VOLUME).abs() < 1e-6);

    // Crow `0x9c88` spawns in `x > 0, -90000 < z < -30000`
    ambient.crow_timer = 0.0;
    let fx_crow = ambient.tick_all_time(
        [10_000.0, 0.0, -50_000.0],
        0.0,
        0.0,
        0.016,
        true,
        &flags,
        &mut rng,
    );
    assert!(fx_crow.demo_prop_visible);
    assert!(fx_crow
        .spawned_positional_se
        .iter()
        .any(|&(id, _)| id == STG4_SE_AMBIENT_CROW));

    // Passing footsteps `0x9c87` spawns in `x > 0, z < -25000` when crow not playing & sweeps X
    ambient.crow_playing = false;
    ambient.passer_timer = 0.01;
    let fx_passer = ambient.tick_all_time(
        [10_000.0, 0.0, -40_000.0],
        0.0,
        0.0,
        0.02,
        false,
        &flags,
        &mut rng,
    );
    assert!(fx_passer
        .spawned_positional_se
        .iter()
        .any(|&(id, _)| id == STG4_SE_AMBIENT_PASSER));
    assert!(fx_passer
        .updated_positional_se
        .iter()
        .any(|&(id, pos)| id == STG4_SE_AMBIENT_PASSER && pos[0] > 9000.0));

    // Rustle `0x9c86` spawns in `x < -20000` & yaw in `(-3π/4, -π/4)` using `cos` for X & `sin`
    // for Z (`0x005a0050`/`0x005a0075`), and stops when `speed < 1.2` (`0x005a0120..0x005a0156`).
    ambient.rustle_timer = 0.0;
    let fx_rustle = ambient.tick_all_time(
        [-30_000.0, 0.0, 0.0],
        -1.5,
        2.0,
        0.016,
        false,
        &flags,
        &mut rng,
    );
    let rustle_pos = fx_rustle
        .spawned_positional_se
        .iter()
        .find_map(|&(id, pos)| (id == STG4_SE_AMBIENT_RUSTLE).then_some(pos))
        .expect("rustle SE 0x9c86 spawned");
    let expected_x = -30_000.0 + ambient.rustle_angle.cos() * STG4_RUSTLE_RADIUS_MM;
    let expected_z = ambient.rustle_angle.sin() * STG4_RUSTLE_RADIUS_MM;
    assert!((rustle_pos[0] - expected_x).abs() < 1e-3);
    assert!((rustle_pos[2] - expected_z).abs() < 1e-3);
    assert!(fx_rustle.stopped_se.is_empty());

    let fx_stop = ambient.tick_all_time(
        [-30_000.0, 0.0, 0.0],
        -1.5,
        0.5,
        0.016,
        false,
        &flags,
        &mut rng,
    );
    assert_eq!(fx_stop.stopped_se, vec![STG4_SE_AMBIENT_RUSTLE]);
}

#[test]
fn test_stage4_retail_end_to_end_progression_and_assets() {
    let Some(data_root) = retail_data_root() else {
        eprintln!("Skipping retail asset integration test: retail data/ not found");
        return;
    };
    let game_root = data_root.parent().unwrap();

    // 1. Verify real retail Forest assets decode cleanly (`stage_forest_msg_e.mes`, `p_redpaper.tex`,
    //    `agl.mdl`, `x_wp_csaw.mdl`, `forest/bgm_114_b.aix`, `forest/bgm_115.aix`, `ca*.cld`).
    let mes_bytes = std::fs::read(data_root.join("etc/message/stage_forest_msg_e.mes"))
        .expect("read stage_forest_msg_e.mes");
    let mes = parse_mes(&mes_bytes).expect("parse stage_forest_msg_e.mes");
    assert!(
        mes.messages.len() >= 5,
        "expected >= 5 forest messages, got {}",
        mes.messages.len()
    );

    let redpaper_bytes =
        std::fs::read(data_root.join("pic/out/p_redpaper.tex")).expect("read p_redpaper.tex");
    assert!(!redpaper_bytes.is_empty());

    let agl_bytes = std::fs::read(data_root.join("chr/agl/agl.mdl")).expect("read agl.mdl");
    let agl_mdl = parse_mdl(&agl_bytes).expect("parse agl.mdl");
    assert!(agl_mdl.bone_count > 0);

    let csaw_bytes =
        std::fs::read(data_root.join("chr/item/x_wp_csaw.mdl")).expect("read x_wp_csaw.mdl");
    let csaw_mdl = parse_mdl(&csaw_bytes).expect("parse x_wp_csaw.mdl");
    assert!(csaw_mdl.bone_count > 0);

    let bgm_114_b_bytes = std::fs::read(data_root.join("sound/adx/forest/bgm_114_b.aix"))
        .expect("read bgm_114_b.aix");
    let bgm_114_b = decode_aix(&bgm_114_b_bytes).expect("decode bgm_114_b.aix");
    assert!(bgm_114_b.len() >= 4);

    let bgm_115_bytes =
        std::fs::read(data_root.join("sound/adx/forest/bgm_115.aix")).expect("read bgm_115.aix");
    let bgm_115 = decode_aix(&bgm_115_bytes).expect("decode bgm_115.aix");
    assert!(!bgm_115.is_empty());

    // Inspect retail Forest `.cld` floor surface materials across `ca*.cld`
    let mut saw_concrete = false;
    let mut saw_grass = false;
    let mut saw_gravel_or_dirt = false;
    for entry in std::fs::read_dir(data_root.join("bg/ca")).expect("read bg/ca") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("cld") {
            continue;
        }
        let cld_bytes = std::fs::read(&path).expect("read ca*.cld");
        let cld = parse_cld(&cld_bytes).expect("parse ca*.cld");
        for tri in &cld.floors {
            match SurfaceMaterial::from_cld_material(tri.material) {
                SurfaceMaterial::Concrete => saw_concrete = true,
                SurfaceMaterial::Grass => saw_grass = true,
                SurfaceMaterial::Gravel => saw_gravel_or_dirt = true,
                _ => {}
            }
        }
    }
    assert!(
        saw_concrete,
        "expected Concrete/Stone material (.cld 0/12) in retail ca*.cld"
    );
    assert!(
        saw_grass,
        "expected Grass material (.cld 2) in retail ca*.cld"
    );
    assert!(
        saw_gravel_or_dirt,
        "expected Dirt/Gravel material (.cld 1/3/4) in retail ca*.cld"
    );

    // 2. End-to-end campaign flow: Stage 3 (`ob01`) -> Stage 4 (`ca11`) -> Well Save ->
    //    real `haka_agl.dds` Angela Graveyard cutscene -> Stage 5 (`cb54`) + `ca11 -> ob01` return.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        [24_000.0, 0.0, -95_000.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );

    // Load Stage 4 -> verifies `EvSoundCallAfterLoad` emits `0x2742` wind SE
    let idle = CampaignTickInput::default();
    let mut saw_wind_se = false;
    for _ in 0..12 {
        if matches!(orch.phase, CampaignPhase::RoomLoading { .. }) {
            orch.notify_room_assets_loaded();
        }
        let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if eff
            .looping_se_starts
            .iter()
            .any(|&(id, _)| id == STG4_SE_FOREST_WIND)
        {
            saw_wind_se = true;
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(
        saw_wind_se,
        "Stage 4 RoomLoading must emit EvSoundCallAfterLoad wind SE 0x2742"
    );

    // Well Save Point (`ev_prog[1]`) -> opens Save Menu overlay cleanly
    sim.scenario.prog_runner.start(4, 1, 0);
    let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    // Advance cutaway fade-out & fade-in
    for _ in 0..120 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if sim.scenario.cutaway_overlay.active_picture() == Some(STG4_WELL_PICTURE)
            && orch.fade.is_fully_clear()
        {
            break;
        }
    }
    let press_a = CampaignTickInput {
        action_pressed: true,
        ..CampaignTickInput::default()
    };
    let eff_msg = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert_eq!(eff_msg.stage_message, Some(STG4_MSG_WELL_SAVE as u16));
    let eff_save = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert!(eff_save.sound_effects.contains(&STG4_SE_SAVE_CHIME));
    // `SH2-317` (`EventExecSave` `0x001aab10` / `0x0048c1d0`): enters `1.2s` pure-red fade-out
    // (`0xFFFF0000`) before revealing `OverlayMenu(Save)` with a `1.5s` pure-red fade-in (`0xc`).
    assert!(matches!(
        orch.phase,
        CampaignPhase::SavePointFadeOut {
            save_point_name_id: 2
        }
    ));
    assert_eq!(orch.fade.color(), sh2_core::campaign::FadeColor::Red);
    // `SH2-224`: Red Square Well Save Point propagates `save_point_name_id == 2` (`"Forest"`).
    assert_eq!(orch.active_save_point_name_id, Some(2));
    // Advance through 1.2s red fade-out -> Save UI + 1.5s red fade-in
    for _ in 0..200 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if matches!(
            orch.phase,
            CampaignPhase::OverlayMenu(OverlayMenuKind::Save)
        ) && orch.fade.is_fully_clear()
        {
            break;
        }
    }
    assert!(matches!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Save)
    ));
    assert!(orch.fade.is_fully_clear());
    // Close Save Menu -> 1.5s black fade-out -> ActiveGameplay + 1.2s black fade-in
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::SaveMenuFadeOut));
    for _ in 0..120 {
        let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert_eq!(orch.active_save_point_name_id, None);
    assert!(
        !orch.player_locked,
        "exiting Stage 4 Well Save UI must unlock James (`SH2-317`)"
    );
    let eff_post_save = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(
        eff_post_save.allow_gameplay_sim,
        "gameplay simulation must resume immediately after exiting Stage 4 Well Save UI"
    );

    // Trigger Angela Graveyard Cutscene (`ev_prog[2]` `0x005a0570` -> `hakaba.bik` `0x005a0638`
    // -> `demo_no = 3`, real `haka_agl.dds`, `SH2-195`).
    sim.scenario
        .prog_runner
        .start(4, 2, STG4_FLAG_ANGELA_MET as u16);
    let eff_start_fmv = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "hakaba",
            ..
        }
    ));
    assert_eq!(
        eff_start_fmv.start_fmv.as_ref().map(|f| f.movie_id),
        Some("hakaba")
    );
    let eff_start_demo = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 3, .. }
    ));
    assert_eq!(eff_start_demo.bgm_control_mask, Some(4));

    // Drive REAL `haka_agl.dds` through `DramaDemoPlayer` frame-by-frame to natural completion!
    let haka_info = find_drama_demo_by_no(3).expect("demo_no 3 (haka_agl) in catalog");
    let haka_path = game_root.join(haka_info.dds_path);
    let haka_bytes = std::fs::read(&haka_path).expect("read haka_agl.dds");
    let haka_script = parse_demo_dds(&haka_bytes).expect("parse haka_agl.dds");
    let mut player = DramaDemoPlayer::new(*haka_info, haka_script, false);
    assert!(player.total_frames() > 100);

    let mut ticks = 0u32;
    while player.step != DramaDemoStep::Finished && ticks < 20_000 {
        player.tick(1.0 / 30.0, true);
        let eff = orch.step(
            &mut sim,
            &CampaignTickInput {
                drama_demo_frame: Some(player.scene_frame),
                drama_demo_finished: player.step == DramaDemoStep::Finished,
                ..CampaignTickInput::default()
            },
            1.0 / 30.0,
        );
        if player.step != DramaDemoStep::Finished {
            assert_eq!(eff.bgm_control_mask, Some(4));
        }
        ticks += 1;
    }
    assert_eq!(player.step, DramaDemoStep::Finished);
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.flags.get(STG4_FLAG_ANGELA_MET));
    assert_eq!(
        sim.scenario.player_position,
        Vec3::from_array(STG4_JAMES_POST_DEMO3_POS)
    );
    assert!((sim.scenario.player_yaw - STG4_JAMES_DEMO3_YAW).abs() < 1e-5);

    // Post-cutscene `EvBgmControl` switches from `4` -> `1`
    let eff_post = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(eff_post.bgm_control_mask, Some(1));

    // Verify Stage 4 -> Stage 5 (`cb54` Town East) and Stage 4 -> Stage 3 (`ob01`) manifests
    let town_east_manifest = resolve_stage_manifest(5, Some("cb54"), false, true);
    assert_eq!(town_east_manifest.stage_id, 5);
    assert_eq!(town_east_manifest.room_id, "cb54");
    assert!(data_root.join(&town_east_manifest.cld_rel_path).is_file());

    let ob01_manifest = resolve_stage_manifest(3, Some("ob01"), false, true);
    assert_eq!(ob01_manifest.stage_id, 3);
    assert_eq!(ob01_manifest.room_id, "ob01");
    assert!(data_root.join(&ob01_manifest.cld_rel_path).is_file());
}
