use super::*;

#[test]
fn picture_draw_and_load_image_defaults_and_gs_packing() {
    // Untextured solid rect with defaults
    let solid = picture_draw(PictureDrawParams {
        priority: 8,
        flags: PictureFlags(0),
        ..PictureDrawParams::default()
    });
    assert_eq!(solid.primitive, PicturePrimitiveKind::SolidSprite);
    assert_eq!(solid.rect_q4, [-4096, -4096, 4096, 4096]);
    assert_eq!(solid.rgba, [0x80, 0x80, 0x80, 0x80]);
    assert_eq!(solid.uv, None);
    assert_eq!(solid.sort_key, 0x100 - 8);

    // Textured 4-vertex quad strip with default STQ UVs
    let quad = picture_draw(PictureDrawParams {
        tex_slot: 1,
        priority: 3,
        flags: PictureFlags(PictureFlags::TEXTURED | PictureFlags::QUAD_STRIP),
        ..PictureDrawParams::default()
    });
    assert_eq!(quad.primitive, PicturePrimitiveKind::TexturedQuadStrip);
    assert_eq!(quad.uv, Some(PictureUv::FloatStq([0.0, 0.0, 1.0, 1.0])));

    // GS ALPHA_1 and TEST_1 bit-packing
    let alpha = PictureAlphaBlend {
        a: 2,
        b: 1,
        c: 2,
        d: 1,
        fix: 64,
    };
    assert_eq!(
        alpha.pack_gs_alpha1(),
        2 | (1 << 2) | (2 << 4) | (1 << 6) | (64u64 << 32)
    );
    let test = PictureTestConfig {
        ate: 1,
        atst: 5,
        aref: 0x80,
        afail: 0,
        date: 1,
        datm: 0,
        zte: 1,
        ztst: 2,
    };
    assert_eq!(
        test.pack_gs_test1(),
        1 | (5 << 1) | (0x80 << 4) | (1 << 14) | (1 << 16) | (2 << 17)
    );

    // PictureLoadImage defaults
    let load = picture_load_image(2, 2, -1, -1, 0x2000);
    assert_eq!(load.dma_priority, 0x12);
    assert_eq!(load.tbp0, 0x2000);
    assert_eq!(load.cbp, PICTURE_DEFAULT_CBP);
}

#[test]
fn ev_sub_picture_display_layer_and_filter_sequence() {
    let mut state = EventStepState::new();
    let mut pic = EvSubPictureState::default();
    let mut input = EvSubPictureDisplayInput {
        file_id: 55,
        msg_id: 10,
        dt: 0.25, // 4.0/s * 0.25s = 1.0 full filter in one step
        fs_sync_ready: false,
        fade_complete: false,
        confirm_or_cancel_trigger: false,
        message_dismissed: false,
    };

    // Step 0 -> queues file 55, fade 1, locks player -> step 4
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_map_get(&input, &mut state, &mut pic, &mut fx));
    assert_eq!(pic.queued_file_id, Some(55));
    assert_eq!(fx.fade_command, Some(1));
    assert_eq!(fx.player_lock_change, Some(true));
    assert_eq!(state.ev_s_step, 4);

    // Step 4 -> fs_sync + fade_complete -> fade 4 -> step 7
    input.fs_sync_ready = true;
    input.fade_complete = true;
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_picture_display(
        &input, &mut state, &mut pic, &mut fx
    ));
    assert_eq!(fx.fade_command, Some(4));
    assert_eq!(state.ev_s_step, 7);

    // Step 7 -> fade_complete -> step 2
    pic.clear_frame_commands();
    assert!(!ev_sub_picture_display(
        &input, &mut state, &mut pic, &mut fx
    ));
    assert_eq!(state.ev_s_step, 2);
    assert_eq!(pic.draw_commands.len(), 1);

    // Step 2 -> confirm triggers stage message -> step 3
    input.confirm_or_cancel_trigger = true;
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_picture_display(
        &input, &mut state, &mut pic, &mut fx
    ));
    assert_eq!(fx.stage_message, Some(10));
    assert_eq!(state.ev_s_step, 3);

    // Step 3 -> activates EvSubPictureFilter, ramps filter_alpha to 1.0 -> black quad FIX=64
    pic.clear_frame_commands();
    input.message_dismissed = true;
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_picture_display(
        &input, &mut state, &mut pic, &mut fx
    ));
    assert!((pic.filter_alpha - 1.0).abs() < 1e-6);
    assert_eq!(pic.draw_commands.len(), 2);
    let filter_quad = pic.draw_commands[1];
    assert_eq!(filter_quad.priority, 8);
    assert_eq!(filter_quad.alpha_blend.unwrap().fix, 64);
    assert_eq!(fx.fade_command, Some(2));
    assert_eq!(state.ev_s_step, 6);

    // Step 6 -> fade_complete -> step 11 -> unlocks and fades in (4)
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_picture_display(
        &input, &mut state, &mut pic, &mut fx
    ));
    assert_eq!(state.ev_s_step, 0xb);
    let mut fx = EventEngineEffects::default();
    assert!(ev_sub_picture_display(
        &input, &mut state, &mut pic, &mut fx
    ));
    assert_eq!(fx.player_lock_change, Some(false));
    assert_eq!(fx.fade_command, Some(4));

    // Verify EvSubPictureLayer + FadeIn/FadeOut helpers
    pic.clear_frame_commands();
    ev_sub_picture_layer([-160, -160, 160, 160], 0x40, &mut pic);
    assert_eq!(pic.load_commands[0].tex_slot, 2);
    assert_eq!(pic.draw_commands[0].priority, 3);
    assert_eq!(pic.draw_commands[0].rgba[3], 0x40);

    let mut s_fade = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    ev_sub_picture_filter(&mut pic);
    ev_sub_picture_end(0.125, &mut pic);
    assert!(ev_sub_picture_display_and_fade_in(
        0.0,
        true,
        &mut s_fade,
        &mut pic,
        &mut fx
    ));
    assert_eq!(fx.fade_command, Some(4));
    s_fade.ev_s_step = 0;
    assert!(ev_sub_picture_display_and_fade_out(
        0.0,
        true,
        &mut s_fade,
        &mut pic,
        &mut fx
    ));
    assert_eq!(fx.fade_command, Some(1));
}

#[test]
fn ev_sub_picture_cursor_deadzone_clamping_and_tints() {
    assert_eq!(decode_cursor_axis(0x65), 0.0);
    assert_eq!(decode_cursor_axis(0x80), 0.0);
    assert_eq!(decode_cursor_axis(0x9a), 0.0);
    assert!((decode_cursor_axis(0x00) - (-1.0)).abs() < 1e-6);
    assert!((decode_cursor_axis(0xff) - 1.0).abs() < 1e-6);

    let mut pic = EvSubPictureState::default();
    let dpad_down_right = CursorInput {
        dpad_right: true,
        dpad_down: true,
        ..CursorInput::default()
    };
    ev_sub_picture_cursor(
        CursorTintMode::Blue,
        dpad_down_right,
        1.0,
        CursorBounds::PS2,
        &mut pic,
    );
    assert!((pic.cursor_x - 153.6).abs() < 1e-4);
    assert!((pic.cursor_y - 192.0).abs() < 1e-4);

    let cmd = pic.draw_commands[0];
    assert_eq!(cmd.priority, 9);
    assert_eq!(cmd.rgba, [0x60, 0x60, 0x80, 0x80]);
    assert_eq!(
        cmd.uv,
        Some(PictureUv::IntegerQ4([0x600, 0x400, 0x8f0, 0x7f0]))
    );
    assert_eq!(cmd.rect_q4[2] - cmd.rect_q4[0], 0x180);
    assert_eq!(cmd.rect_q4[3] - cmd.rect_q4[1], 0x200);

    // Retail PC Y clamping extends to 240.0
    pic.clear_frame_commands();
    ev_sub_picture_cursor(
        CursorTintMode::Green,
        dpad_down_right,
        1.0,
        CursorBounds::PC,
        &mut pic,
    );
    assert!((pic.cursor_x - 256.0).abs() < 1e-4);
    assert!((pic.cursor_y - 240.0).abs() < 1e-4);
    assert_eq!(pic.draw_commands[0].rgba, [0x60, 0x80, 0x60, 0x80]);
}

#[test]
fn disp_control_model_and_movie_coroutines() {
    let mut table = DispControlModelTable::new();
    ev_disp_control_model_entry(&mut table, 0x12, 0x0005, 3);
    ev_disp_control_model_entry(&mut table, 0x12, 0x0005, 7);
    ev_disp_control_model_entry(&mut table, 0x12, 0x0006, -1);
    assert_eq!(table.entries().len(), 2);
    assert_eq!(table.entries()[0].key, 0x0012_0005);
    assert_eq!(table.entries()[0].mask, (1 << 3) | (1 << 7));
    assert_eq!(table.entries()[1].mask, 0);

    let normal_cmds = ev_disp_control_model_exec(&table, false);
    assert_eq!(
        normal_cmds,
        vec![
            DispOnOffCommand::Set {
                key: 0x0012_0005,
                mask: (1 << 3) | (1 << 7)
            },
            DispOnOffCommand::Set {
                key: 0x0012_0006,
                mask: 0
            },
        ]
    );
    let fast_cmds = ev_disp_control_model_exec(&table, true);
    assert_eq!(fast_cmds[0], DispOnOffCommand::Init);
    assert_eq!(
        fast_cmds[1],
        DispOnOffCommand::FastSet {
            key: 0x0012_0005,
            mask: (1 << 3) | (1 << 7)
        }
    );

    // Movie Ready / Start / End — PS2 vs Retail PC drift
    let mut m_ps2 = MovieState::default();
    let ready_ps2 = ev_sub_movie_ready(
        &MovieReadyInput {
            movie_id: 4,
            subtitle_start: 10,
            subtitle_end: 20,
            sys_flags: SYS_FLAG_DEMO_ACTIVE_BIT,
            demo_frame: 70.0,
            total_demo_frame: 100.0, // 100 - 30 == 70 -> ready on PS2
            sd_stat: 0x50,
            movie_is_sleeping: true,
            profile: MovieTimingProfile::Ps2,
        },
        &mut m_ps2,
    );
    assert_eq!(
        ready_ps2,
        vec![
            MovieCommand::PreSet { movie_id: 4 },
            MovieCommand::SetSubtitleData {
                start_id: 10,
                end_id: 20
            },
        ]
    );
    assert_ne!(m_ps2.demo_status & DEMO_STATUS_MOVIE_READY_BIT, 0);

    // Same frame 70/100 is NOT ready on Retail PC (needs >= 95.0)
    let mut m_pc = MovieState::default();
    let not_ready_pc = ev_sub_movie_ready(
        &MovieReadyInput {
            movie_id: 4,
            subtitle_start: 10,
            subtitle_end: 20,
            sys_flags: SYS_FLAG_DEMO_ACTIVE_BIT,
            demo_frame: 70.0,
            total_demo_frame: 100.0,
            sd_stat: 0x50,
            movie_is_sleeping: true,
            profile: MovieTimingProfile::RetailPc,
        },
        &mut m_pc,
    );
    assert!(not_ready_pc.is_empty());

    // Start requires frame_counter % 3 == 1
    let (started_bad, _) = ev_sub_movie_start(
        &MovieStartInput {
            movie_is_sleeping: false,
            movie_ready: true,
            trigger: true,
            frame_counter: 2,
            profile: MovieTimingProfile::Ps2,
        },
        &mut m_ps2,
    );
    assert!(!started_bad);

    let (started_ps2, start_cmds) = ev_sub_movie_start(
        &MovieStartInput {
            movie_is_sleeping: false,
            movie_ready: true,
            trigger: true,
            frame_counter: 4,
            profile: MovieTimingProfile::Ps2,
        },
        &mut m_ps2,
    );
    assert!(started_ps2);
    assert_eq!(m_ps2.main_mode, MOVIE_MAIN_MODE_PS2);
    assert_eq!(start_cmds, vec![MovieCommand::SetPauseRetain]);
    assert_eq!(
        ev_sub_movie_end(MovieTimingProfile::Ps2, &mut m_ps2),
        Some(MovieCommand::ResetFilterCommand)
    );
    assert_eq!(m_ps2.movie_fade_guard, 1);

    let (started_pc, _) = ev_sub_movie_start(
        &MovieStartInput {
            movie_is_sleeping: false,
            movie_ready: true,
            trigger: true,
            frame_counter: 7,
            profile: MovieTimingProfile::RetailPc,
        },
        &mut m_pc,
    );
    assert!(started_pc);
    assert_eq!(m_pc.main_mode, MOVIE_MAIN_MODE_PC);
}

#[test]
fn item_c_helpers_combination_ampoule_efficacy_and_shelf() {
    // ItemCombinationUseCheck: single item passes through directly
    assert_eq!(item_combination_use_check(0, 0, 35), 35);
    assert_eq!(item_combination_use_check(35, 0, 0), 35);
    assert_eq!(item_combination_use_check(0, 0, 0), 0);
    // Unsorted 2-item and 3-item retail combinations
    assert_eq!(item_combination_use_check(36, 0, 35), 86);
    assert_eq!(item_combination_use_check(61, 59, 60), 92);
    assert_eq!(item_combination_use_check(64, 62, 63), 96);
    // Invalid combination -> 0
    assert_eq!(item_combination_use_check(1, 2, 0), 0);

    // ItemAmpolueEfficacy: 600s -> 1.0, >300s -> 1.0, 150s -> 0.5, 0s -> 0.0
    let mut inv = InventoryManager::new();
    assert_eq!(inv.ampoule_efficacy(), 0.0);
    inv.item_get_now(3);
    inv.use_healing_item(3, 50.0, 100.0).unwrap();
    assert!((inv.ampoule_efficacy() - 1.0).abs() < 1e-6);
    inv.tick(299.0);
    assert!((inv.ampoule_efficacy() - 1.0).abs() < 1e-6);
    inv.tick(151.0); // 150s remaining
    assert!((inv.ampoule_efficacy() - 0.5).abs() < 1e-5);
    inv.tick(150.0); // 0s remaining
    assert_eq!(inv.ampoule_efficacy(), 0.0);

    // ItemPutForShelf dispatch to stage cupboard callback
    let mut flags = EventFlags::new();
    let mut cupboard = ElevatorCupboardState::new();
    inv.item_get_now(1);
    let moved = inv.item_put_for_shelf(1, |inventory, _item_id| {
        cupboard.deposit_all(&mut flags, inventory)
    });
    assert_eq!(moved, 1);
    assert!(!inv.has_item(1));
}
