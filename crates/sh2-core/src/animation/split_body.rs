//! 1:1 PS2 Upper-Body / Lower-Body Split Skeletal Animation masks and mode gating.
//!
//! # Ground Truth (`SLUS_202.28`)
//! - `Chacter/m3_sc.c` `shCharacterPlayingExecAnimeOne` (`0x0011e290`, lines 926–935):
//!   For James (`0x100` / `0x101`), the engine evaluates two animation channels onto the
//!   same 41-bone skeleton (`lll_jms.mdl`):
//!   1. Lower-body locomotion channel (`+0x280`): masks upper-body bones with
//!      `sh_PJMS_SetUntouchUpper` (`0x00103b90`), executes `shCharacterPlayingAnimeExecMain`,
//!      and clears the mask with `sh_PJMS_ResetUntouchUpper` (`0x00103c60`).
//!   2. Upper-body combat/action channel (`+0x1f0`): masks lower-body bones with
//!      `sh_PJMS_SetUntouchUnder` (`0x00103c10`), executes
//!      `shCharacterPlayingAnimeExecMain(ch + 0x1f0, 1)` (where `param_2 == 1` instructs
//!      `shCharacterAnimeReconstruct` `0x00100b10` to copy bone `1`'s pelvis translation
//!      onto bone `0` so upper-body rotation rides cleanly on lower-body walk/strafe bobbing),
//!      and clears the mask with `sh_PJMS_ResetUntouchUnder` (`0x00103cd0`).
//! - Bone indices are derived directly from the `0xf0`-byte per-bone struct stride and
//!   `0xe4` `untouch` field offset: `bone_idx = (offset - 0xe4) / 0xf0`.

use crate::combat::{CombatMode, WeaponGrip};

/// Total bone count of James Sunderland's skeleton (`lll_jms.mdl`).
pub const JAMES_SKELETON_BONE_COUNT: usize = 41;

/// Lower-body bone indices masked by `SLUS_202.28` `sh_PJMS_SetUntouchUnder` (`0x00103c10`,
/// `Chacter/m3_anime_subfunc.c:55-74`, 15 bones: pelvis root `1`, thighs `4..=5`, knees `6..=7`,
/// calves `13..=14`, mid/lower jacket flaps `16..=17, 23..=24`, ankles `25..=26`, toes `29..=30`).
pub const JAMES_LOWER_BODY_BONES: [usize; 15] =
    [1, 4, 5, 6, 7, 13, 14, 16, 17, 23, 24, 25, 26, 29, 30];

/// Upper-body bone indices masked by `SLUS_202.28` `sh_PJMS_SetUntouchUpper` (`0x00103b90`,
/// `Chacter/m3_anime_subfunc.c:20-50`, 26 bones: waist root `0`, spine/chest `2..=3`,
/// neck/shoulders/upper jacket `8..=12`, head/face `15, 20..=22`, arms/elbows/wrists/hands
/// `18..=19, 27..=28, 31..=40`, including right-hand weapon socket `35`).
pub const JAMES_UPPER_BODY_BONES: [usize; 26] = [
    0, 2, 3, 8, 9, 10, 11, 12, 15, 18, 19, 20, 21, 22, 27, 28, 31, 32, 33, 34, 35, 36, 37, 38, 39,
    40,
];

/// Returns `true` if `bone_idx` belongs to James's 15 lower-body bones driven by the locomotion
/// channel (`SLUS_202.28` `sh_PJMS_SetUntouchUnder` `0x00103c10`).
#[inline]
pub const fn is_james_lower_body_bone(bone_idx: usize) -> bool {
    matches!(
        bone_idx,
        1 | 4 | 5 | 6 | 7 | 13 | 14 | 16 | 17 | 23 | 24 | 25 | 26 | 29 | 30
    )
}

/// Returns `true` when James should evaluate a split-body pose — lower body driven by live
/// locomotion (`Idle`/`Walk`/`WalkBack`/`StrafeLeft`/`StrafeRight`/`Turn`) and upper body
/// driven by the weapon combat clip (`SLUS_202.28` `shCharacterPlayingExecAnimeOne` `0x0011e290`
/// + `Chacter/m3_play_common.c` `lower_hold` `0x0021dc00` / `lower_attack` `0x0021e7e0`).
///
/// Mirrors `!CombatController::locks_locomotion()` for active armed combat states:
/// - `Raise | Ready | Lower` with any equipped weapon (`weapon != WeaponGrip::None`): `true`.
/// - `Shot` with mobile firearms/spray (`Handgun | MariaRevolver | HyperSpray`): `true`.
/// - `Swing` with light mobile melee (`WoodenPlank | SteelPipe | MariaChineseCleaver`,
///   `!is_heavy`): `true`.
/// - `Free`, unarmed (`WeaponGrip::None`), full-body locked modes (`Stomp | Hurt | Held |
///   Dying | Dead | Reload | Rebound | Recover`), and stationary/heavy `Swing | Shot`
///   (`Shotgun | HuntingRifle | GreatKnife | Chainsaw` or heavy `WoodenPlank`/`SteelPipe`): `false`.
#[inline]
pub const fn combat_mode_uses_split_body(
    weapon: WeaponGrip,
    mode: CombatMode,
    is_heavy: bool,
) -> bool {
    if matches!(weapon, WeaponGrip::None) {
        return false;
    }
    match mode {
        CombatMode::Raise | CombatMode::Ready | CombatMode::Lower => true,
        CombatMode::Swing | CombatMode::Shot => {
            !matches!(
                weapon,
                WeaponGrip::Shotgun
                    | WeaponGrip::HuntingRifle
                    | WeaponGrip::GreatKnife
                    | WeaponGrip::Chainsaw
            ) && !(is_heavy && matches!(weapon, WeaponGrip::WoodenPlank | WeaponGrip::SteelPipe))
        }
        CombatMode::Free
        | CombatMode::Stomp
        | CombatMode::Hurt
        | CombatMode::Held
        | CombatMode::Dying
        | CombatMode::Dead
        | CombatMode::Reload
        | CombatMode::Rebound
        | CombatMode::Recover => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::CombatController;

    /// Exact struct byte offsets written by `sh_PJMS_SetUntouchUnder` (`0x00103c10`).
    const SLUS_UNTOUCH_UNDER_OFFSETS: [usize; 15] = [
        0x1d04, 0x1c14, 0x1944, 0x1854, 0x1764, 0x1674, 0x10d4, 0xfe4, 0xe04, 0xd14, 0x774, 0x684,
        0x594, 0x4a4, 0x1d4,
    ];

    /// Exact struct byte offsets written by `sh_PJMS_SetUntouchUpper` (`0x00103b90`).
    const SLUS_UNTOUCH_UPPER_OFFSETS: [usize; 26] = [
        0x2664, 0x2574, 0x2484, 0x2394, 0x22a4, 0x21b4, 0x20c4, 0x1fd4, 0x1ee4, 0x1df4, 0x1b24,
        0x1a34, 0x1584, 0x1494, 0x13a4, 0x12b4, 0x11c4, 0xef4, 0xc24, 0xb34, 0xa44, 0x954, 0x864,
        0x3b4, 0x2c4, 0xe4,
    ];

    #[test]
    fn test_slus_bone_masks_match_exact_untouch_offsets_and_partition_skeleton() {
        let mut derived_under: Vec<usize> = SLUS_UNTOUCH_UNDER_OFFSETS
            .iter()
            .map(|&ofs| {
                assert_eq!((ofs - 0xe4) % 0xf0, 0);
                (ofs - 0xe4) / 0xf0
            })
            .collect();
        derived_under.sort_unstable();
        assert_eq!(derived_under.as_slice(), &JAMES_LOWER_BODY_BONES);

        let mut derived_upper: Vec<usize> = SLUS_UNTOUCH_UPPER_OFFSETS
            .iter()
            .map(|&ofs| {
                assert_eq!((ofs - 0xe4) % 0xf0, 0);
                (ofs - 0xe4) / 0xf0
            })
            .collect();
        derived_upper.sort_unstable();
        assert_eq!(derived_upper.as_slice(), &JAMES_UPPER_BODY_BONES);

        // Disjoint and complete partition of all 41 bones in `lll_jms.mdl`
        let mut union = Vec::with_capacity(JAMES_SKELETON_BONE_COUNT);
        for &b in &JAMES_LOWER_BODY_BONES {
            assert!(is_james_lower_body_bone(b));
            assert!(!JAMES_UPPER_BODY_BONES.contains(&b));
            union.push(b);
        }
        for &b in &JAMES_UPPER_BODY_BONES {
            assert!(!is_james_lower_body_bone(b));
            union.push(b);
        }
        union.sort_unstable();
        let expected: Vec<usize> = (0..JAMES_SKELETON_BONE_COUNT).collect();
        assert_eq!(union, expected);
        assert!(!is_james_lower_body_bone(JAMES_SKELETON_BONE_COUNT));
    }

    #[test]
    fn test_combat_mode_uses_split_body_matches_ps2_locomotion_lock_rules() {
        let weapons = [
            WeaponGrip::None,
            WeaponGrip::Handgun,
            WeaponGrip::Shotgun,
            WeaponGrip::HuntingRifle,
            WeaponGrip::HyperSpray,
            WeaponGrip::WoodenPlank,
            WeaponGrip::SteelPipe,
            WeaponGrip::Chainsaw,
            WeaponGrip::GreatKnife,
            WeaponGrip::MariaRevolver,
            WeaponGrip::MariaChineseCleaver,
        ];
        let modes = [
            CombatMode::Free,
            CombatMode::Raise,
            CombatMode::Ready,
            CombatMode::Swing,
            CombatMode::Rebound,
            CombatMode::Recover,
            CombatMode::Lower,
            CombatMode::Shot,
            CombatMode::Reload,
            CombatMode::Stomp,
            CombatMode::Hurt,
            CombatMode::Held,
            CombatMode::Dying,
            CombatMode::Dead,
        ];

        for &weapon in &weapons {
            for &mode in &modes {
                for &is_heavy in &[false, true] {
                    let mut ctrl = CombatController::new(false, false);
                    ctrl.weapon = weapon;
                    ctrl.mode = mode;
                    ctrl.is_heavy_attack = is_heavy;
                    let expected = weapon != WeaponGrip::None
                        && mode != CombatMode::Free
                        && !ctrl.locks_locomotion();
                    assert_eq!(
                        combat_mode_uses_split_body(weapon, mode, is_heavy),
                        expected,
                        "mismatch for weapon={weapon:?} mode={mode:?} is_heavy={is_heavy}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_sim_core_enters_strafe_and_walk_clips_while_ready_held_in_ots() {
        use crate::animation::AnimationStateKind;
        use crate::modern_camera::GameplayCameraMode;
        use crate::scenario::ScenarioKind;
        use crate::SimulationCore;

        let cases = [
            ((-1.0, 0.0), AnimationStateKind::StrafeLeftWalk),
            ((1.0, 0.0), AnimationStateKind::StrafeRightWalk),
            ((0.0, 1.0), AnimationStateKind::Walk),
            ((0.0, -1.0), AnimationStateKind::Back),
        ];

        for ((mx, my), expected_anim) in cases {
            let mut sim = SimulationCore::new(ScenarioKind::default());
            sim.modern_camera.active_mode = GameplayCameraMode::OverTheShoulder;
            sim.animation_locked = false;
            sim.input
                .set_host_keyboard_state(mx, my, 0.0, 0.0, false, true);
            for _ in 0..10 {
                sim.tick();
            }
            assert_eq!(
                sim.animation.state(),
                expected_anim,
                "expected {expected_anim:?} while ready_held with move=({mx}, {my})"
            );
        }
    }
}
