//! Authentic PS2 Grapple Master Data Tables and Specifications.
//!
//! Ground truth decompiled from `prototype_extracted/SLUS_202.28`:
//! - `hugging_pos[4][5]` table at virtual address `0x0034c200`
//! - `hurihodoki_timer[5][5]` breakout table at virtual address `0x002a8e10`
//! - `PlayerCheckHuggingAttack` (`0x00110070`) and `PlayerCheckAnimeLower` Case 17 (`0x0010e4d8`)
//!
//! # Pure Data Ingestion Note:
//! This open-source engine does NOT contain, rip, or bundle any proprietary Konami
//! meshes, textures, or audio assets. All animation parameters here represent purely
//! skeletal keyframe indices and playback frame rates that direct the runtime animation
//! system to ingest data from user-supplied authentic retail game files.

use crate::animation::{AnimationClip, JamesStageClips};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Identifiers for enemies participating in combat and grapple interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum BestiaryId {
    LyingFigure = 1,
    Mannequin = 2,
    BubbleHeadNurse = 3,
    PyramidHead = 4,
    AbstractDaddy = 5,
    FleshLips = 6,
    Mandarin = 7,
    Creeper = 8,
    MaryBoss = 9,
}

impl BestiaryId {
    pub const fn from_raw(id: u32) -> Option<Self> {
        match id {
            1 => Some(Self::LyingFigure),
            2 => Some(Self::Mannequin),
            3 => Some(Self::BubbleHeadNurse),
            4 => Some(Self::PyramidHead),
            5 => Some(Self::AbstractDaddy),
            6 => Some(Self::FleshLips),
            7 => Some(Self::Mandarin),
            8 => Some(Self::Creeper),
            9 => Some(Self::MaryBoss),
            _ => None,
        }
    }

    /// Map [`crate::ai::creatures::EnemySpecies`] to [`BestiaryId`] for grapple initiation
    /// regardless of runtime instance ID (`GrappleSession::initiate_from_hit`).
    pub const fn from_species(species: crate::ai::creatures::EnemySpecies) -> Option<Self> {
        use crate::ai::creatures::EnemySpecies;
        match species {
            EnemySpecies::LyingFigure => Some(Self::LyingFigure),
            EnemySpecies::Mannequin => Some(Self::Mannequin),
            EnemySpecies::Nurse => Some(Self::BubbleHeadNurse),
            EnemySpecies::PyramidHead | EnemySpecies::TwinPyramidHead => Some(Self::PyramidHead),
            EnemySpecies::AbstractDaddy => Some(Self::AbstractDaddy),
            EnemySpecies::FleshLips => Some(Self::FleshLips),
            EnemySpecies::Mandarin => Some(Self::Mandarin),
            EnemySpecies::Creeper => Some(Self::Creeper),
            EnemySpecies::MaryBoss => Some(Self::MaryBoss),
            EnemySpecies::Eddie | EnemySpecies::RoomInsect => None,
        }
    }
}

/// Authentic 4D vectors from PS2 `hugging_pos[5]` table at virtual address `0x0034c200`
/// (dispatched by `PlayerMove` at `0x0021f7a8..0x0021fc18` into `PlayerCheckHuggedPos` at `0x0021bdc0`).
/// Columns: `[X (lateral), Y (vertical), Z (forward), W (padding)]`.
pub const PS2_HUGGING_POS: [[f32; 4]; 5] = [
    // Vector 0 (sp+48, 0x0021fad8): Flesh Lips overhead ceiling choke (aid 20038..20040, attacks 54/55)
    [52.1332, 1550.9032, 36.4947, 0.0],
    // Vector 1 (sp+64, 0x0021fa84): Pyramid Head one-handed choke lift (aid 20029..20031, attacks 47/48)
    [43.5385, -93.4794, 353.9123, 0.0],
    // Vector 2 (sp+80, 0x0021fb2c): Abstract Daddy front standing smother (aid 20042..20045, attacks 57/58)
    [0.0, 0.0, 328.0524, 0.0],
    // Vector 3 (sp+96, 0x0021fb80): Abstract Daddy rear standing smother (aid 20046..20049, attacks 57/58 rear)
    [0.0, 0.0, 176.7915, 0.0],
    // Vector 4 (sp+112, 0x0021fbd4): Mary Final Boss overhead tentacle choke (aid 20054..20056, attacks 59/60)
    [0.0, 1496.4872, 0.0, 0.0],
];

/// Authentic struggle resistance duration matrix `hurihodoki_timer[5][5]` from Retail PC
/// `sh2pc.exe` `0x005340b0` (`PlayerCheckHuggingAttack`, shifted +6 from `SLUS_202.28` `0x002a8e10`).
///
/// **Prototype vs. Retail Drift:** `SLUS_202.28` `0x002a8e10` had `[0.07, 0.08, 0.10, 0.13, 0.10]`
/// for Beginner (Row 0); Retail PC `sh2pc.exe` `0x005340b0` raises Beginner to match Easy
/// (`[0.35, 0.40, 0.50, 0.65, 0.50]`).
///
/// Rows: Game difficulty (`0=Beginner`, `1=Easy`, `2=Normal`, `3=Hard`, `4=Extra`).
/// Columns: Attack classification column (Retail PC `sh2_attack_list` `0x00629000` IDs):
/// - Col 0: Pyramid Head (Strike `53` / `0x35` -> Hug `54` / `0x36`, `6.0` DPS)
/// - Col 1: Flesh Lips (Strike `60` / `0x3c` -> Hug `61` / `0x3d`, `6.0` DPS)
/// - Col 2: Abstract Daddy (Strike `63` / `0x3f` -> Hug `64` / `0x40`, `6.0` DPS)
/// - Col 3: Mary Boss Tentacle (Strike `65` / `0x41` -> Hug `66` / `0x42`, `6.0` DPS)
/// - Col 4: Mary Boss Moth Swarm (Strike `68` / `0x44` -> Hug `69` / `0x45`, `1.5` DPS)
pub const PS2_HURIHODOKI_TIMER: [[f32; 5]; 5] = [
    [0.35, 0.40, 0.50, 0.65, 0.50], // Beginner (0) — Retail PC 0x005340b0
    [0.35, 0.40, 0.50, 0.65, 0.50], // Easy (1)
    [0.70, 0.80, 1.00, 1.30, 1.00], // Normal (2)
    [1.40, 1.60, 2.00, 2.60, 2.00], // Hard (3)
    [1.40, 1.60, 2.00, 2.60, 2.00], // Extra (4)
];

/// Relative yaw facing orientation between creature and James during grapple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrappleFacingMode {
    /// Creature turns to directly face James (yaw = player_yaw + PI).
    FaceTarget,
    /// Creature faces the same direction as James (e.g. rear ambush).
    SameDirection,
}

/// Static, zero-allocation specification of a creature's grapple interaction parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrappleSpec {
    pub bestiary_id: BestiaryId,
    /// Initial strike collision ID that begins the grapple attempt.
    pub strike_id: u32,
    /// Type 6 Hug ID used during the ongoing hold loop.
    pub hug_id: u32,
    /// Column index in `hurihodoki_timer` table (0..=4).
    pub timer_col: usize,
    /// Maximum distance threshold for grab resolution (in millimeters).
    pub grab_range: f32,
    /// Damage-over-time applied while holding James (DPS).
    pub hold_dps: f32,
    /// Looping hold clip played by the creature's skeletal model at runtime.
    pub creature_hold_clip: AnimationClip,
    /// Optional recoil or release animation played by the creature upon breakout.
    pub creature_breakout_clip: Option<AnimationClip>,
    /// Authentic initial grab/latch animation clip played by James (`GrapplePhase::Latching`,
    /// `sh2pc.exe` `0x00530000:2097-2183`: `0x4e3d`/`0x4e46`/`0x4e4a`/`0x4e52`/`0x4e58`).
    pub james_grab_clip: AnimationClip,
    /// Authentic animation clip played by James while struggling in this grapple.
    pub james_struggle_clip: AnimationClip,
    /// Authentic animation clip played by James when breaking free (`SLUS_202.28` `m3_play.c:2195-2240`).
    pub james_breakout_clip: AnimationClip,
    /// World-space coordinate offset relative to James `[X (lateral), Y (vertical), Z (forward)]`.
    pub anchor_offset: Vec3,
    /// Relative yaw alignment mode.
    pub facing_mode: GrappleFacingMode,
    /// Optional relative path of the stage/encounter overlay ANM file for James (e.g. `Some("data/chr/jms/jms_stg_hospital_3f_b.anm")`).
    /// If `None`, standard `data/chr/jms/jms_basic1.anm` is used.
    pub james_anm_overlay: Option<&'static str>,
}

impl GrappleSpec {
    /// Retrieve the base breakout duration for this grapple at a given difficulty level (0=Beginner..4=Extra).
    #[inline]
    pub const fn breakout_duration(&self, difficulty: usize) -> f32 {
        let diff = if difficulty > 4 { 2 } else { difficulty };
        let col = if self.timer_col > 4 {
            0
        } else {
            self.timer_col
        };
        PS2_HURIHODOKI_TIMER[diff][col]
    }
}

// ----------------------------------------------------------------------------
// Authentic Static Specifications (Retail PC sh2pc.exe 0x00629000 & 0x005340b0)
// ----------------------------------------------------------------------------

pub const SPEC_FLESH_LIPS: GrappleSpec = GrappleSpec {
    bestiary_id: BestiaryId::FleshLips,
    strike_id: 60, // Retail PC 0x3c (SLUS 54 + 6)
    hug_id: 61,    // Retail PC 0x3d (SLUS 55 + 6, ap=0.20 * 30Hz = 6.0 DPS)
    timer_col: 1,
    // Retail PC `sh2_attack_list[61].max_range` (`sh2pc.exe` `0x00629000`).
    grab_range: 250.0,
    hold_dps: 6.0,
    creature_hold_clip: AnimationClip::from_ps2_speed(87, 110, 2048, true),
    // `ike_anim` `aid 5606` (`SLUS 0x0038aac0` / `sh2pc 0x006b2574`): `111..=125` @ `2048` (30.0 fps).
    creature_breakout_clip: Some(AnimationClip::from_ps2_speed(111, 125, 2048, false)),
    james_grab_clip: JamesStageClips::FLESH_LIPS_CHOKE_GRAB,
    james_struggle_clip: JamesStageClips::FLESH_LIPS_CEILING_CHOKE_LOOP,
    james_breakout_clip: JamesStageClips::FLESH_LIPS_CHOKE_RELEASE,
    anchor_offset: Vec3::new(
        PS2_HUGGING_POS[0][0],
        -PS2_HUGGING_POS[0][1], // Authentic PS2_HUGGING_POS[0]: hook at -1550.9mm brings legs (+831.8mm) to James's neck (-719mm)
        PS2_HUGGING_POS[0][2],
    ),
    facing_mode: GrappleFacingMode::FaceTarget,
    james_anm_overlay: Some("data/chr/jms/jms_stg_hospital_1fw_b.anm"),
};

pub const SPEC_ABSTRACT_DADDY: GrappleSpec = GrappleSpec {
    bestiary_id: BestiaryId::AbstractDaddy,
    strike_id: 63, // Retail PC 0x3f (SLUS 57 + 6)
    hug_id: 64,    // Retail PC 0x40 (SLUS 58 + 6, ap=0.20 * 30Hz = 6.0 DPS)
    timer_col: 2,
    // Retail PC `sh2_attack_list[64].max_range` (`sh2pc.exe` `0x00629000`).
    grab_range: 400.0,
    hold_dps: 6.0,
    // `pap_anim` `aid 5704` (`SLUS 0x0038b080` / `sh2pc 0x006b2704`): `70..=93` @ `2048` (30.0 fps).
    creature_hold_clip: AnimationClip::from_ps2_speed(70, 93, 2048, true),
    // `pap_anim` `aid 5705` (`SLUS 0x0038b080` / `sh2pc 0x006b2704`): `94..=113` @ `2048` (30.0 fps).
    creature_breakout_clip: Some(AnimationClip::from_ps2_speed(94, 113, 2048, false)),
    james_grab_clip: JamesStageClips::ABSTRACT_DADDY_FRONT_GRAB,
    james_struggle_clip: JamesStageClips::ABSTRACT_DADDY_STRUGGLE_LIFT,
    james_breakout_clip: JamesStageClips::ABSTRACT_DADDY_FRONT_RELEASE,
    anchor_offset: Vec3::new(
        PS2_HUGGING_POS[2][0],
        PS2_HUGGING_POS[2][1],
        PS2_HUGGING_POS[2][2], // Authentic PS2_HUGGING_POS[2]: [0.0, 0.0, 328.0524]
    ),
    facing_mode: GrappleFacingMode::FaceTarget,
    james_anm_overlay: Some("data/chr/jms/jms_stg_labyrinth_e.anm"),
};

pub const SPEC_MARY_BOSS: GrappleSpec = GrappleSpec {
    bestiary_id: BestiaryId::MaryBoss,
    strike_id: 65, // Retail PC 0x41 (SLUS 59 + 6)
    hug_id: 66,    // Retail PC 0x42 (SLUS 60 + 6, ap=0.20 * 30Hz = 6.0 DPS)
    timer_col: 3,
    // Retail PC `sh2_attack_list[66].max_range` (`sh2pc.exe` `0x00629948`).
    grab_range: 300.0,
    hold_dps: 6.0,
    // `bos_anim` `aid 5804` (`SLUS 0x00396d20` / `sh2pc 0x006b2a9c`): `89..=112` @ `2048` (30.0 fps).
    creature_hold_clip: AnimationClip::from_ps2_speed(89, 112, 2048, true),
    // `bos_anim` `aid 5805` (`SLUS 0x00396d20` / `sh2pc 0x006b2a9c`): `113..=136` @ `2048` (30.0 fps).
    creature_breakout_clip: Some(AnimationClip::from_ps2_speed(113, 136, 2048, false)),
    james_grab_clip: JamesStageClips::MARY_TENTACLE_CHOKE_GRAB,
    james_struggle_clip: JamesStageClips::MARY_TENTACLE_CHOKE_LOOP,
    james_breakout_clip: JamesStageClips::MARY_TENTACLE_CHOKE_RELEASE,
    anchor_offset: Vec3::new(
        PS2_HUGGING_POS[4][0],
        -PS2_HUGGING_POS[4][1], // Authentic PS2_HUGGING_POS[4]: Mary cage floats at -1496.4872mm overhead
        PS2_HUGGING_POS[4][2],
    ),
    facing_mode: GrappleFacingMode::FaceTarget,
    james_anm_overlay: Some("data/chr/jms/jms_stg_end_recovery.anm"),
};

/// Mary Boss moth swarm hold (`sh2pc.exe` `0x005340b0` col 4: strike `68` / `0x44`, hug `69` / `0x45`).
pub const SPEC_MARY_MOTH_SWARM: GrappleSpec = GrappleSpec {
    bestiary_id: BestiaryId::MaryBoss,
    strike_id: 68, // Retail PC 0x44 (SLUS 62 + 6)
    hug_id: 69,    // Retail PC 0x45 (SLUS 63 + 6, ap=0.05 * 30Hz = 1.5 DPS)
    timer_col: 4,
    // Retail PC `sh2_attack_list[69].max_range` (`sh2pc.exe` `0x00629000`).
    grab_range: 300.0,
    hold_dps: 1.5,
    // `bos_anim` `aid 5804` (`SLUS 0x00396d20` / `sh2pc 0x006b2a9c`): `89..=112` @ `2048` (30.0 fps).
    creature_hold_clip: AnimationClip::from_ps2_speed(89, 112, 2048, true),
    // `bos_anim` `aid 5805` (`SLUS 0x00396d20` / `sh2pc 0x006b2a9c`): `113..=136` @ `2048` (30.0 fps).
    creature_breakout_clip: Some(AnimationClip::from_ps2_speed(113, 136, 2048, false)),
    // `sh2pc.exe` `0x007afcb0..0x007afcd4` & `0x00530000:2166`: moth swarm uses `20050/20052/20051`.
    james_grab_clip: JamesStageClips::MARY_MOTH_GRAB,
    james_struggle_clip: JamesStageClips::MARY_MOTH_LOOP,
    james_breakout_clip: JamesStageClips::MARY_MOTH_RELEASE,
    anchor_offset: Vec3::new(
        PS2_HUGGING_POS[4][0],
        -PS2_HUGGING_POS[4][1],
        PS2_HUGGING_POS[4][2],
    ),
    facing_mode: GrappleFacingMode::FaceTarget,
    james_anm_overlay: Some("data/chr/jms/jms_stg_end_recovery.anm"),
};

pub const SPEC_PYRAMID_HEAD: GrappleSpec = GrappleSpec {
    bestiary_id: BestiaryId::PyramidHead,
    strike_id: 53, // Retail PC 0x35 (SLUS 47 + 6)
    hug_id: 54,    // Retail PC 0x36 (SLUS 48 + 6, ap=0.20 * 30Hz = 6.0 DPS)
    timer_col: 0,
    // Retail PC `sh2_attack_list[54].max_range` (`sh2pc.exe` `0x00629000`).
    grab_range: 250.0,
    hold_dps: 6.0,
    // `red_anim` `aid 5308` (`SLUS 0x0038c5f0` / `sh2pc 0x006b2204`): `271..=294` @ `2048` (30.0 fps).
    creature_hold_clip: AnimationClip::from_ps2_speed(271, 294, 2048, true),
    // `red_anim` `aid 5309` (`SLUS 0x0038c5f0` / `sh2pc 0x006b2204`): `295..=305` @ `2048` (30.0 fps).
    creature_breakout_clip: Some(AnimationClip::from_ps2_speed(295, 305, 2048, false)),
    james_grab_clip: JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_GRAB,
    james_struggle_clip: JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_LOOP,
    james_breakout_clip: JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_RELEASE,
    anchor_offset: Vec3::new(
        PS2_HUGGING_POS[1][0],
        PS2_HUGGING_POS[1][1], // Authentic PS2_HUGGING_POS[1]: [43.5385, -93.4794, 353.9123]
        PS2_HUGGING_POS[1][2],
    ),
    facing_mode: GrappleFacingMode::FaceTarget,
    james_anm_overlay: Some("data/chr/jms/jms_stg_apart_stair.anm"),
};

/// Lookup the authentic grapple specification for a creature species, if it possesses a Type 6 hug grab.
///
/// Verified against `PlayerCheckHuggingAttack` (`SLUS_202.28` `0x00110070` / `sh2pc.exe` `0x005340b0`):
/// only Pyramid Head, Flesh Lips, Abstract Daddy, and Mary Boss have Type 6 hug grapples.
/// Lying Figure, Mannequin, Nurse, Mandarin, and Creeper do NOT have hug grapples.
#[inline]
pub const fn get_grapple_spec(species: BestiaryId) -> Option<&'static GrappleSpec> {
    get_grapple_spec_for_attack(species, None)
}

/// Lookup the authentic grapple specification for `(species, retail_attack_id)`.
///
/// Dispatches `SPEC_MARY_MOTH_SWARM` (`68`/`69`, `1.5 DPS`, `sh2pc.exe` `0x005340b0` col 4)
/// when Mary Boss grabs James via her moth swarm (`enBOSCtrlGenerate` `0x00140090`), and
/// `SPEC_MARY_BOSS` (`65`/`66`, `6.0 DPS`, col 3) for her tentacle choke.
#[inline]
pub const fn get_grapple_spec_for_attack(
    species: BestiaryId,
    attack_id: Option<u32>,
) -> Option<&'static GrappleSpec> {
    match species {
        BestiaryId::FleshLips => Some(&SPEC_FLESH_LIPS),
        BestiaryId::AbstractDaddy => Some(&SPEC_ABSTRACT_DADDY),
        BestiaryId::MaryBoss => match attack_id {
            Some(68 | 69) => Some(&SPEC_MARY_MOTH_SWARM),
            _ => Some(&SPEC_MARY_BOSS),
        },
        BestiaryId::PyramidHead => Some(&SPEC_PYRAMID_HEAD),
        _ => None,
    }
}
