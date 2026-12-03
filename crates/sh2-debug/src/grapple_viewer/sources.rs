//! James Sunderland `.anm` source enumeration and timeline clip generation (`SH2-57`).

use sh2_core::animation::AnimationClip;

/// Source of animation data for James Sunderland.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JamesAnmSource {
    /// Basic character locomotion & struggle animations from `jms_basic1.anm`.
    Basic,
    /// Stage-specific Flesh Lips choke animations from `jms_stg_hospital_1fw_b.anm` (`gy_hxw`).
    HospitalStage,
    /// Stage-specific Mary Final Boss tentacle choke animations from `jms_stg_end_recovery.anm` (`gz_erc`).
    HotelStage,
    /// Unarmed combat, reactions & grabs from `jms_wpnone.anm`.
    WpNone,
    /// Apartments 2F/3F Pyramid Head encounter animations from `jms_stg_apart_w2f.anm`.
    ApartW2F,
    /// Apartments staircase Pyramid Head encounter animations from `jms_stg_apart_stair.anm`.
    ApartStair,
    /// Labyrinth East Abstract Daddy boss room animations from `jms_stg_labyrinth_e.anm`.
    LabyrinthE,
    /// Hospital Roof Pyramid Head shove animations from `jms_stg_hospital_rf_f.anm`.
    HospitalRoof,
    /// Injured / limping gameplay reactions from `jms_basic2_1.anm`.
    Basic2_1,
    /// Critical health exhausted gameplay reactions from `jms_basic3.anm`.
    Basic3,
    /// Heavy movement variant animations from `jms_basic4.anm`.
    Basic4,
    /// Alternative locomotion animations from `jms_basic5.anm`.
    Basic5,
    /// Toluca Prison Basement animations from `jms_stg_prison_bf.anm`.
    PrisonBF,
    /// Eddie meat locker boss fight animations from `jms_stg_eddie_boss.anm`.
    EddieBoss,
    /// Toluca Lake boat rowing animations from `jms_boat.anm`.
    Boat,
}

impl JamesAnmSource {
    /// All 15 major inspectable James animation sources.
    pub const fn all() -> &'static [Self] {
        &[
            Self::HospitalStage,
            Self::HotelStage,
            Self::Basic,
            Self::WpNone,
            Self::ApartW2F,
            Self::ApartStair,
            Self::LabyrinthE,
            Self::HospitalRoof,
            Self::Basic2_1,
            Self::Basic3,
            Self::Basic4,
            Self::Basic5,
            Self::PrisonBF,
            Self::EddieBoss,
            Self::Boat,
        ]
    }

    /// Relative path inside the game root directory.
    pub const fn rel_path(self) -> &'static str {
        match self {
            Self::Basic => "data/chr/jms/jms_basic1.anm",
            Self::HospitalStage => "data/chr/jms/jms_stg_hospital_1fw_b.anm",
            Self::HotelStage => "data/chr/jms/jms_stg_end_recovery.anm",
            Self::WpNone => "data/chr/jms/jms_wpnone.anm",
            Self::ApartW2F => "data/chr/jms/jms_stg_apart_w2f.anm",
            Self::ApartStair => "data/chr/jms/jms_stg_apart_stair.anm",
            Self::LabyrinthE => "data/chr/jms/jms_stg_labyrinth_e.anm",
            Self::HospitalRoof => "data/chr/jms/jms_stg_hospital_rf_f.anm",
            Self::Basic2_1 => "data/chr/jms/jms_basic2_1.anm",
            Self::Basic3 => "data/chr/jms/jms_basic3.anm",
            Self::Basic4 => "data/chr/jms/jms_basic4.anm",
            Self::Basic5 => "data/chr/jms/jms_basic5.anm",
            Self::PrisonBF => "data/chr/jms/jms_stg_prison_bf.anm",
            Self::EddieBoss => "data/chr/jms/jms_stg_eddie_boss.anm",
            Self::Boat => "data/chr/jms/jms_boat.anm",
        }
    }

    /// Resolve a [`JamesAnmSource`] from its relative `.anm` asset path.
    pub fn from_rel_path(rel_path: &str) -> Option<Self> {
        Self::all()
            .iter()
            .find(|&&src| src.rel_path() == rel_path)
            .copied()
    }

    /// Descriptive human-readable label with context.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Basic => "jms_basic1.anm (Standard Gameplay & Struggles)",
            Self::HospitalStage => "jms_stg_hospital_1fw_b.anm (Hospital 1FW Boss - Flesh Lips)",
            Self::HotelStage => "jms_stg_end_recovery.anm (Final Boss Stage - Mary Boss)",
            Self::WpNone => "jms_wpnone.anm (Unarmed Combat & Grapples)",
            Self::ApartW2F => "jms_stg_apart_w2f.anm (Apartments 2F/3F - Pyramid Head)",
            Self::ApartStair => "jms_stg_apart_stair.anm (Apartments Staircase - Pyramid Head)",
            Self::LabyrinthE => "jms_stg_labyrinth_e.anm (Labyrinth - Abstract Daddy)",
            Self::HospitalRoof => "jms_stg_hospital_rf_f.anm (Hospital Roof - Pyramid Head)",
            Self::Basic2_1 => "jms_basic2_1.anm (Injured Gameplay Reactions)",
            Self::Basic3 => "jms_basic3.anm (Critical Health Reactions)",
            Self::Basic4 => "jms_basic4.anm (Heavy Movement Variant)",
            Self::Basic5 => "jms_basic5.anm (Alternative Locomotion)",
            Self::PrisonBF => "jms_stg_prison_bf.anm (Toluca Prison Basement)",
            Self::EddieBoss => "jms_stg_eddie_boss.anm (Eddie Meat Locker Boss)",
            Self::Boat => "jms_boat.anm (Toluca Lake Rowing)",
        }
    }

    /// Total verified frame count in this animation file.
    pub const fn total_frames(self) -> u32 {
        match self {
            Self::Basic => 1112,
            Self::HospitalStage => 419,
            Self::HotelStage => 317,
            Self::WpNone => 1024,
            Self::ApartW2F => 455,
            Self::ApartStair => 554,
            Self::LabyrinthE => 481,
            Self::HospitalRoof => 410,
            Self::Basic2_1 => 1082,
            Self::Basic3 => 1002,
            Self::Basic4 => 1192,
            Self::Basic5 => 1282,
            Self::PrisonBF => 365,
            Self::EddieBoss => 230,
            Self::Boat => 225,
        }
    }
}

/// Generates all inspectable animation clips for the specified James ANM source file,
/// combining authentic curated motion sequences with complete sequential timeline window slices.
pub fn generate_clips_for_source(source: JamesAnmSource) -> Vec<(String, AnimationClip)> {
    let mut clips = Vec::new();

    // 1. Curated specific clips for known files (verified against PS2 pjames_stage_anim overlays)
    match source {
        JamesAnmSource::HospitalStage => {
            clips.push((
                "Flesh Lips Ceiling Choke Hold Loop [aid 20039] (245..=268 @ 30fps)".to_string(),
                AnimationClip::new(245, 268, 30.0, true),
            ));
            clips.push((
                "Flesh Lips Initial Choke Grab Hit [aid 20038] (230..=244 @ 15fps)".to_string(),
                AnimationClip::new(230, 244, 15.0, false),
            ));
            clips.push((
                "Flesh Lips Choke Release Drop [aid 20040] (269..=298 @ 15fps)".to_string(),
                AnimationClip::new(269, 298, 15.0, false),
            ));
            clips.push((
                "Flesh Lips Choke Death Collapse [aid 20041] (299..=328 @ 15fps)".to_string(),
                AnimationClip::new(299, 328, 15.0, false),
            ));
            clips.push((
                "Flesh Lips Grab + Choke Loop Combined (230..=268 @ 15fps)".to_string(),
                AnimationClip::new(230, 268, 15.0, true),
            ));
        }
        JamesAnmSource::HotelStage => {
            clips.push((
                "Mary Boss Phase 1: Tentacle Catch & Lift [aid 20056] (272..=286 @ 15fps)"
                    .to_string(),
                AnimationClip::new(272, 286, 15.0, false),
            ));
            clips.push((
                "Mary Boss Phase 2: Suspended Tentacle Choke Loop [aid 20054] (218..=241 @ 30fps)"
                    .to_string(),
                AnimationClip::new(218, 241, 30.0, true),
            ));
            clips.push((
                "Mary Boss Tentacle Breakout Release [aid 20055] (287..=301 @ 15fps)".to_string(),
                AnimationClip::new(287, 301, 15.0, false),
            ));
            clips.push((
                "Mary Boss Tentacle Choke Death Collapse [aid 20057] (242..=271 @ 15fps)"
                    .to_string(),
                AnimationClip::new(242, 271, 15.0, false),
            ));
        }
        JamesAnmSource::Basic => {
            clips.push((
                "Hoisted Aloft Choke [aid 121] (457..=468 @ 15fps)".to_string(),
                AnimationClip::new(457, 468, 15.0, true),
            ));
            clips.push((
                "Ground Push Reaction [aid 129] (632..=649 @ 15fps)".to_string(),
                AnimationClip::new(632, 649, 15.0, true),
            ));
            clips.push((
                "Torso Pin Struggle [aid 128] (612..=629 @ 15fps)".to_string(),
                AnimationClip::new(612, 629, 15.0, true),
            ));
            clips.push((
                "Leg Stomp & Creeper Struggle [aid 127] (588..=611 @ 30fps)".to_string(),
                AnimationClip::new(588, 611, 30.0, true),
            ));
            clips.push((
                "Breakout Shove / Kick Free [aid 130] (652..=670 @ 30fps)".to_string(),
                AnimationClip::new(652, 670, 30.0, false),
            ));
            clips.push((
                "Hurt / Damage Flinch [aid 122] (453..=470 @ 15fps)".to_string(),
                AnimationClip::new(453, 470, 15.0, false),
            ));
            clips.push((
                "Heavy Hurt / Knockback Recoil [aid 123] (471..=498 @ 15fps)".to_string(),
                AnimationClip::new(471, 498, 15.0, false),
            ));
            clips.push((
                "Ground Knockdown Stumble [aid 124] (499..=520 @ 15fps)".to_string(),
                AnimationClip::new(499, 520, 15.0, false),
            ));
            clips.push((
                "Collapse / Death Fall [aid 131] (256..=280 @ 15fps)".to_string(),
                AnimationClip::new(256, 280, 15.0, false),
            ));
            clips.push((
                "Downed Enemy Kick [aid 132] (682..=701 @ 11.25fps)".to_string(),
                AnimationClip::new(682, 701, 11.25, false),
            ));
            clips.push((
                "Downed Enemy Stomp [aid 133] (702..=719 @ 7.5fps)".to_string(),
                AnimationClip::new(702, 719, 7.5, false),
            ));
        }
        JamesAnmSource::ApartStair => {
            clips.push((
                "Pyramid Head One-Handed Choke Lift Loop [aid 20030] (455..=478 @ 30fps)"
                    .to_string(),
                AnimationClip::new(455, 478, 30.0, true),
            ));
            clips.push((
                "Pyramid Head Initial Neck Grab Hit [aid 20029] (440..=454 @ 15fps)".to_string(),
                AnimationClip::new(440, 454, 15.0, false),
            ));
            clips.push((
                "Pyramid Head Choke Release Drop [aid 20031] (479..=508 @ 15fps)".to_string(),
                AnimationClip::new(479, 508, 15.0, false),
            ));
            clips.push((
                "Pyramid Head Choke Death Drop [aid 20032] (509..=538 @ 15fps)".to_string(),
                AnimationClip::new(509, 538, 15.0, false),
            ));
        }
        JamesAnmSource::ApartW2F => {
            clips.push((
                "Apartments 2F High Lift Peak (391..=395 @ 15fps)".to_string(),
                AnimationClip::new(391, 395, 15.0, true),
            ));
            clips.push((
                "Apartments 2F Choke Reaction (351..=357 @ 15fps)".to_string(),
                AnimationClip::new(351, 357, 15.0, true),
            ));
        }
        JamesAnmSource::LabyrinthE => {
            clips.push((
                "Abstract Daddy Front Smother Hold Loop [aid 20043] (313..=336 @ 30fps)"
                    .to_string(),
                AnimationClip::new(313, 336, 30.0, true),
            ));
            clips.push((
                "Abstract Daddy Front Grab Hit [aid 20042] (298..=312 @ 15fps)".to_string(),
                AnimationClip::new(298, 312, 15.0, false),
            ));
            clips.push((
                "Abstract Daddy Front Breakout Release [aid 20045] (337..=351 @ 15fps)".to_string(),
                AnimationClip::new(337, 351, 15.0, false),
            ));
            clips.push((
                "Abstract Daddy Front Smother Death [aid 20044] (352..=381 @ 15fps)".to_string(),
                AnimationClip::new(352, 381, 15.0, false),
            ));
            clips.push((
                "Abstract Daddy Rear Smother Hold Loop [aid 20047] (397..=420 @ 30fps)".to_string(),
                AnimationClip::new(397, 420, 30.0, true),
            ));
            clips.push((
                "Abstract Daddy Rear Grab Hit [aid 20046] (382..=396 @ 15fps)".to_string(),
                AnimationClip::new(382, 396, 15.0, false),
            ));
            clips.push((
                "Abstract Daddy Rear Breakout Release [aid 20049] (421..=435 @ 15fps)".to_string(),
                AnimationClip::new(421, 435, 15.0, false),
            ));
            clips.push((
                "Abstract Daddy Rear Smother Death [aid 20048] (436..=465 @ 15fps)".to_string(),
                AnimationClip::new(436, 465, 15.0, false),
            ));
        }
        _ => {}
    }

    // 2. Uniform 25-frame window slices covering ALL frames of this file
    let total = source.total_frames();
    let window_step = 25;
    let mut s = 0;
    while s < total {
        let e = (s + window_step - 1).min(total - 1);
        clips.push((
            format!("Timeline Window [{}..={}]", s, e),
            AnimationClip::new(s, e, 15.0, true),
        ));
        s += window_step;
    }

    clips
}
