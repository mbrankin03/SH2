//! Duplicate managed-2D ID, `>= 40000` bypass, priority-1 skip, `NaN`/negative volume
//! sanitization, and 60 Hz `call_pos` slew tests for retail `sh2pc.exe` `FUN_00516e90`
//! (`0x00516e90`) / `FUN_005169f0` (`0x005169f0`) (`SH2-473`).

use glam::{Mat4, Vec3};
use sh2_audio::*;

fn listener(room_id: u16) -> SeListenerContext {
    SeListenerContext {
        camera_pos: Vec3::ZERO,
        player_pos: Vec3::ZERO,
        wvs_matrix: Mat4::IDENTITY,
        room_id,
    }
}

#[test]
fn test_se_2d_duplicate_id_updates_slot_and_dispatches_call_pos_change() {
    let mut pool = SePoolManager::default();
    let room10 = listener(10);
    let mut actions = Vec::new();
    let m2d = SE_FLAG_MANAGED_2D;

    // 1. Spawn initial managed 2D slot at (750, 0, 1000) -> atten 0, dir 0.
    let res = pool.call_pos(
        1.0,
        12_009,
        Some(Vec3::new(750.0, 0.0, 1000.0)),
        m2d,
        &room10,
        &mut actions,
    );
    assert_eq!(res, SeCallResult::Played2d { se_id: 12_009 });
    assert!(matches!(
        actions.as_slice(),
        [SeBackendAction::Play2d {
            se_id: 12_009,
            direction_deg: 0,
            attenuation_byte: 0,
            looping: true
        }]
    ));

    // Advance timer (0.25s), duck_fade (0.125 at ±dt * 0.5), and atten (0 -> 32) via tick_2d.
    actions.clear();
    pool.tick_2d(&room10, BgmDuckingMode::PausedOrMenu, 0.25, &mut actions);
    let before = pool.slots_2d[0].expect("slot 0 active");
    assert_eq!(
        (before.last_attenuation_byte, before.last_direction_deg),
        (32, 0)
    );
    assert!((before.timer_secs - 0.25).abs() < 1e-6 && (before.duck_fade - 0.125).abs() < 1e-6);

    // 2. Duplicate call with updated room/pos/vol/flags (+NO_DISTANCE), dt = 0.125s (`max_step = 16`).
    //    Target atten = 127 (raw 0.5, NOT 0.5 * duck_fade), dir = +70 -> slewed (32, 0) -> (48, 16).
    let room12 = listener(12);
    let pos2 = Vec3::new(-1250.0, 0.0, 0.0);
    let flags2 = m2d | SE_FLAG_NO_DISTANCE;
    actions.clear();
    let dup = pool.call_pos_with_dt(
        0.5,
        12_009,
        Some(pos2),
        flags2,
        &room12,
        0.125,
        &mut actions,
    );
    assert_eq!(dup, SeCallResult::Played2d { se_id: 12_009 });
    assert_eq!(
        actions,
        vec![SeBackendAction::Update2d {
            se_id: 12_009,
            direction_deg: 16,
            attenuation_byte: 48
        }]
    );
    assert!(pool.slots_2d[1].is_none());
    let after = pool.slots_2d[0].expect("slot 0 active");
    assert_eq!(
        (after.room_id, after.position, after.flags),
        (12, Some(pos2), flags2)
    );
    assert_eq!(
        (after.base_volume, after.timer_secs, after.duck_fade),
        (0.5, 0.0, 0.0)
    );
    assert_eq!(
        (after.last_attenuation_byte, after.last_direction_deg),
        (48, 16)
    );

    // 3. Preserve non-zero `slew_frac_remainder` (`0.5 + (1/256)*128 = 1.0`), clamp volume (>1 -> 1),
    //    and clear `position` to `None`.
    pool.slots_2d[0].as_mut().unwrap().slew_frac_remainder = 0.5;
    actions.clear();
    let dup2 = pool.call_pos_with_dt(1.5, 12_009, None, m2d, &room12, 1.0 / 256.0, &mut actions);
    assert_eq!(dup2, SeCallResult::Played2d { se_id: 12_009 });
    assert_eq!(
        actions,
        vec![SeBackendAction::Update2d {
            se_id: 12_009,
            direction_deg: 15,
            attenuation_byte: 47
        }]
    );
    let after2 = pool.slots_2d[0].expect("slot 0 active");
    assert_eq!(
        (
            after2.position,
            after2.base_volume,
            after2.slew_frac_remainder
        ),
        (None, 1.0, 0.0)
    );

    // 4. Fill all 4 slots: duplicate update succeeds, 5th distinct ID returns `NotPlayed`.
    for id in [12_010, 12_011, 12_012] {
        actions.clear();
        assert_eq!(
            pool.call_pos(1.0, id, None, m2d, &room12, &mut actions),
            SeCallResult::Played2d { se_id: id }
        );
    }
    assert!(pool.slots_2d.iter().all(|s| s.is_some()));

    actions.clear();
    assert_eq!(
        pool.call_pos_with_dt(
            0.25,
            12_012,
            Some(pos2),
            flags2,
            &room12,
            0.125,
            &mut actions
        ),
        SeCallResult::Played2d { se_id: 12_012 }
    );
    assert!(matches!(
        actions.as_slice(),
        [SeBackendAction::Update2d { se_id: 12_012, .. }]
    ));

    actions.clear();
    assert_eq!(
        pool.call_pos_with_dt(1.0, 12_013, None, m2d, &room12, 0.125, &mut actions),
        SeCallResult::NotPlayed
    );
    assert!(actions.is_empty());
}

#[test]
fn test_se_2d_duplicate_id_above_40000_stays_2d() {
    // Retail `sh2pc.exe` `FUN_00516e90` (`0x00516e90`): duplicate branch returns at `0x5170ee`,
    // bypassing `cmp esi, 0x9c40` (`40_000`) at `0x51706e`.
    let mut pool = SePoolManager::default();
    let ctx = listener(7);
    let mut actions = Vec::new();
    let id_high = 40_005;

    // Seed slot 0 directly to represent an already-active managed 2D slot with `se_id >= 40_000`.
    pool.slots_2d[0] = Some(Se2dSlot {
        se_id: id_high,
        room_id: 7,
        position: None,
        base_volume: 1.0,
        flags: SE_FLAG_MANAGED_2D,
        timer_secs: 1.5,
        duck_fade: 0.5,
        last_attenuation_byte: 0,
        last_direction_deg: 0,
        slew_frac_remainder: 0.0,
    });

    let res = pool.call_pos_with_dt(
        0.5,
        id_high,
        Some(Vec3::new(750.0, 0.0, 1000.0)),
        SE_FLAG_MANAGED_2D | SE_FLAG_NO_DISTANCE,
        &ctx,
        0.125,
        &mut actions,
    );
    assert_eq!(res, SeCallResult::Played2d { se_id: id_high });
    assert_eq!(
        actions,
        vec![SeBackendAction::Update2d {
            se_id: id_high,
            direction_deg: 0,
            attenuation_byte: 16,
        }]
    );
    assert!(!pool.is_3d_playing(id_high));
    assert_eq!(pool.slots_2d[0].unwrap().timer_secs, 0.0);
    assert_eq!(pool.slots_2d[0].unwrap().duck_fade, 0.0);
}

#[test]
fn test_se_2d_managed_with_prio1_skips_duplicate_branch() {
    // `(flags & 8) != 0 && (flags & 3) == 0`: `SE_FLAG_MANAGED_2D | SE_FLAG_PRIO_1` (`0x09`)
    // must skip the duplicate managed-2D branch and route via priority-1 2D↔3D instead.
    let mut pool = SePoolManager::new(vec![Se2d3dMapping {
        id_2d: 12_009,
        id_3d: 40_221,
        bank_id: 1,
    }]);
    pool.active_3d_bank = 1;
    let ctx = listener(3);
    let mut actions = Vec::new();

    pool.call_pos(1.0, 12_009, None, SE_FLAG_MANAGED_2D, &ctx, &mut actions);
    pool.tick_2d(&ctx, BgmDuckingMode::Normal, 0.5, &mut actions);
    let before = pool.slots_2d[0].unwrap();
    assert!((before.timer_secs - 0.5).abs() < 1e-6);
    assert!((before.duck_fade - 0.25).abs() < 1e-6);

    actions.clear();
    let res = pool.call_pos_with_dt(
        0.2,
        12_009,
        Some(Vec3::new(750.0, 0.0, 1000.0)),
        SE_FLAG_MANAGED_2D | SE_FLAG_PRIO_1,
        &ctx,
        0.125,
        &mut actions,
    );
    assert_eq!(
        res,
        SeCallResult::Played3d {
            channel: 0,
            se_id: 40_221,
        }
    );
    assert!(matches!(
        actions.as_slice(),
        [SeBackendAction::Play3d {
            channel: 0,
            se_id: 40_221,
            ..
        }]
    ));
    // Existing managed-2D slot must remain untouched.
    let after = pool.slots_2d[0].unwrap();
    assert_eq!(after.timer_secs, before.timer_secs);
    assert_eq!(after.duck_fade, before.duck_fade);
    assert_eq!(after.base_volume, before.base_volume);
    assert_eq!(after.flags, SE_FLAG_MANAGED_2D);
}

#[test]
fn test_se_2d_non_finite_and_negative_volume_sanitized() {
    let ctx = listener(5);
    let pos = Vec3::new(750.0, 0.0, 1000.0);

    for bad_vol in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
        for (position, flags) in [
            (None, SE_FLAG_MANAGED_2D),
            (Some(pos), SE_FLAG_MANAGED_2D | SE_FLAG_NO_DISTANCE),
            (Some(pos), SE_FLAG_MANAGED_2D),
        ] {
            let mut pool = SePoolManager::default();
            let mut actions = Vec::new();
            let res = pool.call_pos(bad_vol, 12_009, position, flags, &ctx, &mut actions);
            assert_eq!(res, SeCallResult::Played2d { se_id: 12_009 });
            assert!(matches!(
                actions.as_slice(),
                [SeBackendAction::Play2d {
                    se_id: 12_009,
                    attenuation_byte: 255,
                    ..
                }]
            ));
            let slot = pool.slots_2d[0].unwrap();
            assert_eq!(slot.base_volume, 0.0, "new slot for {bad_vol}");
            assert_eq!(slot.last_attenuation_byte, 255);

            // Duplicate update with bad volume must also sanitize to `0.0` / target `255` (never `0`).
            actions.clear();
            let dup =
                pool.call_pos_with_dt(bad_vol, 12_009, position, flags, &ctx, 2.0, &mut actions);
            assert_eq!(dup, SeCallResult::Played2d { se_id: 12_009 });
            assert!(matches!(
                actions.as_slice(),
                [SeBackendAction::Update2d {
                    se_id: 12_009,
                    attenuation_byte: 255,
                    ..
                }]
            ));
            assert_eq!(pool.slots_2d[0].unwrap().base_volume, 0.0);

            // Direct `call_pos_change` with bad volume must target `255` (never `0`).
            actions.clear();
            pool.call_pos_change(bad_vol, 12_009, position, flags, &ctx, 2.0, &mut actions);
            assert!(matches!(
                actions.as_slice(),
                [SeBackendAction::Update2d {
                    se_id: 12_009,
                    attenuation_byte: 255,
                    ..
                }]
            ));
        }
    }
}

#[test]
fn test_call_pos_uses_60hz_step_for_duplicate_slew() {
    let mut pool = SePoolManager::default();
    let ctx = listener(9);
    let mut actions = Vec::new();

    // Start at (750, 0, 1000) -> atten 0, dir 0.
    pool.call_pos(
        1.0,
        12_009,
        Some(Vec3::new(750.0, 0.0, 1000.0)),
        SE_FLAG_MANAGED_2D,
        &ctx,
        &mut actions,
    );
    assert_eq!(pool.slots_2d[0].unwrap().last_attenuation_byte, 0);
    assert_eq!(pool.slots_2d[0].unwrap().last_direction_deg, 0);

    // Duplicate `call_pos` delegates with `1.0 / 60.0` s -> `floor((1/60) * 128) = 2` units.
    actions.clear();
    let res = pool.call_pos(
        0.0,
        12_009,
        Some(Vec3::new(-1250.0, 0.0, 0.0)),
        SE_FLAG_MANAGED_2D | SE_FLAG_NO_DISTANCE,
        &ctx,
        &mut actions,
    );
    assert_eq!(res, SeCallResult::Played2d { se_id: 12_009 });
    assert_eq!(
        actions,
        vec![SeBackendAction::Update2d {
            se_id: 12_009,
            direction_deg: 2,
            attenuation_byte: 2,
        }]
    );
}
