use sh2_app::AppMenuController;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::options::OptionsTab;
use std::fs;

#[test]
fn test_options_debug_tab_and_loading_screen_selection() {
    let test_dir = std::env::temp_dir().join("sh2_test_options_debug_tab");
    let _ = std::fs::remove_dir_all(&test_dir);
    std::fs::create_dir_all(&test_dir).unwrap();
    let config_path = test_dir.join("config.json");

    let mut controller = AppMenuController::new(&config_path);
    controller
        .title_sm
        .set_save_availability(sh2_ui::menu::SaveAvailability::None);
    controller.title_sm.phase = TitlePhase::OptionsMenu;

    // Navigate to Debug tab (Tab 4)
    controller.options_menu.active_tab = OptionsTab::Debug;
    controller.options_menu.selected_index = 0;
    assert_eq!(controller.options_menu.active_tab, OptionsTab::Debug);
    assert_eq!(controller.options_menu.item_count(), 13);

    // Rows 10..=12 (SH2-313): strict opt-in report & crash upload toggles + local cleanup toggle
    assert_eq!(
        controller.options_menu.item_display(10).unwrap(),
        (
            "Bug Report Upload (Opt-In)",
            std::borrow::Cow::Borrowed("OFF (LOCAL ONLY)")
        )
    );
    assert_eq!(
        controller.options_menu.item_display(11).unwrap(),
        (
            "Crash Dump Upload (Opt-In)",
            std::borrow::Cow::Borrowed("OFF")
        )
    );
    assert_eq!(
        controller.options_menu.item_display(12).unwrap(),
        (
            "Keep Local Reports",
            std::borrow::Cow::Borrowed("KEEP AFTER UPLOAD")
        )
    );

    // Row 8: Ending Tracker HUD defaults to OFF (vanilla untouched) and cycles Off -> Minimal -> Detailed -> Off
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .debug
            .ending_tracker_mode,
        sh2_core::config::EndingTrackerMode::Off
    );
    let (et_label, et_val) = controller.options_menu.item_display(8).unwrap();
    assert_eq!(et_label, "Ending Tracker HUD");
    assert_eq!(et_val, "OFF (F5)");
    controller.options_menu.selected_index = 8;
    controller.handle_nav(MenuNavAction::Right);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .debug
            .ending_tracker_mode,
        sh2_core::config::EndingTrackerMode::Minimal
    );
    assert_eq!(
        controller.options_menu.item_display(8).unwrap().1,
        "MINIMAL (F5)"
    );
    controller.handle_nav(MenuNavAction::Right);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .debug
            .ending_tracker_mode,
        sh2_core::config::EndingTrackerMode::Detailed
    );
    assert_eq!(
        controller.options_menu.item_display(8).unwrap().1,
        "DETAILED (F5)"
    );
    controller.handle_nav(MenuNavAction::Right);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .debug
            .ending_tracker_mode,
        sh2_core::config::EndingTrackerMode::Off
    );

    // Row 9: Photo Mode & Director defaults to OFF (vanilla untouched) and toggles cleanly (`SH2-89`)
    assert!(!controller.options_menu.draft_config.debug.enable_photo_mode);
    let (pm_label, pm_val) = controller.options_menu.item_display(9).unwrap();
    assert_eq!(pm_label, "Photo Mode & Director");
    assert_eq!(pm_val, "OFF");
    controller.options_menu.selected_index = 9;
    controller.handle_nav(MenuNavAction::Right);
    assert!(controller.options_menu.draft_config.debug.enable_photo_mode);
    let (_, pm_val_on) = controller.options_menu.item_display(9).unwrap();
    assert_eq!(pm_val_on, "ON (F11)");
    controller.options_menu.selected_index = 0;

    // Row 7: Developer Console & Cheats defaults to OFF (vanilla untouched) and toggles cleanly
    assert!(
        !controller
            .options_menu
            .draft_config
            .debug
            .enable_dev_console
    );
    let (dc_label, dc_val) = controller.options_menu.item_display(7).unwrap();
    assert_eq!(dc_label, "Developer Console & Cheats");
    assert_eq!(dc_val, "OFF");
    controller.options_menu.selected_index = 7;
    controller.handle_nav(MenuNavAction::Right);
    assert!(
        controller
            .options_menu
            .draft_config
            .debug
            .enable_dev_console
    );
    let (_, dc_val_on) = controller.options_menu.item_display(7).unwrap();
    assert_eq!(dc_val_on, "ON (` / F4-F9)");
    controller.options_menu.selected_index = 0;

    // Row 6: Playtest Debug Overlay defaults to OFF (vanilla untouched) and toggles cleanly
    assert!(
        !controller
            .options_menu
            .draft_config
            .debug
            .show_playtest_overlay
    );
    let (ov_label, ov_val) = controller.options_menu.item_display(6).unwrap();
    assert_eq!(ov_label, "Playtest Debug Overlay");
    assert_eq!(ov_val, "OFF (F3)");
    controller.options_menu.selected_index = 6;
    controller.handle_nav(MenuNavAction::Right);
    assert!(
        controller
            .options_menu
            .draft_config
            .debug
            .show_playtest_overlay
    );
    let (_, ov_val_on) = controller.options_menu.item_display(6).unwrap();
    assert_eq!(ov_val_on, "ON (F3)");
    controller.options_menu.selected_index = 0;

    // Toggle Instant Room Transitions
    let (label, val) = controller.options_menu.item_display(0).unwrap();
    assert_eq!(label, "Instant Room Cuts");
    assert_eq!(val, "OFF (Authentic)");
    controller.handle_nav(MenuNavAction::Right);
    let (_, val_after) = controller.options_menu.item_display(0).unwrap();
    assert_eq!(val_after, "ON (Fast / Skip)");
    assert!(
        controller
            .options_menu
            .draft_config
            .debug
            .instant_room_transitions
    );

    // Row 1: Min Loading Display
    controller.handle_nav(MenuNavAction::Down);
    assert_eq!(controller.options_menu.selected_index, 1);
    controller.handle_nav(MenuNavAction::Right);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .debug
            .min_loading_screen_seconds,
        3
    );

    // Row 2: Prompt To Continue
    controller.handle_nav(MenuNavAction::Down);
    assert_eq!(controller.options_menu.selected_index, 2);
    controller.handle_nav(MenuNavAction::Right);
    assert!(
        controller
            .options_menu
            .draft_config
            .debug
            .require_press_to_continue
    );

    // Row 3: Loading Screen Preview launcher
    controller.handle_nav(MenuNavAction::Down);
    assert_eq!(controller.options_menu.selected_index, 3);
    assert!(controller.options_menu.is_loading_test_selected());
    let cue = controller.handle_nav(MenuNavAction::Confirm);
    #[cfg(feature = "dev-tools")]
    {
        assert_eq!(cue, MenuSoundCue::GameStartTransition);
        assert_eq!(controller.title_sm.phase, TitlePhase::TransitionToGame);
        assert_eq!(
            controller.title_sm.selected_test_room,
            sh2_ui::menu::TestRoomKind::LoadingScreenTest
        );
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        assert_eq!(cue, MenuSoundCue::Cancel);
        assert_eq!(controller.title_sm.phase, TitlePhase::OptionsMenu);
    }

    let _ = std::fs::remove_dir_all(&test_dir);
}

#[cfg(feature = "dev-tools")]
#[test]
fn test_sh2_61_surface_sfx_test_room_8_material_pads_and_collision() {
    use sh2_app::synthetic_geometry::{
        create_surface_sfx_test_room_cld, create_surface_sfx_test_room_geometry,
        surface_sfx_test_pad_zones,
    };
    use sh2_core::collision::CollisionWorld;
    use sh2_core::SurfaceMaterial;

    let map = create_surface_sfx_test_room_geometry();
    assert_eq!(map.batches.len(), 1);
    assert!(!map.batches[0].positions.is_empty());

    let cld = create_surface_sfx_test_room_cld();
    let world = CollisionWorld::from_cld(&cld);

    let pads = surface_sfx_test_pad_zones();
    assert_eq!(pads.len(), 8);

    // Verify that standing on the center of each of the 8 pads resolves its exact `SurfaceMaterial` (0..=7)
    for (idx, pad) in pads.iter().enumerate() {
        let cx = (pad.min_x + pad.max_x) * 0.5;
        let cz = (pad.min_z + pad.max_z) * 0.5;
        let sample = world
            .sample_floor_surface(cx, cz, 0.0, 250.0, 350.0)
            .expect("Pad must have walkable floor triangle");
        assert_eq!(sample.raw_material, pad.material_id);
        assert_eq!(sample.surface, SurfaceMaterial::from_index(idx as u8));
        assert!((sample.height_y - 0.0).abs() < 1e-3);
    }
}

#[test]
fn test_sh2_15_inventory_and_puzzle_cutaway_debug_rooms_and_rasterizer() {
    use sh2_core::{CutawayOverlayEngine, EventFlags, PuzzleState};
    use sh2_ui::menu::{TestRoomKind, TitlePhase};
    use sh2_ui::TextRasterizer;

    let test_dir = std::env::temp_dir().join("sh2_15_debug_rooms_test");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir).unwrap();
    let config_path = test_dir.join("test_config.json");

    // 1. Verify launching InventoryAndItemsRoom & PuzzleAndCutawayRoom via AppMenuController
    let mut ctrl = AppMenuController::new(&config_path);
    ctrl.title_sm.phase = TitlePhase::TestRoomsSelect;
    ctrl.title_sm.test_room_index = TestRoomKind::ALL
        .iter()
        .position(|&r| r == TestRoomKind::InventoryAndItemsRoom)
        .unwrap();
    let cue = ctrl.handle_nav(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::GameStartTransition);
    assert_eq!(
        ctrl.title_sm.selected_test_room,
        TestRoomKind::InventoryAndItemsRoom
    );

    ctrl.title_sm.phase = TitlePhase::TestRoomsSelect;
    ctrl.title_sm.test_room_index = TestRoomKind::ALL
        .iter()
        .position(|&r| r == TestRoomKind::PuzzleAndCutawayRoom)
        .unwrap();
    let cue = ctrl.handle_nav(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::GameStartTransition);
    assert_eq!(
        ctrl.title_sm.selected_test_room,
        TestRoomKind::PuzzleAndCutawayRoom
    );

    // 2. Verify TextRasterizer 2D cutaway blit & OverlaySpriteQuad triangle rasterization
    let mut rast = TextRasterizer::new(640, 480);
    let dummy_rgba: Vec<u8> = [200u8, 180, 160, 255].repeat(64 * 64);
    rast.blit_rgba_scaled(20, 20, 128, 128, &dummy_rgba, 64, 64, 1.0);
    let center_ofs = (80 * 640 + 80) * 4;
    assert_eq!(rast.pixels[center_ofs], 200);
    assert_eq!(rast.pixels[center_ofs + 1], 180);
    assert_eq!(rast.pixels[center_ofs + 2], 160);
    assert_eq!(rast.pixels[center_ofs + 3], 255);

    let flags = EventFlags::new();
    let puzzle = PuzzleState::new();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("out_p_incar"), &flags);
    let sprites = overlay.evaluate_frame(&flags, &puzzle, 0, 0).to_vec();
    assert_eq!(sprites.len(), 1);
    let tris = sprites[0].to_viewport_triangles(0.0, 0.0, 512.0, 512.0);
    let map_rgba = vec![255u8; 32 * 32 * 4];
    rast.blit_overlay_triangles(&tris, &map_rgba, 32, 32, 1.0);
    // Sprite covers x: -48.375..207.625 -> screen x: 207.625..463.625, y: -31.625..224.375 -> screen y: 224.375..480.375
    let sprite_ofs = (350 * 640 + 335) * 4;
    assert_eq!(rast.pixels[sprite_ofs], 255);
    assert_eq!(rast.pixels[sprite_ofs + 3], 255);

    // 3. Regression test: Entering a debug room and pressing Escape (`return_to_menu`)
    // must clear `is_fading_out` so `fade_alpha` remains 1.0 across subsequent menu ticks.
    ctrl.title_sm
        .show_phase_immediately(TitlePhase::TestRoomsSelect);
    ctrl.title_sm.test_room_index = TestRoomKind::ALL
        .iter()
        .position(|&r| r == TestRoomKind::PuzzleAndCutawayRoom)
        .unwrap();
    ctrl.handle_nav(MenuNavAction::Confirm);
    while !ctrl.in_game_active {
        ctrl.tick(0.016);
    }
    assert!(ctrl.in_game_active);
    assert!(!ctrl.title_sm.is_fading_out);
    assert!(!ctrl.title_sm.is_fading_in);

    // Simulate pressing Escape inside the debug room
    ctrl.return_to_menu(TitlePhase::TestRoomsSelect);
    assert!(!ctrl.in_game_active);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::TestRoomsSelect);
    assert!((ctrl.title_sm.fade_alpha - 1.0).abs() < 1e-5);
    assert!(!ctrl.title_sm.is_fading_out);
    assert!(!ctrl.title_sm.is_fading_in);

    // Tick 120 frames (2 seconds) on TestRoomsSelect and ensure fade_alpha never decays to 0.0
    for _ in 0..120 {
        ctrl.tick(0.016);
    }
    assert_eq!(ctrl.title_sm.phase, TitlePhase::TestRoomsSelect);
    assert!((ctrl.title_sm.fade_alpha - 1.0).abs() < 1e-5);

    let _ = fs::remove_dir_all(&test_dir);
}

#[test]
fn test_sh2_65_cli_flags_and_story_stages_and_endings_room_menu_selection() {
    use sh2_app::CliArgs;
    use sh2_ui::menu::{TestRoomKind, TitlePhase};

    for flag in [
        "--story",
        "--story-demo",
        "--stages",
        "--endings",
        "--sh2-65",
        "--room=story",
        "--room=endings",
        "--room=stages",
        "--test-room=sh2-65",
    ] {
        let parsed = CliArgs::parse_from_slice(&["sh2-app", flag]);
        assert_eq!(
            parsed.initial_test_room,
            Some(TestRoomKind::StoryStagesAndEndingsRoom),
            "flag {flag} failed"
        );
    }

    for alias in ["story", "story-demo", "stages", "endings", "sh2-65"] {
        let parsed = CliArgs::parse_from_slice(&["sh2-app", "--room", alias]);
        assert_eq!(
            parsed.initial_test_room,
            Some(TestRoomKind::StoryStagesAndEndingsRoom),
            "--room {alias} failed"
        );
    }

    let test_dir = std::env::temp_dir().join("sh2_65_menu_story_room_test");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir).unwrap();
    let config_path = test_dir.join("test_config.json");

    let mut ctrl = AppMenuController::new(&config_path);
    ctrl.title_sm.phase = TitlePhase::TestRoomsSelect;
    ctrl.title_sm.test_room_index = TestRoomKind::ALL
        .iter()
        .position(|&r| r == TestRoomKind::StoryStagesAndEndingsRoom)
        .unwrap();
    assert_eq!(
        TestRoomKind::StoryStagesAndEndingsRoom.label(),
        "Story Stages, Riddles & Endings (SH2-65)"
    );
    let cue = ctrl.handle_nav(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::GameStartTransition);
    assert_eq!(
        ctrl.title_sm.selected_test_room,
        TestRoomKind::StoryStagesAndEndingsRoom
    );

    // Verify NEW GAME (`MainMenuOption::NewGame` -> `RiddleDifficultySelect` -> `Confirm`)
    // automatically sets `selected_test_room` to `TestRoomKind::RestroomStart` (`er01.map`, Stage 2 `stg_toilet`)
    let mut ng_ctrl = AppMenuController::new(&config_path);
    ng_ctrl
        .title_sm
        .set_save_availability(sh2_ui::menu::SaveAvailability::None);
    ng_ctrl
        .title_sm
        .show_phase_immediately(TitlePhase::TitleLogo);
    ng_ctrl.handle_nav(MenuNavAction::Confirm); // TitleLogo -> MainMenu
    ng_ctrl.handle_nav(MenuNavAction::Confirm); // NewGame -> ScenarioSelect
    ng_ctrl.handle_nav(MenuNavAction::Confirm); // ScenarioSelect -> ActionDifficultySelect
    ng_ctrl.handle_nav(MenuNavAction::Confirm); // ActionDifficultySelect -> RiddleDifficultySelect
    let ng_cue = ng_ctrl.handle_nav(MenuNavAction::Confirm); // RiddleDifficultySelect -> TransitionToGame
    assert_eq!(ng_cue, MenuSoundCue::GameStartTransition);
    assert_eq!(ng_ctrl.title_sm.phase, TitlePhase::TransitionToGame);
    assert_eq!(
        ng_ctrl.title_sm.selected_test_room,
        TestRoomKind::RestroomStart
    );

    let _ = fs::remove_dir_all(&test_dir);
}
