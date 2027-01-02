//! Act 2B Lakeview Hotel Otherworld & Ending `DramaDemoPlayInfo` catalog (`SH2-251`).
//!
//! Kept in a dedicated module outside `catalog.rs` (1,403 LOC) to respect `AGENTS.md` §2
//! anti-monolith ceilings and avoid colliding with parallel catalog splits.
//! Every `demo_no`, `dds_path`, `msg_start`, `stream_no`, and `stream_start` is verified 1:1
//! against `sh2pc.exe` `DramaDemo` structs and retail `data/demo/` assets on disk.

use super::catalog::{CutsceneSequenceStep, DramaDemoPlayInfo, SubtitleWindow};

/// `demo_no == 97` (`fukatsu_d` — Rebirth Ending: Toluca Lake Rowboat Epilogue).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008cca5c` (`p_msg = 0x008cca34`,
/// `msg_start = 2`, `stream_no = 60012` -> `voice.afs[12]`, `stream_start = 0.0f`,
/// `stage_lake_msg_e.mes` entries `2..=10`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_FUKATSU_D: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 642, 717),
    SubtitleWindow::new(1, 717, 924),
    SubtitleWindow::new(2, 924, 1089),
    SubtitleWindow::new(3, 1089, 1212),
    SubtitleWindow::new(4, 1212, 1356),
    SubtitleWindow::new(5, 1356, 1497),
    SubtitleWindow::new(6, 1497, 1662),
    SubtitleWindow::new(7, 1662, 1803),
    SubtitleWindow::new(8, 2067, 2238),
];

/// Leave Ending epilogue chain (`stg_forest.c` `0x0059f6e0`, `demo_no = 90`):
/// `mry_yarinaoshi_i` -> `end.bik` (track `3`, `0x0059f956`) -> `credits.bik` (`0x0059f9a8`).
const SEQ_LEAVE_EPILOGUE: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 90 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Maria Ending epilogue chain (`stg_ovservation.c` `0x005a0f10`, `demo_no = 93`):
/// `end_maria_i` -> `end.bik` (track `0`, `0x005a11b7`) -> `credits.bik` (`0x005a1216`).
const SEQ_MARIA_EPILOGUE: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 93 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// In Water Ending epilogue chain (`stage_end_suicide` `0x0043ed20`, `demo_no = 95`):
/// `end_suicide_e` -> `water.bik` (`0x0043efae`) -> `end.bik` (track `2`, `0x0043f164`) ->
/// `credits.bik` (`0x0043f1bf`).
const SEQ_IN_WATER_EPILOGUE: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 95 },
    CutsceneSequenceStep::FmvMovie { movie_id: "water" },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Rebirth Ending epilogue chain (`stg_lake.c` `0x0057ddc0`, `demo_no = 97`):
/// `end_rebirth_d` -> `end.bik` (track `1`, `0x0057de96`) -> `credits.bik` (`0x0057def9`).
const SEQ_REBIRTH_EPILOGUE: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 97 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Dog Ending epilogue chain (`stage_end_dog` `0x00574430`, `demo_no = 98`):
/// `end_inu` -> `end_dog.bik` (`0x005744f0`) -> `credits.bik` (`0x00574540`).
const SEQ_DOG_EPILOGUE: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 98 },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "end_dog",
    },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Act 2B Lakeview Hotel Otherworld, Final Boss, and Ending `DramaDemoPlayInfo` descriptors
/// (`sh2pc.exe` `0x008c82f4`, `0x007b13f8`, `0x007b1488`, `0x007b2040`, `0x008e7b5c`,
/// `0x007b0634`, `0x007b0770`, `0x008c5fa4`).
pub const ACT2B_DRAMA_DEMO_CATALOG: &[DramaDemoPlayInfo] = &[
    // `sh2pc.exe` Stage 44 (`0x00575f76`, `DramaDemoPlayInfo` `0x008c82f4`, `stream_no = 60115`):
    // Twin Pyramid Head Lobby confrontation (`data/demo/red_taiketsu/red_taiketsu.dds`, `SH2-353`).
    DramaDemoPlayInfo {
        demo_no: 84,
        id: "red_taiketsu",
        title: "Hotel 1F Otherworld: Twin Pyramid Head Intro (red_taiketsu)",
        dds_path: "data/demo/red_taiketsu/red_taiketsu.dds",
        stage_map_path: "bg/ru/ru25.map",
        stage_name: "ru25",
        mes_path: "data/etc/message/stage_hotel_1f_b_msg_e.mes",
        msg_start: 9,
        subtitle_windows: &[],
        stream_no: 60115,
        stream_start: 30,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // `sh2pc.exe` Stage 44 (`0x00576169`, `DramaDemoPlayInfo` `0x008c83c4`, `stream_no = 60113` / `0xead1`):
    // Twin Pyramid Head suicide finale (`data/demo/red_ceo/red_ceo.dds`, `n_frames = 170`, `SH2-417`).
    DramaDemoPlayInfo {
        demo_no: 85,
        id: "red_ceo",
        title: "Hotel 1F Otherworld: Twin Pyramid Head Finale (red_ceo)",
        dds_path: "data/demo/red_ceo/red_ceo.dds",
        stage_map_path: "bg/ru/ru25.map",
        stage_name: "ru25",
        mes_path: "data/etc/message/stage_hotel_1f_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60113,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 87,
        id: "mry_drop",
        title: "Final Boss: Mary Phase 1 to Phase 2 Transition (mry_drop)",
        dds_path: "data/demo/mry_drop/mry_drop.dds",
        stage_map_path: "bg/ru/ru73.map",
        stage_name: "ru73",
        mes_path: "data/etc/message/stage_end_recovery_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60098,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 89,
        id: "mry_yarinaoshi_e",
        title: "Leave Ending: Mary Bedside Farewell (mry_yarinaoshi_e)",
        dds_path: "data/demo/mry_yarinaoshi_e/mry_yarinaoshi_e.dds",
        stage_map_path: "bg/ru/ru25.map",
        stage_name: "ru25",
        mes_path: "data/etc/message/stage_end_recovery_msg_e.mes",
        msg_start: 14,
        subtitle_windows: &[],
        stream_no: 60000,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 90,
        id: "mry_yarinaoshi_i",
        title: "Leave Ending: Cemetery Path with Laura (mry_yarinaoshi_i)",
        dds_path: "data/demo/mry_yarinaoshi_i/mry_yarinaoshi_i.dds",
        stage_map_path: "bg/ca/ca11.map",
        stage_name: "ca11",
        mes_path: "data/etc/message/stage_forest_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 0,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_LEAVE_EPILOGUE,
    },
    DramaDemoPlayInfo {
        demo_no: 91,
        id: "mar_isho_a",
        title: "Maria Ending: Rooftop Pre-Boss Confrontation (end_maria_a)",
        dds_path: "data/demo/mar_isho_a/end_maria_a.dds",
        stage_map_path: "bg/ru/ru73.map",
        stage_name: "ru73",
        mes_path: "data/etc/message/stage_end_maria_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60001,
        stream_start: 19,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 93,
        id: "mar_isho_i",
        title: "Maria Ending: Observation Deck Epilogue (end_maria_i)",
        dds_path: "data/demo/mar_isho_i/end_maria_i.dds",
        stage_map_path: "bg/ob/ob01.map",
        stage_name: "ob01",
        mes_path: "data/etc/message/stage_observation_msg_e.mes",
        msg_start: 29,
        subtitle_windows: &[],
        stream_no: 0,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_MARIA_EPILOGUE,
    },
    DramaDemoPlayInfo {
        demo_no: 94,
        id: "jisatsu_a",
        title: "In Water Ending: Rooftop Pre-Boss Confrontation (end_suicide_a)",
        dds_path: "data/demo/jisatsu_a/end_suicide_a.dds",
        stage_map_path: "bg/ru/ru73.map",
        stage_name: "ru73",
        mes_path: "data/etc/message/stage_end_suicide_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60060,
        stream_start: 15,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    DramaDemoPlayInfo {
        demo_no: 95,
        id: "jisatsu_e",
        title: "In Water Ending: Bedside Farewell & Drive (end_suicide_e)",
        dds_path: "data/demo/jisatsu_e/end_suicide_e.dds",
        stage_map_path: "bg/ru/ru25.map",
        stage_name: "ru25",
        mes_path: "data/etc/message/stage_end_suicide_msg_e.mes",
        msg_start: 13,
        subtitle_windows: &[],
        stream_no: 60061,
        stream_start: 16,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_IN_WATER_EPILOGUE,
    },
    // `sh2pc.exe` Stage 38 `#4` (`0x0057de41`, `DramaDemoPlayInfo` @ `0x008cca5c`,
    // `stream_no = 60012` -> `voice.afs[12]`, `msg_start = 2`, `p_msg = 0x008cca34` 9 windows):
    // Rebirth Ending on Toluca Lake (`data/demo/fukatsu_d/end_rebirth_d.dds`, `SH2-541`).
    DramaDemoPlayInfo {
        demo_no: 97,
        id: "fukatsu_d",
        title: "Rebirth Ending: Toluca Lake Rowboat Epilogue (end_rebirth_d)",
        dds_path: "data/demo/fukatsu_d/end_rebirth_d.dds",
        stage_map_path: "bg/cd/cd01.map",
        stage_name: "cd01",
        mes_path: "data/etc/message/stage_lake_msg_e.mes",
        msg_start: 2,
        subtitle_windows: SUBTITLES_FUKATSU_D,
        stream_no: 60012,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_REBIRTH_EPILOGUE,
    },
    DramaDemoPlayInfo {
        demo_no: 98,
        id: "end_inu",
        title: "Dog Ending: Observation Room Mira (end_inu)",
        dds_path: "data/demo/inu/end_inu.dds",
        stage_map_path: "bg/qp/qp05.map",
        stage_name: "qp05",
        mes_path: "data/etc/message/stage_end_dog_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60059,
        stream_start: 0,
        stream_seek_frames: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_DOG_EPILOGUE,
    },
];
