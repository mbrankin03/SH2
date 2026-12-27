use super::*;

fn dark_room_input(has_flashlight: bool, flashlight_on: bool) -> RoomDarknessInput {
    RoomDarknessInput {
        packed_map_id: None,
        room_id: None,
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight,
        flashlight_on,
        flag_625_set: false,
        world_color_rgb: None,
        lighting_profile: LightingProfile::EnhancedEdition,
    }
}

#[test]
fn flashlight_on_sets_zero_level_and_suppresses_camera_fill() {
    let m = evaluate_room_darkness(&dark_room_input(true, true));
    assert!((m.flash_level - 0.0).abs() < 1e-6);
    assert!((m.ambient_scale - 0.5).abs() < 1e-6);
    assert!((m.camera_fill_k - 0.0).abs() < 1e-6);
    assert!((m.flashlight_color_scale - 0.3).abs() < 1e-6);
    assert!((m.flashlight_reach_mm - 8500.0).abs() < 1e-3);
}

#[test]
fn dark_room_before_flashlight_pickup_uses_level_1_0() {
    let m = evaluate_room_darkness(&dark_room_input(false, false));
    assert!((m.flash_level - 1.0).abs() < 1e-6);
    assert!((m.ambient_scale - 0.75).abs() < 1e-6);
    assert!((m.camera_fill_k - 0.075).abs() < 1e-6);
}

#[test]
fn dark_room_after_flashlight_pickup_toggled_off_drops_to_0_3() {
    let m = evaluate_room_darkness(&dark_room_input(true, false));
    assert!((m.flash_level - 0.3).abs() < 1e-6);
    assert!((m.ambient_scale - 0.575).abs() < 1e-6);
    assert!((m.camera_fill_k - 0.0225).abs() < 1e-6);
    // Verify >3.3x dimmer fill than pre-pickup (0.075 / 0.0225 = 3.333...)
    let pre = evaluate_room_darkness(&dark_room_input(false, false));
    assert!(pre.camera_fill_k / m.camera_fill_k > 3.3);
}

#[test]
fn sh2pc_0x50a3c0_per_map_overrides_match_disassembly() {
    // 0.75f rooms: 0xa0001, 0xd0019, etc.
    assert!((env_flash_off_level_for_map(Some(0x0a_0001), true, true) - 0.75).abs() < 1e-6);
    assert!((env_flash_off_level_for_map(Some(0x0d_0019), false, false) - 0.75).abs() < 1e-6);
    // 0.0f rooms
    assert!((env_flash_off_level_for_map(Some(0x06_0005), false, false) - 0.0).abs() < 1e-6);
    assert!((env_flash_off_level_for_map(Some(0x0d_0049), false, false) - 0.0).abs() < 1e-6);
    // 0.3f rooms
    assert!((env_flash_off_level_for_map(Some(0x0c_0015), false, false) - 0.3).abs() < 1e-6);
    assert!((env_flash_off_level_for_map(Some(0x0d_0025), false, false) - 0.3).abs() < 1e-6);
    // 1.0f rooms
    assert!((env_flash_off_level_for_map(Some(0x0d_0029), true, true) - 1.0).abs() < 1e-6);
    assert!((env_flash_off_level_for_map(Some(0x0d_0039), true, true) - 1.0).abs() < 1e-6);
}

#[test]
fn sh2ee_lighting_patch_room_overrides_match_cpp() {
    // Outdoor Main Scenario rooms fixed at 0.0f
    for &rid in &[
        room_ids::R_TOWN_EAST,
        room_ids::R_APT_E_COURTYARD,
        room_ids::R_TOWN_WEST,
        room_ids::R_TOWN_LAKE,
    ] {
        let mut input = dark_room_input(false, false);
        input.room_id = Some(rid);
        let m = evaluate_room_darkness(&input);
        assert!((m.flash_level - 0.0).abs() < 1e-6, "room 0x{rid:x}");
    }

    // Motorhome fixed at 1.0f when world color is (70, 70, 70) or unspecified
    let mut mh = dark_room_input(true, false);
    mh.room_id = Some(room_ids::R_MOTORHOME);
    mh.world_color_rgb = Some([70, 70, 70]);
    assert!((evaluate_room_darkness(&mh).flash_level - 1.0).abs() < 1e-6);

    // Motorhome with non-matching world color falls back to post-pickup 0.3f
    mh.world_color_rgb = Some([0, 0, 0]);
    assert!((evaluate_room_darkness(&mh).flash_level - 0.3).abs() < 1e-6);

    // Born From a Wish overrides
    let mut bfaw = dark_room_input(true, false);
    bfaw.chapter = ShadowChapter::BornFromAWish;
    bfaw.room_id = Some(room_ids::R_MAN_OUTSIDE_ENTRANCE);
    assert!((evaluate_room_darkness(&bfaw).flash_level - 1.0).abs() < 1e-6);
    bfaw.room_id = Some(room_ids::R_MAN_BLUE_CREEK_ENTRANCE);
    assert!((evaluate_room_darkness(&bfaw).flash_level - 0.0).abs() < 1e-6);
}

#[test]
fn ps2_authentic_profile_uses_6000mm_reach_and_skips_ee_overrides() {
    let mut input = dark_room_input(true, false);
    input.room_id = Some(room_ids::R_MOTORHOME);
    input.lighting_profile = LightingProfile::Ps2Authentic;
    let m = evaluate_room_darkness(&input);
    assert!((m.flashlight_reach_mm - 6000.0).abs() < 1e-3);
    // Without EE override, post-pickup dark room is 0.3f
    assert!((m.flash_level - 0.3).abs() < 1e-6);
}

#[test]
fn darkness_room_id_from_code_maps_ee_override_rooms() {
    assert_eq!(
        darkness_room_id_from_code("tw01"),
        Some(room_ids::R_TOWN_EAST)
    );
    assert_eq!(
        darkness_room_id_from_code("tw11"),
        Some(room_ids::R_TOWN_WEST)
    );
    assert_eq!(
        darkness_room_id_from_code("ap07"),
        Some(room_ids::R_APT_E_COURTYARD)
    );
    assert_eq!(
        darkness_room_id_from_code("mh01"),
        Some(room_ids::R_MOTORHOME)
    );
    assert_eq!(
        darkness_room_id_from_code("lk01"),
        Some(room_ids::R_TOWN_LAKE)
    );
    assert_eq!(
        darkness_room_id_from_code("ma01"),
        Some(room_ids::R_MAN_OUTSIDE_ENTRANCE)
    );
    assert_eq!(
        darkness_room_id_from_code("ma02"),
        Some(room_ids::R_MAN_BLUE_CREEK_ENTRANCE)
    );
    assert_eq!(darkness_room_id_from_code("ap34"), None);
}

#[test]
fn evaluate_ps2_flashlight_rgb_matches_draw_env_and_calculate_jms_spot() {
    // Default (`None`, `SLUS_202.28` `DAT_0037b534 = 7.0f`, `0x0028e0b0`):
    // `7.0 * 2.0 * 1.2 * 0.0625 * 1.0 = 1.05`.
    let def = evaluate_ps2_flashlight_rgb(None, 1.0, LightingProfile::Ps2Authentic);
    for c in def {
        assert!((c - 1.05).abs() < 1e-6, "expected 1.05, got {c}");
    }

    // Standard room (`AP_DrawEnvData[0]`, `flashlight_color = [7.0, 7.0, 7.0]`) at half ramp:
    let ap18 = crate::lighting::lookup_draw_env("AP", 18).expect("AP 18");
    let half = evaluate_ps2_flashlight_rgb(Some(ap18), 0.5, LightingProfile::Ps2Authentic);
    for c in half {
        assert!((c - 0.525).abs() < 1e-6, "expected 0.525, got {c}");
    }

    // Prison (`PS_DrawEnvData[0]`, `flashlight_color = [4.9, 4.9, 4.9]`):
    // `4.9 * 2.0 * 1.2 * 0.0625 * 1.0 = 0.735`.
    let ps1 = crate::lighting::lookup_draw_env("PS", 1).expect("PS 1");
    let ps_rgb = evaluate_ps2_flashlight_rgb(Some(ps1), 1.0, LightingProfile::Ps2Authentic);
    for c in ps_rgb {
        assert!((c - 0.735).abs() < 1e-6, "expected 0.735, got {c}");
    }

    // Inner cone cosine (`sh2pc.exe` `FUN_005b3b00` `0x005b3b00:1450`, `cos(0.0 * 0.5) = 1.0`).
    assert!((PS2_FLASHLIGHT_INNER_COS - 1.0).abs() < 1e-6);
}

#[test]
fn sh2_412_ru25_dark_room_cutscene_without_jms_flashlight_uses_0_75_flash_level() {
    // `sh2pc.exe` `FUN_0050a3c0` (`0x0050a3c0`): packed map `0xd0019` (`ru25`) returns `0.75f`
    // when James's flashlight is OFF, independent of `.dds` cutscene spotlight visibility.
    let input = RoomDarknessInput {
        packed_map_id: Some(0x000d_0019),
        room_id: None,
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on: false,
        flag_625_set: false,
        world_color_rgb: None,
        lighting_profile: LightingProfile::NativeEnhanced,
    };
    let m = evaluate_room_darkness(&input);
    assert!((m.flash_level - 0.75).abs() < 1e-6);
    assert!((m.ambient_scale - (0.5 + 0.25 * 0.75)).abs() < 1e-6);
    assert!((m.camera_fill_k - (0.3 * 0.75 * 0.25)).abs() < 1e-6);
}
