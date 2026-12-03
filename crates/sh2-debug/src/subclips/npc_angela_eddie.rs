//! Story NPC & Boss sub-clip definitions for Angela and Eddie (`SH2-34`).

use sh2_core::ai::npcs::{AngelaAnimClips, EddieBossAnimClips, EddieNpcAnimClips};
use sh2_core::animation::AnimationClip;

use super::ViewerSubClip;

// ============================================================================
// Story NPC Play & Cutscene Sub-Clips (SH2-34)
// ============================================================================

pub(super) const AGL_PLAY_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("3904: Idle Breathe", AngelaAnimClips::IDLE_BREATHE),
    ViewerSubClip::new("3901: Walk Cycle A", AngelaAnimClips::WALK_A),
    ViewerSubClip::new("3903: Walk Cycle B", AngelaAnimClips::WALK_B),
    ViewerSubClip::new("3905: Stair Walk", AngelaAnimClips::STAIR_WALK),
];

pub(super) const AGL_HAKA_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "3501/3509: Graveyard Part 1",
        AnimationClip::new(0, 839, 30.0, false),
    ),
    ViewerSubClip::new(
        "3510: Graveyard Part 2",
        AnimationClip::new(840, 1502, 30.0, false),
    ),
    ViewerSubClip::new(
        "3511: Graveyard Part 3",
        AnimationClip::new(1503, 1998, 30.0, false),
    ),
    ViewerSubClip::new(
        "3512: Graveyard Part 4",
        AnimationClip::new(1999, 2799, 30.0, false),
    ),
    ViewerSubClip::new(
        "3513: Graveyard Part 5",
        AnimationClip::new(2800, 3439, 30.0, false),
    ),
    ViewerSubClip::new(
        "3514: Graveyard Part 6",
        AnimationClip::new(3440, 3896, 30.0, false),
    ),
    ViewerSubClip::new(
        "3515: Graveyard Part 7",
        AnimationClip::new(3897, 4168, 30.0, false),
    ),
];

pub(super) const AGL_KNIFE_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "3516: Mirror Knife Part 1",
        AnimationClip::new(0, 559, 30.0, false),
    ),
    ViewerSubClip::new(
        "3517: Mirror Knife Part 2",
        AnimationClip::new(560, 1379, 30.0, false),
    ),
    ViewerSubClip::new(
        "3518: Mirror Knife Part 3",
        AnimationClip::new(1380, 2125, 30.0, false),
    ),
    ViewerSubClip::new(
        "3519: Mirror Knife Part 4",
        AnimationClip::new(2126, 2829, 30.0, false),
    ),
    ViewerSubClip::new(
        "3520: Mirror Knife Part 5",
        AnimationClip::new(2830, 3588, 30.0, false),
    ),
    ViewerSubClip::new(
        "3521: Mirror Knife Part 6",
        AnimationClip::new(3589, 4429, 30.0, false),
    ),
    ViewerSubClip::new(
        "3522: Mirror Knife Part 7",
        AnimationClip::new(4430, 4935, 30.0, false),
    ),
    ViewerSubClip::new(
        "3523: Mirror Knife Part 8",
        AnimationClip::new(4936, 5486, 30.0, false),
    ),
    ViewerSubClip::new(
        "3524: Mirror Knife Part 9",
        AnimationClip::new(5487, 5941, 30.0, false),
    ),
    ViewerSubClip::new(
        "3525: Mirror Knife Part 10",
        AnimationClip::new(5942, 6370, 30.0, false),
    ),
];

pub(super) const AGL_PAPA_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "3502/3503: Abstract Daddy Part 1",
        AnimationClip::new(0, 506, 30.0, false),
    ),
    ViewerSubClip::new(
        "3504: Abstract Daddy Part 2",
        AnimationClip::new(507, 1305, 30.0, false),
    ),
    ViewerSubClip::new(
        "3505: Abstract Daddy Part 3",
        AnimationClip::new(1306, 2156, 30.0, false),
    ),
    ViewerSubClip::new(
        "3506: Abstract Daddy Part 4",
        AnimationClip::new(2157, 2799, 30.0, false),
    ),
    ViewerSubClip::new(
        "3507: Abstract Daddy Part 5",
        AnimationClip::new(2800, 3512, 30.0, false),
    ),
    ViewerSubClip::new(
        "3508: Abstract Daddy Part 6",
        AnimationClip::new(3513, 4667, 30.0, false),
    ),
];

pub(super) const AGL_FIRE_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "3526: Burning Staircase Part 1",
        AnimationClip::new(0, 1109, 30.0, false),
    ),
    ViewerSubClip::new(
        "3527: Burning Staircase Part 2",
        AnimationClip::new(1110, 1780, 30.0, false),
    ),
    ViewerSubClip::new(
        "3528: Burning Staircase Part 3",
        AnimationClip::new(1781, 2653, 30.0, false),
    ),
    ViewerSubClip::new(
        "3529: Burning Staircase Part 4",
        AnimationClip::new(2654, 3965, 30.0, false),
    ),
    ViewerSubClip::new(
        "3530: Burning Staircase Part 5",
        AnimationClip::new(3966, 4825, 30.0, false),
    ),
    ViewerSubClip::new(
        "3531: Burning Staircase Part 6",
        AnimationClip::new(4826, 6103, 30.0, false),
    ),
];

pub(super) const EDI_PLAY_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("4801: Idle Breathe A", EddieNpcAnimClips::IDLE_BREATHE_A),
    ViewerSubClip::new("4802: Idle Breathe B", EddieNpcAnimClips::IDLE_BREATHE_B),
    ViewerSubClip::new("Talk / Gesture", EddieNpcAnimClips::TALK_GESTURE),
    ViewerSubClip::new("Cower / Sit", EddieNpcAnimClips::COWER_SIT),
    ViewerSubClip::new("Stand Idle", EddieNpcAnimClips::STAND_IDLE),
    ViewerSubClip::new("4803: Static Pose", EddieNpcAnimClips::STATIC_POSE),
];

pub(super) const EDI_GERO_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4502/4503: Toilet Vomiting Part 1",
        AnimationClip::new(0, 1055, 30.0, false),
    ),
    ViewerSubClip::new(
        "4504: Toilet Vomiting Part 2",
        AnimationClip::new(1056, 2688, 30.0, false),
    ),
    ViewerSubClip::new(
        "4505: Toilet Vomiting Part 3",
        AnimationClip::new(2689, 3479, 30.0, false),
    ),
    ViewerSubClip::new(
        "4506: Toilet Vomiting Part 4",
        AnimationClip::new(3480, 3650, 30.0, false),
    ),
    ViewerSubClip::new(
        "4507: Toilet Vomiting Part 5",
        AnimationClip::new(3651, 4143, 30.0, false),
    ),
];

pub(super) const EDI_KOROSU_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4519: Prison Corpse Part 1",
        AnimationClip::new(0, 490, 30.0, false),
    ),
    ViewerSubClip::new(
        "4520: Prison Corpse Part 2",
        AnimationClip::new(491, 1301, 30.0, false),
    ),
    ViewerSubClip::new(
        "4521: Prison Corpse Part 3",
        AnimationClip::new(1302, 1688, 30.0, false),
    ),
];

pub(super) const EDI_BP1_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4511: Bowling Alley 1 Part 1",
        AnimationClip::new(0, 763, 30.0, false),
    ),
    ViewerSubClip::new(
        "4512: Bowling Alley 1 Part 2",
        AnimationClip::new(764, 1189, 30.0, false),
    ),
];

pub(super) const EDI_BP2_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4513: Bowling Alley 2 Part 1",
        AnimationClip::new(0, 731, 30.0, false),
    ),
    ViewerSubClip::new(
        "4514: Bowling Alley 2 Part 2",
        AnimationClip::new(732, 1112, 30.0, false),
    ),
    ViewerSubClip::new(
        "4515: Bowling Alley 2 Part 3",
        AnimationClip::new(1113, 1284, 30.0, false),
    ),
    ViewerSubClip::new(
        "4516: Bowling Alley 2 Part 4",
        AnimationClip::new(1285, 1661, 30.0, false),
    ),
    ViewerSubClip::new(
        "4517: Bowling Alley 2 Part 5",
        AnimationClip::new(1662, 2106, 30.0, false),
    ),
    ViewerSubClip::new(
        "4518: Bowling Alley 2 Part 6",
        AnimationClip::new(2107, 2317, 30.0, false),
    ),
];

pub(super) const EDI_KILLER_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4508: Meat Locker Intro Part 1",
        AnimationClip::new(0, 967, 30.0, false),
    ),
    ViewerSubClip::new(
        "4509: Meat Locker Intro Part 2",
        AnimationClip::new(968, 1939, 30.0, false),
    ),
    ViewerSubClip::new(
        "4510: Meat Locker Intro Part 3",
        AnimationClip::new(1940, 2871, 30.0, false),
    ),
];

pub(super) const EDI_KILLER_E_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4522: Eddie Death Part 1",
        AnimationClip::new(0, 671, 30.0, false),
    ),
    ViewerSubClip::new(
        "4523: Eddie Death Part 2",
        AnimationClip::new(672, 1450, 30.0, false),
    ),
    ViewerSubClip::new(
        "4524: Eddie Death Part 3",
        AnimationClip::new(1451, 1920, 30.0, false),
    ),
    ViewerSubClip::new(
        "4525: Eddie Death Part 4",
        AnimationClip::new(1921, 2571, 30.0, false),
    ),
    ViewerSubClip::new(
        "4526: Eddie Death Part 5",
        AnimationClip::new(2572, 2782, 30.0, false),
    ),
    ViewerSubClip::new(
        "4527: Eddie Death Part 6",
        AnimationClip::new(2783, 4053, 30.0, false),
    ),
];

pub(super) const EDI_KILLER_I_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new(
        "4526: Meat Locker Short Part 1",
        AnimationClip::new(0, 210, 30.0, false),
    ),
    ViewerSubClip::new(
        "4527: Meat Locker Short Part 2",
        AnimationClip::new(211, 1481, 30.0, false),
    ),
];

pub(super) const EDB_BOSS_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("5901: Stand Idle", EddieBossAnimClips::STAND),
    ViewerSubClip::new("5902: Walk Forward", EddieBossAnimClips::WALK),
    ViewerSubClip::new("5903: Run / Rush", EddieBossAnimClips::RUN),
    ViewerSubClip::new("5904: Aim Step Left", EddieBossAnimClips::AIM_STEP_LEFT),
    ViewerSubClip::new("5905: Aim Step Right", EddieBossAnimClips::AIM_STEP_RIGHT),
    ViewerSubClip::new("5906: Shoot Revolver", EddieBossAnimClips::SHOOT_REVOLVER),
    ViewerSubClip::new(
        "5907: Aim Hold / Recoil",
        EddieBossAnimClips::AIM_HOLD_RECOIL,
    ),
    ViewerSubClip::new("5908: Melee Punch", EddieBossAnimClips::MELEE_PUNCH),
    ViewerSubClip::new("5909: Reload / Turn", EddieBossAnimClips::RELOAD_TURN),
    ViewerSubClip::new(
        "5910: Light Damage Front",
        EddieBossAnimClips::DAMAGE_CLIPS[0],
    ),
    ViewerSubClip::new(
        "5911: Light Damage Back",
        EddieBossAnimClips::DAMAGE_CLIPS[1],
    ),
    ViewerSubClip::new(
        "5912: Light Damage Left",
        EddieBossAnimClips::DAMAGE_CLIPS[2],
    ),
    ViewerSubClip::new(
        "5913: Light Damage Right",
        EddieBossAnimClips::DAMAGE_CLIPS[3],
    ),
    ViewerSubClip::new(
        "5914: Medium Damage Front",
        EddieBossAnimClips::DAMAGE_CLIPS[4],
    ),
    ViewerSubClip::new(
        "5915: Medium Damage Back",
        EddieBossAnimClips::DAMAGE_CLIPS[5],
    ),
    ViewerSubClip::new(
        "5916: Medium Damage Left",
        EddieBossAnimClips::DAMAGE_CLIPS[6],
    ),
    ViewerSubClip::new(
        "5917: Medium Damage Right",
        EddieBossAnimClips::DAMAGE_CLIPS[7],
    ),
    ViewerSubClip::new(
        "5918: Heavy Damage Front",
        EddieBossAnimClips::DAMAGE_CLIPS[8],
    ),
    ViewerSubClip::new(
        "5919: Heavy Damage Back",
        EddieBossAnimClips::DAMAGE_CLIPS[9],
    ),
    ViewerSubClip::new(
        "5920: Heavy Damage Left",
        EddieBossAnimClips::DAMAGE_CLIPS[10],
    ),
    ViewerSubClip::new(
        "5921: Heavy Damage Right",
        EddieBossAnimClips::DAMAGE_CLIPS[11],
    ),
];

pub(super) const EDB_DEATH_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "6801: Boss Defeat Cutscene",
    EddieBossAnimClips::DEATH_CUTSCENE,
)];
