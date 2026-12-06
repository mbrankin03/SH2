//! Pure 1:1 weapon asset lookup and combat animation state resolver (`PlayerCheckAnimeUpper`
//! `SLUS_202.28` `0x00109f90`, `WeaponFunction` `0x0011ffd0`).

use super::super::clip::{
    AnimationClip, AnimationStateKind, BlendMode, MODE4_POSE_BLEND_DURATION_SECS,
};
use super::super::tables::JamesBasicClips;
use super::clips::{
    ChainsawClips, GreatKnifeClips, HandgunClips, HuntingRifleClips, HyperSprayClips, ShotgunClips,
    SteelPipeClips, WoodenPlankClips,
};
use super::{
    PlayerCombatAnimCommand, WeaponAssetSpec, JAMES_WEAPON_ASSET_SPECS, MARIA_WEAPON_ASSET_SPECS,
    MODE6_WEAPON_BLEND_DURATION_SECS,
};
use crate::combat::{
    CombatMode, WeaponGrip, ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1,
    ATK_GREAT_KNIFE_OVERHEAD_2, ATK_GREAT_KNIFE_SWING_2, ATK_HANDGUN_STANDING, ATK_HYPER_SPRAY_2,
    ATK_MARIA_REVOLVER_1, ATK_PIPE_COMBO, ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING,
    ATK_PLANK_COMBO, ATK_PLANK_HEAVY,
};

/// Returns the [`WeaponAssetSpec`] for an equipped James weapon, or `None` for unarmed/Maria grips.
#[must_use]
pub const fn james_weapon_asset_spec(weapon: WeaponGrip) -> Option<&'static WeaponAssetSpec> {
    match weapon {
        WeaponGrip::Handgun => Some(&JAMES_WEAPON_ASSET_SPECS[0]),
        WeaponGrip::Shotgun => Some(&JAMES_WEAPON_ASSET_SPECS[1]),
        WeaponGrip::HuntingRifle => Some(&JAMES_WEAPON_ASSET_SPECS[2]),
        WeaponGrip::HyperSpray => Some(&JAMES_WEAPON_ASSET_SPECS[3]),
        WeaponGrip::WoodenPlank => Some(&JAMES_WEAPON_ASSET_SPECS[4]),
        WeaponGrip::SteelPipe => Some(&JAMES_WEAPON_ASSET_SPECS[5]),
        WeaponGrip::GreatKnife => Some(&JAMES_WEAPON_ASSET_SPECS[6]),
        WeaponGrip::Chainsaw => Some(&JAMES_WEAPON_ASSET_SPECS[7]),
        WeaponGrip::None | WeaponGrip::MariaRevolver | WeaponGrip::MariaChineseCleaver => None,
    }
}

/// Returns the retail gameplay James `.mdl` relative path for `stage_id` (`SH2-223`).
///
/// Matches `SLUS_202.28` `CharaDataLoadStage` (`0x00235fe0`, `Event/chara_data_load.c:203-210`)
/// and `sh2pc.exe` `FUN_00494ec0` (`0x00494ec0`) + `0x00491720`:
/// - Cutscene-only 71-bone `hhh_jms.mdl` is **never** loaded during gameplay (it lacks the
///   `pose_index 3..=13` weapon-grip hand submeshes used by `PlayerCheckModelParts` `0x001098d0`).
/// - In strict 1:1 Vanilla PS2 mode (`strict_vanilla == true`), stages whose `Stage_Data + 0x28`
///   equals `0` (`3, 4, 5, 13, 14, 16, 38, 53..=58` — outdoor / open-world stages) load 41-bone
///   `data/chr/jms/lll_jms.mdl` (`0x100`), while all indoor stages (`+0x28 == 1`) load 41-bone
///   `data/chr/jms/hll_jms.mdl` (`0x101`).
/// - When `strict_vanilla == false`, all gameplay stages use 41-bone `data/chr/jms/hll_jms.mdl`
///   (high-LOD head + full `PlayerCheckModelParts` weapon-grip hands).
#[must_use]
pub const fn stage_james_gameplay_model_path(stage_id: u16, strict_vanilla: bool) -> &'static str {
    if strict_vanilla
        && matches!(
            stage_id,
            3 | 4 | 5 | 13 | 14 | 16 | 38 | 53 | 54 | 55 | 56 | 57 | 58
        )
    {
        "data/chr/jms/lll_jms.mdl"
    } else {
        "data/chr/jms/hll_jms.mdl"
    }
}

/// Returns the [`WeaponAssetSpec`] for an equipped *Born from a Wish* Maria weapon, or `None`.
#[must_use]
pub const fn maria_weapon_asset_spec(weapon: WeaponGrip) -> Option<&'static WeaponAssetSpec> {
    match weapon {
        WeaponGrip::MariaRevolver => Some(&MARIA_WEAPON_ASSET_SPECS[0]),
        WeaponGrip::MariaChineseCleaver => Some(&MARIA_WEAPON_ASSET_SPECS[1]),
        _ => None,
    }
}

/// Returns the [`WeaponAssetSpec`] for any equipped player weapon (James or Maria).
#[must_use]
pub const fn player_weapon_asset_spec(weapon: WeaponGrip) -> Option<&'static WeaponAssetSpec> {
    if let Some(spec) = james_weapon_asset_spec(weapon) {
        Some(spec)
    } else {
        maria_weapon_asset_spec(weapon)
    }
}

/// Returns the canonical Maria `.anm` relative path for `weapon`
/// (`data/chr2/mar/xmar_wpnone.anm` when unarmed).
#[must_use]
pub const fn maria_weapon_anm_rel_path(weapon: WeaponGrip) -> &'static str {
    match maria_weapon_asset_spec(weapon) {
        Some(spec) => spec.james_anm_rel_path,
        None => "data/chr2/mar/xmar_wpnone.anm",
    }
}

/// Returns the canonical 1024-frame James `.anm` relative path for `weapon`
/// (`data/chr/jms/jms_wpnone.anm` when unarmed).
#[must_use]
pub const fn james_weapon_anm_rel_path(weapon: WeaponGrip) -> &'static str {
    match james_weapon_asset_spec(weapon) {
        Some(spec) => spec.james_anm_rel_path,
        None => "data/chr/jms/jms_wpnone.anm",
    }
}

/// Pure 1:1 resolver mapping `(weapon, mode, active_attack_id, is_heavy, shoulder_side)` to the
/// exact `SLUS_202.28` `PlayerCheckAnimeUpper` (`0x00109f90`) clip, blend mode, and `.anm` file.
///
/// Returns `None` when `mode == CombatMode::Free` (normal locomotion controls animation) or when
/// `weapon == WeaponGrip::None` in `Raise | Ready | Lower` (`PlayerCheckAttack` `SLUS_202.28`
/// `0x0021c920`, `Chacter/m3_play_common.c:393-401`: weapon ready requires `DAT_003c840c != '\0'`,
/// so unarmed ready must never lock `sim_core.animation_locked` onto `JamesBasicClips::IDLE`).
#[must_use]
pub fn resolve_player_combat_anim(
    weapon: WeaponGrip,
    mode: CombatMode,
    active_attack_id: Option<u32>,
    is_heavy: bool,
    shoulder_side: usize,
) -> Option<PlayerCombatAnimCommand> {
    let anm_rel_path = if matches!(mode, CombatMode::Dying | CombatMode::Dead) {
        crate::animation::JamesStageClips::DEATH_COLLAPSE_ANM_REL_PATH
    } else {
        james_weapon_anm_rel_path(weapon)
    };
    let left_side = (shoulder_side & 1) != 0;
    let mode4 = BlendMode::PoseCrossfade {
        duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
    };
    let mode6 = BlendMode::PoseCrossfade {
        duration_secs: MODE6_WEAPON_BLEND_DURATION_SECS,
    };

    let (state, clip, blend_mode) = match mode {
        CombatMode::Free => return None,
        CombatMode::Raise | CombatMode::Ready | CombatMode::Lower if weapon == WeaponGrip::None => {
            return None;
        }
        CombatMode::Raise => (
            AnimationStateKind::Aim,
            raise_clip_for(weapon, left_side),
            mode4,
        ),
        CombatMode::Ready => (
            AnimationStateKind::Aim,
            ready_hold_clip_for(weapon, left_side),
            mode4,
        ),
        CombatMode::Lower => (
            AnimationStateKind::Aim,
            lower_clip_for(weapon, left_side),
            mode6,
        ),
        CombatMode::Swing => (
            AnimationStateKind::Attack,
            melee_swing_clip_for(weapon, active_attack_id, is_heavy, left_side),
            BlendMode::Cut,
        ),
        CombatMode::Rebound => (
            AnimationStateKind::Attack,
            melee_rebound_clip_for(weapon, active_attack_id, is_heavy, shoulder_side),
            BlendMode::Cut,
        ),
        CombatMode::Recover => (
            AnimationStateKind::Attack,
            melee_recover_clip_for(weapon, left_side),
            mode4,
        ),
        CombatMode::Shot => (
            AnimationStateKind::Attack,
            shot_clip_for(weapon, active_attack_id),
            BlendMode::Cut,
        ),
        CombatMode::Reload => (
            AnimationStateKind::Attack,
            reload_clip_for(weapon),
            BlendMode::Cut,
        ),
        CombatMode::Stomp => {
            let clip = if is_heavy {
                JamesBasicClips::STOMP_DOWNED
            } else {
                JamesBasicClips::KICK_DOWNED
            };
            (AnimationStateKind::Attack, clip, mode4)
        }
        CombatMode::Hurt => (AnimationStateKind::Damage, JamesBasicClips::HURT, mode4),
        CombatMode::Held => (
            AnimationStateKind::Held,
            JamesBasicClips::STRUGGLE_TORSO,
            mode4,
        ),
        CombatMode::Dying | CombatMode::Dead => (
            AnimationStateKind::Fall,
            crate::animation::JamesStageClips::DEATH_COLLAPSE,
            mode4,
        ),
    };

    Some(PlayerCombatAnimCommand {
        state,
        clip,
        blend_mode,
        anm_rel_path,
    })
}

const fn raise_clip_for(weapon: WeaponGrip, left_side: bool) -> AnimationClip {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => HandgunClips::RAISE,
        WeaponGrip::Shotgun => ShotgunClips::RAISE,
        WeaponGrip::HuntingRifle => HuntingRifleClips::RAISE,
        WeaponGrip::HyperSpray => HyperSprayClips::RAISE,
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if left_side {
                WoodenPlankClips::RAISE_L
            } else {
                WoodenPlankClips::RAISE_R
            }
        }
        WeaponGrip::SteelPipe => {
            if left_side {
                SteelPipeClips::RAISE_L
            } else {
                SteelPipeClips::RAISE_R
            }
        }
        WeaponGrip::GreatKnife => {
            if left_side {
                GreatKnifeClips::RAISE_L
            } else {
                GreatKnifeClips::RAISE_R
            }
        }
        WeaponGrip::Chainsaw => {
            if left_side {
                ChainsawClips::RAISE_L
            } else {
                ChainsawClips::RAISE_R
            }
        }
        WeaponGrip::None => JamesBasicClips::IDLE,
    }
}

const fn ready_hold_clip_for(weapon: WeaponGrip, left_side: bool) -> AnimationClip {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => HandgunClips::READY_HOLD,
        WeaponGrip::Shotgun => ShotgunClips::READY_HOLD,
        WeaponGrip::HuntingRifle => HuntingRifleClips::READY_HOLD,
        WeaponGrip::HyperSpray => HyperSprayClips::READY_HOLD,
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if left_side {
                WoodenPlankClips::READY_HOLD_L
            } else {
                WoodenPlankClips::READY_HOLD_R
            }
        }
        WeaponGrip::SteelPipe => {
            if left_side {
                SteelPipeClips::READY_HOLD_L
            } else {
                SteelPipeClips::READY_HOLD_R
            }
        }
        WeaponGrip::GreatKnife => {
            if left_side {
                GreatKnifeClips::READY_HOLD_L
            } else {
                GreatKnifeClips::READY_HOLD_R
            }
        }
        WeaponGrip::Chainsaw => {
            if left_side {
                ChainsawClips::READY_HOLD_L
            } else {
                ChainsawClips::READY_HOLD_R
            }
        }
        WeaponGrip::None => JamesBasicClips::IDLE,
    }
}

const fn lower_clip_for(weapon: WeaponGrip, left_side: bool) -> AnimationClip {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => HandgunClips::LOWER,
        WeaponGrip::Shotgun => ShotgunClips::LOWER,
        WeaponGrip::HuntingRifle => HuntingRifleClips::LOWER,
        WeaponGrip::HyperSpray => HyperSprayClips::LOWER,
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if left_side {
                WoodenPlankClips::LOWER_L
            } else {
                WoodenPlankClips::LOWER_R
            }
        }
        WeaponGrip::SteelPipe => {
            if left_side {
                SteelPipeClips::LOWER_L
            } else {
                SteelPipeClips::LOWER_R
            }
        }
        WeaponGrip::GreatKnife => {
            if left_side {
                GreatKnifeClips::LOWER_L
            } else {
                GreatKnifeClips::LOWER_R
            }
        }
        WeaponGrip::Chainsaw => {
            if left_side {
                ChainsawClips::LOWER_L
            } else {
                ChainsawClips::LOWER_R
            }
        }
        WeaponGrip::None => JamesBasicClips::IDLE,
    }
}

const fn melee_swing_clip_for(
    weapon: WeaponGrip,
    active_attack_id: Option<u32>,
    is_heavy: bool,
    left_side: bool,
) -> AnimationClip {
    match weapon {
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if is_heavy || matches!(active_attack_id, Some(id) if id == ATK_PLANK_HEAVY.id) {
                if left_side {
                    WoodenPlankClips::HEAVY_SMASH_L
                } else {
                    WoodenPlankClips::HEAVY_SMASH_R
                }
            } else if matches!(active_attack_id, Some(id) if id == ATK_PLANK_COMBO.id) {
                if left_side {
                    WoodenPlankClips::COMBO_SWING_L
                } else {
                    WoodenPlankClips::COMBO_SWING_R
                }
            } else if left_side {
                WoodenPlankClips::LIGHT_SWING_L
            } else {
                WoodenPlankClips::LIGHT_SWING_R
            }
        }
        WeaponGrip::SteelPipe => {
            if is_heavy || matches!(active_attack_id, Some(id) if id == ATK_PIPE_OVERHEAD.id) {
                if left_side {
                    SteelPipeClips::OVERHEAD_L
                } else {
                    SteelPipeClips::OVERHEAD_R
                }
            } else if matches!(active_attack_id, Some(id) if id == ATK_PIPE_LUNGE.id) {
                if left_side {
                    SteelPipeClips::LUNGE_L
                } else {
                    SteelPipeClips::LUNGE_R
                }
            } else if matches!(active_attack_id, Some(id) if id == ATK_PIPE_COMBO.id) {
                if left_side {
                    SteelPipeClips::COMBO_L
                } else {
                    SteelPipeClips::COMBO_R
                }
            } else if matches!(active_attack_id, Some(id) if id == ATK_PIPE_SWING.id) {
                if left_side {
                    SteelPipeClips::SWING_L
                } else {
                    SteelPipeClips::SWING_R
                }
            } else if left_side {
                SteelPipeClips::LUNGE_L
            } else {
                SteelPipeClips::LUNGE_R
            }
        }
        WeaponGrip::GreatKnife => {
            if is_heavy
                || matches!(
                    active_attack_id,
                    Some(id) if id == ATK_GREAT_KNIFE_OVERHEAD_1.id || id == ATK_GREAT_KNIFE_OVERHEAD_2.id
                )
            {
                if left_side
                    || matches!(active_attack_id, Some(id) if id == ATK_GREAT_KNIFE_OVERHEAD_2.id)
                {
                    GreatKnifeClips::OVERHEAD_L
                } else {
                    GreatKnifeClips::OVERHEAD_R
                }
            } else if left_side
                || matches!(active_attack_id, Some(id) if id == ATK_GREAT_KNIFE_SWING_2.id)
            {
                GreatKnifeClips::SWING_L
            } else {
                GreatKnifeClips::SWING_R
            }
        }
        WeaponGrip::Chainsaw => {
            if is_heavy || matches!(active_attack_id, Some(id) if id == ATK_CHAINSAW_THRUST.id) {
                if left_side {
                    ChainsawClips::THRUST_L
                } else {
                    ChainsawClips::THRUST_R
                }
            } else if left_side {
                ChainsawClips::SWING_L
            } else {
                ChainsawClips::SWING_R
            }
        }
        _ => ready_hold_clip_for(weapon, left_side),
    }
}

/// Selects the paired reverse rebound `_AnimeInfo` clip for a melee attack (`SLUS_202.28`
/// `Chacter/m3_play.c:2879-2995` `PlayerCheckAnimeUpper` `0x00109f90`, `pjames_{ka,pi,na,cs}_anim`).
#[must_use]
pub const fn melee_rebound_clip_for(
    weapon: WeaponGrip,
    attack_id: Option<u32>,
    is_heavy: bool,
    shoulder_side: usize,
) -> AnimationClip {
    let left_side = (shoulder_side & 1) != 0;
    match weapon {
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if is_heavy || matches!(attack_id, Some(id) if id == ATK_PLANK_HEAVY.id) {
                if left_side {
                    WoodenPlankClips::REBOUND_HEAVY_L
                } else {
                    WoodenPlankClips::REBOUND_HEAVY_R
                }
            } else if left_side {
                WoodenPlankClips::REBOUND_L
            } else {
                WoodenPlankClips::REBOUND_R
            }
        }
        WeaponGrip::SteelPipe => {
            if is_heavy || matches!(attack_id, Some(id) if id == ATK_PIPE_OVERHEAD.id) {
                if left_side {
                    SteelPipeClips::REBOUND_OVERHEAD_L
                } else {
                    SteelPipeClips::REBOUND_OVERHEAD_R
                }
            } else if matches!(attack_id, Some(id) if id == ATK_PIPE_LUNGE.id) {
                if left_side {
                    SteelPipeClips::REBOUND_LUNGE_L
                } else {
                    SteelPipeClips::REBOUND_LUNGE_R
                }
            } else if matches!(attack_id, Some(id) if id == ATK_PIPE_COMBO.id || id == ATK_PIPE_SWING.id)
            {
                if left_side {
                    SteelPipeClips::REBOUND_L
                } else {
                    SteelPipeClips::REBOUND_R
                }
            } else if left_side {
                SteelPipeClips::REBOUND_LUNGE_L
            } else {
                SteelPipeClips::REBOUND_LUNGE_R
            }
        }
        WeaponGrip::GreatKnife => {
            if is_heavy
                || matches!(
                    attack_id,
                    Some(id) if id == ATK_GREAT_KNIFE_OVERHEAD_1.id || id == ATK_GREAT_KNIFE_OVERHEAD_2.id
                )
            {
                if left_side || matches!(attack_id, Some(id) if id == ATK_GREAT_KNIFE_OVERHEAD_2.id)
                {
                    GreatKnifeClips::REBOUND_OVERHEAD_L
                } else {
                    GreatKnifeClips::REBOUND_OVERHEAD_R
                }
            } else if left_side || matches!(attack_id, Some(id) if id == ATK_GREAT_KNIFE_SWING_2.id)
            {
                GreatKnifeClips::REBOUND_L
            } else {
                GreatKnifeClips::REBOUND_R
            }
        }
        WeaponGrip::Chainsaw => {
            if is_heavy || matches!(attack_id, Some(id) if id == ATK_CHAINSAW_THRUST.id) {
                if left_side {
                    ChainsawClips::REBOUND_THRUST_L
                } else {
                    ChainsawClips::REBOUND_THRUST_R
                }
            } else if left_side {
                ChainsawClips::REBOUND_L
            } else {
                ChainsawClips::REBOUND_R
            }
        }
        _ => ready_hold_clip_for(weapon, left_side),
    }
}

/// Computes the exact impact-clamped melee rebound [`AnimationClip`] (`SLUS_202.28`
/// `Chacter/m3_play.c:2879-2995` `uVar11 = 6`).
///
/// Computes the swing clip's absolute impact frame `swing_clip.start_frame + impact_local_frame.round()`,
/// clamps it into `rebound.start_frame..=rebound.end_frame`, and returns `AnimationClip { end_frame: clamped_impact, ..rebound }`
/// so playback reverses directly from the exact impact pose back to `rebound.start_frame` with zero
/// teleport to the follow-through end frame.
#[must_use]
pub fn resolve_rebound_clip_from_impact(
    weapon: WeaponGrip,
    attack_id: Option<u32>,
    is_heavy: bool,
    shoulder_side: usize,
    impact_local_frame: f32,
) -> AnimationClip {
    let left_side = (shoulder_side & 1) != 0;
    let swing_clip = melee_swing_clip_for(weapon, attack_id, is_heavy, left_side);
    let rebound = melee_rebound_clip_for(weapon, attack_id, is_heavy, shoulder_side);
    let impact_offset = impact_local_frame.max(0.0).round() as u32;
    let abs_impact = swing_clip.start_frame.saturating_add(impact_offset);
    let clamped_impact = abs_impact.clamp(rebound.start_frame, rebound.end_frame);
    AnimationClip {
        end_frame: clamped_impact,
        ..rebound
    }
}

const fn melee_recover_clip_for(weapon: WeaponGrip, left_side: bool) -> AnimationClip {
    match weapon {
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if left_side {
                WoodenPlankClips::RECOVER_L
            } else {
                WoodenPlankClips::RECOVER_R
            }
        }
        WeaponGrip::SteelPipe => {
            if left_side {
                SteelPipeClips::RECOVER_L
            } else {
                SteelPipeClips::RECOVER_R
            }
        }
        _ => ready_hold_clip_for(weapon, left_side),
    }
}

const fn shot_clip_for(weapon: WeaponGrip, active_attack_id: Option<u32>) -> AnimationClip {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => {
            if matches!(
                active_attack_id,
                Some(id) if id == ATK_HANDGUN_STANDING.id || id == ATK_MARIA_REVOLVER_1.id
            ) {
                HandgunClips::SHOT_ALT
            } else {
                HandgunClips::SHOT
            }
        }
        WeaponGrip::Shotgun => ShotgunClips::SHOT,
        WeaponGrip::HuntingRifle => HuntingRifleClips::SHOT,
        WeaponGrip::HyperSpray => {
            if matches!(active_attack_id, Some(id) if id == ATK_HYPER_SPRAY_2.id) {
                HyperSprayClips::SPRAY_SUSTAIN
            } else {
                HyperSprayClips::SPRAY_BURST
            }
        }
        _ => ready_hold_clip_for(weapon, false),
    }
}

const fn reload_clip_for(weapon: WeaponGrip) -> AnimationClip {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => HandgunClips::RELOAD,
        WeaponGrip::Shotgun => ShotgunClips::RELOAD,
        WeaponGrip::HuntingRifle => HuntingRifleClips::RELOAD,
        WeaponGrip::HyperSpray => HyperSprayClips::RELOAD_SHAKE,
        _ => ready_hold_clip_for(weapon, false),
    }
}
