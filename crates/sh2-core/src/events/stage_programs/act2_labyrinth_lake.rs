//! Act 2 Labyrinth, Eddie Boss & Toluca Lake (`Stages 34..=38`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

use super::{StaticItemGetSpec, StaticProgSpec};

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Act 2 Labyrinth, Eddie Boss & Toluca Lake (`Stages 34..=38`).
pub const ACT2_LABYRINTH_LAKE_SPECS: &[StaticProgSpec] = &[
    StaticProgSpec {
        stage: 34,
        prog_no: 1,
        va: 0x00581af0,
        demo_no: Some(62),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 2,
        va: 0x00581c40,
        msg_id: Some(38),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 15,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 3,
        va: 0x00581c50,
        se_ids: &[0x4970, 0x4971, 0x4972],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 4,
        va: 0x00582580,
        demo_no: Some(63),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 5,
        va: 0x005827f0,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 6,
        va: 0x00582800,
        msg_id: Some(37),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 65,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 7,
        va: 0x00582810,
        demo_no: Some(65),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 1,
        va: 0x00580a20,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 2,
        va: 0x00580a30,
        demo_no: Some(66),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 3,
        va: 0x00580c60,
        demo_no: Some(67),
        se_ids: &[0xeac7],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 4,
        va: 0x00580ec0,
        demo_no: Some(68),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 5,
        va: 0x00581090,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 1,
        va: 0x0057f560,
        msg_id: Some(8),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 2,
        va: 0x0057f780,
        demo_no: Some(69),
        msg_id: Some(13),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 3,
        va: 0x0057fab0,
        msg_id: Some(9),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 4,
        va: 0x0057fb50,
        msg_id: Some(14),
        locks_player: true,
        cutaway_pic: Some("dls_p_hanging_2"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 5,
        va: 0x0057fb60,
        msg_id: Some(28),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 42,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 6,
        va: 0x0057fb70,
        msg_id: Some(17),
        locks_player: true,
        cutaway_pic: Some("dls_p_manacles_on"),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 7,
        va: 0x0057fb80,
        demo_no: Some(70),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 8,
        va: 0x0057fff0,
        demo_no: Some(71),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 9,
        va: 0x00580160,
        msg_id: Some(37),
        flags_set: &[372],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 1,
        va: 0x0057ed40,
        demo_no: Some(72),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 2,
        va: 0x0057ee90,
        demo_no: Some(73),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 3,
        va: 0x0057ef80,
        demo_no: Some(74),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 4,
        va: 0x0057f0f0,
        demo_no: Some(75),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 38,
        prog_no: 1,
        va: 0x0057db50,
        demo_no: Some(76),
        flags_set: &[654],
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 38,
        prog_no: 2,
        va: 0x0057dc70,
        demo_no: Some(77),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 38,
        prog_no: 3,
        va: 0x0057ddb0,
        msg_id: Some(1),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 67,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 38,
        prog_no: 4,
        va: 0x0057ddc0,
        demo_no: Some(97),
        ending_bit: Some(0x08),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 38,
        prog_no: 5,
        va: 0x0057e810,
        se_ids: &[0xeafa],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
];

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{puzzles_act2, ProgTickOut};

/// Bespoke interactive handlers for Act 2 Labyrinth, Eddie Boss & Toluca Lake (`Stages 34..=38`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    _overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 34 #3: Labyrinth Rotating Face Cube (`sh2pc.exe` `0x00581c50`)
        (34, 3) => {
            puzzles_act2::tick_labyrinth_cube(p, down, flags, out);
            true
        }
        // Stage 36 #1..#3: Labyrinth 6 Hanged Men (`0x0057f560`, `0x0057f780`, `0x0057fab0`)
        (36, 1..=3) => {
            puzzles_act2::tick_labyrinth_hangman(p, down, flags, puzzle, riddle, out);
            true
        }
        _ => false,
    }
}
