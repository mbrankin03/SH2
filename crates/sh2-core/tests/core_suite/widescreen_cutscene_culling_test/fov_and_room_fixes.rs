use super::*;

#[test]
fn test_aspect_aware_cutscene_fov_4x3_16x9_20x9_21x9_32x9() {
    let state = DemoKeyframeState {
        camera_plane: 320.0,
        ..Default::default()
    };

    // 1. UltrawideHorPlusSmartCull preserves the exact authored vertical FOV across 4:3, 16:9, 20:9, 21:9, 32:9
    let fov_4_3 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        AUTHORED_4X3_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    let fov_16_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    let fov_20_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        20.0 / 9.0,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    let fov_21_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        ULTRAWIDE_21X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    let fov_32_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        SUPER_ULTRAWIDE_32X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    assert!((fov_4_3 - fov_16_9).abs() < 1e-6);
    assert!((fov_4_3 - fov_20_9).abs() < 1e-6);
    assert!((fov_4_3 - fov_21_9).abs() < 1e-6);
    assert!((fov_4_3 - fov_32_9).abs() < 1e-6);

    // 2. Sh2eeZoom16x9 scales scr_z by aspect / (4/3) up to 4/3 (1.333x) at 16:9 and clamps at >= 16:9 (20:9, 21:9, 32:9)
    let zoom_4_3 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        AUTHORED_4X3_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    let zoom_16_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    let zoom_20_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        20.0 / 9.0,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    let zoom_21_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        ULTRAWIDE_21X9_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    let zoom_32_9 = compute_widescreen_vertical_fov_radians(
        state.camera_plane,
        1.0,
        SUPER_ULTRAWIDE_32X9_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    assert!((zoom_4_3 - fov_4_3).abs() < 1e-6);
    assert!(
        zoom_16_9 < zoom_4_3,
        "4/3 (1.333x) scr_z zoom at 16:9 must narrow vertical FOV to match 4:3 horizontal FOV"
    );
    assert!((zoom_20_9 - zoom_16_9).abs() < 1e-6);
    assert!((zoom_21_9 - zoom_16_9).abs() < 1e-6);
    assert!((zoom_32_9 - zoom_16_9).abs() < 1e-6);
}

#[test]
fn test_smart_offscreen_4x3_parked_actor_frustum_culling_at_16x9_21x9_32x9() {
    // Camera at origin (0, -1000, 0) looking along +Z (0, -1000, 2000), plane = 300.0
    // At Z = 2000, half_tan_y = 224 / (300 * 1.14702) = 0.65096 -> half_x_tan = 0.65096 * (4/3) = 0.86795
    // So the 4:3 horizontal frustum edge at Z = 2000 is X = ±1735.9 mm.
    // - Actor 0 (`hhh_jms_pos`): centered at X = 0, Z = 2000 (inside 4:3 cone) -> ALWAYS VISIBLE
    // - Actor 1 (`mkn_1_pos`): stationary/parked at X = 2350, Z = 2000 (outside 4:3 cone, inside 16:9/21:9/32:9 margin) -> CULLED
    // - Actor 2 (`agl_pos`): actively walking into the 4:3 cone from X = 2120 -> X = 2060 at Z = 2000 -> VISIBLE (entering)
    let script = DemoDdsFile {
        header: DemoDdsHeader {
            version_a: 0.61,
            version_b: 0.61,
            total_frames: 30,
            total_objects: 4,
            point_light_count: 0,
            spot_light_count: 0,
            inf_light_count: 0,
            character_names: vec![
                "hhh_jms_pos".to_string(),
                "mkn_1_pos".to_string(),
                "agl_pos".to_string(),
            ],
        },
        records: vec![
            DemoFrameRecord {
                frame: 0,
                is_cut: true,
                trigger_animations: true,
                flag_14: false,
                camera_ops: vec![
                    DemoCameraOp::Position {
                        values: [0.0, -1000.0, 0.0],
                        is_raw: true,
                    },
                    DemoCameraOp::Interest {
                        values: [0.0, -1000.0, 2000.0],
                        is_raw: true,
                    },
                    DemoCameraOp::Plane(300.0),
                ],
                light_ops: vec![],
                char_ops: vec![
                    (0, DemoCharOp::Visible(true)),
                    (
                        0,
                        DemoCharOp::Position {
                            values: [0.0, -150.0, 2000.0],
                            is_raw: true,
                        },
                    ),
                    (1, DemoCharOp::Visible(true)),
                    (
                        1,
                        DemoCharOp::Position {
                            values: [2650.0, -550.0, 2000.0],
                            is_raw: true,
                        },
                    ),
                    (2, DemoCharOp::Visible(true)),
                    (
                        2,
                        DemoCharOp::Position {
                            values: [2500.0, -550.0, 2000.0],
                            is_raw: true,
                        },
                    ),
                ],
            },
            DemoFrameRecord {
                frame: 1,
                is_cut: false,
                trigger_animations: false,
                flag_14: false,
                camera_ops: vec![],
                light_ops: vec![],
                char_ops: vec![
                    // Actor 1 (`mkn_1_pos`) remains stationary (delta = 0)
                    // Actor 2 (`agl_pos`) walks -60 mm toward X = 0 (entering the 4:3 frame)
                    (
                        2,
                        DemoCharOp::Position {
                            values: [-60.0, 0.0, 0.0],
                            is_raw: false,
                        },
                    ),
                ],
            },
        ],
        animation_trigger_frames: vec![0],
    };

    let info = DramaDemoPlayInfo {
        demo_no: 99,
        id: "test_cull",
        title: "Test Off-Screen 4:3 Culling",
        dds_path: "data/demo/tenbou/tenbou.dds",
        stage_map_path: "bg/ob/ob01.map",
        stage_name: "ob01",
        mes_path: "data/etc/message/stage_observation_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 0,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    };

    for &aspect in &[
        STANDARD_16X9_ASPECT,
        ULTRAWIDE_21X9_ASPECT,
        SUPER_ULTRAWIDE_32X9_ASPECT,
    ] {
        let mut player = DramaDemoPlayer::new_with_widescreen(
            info,
            script.clone(),
            aspect,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        player.seek_to_frame(0.5, false);

        // Actor 0 (James inside 4:3 cone) is visible
        assert!(player.actors[0].script_visible);
        assert!(!player.actors[0].culled_offscreen_4x3);
        assert!(player.actors[0].visible);

        // Actor 1 (Mannequin stationary outside 4:3 cone in widescreen margin) is culled!
        assert!(player.actors[1].script_visible);
        assert!(
            player.actors[1].culled_offscreen_4x3,
            "Stationary actor outside 4:3 cone must be culled at aspect {aspect:.2}"
        );
        assert!(!player.actors[1].visible);

        // Actor 2 (Angela actively walking into 4:3 cone near border) remains visible!
        assert!(player.actors[2].script_visible);
        assert!(
            !player.actors[2].culled_offscreen_4x3,
            "Entering actor walking into 4:3 cone must remain visible at aspect {aspect:.2}"
        );
        assert!(player.actors[2].visible);

        // Switching to Pillarbox4x3 disables widescreen frustum culling (since 4:3 pillarbars mask the sides)
        player.set_widescreen_config(aspect, CutsceneWidescreenMode::Pillarbox4x3);
        assert!(!player.actors[1].culled_offscreen_4x3);
        assert!(player.actors[1].visible);
    }
}

#[test]
fn test_room_307_closet_cutscene_fix_sankaku1_wp_closet() {
    let info = find_drama_demo_by_id("wp_closet").expect("wp_closet alias resolves to sankaku1");
    assert_eq!(info.demo_no, CS_APT_RPT_CLOSET_DEMO_NO);
    assert_eq!(info.id, "sankaku1");

    // 1. Verify Mannequin #1 (`id == 0`, `mkn_1_pos`) despawn window (`sh2pc.exe`
    //    `0x0059990f..0x0059995f`: `360.0 < frame < 1696.0`, SH2:EE `359.0 < frame < 1695.0`;
    //    `0x00599949` checks `id == 0` ONLY, so `mkn_2_pos` stays visible while PH drags it).
    let fix_358 = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        358.5,
        -20500.0,
        ULTRAWIDE_21X9_ASPECT,
    );
    assert!(!fix_358.mannequin_despawned);
    assert!(!fix_358.should_hide_actor("mkn_1_pos"));
    assert!(!fix_358.should_hide_actor("mkn_2_pos"));

    let fix_359 = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        CLOSET_MANNEQUIN_FIXED_DESPAWN_FRAME + 0.2,
        -20500.0,
        ULTRAWIDE_21X9_ASPECT,
    );
    assert!(fix_359.mannequin_despawned);
    assert!(fix_359.should_hide_actor("mkn_1_pos"));
    assert!(!fix_359.should_hide_actor("mkn_2_pos"));

    // 2. Verify Blurred Bars despawn at frame 1695.0 and at camera_pos_x == -21376.56445,
    // plus first-person blur ultrawide stretch and grain-above-blur ordering
    let fix_bars_cam = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        800.0,
        CLOSET_BLURRED_BARS_HIDE_CAM_X,
        SUPER_ULTRAWIDE_32X9_ASPECT,
    );
    assert!(fix_bars_cam.blurred_bars_hidden);
    // `SH2-355`: `blurred_bars_hidden` hides only the 2D blurred-bars post-process overlay
    // (`ClosetCutsceneObject` in `ClosetCutscene.cpp:33-56`), never the 3D wardrobe prop `b_doo_pos`.
    assert!(!fix_bars_cam.should_hide_actor("b_doo_pos"));
    assert!(fix_bars_cam.first_person_blur_overlay_active);
    assert!(
        (fix_bars_cam.blur_overlay_width_scale
            - (SUPER_ULTRAWIDE_32X9_ASPECT / AUTHORED_4X3_ASPECT))
            .abs()
            < 1e-4
    );
    assert!(fix_bars_cam.render_grain_above_blur);

    let fix_1695 = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        CLOSET_BLURRED_BARS_FIXED_DESPAWN_FRAME,
        -20500.0,
        ULTRAWIDE_21X9_ASPECT,
    );
    assert!(fix_1695.blurred_bars_hidden);
    assert!(!fix_1695.should_hide_actor("b_doo_pos"));

    // 3. Verify Flashlight suppression at camera_pos_x == -22256.61133
    let fix_flash = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        500.0,
        CLOSET_DISABLE_FLASHLIGHT_CAM_X,
        STANDARD_16X9_ASPECT,
    );
    assert!(fix_flash.flashlight_suppressed);

    // 4. Verify against retail `sankaku.dds` if present
    let sankaku_path =
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/demo/sankaku1/sankaku.dds";
    if std::path::Path::new(sankaku_path).exists() {
        let dds = parse_demo_dds(&std::fs::read(sankaku_path).unwrap()).unwrap();
        let mut player = DramaDemoPlayer::new_with_widescreen(
            *info,
            dds,
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        player.seek_to_frame(359.2, false);
        assert!(player.closet_fix.mannequin_despawned);
        assert!(player.closet_fix.should_hide_actor("mkn_1_pos"));
        assert!(!player.closet_fix.should_hide_actor("mkn_2_pos"));
        for actor in &player.actors {
            if actor.actor_name == "mkn_1_pos" {
                assert!(
                    !actor.visible,
                    "mkn_1_pos (id == 0) must be hidden in (359.0, 1695.0) per sh2pc.exe 0x00599949"
                );
            }
        }
        player.seek_to_frame(434.6, false);
        let mkn2 = player
            .actors
            .iter()
            .find(|a| a.actor_name == "mkn_2_pos")
            .expect("mkn_2_pos in sankaku.dds");
        assert!(
            mkn2.visible,
            "mkn_2_pos (id == 1) must stay visible while Pyramid Head drags it at frame 434.6"
        );
    }
}

#[test]
fn test_labyrinth_piston_room_fix_papa_agl_ug_angela() {
    let info = find_drama_demo_by_id("ug_angela").expect("ug_angela alias resolves to papa_agl");
    assert_eq!(info.demo_no, CS_PS_ANGELA_BOSS_FINISH_DEMO_NO);

    let mut piston_fix = PistonRoomFixState::default();
    piston_fix.update(CS_PS_ANGELA_BOSS_FINISH_DEMO_NO, 19500.0);
    assert!(piston_fix.active);
    assert!(!piston_fix.doorway_piston_culled);
    assert_eq!(piston_fix.doorway_piston_offset, 0.0);

    // When Angela opens the door and camera X hits 20278.414 (`0x469E6CD4`), doorway piston culls and latches
    piston_fix.update(
        CS_PS_ANGELA_BOSS_FINISH_DEMO_NO,
        PISTON_ROOM_DOOR_OPEN_CAM_X,
    );
    assert!(piston_fix.doorway_piston_culled);
    assert!((piston_fix.doorway_piston_offset - PISTON_DOORWAY_PROP_OFFSET).abs() < 1e-5);

    // Remains latched for subsequent camera shots until cutscene ends
    piston_fix.update(CS_PS_ANGELA_BOSS_FINISH_DEMO_NO, 19800.0);
    assert!(piston_fix.doorway_piston_culled);

    // Verify against retail `papa_agl.dds` if present
    let papa_path =
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/demo/papa_agl/papa_agl.dds";
    if std::path::Path::new(papa_path).exists() {
        let dds = parse_demo_dds(&std::fs::read(papa_path).unwrap()).unwrap();
        let mut player = DramaDemoPlayer::new_with_widescreen(
            *info,
            dds,
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        // Scrub through the end of papa_agl where Angela opens the door
        player.seek_to_frame((player.total_frames() - 10) as f32, false);
        assert!(
            player.piston_fix.doorway_piston_culled,
            "Doorway piston must be culled after Angela opens the door in papa_agl"
        );
    }
}

#[test]
fn test_final_boss_room_fix_and_observation_deck_maria_fog_bounds() {
    // 1. Final Boss Room (`R_FINAL_BOSS_RM == 0xBB`)
    let boss_high = FinalBossRoomFixState::evaluate(R_FINAL_BOSS_RM_ID, -15000.0);
    assert!(boss_high.in_final_boss_room);
    assert_eq!(boss_high.bottom_walkway_spawn_y, FINAL_BOSS_LOWERED_SPAWN_Y);
    assert_eq!(boss_high.bottom_floor_spawn_y, FINAL_BOSS_LOWERED_SPAWN_Y);
    assert_eq!(boss_high.black_box_spawn_y, FINAL_BOSS_LOWERED_SPAWN_Y);
    assert_eq!(boss_high.draw_distance, FINAL_BOSS_EXTENDED_DRAW_DISTANCE);

    // 2. Observation Deck (`ob01` / `tenbou`) horizontal fog bounds & particle wrap/fade
    let (min_x, max_x) = observation_deck_fog_bounds_x();
    assert_eq!((min_x, max_x), (-24_500.0, 24_500.0));
    let wrapped = observation_deck_wrap_particle_x(24_600.0);
    assert!((wrapped - (-24_400.0)).abs() < 1e-3);
    assert!((observation_deck_border_alpha_factor(0.0, 0.0, -5000.0, 5000.0) - 1.0).abs() < 1e-5);
    assert!(
        (observation_deck_border_alpha_factor(24_350.0, 0.0, -5000.0, 5000.0) - 0.5).abs() < 1e-4
    );

    // 3. Meeting Maria (`demo_no == 22`, `deai`) widescreen fog counters (`965.5` and `1460.0`)
    assert_eq!(
        evaluate_meeting_maria_fog_counters(CS_TOWN_WEST_MARIA_MEET_DEMO_NO, 964.0),
        (false, false)
    );
    assert_eq!(
        evaluate_meeting_maria_fog_counters(CS_TOWN_WEST_MARIA_MEET_DEMO_NO, 966.0),
        (true, false)
    );
    assert_eq!(
        evaluate_meeting_maria_fog_counters(CS_TOWN_WEST_MARIA_MEET_DEMO_NO, 1461.0),
        (true, true)
    );
}
