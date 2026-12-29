//! Frame-rate-independent `SeCallPosChange` (`0x001926e0` / `FUN_005169f0` `0x005169f0`)
//! slew-rate accumulator regression tests (`SH2-452`).

use glam::{Mat4, Vec3};

use super::{SeBackendAction, SeListenerContext, SePoolManager, SE_FLAG_MANAGED_2D};

fn listener() -> SeListenerContext {
    SeListenerContext {
        camera_pos: Vec3::ZERO,
        player_pos: Vec3::ZERO,
        wvs_matrix: Mat4::IDENTITY,
        room_id: 0x42,
    }
}

#[test]
fn sh2_452_slew_reaches_target_attenuation_at_240fps_and_playtest_203fps() {
    let ctx = listener();

    for (fps, expected_max_frames) in [
        (60.0_f32, 125usize),
        (203.15_f32, 415usize),
        (240.0_f32, 490usize),
    ] {
        let dt = 1.0 / fps;
        let mut pool = SePoolManager::new(Vec::new());
        let mut actions = Vec::new();
        // Spawn `0x4654` silently at `volume = 0.0` (`atten = 255`), matching `labyrinth.rs:129`.
        pool.call_pos(0.0, 0x4654, None, SE_FLAG_MANAGED_2D, &ctx, &mut actions);
        assert_eq!(pool.slots_2d[0].unwrap().last_attenuation_byte, 255);

        let mut reached_frame = None;
        for frame in 1..=expected_max_frames {
            actions.clear();
            pool.call_pos_change(
                1.0,
                0x4654,
                None,
                SE_FLAG_MANAGED_2D,
                &ctx,
                dt,
                &mut actions,
            );
            if let Some(SeBackendAction::Update2d {
                attenuation_byte: 0,
                ..
            }) = actions.last()
            {
                reached_frame = Some(frame);
                break;
            }
        }
        let frame = reached_frame.unwrap_or_else(|| {
            panic!(
                "At {fps} FPS, attenuation froze at {} instead of reaching 0",
                pool.slots_2d[0].unwrap().last_attenuation_byte
            )
        });
        let elapsed_secs = frame as f32 * dt;
        // Exact `255 / 128 = 1.9921875 s` ramp rate across 60 FPS, 203.15 FPS, and 240 FPS.
        assert!(
            (elapsed_secs - 255.0 / 128.0).abs() < 0.03,
            "At {fps} FPS, expected ~1.992s ramp, got {elapsed_secs:.4}s (frame {frame})"
        );
        // Fractional remainder must reset to 0.0 once target attenuation & direction are reached.
        assert_eq!(pool.slots_2d[0].unwrap().slew_frac_remainder, 0.0);
    }
}

#[test]
fn sh2_452_slew_advances_pan_direction_at_240fps_and_resets_remainder() {
    let ctx = listener();
    let mut pool = SePoolManager::new(Vec::new());
    let mut actions = Vec::new();
    // Spawn directly ahead in PS2 camera space (`x = 750 mm` offsets `SE_DIR_CAMERA_X_OFFSET_MM`,
    // `+Z` forward -> `dir_deg = 0`), then move left (`x = -2000, z = 0` -> positive `dir_deg`).
    let start_pos = Vec3::new(750.0, 0.0, 2000.0);
    let target_pos = Vec3::new(-2000.0, 0.0, 0.0);
    let target_dir = crate::sfx_bank::se_call_pos_direction(ctx.wvs_matrix, target_pos);
    assert!(
        target_dir > 50,
        "expected positive left target_dir, got {target_dir}"
    );

    pool.call_pos(
        1.0,
        0x2742,
        Some(start_pos),
        SE_FLAG_MANAGED_2D,
        &ctx,
        &mut actions,
    );
    assert_eq!(pool.slots_2d[0].unwrap().last_direction_deg, 0);

    let dt = 1.0 / 240.0;
    let mut prev_dir = 0;
    for _ in 0..240 {
        actions.clear();
        pool.call_pos_change(
            1.0,
            0x2742,
            Some(target_pos),
            SE_FLAG_MANAGED_2D,
            &ctx,
            dt,
            &mut actions,
        );
        let cur_dir = i32::from(pool.slots_2d[0].unwrap().last_direction_deg);
        assert!(cur_dir >= prev_dir, "direction must slew monotonically");
        prev_dir = cur_dir;
    }
    let slot = pool.slots_2d[0].unwrap();
    assert_eq!(
        i32::from(slot.last_direction_deg),
        target_dir,
        "at 240 FPS pan direction must reach target instead of freezing at 0"
    );
    assert_eq!(slot.slew_frac_remainder, 0.0);
}
