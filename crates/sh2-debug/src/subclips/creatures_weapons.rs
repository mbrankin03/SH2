//! Creature, companion, weapon, and key-item sub-clip definitions (`SH2-57`).

use sh2_core::ai::creatures::anim::{
    AbstractDaddyAnimClips, CreeperAnimClips, FleshLipsAnimClips, LyingFigureAnimClips,
    MandarinAnimClips, MannequinAnimClips, MariaAnimClips, MaryBossAnimClips, NurseAnimClips,
    PyramidHeadAnimClips,
};
use sh2_core::animation::AnimationClip;

use super::ViewerSubClip;

// ============================================================================
// Creature & Companion Sub-Clips (SH2-57)
// ============================================================================

pub(super) const SCU_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("Stand Idle", LyingFigureAnimClips::STAND),
    ViewerSubClip::new("Walk", LyingFigureAnimClips::WALK),
    ViewerSubClip::new("Prone Crawl", LyingFigureAnimClips::PRONE_CRAWL),
    ViewerSubClip::new("Acid Spray Attack", LyingFigureAnimClips::ACID_SPRAY),
    ViewerSubClip::new("Flinch", LyingFigureAnimClips::FLINCH),
    ViewerSubClip::new("Knockdown / Writhing", LyingFigureAnimClips::KNOCKDOWN),
    ViewerSubClip::new("Recovery", LyingFigureAnimClips::RECOVERY),
];

pub(super) const MKN_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("Dormant Stay", MannequinAnimClips::STAY),
    ViewerSubClip::new("Walk", MannequinAnimClips::WALK),
    ViewerSubClip::new("Arm Swing Attack", MannequinAnimClips::ARM_SWING),
    ViewerSubClip::new("Kick Attack", MannequinAnimClips::KICK),
    ViewerSubClip::new("Flinch", MannequinAnimClips::FLINCH),
    ViewerSubClip::new("Knockdown", MannequinAnimClips::KNOCKDOWN),
    ViewerSubClip::new("Writhing Loop", MannequinAnimClips::WRITHING),
];

pub(super) const NSE_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("Stand Idle", NurseAnimClips::STAND),
    ViewerSubClip::new("Twitch Walk", NurseAnimClips::TWITCH_WALK),
    ViewerSubClip::new("Pipe Swing Attack", NurseAnimClips::PIPE_SWING),
    ViewerSubClip::new("Flinch", NurseAnimClips::FLINCH),
    ViewerSubClip::new("Knockdown", NurseAnimClips::KNOCKDOWN),
];

pub(super) const MAR_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("Stand Idle", MariaAnimClips::STAND),
    ViewerSubClip::new("Walk", MariaAnimClips::WALK),
    ViewerSubClip::new("Run", MariaAnimClips::RUN),
    ViewerSubClip::new("Cower / Panic", MariaAnimClips::COWER_PANIC),
    ViewerSubClip::new("Flinch / Downed", MariaAnimClips::FLINCH_DOWNED),
];

pub(super) const RED_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("5401: Stand Idle", PyramidHeadAnimClips::STAND),
    ViewerSubClip::new("5402: Walk", PyramidHeadAnimClips::WALK),
    ViewerSubClip::new(
        "5404: Overhead Great Knife",
        PyramidHeadAnimClips::KNIFE_SWING,
    ),
    ViewerSubClip::new("5406: One-Handed Grab", PyramidHeadAnimClips::CHOKE_HOLD),
];

pub(super) const PAP_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("5701: Stand Idle", AbstractDaddyAnimClips::STAND),
    ViewerSubClip::new("5702: Lumbering Walk", AbstractDaddyAnimClips::WALK),
    ViewerSubClip::new("5706: Lunge Grab", AbstractDaddyAnimClips::LUNGE_GRAB),
    ViewerSubClip::new("5712: Flinch", AbstractDaddyAnimClips::FLINCH),
    ViewerSubClip::new("5717: Knockdown", AbstractDaddyAnimClips::KNOCKDOWN),
    ViewerSubClip::new("5718: Death", AbstractDaddyAnimClips::DEATH),
];

pub(super) const IKE_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("4601: Hang Idle", FleshLipsAnimClips::HANG_IDLE),
    ViewerSubClip::new("4602: Glide Advance", FleshLipsAnimClips::GLIDE_ADVANCE),
    ViewerSubClip::new("4603: Grab Descend", FleshLipsAnimClips::GRAB_DESCEND),
    ViewerSubClip::new("4607: Kick Thrash", FleshLipsAnimClips::KICK_THRASH),
    ViewerSubClip::new("4613: Flinch", FleshLipsAnimClips::FLINCH),
    ViewerSubClip::new("4615: Fall Death", FleshLipsAnimClips::FALL_DEATH),
];

pub(super) const ARM_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("5601: Hang Idle", MandarinAnimClips::HANG_IDLE),
    ViewerSubClip::new("5602: Under-Grate Crawl", MandarinAnimClips::CRAWL),
    ViewerSubClip::new("5605: Tentacle Strike", MandarinAnimClips::TENTACLE_STRIKE),
    ViewerSubClip::new("5608: Flinch", MandarinAnimClips::FLINCH),
    ViewerSubClip::new("5610: Drop Fall", MandarinAnimClips::KNOCKDOWN),
];

pub(super) const TYU_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("5201: Scuttle", CreeperAnimClips::SCUTTLE),
    ViewerSubClip::new("5203: Bite", CreeperAnimClips::BITE),
];

pub(super) const BOS_SUBCLIPS: &[ViewerSubClip] = &[
    ViewerSubClip::new("5801: Hover Idle", MaryBossAnimClips::HOVER_IDLE),
    ViewerSubClip::new("5802: Lunge Catch", MaryBossAnimClips::LUNGE_CATCH),
    ViewerSubClip::new("5803: Lift Carry", MaryBossAnimClips::LIFT_CARRY),
    ViewerSubClip::new("5804: Choke Hold", MaryBossAnimClips::CHOKE_HOLD),
    ViewerSubClip::new("5805: Release", MaryBossAnimClips::RELEASE),
    ViewerSubClip::new("5806: Flinch", MaryBossAnimClips::FLINCH),
    ViewerSubClip::new("5807: Stagger", MaryBossAnimClips::STAGGER),
    ViewerSubClip::new("5808: Death Fall", MaryBossAnimClips::DEATH_FALL),
    ViewerSubClip::new("5809: Floor Body", MaryBossAnimClips::FLOOR_BODY),
];

// ============================================================================
// Weapons & Key Items (`jms_weapon.anm` 8-weapon pose table & `p_i_letter.anm`)
// ============================================================================
// In `data/chr/wp/jms_weapon.anm` (8 frames total), each frame `0..=7` encodes
// the static 2-bone bind pose (`bone 0` = right-hand grip, `bone 1` = muzzle/tip)
// for one specific weapon ID. Playing across frames 0..=7 on a single weapon
// applies the other 7 weapons' tip positions to `bone 1`.

pub(super) const WP_HANDGUN_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 0: Handgun (M92F)",
    AnimationClip::new(0, 0, 30.0, true),
)];

pub(super) const WP_SHOTGUN_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 1: Shotgun",
    AnimationClip::new(1, 1, 30.0, true),
)];

pub(super) const WP_RIFLGUN_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 2: Hunting Rifle",
    AnimationClip::new(2, 2, 30.0, true),
)];

pub(super) const WP_SP_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 3: Hyper Spray Can",
    AnimationClip::new(3, 3, 30.0, true),
)];

pub(super) const WP_KAKUZAI_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 4: Wooden Plank",
    AnimationClip::new(4, 4, 30.0, true),
)];

pub(super) const WP_PIPE_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 5: Steel Pipe",
    AnimationClip::new(5, 5, 30.0, true),
)];

pub(super) const WP_NATA_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 6: Great Knife",
    AnimationClip::new(6, 6, 30.0, true),
)];

pub(super) const WP_CSAW_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Weapon Pose 7: Chainsaw",
    AnimationClip::new(7, 7, 30.0, true),
)];

pub(super) const I_LETTER_SUBCLIPS: &[ViewerSubClip] = &[ViewerSubClip::new(
    "Letter Unfold & Hold",
    AnimationClip::new(0, 72, 30.0, true),
)];
