//! Binary-verified Act 2A (`Stages 28..=38`) cutscene subtitle timing windows (`adr_msg_time`).
//!
//! Every `(start_frame, end_frame)` window is extracted 1:1 from `sh2pc.exe` `.data`
//! `u16 (*)[2]` tables terminated by `(0xFFFF, 0xFFFF)` (`SH2-426`, `SH2-541`).

use super::super::catalog::SubtitleWindow;

/// `demo_no == 56` (`edi_korosu_c` — Toluca Prison Cafeteria: Eddie Part 2).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008d361c` (`p_msg = 0x008d358c`,
/// `msg_start = 15`, `stream_no = 60008` -> `voice.afs[8]`, `stream_start = 0.0f`,
/// `stage_prison_n_msg_e.mes` entries `15..=24`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_EDI_KOROSU_C: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 81, 144),
    SubtitleWindow::new(1, 144, 216),
    SubtitleWindow::new(2, 216, 276),
    SubtitleWindow::new(3, 276, 330),
    SubtitleWindow::new(4, 330, 378),
    SubtitleWindow::new(5, 378, 477),
    SubtitleWindow::new(6, 477, 603),
    SubtitleWindow::new(7, 603, 693),
    SubtitleWindow::new(8, 693, 735),
    SubtitleWindow::new(9, 735, 798),
];

/// `demo_no == 56` (`edi_korosu_e` — Toluca Prison Cafeteria: Eddie Part 3).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008d3644` (`p_msg = 0x008d35dc`,
/// `msg_start = 33`, `stream_no = 60009` -> `voice.afs[9]`, `stream_start = 0.0f`,
/// `stage_prison_n_msg_e.mes` entries `33..=37`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_EDI_KOROSU_E: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 9, 105),
    SubtitleWindow::new(1, 105, 168),
    SubtitleWindow::new(2, 168, 240),
    SubtitleWindow::new(3, 240, 297),
    SubtitleWindow::new(4, 297, 342),
];

/// `demo_no == 63` (`ikiteruka_1` — Labyrinth Cell: Maria Behind Bars Part 1).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008d15d8` (`p_msg = 0x008d1544`,
/// `msg_start = 3`, `stream_no = 60092` -> `voice.afs[92]`, `stream_start = 278.0f`,
/// `stage_labyrinth_w_msg_e.mes` entries `3..=12`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_IKITERUKA_1: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 278, 341),
    SubtitleWindow::new(1, 341, 443),
    SubtitleWindow::new(2, 443, 497),
    SubtitleWindow::new(3, 497, 593),
    SubtitleWindow::new(4, 668, 713),
    SubtitleWindow::new(5, 728, 875),
    SubtitleWindow::new(6, 875, 962),
    SubtitleWindow::new(7, 962, 1028),
    SubtitleWindow::new(8, 1028, 1109),
    SubtitleWindow::new(9, 1109, 1208),
];

/// `demo_no == 64` (`ikiteruka_2` — Labyrinth Cell: Maria Behind Bars Part 2).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008d1600` (`p_msg = 0x008d15bc`,
/// `msg_start = 31`, `stream_no = 60093` -> `voice.afs[93]`, `stream_start = 6.0f`,
/// `stage_labyrinth_w_msg_e.mes` entries `31..=36`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_IKITERUKA_2: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 6, 78),
    SubtitleWindow::new(1, 78, 177),
    SubtitleWindow::new(2, 177, 225),
    SubtitleWindow::new(3, 225, 327),
    SubtitleWindow::new(4, 327, 408),
    SubtitleWindow::new(5, 408, 501),
];

/// `demo_no == 71` (`mar_2dead` — Labyrinth North: Maria Dead in Cell).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008cf420` (`p_msg = 0x008cf404`,
/// `msg_start = 21`, `stream_no = 60096` -> `voice.afs[96]`, `stream_start = 88.0f`,
/// `stage_labyrinth_n_msg_e.mes` entries `21..=26`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_MAR_2DEAD: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 139, 196),
    SubtitleWindow::new(1, 301, 373),
    SubtitleWindow::new(2, 373, 475),
    SubtitleWindow::new(3, 475, 592),
    SubtitleWindow::new(4, 592, 712),
    SubtitleWindow::new(5, 1747, 1822),
];

/// `demo_no == 74` (`killer_edi_3` — Meat Locker: Eddie Room 2 Intro).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008cd2cc` (`p_msg = 0x008cd280`,
/// `msg_start = 22`, `stream_no = 60072` -> `voice.afs[72]`, `stream_start = 0.0f`,
/// `stage_eddie_boss_msg_e.mes` entries `22..=39`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_KILLER_EDI_3: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 186, 276),
    SubtitleWindow::new(1, 276, 357),
    SubtitleWindow::new(2, 357, 480),
    SubtitleWindow::new(3, 480, 636),
    SubtitleWindow::new(4, 678, 780),
    SubtitleWindow::new(5, 780, 873),
    SubtitleWindow::new(6, 873, 990),
    SubtitleWindow::new(7, 990, 1179),
    SubtitleWindow::new(8, 1179, 1317),
    SubtitleWindow::new(9, 1317, 1455),
    SubtitleWindow::new(10, 1572, 1731),
    SubtitleWindow::new(11, 1731, 1815),
    SubtitleWindow::new(12, 1815, 1899),
    SubtitleWindow::new(13, 1974, 2100),
    SubtitleWindow::new(14, 2100, 2190),
    SubtitleWindow::new(15, 2190, 2394),
    SubtitleWindow::new(16, 2394, 2484),
    SubtitleWindow::new(17, 2484, 2565),
];

/// `demo_no == 75` (`killer_edi_4` — Meat Locker: Eddie Defeated).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008cd410` (`p_msg = 0x008cd3f8`,
/// `msg_start = 40`, `stream_no = 60073` -> `voice.afs[73]`, `stream_start = 18.0f`,
/// `stage_eddie_boss_msg_e.mes` entries `40..=44`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_KILLER_EDI_4: &[SubtitleWindow] = &[
    SubtitleWindow::new(0, 234, 285),
    SubtitleWindow::new(1, 321, 369),
    SubtitleWindow::new(2, 399, 591),
    SubtitleWindow::new(3, 657, 768),
    SubtitleWindow::new(4, 1167, 1428),
];

/// `demo_no == 77` (`boat2` — Toluca Lake: Arriving at Lakeview Hotel Dock).
///
/// Extracted 1:1 from `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008cc9e4` (`p_msg = 0x008cc9dc`,
/// `msg_start = 0`, `stream_no = 60134` -> `voice.afs[134]`, `stream_start = 0.0f`,
/// `stage_lake_msg_e.mes` entry `0`, terminated by `(0xFFFF, 0xFFFF)`).
pub const SUBTITLES_BOAT2: &[SubtitleWindow] = &[SubtitleWindow::new(0, 1743, 1890)];
