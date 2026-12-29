//! Deterministic golden-vector unit tests for retail `sh2pc.exe` `Exec_PreDraw_OVfunc` /
//! `Exec_PostDraw_OVfunc` per-stage lighting, fog, and 2D filter hooks (`SH2-393`).

use super::*;
use crate::lighting::{
    is_bg_spot_active_for_room, lookup_draw_env, resolve_room_draw_env_and_night_mode,
};
use crate::scenario::ScenarioKind;

#[test]
fn town_west_sunset_300s_golden_vectors() {
    // `t = 0.0` (`elapsed = 0s`, `0x00594fa0`): daytime start
    let s0 = evaluate_town_west_sunset(0.0);
    assert!((s0.t - 0.0).abs() < 1e-6);
    assert!((s0.ambient_rgb[0] - 0.60).abs() < 1e-5);
    assert!((s0.ambient_rgb[1] - 0.55).abs() < 1e-5);
    assert!((s0.ambient_rgb[2] - 0.50).abs() < 1e-5);
    assert!((s0.dir_light_1_color[0] - 0.45).abs() < 1e-5);
    assert!((s0.dir_light_1_color[1] - 0.45).abs() < 1e-5);
    assert!((s0.dir_light_1_color[2] - 0.40).abs() < 1e-5);
    assert_eq!(s0.fog_and_clear_rgb, [0x7d, 0x7d, 0x7d]);
    assert_eq!(s0.particle_color_rgb, [1.0, 1.0, 1.0]);

    // `t = 1.0` (`elapsed = 300s`, `0x00594fa0`): full warm amber sunset
    let s1 = evaluate_town_west_sunset(300.0);
    assert!((s1.t - 1.0).abs() < 1e-6);
    assert!((s1.ambient_rgb[0] - 0.65).abs() < 1e-5);
    assert!((s1.ambient_rgb[1] - 0.65).abs() < 1e-5);
    assert!((s1.ambient_rgb[2] - 0.65).abs() < 1e-5);
    assert!((s1.dir_light_1_color[0] - 0.80).abs() < 1e-5);
    assert!((s1.dir_light_1_color[1] - 0.40).abs() < 1e-5);
    assert!((s1.dir_light_1_color[2] - 0.35).abs() < 1e-5);
    assert_eq!(s1.fog_and_clear_rgb, [89, 76, 64]);
    assert!((s1.particle_color_rgb[0] - 133.0 / 128.0).abs() < 1e-5);
    assert!((s1.particle_color_rgb[1] - 117.0 / 128.0).abs() < 1e-5);
    assert!((s1.particle_color_rgb[2] - 101.0 / 128.0).abs() < 1e-5);

    // `t = 0.5` (`elapsed = 150s`) midpoint interpolation & unit direction
    let sm = evaluate_town_west_sunset(150.0);
    assert!((sm.t - 0.5).abs() < 1e-6);
    assert!((sm.dir_light_1_color[0] - 0.625).abs() < 1e-5);
    let len = (sm.dir_light_1_dir[0].powi(2)
        + sm.dir_light_1_dir[1].powi(2)
        + sm.dir_light_1_dir[2].powi(2))
    .sqrt();
    assert!((len - 1.0).abs() < 1e-5);
}

#[test]
fn town_west_rosewater_corridor_and_sunset_flag_gating() {
    let mut state = StageDrawHookState::default();
    // Inside Rosewater Park Z-corridor (`x in [21000, 25000]`, `z = 42750` -> `zt = 0.5`)
    let rw_input = StagePreDrawInput {
        packed_map_id: 0x0003_0001,
        player_pos_mm: [23_000.0, 0.0, 42_750.0],
        flag_town_west_rosewater_done: false,
        ..Default::default()
    };
    let rw_out = evaluate_stage_predraw_hooks(&mut state, &rw_input);
    let fog = rw_out.fog_override.expect("Rosewater Z fog blend");
    assert!((fog.fog_near_mm.unwrap() - 2_587.5).abs() < 1e-3);
    assert!((fog.fog_far_mm.unwrap() - 5_762.5).abs() < 1e-3);
    assert_eq!(
        rw_out.dir_lights[1].unwrap().color,
        town_sunset::TOWN_WEST_COLOR_START
    );

    // Forced sunset complete (`flag 162`) outside Rosewater corridor
    state.town_west_sunset_start_secs = 10.0;
    let done_input = StagePreDrawInput {
        packed_map_id: 0x0003_0001,
        player_pos_mm: [0.0, 0.0, 0.0],
        play_time_secs: 20.0,
        flag_town_west_sunset_started: true,
        flag_town_west_sunset_complete: true,
        ..Default::default()
    };
    let done_out = evaluate_stage_predraw_hooks(&mut state, &done_input);
    assert_eq!(done_out.clear_color_rgb_override, Some([89, 76, 64]));
    assert!((done_out.dir_lights[1].unwrap().color[0] - 0.80).abs() < 1e-5);
}

#[test]
fn ru21_verlet_fire_lights_oscillate_and_postdraw_gates_on_demo_53() {
    let mut state = StageDrawHookState::default();
    let base = StagePreDrawInput {
        packed_map_id: MAP_ID_RU21,
        demo_id: 0,
        ticks_30hz: 0,
        ..Default::default()
    };
    let out0 = evaluate_stage_predraw_hooks(&mut state, &base);
    assert_eq!(out0.post_filter, StagePostDrawFilter::None);
    let d1_0 = out0.dir_lights[1].expect("ru21 fire light 1").direction;
    let d2_0 = out0.dir_lights[2].expect("ru21 fire light 2").direction;
    assert_eq!(out0.dir_lights[1].unwrap().color, RU21_FIRE_LIGHT_1_COLOR);
    assert_eq!(out0.dir_lights[2].unwrap().color, RU21_FIRE_LIGHT_2_COLOR);

    let step_input = StagePreDrawInput {
        packed_map_id: MAP_ID_RU21,
        demo_id: DEMO_ID_RU21_ANGELA_FIRE,
        ticks_30hz: 8,
        ..Default::default()
    };
    let out1 = evaluate_stage_predraw_hooks(&mut state, &step_input);
    assert_eq!(
        out1.post_filter,
        StagePostDrawFilter::Ru21FireGlow {
            aref: RU21_POSTDRAW_GLOW_AREF_U8,
            blend_alpha: RU21_POSTDRAW_GLOW_ALPHA_U8,
        }
    );
    let d1_1 = out1.dir_lights[1].unwrap().direction;
    let d2_1 = out1.dir_lights[2].unwrap().direction;
    let delta1 = (d1_1[0] - d1_0[0]).abs() + (d1_1[1] - d1_0[1]).abs() + (d1_1[2] - d1_0[2]).abs();
    let delta2 = (d2_1[0] - d2_0[0]).abs() + (d2_1[1] - d2_0[1]).abs() + (d2_1[2] - d2_0[2]).abs();
    assert!(delta1 > 1e-2, "fire light 1 must flicker (delta={delta1})");
    assert!(delta2 > 1e-2, "fire light 2 must flicker (delta={delta2})");
}

#[test]
fn ap42_tv_flag_and_ap50_point_light_count_switch() {
    let mut state = StageDrawHookState::default();
    let ap42_off = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_AP42,
            flag_ap42_tv_on: false,
            ..Default::default()
        },
    );
    assert_eq!(ap42_off.point_light_count_override, Some(0));

    let ap42_on = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_AP42,
            flag_ap42_tv_on: true,
            ..Default::default()
        },
    );
    assert_eq!(ap42_on.point_light_count_override, Some(1));

    let ap50_p4 = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_AP50,
            event_progress: 4,
            ..Default::default()
        },
    );
    assert_eq!(ap50_p4.point_light_count_override, Some(5));

    let ap50_other = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_AP50,
            event_progress: 5,
            ..Default::default()
        },
    );
    assert_eq!(ap50_other.point_light_count_override, Some(4));
}

#[test]
fn bfwa_ma_bg_spotlights_ma29_dynamic_light_and_apartment_ambient_rescale() {
    assert!(is_bg_spot_active_for_room("ma13", true));
    assert!(is_bg_spot_active_for_room("ma29", true));

    let mut state = StageDrawHookState::default();
    let ma29_low = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_MA29,
            player_pos_mm: [0.0, -50.0, 0.0],
            ..Default::default()
        },
    );
    assert_eq!(ma29_low.point_light_0_color_override, None);

    let ma29_high = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: MAP_ID_MA29,
            player_pos_mm: [0.0, 0.0, 0.0],
            ..Default::default()
        },
    );
    assert_eq!(
        ma29_high.point_light_0_color_override,
        Some(MA29_DYNAMIC_LIGHT_COLOR_RGB)
    );

    // BFWA apartment ambient rescale (`FUN_0047b990:9071-9101`)
    let (ap64_bfw, _) = resolve_room_draw_env_and_night_mode(
        "AP",
        64,
        "ap64",
        false,
        ScenarioKind::BornFromAWish,
        crate::config::LightingProfile::Ps2Authentic,
    );
    let env = ap64_bfw.expect("AP 64 DrawEnvData");
    assert!((env.ambient[0] - 0.4).abs() < 1e-5);
    assert!((env.base_ambient[0] - 0.3).abs() < 1e-5);

    let (ap92_bfw, _) = resolve_room_draw_env_and_night_mode(
        "AP",
        92,
        "ap92",
        false,
        ScenarioKind::BornFromAWish,
        crate::config::LightingProfile::Ps2Authentic,
    );
    let env92 = ap92_bfw.expect("AP 92 DrawEnvData");
    assert!((env92.ambient[0] - 0.4).abs() < 1e-5);
    assert!((env92.base_ambient[0] - 0.5).abs() < 1e-5);
}

#[test]
fn labyrinth_stairwell_town_east_hotel2f_dynamic_lights_and_stage_fogs() {
    let mut state = StageDrawHookState::default();

    // Labyrinth `ps89` (`0x005835f0`)
    let lab = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x000b_0059,
            cam_forward: [0.0, 0.0, 1.0],
            ticks_30hz: 5,
            ..Default::default()
        },
    );
    let lab_l2 = lab.dir_lights[2].expect("ps89 dir light 2");
    assert_eq!(lab_l2.color, LABYRINTH_TRACK_LIGHT_COLOR);
    assert!(
        lab_l2.direction[1] > 0.5,
        "Labyrinth adds +1.0 Y downward bias"
    );

    // Stairwell `ap88` (`0x005966c0`)
    let stair = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x0009_0058,
            cam_forward: [0.0, 0.0, 1.0],
            ticks_30hz: 5,
            ..Default::default()
        },
    );
    assert_eq!(
        stair.dir_lights[1].expect("ap88 dir light 1").color,
        STAIRWELL_TRACK_LIGHT_COLOR
    );

    // Otherworld Hotel 2F `ru41` (`0x00575db0`)
    let h2f = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x000d_0029,
            ..Default::default()
        },
    );
    assert_eq!(
        h2f.dir_lights[2].unwrap().direction,
        HOTEL2F_DYNAMIC_LIGHT_DIR
    );
    assert_eq!(
        h2f.dir_lights[2].unwrap().color,
        HOTEL2F_DYNAMIC_LIGHT_COLOR
    );

    // Night Town camera-depth `fog_near` lerp (`0x0047c7a0`)
    assert_eq!(
        evaluate_night_town_cam_depth_fog_near(2, true, 0, 2000.0),
        Some(3000.0)
    );
    assert_eq!(
        evaluate_night_town_cam_depth_fog_near(3, true, 0, 6500.0),
        Some(6500.0)
    );
    assert_eq!(
        evaluate_night_town_cam_depth_fog_near(3, true, 0, 4250.0),
        Some(4750.0)
    );
    assert_eq!(
        evaluate_night_town_cam_depth_fog_near(3, false, 0, 4250.0),
        None
    );

    // Retail Night `fog_max = 0.0` (`FUN_0047b990:9178`) & `fog_far = 7500.0`
    let ap_default = lookup_draw_env("AP", 22).expect("AP 22");
    assert_eq!(
        ap_default.effective_fog_bounds(true),
        (7500.0, 3000.0, 0.0, 255.0)
    );
}

#[test]
fn stage_fog_controllers_ob01_ca_cb_cd_golden_vectors() {
    // `ob01` intro cutscene (`demo_id == 0x5d`, `0x005a13c0`)
    let (ob_fog, ob_clear, ob_dir) = evaluate_ob01_cutscene_fog(0x5d).expect("ob01 demo 0x5d");
    assert_eq!(ob_fog.fog_far_mm, Some(53_000.0));
    assert_eq!(ob_fog.fog_max_gs, Some(100.0));
    assert_eq!(ob_fog.fog_min_gs, Some(255.0));
    assert_eq!(ob_clear, [0x78, 0x78, 0x82]);
    assert_eq!(ob_dir.color, [1.25, 1.25, 1.25]);

    // `ca*` Forest Trail (`0x005a02b0`): `event_progress == 2` at origin -> `17635 / 10000 / 21 / 234 / 20000`
    let ca0 = evaluate_ca_forest_fog(0, 2, [0.0, 0.0, 0.0]).expect("ca0");
    assert!((ca0.fog.fog_far_mm.unwrap() - 17_635.0).abs() < 1e-2);
    assert!((ca0.fog.fog_near_mm.unwrap() - 10_000.0).abs() < 1e-2);
    assert!((ca0.fog.clip_far_mm.unwrap() - 20_000.0).abs() < 1e-2);
    assert!(ca0.dir_light.is_some());

    // `ca*` demo `0x5a` (`0x005a042a..0x005a0521`)
    let ca5a = evaluate_ca_forest_fog(0x5a, 0, [0.0; 3]).expect("ca demo 0x5a");
    assert_eq!(ca5a.fog.fog_far_mm, Some(29_000.0));
    assert_eq!(ca5a.fog.fog_near_mm, Some(3_800.0));
    assert_eq!(ca5a.fog.clip_far_mm, Some(30_000.0));
    assert_eq!(ca5a.ambient_rgb, Some([1.0, 0.9, 0.8]));
    assert_eq!(ca5a.clear_color_rgb, Some([105, 93, 90]));
    assert_eq!(ca5a.dir_light.unwrap().color, [1.85, 1.2, 0.95]);

    // `cb*` Town East (`0x0059eab0`): `demo_id == 5` at frame `115` -> `6900 / 3500`
    let cb5 = evaluate_cb_town_east_fog(false, 5, 115.0, 0, [0.0; 3]).expect("cb demo 5");
    assert!((cb5.fog_far_mm.unwrap() - 6_900.0).abs() < 1e-2);
    assert!((cb5.fog_near_mm.unwrap() - 3_500.0).abs() < 1e-2);

    // `cd*` Toluca Lake (`0x0057e760`)
    assert_eq!(
        evaluate_cd_toluca_lake_fog(0x4d, 1000.0)
            .unwrap()
            .fog_far_mm,
        Some(20_000.0)
    );
    assert_eq!(
        evaluate_cd_toluca_lake_fog(0x4d, 1500.0)
            .unwrap()
            .clip_far_mm,
        Some(35_000.0)
    );
    assert_eq!(
        evaluate_cd_toluca_lake_fog(0x61, 0.0).unwrap().fog_far_mm,
        Some(50_000.0)
    );
}

#[test]
fn sh2_387_ru73_rooftop_vs_stairwell_predraw_lighting_matches_sh2pc_00440660() {
    let mut state = StageDrawHookState::default();

    // Rooftop arena (`cam_y <= -16000.0`, `0x00440755`): storm ambient `0.55` (`c19`),
    // `base_color = 22.4` (`c20`), `base_ambient = 0.8` (`c21`), `vertex_ambient = 1/2.8` (`c22`),
    // `point_light_count = 1`, no directional light overrides.
    let roof_in = StagePreDrawInput {
        packed_map_id: MAP_ID_RU73,
        cam_pos_mm: [58_173.0, -16_737.5, 56_254.0],
        ..Default::default()
    };
    let roof_out = evaluate_stage_predraw_hooks(&mut state, &roof_in);
    assert_eq!(roof_out.ambient_override, Some(RU73_ROOFTOP_AMBIENT_RGB));
    assert_eq!(
        roof_out.base_color_override,
        Some(RU73_ROOFTOP_BASE_COLOR_RGB)
    );
    assert_eq!(
        roof_out.base_ambient_override,
        Some(RU73_ROOFTOP_BASE_AMBIENT_RGB)
    );
    assert_eq!(
        roof_out.vertex_ambient_override,
        Some(RU73_ROOFTOP_VERTEX_AMBIENT_RGB)
    );
    assert_eq!(roof_out.point_light_count_override, Some(1));
    assert_eq!(roof_out.dir_lights, [None, None, None]);

    let mut roof_env = *lookup_draw_env("RU", 73).expect("RU_DrawEnvData[15]");
    roof_out.apply_to_draw_env(&mut roof_env);
    assert_eq!(roof_env.ambient, [0.55, 0.55, 0.55]);
    assert_eq!(roof_env.base_color, [22.4, 22.4, 22.4]);
    assert_eq!(roof_env.base_ambient, [0.8, 0.8, 0.8]);
    assert!((roof_env.vertex_ambient[0] - f32::from_bits(0x3eb6_db6e)).abs() < 1e-7);

    // Lower metal stairwell (`cam_y > -16000.0`, `0x00440814`): `c19 = 0.725`, `c20 = 11.4`,
    // `c21 = 2.745`, `c22 = 0.05`, `point_light_count = 0`, dir lights 0 & 1 zeroed, dir light 2 = `1.7`.
    let stair_in = StagePreDrawInput {
        packed_map_id: MAP_ID_RU73,
        cam_pos_mm: [62_267.0, -2_515.6, 59_731.0],
        ..Default::default()
    };
    let stair_out = evaluate_stage_predraw_hooks(&mut state, &stair_in);
    assert_eq!(stair_out.ambient_override, Some(RU73_STAIRWELL_AMBIENT_RGB));
    assert_eq!(
        stair_out.base_color_override,
        Some(RU73_STAIRWELL_BASE_COLOR_RGB)
    );
    assert_eq!(
        stair_out.base_ambient_override,
        Some(RU73_STAIRWELL_BASE_AMBIENT_RGB)
    );
    assert_eq!(
        stair_out.vertex_ambient_override,
        Some(RU73_STAIRWELL_VERTEX_AMBIENT_RGB)
    );
    assert_eq!(stair_out.point_light_count_override, Some(0));
    let dl0 = stair_out.dir_lights[0].expect("ru73 stairwell dir light 0 zeroed");
    assert_eq!(dl0.direction, RU73_STAIRWELL_DIR_LIGHT_01_DIR);
    assert_eq!(dl0.color, RU73_STAIRWELL_DIR_LIGHT_01_COLOR);
    let dl1 = stair_out.dir_lights[1].expect("ru73 stairwell dir light 1 zeroed");
    assert_eq!(dl1.direction, RU73_STAIRWELL_DIR_LIGHT_01_DIR);
    assert_eq!(dl1.color, RU73_STAIRWELL_DIR_LIGHT_01_COLOR);
    let dl2 = stair_out.dir_lights[2].expect("ru73 stairwell dir light 2");
    assert_eq!(dl2.direction, RU73_STAIRWELL_DIR_LIGHT_2_DIR);
    assert_eq!(dl2.color, RU73_STAIRWELL_DIR_LIGHT_2_COLOR);

    let mut stair_env = *lookup_draw_env("RU", 73).expect("RU_DrawEnvData[15]");
    stair_out.apply_to_draw_env(&mut stair_env);
    assert_eq!(stair_env.ambient, [0.725, 0.725, 0.725]);
    assert_eq!(stair_env.base_color, [11.4, 11.4, 11.4]);
    assert_eq!(stair_env.base_ambient, [2.745, 2.745, 2.745]);
    assert_eq!(stair_env.vertex_ambient, [0.05, 0.05, 0.05]);
    // Fake point light in `RU[15]` must remain accessible even after `point_light_count = 0`.
    assert_eq!(stair_env.active_fake_point_lights().len(), 1);
    assert_eq!(
        stair_env.active_fake_point_lights()[0].position,
        [60_000.0, 600.0, 60_000.0]
    );

    // `flag(510)` (`0x01f7aa1c & 0x40000000`, `0x0044071b`): suppresses the entire `ru73`
    // dynamic lighting override block (`c19..c22`, `point_light_count`, `dir_lights`).
    let suppressed_in = StagePreDrawInput {
        packed_map_id: MAP_ID_RU73,
        cam_pos_mm: [58_173.0, -16_737.5, 56_254.0],
        flag_ru73_lighting_suppressed: true,
        ..Default::default()
    };
    let suppressed_out = evaluate_stage_predraw_hooks(&mut state, &suppressed_in);
    assert_eq!(suppressed_out.ambient_override, None);
    assert_eq!(suppressed_out.base_color_override, None);
    assert_eq!(suppressed_out.base_ambient_override, None);
    assert_eq!(suppressed_out.vertex_ambient_override, None);
    assert_eq!(suppressed_out.point_light_count_override, None);
    assert_eq!(suppressed_out.dir_lights, [None, None, None]);
}

#[test]
fn sh2_412_cc68_town_west_caches_fog_ambient_clear_across_rosewater_x_boundary() {
    let mut state = StageDrawHookState::default();
    // 1. East of X=25000 (`cc68` report `190852`: `X=25461, Z=-60209`).
    let east_out = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x0003_0044,
            player_pos_mm: [25_461.473, 0.0, -60_208.8],
            ..Default::default()
        },
    );
    let east_fog = east_out.fog_override.expect("east fog");
    assert_eq!(east_fog.fog_near_mm, Some(1_675.0));
    assert_eq!(east_fog.fog_far_mm, Some(5_525.0));
    assert_eq!(east_out.clear_color_rgb_override, Some([125, 125, 125]));
    assert!(east_out.ambient_override.is_some());

    // 2. Step west across X=25000 (`cc68` report `190845`: `X=24750, Z=-60267`, outside Z `[40000, 45500]`).
    let west_out = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x0003_0044,
            player_pos_mm: [24_749.56, 0.0, -60_267.406],
            ..Default::default()
        },
    );
    assert_eq!(west_out.fog_override, east_out.fog_override);
    assert_eq!(west_out.ambient_override, east_out.ambient_override);
    assert_eq!(
        west_out.clear_color_rgb_override,
        east_out.clear_color_rgb_override
    );

    // 3. Leaving Area 3 clears the cached Town West state.
    let _ = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x0002_0001,
            ..Default::default()
        },
    );
    assert_eq!(state.town_west_last_fog, None);
    assert_eq!(state.town_west_last_ambient, None);
    assert_eq!(state.town_west_last_clear_rgb, None);
}

#[test]
fn sh2_441_labyrinth_char_only_and_ap88_ph_siren_hooks() {
    let mut state = StageDrawHookState::default();

    // 1. Labyrinth `ps89`, `ps93`, `ps137` (`0x005835f0`/`0x005817c0`/`0x00580760`):
    // signed slot `-2` (`character_only == true`) must NOT mutate `DrawEnvData.directional_lights[2]`.
    for map_id in [0x000b_0059_u32, 0x000b_005d, 0x000b_0089] {
        let out = evaluate_stage_predraw_hooks(
            &mut state,
            &StagePreDrawInput {
                packed_map_id: map_id,
                cam_forward: [0.0, 0.0, 1.0],
                ticks_30hz: 3,
                ..Default::default()
            },
        );
        let ov = out.dir_lights[2].expect("labyrinth slot 2 override");
        assert!(ov.character_only, "map 0x{map_id:x} must be character_only");
        assert_eq!(ov.signed_slot(), -2);
        assert_eq!(ov.color, LABYRINTH_TRACK_LIGHT_COLOR);

        let base_env = *lookup_draw_env("PS", (map_id & 0xFFFF) as u16).expect("PS DrawEnvData");
        let mut applied = base_env;
        out.apply_to_draw_env(&mut applied);
        assert_eq!(
            applied.directional_lights[2], base_env.directional_lights[2],
            "Labyrinth -2 must not overwrite BG DrawEnvData.directional_lights[2]"
        );
    }

    // 2. Positive slot `+2` (`ru49`, `0x00575db0`) DOES apply to BG `DrawEnvData`.
    let ru49_out = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x000d_0031,
            ..Default::default()
        },
    );
    let ru49_ov = ru49_out.dir_lights[2].expect("ru49 slot +2");
    assert!(!ru49_ov.character_only);
    assert_eq!(ru49_ov.signed_slot(), 2);

    // 3. Blue Creek Stairwell `ap88` PH fight / siren dynamic light (`0x0059643f`, slot `+2`).
    let ap88_idle = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x0009_0058,
            flag_ap88_ph_siren_active: false,
            ..Default::default()
        },
    );
    assert!(ap88_idle.dir_lights[2].is_none());

    let ap88_siren = evaluate_stage_predraw_hooks(
        &mut state,
        &StagePreDrawInput {
            packed_map_id: 0x0009_0058,
            flag_ap88_ph_siren_active: true,
            ..Default::default()
        },
    );
    let ph_ov = ap88_siren.dir_lights[2].expect("ap88 PH siren slot +2");
    assert!(!ph_ov.character_only);
    assert_eq!(ph_ov.signed_slot(), 2);
    assert_eq!(ph_ov.direction, STAIRWELL_PH_SIREN_LIGHT_DIR);
    assert_eq!(ph_ov.color, STAIRWELL_PH_SIREN_LIGHT_COLOR);
}
