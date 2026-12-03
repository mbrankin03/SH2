//! Story NPC sub-clip definitions for Laura and Mary (`SH2-34`).

use sh2_core::ai::npcs::{LauraAnimClips, MaryNpcAnimClips};
use sh2_core::animation::AnimationClip;

use super::ViewerSubClip;

pub(super) const LAU_PLAY_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "2901: Walk / Idle Loop",
    LauraAnimClips::WALK_IDLE,
)];

pub(super) const LAU_KAGIKERI_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "2502: Key Kick Cutscene",
    AnimationClip::new(0, 632, 30.0, false),
)];

pub(super) const LAU_HEI_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2503: Brick Wall Part 1",
        AnimationClip::new(0, 364, 30.0, false),
    ),
    ViewerSubClip::new(
        "2504: Brick Wall Part 2",
        AnimationClip::new(365, 467, 30.0, false),
    ),
];

pub(super) const LAU_BP1_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2505: Bowling Alley 1 Part 1",
        AnimationClip::new(0, 763, 30.0, false),
    ),
    ViewerSubClip::new(
        "2506: Bowling Alley 1 Part 2",
        AnimationClip::new(764, 1189, 30.0, false),
    ),
];

pub(super) const LAU_BP2_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2507: Bowling Alley 2 Part 1",
        AnimationClip::new(0, 660, 30.0, false),
    ),
    ViewerSubClip::new(
        "2508: Bowling Alley 2 Part 2",
        AnimationClip::new(661, 1041, 30.0, false),
    ),
    ViewerSubClip::new(
        "2509: Bowling Alley 2 Part 3",
        AnimationClip::new(1042, 1213, 30.0, false),
    ),
    ViewerSubClip::new(
        "2510: Bowling Alley 2 Part 4",
        AnimationClip::new(1214, 1590, 30.0, false),
    ),
    ViewerSubClip::new(
        "2511: Bowling Alley 2 Part 5",
        AnimationClip::new(1591, 2035, 30.0, false),
    ),
];

pub(super) const LAU_HP_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2512: Hospital Bears Part 1",
        AnimationClip::new(0, 99, 30.0, false),
    ),
    ViewerSubClip::new(
        "2513: Hospital Bears Part 2",
        AnimationClip::new(100, 209, 30.0, false),
    ),
    ViewerSubClip::new(
        "2514: Hospital Bears Part 3",
        AnimationClip::new(210, 358, 30.0, false),
    ),
];

pub(super) const LAU_DAMASU_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2515: Exam Room Trick Part 1",
        AnimationClip::new(0, 913, 30.0, false),
    ),
    ViewerSubClip::new(
        "2516: Exam Room Trick Part 2",
        AnimationClip::new(914, 1444, 30.0, false),
    ),
    ViewerSubClip::new(
        "2517: Exam Room Trick Part 3",
        AnimationClip::new(1445, 2324, 30.0, false),
    ),
    ViewerSubClip::new(
        "2518: Exam Room Trick Part 4",
        AnimationClip::new(2325, 3084, 30.0, false),
    ),
];

pub(super) const LAU_DAMASU_M_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2519: Exam Room Lock-In Part 1",
        AnimationClip::new(0, 552, 30.0, false),
    ),
    ViewerSubClip::new(
        "2520: Exam Room Lock-In Part 2",
        AnimationClip::new(553, 962, 30.0, false),
    ),
];

pub(super) const LAU_PIANO_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2521: Hotel Piano Part 1",
        AnimationClip::new(0, 225, 30.0, false),
    ),
    ViewerSubClip::new(
        "2522: Hotel Piano Part 2",
        AnimationClip::new(226, 468, 30.0, false),
    ),
    ViewerSubClip::new(
        "2523: Hotel Piano Part 3",
        AnimationClip::new(469, 1188, 30.0, false),
    ),
    ViewerSubClip::new(
        "2524: Hotel Piano Part 4",
        AnimationClip::new(1189, 1904, 30.0, false),
    ),
    ViewerSubClip::new(
        "2525: Hotel Piano Part 5",
        AnimationClip::new(1905, 2685, 30.0, false),
    ),
    ViewerSubClip::new(
        "2526: Hotel Piano Part 6",
        AnimationClip::new(2686, 3446, 30.0, false),
    ),
];

pub(super) const LAU_ROOM312_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "2527: Room 312 Part 1",
        AnimationClip::new(0, 1639, 30.0, false),
    ),
    ViewerSubClip::new(
        "2528: Room 312 Part 2",
        AnimationClip::new(1640, 1728, 30.0, false),
    ),
    ViewerSubClip::new(
        "2529: Room 312 Part 3",
        AnimationClip::new(1729, 2248, 30.0, false),
    ),
    ViewerSubClip::new(
        "2530: Room 312 Part 4",
        AnimationClip::new(2249, 2559, 30.0, false),
    ),
    ViewerSubClip::new(
        "2531: Room 312 Part 5",
        AnimationClip::new(2560, 3219, 30.0, false),
    ),
    ViewerSubClip::new(
        "2532: Room 312 Part 6",
        AnimationClip::new(3220, 4004, 30.0, false),
    ),
    ViewerSubClip::new(
        "2533: Room 312 Part 7",
        AnimationClip::new(4005, 4420, 30.0, false),
    ),
    ViewerSubClip::new(
        "2534: Room 312 Part 8",
        AnimationClip::new(4421, 5246, 30.0, false),
    ),
    ViewerSubClip::new(
        "2535: Room 312 Part 9",
        AnimationClip::new(5247, 5946, 30.0, false),
    ),
    ViewerSubClip::new(
        "2536: Room 312 Part 10",
        AnimationClip::new(5947, 6699, 30.0, false),
    ),
];

pub(super) const LAU_EXIT_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "2537: Leave Ending Walk",
    AnimationClip::new(0, 233, 30.0, false),
)];

pub(super) const LAU_YARINAOSHI_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "2538: Leave Ending Bedside",
    AnimationClip::new(0, 1331, 30.0, false),
)];

pub(super) const MRY_PLAY_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("4091: Walk / Apparition A", MaryNpcAnimClips::WALK_A),
    ViewerSubClip::new("4092: Walk / Apparition B", MaryNpcAnimClips::WALK_B),
];

pub(super) const MRY_FUKATSU_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4002: Rebirth Ending Part 1",
        AnimationClip::new(0, 400, 30.0, false),
    ),
    ViewerSubClip::new(
        "4003: Rebirth Ending Part 2",
        AnimationClip::new(401, 1106, 30.0, false),
    ),
    ViewerSubClip::new(
        "4004: Rebirth Ending Part 3",
        AnimationClip::new(1107, 1862, 30.0, false),
    ),
    ViewerSubClip::new(
        "4005: Rebirth Ending Part 4",
        AnimationClip::new(1863, 2050, 30.0, false),
    ),
];

pub(super) const MRY_JISATSU_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4006: In Water Ending Part 1",
        AnimationClip::new(0, 559, 30.0, false),
    ),
    ViewerSubClip::new(
        "4007: In Water Ending Part 2",
        AnimationClip::new(560, 1170, 30.0, false),
    ),
    ViewerSubClip::new(
        "4008: In Water Ending Part 3",
        AnimationClip::new(1171, 1558, 30.0, false),
    ),
    ViewerSubClip::new(
        "4009: In Water Ending Part 4",
        AnimationClip::new(1559, 2041, 30.0, false),
    ),
    ViewerSubClip::new(
        "4010: In Water Ending Part 5",
        AnimationClip::new(2042, 2229, 30.0, false),
    ),
];

pub(super) const MRY_MAR_ISHO_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4011: Maria Ending Part 1",
        AnimationClip::new(0, 477, 30.0, false),
    ),
    ViewerSubClip::new(
        "4012: Maria Ending Part 2",
        AnimationClip::new(478, 1321, 30.0, false),
    ),
    ViewerSubClip::new(
        "4013: Maria Ending Part 3",
        AnimationClip::new(1322, 1997, 30.0, false),
    ),
    ViewerSubClip::new(
        "4014: Maria Ending Part 4",
        AnimationClip::new(1998, 2831, 30.0, false),
    ),
    ViewerSubClip::new(
        "4015: Maria Ending Part 5",
        AnimationClip::new(2832, 3019, 30.0, false),
    ),
];

pub(super) const MRY_YARINAOSHI_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4016: Leave Ending Part 1",
        AnimationClip::new(0, 467, 30.0, false),
    ),
    ViewerSubClip::new(
        "4017: Leave Ending Part 2",
        AnimationClip::new(468, 1120, 30.0, false),
    ),
    ViewerSubClip::new(
        "4018: Leave Ending Part 3",
        AnimationClip::new(1121, 1633, 30.0, false),
    ),
    ViewerSubClip::new(
        "4019: Leave Ending Part 4",
        AnimationClip::new(1634, 1975, 30.0, false),
    ),
    ViewerSubClip::new(
        "4020: Leave Ending Part 5",
        AnimationClip::new(1976, 2163, 30.0, false),
    ),
];
