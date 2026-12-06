//! Hybrid `.dds` + `.bik` FMV cutscene sequence chains (`sh2pc.exe` `EvSubMovieReady`).

use super::CutsceneSequenceStep;

pub(super) const SEQ_TENBOU: &[CutsceneSequenceStep] =
    &[CutsceneSequenceStep::InEngineDemo { demo_no: 2 }];

/// Town West Laura wall encounter (`stg_town_west.c` `0x00594680`, `EvSubMovieReady` `0x0059470b`):
/// `hei_lau` (`demo_no = 20`, descriptor `0x008dde20`) -> `hei.bik`.
pub(super) const SEQ_HEI_LAU: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 20 },
    CutsceneSequenceStep::FmvMovie { movie_id: "hei" },
];

/// Rosewater Park Maria encounter (`stg_town_west.c` `0x00592710`):
/// Preceded by `deai.bik` (`0x005927a7`, via `PRE_DEMO_FMV_RULES`), then `mar_deai_c` (`21`) ->
/// `flash.bik` (`0x00592867`) -> `mar_deai` (`22`).
pub(super) const SEQ_DEAI: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 21 },
    CutsceneSequenceStep::FmvMovie { movie_id: "flash" },
    CutsceneSequenceStep::InEngineDemo { demo_no: 22 },
];

pub(super) const SEQ_BP_EDI: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 25 },
    CutsceneSequenceStep::InEngineDemo { demo_no: 26 },
];

pub(super) const SEQ_PAPA_AGL: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 67 },
    CutsceneSequenceStep::InEngineDemo { demo_no: 68 },
];

pub(super) const SEQ_PIANO_LAU: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 78 },
    CutsceneSequenceStep::InEngineDemo { demo_no: 79 },
];

pub(super) const SEQ_VTR: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 81 },
    CutsceneSequenceStep::FmvMovie { movie_id: "murder" },
    CutsceneSequenceStep::InEngineDemo { demo_no: 82 },
];

/// Leave Ending (`stg_forest.c` `0x0059f6e0`, `EvSubMovieReady` `0x0059f956` `ending.sfd` ->
/// `end.bik` track `3` + `0x0059f9a8` `credits.sfd` -> `credits.bik`).
pub(super) const SEQ_LEAVE_ENDING: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 88 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Toluca Prison / Labyrinth Eddie kill (`sh2pc.exe` `0x00584df0`, `demo_no = 56`):
/// `edi_korosu` (`0x008d35f4`) -> `korosu_a.bik` (`0x00584f0d`) -> `korosu_b.bik` (`0x00584fda`).
pub(in crate::cutscene) const SEQ_EDI_KOROSU: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 56 },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "korosu_a",
    },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "korosu_b",
    },
];

/// Labyrinth Cell Maria behind bars (`sh2pc.exe` `0x00582580`, `demo_no = 63` -> `64`):
/// `rouya` (`63`, `0x005825fa`) -> `rouya.bik` (`0x0058260d`) -> `demo_no = 64` (`0x005826c8`).
pub(in crate::cutscene) const SEQ_ROUYA: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 63 },
    CutsceneSequenceStep::FmvMovie { movie_id: "rouya" },
    CutsceneSequenceStep::InEngineDemo { demo_no: 64 },
];

/// Leave Ending extra demo (`stg_forest.c` `0x0059f6e0`, `demo_no = 90`).
const SEQ_LEAVE_ENDING_90: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 90 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Maria Ending (`sh2pc.exe` `0x005a11b7` `end_mria.sfd` -> `end.bik` track `0`,
/// `0x005a1216` `credits.sfd` -> `credits.bik`).
const SEQ_MARIA_ENDING_91: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 91 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

const SEQ_MARIA_ENDING_93: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 93 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// In Water Ending (`sh2pc.exe` `0x0043ed20`, `demo_no = 95`):
/// `water.bik` (`0x0043efae`) -> `end.bik` (track `2`, `0x0043f164`) -> `credits.bik` (`0x0043f1bf`).
const SEQ_IN_WATER_ENDING: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 95 },
    CutsceneSequenceStep::FmvMovie { movie_id: "water" },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Rebirth Ending (`sh2pc.exe` `0x0057ddc0`, `demo_no = 97`):
/// `end.bik` (track `1`, `0x0057de96`) -> `credits.bik` (`0x0057def9`).
pub(in crate::cutscene) const SEQ_REBIRTH_ENDING: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 97 },
    CutsceneSequenceStep::FmvMovie { movie_id: "end" },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Dog Ending (`sh2pc.exe` `0x00574430`, `demo_no = 98`):
/// `end_dog.bik` (`0x005744f0`) -> `credits.bik` (`0x00574540`).
const SEQ_DOG_ENDING: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 98 },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "end_dog",
    },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Born from a Wish Ending (`sh2pc.exe` `0x00573890`, `demo_no = 105`):
/// `end_wish.bik` (`0x00573ae4`) -> `credits.bik` (`0x00573b3b`).
const SEQ_BFW_ENDING: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 105 },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "end_wish",
    },
    CutsceneSequenceStep::FmvMovie {
        movie_id: "credits",
    },
];

/// Returns fallback FMV-chained sequence steps for demos without a standalone 3D catalog entry.
#[must_use]
pub(super) const fn fallback_sequence_chain(demo_no: u16) -> &'static [CutsceneSequenceStep] {
    match demo_no {
        56 => SEQ_EDI_KOROSU,
        63 => SEQ_ROUYA,
        90 => SEQ_LEAVE_ENDING_90,
        91 => SEQ_MARIA_ENDING_91,
        93 => SEQ_MARIA_ENDING_93,
        95 => SEQ_IN_WATER_ENDING,
        97 => SEQ_REBIRTH_ENDING,
        98 => SEQ_DOG_ENDING,
        105 => SEQ_BFW_ENDING,
        _ => &[],
    }
}
