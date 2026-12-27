use super::*;

#[test]
fn golden_all_14_water_room_profiles_match_water_enhancement_cpp() {
    let rooms = [
        (ROOM_FOREST_CEMETERY, 0.005, 0.04, 0.1, 0.85, 400.0, true),
        (ROOM_TOWN_LAKE, 0.005, 0.04, 0.07, 1.0, 400.0, true),
        (ROOM_TOWN_EAST, 0.005, 0.04, 0.07, 1.0, 400.0, true),
        (ROOM_APT_W_STAIRCASE_N, 0.01, 0.04, 0.035, 2.0, 150.0, false),
        (ROOM_STRANGE_AREA_2_B, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (ROOM_LAB_BOTTOM_C, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (ROOM_LAB_BOTTOM_E, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (ROOM_LAB_BOTTOM_F, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (ROOM_LAB_BOTTOM_G, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (ROOM_LAB_BOTTOM_H, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (ROOM_LAB_BOTTOM_I, 0.01, 0.04, 0.017, 2.0, 150.0, false),
        (
            ROOM_HTL_ALT_EMPLOYEE_STAIRS,
            0.01,
            0.009,
            0.05,
            0.45,
            150.0,
            false,
        ),
        (ROOM_HTL_ALT_BAR, 0.01, 0.009, 0.05, 0.45, 150.0, false),
        (
            ROOM_HTL_ALT_BAR_KITCHEN,
            0.01,
            0.009,
            0.05,
            0.45,
            150.0,
            false,
        ),
        (ROOM_HTL_ALT_ELEVATOR, 0.01, 0.009, 0.05, 0.45, 150.0, false),
        (
            ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
            0.01,
            0.009,
            0.05,
            0.45,
            150.0,
            false,
        ),
        (ROOM_FINAL_BOSS_RM, 0.01, 0.009, 0.05, 0.45, 150.0, false),
    ];

    for (room_id, dudv, dudv_spec, spec, spec_uv, shore, is_ext) in rooms {
        let p = water_room_profile(room_id, 0).expect("room must have profile");
        assert!((p.dudv_scale - dudv).abs() < 1e-6, "room {room_id:#x}");
        assert!(
            (p.dudv_spec_scale - dudv_spec).abs() < 1e-6,
            "room {room_id:#x}"
        );
        assert!((p.spec_mult - spec).abs() < 1e-6, "room {room_id:#x}");
        assert!((p.spec_uv_mult - spec_uv).abs() < 1e-6, "room {room_id:#x}");
        assert!(
            (p.shoreline_depth_mm - shore).abs() < 1e-6,
            "room {room_id:#x}"
        );
        assert_eq!(p.is_exterior, is_ext, "room {room_id:#x}");
    }

    let leave = water_room_profile(ROOM_FOREST_CEMETERY, CS_END_LEAVE_LETTER).unwrap();
    assert!((leave.spec_mult - 0.05).abs() < 1e-6);
    assert!(water_room_profile(0x01, 0).is_none());
}

#[test]
fn golden_get_base_uv_offset_and_dudv_scroll() {
    let cem = water_base_uv_offset(ROOM_FOREST_CEMETERY, 0, 10_000, [9999.0, 9999.0]);
    assert!((cem[0] - 19.9).abs() < 1e-4, "cem.u={}", cem[0]);
    assert!((cem[1] - 0.3).abs() < 1e-4, "cem.v={}", cem[1]);

    let lake = water_base_uv_offset(ROOM_TOWN_LAKE, 0, 10_000, [3000.0, -6000.0]);
    assert!((lake[0] - 20.6).abs() < 1e-4, "lake.u={}", lake[0]);
    assert!((lake[1] - -1.8).abs() < 1e-4, "lake.v={}", lake[1]);

    let rebirth = water_base_uv_offset(
        ROOM_TOWN_LAKE,
        CS_END_REBIRTH_EPILOGUE,
        10_000,
        [3000.0, -6000.0],
    );
    assert!((rebirth[0] - 19.7).abs() < 1e-4, "rebirth.u={}", rebirth[0]);
    assert!((rebirth[1] - 0.3).abs() < 1e-4, "rebirth.v={}", rebirth[1]);

    assert_eq!(
        water_base_uv_offset(ROOM_HTL_ALT_BAR, 0, 10_000, [1000.0, 1000.0]),
        [0.0, 0.0]
    );
    assert!((water_dudv_uv_addition(10_000) - 0.5).abs() < 1e-6);
}

#[test]
fn golden_hotel_water_cpp_overrides() {
    let kitchen = hotel_water_override(ROOM_HTL_ALT_BAR_KITCHEN, true).unwrap();
    assert_eq!(kitchen.ambient_off_rgb, Some([150.0, 150.0, 150.0]));
    assert_eq!(kitchen.specular_rgb, Some([255.0, 255.0, 255.0]));

    let stairs = hotel_water_override(ROOM_HTL_ALT_EMPLOYEE_STAIRS, true).unwrap();
    assert_eq!(stairs.ambient_off_rgb, Some([300.0, 300.0, 300.0]));
    assert_eq!(stairs.specular_rgb, Some([64.0, 64.0, 64.0]));

    let apt = hotel_water_override(ROOM_APT_W_STAIRCASE_N, true).unwrap();
    assert_eq!(apt.ambient_off_alpha, Some(128.0));

    let hall_vanilla = hotel_water_override(ROOM_HTL_ALT_EMPLOYEE_HALL_BF, false).unwrap();
    assert_eq!(hall_vanilla.ambient_off_rgb, Some([100.0, 100.0, 100.0]));
    assert_eq!(hall_vanilla.ambient_off_alpha, Some(255.0));
    assert!((hall_vanilla.z_uv_stretch - 1.75).abs() < 1e-6);

    let hall_ee = hotel_water_override(ROOM_HTL_ALT_EMPLOYEE_HALL_BF, true).unwrap();
    assert!((hall_ee.z_uv_stretch - 1.0).abs() < 1e-6);
}

#[test]
fn golden_hh_class_water_10_to_15_area_info_specular_and_spotlight() {
    assert_eq!(WATER_10_FINAL_BOSS.uv_center, 128.0);
    assert_eq!(WATER_11_HOTEL_BAR.uv_center, 0.0);
    assert_eq!(
        indoor_water_spec_for_room(ROOM_HTL_ALT_EMPLOYEE_HALL_BF)
            .unwrap()
            .areas
            .len(),
        4
    );
    // `SLUS_202.28` `0x370910[35]` = `Water_13` -> `0xAB` (`amb_alpha = 32.0`, `hbstair00.tbn2`)
    // `SLUS_202.28` `0x370910[36]` = `Water_14` -> `0xB8` (`amb_alpha = 128.0`, `passba00.tbn2`)
    let stairs = indoor_water_spec_for_room(ROOM_HTL_ALT_EMPLOYEE_STAIRS).unwrap();
    assert_eq!(stairs.amb_alpha, 32.0);
    assert_eq!(stairs.areas[0].origin_mm, [-101_200.0, -320.0, -20_600.0]);
    assert_eq!(stairs.texture_rel_path, "pic/effect/hbstair00.tbn2");

    let elevator = indoor_water_spec_for_room(ROOM_HTL_ALT_ELEVATOR).unwrap();
    assert_eq!(elevator.amb_alpha, 128.0);
    assert_eq!(elevator.areas[0].origin_mm, [-18_800.0, -360.0, -57_200.0]);
    assert_eq!(elevator.texture_rel_path, "pic/effect/passba00.tbn2");

    // `HH_Class_Water_10` (`0xBB`): Y cull when `player_y < -6000.0` mm (`0x0025fa00:390`).
    assert!(WATER_10_FINAL_BOSS.is_visible_for_player_y(-5_999.0));
    assert!(!WATER_10_FINAL_BOSS.is_visible_for_player_y(-6_001.0));

    // All 7 Historical Society & Labyrinth rooms (`Water_01, 03, 04, 06, 07, 08, 09`).
    let lab_expected = [
        (
            ROOM_STRANGE_AREA_2_B,
            5,
            "pic/effect/gesui01.tbn2",
            WATER_01_COS_BETA_MIN,
            60.0,
        ),
        (
            ROOM_LAB_BOTTOM_E,
            4,
            "pic/effect/psground02.tbn2",
            WATER_03_04_COS_BETA_MIN,
            40.0,
        ),
        (
            ROOM_LAB_BOTTOM_I,
            7,
            "pic/effect/psground02.tbn2",
            WATER_03_04_COS_BETA_MIN,
            40.0,
        ),
        (
            ROOM_LAB_BOTTOM_H,
            8,
            "pic/effect/psground02.tbn2",
            WATER_06_07_COS_BETA_MIN,
            40.0,
        ),
        (
            ROOM_LAB_BOTTOM_G,
            7,
            "pic/effect/psground02.tbn2",
            WATER_06_07_COS_BETA_MIN,
            40.0,
        ),
        (
            ROOM_LAB_BOTTOM_F,
            7,
            "pic/effect/psground02.tbn2",
            INDOOR_WATER_COS_BETA_MIN,
            40.0,
        ),
        (
            ROOM_LAB_BOTTOM_C,
            3,
            "pic/effect/psground02.tbn2",
            INDOOR_WATER_COS_BETA_MIN,
            40.0,
        ),
    ];
    for (room_id, area_cnt, tex, cos_min, amb_a) in lab_expected {
        let spec = indoor_water_spec_for_room(room_id).expect("labyrinth/society spec must exist");
        assert_eq!(spec.areas.len(), area_cnt, "room {room_id:#x}");
        assert_eq!(spec.texture_rel_path, tex, "room {room_id:#x}");
        assert!(
            (spec.cos_beta_min - cos_min).abs() < 1e-6,
            "room {room_id:#x}"
        );
        assert_eq!(spec.amb_alpha, amb_a, "room {room_id:#x}");
    }

    let n = Vec3::new(0.0, -1.0, 0.0);
    let l = Vec3::new(0.0, -1.0, 0.0);
    assert!((indoor_water_specular(l, l, n) - 1.0).abs() < 1e-5);
    assert_eq!(indoor_water_specular(Vec3::X, l, n), 0.0);

    // `0x00269840` spotlight color ratio: half range on-axis -> 0.5; beyond range -> 0.0
    let r_half = indoor_water_spotlight_ratio(
        0.707,
        6000.0,
        Vec3::ZERO,
        Vec3::Z,
        Vec3::new(0.0, 0.0, 3000.0),
    );
    assert!((r_half - 0.5).abs() < 1e-5);
    let r_out = indoor_water_spotlight_ratio(
        0.707,
        6000.0,
        Vec3::ZERO,
        Vec3::Z,
        Vec3::new(0.0, 0.0, 6500.0),
    );
    assert_eq!(r_out, 0.0);
}

#[test]
fn golden_shoreline_alpha_smoothstep_boundaries() {
    assert_eq!(shoreline_alpha_factor(1000.0, 1000.0, 400.0), 0.0);
    assert_eq!(shoreline_alpha_factor(900.0, 1000.0, 400.0), 0.0);
    assert!((shoreline_alpha_factor(1200.0, 1000.0, 400.0) - 0.5).abs() < 1e-6);
    assert_eq!(shoreline_alpha_factor(1400.0, 1000.0, 400.0), 1.0);
    assert!((shoreline_alpha_factor(1075.0, 1000.0, 150.0) - 0.5).abs() < 1e-6);
}

#[test]
fn golden_sh2_386_water_30_apart_stairwell_spec_and_drain() {
    let spec = indoor_water_spec_for_room(ROOM_APT_W_STAIRCASE_N)
        .expect("ap88 ROOM_APT_W_STAIRCASE_N (0x21) must have HH_Class_Water_30 spec");
    assert_eq!(spec.texture_rel_path, "pic/effect/apstair00.tbn2");
    assert_eq!(spec.areas.len(), 1);
    assert_eq!(spec.areas[0].origin_mm, [98_750.0, -1_450.0, -100_850.0]);
    assert_eq!(spec.areas[0].size_xz_mm, [3_000.0, 2_400.0]);
    assert_eq!(spec.areas[0].pitch_mm, 150.0);
    assert_eq!((spec.areas[0].nx, spec.areas[0].nz), (20, 16));
    assert_eq!(spec.light_base_rgb, [48.0, 48.0, 48.0]);
    assert_eq!(spec.amb_base_rgb, [64.0, 64.0, 64.0]);
    assert_eq!(spec.ambient_off_rgba, [19.0, 19.0, 19.0, 192.0]);
    assert_eq!(spec.specular_rgba, [128.0, 128.0, 128.0, 64.0]);
    assert_eq!(spec.cos_beta_min, WATER_30_COS_BETA_MIN);
    assert!(spec.stretch_uv_01);
    assert!(spec.unconditional_specular);

    let mut drain = StairwellWaterDrainState::default();
    assert_eq!(drain.step(1.0, false, false), (0.0, false));
    let (y1, done1) = drain.step(4.0, true, false);
    assert!((y1 - 600.0).abs() < 1e-4);
    assert!(!done1);
    let (y2, done2) = drain.step(8.0, true, false);
    assert_eq!(y2, WATER_30_DRAIN_MAX_OFFSET_MM);
    assert!(done2);
    assert_eq!(
        drain.step(1.0, true, true),
        (WATER_30_DRAIN_MAX_OFFSET_MM, false)
    );
}
