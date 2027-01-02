//! Unit tests for retail `sh2pc.exe` `DrawEnvData` lookup, `+0x9c`/`+0x1a0` fog/clear colors,
//! and far-clip resolution (`SH2-392`).

use super::*;

#[test]
fn env_flash_off_level_matches_0x50a010() {
    assert_eq!(env_flash_off_level(false, false), 1.0);
    assert_eq!(env_flash_off_level(true, false), 0.3);
    assert_eq!(env_flash_off_level(false, true), 0.3);
    assert_eq!(env_flash_off_level(true, true), 0.3);
}

#[test]
fn lookup_draw_env_resolves_ob_er_ap_ca_cb_from_retail_sh2pc() {
    let ob = lookup_draw_env("OB", 0).expect("OB_DrawEnvData");
    assert!((ob.ambient[0] - 0.9).abs() < 1e-4);
    assert!((ob.flashlight_range - 6000.0).abs() < 1e-2);
    assert!((ob.fog_far - 33000.0).abs() < 1e-2);
    assert!((ob.fog_max - 40.0).abs() < 1e-4);
    assert!((ob.fog_min - 230.0).abs() < 1e-4);
    assert_eq!(ob.effective_fog_color_rgb(false), [0x46, 0x46, 0x46]);
    assert_eq!(
        ob.effective_clear_color_rgba(false, false, true),
        [0x46, 0x46, 0x46, 0x40]
    );
    assert_eq!(ob.effective_fog_particle_color_rgba(), None);

    // Retail `sh2pc.exe` `ER_DrawEnvData[0]` (`0x007f5720`): room_no=9, stage_id=6, sd=0,
    // ambient=0.30 (drifted from 0.65 in prototype `SLUS_202.28`).
    let er = lookup_draw_env("ER", 9).expect("ER_DrawEnvData room 9");
    assert_eq!(er.room_no, 9);
    assert_eq!(er.stage_id, 6);
    assert!((er.ambient[0] - 0.30).abs() < 1e-4);
    assert_eq!(er.active_point_lights().len(), 1);
    assert!(er.active_point_lights()[0].is_active());

    let ap18 = lookup_draw_env("AP", 18).expect("AP_DrawEnvData room 18");
    assert_eq!(ap18.room_no, 18);
    assert!((ap18.ambient[0] - 0.15).abs() < 1e-4);
    assert_eq!(ap18.shadow_darkness, 1);

    let ap12 = lookup_draw_env("AP", 12).expect("AP_DrawEnvData fallback");
    assert_ne!(ap12.room_no, 18);

    // `CA_DrawEnvData[0]` (`0x007f41d0`): ca14 custom `+0x9c = 2.4265`, `+0x1a0 = (68, 68, 68, 188)`.
    let ca14 = lookup_draw_env("CA", 14).expect("CA_DrawEnvData room 14");
    assert_eq!(ca14.room_no, 14);
    assert!((ca14.ambient[0] - 0.9).abs() < 1e-4);
    assert!((ca14.fog_near - 10_000.0).abs() < 1e-2);
    assert!((ca14.fog_far - 17_635.0).abs() < 1e-2);
    assert_eq!(ca14.effective_fog_color_rgb(false), [165, 165, 165]);
    assert_eq!(
        ca14.effective_fog_particle_color_rgba(),
        Some([68, 68, 68, 188])
    );

    let ca11 = lookup_draw_env("CA", 11).expect("CA_DrawEnvData wildcard");
    assert_eq!(ca11.room_no, DRAW_ENV_ROOM_WILDCARD);
    assert!((ca11.ambient[0] - 0.65).abs() < 1e-4);
    assert_eq!(ca11.shadow_darkness, 0);
    assert_eq!(
        ca11.effective_fog_bounds(false),
        (5500.0, 3000.0, 20.0, 235.0)
    );

    let cb54_day = lookup_draw_env("CB", 54).expect("CB_DrawEnvData daytime");
    assert_eq!(cb54_day.room_no, DRAW_ENV_ROOM_DAYTIME_WILDCARD);
    assert!((cb54_day.ambient[0] - 0.65).abs() < 1e-4);
    assert_eq!(cb54_day.shadow_darkness, 0);

    let cb54_night = lookup_draw_env_for_time("CB", 54, true).expect("CB_DrawEnvData night");
    assert_eq!(cb54_night.room_no, DRAW_ENV_ROOM_WILDCARD);
    assert!((cb54_night.ambient[0] - 0.15).abs() < 1e-4);
    assert_eq!(cb54_night.shadow_darkness, 1);
}

#[test]
fn lookup_draw_env_for_time_er_day_night_shadow_darkness_parity() {
    // Retail `sh2pc.exe` `ER_DrawEnvData` (`0x007f5720`, 5 records):
    // [0]=room 9 (sd=0), [1]=room 13 (sd=1), [2]=room 1 (sd=0), [3]=room 5 (sd=1), [4]=0xFFFF (sd=0).
    let er9_day = lookup_draw_env_for_time("ER", 9, false).expect("ER room 9 day");
    assert_eq!(er9_day.room_no, 9);
    assert_eq!(er9_day.shadow_darkness, 0);

    // Room 13 has a Nighttime (`sd=1`) entry; Room 9 at Night scans to `0xFFFF` wildcard.
    let er13_night = lookup_draw_env_for_time("ER", 13, true).expect("ER room 13 night");
    assert_eq!(er13_night.room_no, 13);
    assert_eq!(er13_night.shadow_darkness, 1);
    assert!((er13_night.ambient[0] - 0.15).abs() < 1e-4);

    let er9_night = lookup_draw_env_for_time("ER", 9, true).expect("ER room 9 night fallback");
    assert_eq!(er9_night.room_no, DRAW_ENV_ROOM_WILDCARD);

    let er1_day = lookup_draw_env_for_time("ER", 1, false).expect("ER room 1 day");
    assert_eq!(er1_day.room_no, 1);
    assert_eq!(er1_day.shadow_darkness, 0);
    assert!((er1_day.ambient[0] - 0.5).abs() < 1e-4);

    let er5_night = lookup_draw_env_for_time("ER", 5, true).expect("ER room 5 night");
    assert_eq!(er5_night.room_no, 5);
    assert_eq!(er5_night.shadow_darkness, 1);
}

#[test]
fn draw_env_custom_fog_clear_and_particle_colors_match_sh2pc_0047b990() {
    // `RU[15]` (`ru73`, Final Boss Rooftop): `sd=0`, `+0x9c = 0.625`, `+0x1a0 = (160, 160, 160, 160)`
    // -> `FOGCOL = (100, 100, 100) = 0x64`, `clearcolor = (100, 100, 100, 100)`.
    let ru73 = lookup_draw_env("RU", 73).expect("RU_DrawEnvData room 73");
    assert_eq!(ru73.room_no, 73);
    assert_eq!(ru73.shadow_darkness, 0);
    assert_eq!(ru73.effective_fog_color_rgb(false), [0x64, 0x64, 0x64]);
    assert_eq!(
        ru73.effective_clear_color_rgba(false, false, true),
        [0x64, 0x64, 0x64, 0x64]
    );
    assert_eq!(
        ru73.effective_fog_particle_color_rgba(),
        Some([160, 160, 160, 160])
    );

    // `PS[16]` (`ps189`) & `PS[17]` (`ps193`, Eddie Meat Locker): `+0x9c = 0.0`,
    // `+0x1a0 = (127, 177, 127, 127)` -> black depth fog/clear, cold greenish mist particles.
    for room in [189, 193] {
        let ps = lookup_draw_env("PS", room).expect("PS meat locker");
        assert_eq!(ps.room_no, room);
        assert_eq!(ps.effective_fog_color_rgb(true), [0, 0, 0]);
        assert_eq!(
            ps.effective_clear_color_rgba(true, false, true),
            [0, 0, 0, 0x7c]
        );
        assert_eq!(
            ps.effective_fog_particle_color_rgba(),
            Some([127, 177, 127, 127])
        );
    }

    // `MA[4]` (`ma29`, `0x10001d`): 5th point light overlaps `+0x1a0`, explicitly skipped by `sh2pc.exe` `0x0047c1b6`.
    let ma29 = lookup_draw_env("MA", 29).expect("MA room 29");
    assert_eq!(ma29.packed_map_id(), 0x0010_001d);
    assert_eq!(ma29.effective_fog_particle_color_rgba(), None);

    // Born From a Wish `FOG_ROOM` clearcolor rules (`sh2pc.exe` `FUN_0047b990:9185-9215`):
    // - `ma13` (`+0x9c != 0`, `!= 0x100031`) -> `[0x5a, 0x5a, 0x5a, 0x5a]`
    // - `ma49` (`0x100031`) -> uses scaled `+0x1a0 * +0x9c` (`[15, 15, 15, 15]`)
    let ma13 = lookup_draw_env("MA", 13).expect("MA room 13");
    assert_eq!(
        ma13.effective_clear_color_rgba(true, true, true),
        [0x5a, 0x5a, 0x5a, 0x5a]
    );
    let ma49 = lookup_draw_env("MA", 49).expect("MA room 49");
    assert_eq!(ma49.packed_map_id(), 0x0010_0031);
    assert_eq!(
        ma49.effective_clear_color_rgba(true, true, true),
        [15, 15, 15, 15]
    );
}

#[test]
fn effective_far_clip_matches_setup_draw_env_data_and_sh2ee_toggle() {
    let ca11 = lookup_draw_env("CA", 11).expect("CA 11");
    assert_eq!(ca11.effective_far_clip_mm(false), 7500.0);
    assert_eq!(ca11.effective_far_clip_mm(true), 11_000.0);

    let ca14 = lookup_draw_env("CA", 14).expect("CA 14");
    assert_eq!(ca14.effective_far_clip_mm(false), 18_000.0);
    assert_eq!(ca14.effective_far_clip_mm(true), 18_000.0);

    let ob01 = lookup_draw_env("OB", 0).expect("OB 0");
    assert_eq!(ob01.effective_far_clip_mm(false), 34_000.0);
    assert_eq!(ob01.effective_far_clip_mm(true), 34_000.0);

    assert_eq!(
        resolve_room_far_clip_mm(Some(ca11), Some(30_000.0), false, 150_000.0),
        30_000.0
    );
    assert_eq!(
        resolve_room_far_clip_mm(Some(ca11), Some(0.0), false, 150_000.0),
        7500.0
    );
    assert_eq!(
        resolve_room_far_clip_mm(Some(ca11), Some(-10.0), true, 150_000.0),
        11_000.0
    );
    assert_eq!(
        resolve_room_far_clip_mm(None, None, false, 150_000.0),
        150_000.0
    );

    // `RU[15]` (`ru73`, `0x00800614`): `14_000.0` mm strict Vanilla vs `30_000.0` mm SH2:EE
    // `PatchFinalBossRoom` (`FinalBossRoomFix.cpp:71`).
    let ru73 = lookup_draw_env("RU", 73).expect("RU 73");
    assert_eq!(ru73.effective_far_clip_mm(false), 14_000.0);
    assert_eq!(ru73.effective_far_clip_mm(true), 30_000.0);
}

#[test]
fn sh2_407_para_num_suppression_and_fake_point_light_unpacking_match_sh2pc() {
    // `SLUS_202.28` `SetupDrawEnvData` (`0x00251370:308-323`) & `sh2pc.exe` `FUN_0047b990:9009-9032`:
    // `AP[9]` (`ap72`), `AP[10]` (`ap84`), `AP[16]` (`ap199`) all carry `para_num (+0x04) == 1`,
    // suppressing `directional_lights[2]` (e.g. `ap84`'s `[1.4, 1.4, 1.4]` directional blast).
    for room in [72, 84, 199] {
        let env = lookup_draw_env("AP", room).expect("AP para_num=1 room");
        assert_eq!(env.para_num, 1, "ap{room} must unpack +0x04 para_num == 1");
        assert_eq!(
            env.effective_directional_light_color(0),
            env.directional_lights[0].color
        );
        assert_eq!(
            env.effective_directional_light_color(1),
            env.directional_lights[1].color
        );
        assert_eq!(
            env.effective_directional_light_color(2),
            [0.0, 0.0, 0.0],
            "ap{room} para_num == 1 must zero directional_lights[2]"
        );
    }

    // Synthetic `para_num >= 2` must zero BOTH `directional_lights[1]` and `directional_lights[2]`.
    let mut para2_env = *lookup_draw_env("AP", 84).expect("AP 84");
    para2_env.para_num = 2;
    assert_eq!(
        para2_env.effective_directional_light_color(0),
        para2_env.directional_lights[0].color
    );
    assert_eq!(
        para2_env.effective_directional_light_color(1),
        [0.0, 0.0, 0.0]
    );
    assert_eq!(
        para2_env.effective_directional_light_color(2),
        [0.0, 0.0, 0.0]
    );

    // `DrawEnvData +0x06` (`fake_point_light_count`, `SLUS_202.28` `Get_NowFakePointNum`
    // `0x00250e60`, `sh2pc.exe` `FUN_0047b610`):
    // - `RU[15]` (`ru73`): 1 real point + 1 fake point at `(60000, 600, 60000)`, `col=(0.4, 0.42, 0.46)`, `4000..8000`
    // - `PS[12]` (`ps97`), `PS[16]` (`ps189`), `PS[17]` (`ps193`): 0 real points + 1 fake point
    let ru73 = lookup_draw_env("RU", 73).expect("RU 73");
    assert_eq!(ru73.point_light_count, 1);
    assert_eq!(ru73.fake_point_light_count, 1);
    let ru_fpt = ru73.active_fake_point_lights();
    assert_eq!(ru_fpt.len(), 1);
    assert_eq!(ru_fpt[0].position, [60_000.0, 600.0, 60_000.0]);
    assert!((ru_fpt[0].color[0] - 0.4).abs() < 1e-5);
    assert!((ru_fpt[0].color[1] - 0.42).abs() < 1e-5);
    assert!((ru_fpt[0].color[2] - 0.46).abs() < 1e-5);
    assert_eq!(ru_fpt[0].near_dist, 4000.0);
    assert_eq!(ru_fpt[0].far_dist, 8000.0);

    let ps189 = lookup_draw_env("PS", 189).expect("PS 189");
    assert_eq!(ps189.point_light_count, 0);
    assert_eq!(ps189.fake_point_light_count, 1);
    assert_eq!(
        ps189.active_fake_point_lights()[0].position,
        [100_000.0, -1450.0, -100_000.0]
    );
    assert!((ps189.active_fake_point_lights()[0].color[1] - 2.0).abs() < 1e-5);

    let ps193 = lookup_draw_env("PS", 193).expect("PS 193");
    assert_eq!(ps193.fake_point_light_count, 1);
    assert_eq!(
        ps193.active_fake_point_lights()[0].position,
        [140_000.0, -1450.0, -100_200.0]
    );

    let ps97 = lookup_draw_env("PS", 97).expect("PS 97");
    assert_eq!(ps97.fake_point_light_count, 1);
    assert_eq!(
        ps97.active_fake_point_lights()[0].position,
        [20_000.0, -1800.0, 60_000.0]
    );
}

#[test]
fn draw_env_shadow_dense_color_and_force_light_match_slus_and_sh2pc() {
    // Retail `sh2pc.exe` `PS[16]` (`ps189`) and `PS[17]` (`ps193`, Eddie Meat Locker):
    // `+0x09 = 1` (dark room), `+0x0A = -1` (default 0x50), `+0x0C = 0`, `+0x0E = 0`
    // (`Get_NowRoomShadowDense` `0x00250ec0` == 0 -> drop shadow ONLY, never stencil volumes).
    for room in [189, 193, 53, 55] {
        let ps = lookup_draw_env("PS", room).expect("PS drop-shadow-only dark room");
        assert_eq!(ps.room_no, room);
        assert_eq!(ps.shadow_darkness, 1);
        assert_eq!(ps.shadow_color, -1);
        assert_eq!(ps.effective_shadow_color(false), 0x50);
        assert_eq!(ps.effective_shadow_color(true), 0x28);
        assert_eq!(ps.shadow_force_light, 0);
        assert_eq!(ps.shadow_dense, 0);
        assert!(ps.uses_drop_shadow_mode());
    }

    // `RR[16]` (`rr71`): `+0x0C = 0x0101` (forced directional light 0), `+0x0E = 2`
    // (stencil shadow volumes with BG `.kg2` shadows disabled when `check_bg_light_exist() == 9`).
    let rr71 = lookup_draw_env("RR", 71).expect("RR room 71");
    assert_eq!(rr71.shadow_darkness, 1);
    assert_eq!(rr71.shadow_dense, 2);
    assert_eq!(rr71.shadow_force_light, 0x0101);
    assert_eq!(rr71.shadow_force_light_kind(), 1);
    assert_eq!(rr71.shadow_force_light_index(), Some(0));
    assert!(!rr71.uses_drop_shadow_mode());

    // `BW[0]` (`bw01`): `+0x0A = 45`, `+0x0C = 0x0400` (`Check_IgnoreJmsSpot_for_Shadow` `0x00250fc0`).
    let bw01 = lookup_draw_env("BW", 1).expect("BW room 1");
    assert_eq!(bw01.shadow_color, 45);
    assert_eq!(bw01.effective_shadow_color(false), 45);
    assert!(bw01.ignores_jms_spot_for_shadow());
    assert_eq!(bw01.shadow_dense, -1);

    // `HP[0]` (`hp61`): `+0x0C = 0x0201` (forced point light 0).
    let hp61 = lookup_draw_env("HP", 61).expect("HP room 61");
    assert_eq!(hp61.shadow_force_light, 0x0201);
    assert_eq!(hp61.shadow_force_light_kind(), 2);
    assert_eq!(hp61.shadow_force_light_index(), Some(0));

    // `AP[11]` (`ap88`, PH stairwell): `+0x0A = 50`, `+0x0E = -1`.
    let ap88 = lookup_draw_env("AP", 88).expect("AP room 88");
    assert_eq!(ap88.shadow_color, 50);
    assert_eq!(ap88.shadow_dense, -1);
    assert!(!ap88.uses_drop_shadow_mode());
}

#[test]
fn effective_clip_near_matches_setup_draw_env_data_and_sh2pc_0047b990() {
    // `HP_DrawEnvData` wildcard (`0x007f9900`, used by `hp25` Brookhaven Elevator):
    // `clip_near (+0x98) == 0.0` -> defaults to `100.0` mm (`0x42c80000`, `DAT_0094294c`).
    let hp25 = lookup_draw_env("HP", 25).expect("HP room 25");
    assert_eq!(hp25.clip_near, 0.0);
    assert_eq!(hp25.effective_clip_near(), PS2_DEFAULT_CLIP_NEAR_MM);
    assert_eq!(hp25.effective_clip_near(), 100.0);

    // `OB_DrawEnvData` (`ob01` Observation Deck): explicit `clip_near == 500.0` mm.
    let ob01 = lookup_draw_env("OB", 0).expect("OB room 0");
    assert_eq!(ob01.clip_near, 500.0);
    assert_eq!(ob01.effective_clip_near(), 500.0);

    // `PS[16]` (`ps189` Eddie Meat Locker): explicit `clip_near == 2.0` mm.
    let ps189 = lookup_draw_env("PS", 189).expect("PS room 189");
    assert_eq!(ps189.clip_near, 2.0);
    assert_eq!(ps189.effective_clip_near(), 2.0);

    // Synthetic non-positive fallback returns `PS2_DEFAULT_CLIP_NEAR_MM`.
    let mut neg = *hp25;
    neg.clip_near = -10.0;
    assert_eq!(neg.effective_clip_near(), PS2_DEFAULT_CLIP_NEAR_MM);
}
