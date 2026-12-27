//! Curated creature-to-James grapple pair and master James animation catalogs (`SH2-57`).

use glam::Vec3;
use sh2_core::animation::{AnimationClip, JamesBasicClips, JamesStageClips};

use super::sources::JamesAnmSource;

/// Specification for a creature-to-James grapple pair animation in the viewer.
#[derive(Debug, Clone)]
pub struct GrapplePairEntry {
    /// Creature bestiary ID (1=scu, 4=red, 5=pap, 6=ike, 8=tyu, 9=bos).
    pub creature_id: u32,
    /// Human-readable title of the grapple encounter.
    pub name: &'static str,
    /// Creature species description.
    pub description: &'static str,
    /// Default creature animation clip.
    pub enemy_clip: AnimationClip,
    /// Human-readable label for the creature clip.
    pub enemy_clip_name: &'static str,
    /// Default James Sunderland animation clip.
    pub james_clip: AnimationClip,
    /// Human-readable label for the James clip.
    pub james_clip_name: &'static str,
    /// Animation data source for James.
    pub james_anm_source: JamesAnmSource,
    /// Alternative creature clips available for toggling (e.g. phases or stage clips).
    pub alt_enemy_clips: &'static [(AnimationClip, &'static str)],
    /// Alternative James clips available for toggling (e.g. hoisted vs grounded vs breakout).
    pub alt_james_clips: &'static [(AnimationClip, &'static str, JamesAnmSource)],
    /// Authentic relative offset $(X, Y, Z)$ of creature relative to James (in mm).
    pub default_anchor_offset: Vec3,
    /// Default vertical elevation of James in world space (in mm, where $-Y$ is up).
    pub default_james_y_offset: f32,
    /// Default vertical elevation of creature in world space (in mm).
    pub default_enemy_y_offset: f32,
    /// Default creature yaw rotation in radians.
    pub enemy_yaw: f32,
    /// Default James yaw rotation in radians.
    pub james_yaw: f32,
    /// Default camera orbit distance in mm.
    pub camera_distance: f32,
    /// Default camera focal target $Y$ elevation in mm.
    pub camera_target_y: f32,
    /// Authentic reverse-engineering notes from PS2 `SLUS_202.28`.
    pub notes: &'static str,
}

/// Master catalog of inspectable creature grapple pairs.
pub static GRAPPLE_CATALOG: &[GrapplePairEntry] = &[
    // --- 0: Flesh Lips (ike) ---
    GrapplePairEntry {
        creature_id: 6,
        name: "Flesh Lips (Ceiling Overhead Choke)",
        description: "Ceiling-mounted cage creature hanging overhead, strangling James with its lower legs",
        enemy_clip: AnimationClip::new(87, 110, 30.0, true),
        enemy_clip_name: "Ceiling Hang Choke Hold [aid 3304] (87..=110 @ 30fps)",
        james_clip: JamesStageClips::FLESH_LIPS_CEILING_CHOKE_LOOP,
        james_clip_name: "Flesh Lips Ceiling Choke Hold Loop [aid 20039] (245..=268 @ 30fps)",
        james_anm_source: JamesAnmSource::HospitalStage,
        alt_enemy_clips: &[
            (
                AnimationClip::new(72, 86, 15.0, false),
                "Ceiling Reach Down / Initial Grab [aid 3303] (72..=86 @ 15fps)",
            ),
            (
                AnimationClip::new(111, 140, 15.0, false),
                "Ceiling Choke Release [aid 3305] (111..=140 @ 15fps)",
            ),
        ],
        alt_james_clips: &[
            (
                JamesStageClips::FLESH_LIPS_CHOKE_GRAB,
                "Flesh Lips Initial Choke Grab Hit [aid 20038] (230..=244 @ 15fps)",
                JamesAnmSource::HospitalStage,
            ),
            (
                JamesStageClips::FLESH_LIPS_CHOKE_RELEASE,
                "Flesh Lips Choke Release Drop [aid 20041] (299..=328 @ 15fps)",
                JamesAnmSource::HospitalStage,
            ),
            (
                JamesStageClips::FLESH_LIPS_CHOKE_DEATH,
                "Flesh Lips Choke Death Collapse [aid 20040] (269..=298 @ 15fps)",
                JamesAnmSource::HospitalStage,
            ),
            (
                JamesStageClips::FLESH_LIPS_CHOKE_FULL,
                "Flesh Lips Grab + Choke Loop Combined (230..=268 @ 15fps)",
                JamesAnmSource::HospitalStage,
            ),
        ],
        default_anchor_offset: Vec3::new(52.1332, -1550.9032, 36.4947),
        default_james_y_offset: 0.0,
        default_enemy_y_offset: -1550.9032,
        enemy_yaw: std::f32::consts::PI,
        james_yaw: 0.0,
        camera_distance: 2400.0,
        camera_target_y: -800.0,
        notes: "PS2 gy_hxw overlay (jms_stg_hospital_1fw_b.anm 245..=268, aid=20039): 100% byte-identical 99-frame strangle block to Pyramid Head.",
    },
    // --- 1: Mary Final Boss (bos) Phase 1: Catch & Lift ---
    GrapplePairEntry {
        creature_id: 9,
        name: "Mary Final Boss (Phase 1: Catch & Lift)",
        description: "Floating bed frame cage lunges forward, catching James with prehensile tentacles",
        enemy_clip: AnimationClip::new(74, 88, 15.0, false),
        enemy_clip_name: "LIFT_CARRY Initial Catch & Lift [aid 5803] (74..=88 @ 15fps)",
        james_clip: JamesStageClips::MARY_TENTACLE_CHOKE_FULL,
        james_clip_name: "Mary Boss Phase 1: Tentacle Catch & Lift [aid 20056] (272..=286 @ 15fps)",
        james_anm_source: JamesAnmSource::HotelStage,
        alt_enemy_clips: &[
            (
                AnimationClip::new(59, 73, 30.0, false),
                "Forward Lunge Catch [aid 5802] (59..=73 @ 30fps)",
            ),
            (
                AnimationClip::new(89, 112, 30.0, true),
                "CHOKE_HOLD Looping Strangle [aid 5804] (89..=112 @ 30fps)",
            ),
        ],
        alt_james_clips: &[
            (
                JamesStageClips::MARY_TENTACLE_CHOKE_LOOP,
                "Mary Boss Phase 2: Suspended Tentacle Choke Loop [aid 20054] (218..=241 @ 30fps)",
                JamesAnmSource::HotelStage,
            ),
            (
                JamesStageClips::MARY_TENTACLE_CHOKE_RELEASE,
                "Mary Boss Tentacle Breakout Release [aid 20057] (287..=301 @ 15fps)",
                JamesAnmSource::HotelStage,
            ),
            (
                JamesStageClips::MARY_TENTACLE_CHOKE_DEATH,
                "Mary Boss Tentacle Choke Death Collapse [aid 20055] (242..=271 @ 7.5fps)",
                JamesAnmSource::HotelStage,
            ),
        ],
        default_anchor_offset: Vec3::new(0.0, -1496.4872, 0.0),
        default_james_y_offset: 0.0,
        default_enemy_y_offset: -1496.4872,
        enemy_yaw: std::f32::consts::PI,
        james_yaw: 0.0,
        camera_distance: 2600.0,
        camera_target_y: -950.0,
        notes: "PS2_HUGGING_POS[4] = [0.0, 1496.49, 0.0] (0x0021fbd4). Mary's cage floats at -1496.5mm overhead; tentacles reach down to James's neck.",
    },
    // --- 2: Mary Final Boss (bos) Phase 2: Looping Choke Hold ---
    GrapplePairEntry {
        creature_id: 9,
        name: "Mary Final Boss (Phase 2: Looping Choke Hold)",
        description: "Mary sustains strangulation with tentacles coiled around James's neck in lockstep loop",
        enemy_clip: AnimationClip::new(89, 112, 30.0, true),
        enemy_clip_name: "CHOKE_HOLD Looping Strangle [aid 5804] (89..=112 @ 30fps)",
        james_clip: JamesStageClips::MARY_TENTACLE_CHOKE_LOOP,
        james_clip_name: "Mary Boss Phase 2: Suspended Tentacle Choke Loop [aid 20054] (218..=241 @ 30fps)",
        james_anm_source: JamesAnmSource::HotelStage,
        alt_enemy_clips: &[
            (
                AnimationClip::new(113, 136, 30.0, false),
                "RELEASE Breakout Reaction [aid 5805] (113..=136 @ 30fps)",
            ),
            (
                AnimationClip::new(74, 88, 15.0, false),
                "LIFT_CARRY Catch [aid 5803] (74..=88 @ 15fps)",
            ),
        ],
        alt_james_clips: &[
            (
                JamesStageClips::MARY_TENTACLE_CHOKE_FULL,
                "Mary Boss Phase 1: Tentacle Catch & Lift [aid 20056] (272..=286 @ 15fps)",
                JamesAnmSource::HotelStage,
            ),
            (
                JamesStageClips::MARY_TENTACLE_CHOKE_RELEASE,
                "Mary Boss Tentacle Breakout Release [aid 20057] (287..=301 @ 15fps)",
                JamesAnmSource::HotelStage,
            ),
            (
                JamesStageClips::MARY_TENTACLE_CHOKE_DEATH,
                "Mary Boss Tentacle Choke Death Collapse [aid 20055] (242..=271 @ 7.5fps)",
                JamesAnmSource::HotelStage,
            ),
        ],
        default_anchor_offset: Vec3::new(0.0, -1496.4872, 0.0),
        default_james_y_offset: 0.0,
        default_enemy_y_offset: -1496.4872,
        enemy_yaw: std::f32::consts::PI,
        james_yaw: 0.0,
        camera_distance: 2500.0,
        camera_target_y: -950.0,
        notes: "PS2_HUGGING_POS[4] = [0.0, 1496.49, 0.0] (0x0021fbd4). Tentacle coil (+670mm local -> -826.5mm world) wraps James's throat (-824.9mm).",
    },
    // --- 3: Pyramid Head (red) ---
    GrapplePairEntry {
        creature_id: 4,
        name: "Pyramid Head (One-Handed Choke Lift)",
        description: "Pyramid Head lifts James clean off the floor with one hand around his neck",
        enemy_clip: AnimationClip::new(271, 294, 30.0, true),
        enemy_clip_name: "One-Handed Choke Lift [aid 5308] (271..=294 @ 30fps)",
        james_clip: JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_LOOP,
        james_clip_name: "Pyramid Head One-Handed Choke Lift Loop [aid 20030] (455..=478 @ 30fps)",
        james_anm_source: JamesAnmSource::ApartStair,
        alt_enemy_clips: &[
            (
                AnimationClip::new(256, 270, 15.0, false),
                "Initial One-Handed Neck Grab [aid 5307] (256..=270 @ 15fps)",
            ),
            (
                AnimationClip::new(295, 305, 30.0, false),
                "Choke Release Drop [aid 5309] (295..=305 @ 30fps)",
            ),
        ],
        alt_james_clips: &[
            (
                JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_GRAB,
                "Pyramid Head Initial Neck Grab Hit [aid 20029] (440..=454 @ 15fps)",
                JamesAnmSource::ApartStair,
            ),
            (
                JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_RELEASE,
                "Pyramid Head Choke Release Drop [aid 20032] (509..=538 @ 15fps)",
                JamesAnmSource::ApartStair,
            ),
            (
                JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_DEATH,
                "Pyramid Head Choke Death Drop [aid 20031] (479..=508 @ 15fps)",
                JamesAnmSource::ApartStair,
            ),
        ],
        default_anchor_offset: Vec3::new(43.5385, -93.4794, 353.9123),
        default_james_y_offset: -93.4794,
        default_enemy_y_offset: 0.0,
        enemy_yaw: std::f32::consts::PI,
        james_yaw: 0.0,
        camera_distance: 2400.0,
        camera_target_y: -850.0,
        notes: "PS2_HUGGING_POS[1] = [43.54, -93.48, 353.91] (0x0021fa84). Exact PS2 elevation (-93.48mm) and distance (+353.91mm) with zero neck clipping.",
    },
    // --- 4: Abstract Daddy (pap) ---
    GrapplePairEntry {
        creature_id: 5,
        name: "Abstract Daddy (Standing Bed Torso Pin)",
        description: "Upright frame pins James against its torso, attempting to suffocate him",
        enemy_clip: AnimationClip::new(70, 93, 30.0, true),
        enemy_clip_name: "Standing Bed Smother Hold [aid 5704] (70..=93 @ 30fps)",
        james_clip: JamesStageClips::ABSTRACT_DADDY_STRUGGLE_LIFT,
        james_clip_name: "Abstract Daddy Front Smother Hold Loop [aid 20043] (313..=336 @ 30fps)",
        james_anm_source: JamesAnmSource::LabyrinthE,
        alt_enemy_clips: &[
            (
                AnimationClip::new(50, 69, 30.0, false),
                "Initial Bed Embrace Grab [aid 5703] (50..=69 @ 30fps)",
            ),
            (
                AnimationClip::new(94, 113, 30.0, false),
                "Breakout Push Back [aid 5705] (94..=113 @ 30fps)",
            ),
        ],
        alt_james_clips: &[
            (
                JamesStageClips::ABSTRACT_DADDY_FRONT_GRAB,
                "Abstract Daddy Front Grab Hit [aid 20042] (298..=312 @ 22.5fps)",
                JamesAnmSource::LabyrinthE,
            ),
            (
                JamesStageClips::ABSTRACT_DADDY_FRONT_RELEASE,
                "Abstract Daddy Front Breakout Release [aid 20044] (337..=351 @ 15fps)",
                JamesAnmSource::LabyrinthE,
            ),
            (
                JamesStageClips::ABSTRACT_DADDY_FRONT_DEATH,
                "Abstract Daddy Front Smother Death [aid 20045] (352..=381 @ 7.5fps)",
                JamesAnmSource::LabyrinthE,
            ),
            (
                JamesStageClips::ABSTRACT_DADDY_BACK_LOOP,
                "Abstract Daddy Rear Smother Hold Loop [aid 20047] (397..=420 @ 30fps)",
                JamesAnmSource::LabyrinthE,
            ),
        ],
        default_anchor_offset: Vec3::new(0.0, 0.0, 328.0524),
        default_james_y_offset: 0.0,
        default_enemy_y_offset: 0.0,
        enemy_yaw: std::f32::consts::PI,
        james_yaw: 0.0,
        camera_distance: 2500.0,
        camera_target_y: -800.0,
        notes: "PS2 gz_lre overlay (jms_stg_labyrinth_e.anm 313..=336, aid=20043) & PS2_HUGGING_POS[2] = [0.0, 0.0, 328.05].",
    },
    // --- 5: Lying Figure (scu) ---
    GrapplePairEntry {
        creature_id: 1,
        name: "Lying Figure (Standing Acid Vomit Pin)",
        description: "Straightjacket creature grapples James upright, preparing to vomit acid point-blank",
        enemy_clip: AnimationClip::new(66, 88, 30.0, true),
        enemy_clip_name: "Standing Pin Hold (66..=88 @ 30fps)",
        james_clip: JamesBasicClips::STRUGGLE_TORSO,
        james_clip_name: "Torso Pin Struggle [aid 128] (612..=629 @ 15fps)",
        james_anm_source: JamesAnmSource::Basic,
        alt_enemy_clips: &[(
            AnimationClip::new(89, 104, 30.0, false),
            "Breakout Recoil (89..=104 @ 30fps)",
        )],
        alt_james_clips: &[
            (
                JamesStageClips::ABSTRACT_DADDY_STRUGGLE_LIFT,
                "Labyrinth East Smother Loop [aid 20043] (313..=336 @ 30fps)",
                JamesAnmSource::LabyrinthE,
            ),
            (
                JamesBasicClips::STRUGGLE_RELEASE,
                "Breakout Shove [aid 130] (652..=670 @ 30fps)",
                JamesAnmSource::Basic,
            ),
        ],
        default_anchor_offset: Vec3::new(0.0, 0.0, 480.0),
        default_james_y_offset: 0.0,
        default_enemy_y_offset: 0.0,
        enemy_yaw: std::f32::consts::PI,
        james_yaw: 0.0,
        camera_distance: 2200.0,
        camera_target_y: -800.0,
        notes: "Standard torso hold; mashing triggers breakout push before acid discharge.",
    },
    // --- 6: Creeper (tyu) ---
    GrapplePairEntry {
        creature_id: 8,
        name: "Creeper (Floor Leg Latch)",
        description: "Giant cockroach latches onto James's lower leg/foot from the floor",
        enemy_clip: AnimationClip::new(0, 15, 30.0, true),
        enemy_clip_name: "Floor Latch Scuttle (0..=15 @ 30fps)",
        james_clip: JamesBasicClips::STRUGGLE_LEG,
        james_clip_name: "Leg Stomp & Kick [aid 127] (588..=611 @ 30fps)",
        james_anm_source: JamesAnmSource::Basic,
        alt_enemy_clips: &[],
        alt_james_clips: &[(
            JamesBasicClips::KICK_DOWNED,
            "Downed Kick [aid 132] (682..=701 @ 11.25fps)",
            JamesAnmSource::Basic,
        )],
        default_anchor_offset: Vec3::new(0.0, 0.0, 280.0),
        default_james_y_offset: 0.0,
        default_enemy_y_offset: 0.0,
        enemy_yaw: 0.0,
        james_yaw: 0.0,
        camera_distance: 1800.0,
        camera_target_y: -400.0,
        notes: "Leg grapple. James kicks and stomps at the floor to dislodge the insect.",
    },
];

/// Comprehensive master catalog of all inspectable James Sunderland animation clips across basic and stage files.
pub static JAMES_MASTER_CLIP_CATALOG: &[(&str, AnimationClip, JamesAnmSource)] = &[
    // --- jms_basic1.anm struggles & combat reactions ---
    (
        "Hoisted Aloft Choke [aid 121] (457..=468 @ 15fps)",
        AnimationClip::new(457, 468, 15.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Throat Choke Struggle [aid 129] (632..=649 @ 15fps)",
        AnimationClip::new(632, 649, 15.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Torso Pin Struggle [aid 128] (612..=629 @ 15fps)",
        AnimationClip::new(612, 629, 15.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Leg Stomp & Creeper Struggle [aid 127] (588..=611 @ 30fps)",
        AnimationClip::new(588, 611, 30.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Breakout Shove / Kick Free [aid 130] (652..=670 @ 30fps)",
        AnimationClip::new(652, 670, 30.0, false),
        JamesAnmSource::Basic,
    ),
    (
        "Hurt / Damage Flinch [aid 122] (453..=470 @ 15fps)",
        AnimationClip::new(453, 470, 15.0, false),
        JamesAnmSource::Basic,
    ),
    (
        "Heavy Hurt / Knockback Recoil [aid 123] (471..=498 @ 15fps)",
        AnimationClip::new(471, 498, 15.0, false),
        JamesAnmSource::Basic,
    ),
    (
        "Ground Knockdown Stumble [aid 124] (499..=520 @ 15fps)",
        AnimationClip::new(499, 520, 15.0, false),
        JamesAnmSource::Basic,
    ),
    (
        "Collapse / Death Fall [aid 131] (256..=280 @ 15fps)",
        AnimationClip::new(256, 280, 15.0, false),
        JamesAnmSource::Basic,
    ),
    (
        "Downed Enemy Kick [aid 132] (682..=701 @ 11.25fps)",
        AnimationClip::new(682, 701, 11.25, false),
        JamesAnmSource::Basic,
    ),
    (
        "Downed Enemy Stomp [aid 133] (702..=719 @ 7.5fps)",
        AnimationClip::new(702, 719, 7.5, false),
        JamesAnmSource::Basic,
    ),
    (
        "Standing Idle Breathing [aid 01] (1..=10 @ 15fps)",
        AnimationClip::new(1, 10, 15.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Walk Forward [aid 02] (51..=74 @ 30fps)",
        AnimationClip::new(51, 74, 30.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Run Sprint [aid 03] (99..=146 @ 30fps)",
        AnimationClip::new(99, 146, 30.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Weapon Aim Readiness [aid 04] (200..=230 @ 30fps)",
        AnimationClip::new(200, 230, 30.0, true),
        JamesAnmSource::Basic,
    ),
    (
        "Weapon Strike Attack [aid 05] (231..=270 @ 30fps)",
        AnimationClip::new(231, 270, 30.0, false),
        JamesAnmSource::Basic,
    ),
    // --- jms_stg_hospital_1fw_b.anm (Hospital 1FW Boss Stage - Flesh Lips) ---
    (
        "Flesh Lips Ceiling Choke Hold Loop [aid 20039] (245..=268 @ 30fps)",
        AnimationClip::new(245, 268, 30.0, true),
        JamesAnmSource::HospitalStage,
    ),
    (
        "Flesh Lips Initial Choke Grab Hit [aid 20038] (230..=244 @ 15fps)",
        AnimationClip::new(230, 244, 15.0, false),
        JamesAnmSource::HospitalStage,
    ),
    (
        "Flesh Lips Choke Release Drop [aid 20040] (269..=298 @ 15fps)",
        AnimationClip::new(269, 298, 15.0, false),
        JamesAnmSource::HospitalStage,
    ),
    (
        "Flesh Lips Choke Death Collapse [aid 20041] (299..=328 @ 15fps)",
        AnimationClip::new(299, 328, 15.0, false),
        JamesAnmSource::HospitalStage,
    ),
    // --- jms_stg_end_recovery.anm (Final Boss Stage - Mary Boss) ---
    (
        "Mary Boss Phase 1: Tentacle Catch & Lift [aid 20056] (272..=286 @ 15fps)",
        AnimationClip::new(272, 286, 15.0, false),
        JamesAnmSource::HotelStage,
    ),
    (
        "Mary Boss Phase 2: Suspended Tentacle Choke Loop [aid 20054] (218..=241 @ 30fps)",
        AnimationClip::new(218, 241, 30.0, true),
        JamesAnmSource::HotelStage,
    ),
    (
        "Mary Boss Tentacle Breakout Release [aid 20055] (287..=301 @ 15fps)",
        AnimationClip::new(287, 301, 15.0, false),
        JamesAnmSource::HotelStage,
    ),
    (
        "Mary Boss Tentacle Choke Death Collapse [aid 20057] (242..=271 @ 15fps)",
        AnimationClip::new(242, 271, 15.0, false),
        JamesAnmSource::HotelStage,
    ),
];
