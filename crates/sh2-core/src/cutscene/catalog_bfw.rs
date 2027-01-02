//! *Born from a Wish* (`Stages 53..=58`) `DramaDemoPlayInfo` cutscene catalog (`demo_no 99..=105`).
//!
//! All `demo_no`, `msg_start`, `stream_no`, `stream_start`, and `subtitle_windows` (`adr_msg_time`)
//! values are extracted 1:1 from retail PC Director's Cut `sh2pc.exe`:
//! - `99` (`geki`, `0x008c5e58`, `adr_msg_time` `0x008c5e2c`): Stage 53 `#1` (`0x00573ef0`)
//! - `100` (`henjee`, `0x008c3564`, `adr_msg_time` `0x008c34e8`): Stage 56 `#1` (`0x00570f50`)
//! - `101` (`no_answer`, `0x008c35ac`, `adr_msg_time` `0x008c35a0`): Stage 56 `#2` (`0x00571050`)
//! - `102` (`what_amy`, `0x008c4758`, `adr_msg_time` `0x008c46a8`): Stage 55 `#8` (`0x00572630`)
//! - `103` (`what_amy_ato`, `0x008c47a8`, `adr_msg_time` `0x008c4794`): Stage 55 `#9` (`0x00572750`)
//! - `104` (`inai`, `0x008c4860`, `adr_msg_time` `0x008c47f8`): Stage 55 `#10` (`0x00572830`)
//! - `105` (`nageru`, `0x008c5a00`, `adr_msg_time` `0x008c59f8`): Stage 54 `#1` (`0x00573890`)

use super::catalog::{CutsceneSequenceStep, DramaDemoPlayInfo, SubtitleWindow};

/// `demo_no == 99` (`geki`, `sh2pc.exe` `0x008c5e2c`): Heaven's Night intro cutscene.
pub const SUBTITLES_BFW_GEKI: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 100, 259),
    SubtitleWindow::new(1, 259, 502),
    SubtitleWindow::new(2, 532, 625),
    SubtitleWindow::new(3, 754, 934),
    SubtitleWindow::new(4, 934, 1135),
    SubtitleWindow::new(5, 1135, 1309),
    SubtitleWindow::new(6, 1444, 1678),
    SubtitleWindow::new(7, 1678, 1780),
    SubtitleWindow::new(8, 1780, 2077),
    SubtitleWindow::new(9, 2077, 2374),
];

/// `demo_no == 100` (`henjee`, `sh2pc.exe` `0x008c34e8`): Ernest Baldwin 2F door first dialogue.
pub const SUBTITLES_BFW_HENJEE: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 123, 129),
    SubtitleWindow::new(1, 183, 333),
    SubtitleWindow::new(2, 333, 384),
    SubtitleWindow::new(3, 480, 525),
    SubtitleWindow::new(4, 792, 924),
    SubtitleWindow::new(5, 1014, 1152),
    SubtitleWindow::new(6, 1152, 1248),
    SubtitleWindow::new(7, 1248, 1317),
    SubtitleWindow::new(8, 1317, 1398),
    SubtitleWindow::new(9, 1458, 1608),
    SubtitleWindow::new(10, 1608, 1671),
    SubtitleWindow::new(11, 1671, 1803),
    SubtitleWindow::new(12, 1803, 1998),
    SubtitleWindow::new(13, 2043, 2181),
    SubtitleWindow::new(14, 2181, 2307),
    SubtitleWindow::new(15, 2307, 2460),
    SubtitleWindow::new(16, 2460, 2586),
    SubtitleWindow::new(17, 2586, 2697),
    SubtitleWindow::new(18, 2697, 2937),
    SubtitleWindow::new(19, 2937, 3069),
    SubtitleWindow::new(20, 3069, 3150),
    SubtitleWindow::new(21, 3339, 3507),
    SubtitleWindow::new(22, 3507, 3660),
    SubtitleWindow::new(23, 3660, 3807),
    SubtitleWindow::new(24, 3870, 4050),
    SubtitleWindow::new(25, 4050, 4425),
    SubtitleWindow::new(26, 4590, 4668),
    SubtitleWindow::new(27, 4668, 4767),
    SubtitleWindow::new(28, 4767, 4875),
    SubtitleWindow::new(29, 4875, 5022),
];

/// `demo_no == 101` (`no_answer`, `sh2pc.exe` `0x008c35a0`): Ernest 2F door no answer.
pub const SUBTITLES_BFW_NO_ANSWER: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 66, 210),
    SubtitleWindow::new(1, 282, 405),
];

/// `demo_no == 102` (`what_amy`, `sh2pc.exe` `0x008c46a8`): Birthday Card delivery to Ernest.
pub const SUBTITLES_BFW_WHAT_AMY: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 166, 307),
    SubtitleWindow::new(1, 373, 481),
    SubtitleWindow::new(2, 481, 763),
    SubtitleWindow::new(3, 763, 880),
    SubtitleWindow::new(4, 952, 1006),
    SubtitleWindow::new(5, 1006, 1057),
    SubtitleWindow::new(6, 1057, 1165),
    SubtitleWindow::new(7, 1237, 1330),
    SubtitleWindow::new(8, 1330, 1693),
    SubtitleWindow::new(9, 1750, 1861),
    SubtitleWindow::new(10, 1861, 2092),
    SubtitleWindow::new(11, 2092, 2305),
    SubtitleWindow::new(12, 2380, 2578),
    SubtitleWindow::new(13, 2578, 2788),
    SubtitleWindow::new(14, 2788, 2899),
    SubtitleWindow::new(15, 2899, 2974),
    SubtitleWindow::new(16, 2974, 3247),
    SubtitleWindow::new(17, 3247, 3382),
    SubtitleWindow::new(18, 3382, 3535),
    SubtitleWindow::new(19, 3535, 3775),
    SubtitleWindow::new(20, 3775, 3865),
    SubtitleWindow::new(21, 3865, 3967),
    SubtitleWindow::new(22, 3967, 4054),
    SubtitleWindow::new(23, 4150, 4210),
    SubtitleWindow::new(24, 4567, 4738),
    SubtitleWindow::new(25, 4648, 4870),
    SubtitleWindow::new(26, 4870, 4915),
    SubtitleWindow::new(27, 4957, 5125),
    SubtitleWindow::new(28, 5125, 5200),
    SubtitleWindow::new(29, 5509, 5776),
    SubtitleWindow::new(30, 5776, 5926),
    SubtitleWindow::new(31, 5926, 5998),
    SubtitleWindow::new(32, 5998, 6169),
    SubtitleWindow::new(33, 6169, 6238),
    SubtitleWindow::new(34, 6238, 6355),
    SubtitleWindow::new(35, 6355, 6574),
    SubtitleWindow::new(36, 6697, 6766),
    SubtitleWindow::new(37, 6799, 6895),
    SubtitleWindow::new(38, 6895, 7087),
    SubtitleWindow::new(39, 7087, 7171),
    SubtitleWindow::new(40, 7366, 7648),
    SubtitleWindow::new(41, 7648, 7825),
    SubtitleWindow::new(42, 7825, 7990),
];

/// `demo_no == 103` (`what_amy_ato`, `sh2pc.exe` `0x008c4794`): Ernest White Liquid request.
pub const SUBTITLES_BFW_WHAT_AMY_ATO: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 42, 162),
    SubtitleWindow::new(1, 162, 234),
    SubtitleWindow::new(2, 291, 435),
    SubtitleWindow::new(3, 435, 738),
];

/// `demo_no == 104` (`inai`, `sh2pc.exe` `0x008c47f8`): Empty study reveal.
pub const SUBTITLES_BFW_INAI: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 68, 152),
    SubtitleWindow::new(1, 152, 281),
    SubtitleWindow::new(2, 281, 491),
    SubtitleWindow::new(3, 491, 590),
    SubtitleWindow::new(4, 590, 740),
    SubtitleWindow::new(5, 740, 821),
    SubtitleWindow::new(6, 821, 959),
    SubtitleWindow::new(7, 959, 1130),
    SubtitleWindow::new(8, 1463, 1574),
    SubtitleWindow::new(9, 1574, 1661),
    SubtitleWindow::new(10, 1661, 1724),
    SubtitleWindow::new(11, 1817, 1955),
    SubtitleWindow::new(12, 1955, 2168),
    SubtitleWindow::new(13, 2168, 2222),
    SubtitleWindow::new(14, 2294, 2477),
    SubtitleWindow::new(15, 2477, 2660),
    SubtitleWindow::new(16, 2660, 2813),
    SubtitleWindow::new(17, 3284, 3503),
    SubtitleWindow::new(18, 3620, 3812),
    SubtitleWindow::new(19, 3812, 3935),
    SubtitleWindow::new(20, 3935, 4049),
    SubtitleWindow::new(21, 4049, 4181),
    SubtitleWindow::new(22, 4181, 4394),
    SubtitleWindow::new(23, 4394, 4478),
    SubtitleWindow::new(24, 4478, 4520),
];

/// `demo_no == 105` (`nageru`, `sh2pc.exe` `0x008c59f8`): Rosewater Park ending cutscene.
pub const SUBTITLES_BFW_NAGERU: &[SubtitleWindow] = &[SubtitleWindow::new(0, 2069, 2198)];

/// Hybrid sequence chain for *Born from a Wish* ending (`sh2pc.exe` `0x00573890`, `demo 105` ->
/// `end_wish` at `0x00573ae4` -> `credits` at `0x00573b3b`).
pub const SEQ_BFW_NAGERU_ENDING: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 105 },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "end_wish",
    },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Complete 1:1 binary-verified catalog of all 7 *Born from a Wish* `data/demo2/` cutscenes
/// (`demo_no 99..=105`, `sh2pc.exe` `0x00570f50..0x00574297`).
pub const BFW_DRAMA_DEMO_CATALOG: &[DramaDemoPlayInfo] = &[
    DramaDemoPlayInfo {
        demo_no: 99,
        id: "geki",
        title: "Born from a Wish: Heaven's Night Intro (geki)",
        dds_path: "data/demo2/geki/geki.dds",
        stage_map_path: "bg/th/th09.map",
        stage_name: "th09",
        mes_path: "data/etc/message/stage_x_heaven_msg_e.mes",
        msg_start: 2,
        subtitle_windows: SUBTITLES_BFW_GEKI,
        stream_no: 60148,
        stream_start: 10,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 100,
        id: "henjee",
        title: "Born from a Wish: Ernest 2F Door (henjee)",
        dds_path: "data/demo2/henjee/henjee.dds",
        stage_map_path: "bg2/ma/ma33.map",
        stage_name: "ma33",
        mes_path: "data/etc/message/stage_x_mansion_2f_msg_e.mes",
        msg_start: 0,
        subtitle_windows: SUBTITLES_BFW_HENJEE,
        stream_no: 60149,
        stream_start: 63,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `hhh_mar.anm` (5533 frames) concatenates `henjee` (5102) + `no_answer` (431);
    // `sh2pc.exe` `0x008bbc08 = 0x1f48e0` -> frame `5102` (`SH2-536`).
    DramaDemoPlayInfo {
        demo_no: 101,
        id: "no_answer",
        title: "Born from a Wish: Ernest No Answer (no_answer)",
        dds_path: "data/demo2/henjee/no_answer.dds",
        stage_map_path: "bg2/ma/ma33.map",
        stage_name: "ma33",
        mes_path: "data/etc/message/stage_x_mansion_2f_msg_e.mes",
        msg_start: 30,
        subtitle_windows: SUBTITLES_BFW_NO_ANSWER,
        stream_no: 60150,
        stream_start: 30,
        stream_seek_frames: 0,
        anm_frame_offset: 5102,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 102,
        id: "what_amy",
        title: "Born from a Wish: Birthday Card Delivery (what_amy)",
        dds_path: "data/demo2/what_amy/what_amy.dds",
        stage_map_path: "bg2/ma/ma01.map",
        stage_name: "ma01",
        mes_path: "data/etc/message/stage_x_mansion_1f_msg_e.mes",
        msg_start: 0,
        subtitle_windows: SUBTITLES_BFW_WHAT_AMY,
        stream_no: 60157,
        stream_start: 40,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `hhh_mar.anm` and `b_d1x.anm` (8787 frames each) concatenate `what_amy` (8037) + `what_amy_ato` (750);
    // `sh2pc.exe` `0x008bbbc8 = 0x300468` (`hhh_mar`) and `0x008baf5c = 0x8700` (`b_d1x`) -> frame `8037` (`SH2-536`).
    DramaDemoPlayInfo {
        demo_no: 103,
        id: "what_amy_ato",
        title: "Born from a Wish: White Liquid Request (what_amy_ato)",
        dds_path: "data/demo2/what_amy/what_amy_ato.dds",
        stage_map_path: "bg2/ma/ma01.map",
        stage_name: "ma01",
        mes_path: "data/etc/message/stage_x_mansion_1f_msg_e.mes",
        msg_start: 43,
        subtitle_windows: SUBTITLES_BFW_WHAT_AMY_ATO,
        stream_no: 60158,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 8037,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 104,
        id: "inai",
        title: "Born from a Wish: Empty Study Reveal (inai)",
        dds_path: "data/demo2/inai/inai.dds",
        stage_map_path: "bg2/ma/ma01.map",
        stage_name: "ma01",
        mes_path: "data/etc/message/stage_x_mansion_1f_msg_e.mes",
        msg_start: 47,
        subtitle_windows: SUBTITLES_BFW_INAI,
        stream_no: 60151,
        stream_start: 8,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 105,
        id: "nageru",
        title: "Born from a Wish: Rosewater Park Ending (nageru)",
        dds_path: "data/demo2/nageru/nageru.dds",
        stage_map_path: "bg/cc/cc04.map",
        stage_name: "cc04",
        mes_path: "data/etc/message/stage_x_town_msg_e.mes",
        msg_start: 0,
        subtitle_windows: SUBTITLES_BFW_NAGERU,
        stream_no: 60153,
        stream_start: 47,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_BFW_NAGERU_ENDING,
    },
];
