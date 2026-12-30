//! Unit tests for `DramaDemoPlayer`, voice buffer sync, frame snapping, and letterbox geometry.

use super::*;
use sh2_assets::formats::demo::{DemoDdsFile, DemoDdsHeader, DemoFrameRecord};

fn minimal_demo_script(total_frames: u32) -> DemoDdsFile {
    DemoDdsFile {
        header: DemoDdsHeader {
            version_a: 0.0,
            version_b: 0.0,
            total_frames,
            total_objects: 0,
            point_light_count: 0,
            spot_light_count: 0,
            inf_light_count: 0,
            character_names: Vec::new(),
        },
        records: vec![DemoFrameRecord {
            frame: 0,
            is_cut: false,
            trigger_animations: false,
            flag_14: false,
            camera_ops: Vec::new(),
            light_ops: Vec::new(),
            char_ops: Vec::new(),
        }],
        animation_trigger_frames: Vec::new(),
    }
}

#[test]
fn test_dds_play_09999_frame_boundary_snap() {
    assert_eq!(snap_demo_frame_boundary(12.99995), 13.0);
    assert_eq!(snap_demo_frame_boundary(12.9998), 12.9998);
    assert_eq!(snap_demo_frame_boundary(0.99991), 1.0);
    assert_eq!(snap_demo_frame_boundary(5.0), 5.0);
}

#[test]
fn test_drama_demo_main_voice_buffer_stall_and_reset_df() {
    let mut info = crate::cutscene::catalog::DRAMA_DEMO_CATALOG[0];
    info.stream_no = 118;
    info.stream_start = 1;
    let mut player = DramaDemoPlayer::new(info, minimal_demo_script(100), false);

    // Tick 1: `0x80` preload block fires alone (`shResetDF`); `0x100` does NOT execute on the same tick.
    let hook1 = player.tick_with_voice_buffer_sync(
        1.0 / 30.0,
        false,
        None,
        DemoVoiceBufferState::Buffering,
    );
    assert_eq!(hook1, DemoDeltaFrameHook::ResetDeltaFrame);
    assert!(player.voice_preload_requested);
    assert!(!player.voice_started);
    assert!((player.scene_frame - 1.0).abs() < 1e-4);
    assert_eq!(player.voice_stall_secs, 0.0);

    // Tick 2: `0x80` is now set and `scene_frame >= stream_start`, but buffer is still Buffering -> FreezeDeltaFrame (`shSetDFZero`)
    let hook2 = player.tick_with_voice_buffer_sync(
        1.0 / 30.0,
        false,
        None,
        DemoVoiceBufferState::Buffering,
    );
    assert_eq!(hook2, DemoDeltaFrameHook::FreezeDeltaFrame);
    assert!((player.scene_frame - 1.0).abs() < 1e-4);
    assert!(!player.voice_started);
    assert!((player.voice_stall_secs - (1.0 / 30.0)).abs() < 1e-5);

    // Tick 3: buffer becomes Ready -> ResetDeltaFrame (`shResetDF`), voice starts (`0x100`), frame advances
    let hook3 =
        player.tick_with_voice_buffer_sync(1.0 / 30.0, false, None, DemoVoiceBufferState::Ready);
    assert_eq!(hook3, DemoDeltaFrameHook::ResetDeltaFrame);
    assert!(player.voice_started);
    assert!(player.pending_voice_trigger);
    assert!((player.scene_frame - 2.0).abs() < 1e-4);
}

#[test]
fn test_drama_demo_main_preload_and_stream_start_mutually_exclusive_when_stream_start_le_1() {
    for stream_start in [0i16, 1i16] {
        let mut info = crate::cutscene::catalog::DRAMA_DEMO_CATALOG[0];
        info.stream_no = 118;
        info.stream_start = stream_start;
        let mut player = DramaDemoPlayer::new(info, minimal_demo_script(100), false);

        // Even with Ready buffer and `stream_start <= 1`, Tick 1 must ONLY run the `0x80` preload branch
        // (`Event/demoview.c:93-116` / `sh2pc.exe` `FUN_004a2110` `if / else if`).
        let hook1 = player.tick_with_voice_buffer_sync(
            1.0 / 30.0,
            false,
            None,
            DemoVoiceBufferState::Ready,
        );
        assert_eq!(hook1, DemoDeltaFrameHook::ResetDeltaFrame);
        assert!(player.voice_preload_requested);
        assert!(
            !player.voice_started,
            "0x80 preload and 0x100 stream_start must not both fire on tick 1 (stream_start={stream_start})"
        );
        assert!(!player.pending_voice_trigger);

        // Tick 2 now enters the `else if` (`0x100`) branch and triggers voice playback.
        let hook2 = player.tick_with_voice_buffer_sync(
            1.0 / 30.0,
            false,
            None,
            DemoVoiceBufferState::Ready,
        );
        assert_eq!(hook2, DemoDeltaFrameHook::ResetDeltaFrame);
        assert!(player.voice_started);
        assert!(player.pending_voice_trigger);
    }
}

#[test]
fn test_drama_demo_fade_ps2_q12_letterbox_geometry() {
    let info = crate::cutscene::catalog::DRAMA_DEMO_CATALOG[0];
    let mut player = DramaDemoPlayer::new_with_widescreen(
        info,
        minimal_demo_script(100),
        4.0 / 3.0,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    player.border_mode = CutsceneBorderMode::Enabled;

    // `Check_Filter_Soft() == 0` -> authentic Q12 letterbox bars active
    let rects = player
        .ps2_letterbox_geometry(false)
        .expect("letterbox bars active in 4:3 when Check_Filter_Soft == 0");
    assert_eq!(rects.top_q12, [-4096, -4096, 4096, -3072]);
    assert_eq!(rects.bottom_q12, [-4096, 3072, 4096, 4096]);
    assert!((rects.bar_height_fraction - 0.125).abs() < 1e-6);

    // `Check_Filter_Soft() != 0` -> DramaDemoFade skips drawing bars
    assert!(player.ps2_letterbox_geometry(true).is_none());
}

#[test]
fn test_sh2_223_haka_agl_end_of_track_clamps_to_total_minus_one() {
    let info = crate::cutscene::catalog::find_drama_demo_by_id("haka_agl")
        .expect("haka_agl must exist in catalog");
    // `haka_agl.dds` has 3284 frames (`0..=3283`); Angela's `anm_frame_offset = 156`, so
    // frame `3283 + 156 = 3439` is the final frame of `haka_agl`, while `3284 + 156 = 3440`
    // is frame 0 of `haka_agl_h` (`sh2pc.exe` `dangela_anime_adr_list[14]` `0x0dba`).
    let mut player = DramaDemoPlayer::new(*info, minimal_demo_script(3284), false);
    assert_eq!(player.total_frames(), 3284);
    assert_eq!(player.max_scene_frame(), 3283.0);

    // 1. `seek_to_frame` clamps past-end values to `total_frames - 1`.
    player.seek_to_frame(4000.0, false);
    assert_eq!(player.scene_frame, 3283.0);

    // 2. End-of-track completion clamps `scene_frame` to `3283.0` (`total_frames - 1`) and
    // finishes immediately per `SLUS_202.28` `DdsPlay` (`0x001b1980`) / `sh2pc.exe` `FUN_004a13c0`
    // (`0x004a13c0`), even when `voice_pos_secs` still reports trailing audio (`SH2-223`, `SH2-227`).
    player.voice_preload_requested = true;
    player.voice_started = true;
    player.tick_with_voice_buffer_sync(1.0, false, Some(200.0), DemoVoiceBufferState::Playing);
    assert_eq!(player.scene_frame, 3283.0);
    assert_eq!(player.step, DramaDemoStep::Finished);

    // 3. `skip()` on an already-finished session keeps `scene_frame == 3283.0`.
    player.skip();
    assert_eq!(player.step, DramaDemoStep::Finished);
    assert_eq!(player.scene_frame, 3283.0);
}

#[test]
fn test_sh2_227_cutscene_exits_immediately_at_total_frames_except_tenbou() {
    // Standard cutscenes (`haka_agl` #3, `first_battle` #6, `first_battle_after` #7,
    // `first_battle_exit` #8) must finish immediately at `scene_frame >= total_frames`
    // without hanging on trailing voice audio (`DdsPlay` `0x001b1980` / `0x004a13c0`).
    for &(demo_id, total_frames) in &[
        ("haka_agl", 3284u32),
        ("first_battle", 1434u32),
        ("first_battle_after", 343u32),
        ("first_battle_exit", 1102u32),
    ] {
        let info = crate::cutscene::catalog::find_drama_demo_by_id(demo_id)
            .unwrap_or_else(|| panic!("{demo_id} must exist in catalog"));
        let mut player = DramaDemoPlayer::new(*info, minimal_demo_script(total_frames), false);
        player.voice_preload_requested = true;
        player.voice_started = true;
        player.scene_frame = (total_frames - 1) as f32;
        player.msg_frame = (total_frames - 1) as f32;

        // Advance past `total_frames` while `voice_pos_secs` is still `Some(...)`: must exit now.
        player.tick_with_voice_buffer_sync(
            2.0 / 30.0,
            true,
            Some((total_frames as f32) / 30.0 + 1.0),
            DemoVoiceBufferState::Playing,
        );
        assert_eq!(
            player.step,
            DramaDemoStep::Finished,
            "{demo_id} must exit immediately at total_frames={total_frames} without hanging on voice"
        );
        assert_eq!(player.scene_frame, (total_frames - 1) as f32);
    }

    // Exception: `tenbou` (`demo_no == 2`, 1927 frames) must hold on frame `1926` while Mary's
    // letter narration (`voice.afs[118]` / `SUBTITLES_TENBOU` up to frame `3954`) is active,
    // and finish once narration completes.
    let tenbou_info = crate::cutscene::catalog::find_drama_demo_by_id("tenbou")
        .expect("tenbou must exist in catalog");
    let mut tenbou = DramaDemoPlayer::new(*tenbou_info, minimal_demo_script(1927), false);
    tenbou.voice_preload_requested = true;
    tenbou.voice_started = true;
    tenbou.scene_frame = 1926.5;
    tenbou.msg_frame = 1926.5;
    tenbou.tick_with_voice_buffer_sync(1.0 / 30.0, true, Some(50.0), DemoVoiceBufferState::Playing);
    assert_eq!(tenbou.step, DramaDemoStep::Playing);
    assert_eq!(tenbou.scene_frame, 1926.0);

    // Once narration ends past `last_subtitle_end` (3954) with `voice_pos_secs == None`, it finishes.
    tenbou.msg_frame = 3960.0;
    tenbou.tick_with_voice_buffer_sync(1.5 / 30.0, true, None, DemoVoiceBufferState::Idle);
    assert_eq!(tenbou.step, DramaDemoStep::Finished);
    assert_eq!(tenbou.scene_frame, 1926.0);
}

#[test]
fn eddie_laura_cutscene_continuity_respects_sh2ee_world_fixes_toggle() {
    let info = crate::cutscene::catalog::find_drama_demo_by_id("bp_laura_1")
        .or_else(|| {
            (0..crate::cutscene::catalog::drama_demo_catalog_len())
                .filter_map(crate::cutscene::catalog::drama_demo_catalog_get)
                .find(|d| d.demo_no == crate::cutscene::CS_BOWL_LAURA_EDDIE_ID)
        })
        .expect("demo_no 25 (CS_BOWL_LAURA_EDDIE) must exist in catalog");

    // Vanilla (`enable_sh2ee_world_fixes == false`): ends naturally at frame 1190.0.
    let mut vanilla = DramaDemoPlayer::new(*info, minimal_demo_script(1400), false);
    vanilla.set_sh2ee_world_fixes(false);
    vanilla.scene_frame = 1189.5;
    vanilla.msg_frame = 1189.5;
    vanilla.tick(1.0 / 30.0, true);
    assert_eq!(vanilla.step, DramaDemoStep::Finished);
    assert!(!vanilla.eddie_laura_fix.fade_out_active);

    // SH2:EE (`enable_sh2ee_world_fixes == true`): continues past 1190.0 with smooth fade_alpha.
    let mut enhanced = DramaDemoPlayer::new(*info, minimal_demo_script(1400), false);
    enhanced.set_sh2ee_world_fixes(true);
    enhanced.scene_frame = 1294.0;
    enhanced.msg_frame = 1294.0;
    enhanced.tick(1.0 / 30.0, true);
    assert_eq!(enhanced.step, DramaDemoStep::Playing);
    assert!(enhanced.eddie_laura_fix.fade_out_active);
    assert!(
        enhanced.fade_alpha > 0.4 && enhanced.fade_alpha < 0.6,
        "expected smooth mid-tail fade_alpha, got {}",
        enhanced.fade_alpha
    );
}

#[test]
fn test_sh2_498_skip_uses_drama_demo_skip_last_fov_scale_and_preserves_on_resize() {
    use crate::cutscene::widescreen::{
        compute_widescreen_vertical_fov_radians, AUTHORED_4X3_ASPECT, STANDARD_16X9_ASPECT,
    };
    use sh2_assets::formats::demo::DemoCameraOp;

    // Script with an explicit camera plane (500.0) so `fov_y_radians` reflects the exact scale.
    let mut script = minimal_demo_script(120);
    script.records[0]
        .camera_ops
        .push(DemoCameraOp::Plane(500.0));

    for &(demo_no, expected_play_scale, expected_skip_scale) in &[
        (7u16, 1.1_f32, 1.15_f32),
        (90u16, 0.91_f32, 1.0_f32),
        (93u16, 0.91_f32, 1.0_f32),
        (100u16, 1.5_f32, 1.0_f32),
    ] {
        let mut info = crate::cutscene::catalog::DRAMA_DEMO_CATALOG[0];
        info.demo_no = demo_no;
        let mut player = DramaDemoPlayer::new(info, script.clone(), false);

        // During playback (`FUN_004a13c0` `DdsPlay`), camera uses `demo_fov_scale_for_demo_no`.
        let expected_play_fov = compute_widescreen_vertical_fov_radians(
            500.0,
            expected_play_scale,
            AUTHORED_4X3_ASPECT,
            CutsceneWidescreenMode::Pillarbox4x3,
        );
        assert_eq!(
            player.camera.fov_y_radians.to_bits(),
            expected_play_fov.to_bits(),
            "demo_no={demo_no} playback FOV mismatch"
        );

        // After `skip()` (`FUN_004a09f0` `DramaDemoSkipLast`), camera uses `demo_skip_last_fov_scale_for_demo_no`.
        player.skip();
        assert!(player.skipped_to_last);
        let expected_skip_fov = compute_widescreen_vertical_fov_radians(
            500.0,
            expected_skip_scale,
            AUTHORED_4X3_ASPECT,
            CutsceneWidescreenMode::Pillarbox4x3,
        );
        assert_eq!(
            player.camera.fov_y_radians.to_bits(),
            expected_skip_fov.to_bits(),
            "demo_no={demo_no} skip-last FOV mismatch"
        );

        // Resizing via `set_viewport_dimensions` while skipped must preserve the skip-last FOV scale.
        player.set_viewport_dimensions(1920.0, 1080.0, CutsceneWidescreenMode::Sh2eeZoom16x9);
        let expected_resized_skip_fov = compute_widescreen_vertical_fov_radians(
            500.0,
            expected_skip_scale,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        assert_eq!(
            player.camera.fov_y_radians.to_bits(),
            expected_resized_skip_fov.to_bits(),
            "demo_no={demo_no} skip-last FOV must be preserved across set_viewport_dimensions"
        );
    }
}
