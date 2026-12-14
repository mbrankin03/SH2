//! Canonical Enhanced/4K golden SSIM regression scenes (`SH2-293`).
//!
//! Verifies the 4K texture & enhanced fog/post pipeline across six landmark rooms:
//! Restroom (`er01`), Observation Deck (`ob01`), Forest Trail (`ca11`), Room 208 Clock (`ap42`),
//! Brookhaven Hospital (`hp01`), and Lakeview Hotel Final Boss (`ru73`).

use super::{run_golden_scene_batch, GoldenSceneSpec};

/// Canonical Enhanced-mode room table (6 scenes).
pub const ENHANCED_SCENES: &[GoldenSceneSpec] = &[
    GoldenSceneSpec {
        id: "er01_restroom_enhanced",
        map_rel: "bg/er/er01.map",
        cam_rel: Some("bg/er/er01.cam"),
        room_code: "er01",
        area_prefix: "ER",
        room_no: 1,
        is_dark: false,
        enhanced: true,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ob01_deck_enhanced",
        map_rel: "bg/ob/ob01.map",
        cam_rel: Some("bg/ob/ob01.cam"),
        room_code: "ob01",
        area_prefix: "OB",
        room_no: 1,
        is_dark: false,
        enhanced: true,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ca11_forest_fog_enhanced",
        map_rel: "bg/ca/ca11.map",
        cam_rel: None,
        room_code: "ca11",
        area_prefix: "CA",
        room_no: 11,
        is_dark: false,
        enhanced: true,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ap42_clock_room_enhanced",
        map_rel: "bg/ap/ap42.map",
        cam_rel: Some("bg/ap/ap42.cam"),
        room_code: "ap42",
        area_prefix: "AP",
        room_no: 42,
        is_dark: true,
        enhanced: true,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "hp01_hospital_enhanced",
        map_rel: "bg/hp/hp01.map",
        cam_rel: Some("bg/hp/hp01.cam"),
        room_code: "hp01",
        area_prefix: "HP",
        room_no: 1,
        is_dark: false,
        enhanced: true,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ru73_hotel_boss_enhanced",
        map_rel: "bg/ru/ru73.map",
        cam_rel: None,
        room_code: "ru73",
        area_prefix: "RU",
        room_no: 73,
        is_dark: true,
        enhanced: true,
        camera_override: None,
    },
];

#[test]
fn golden_ssim_enhanced_rooms() {
    run_golden_scene_batch(ENHANCED_SCENES, true);
}
