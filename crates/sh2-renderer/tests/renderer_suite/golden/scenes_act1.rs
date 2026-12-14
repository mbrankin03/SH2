//! Canonical Act 1 Vanilla PS2 golden SSIM regression scenes (`SH2-293`).
//!
//! Covers Restroom (`er01`), Observation Deck (`ob01`), Forest Trail (`ca11`), Town East (`ca25`),
//! Wood Side Apartments (`ap01`, `ap22`, `ap42` clock), Blue Creek (`cb54`), Pete's Bowl-O-Rama
//! (`bw01`), and Town West / Rosewater Park (`cc07`).

use super::{run_golden_scene_batch, GoldenSceneSpec};

/// Canonical Act 1 Vanilla PS2 room table (10 scenes).
pub const ACT1_VANILLA_SCENES: &[GoldenSceneSpec] = &[
    GoldenSceneSpec {
        id: "er01_restroom_vanilla",
        map_rel: "bg/er/er01.map",
        cam_rel: Some("bg/er/er01.cam"),
        room_code: "er01",
        area_prefix: "ER",
        room_no: 1,
        is_dark: false,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ob01_deck_vanilla",
        map_rel: "bg/ob/ob01.map",
        cam_rel: Some("bg/ob/ob01.cam"),
        room_code: "ob01",
        area_prefix: "OB",
        room_no: 1,
        is_dark: false,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ca11_forest_fog_vanilla",
        map_rel: "bg/ca/ca11.map",
        cam_rel: None,
        room_code: "ca11",
        area_prefix: "CA",
        room_no: 11,
        is_dark: false,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ca25_town_east_vanilla",
        map_rel: "bg/ca/ca25.map",
        cam_rel: None,
        room_code: "ca25",
        area_prefix: "CA",
        room_no: 25,
        is_dark: false,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ap01_woodside_lobby_vanilla",
        map_rel: "bg/ap/ap01.map",
        cam_rel: Some("bg/ap/ap01.cam"),
        room_code: "ap01",
        area_prefix: "AP",
        room_no: 1,
        is_dark: true,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ap22_woodside_hall_vanilla",
        map_rel: "bg/ap/ap22.map",
        cam_rel: Some("bg/ap/ap22.cam"),
        room_code: "ap22",
        area_prefix: "AP",
        room_no: 22,
        is_dark: true,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "ap42_clock_room_vanilla",
        map_rel: "bg/ap/ap42.map",
        cam_rel: Some("bg/ap/ap42.cam"),
        room_code: "ap42",
        area_prefix: "AP",
        room_no: 42,
        is_dark: true,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "cb54_bluecreek_vanilla",
        map_rel: "bg/cb/cb54.map",
        cam_rel: Some("bg/cb/cb54.cam"),
        room_code: "cb54",
        area_prefix: "CB",
        room_no: 54,
        is_dark: true,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "bw01_bowling_vanilla",
        map_rel: "bg/bw/bw01.map",
        cam_rel: Some("bg/bw/bw01.cam"),
        room_code: "bw01",
        area_prefix: "BW",
        room_no: 1,
        is_dark: false,
        enhanced: false,
        camera_override: None,
    },
    GoldenSceneSpec {
        id: "cc07_town_west_vanilla",
        map_rel: "bg/cc/cc07.map",
        cam_rel: None,
        room_code: "cc07",
        area_prefix: "CC",
        room_no: 7,
        is_dark: false,
        enhanced: false,
        camera_override: None,
    },
];

#[test]
fn golden_ssim_act1_vanilla_rooms() {
    run_golden_scene_batch(ACT1_VANILLA_SCENES, false);
}
