//! Act 1 Intro, Observation Deck, Forest Graveyard & Town East cutscene descriptors (`demo_no` `1..=8, 42`).

use super::sequences::SEQ_TENBOU;
use super::{DramaDemoPlayInfo, SubtitleWindow};

/// `demo_no == 1` (`first_toilet` - Opening Restroom mirror monologue: "Mary... Could you really be in this town?")
pub const SUBTITLES_FIRST_TOILET: &[SubtitleWindow] = &[SubtitleWindow::new(0, 579, 786)];

/// `demo_no == 2` (`tenbou` - Observation Deck monologue & Mary's letter narration)
pub const SUBTITLES_TENBOU: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 570, 762),
    SubtitleWindow::new(1, 762, 846),
    SubtitleWindow::new(2, 870, 1014),
    SubtitleWindow::new(3, 1014, 1128),
    SubtitleWindow::new(4, 1128, 1281),
    SubtitleWindow::new(5, 1281, 1386),
    SubtitleWindow::new(6, 1386, 1455),
    SubtitleWindow::new(7, 1662, 1761),
    SubtitleWindow::new(8, 1761, 1977),
    SubtitleWindow::new(9, 1977, 2067),
    SubtitleWindow::new(10, 2067, 2280),
    SubtitleWindow::new(11, 2280, 2391),
    SubtitleWindow::new(12, 2391, 2526),
    SubtitleWindow::new(13, 2526, 2706),
    SubtitleWindow::new(14, 2706, 2862),
    SubtitleWindow::new(15, 2862, 3075),
    SubtitleWindow::new(16, 3075, 3204),
    SubtitleWindow::new(17, 3204, 3336),
    SubtitleWindow::new(18, 3336, 3603),
    SubtitleWindow::new(19, 3603, 3729),
    SubtitleWindow::new(20, 3729, 3954),
];

/// `demo_no == 3` (`haka_agl` - Graveyard meeting with Angela Orosco)
pub const SUBTITLES_HAKA_AGL: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 24, 177),
    SubtitleWindow::new(1, 177, 249),
    SubtitleWindow::new(2, 249, 372),
    SubtitleWindow::new(3, 372, 432),
    SubtitleWindow::new(4, 432, 501),
    SubtitleWindow::new(5, 501, 531),
    SubtitleWindow::new(6, 531, 570),
    SubtitleWindow::new(7, 570, 690),
    SubtitleWindow::new(8, 729, 942),
    SubtitleWindow::new(9, 942, 1038),
    SubtitleWindow::new(10, 1038, 1107),
    SubtitleWindow::new(11, 1107, 1272),
    SubtitleWindow::new(12, 1272, 1380),
    SubtitleWindow::new(13, 1380, 1458),
    SubtitleWindow::new(14, 1458, 1512),
    SubtitleWindow::new(15, 1512, 1677),
    SubtitleWindow::new(16, 1677, 1791),
    SubtitleWindow::new(17, 1791, 1866),
    SubtitleWindow::new(18, 1893, 1998),
    SubtitleWindow::new(19, 1998, 2079),
    SubtitleWindow::new(20, 2079, 2238),
    SubtitleWindow::new(21, 2238, 2361),
    SubtitleWindow::new(22, 2361, 2553),
    SubtitleWindow::new(23, 2553, 2682),
    SubtitleWindow::new(24, 2727, 2976),
    SubtitleWindow::new(25, 2991, 3111),
    SubtitleWindow::new(26, 3111, 3207),
    SubtitleWindow::new(27, 3207, 3282),
];

/// `demo_no == 4` (`haka_agl_h` - Post-cutscene Angela talk `"Sure is quiet..."`,
/// `sh2pc.exe` `ev_prog[3]` `0x0059f4a0`, `adr_msg_time` `0x008e76c8`).
pub const SUBTITLES_HAKA_AGL_H: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 87, 141),
    SubtitleWindow::new(1, 141, 303),
    SubtitleWindow::new(2, 303, 360),
];

/// `demo_no == 4` (`haka_agl_i` - Post-cutscene Angela talk `"Looking for someone"`,
/// `sh2pc.exe` `ev_prog[4]` `0x0059f5c0`, `adr_msg_time` `0x008e7714`).
pub const SUBTITLES_HAKA_AGL_I: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 84, 150),
    SubtitleWindow::new(1, 150, 195),
];

/// `demo_no == 6` (`saisho.dds` - Tunnel Radio & First Lying Figure Encounter, `sh2pc.exe` `0x008e6bf0`, `adr_msg == 0`).
pub const SUBTITLES_FIRST_BATTLE: &[SubtitleWindow] = &[];

/// `demo_no == 7` (`saisho_c.dds` - Post-Battle Radio Examination, `sh2pc.exe` `0x008e6c5c`, `adr_msg_time` `0x008e6c50`, `msg_start = 8`).
pub const SUBTITLES_FIRST_BATTLE_AFTER: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 27, 219),
    SubtitleWindow::new(1, 219, 303),
];

/// `demo_no == 8` (`saisho_d.dds` - Tunnel Exit Cutscene, `sh2pc.exe` `0x008e6cc0`, `adr_msg_time` `0x008e6c9c`, `msg_start = 10`).
pub const SUBTITLES_FIRST_BATTLE_EXIT: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 120, 168),
    SubtitleWindow::new(1, 318, 396),
    SubtitleWindow::new(2, 396, 570),
    SubtitleWindow::new(3, 570, 633),
    SubtitleWindow::new(4, 633, 753),
    SubtitleWindow::new(5, 753, 786),
    SubtitleWindow::new(6, 786, 828),
    SubtitleWindow::new(7, 873, 1026),
];

pub(super) const DEMOS: &[DramaDemoPlayInfo] = &[
    DramaDemoPlayInfo {
        demo_no: 1,
        id: "first_toilet",
        title: "Opening Restroom Mirror (first_toilet)",
        dds_path: "data/demo/first_toilet/first_toilet.dds",
        stage_map_path: "bg/er/er01.map",
        stage_name: "er01",
        mes_path: "data/etc/message/stage_toilet_msg_e.mes",
        msg_start: 0,
        subtitle_windows: SUBTITLES_FIRST_TOILET,
        stream_no: 60117,
        stream_start: 246,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 2,
        id: "tenbou",
        title: "Observation Deck Monologue (tenbou)",
        dds_path: "data/demo/tenbou/tenbou.dds",
        stage_map_path: "bg/ob/ob01.map",
        stage_name: "ob01",
        mes_path: "data/etc/message/stage_observation_msg_e.mes",
        msg_start: 7,
        subtitle_windows: SUBTITLES_TENBOU,
        stream_no: 60118,
        stream_start: 570,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_TENBOU,
    },
    DramaDemoPlayInfo {
        demo_no: 3,
        id: "haka_agl",
        title: "Graveyard: First Meeting with Angela (haka_agl)",
        dds_path: "data/demo/haka_agl/haka_agl.dds",
        stage_map_path: "bg/ca/ca11.map",
        stage_name: "ca11",
        mes_path: "data/etc/message/stage_forest_msg_e.mes",
        msg_start: 10,
        subtitle_windows: SUBTITLES_HAKA_AGL,
        stream_no: 60053,
        stream_start: 21,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` `ev_prog[3]` (`0x0059f4a0` `EvProgGraveSureQuiet`), `DramaDemoPlayInfo` `0x008e76d8`:
    DramaDemoPlayInfo {
        demo_no: 4,
        id: "haka_agl_h",
        title: "Graveyard: Talk to Angela — Sure is quiet (haka_agl_h)",
        dds_path: "data/demo/haka_agl/haka_agl_h.dds",
        stage_map_path: "bg/ca/ca11.map",
        stage_name: "ca11",
        mes_path: "data/etc/message/stage_forest_msg_e.mes",
        msg_start: 38,
        subtitle_windows: SUBTITLES_HAKA_AGL_H,
        stream_no: 60054,
        stream_start: 0,
        anm_frame_offset: 3284,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` `ev_prog[4]` (`0x0059f5c0` `EvProgGraveLookingFor`), `DramaDemoPlayInfo` `0x008e7720`:
    DramaDemoPlayInfo {
        demo_no: 4,
        id: "haka_agl_i",
        title: "Graveyard: Talk to Angela — Looking for someone (haka_agl_i)",
        dds_path: "data/demo/haka_agl/haka_agl_i.dds",
        stage_map_path: "bg/ca/ca11.map",
        stage_name: "ca11",
        mes_path: "data/etc/message/stage_forest_msg_e.mes",
        msg_start: 41,
        subtitle_windows: SUBTITLES_HAKA_AGL_I,
        stream_no: 60055,
        stream_start: 0,
        anm_frame_offset: 3741,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` `stg_town_east.c` `ev_prog[3]` (`0x0059d320`), `DramaDemoPlayInfo` `0x008e6b58`:
    DramaDemoPlayInfo {
        demo_no: 42,
        id: "machi",
        title: "Town East: Blood Trail & Lying Figure Sighting (machi)",
        dds_path: "data/demo/machi/machi.dds",
        stage_map_path: "bg/cb/cb05.map",
        stage_name: "cb05",
        mes_path: "data/etc/message/stage_town_east_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 0,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` `stg_town_east.c` `ev_prog[5]` (`0x0059d850`), `DramaDemoPlayInfo` `0x008e6bf0`:
    DramaDemoPlayInfo {
        demo_no: 6,
        id: "first_battle",
        title: "Tunnel: Radio & First Lying Figure (saisho)",
        dds_path: "data/demo/saisho/saisho.dds",
        stage_map_path: "bg/cb/cb54.map",
        stage_name: "cb54",
        mes_path: "data/etc/message/stage_town_east_msg_e.mes",
        msg_start: 0,
        subtitle_windows: SUBTITLES_FIRST_BATTLE,
        stream_no: 60110,
        stream_start: 14,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` `stg_town_east.c` `ev_prog[6]` (`0x0059da00`), `DramaDemoPlayInfo` `0x008e6c5c`:
    DramaDemoPlayInfo {
        demo_no: 7,
        id: "first_battle_after",
        title: "Tunnel: Post-Battle Radio (saisho_c)",
        dds_path: "data/demo/saisho/saisho_c.dds",
        stage_map_path: "bg/cb/cb54.map",
        stage_name: "cb54",
        mes_path: "data/etc/message/stage_town_east_msg_e.mes",
        msg_start: 8,
        subtitle_windows: SUBTITLES_FIRST_BATTLE_AFTER,
        stream_no: 60111,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` `stg_town_east.c` `ev_prog[7]` (`0x0059db70`), `DramaDemoPlayInfo` `0x008e6cc0`:
    DramaDemoPlayInfo {
        demo_no: 8,
        id: "first_battle_exit",
        title: "Tunnel: Climb Out After First Battle (saisho_d)",
        dds_path: "data/demo/saisho/saisho_d.dds",
        stage_map_path: "bg/cb/cb54.map",
        stage_name: "cb54",
        mes_path: "data/etc/message/stage_town_east_msg_e.mes",
        msg_start: 10,
        subtitle_windows: SUBTITLES_FIRST_BATTLE_EXIT,
        stream_no: 60112,
        stream_start: 12,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
];
