use super::*;

#[test]
fn test_make_ideal_cam_pos_by_head_pos_normal_and_warp() {
    let chara = Vec3::new(1000.0, 0.0, 2000.0);
    let head = Vec3::new(1000.0, -1650.0, 2000.0);
    let pos = make_ideal_cam_pos_by_head_pos(0, chara, -850.0, head, 0.0);
    let expected_ang = regulate_angle(SELF_VIEW_HEAD_AZIMUTH_OFS_RAD);
    assert!((pos.x - (1000.0 + expected_ang.sin() * 90.0)).abs() < 1e-3);
    assert!((pos.y - (-1600.0)).abs() < 1e-3);
    assert!((pos.z - (2000.0 + expected_ang.cos() * 90.0)).abs() < 1e-3);

    let warp_pos = make_ideal_cam_pos_by_head_pos(VC_FLAG_WARP_WATCH, chara, -850.0, head, 0.0);
    assert_eq!(warp_pos, Vec3::new(1000.0, -850.0, 2000.0));
}

#[test]
fn test_ret_far_watch_rate_golden_vectors() {
    // Chase with search pressed -> 1.0; inhibited by VC_RD_INVALID_SV_F -> 0.0
    let r1 = ret_far_watch_rate(
        true,
        CamMovementType::Chase,
        0,
        0,
        false,
        0.0,
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
    );
    assert_eq!(r1.rate, 1.0);
    assert!(!r1.trigger_fix_ang_warp);

    let r_inhibit = ret_far_watch_rate(
        true,
        CamMovementType::Chase,
        0,
        VC_RD_INVALID_SV_F,
        false,
        0.0,
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
    );
    assert_eq!(r_inhibit.rate, 0.0);

    // FixedAngle indoor search triggers vcWarpForFixAngCam
    let r_fix = ret_far_watch_rate(
        true,
        CamMovementType::FixedAngle,
        0,
        0,
        false,
        0.0,
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
    );
    assert_eq!(r_fix.rate, 0.0);
    assert!(r_fix.trigger_fix_ang_warp);

    // ThroughDoor at dist=0 -> 0.9; at dist=400 facing along +Z -> 0.45
    let r_td0 = ret_far_watch_rate(
        false,
        CamMovementType::ThroughDoor,
        0,
        0,
        false,
        0.0,
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
    );
    assert!((r_td0.rate - 0.9).abs() < 1e-5);

    let r_td400 = ret_far_watch_rate(
        false,
        CamMovementType::ThroughDoor,
        0,
        0,
        false,
        400.0,
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, 400.0),
        0.0,
    );
    assert!((r_td400.rate - 0.45).abs() < 1e-5);
}

#[test]
fn test_ret_self_view_effect_rate_knees() {
    let head = Vec3::new(0.0, -1600.0, 0.0);
    // Mode 3, head_dist=200 (<250), enemy=3000 (>2000) -> 1.0
    assert!(
        (ret_self_view_effect_rate(
            CamMovementType::SelfView,
            Vec3::new(0.0, -1600.0, -200.0),
            head,
            3000.0
        ) - 1.0)
            .abs()
            < 1e-5
    );
    // Mode 3, head_dist=425 (midpoint of 250..600 -> 0.5), enemy=1500 (midpoint of 1000..2000 -> 0.5) -> 0.25
    assert!(
        (ret_self_view_effect_rate(
            CamMovementType::SelfView,
            Vec3::new(0.0, -1600.0, -425.0),
            head,
            1500.0
        ) - 0.25)
            .abs()
            < 1e-5
    );
    // Mode 5 caps at 0.35
    assert!(
        (ret_self_view_effect_rate(
            CamMovementType::ThroughDoor,
            Vec3::new(0.0, -1600.0, -100.0),
            head,
            3000.0
        ) - 0.35)
            .abs()
            < 1e-5
    );
    // Enemy < 1000 mm suppresses to 0.0
    assert_eq!(
        ret_self_view_effect_rate(CamMovementType::SelfView, head, head, 999.0),
        0.0
    );
}

#[test]
fn test_make_far_watch_tgt_pos_boat_and_enemy_pullback() {
    let boat_in = FarWatchInput {
        stage_id: 2,
        area_size_type: AreaSizeType::Outdoor,
        on_boat: true,
        cam_pos: Vec3::new(0.0, -1400.0, -2000.0),
        chara_pos: Vec3::ZERO,
        chara_yaw: 0.0,
        chara_center_y: -468.75,
        neck_ang_x: 0.0,
        neck_ang_y: 0.0,
        nearest_enemy: None,
        nearest_item: None,
    };
    let boat_tgt = make_far_watch_tgt_pos(&boat_in);
    assert!((boat_tgt.z - FAR_WATCH_BOAT_RADIUS_RETAIL_MM).abs() < 1.0);
    assert!((boat_tgt.y - (-450.0)).abs() < 1.0);

    let enemy_in = FarWatchInput {
        on_boat: false,
        nearest_enemy: Some((1000.0, -800.0)),
        ..boat_in
    };
    let enemy_tgt = make_far_watch_tgt_pos(&enemy_in);
    // r = 1000 - 350 = 650 mm
    assert!((enemy_tgt.z - 650.0).abs() < 1.0);
    assert!((enemy_tgt.y - (-800.0)).abs() < 1.0);
}

#[test]
fn test_mix_self_view_effect_and_adjust_watch_y_limit() {
    let cam = Vec3::new(0.0, -1400.0, -1000.0);
    let tgt = Vec3::new(0.0, -1400.0, 1000.0);
    let (mixed, ang_z) =
        mix_self_view_effect_to_watch_tgt_pos(0.5, tgt, 0.0, cam, 0.0, [0.0, 0.0, 0.2], 0, false);
    assert!(mixed.is_finite());
    // Default anim kind halves roll (0.1), then blends by 0.5 -> 0.05
    assert!((ang_z - 0.05).abs() < 1e-5);

    // Looking straight up in Stage 9 must be clamped downward (larger Y in Y-down space)
    let high_tgt = Vec3::new(0.0, -5000.0, 1000.0);
    let clamped = adjust_watch_y_limit_high_when_far_view(high_tgt, cam, 448.0, 448.0, 9);
    assert!(clamped.y > high_tgt.y);
}
