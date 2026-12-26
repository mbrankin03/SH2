//! Deterministic 1:1 parity tests for `SH2-392`:
//! - Exact `Set_DrawEnvData` (`0x00251060:220-252`) / `sh2pc.exe` `FUN_0047c2d0` (`0x0047c2d0:9270-9325`)
//!   dark-room resolution replacing the broken `ambient < 0.45` heuristic.
//! - Custom `+0x9c` / `+0x1a0` `FOGCOL` and `fogSetColor` particle tint propagation.
//! - Unsuppressed `psGB.fcl` in `ps185`/`ps189`/`ps193` and Born From a Wish Town West Daytime override.

use crate::cutscene::R_FINAL_BOSS_RM_ID;
use crate::fog::{
    evaluate_stage_fog_for_scenario, evaluate_stage_fog_with_fixes, room_id_from_stage_code,
    RoomFogContext,
};
use crate::scenario::ScenarioKind;

#[test]
fn sh2_392_dark_room_uses_shadow_darkness_not_ambient_threshold() {
    // `ru21` (Angela burning staircase) has `ambient = 0.60` (>= 0.45) but `shadow_darkness = 1`
    // (`RU_DrawEnvData[4]` `0x007ff030`). The old `ambient < 0.45` heuristic misclassified it as Day!
    let ru21 = evaluate_stage_fog_with_fixes("ru21", &RoomFogContext::default(), false);
    assert_eq!(
        ru21.fog_color,
        [0.0, 0.0, 0.0, 1.0],
        "ru21 has shadow_darkness=1 and must resolve as Night/dark, not Day"
    );

    // `ru73` (Final Boss Rooftop, `RU_DrawEnvData[15]` `0x00800580`) has `shadow_darkness = 0`,
    // `+0x9c = 0.625`, `+0x1a0 = (160, 160, 160, 160)` -> `FOGCOL = 0x64` (`100/255`),
    // particle tint = `[160/128; 3]`.
    let ru73_upper = evaluate_stage_fog_with_fixes(
        "ru73",
        &RoomFogContext {
            room_id: R_FINAL_BOSS_RM_ID,
            camera_pos_y_mm: -16_000.0,
            ..Default::default()
        },
        false,
    );
    assert!(ru73_upper.outdoor_layers_enabled);
    assert_eq!(
        ru73_upper.fog_color,
        [100.0 / 255.0, 100.0 / 255.0, 100.0 / 255.0, 1.0]
    );
    assert_eq!(
        ru73_upper.particle_color_rgb,
        [160.0 / 128.0, 160.0 / 128.0, 160.0 / 128.0]
    );

    // `ru73` lower stairwell (`camera_pos_y_mm = -12_000.0 > -16_000.0`): `sh2pc.exe`
    // `FUN_0050e530` (`0x0050e530:9170-9175`) forces black (`[0, 0, 0]`) fog below the rooftop,
    // while `ap72` (`R_APT_E_COURTYARD_ID`) still receives its unconditional `+0x9c * +0x1a0` `FOGCOL`.
    let ru73_lower = evaluate_stage_fog_with_fixes(
        "ru73",
        &RoomFogContext {
            room_id: R_FINAL_BOSS_RM_ID,
            camera_pos_y_mm: -12_000.0,
            ..Default::default()
        },
        false,
    );
    assert_eq!(ru73_lower.fog_color, [0.0, 0.0, 0.0, 1.0]);
    let ap72 = evaluate_stage_fog_with_fixes(
        "ap72",
        &RoomFogContext {
            room_id: crate::fog::R_APT_E_COURTYARD_ID,
            ..Default::default()
        },
        false,
    );
    assert_eq!(
        ap72.fog_color,
        [80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0, 1.0]
    );
}

#[test]
fn sh2_407_ru73_final_area_boss_1_and_2_asm_gate_vanilla_vs_sh2ee() {
    use crate::fog::{
        is_final_boss_upper_rooftop_camera, resolve_final_boss_clear_color_rgba, RU73_FOG_FAR_MM,
        RU73_FOG_NEAR_MM,
    };

    // Retail `sh2pc.exe` `RU_DrawEnvData[15]` (`0x00800580`): `13000..18000` mm.
    assert_eq!(RU73_FOG_NEAR_MM, 13_000.0);
    assert_eq!(RU73_FOG_FAR_MM, 18_000.0);

    // Boundary band `-16000.0 < cam_y < -15750.0` (`-15900.0`):
    // - Strict Vanilla (`FUN_0050e530` `0x0050e530:9172` threshold `-16000.0`): lower stairwell black.
    // - SH2:EE (`FinalAreaBoss1ASM`/`FinalAreaBoss2ASM` `FogAdjustments.cpp:40,76-125` threshold `-15750.0`):
    //   upper rooftop storm-grey (`[100/255; 3]`) + `density = 0.0`.
    assert!(!is_final_boss_upper_rooftop_camera(-15_900.0, false));
    assert!(is_final_boss_upper_rooftop_camera(-15_900.0, true));

    let band_ctx = RoomFogContext {
        room_id: R_FINAL_BOSS_RM_ID,
        camera_pos_y_mm: -15_900.0,
        ..Default::default()
    };
    let band_vanilla = evaluate_stage_fog_with_fixes("ru73", &band_ctx, false);
    assert_eq!(band_vanilla.fog_color, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(band_vanilla.density, 1.0);
    assert!(!band_vanilla.final_boss_upper_override);

    let band_sh2ee = evaluate_stage_fog_with_fixes("ru73", &band_ctx, true);
    assert_eq!(
        band_sh2ee.fog_color,
        [100.0 / 255.0, 100.0 / 255.0, 100.0 / 255.0, 1.0]
    );
    assert_eq!(band_sh2ee.density, 0.0);
    assert!(band_sh2ee.final_boss_upper_override);
    assert_eq!(band_sh2ee.fog_near_mm, 13_000.0);
    assert_eq!(band_sh2ee.fog_far_mm, 18_000.0);

    // Clear color: upper rooftop preserves storm-grey sky `[0x64, 0x64, 0x64, 0x64]`,
    // lower stairwell switches to pitch black `[0, 0, 0, 0x64]`, non-ru73 untouched.
    let storm = Some([0x64, 0x64, 0x64, 0x64]);
    assert_eq!(
        resolve_final_boss_clear_color_rgba(storm, Some(0x000d_0049), -16_813.0, true),
        storm
    );
    assert_eq!(
        resolve_final_boss_clear_color_rgba(storm, Some(0x000d_0049), -12_000.0, true),
        Some([0, 0, 0, 0x64])
    );
    assert_eq!(
        resolve_final_boss_clear_color_rgba(storm, Some(0x000d_0049), -15_900.0, false),
        Some([0, 0, 0, 0x64])
    );
    assert_eq!(
        resolve_final_boss_clear_color_rgba(storm, Some(0x000d_0049), -15_900.0, true),
        storm
    );
    assert_eq!(
        resolve_final_boss_clear_color_rgba(storm, Some(0x0005_0001), -12_000.0, true),
        storm
    );

    // Team Silent `sh2pc.exe` `0x004413ad..0x0044159d` opaque black pit cover quad:
    // - Strict Vanilla rooftop (`player_y = -16005`): `Y = -12000.0` (`0x0063b854`)
    // - Strict Vanilla mid-shaft (`player_y = -12000`, `cam_y = -12500`): `Y = -4000.0` (`0x006388f8`)
    // - Strict Vanilla flag 504 (`0x01f7aa1f & 1`) forces `-12000.0` even at lower shaft
    // - SH2:EE rooftop (`player_y = -16005 < -14600`): `None` (`FinalBossRoomFix.cpp:34` retires quad while rendering real bottom floor)
    use crate::fog::evaluate_ru73_black_pit_quad_y_mm;
    assert_eq!(
        evaluate_ru73_black_pit_quad_y_mm(R_FINAL_BOSS_RM_ID, -16_005.0, -16_813.0, false, false),
        Some(-12_000.0)
    );
    assert_eq!(
        evaluate_ru73_black_pit_quad_y_mm(R_FINAL_BOSS_RM_ID, -16_005.0, -16_813.0, false, true),
        None
    );
    assert_eq!(
        evaluate_ru73_black_pit_quad_y_mm(R_FINAL_BOSS_RM_ID, -12_000.0, -12_500.0, false, false),
        Some(-4_000.0)
    );
    assert_eq!(
        evaluate_ru73_black_pit_quad_y_mm(R_FINAL_BOSS_RM_ID, -2_000.0, -2_500.0, true, false),
        Some(-12_000.0)
    );
    assert_eq!(
        evaluate_ru73_black_pit_quad_y_mm(R_FINAL_BOSS_RM_ID, -2_000.0, -2_500.0, false, false),
        None
    );
    assert_eq!(
        evaluate_ru73_black_pit_quad_y_mm(0x01, -16_005.0, -16_813.0, false, false),
        None
    );
}

#[test]
fn sh2_392_eddie_meat_locker_enables_psgb_fcl_and_greenish_mist_tint() {
    for room in ["ps189", "ps193"] {
        let eval = evaluate_stage_fog_with_fixes(
            room,
            &RoomFogContext {
                room_id: room_id_from_stage_code(room),
                ..Default::default()
            },
            false,
        );
        assert!(
            eval.outdoor_layers_enabled,
            "{room} must enable psGB.fcl 3D mist alongside fog_blow"
        );
        assert_eq!(eval.fog_color, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            eval.particle_color_rgb,
            [127.0 / 128.0, 177.0 / 128.0, 127.0 / 128.0]
        );
    }
}

#[test]
fn sh2_392_bfw_town_west_forces_daytime_even_when_flag_251_set() {
    // `sh2pc.exe` `FUN_0047c2d0:9271-9279`: Born From a Wish (`DAT_01dbc00c == 1`) forces
    // `CB`/`CC` to Daytime (`SetLightMode(0)`, `0xFFFFFFFE`) even when Flag 251 is set.
    let eval = evaluate_stage_fog_for_scenario(
        "cc01",
        &RoomFogContext {
            room_id: room_id_from_stage_code("cc01"),
            is_night_time_of_day: true,
            ..Default::default()
        },
        ScenarioKind::BornFromAWish,
        false,
    );
    assert!(eval.outdoor_layers_enabled);
    assert!(eval.particle_count > 0);
    // `CC_DrawEnvData[0]` (`0xFFFE`): `+0x9c = 0.9843`, `+0x1a0 = 127` -> `[125, 125, 125]`.
    assert_eq!(
        eval.fog_color,
        [125.0 / 255.0, 125.0 / 255.0, 125.0 / 255.0, 1.0]
    );
}
