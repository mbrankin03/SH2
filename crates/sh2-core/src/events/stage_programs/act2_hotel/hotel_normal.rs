//! Act 2 Lakeview Hotel Normal (`Stages 39..=42`) `ev_prog` table.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::super::{StaticItemGetSpec, StaticItemUseSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 2 Lakeview Hotel Normal (`Stages 39..=42`).
pub const HOTEL_NORMAL_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 39,
        prog_no: 1,
        va: 0x0057d360,
        msg_id: Some(7),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 66,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 39,
        prog_no: 2,
        va: 0x0057d370,
        msg_id: Some(8),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 46,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 39,
        prog_no: 3,
        va: 0x0057d380,
        msg_id: Some(2),
        locks_player: true,
        cutaway_pic: Some("htl_p_can_close"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 39,
        prog_no: 4,
        va: 0x0057d3a0,
        demo_no: Some(79),
        msg_id: Some(3),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 39,
        prog_no: 5,
        va: 0x0057d880,
        msg_id: Some(12),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 71,
            se_id: 19905,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 39,
        prog_no: 6,
        va: 0x0057d8b0,
        msg_id: Some(11),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 46,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 1,
        va: 0x0057b3b0,
        msg_id: Some(16),
        locks_player: true,
        cutaway_pic: Some("map_hotelmap3f01"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 2,
        va: 0x0057b3c0,
        msg_id: Some(18),
        locks_player: true,
        cutaway_pic: Some("map_hotelmap1f02"),
        is_map_get: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 3,
        va: 0x0057b3d0,
        msg_id: Some(17),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 43,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 4,
        va: 0x0057b3e0,
        msg_id: Some(2),
        locks_player: true,
        cutaway_pic: Some("htl_p_receipt"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 5,
        va: 0x0057c2a0,
        flags_set: &[2109],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 6,
        va: 0x0057baf0,
        msg_id: Some(19),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 48,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 7,
        va: 0x0057cfc0,
        msg_id: Some(67),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 8,
        va: 0x0057bcb0,
        msg_id: Some(15),
        locks_player: true,
        cutaway_pic: Some("htl_p_video"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 9,
        va: 0x0057bcc0,
        msg_id: Some(22),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 69,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 10,
        va: 0x0057bcd0,
        msg_id: Some(23),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 47,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 11,
        va: 0x0057bce0,
        demo_no: Some(78),
        msg_id: Some(46),
        flags_set: &[528, 636],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 40,
        prog_no: 12,
        va: 0x0057c0b0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 1,
        va: 0x00579050,
        flags_set: &[400, 446],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 2,
        va: 0x00579250,
        msg_id: Some(14),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 44,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 3,
        va: 0x00579270,
        msg_id: Some(15),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 45,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 4,
        va: 0x0057a5c0,
        msg_id: Some(6),
        flags_set: &[21],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 5,
        va: 0x00579330,
        msg_id: Some(10),
        se_ids: &[0x2b21],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 6,
        va: 0x00579510,
        msg_id: Some(10),
        se_ids: &[0x2b21],
        flags_set: &[416],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 7,
        va: 0x0057aac0,
        se_ids: &[0x44c1],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 8,
        va: 0x005798e0,
        msg_id: Some(2),
        locks_player: true,
        cutaway_pic: Some("htl_p_bag_close"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 9,
        va: 0x00579910,
        msg_id: Some(3),
        locks_player: true,
        cutaway_pic: Some("htl_p_bag_open"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 10,
        va: 0x0057adf0,
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 11,
        va: 0x0057b020,
        msg_id: Some(4),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 12,
        va: 0x0057a140,
        msg_id: Some(13),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 45,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 41,
        prog_no: 13,
        va: 0x0057a150,
        msg_id: Some(11),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 68,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 42,
        prog_no: 1,
        va: 0x00577cb0,
        msg_id: Some(3),
        se_ids: &[0x4980],
        flags_set: &[550],
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 48,
            se_id: 19025,
            lock_player: false,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 42,
        prog_no: 2,
        va: 0x00577db0,
        msg_id: Some(4),
        locks_player: true,
        item_use: Some(StaticItemUseSpec {
            item_id: 43,
            se_id: 19003,
            lock_player: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 42,
        prog_no: 3,
        va: 0x00577dd0,
        demo_no: Some(81),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 42,
        prog_no: 4,
        va: 0x00578270,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 42,
        prog_no: 5,
        va: 0x00578c30,
        se_ids: &[0xeafc],
        ending_bit: Some(0x20),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
];
