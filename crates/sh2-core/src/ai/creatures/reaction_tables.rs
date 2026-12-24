//! Authentic PS2/PC enemy hit-reaction, knockdown, floor-writhe, downed-hit/stomp-receive,
//! recovery, and death skeletal animation tables (`SH2-216`).
//!
//! # Ground Truth Reference
//! - `SLUS_202.28` `Enemy/en_common.c`:
//!   - `enGetDamageMotion` (`0x00145c40`): Maps `(attack_id, relative_hit_angle)` to reaction slot `0x05..=0x13`.
//!   - `enGetDownMotion` (`0x00145f00`): Maps `(attack_id, relative_hit_angle)` to knockdown slot `0x0e..=0x15`.
//!   - `enGetLieDirection` (`0x00146160`): Returns `1` (face-up) for slot `0x0f`, `0` (face-down) for `0x0e, 0x10..=0x15`.
//! - `SLUS_202.28` slot-to-clip tables (verified against `sh2pc.exe`):
//!   - `EnSCUAnime` (`0x002aaba0`) / `scu_anim` (`0x0038c8d0`, PC `0x2b1d98`)
//!   - `EnMKNAnime` (`0x002aa400`) / `mkn_anim` (`0x0038ae70`, PC `0x2b1fc0`)
//!   - `EnNSEAnime` (`0x002aa610`) / `nse_anim` (`0x003965b0`, PC `0x2b2418`)
//!   - `EnPAPAnime` (`0x002aa7b0`) / `pap_anim` (`0x0038b080`, PC `0x2b26f8`)
//!   - `EnIKEAnime` (`0x002aa2a0`) / `ike_anim` (`0x0038aac0`, PC `0x2b2568`)
//!   - `EnARMAnime` (`0x0034e9d0`) / `arm_anim` (`0x00399080`, PC `0x2b29d8`)
//!   - `EnBOSAnime` (`0x002a9a60`) / `bos_anim` (`0x00396d20`, PC `0x2b2a90`)
//!   - `EnREDAnime` (`0x002aa9a0`) / `red_anim` (`0x0038c5f0`, PC `0x2b21f8`)
//!   - `oni_anim` (`0x00396ea0`, PC `0x2b22e0`, 100% byte-identical)
//!   - `edb_anim` (`0x00395b30`), `tyu_anim` (`0x00396cf0`)
//!
//! # Prototype vs. Retail PC (`sh2pc.exe`) Drift Notes
//! - `scu_anim[32..=33]` (`5032`/`5033`), `mkn_anim[33..=34]` (`5133`/`5134`), and
//!   `nse_anim[25..=26]` (`5525`/`5526`) are 1-frame static downed/dead poses whose speed changed
//!   from `2048` in `SLUS_202.28` to `0` in `sh2pc.exe` (both sample the exact same single frame).
//! - Retail PC Born From a Wish inserts 6 player attack IDs (`25..=30`), shifting finish/kick/stomp
//!   attack IDs by `+6` (`31..=40` in `sh2pc.exe` vs `0x19..=0x22` in `SLUS_202.28`).

use std::f32::consts::FRAC_PI_2;

use super::EnemySpecies;
use crate::animation::AnimationClip;

/// High-level enemy reaction phase driven by `receive_hit` / `en*CtrlDamage` / `en*CtrlDown` / `enDyingExec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyReactionKind {
    /// Standing hit flinch / stagger (`en*CtrlDamage` `enGetDamageMotion` `0x00145c40`).
    Flinch,
    /// Knockdown collapse fall (`en*CtrlDamage` `enGetDownMotion` `0x00145f00`).
    KnockdownFall,
    /// Looping downed floor-writhe (`en*CtrlDown` slots `0x18 + lie_dir`).
    FloorWrithe,
    /// Hit / stomp received while already downed (`en*CtrlDown` slots `0x1a + lie_dir`).
    DownedHit,
    /// Getting back up from floor (`en*CtrlDown` slots `0x16 + lie_dir`).
    Recovery,
    /// Final death / motionless corpse pose (`enDyingExec` `0x00144800` / `en*CtrlDead`).
    Death,
}

/// Normalizes a retail PC `sh2_attack_list` ID (`1..=40`) back to its `SLUS_202.28` prototype
/// attack ID for `enGetDamageMotion` (`0x00145c40`) / `enGetDownMotion` (`0x00145f00`).
///
/// Retail PC inserts Maria's 6 Born From a Wish weapon attacks (`25..=30`):
/// - `25`/`26` (Maria Revolver) -> `0x01` (Handgun)
/// - `28`/`29` (Maria Cleaver light/combo) -> `0x0c` (Plank light)
/// - `30` (Maria Cleaver heavy) -> `0x0e` (Plank heavy)
/// - `31..=40` (Kick/Stomp finish) -> `0x18` (`24` kick/finish reaction)
#[must_use]
pub const fn normalize_attack_id_for_reaction(retail_attack_id: u32) -> u8 {
    match retail_attack_id {
        1..=24 => retail_attack_id as u8,
        25 | 26 => 0x01, // Maria Revolver -> Handgun reaction
        27 => 0x01,
        28 | 29 => 0x0c, // Maria Cleaver light/combo -> Plank light swing reaction
        30 => 0x0e,      // Maria Cleaver heavy -> Plank heavy overhead reaction
        31..=40 => 0x18, // Kick / Stomp finish -> 0x18
        _ => 0x01,
    }
}

/// Computes relative hit yaw angle in `[-PI, PI]` from an incoming XZ attack direction vector
/// and the enemy's facing yaw (`shAtanV(dir) - enemy.yaw` in `enGetDamageMotion` `0x00145c40`).
#[must_use]
pub fn relative_hit_angle_rad(attack_dir_xz: [f32; 2], enemy_yaw: f32) -> f32 {
    let dir_yaw = attack_dir_xz[0].atan2(attack_dir_xz[1]);
    let mut diff = dir_yaw - enemy_yaw;
    while diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    }
    while diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    diff
}

/// Exact `SLUS_202.28` `enGetDamageMotion` (`0x00145c40`) slot selector (`0x05..=0x13`).
///
/// Maps `(retail_attack_id, relative_hit_angle_rad)` to the exact `En{SCU,MKN,NSE,PAP}Anime` slot.
#[must_use]
pub fn en_get_damage_motion_slot(retail_attack_id: u32, rel_angle_rad: f32) -> u8 {
    let atk = normalize_attack_id_for_reaction(retail_attack_id);
    match atk {
        0x18 => 0x0d,
        0x15 | 0x16 => 0x13, // Great Knife overhead -> heavy knockdown-level flinch
        0x13 | 0x14 => {
            if rel_angle_rad < 0.0 {
                0x11
            } else {
                0x12
            }
        }
        0x12 => {
            if rel_angle_rad.abs() <= FRAC_PI_2 {
                0x0c
            } else {
                0x0b
            }
        }
        0x0e | 0x11 => 0x0a, // Plank heavy / Pipe overhead
        0x0c | 0x0d | 0x0f | 0x10 | 0x17 => {
            if rel_angle_rad < 0.0 {
                0x08
            } else {
                0x09
            }
        }
        0x04 | 0x06 => {
            // Shotgun / Hunting Rifle
            if rel_angle_rad.abs() <= FRAC_PI_2 {
                0x07
            } else {
                0x06
            }
        }
        0x01 | 0x02 => 0x05, // Handgun
        _ => 0x05,
    }
}

/// Exact `SLUS_202.28` `enGetDownMotion` (`0x00145f00`) slot selector (`0x0e..=0x15`).
#[must_use]
pub fn en_get_down_motion_slot(retail_attack_id: u32, rel_angle_rad: f32) -> u8 {
    let atk = normalize_attack_id_for_reaction(retail_attack_id);
    match atk {
        0x12 | 0x18 => {
            if rel_angle_rad.abs() <= FRAC_PI_2 {
                0x15
            } else {
                0x14
            }
        }
        0x0e | 0x11 | 0x15 | 0x16 => 0x13,
        0x0c | 0x0d | 0x0f | 0x10 | 0x13 | 0x14 | 0x17 => {
            if rel_angle_rad < 0.0 {
                0x11
            } else {
                0x12
            }
        }
        0x04 | 0x06 => {
            if rel_angle_rad.abs() <= FRAC_PI_2 {
                0x10
            } else {
                0x0f
            }
        }
        0x01 | 0x02 => 0x0e,
        _ => 0x0e,
    }
}

/// Exact `SLUS_202.28` `enGetLieDirection` (`0x00146160`): returns `1` (face-up) for knockdown
/// slot `0x0f`, and `0` (face-down) for all other knockdown slots (`0x0e, 0x10..=0x15`).
#[must_use]
pub const fn en_get_lie_direction(down_slot: u8) -> u8 {
    if down_slot == 0x0f {
        1
    } else {
        0
    }
}

/// Looks up a Lying Figure (`scu`) clip by `EnSCUAnime` (`0x002aaba0`) slot (`scu_anim` `0x0038c8d0`).
#[must_use]
pub const fn scu_clip_for_slot(slot: u8) -> AnimationClip {
    match slot {
        0x05 | 0x0d => AnimationClip::from_ps2_speed(101, 120, 2048, false), // 5007
        0x06 => AnimationClip::from_ps2_speed(121, 153, 2048, false),        // 5008
        0x07 => AnimationClip::from_ps2_speed(154, 183, 2048, false),        // 5009
        0x08 => AnimationClip::from_ps2_speed(184, 203, 2048, false),        // 5010
        0x09 => AnimationClip::from_ps2_speed(204, 224, 2048, false),        // 5011
        0x0a => AnimationClip::from_ps2_speed(225, 243, 2048, false),        // 5012
        0x0b => AnimationClip::from_ps2_speed(244, 277, 2048, false),        // 5013
        0x0c => AnimationClip::from_ps2_speed(278, 314, 2048, false),        // 5014
        0x0e => AnimationClip::from_ps2_speed(315, 337, 2048, false),        // 5015
        0x0f => AnimationClip::from_ps2_speed(338, 352, 2048, false),        // 5016
        0x10 => AnimationClip::from_ps2_speed(353, 368, 2048, false),        // 5017
        0x11 => AnimationClip::from_ps2_speed(369, 397, 2048, false),        // 5018
        0x12 => AnimationClip::from_ps2_speed(398, 426, 2048, false),        // 5019
        0x13 => AnimationClip::from_ps2_speed(427, 441, 1700, false),        // 5020
        0x14 => AnimationClip::from_ps2_speed(442, 470, 2048, false),        // 5021
        0x15 => AnimationClip::from_ps2_speed(471, 500, 2048, false),        // 5022
        0x16 => AnimationClip::from_ps2_speed(537, 583, 2048, false), // 5024 (getup face-down)
        0x17 => AnimationClip::from_ps2_speed(501, 536, 2048, false), // 5023 (getup face-up)
        0x18 => AnimationClip::from_ps2_speed(675, 689, 2048, true),  // 5028 (writhe face-down)
        0x19 => AnimationClip::from_ps2_speed(660, 674, 2048, true),  // 5027 (writhe face-up)
        0x1a => AnimationClip::from_ps2_speed(367, 367, 2048, false), // 5033 (dead/downed face-down)
        0x1b => AnimationClip::from_ps2_speed(351, 351, 2048, false), // 5032 (dead/downed face-up)
        _ => AnimationClip::from_ps2_speed(101, 120, 2048, false),
    }
}

/// Looks up a Mannequin (`mkn`) clip by `EnMKNAnime` (`0x002aa400`) slot (`mkn_anim` `0x0038ae70`).
#[must_use]
pub const fn mkn_clip_for_slot(slot: u8) -> AnimationClip {
    match slot {
        0x05 | 0x0d => AnimationClip::from_ps2_speed(125, 142, 2048, false), // 5105
        0x06 => AnimationClip::from_ps2_speed(143, 167, 2048, false),        // 5106
        0x07 => AnimationClip::from_ps2_speed(168, 192, 2048, false),        // 5107
        0x08 => AnimationClip::from_ps2_speed(193, 212, 2048, false),        // 5108
        0x09 => AnimationClip::from_ps2_speed(213, 232, 2048, false),        // 5109
        0x0a => AnimationClip::from_ps2_speed(233, 259, 2048, false),        // 5110
        0x0b => AnimationClip::from_ps2_speed(260, 291, 2048, false),        // 5111
        0x0c => AnimationClip::from_ps2_speed(292, 323, 2048, false),        // 5112
        0x0e => AnimationClip::from_ps2_speed(324, 339, 1500, false),        // 5113
        0x0f => AnimationClip::from_ps2_speed(340, 356, 1500, false),        // 5114
        0x10 => AnimationClip::from_ps2_speed(357, 372, 1500, false),        // 5115
        0x11 => AnimationClip::from_ps2_speed(373, 402, 1800, false),        // 5116
        0x12 => AnimationClip::from_ps2_speed(403, 432, 1800, false),        // 5117
        0x13 => AnimationClip::from_ps2_speed(433, 442, 1600, false),        // 5118
        0x14 => AnimationClip::from_ps2_speed(443, 454, 2048, false),        // 5119
        0x15 => AnimationClip::from_ps2_speed(455, 470, 2048, false),        // 5120
        0x16 => AnimationClip::from_ps2_speed(515, 564, 2048, false), // 5122 (getup face-down)
        0x17 => AnimationClip::from_ps2_speed(471, 514, 2048, false), // 5121 (getup face-up)
        0x18 => AnimationClip::from_ps2_speed(662, 677, 2048, true),  // 5126 (writhe face-down)
        0x19 => AnimationClip::from_ps2_speed(646, 661, 2048, true),  // 5125 (writhe face-up)
        0x1a => AnimationClip::from_ps2_speed(371, 371, 2048, false), // 5134 (dead/downed face-down)
        0x1b => AnimationClip::from_ps2_speed(355, 355, 2048, false), // 5133 (dead/downed face-up)
        // `enMKNCtrlWaitFall` (`0x00154010`) & `enMKNCtrlWaitJump` (`0x00154590`):
        // `EnMKNAnime[0x1c..=0x1d]` (`SLUS_202.28` `0x002aa470..0x002aa477`, `sh2pc.exe` `0x006b211c..0x006b2133`).
        0x1c => AnimationClip::from_ps2_speed(694, 708, 2048, false), // 5129 (airborne fall/jump)
        0x1d => AnimationClip::from_ps2_speed(709, 715, 2048, false), // 5130 (floor landing impact)
        // `enMKNInitData` `case 0xd` / `case 0xe` (`SLUS_202.28` `0x00153410`, `en_mkn.c:143-154`):
        // `EnMKNAnime[0x1e..=0x1f]` (`SLUS_202.28` `0x002aa478..0x002aa47f`, `sh2pc.exe` `0x00890500`)
        // -> `mkn_anim[31..=32]` (`SLUS_202.28` `0x0038afe4..0x0038affb`, `sh2pc.exe` `0x006b2134..0x006b214b`),
        // verified in retail `data/chr/mkn/mkn.anm` (724 frames).
        0x1e => AnimationClip::from_ps2_speed(716, 717, 2048, false), // 5131 (dead corpse pose 1, status 13)
        0x1f => AnimationClip::from_ps2_speed(718, 719, 2048, false), // 5132 (dead corpse pose 2, status 14)
        _ => AnimationClip::from_ps2_speed(125, 142, 2048, false),
    }
}

/// Looks up a Bubble Head Nurse (`nse`) clip by `EnNSEAnime` (`0x002aa610`) slot (`nse_anim` `0x003965b0`).
#[must_use]
pub const fn nse_clip_for_slot(slot: u8) -> AnimationClip {
    match slot {
        0x05 | 0x0d => AnimationClip::from_ps2_speed(117, 135, 2048, false), // 5505
        0x06 => AnimationClip::from_ps2_speed(136, 168, 2048, false),        // 5506
        0x07 => AnimationClip::from_ps2_speed(169, 204, 2048, false),        // 5507
        0x08 => AnimationClip::from_ps2_speed(205, 228, 2048, false),        // 5508
        0x09 => AnimationClip::from_ps2_speed(229, 252, 2048, false),        // 5509
        0x0a => AnimationClip::from_ps2_speed(253, 277, 2048, false),        // 5510
        0x0b => AnimationClip::from_ps2_speed(278, 310, 2048, false),        // 5511
        0x0c => AnimationClip::from_ps2_speed(311, 346, 2048, false),        // 5512
        0x0e => AnimationClip::from_ps2_speed(347, 367, 2048, false),        // 5513
        0x0f => AnimationClip::from_ps2_speed(368, 396, 2048, false),        // 5514
        0x10 => AnimationClip::from_ps2_speed(397, 419, 2048, false),        // 5515
        0x11 => AnimationClip::from_ps2_speed(420, 450, 2048, false),        // 5516
        0x12 => AnimationClip::from_ps2_speed(451, 481, 2048, false),        // 5517
        0x13 => AnimationClip::from_ps2_speed(482, 498, 2048, false),        // 5518
        0x14 => AnimationClip::from_ps2_speed(499, 528, 2048, false),        // 5519
        0x15 => AnimationClip::from_ps2_speed(529, 557, 2048, false),        // 5520
        0x16 => AnimationClip::from_ps2_speed(593, 631, 2048, false), // 5522 (getup face-down)
        0x17 => AnimationClip::from_ps2_speed(558, 592, 2048, false), // 5521 (getup face-up)
        0x18 => AnimationClip::from_ps2_speed(643, 657, 2048, true),  // 5524 (writhe face-down)
        0x19 => AnimationClip::from_ps2_speed(632, 642, 2048, true),  // 5523 (writhe face-up)
        0x1a => AnimationClip::from_ps2_speed(418, 418, 2048, false), // 5526 (dead/downed face-down)
        0x1b => AnimationClip::from_ps2_speed(395, 395, 2048, false), // 5525 (dead/downed face-up)
        _ => AnimationClip::from_ps2_speed(117, 135, 2048, false),
    }
}

/// Looks up an Abstract Daddy (`pap`) clip by `EnPAPAnime` (`0x002aa7b0`) slot (`pap_anim` `0x0038b080`).
#[must_use]
pub const fn pap_clip_for_slot(slot: u8) -> AnimationClip {
    match slot {
        0x05 => AnimationClip::from_ps2_speed(114, 126, 2048, false), // 5706
        0x06 => AnimationClip::from_ps2_speed(127, 155, 2048, false), // 5707
        0x07 => AnimationClip::from_ps2_speed(156, 184, 2048, false), // 5708
        0x08 | 0x0d => AnimationClip::from_ps2_speed(185, 202, 2048, false), // 5709
        0x09 => AnimationClip::from_ps2_speed(203, 220, 2048, false), // 5710
        0x0a => AnimationClip::from_ps2_speed(221, 235, 2048, false), // 5711
        0x0b => AnimationClip::from_ps2_speed(236, 264, 2048, false), // 5712
        0x0c => AnimationClip::from_ps2_speed(265, 293, 2048, false), // 5713
        0x0e => AnimationClip::from_ps2_speed(294, 325, 2048, false), // 5714
        0x0f => AnimationClip::from_ps2_speed(326, 343, 2048, false), // 5715
        0x10 => AnimationClip::from_ps2_speed(344, 364, 2048, false), // 5716
        0x11 => AnimationClip::from_ps2_speed(365, 396, 2048, false), // 5717
        0x12 => AnimationClip::from_ps2_speed(397, 428, 2048, false), // 5718
        0x13 => AnimationClip::from_ps2_speed(429, 465, 2048, false), // 5719
        0x14 => AnimationClip::from_ps2_speed(466, 494, 2048, false), // 5720
        0x15 => AnimationClip::from_ps2_speed(495, 521, 2048, false), // 5721
        0x16 | 0x17 => AnimationClip::from_ps2_speed(522, 554, 2048, false), // 5722 (getup)
        0x18 | 0x19 => AnimationClip::from_ps2_speed(555, 572, 2048, true), // 5723 (writhe)
        0x1a | 0x1b => AnimationClip::from_ps2_speed(604, 621, 2048, false), // 5725 (death)
        _ => AnimationClip::from_ps2_speed(114, 126, 2048, false),
    }
}

/// Resolves the exact `SLUS_202.28` / `sh2pc.exe` hit-reaction, knockdown, floor-writhe,
/// downed-hit, recovery, or death clip for any [`EnemySpecies`].
///
/// Returns `(clip, updated_lie_dir)`.
#[must_use]
pub fn resolve_enemy_reaction_clip(
    species: EnemySpecies,
    kind: EnemyReactionKind,
    retail_attack_id: u32,
    rel_angle_rad: f32,
    current_lie_dir: u8,
) -> (AnimationClip, u8) {
    let lie = current_lie_dir & 1;
    match species {
        EnemySpecies::LyingFigure => {
            let (slot, next_lie) = match kind {
                EnemyReactionKind::Flinch => (
                    en_get_damage_motion_slot(retail_attack_id, rel_angle_rad),
                    lie,
                ),
                EnemyReactionKind::KnockdownFall => {
                    let s = en_get_down_motion_slot(retail_attack_id, rel_angle_rad);
                    (s, en_get_lie_direction(s))
                }
                EnemyReactionKind::FloorWrithe => (0x18 + lie, lie),
                EnemyReactionKind::DownedHit | EnemyReactionKind::Death => (0x1a + lie, lie),
                EnemyReactionKind::Recovery => (0x16 + lie, lie),
            };
            (scu_clip_for_slot(slot), next_lie)
        }
        EnemySpecies::Mannequin => {
            let (slot, next_lie) = match kind {
                EnemyReactionKind::Flinch => (
                    en_get_damage_motion_slot(retail_attack_id, rel_angle_rad),
                    lie,
                ),
                EnemyReactionKind::KnockdownFall => {
                    let s = en_get_down_motion_slot(retail_attack_id, rel_angle_rad);
                    (s, en_get_lie_direction(s))
                }
                EnemyReactionKind::FloorWrithe => (0x18 + lie, lie),
                EnemyReactionKind::DownedHit | EnemyReactionKind::Death => (0x1a + lie, lie),
                EnemyReactionKind::Recovery => (0x16 + lie, lie),
            };
            (mkn_clip_for_slot(slot), next_lie)
        }
        EnemySpecies::Nurse => {
            let (slot, next_lie) = match kind {
                EnemyReactionKind::Flinch => (
                    en_get_damage_motion_slot(retail_attack_id, rel_angle_rad),
                    lie,
                ),
                EnemyReactionKind::KnockdownFall => {
                    let s = en_get_down_motion_slot(retail_attack_id, rel_angle_rad);
                    (s, en_get_lie_direction(s))
                }
                EnemyReactionKind::FloorWrithe => (0x18 + lie, lie),
                EnemyReactionKind::DownedHit | EnemyReactionKind::Death => (0x1a + lie, lie),
                EnemyReactionKind::Recovery => (0x16 + lie, lie),
            };
            (nse_clip_for_slot(slot), next_lie)
        }
        EnemySpecies::AbstractDaddy => {
            let (slot, next_lie) = match kind {
                EnemyReactionKind::Flinch => (
                    en_get_damage_motion_slot(retail_attack_id, rel_angle_rad),
                    lie,
                ),
                EnemyReactionKind::KnockdownFall => {
                    let s = en_get_down_motion_slot(retail_attack_id, rel_angle_rad);
                    (s, en_get_lie_direction(s))
                }
                EnemyReactionKind::FloorWrithe => (0x19, lie),
                EnemyReactionKind::DownedHit | EnemyReactionKind::Death => (0x1b, lie),
                EnemyReactionKind::Recovery => (0x17, lie),
            };
            (pap_clip_for_slot(slot), next_lie)
        }
        EnemySpecies::FleshLips => {
            // `enIKEGetDamageMotion` (`SLUS 0x00152de0` / `sh2pc 0x004b87f0`):
            // - Handgun (`1 | 2`): `5607..=5610` (`126..=201`, 19f each)
            // - Shotgun/Rifle (`4 | 6`): `5611..=5614` (`202..=333`, 33f each)
            // - Melee/Heavy (`0xc..=0x11 | 0x15 | 0x16 | 0x3e`): `5615..=5618` (`334..=465`, 33f each)
            // - Death (`slot 0x14`, `5620`): `494..=516`
            let clip = match kind {
                EnemyReactionKind::Flinch => {
                    let atk = normalize_attack_id_for_reaction(retail_attack_id);
                    let front_off: u32 = if rel_angle_rad.abs() <= std::f32::consts::FRAC_PI_2 {
                        0
                    } else {
                        1
                    };
                    if matches!(atk, 0x0c..=0x11 | 0x15 | 0x16 | 0x3e) {
                        let start = 334 + front_off * 33;
                        AnimationClip::from_ps2_speed(start, start + 32, 2048, false)
                    } else if matches!(atk, 0x04 | 0x06) {
                        let start = 202 + front_off * 33;
                        AnimationClip::from_ps2_speed(start, start + 32, 2048, false)
                    } else {
                        let start = 126 + front_off * 19;
                        AnimationClip::from_ps2_speed(start, start + 18, 2048, false)
                    }
                }
                EnemyReactionKind::KnockdownFall
                | EnemyReactionKind::FloorWrithe
                | EnemyReactionKind::DownedHit
                | EnemyReactionKind::Death => AnimationClip::from_ps2_speed(494, 516, 2048, false),
                EnemyReactionKind::Recovery => AnimationClip::from_ps2_speed(0, 22, 2048, true),
            };
            (clip, lie)
        }
        EnemySpecies::Mandarin => {
            // `EnARMAnime` (`0x0034e9d0`) / `arm_anim` (`0x00399080`, 0 diffs in sh2pc):
            // slot 0x06/0x07 (`5256`/`5257`: 117..=132 / 133..=148) light flinch,
            // slot 0x08/0x09 (`5258`/`5259`: 149..=179 / 180..=210) heavy flinch,
            // slot 0x0c (`5262`: 273..=338) death drop.
            let clip = match kind {
                EnemyReactionKind::Flinch => {
                    if rel_angle_rad < 0.0 {
                        AnimationClip::from_ps2_speed(117, 132, 2048, false)
                    } else {
                        AnimationClip::from_ps2_speed(133, 148, 2048, false)
                    }
                }
                EnemyReactionKind::KnockdownFall
                | EnemyReactionKind::FloorWrithe
                | EnemyReactionKind::DownedHit
                | EnemyReactionKind::Death => AnimationClip::from_ps2_speed(273, 338, 2048, false),
                EnemyReactionKind::Recovery => AnimationClip::from_ps2_speed(0, 48, 2048, true),
            };
            (clip, lie)
        }
        EnemySpecies::MaryBoss => {
            // `EnBOSAnime` (`SLUS 0x002a9a60` / `sh2pc 0x00890028`) & `bos_anim` (`0x00396d20`):
            // - slot 8 (`5807`: `146..=172`): Damage Flinch (`enBOSCheckDamage`) AND Phase 1 Death (`enBOSCtrlDead`)
            // - slot 9 (`5809`: `197..=227`): Phase 2 floor body
            // (Note: slot 6 `5806` is Attack Miss Recovery, slot 7 `5808` is Tentacle Whip Attack!)
            let clip = match kind {
                EnemyReactionKind::Flinch
                | EnemyReactionKind::KnockdownFall
                | EnemyReactionKind::Death => AnimationClip::from_ps2_speed(146, 172, 2048, false),
                EnemyReactionKind::FloorWrithe | EnemyReactionKind::DownedHit => {
                    AnimationClip::from_ps2_speed(197, 227, 2048, true)
                }
                EnemyReactionKind::Recovery => AnimationClip::from_ps2_speed(0, 58, 2048, true),
            };
            (clip, lie)
        }
        EnemySpecies::PyramidHead => {
            // `EnREDAnime` (`0x002aa9a0`) / `red_anim` (`0x0038c5f0`):
            // Pyramid Head never flinches (`enREDSetDamage` `0x0015f480`); fallback to `STAND` (`5310`).
            let clip = AnimationClip::from_ps2_speed(306, 323, 2048, true);
            (clip, lie)
        }
        EnemySpecies::TwinPyramidHead => {
            // `enONIGetDamageMotion` (`SLUS 0x0022b170` / `sh2pc 0x004bbda0`) -> `EnONIAnime[7..=14]`:
            // - Shotgun/Rifle (`4 | 6`): back `5404` (`103..=127`), front `5405` (`128..=149`)
            // - Plank/Pipe heavy (`0x0e | 0x11`): `5406` (`150..=171`)
            // - Pipe stab (`0x12`): back `5407` (`172..=200`), front `5408` (`201..=222`)
            // - Great Knife horiz (`0x13 | 0x14`): left `5412` (`278..=306`), right `5413` (`307..=335`)
            // - Great Knife overhead (`0x15 | 0x16`): `5414` (`336..=357`)
            // - Dead (`slot 15`, `5415`): `358..=359`
            let clip = match kind {
                EnemyReactionKind::Flinch | EnemyReactionKind::KnockdownFall => {
                    let atk = normalize_attack_id_for_reaction(retail_attack_id);
                    let is_front = rel_angle_rad.abs() <= std::f32::consts::FRAC_PI_2;
                    match atk {
                        0x0e | 0x11 => AnimationClip::from_ps2_speed(150, 171, 2048, false),
                        0x12 => {
                            if is_front {
                                AnimationClip::from_ps2_speed(201, 222, 2048, false)
                            } else {
                                AnimationClip::from_ps2_speed(172, 200, 2048, false)
                            }
                        }
                        0x13 | 0x14 => {
                            if rel_angle_rad < 0.0 {
                                AnimationClip::from_ps2_speed(278, 306, 2048, false)
                            } else {
                                AnimationClip::from_ps2_speed(307, 335, 2048, false)
                            }
                        }
                        0x15 | 0x16 => AnimationClip::from_ps2_speed(336, 357, 2048, false),
                        _ => {
                            if is_front {
                                AnimationClip::from_ps2_speed(128, 149, 2048, false)
                            } else {
                                AnimationClip::from_ps2_speed(103, 127, 2048, false)
                            }
                        }
                    }
                }
                EnemyReactionKind::FloorWrithe
                | EnemyReactionKind::DownedHit
                | EnemyReactionKind::Death => AnimationClip::from_ps2_speed(358, 359, 2048, false),
                EnemyReactionKind::Recovery => AnimationClip::from_ps2_speed(0, 17, 2048, true),
            };
            (clip, lie)
        }
        EnemySpecies::Eddie => {
            // `enEDBGetDamageMotion` (`SLUS 0x0014cb10`) -> `EnEDBAnime[10..=21]` (`aid 5910..=5921`,
            // 12 clips × 15 frames `257..=436`, 30.0 fps):
            // - `1, 2, 4, 6` -> base 0 (`5910..=5913`)
            // - `0x0c..=0x11, 0x13..=0x17` -> base 4 (`5914..=5917`)
            // - `0x12, 0x18` -> base 8 (`5918..=5921`)
            // (NEVER `5909`, which is Revolver Reload!)
            let clip = match kind {
                EnemyReactionKind::Flinch
                | EnemyReactionKind::KnockdownFall
                | EnemyReactionKind::FloorWrithe
                | EnemyReactionKind::DownedHit
                | EnemyReactionKind::Death => {
                    let atk = normalize_attack_id_for_reaction(retail_attack_id);
                    let tier: u32 = match atk {
                        0x12 | 0x18 => 8,
                        0x0c..=0x11 | 0x13..=0x17 => 4,
                        _ => 0,
                    };
                    // Front (`|ang| <= 120°`) vs Back (`+1`), heavy/death uses `+2` offset.
                    let dir_off: u32 = if rel_angle_rad.abs() <= 2.094_395_2 {
                        0
                    } else {
                        1
                    };
                    let heavy_off: u32 = if matches!(kind, EnemyReactionKind::Death) {
                        2
                    } else {
                        0
                    };
                    let idx = (tier + dir_off + heavy_off).min(11);
                    let start = 257 + idx * 15;
                    AnimationClip::from_ps2_speed(start, start + 14, 2048, false)
                }
                EnemyReactionKind::Recovery => AnimationClip::from_ps2_speed(0, 9, 384, true),
            };
            (clip, lie)
        }
        EnemySpecies::Creeper | EnemySpecies::RoomInsect => {
            // `tyu_anim` (`0x00396cf0`): `5201` (`0..=1`) stopped/dead, `5202` (`0..=7`) scuttle.
            let clip = match kind {
                EnemyReactionKind::Flinch
                | EnemyReactionKind::KnockdownFall
                | EnemyReactionKind::FloorWrithe
                | EnemyReactionKind::DownedHit
                | EnemyReactionKind::Death => AnimationClip::from_ps2_speed(0, 1, 2048, false),
                EnemyReactionKind::Recovery => AnimationClip::from_ps2_speed(0, 7, 2048, true),
            };
            (clip, lie)
        }
    }
}
