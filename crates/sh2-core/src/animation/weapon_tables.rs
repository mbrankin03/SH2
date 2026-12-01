//! Authentic PS2/PC per-weapon skeletal animation tables (`pjames_{hg,sg,rg,sp,ka,pi,na,cs}_anim`)
//! and weapon `.mdl` / `.anm` asset descriptors (`SH2-216`).
//!
//! # Ground Truth Reference
//! - PlayStation 2 Prototype (`SLUS_202.28`, `Chacter/m3_play.c` `PlayerCheckAnimeUpper` `0x00109f90`,
//!   `Chacter/m3_wep.c` `WeaponFunction` `0x0011ffd0` & `shUpdateWeaponMatrixAfterAnime` `0x00120120`).
//! - Retail PC Director's Cut (`sh2pc.exe`): All 8 weapon tables below are **100% byte-identical**
//!   to `SLUS_202.28` (`sh2pc.exe` file offsets `0x237d60..=0x2384cf`):
//!   - `pjames_hg_anim`: SLUS `0x0038b3e0` / PC `0x237d60` (`data/chr/jms/jms_wphand.anm`, `data/chr/wp/wp_handgun.mdl`)
//!   - `pjames_sg_anim`: SLUS `0x0038b470` / PC `0x237de8` (`data/chr/jms/jms_wpshot.anm`, `data/chr/wp/wp_shotgun.mdl`)
//!   - `pjames_rg_anim`: SLUS `0x0038b540` / PC `0x237eb4` (`data/chr/jms/jms_wprifl.anm`, `data/chr/wp/wp_riflgun.mdl`)
//!   - `pjames_sp_anim`: SLUS `0x0038b580` / PC `0x237ef0` (`data/chr/jms/jms_wpsp.anm`, `data/chr/wp/wp_sp.mdl`)
//!   - `pjames_ka_anim`: SLUS `0x0038b650` / PC `0x237fc0` (`data/chr/jms/jms_wpkaku.anm`, `data/chr/wp/wp_kakuzai.mdl`)
//!   - `pjames_pi_anim`: SLUS `0x0038b7e0` / PC `0x238150` (`data/chr/jms/jms_wppipe.anm`, `data/chr/wp/wp_pipe.mdl`)
//!   - `pjames_na_anim`: SLUS `0x0038b970` / PC `0x2382e0` (`data/chr/jms/jms_wpnata.anm`, `data/chr/wp/wp_nata.mdl`)
//!   - `pjames_cs_anim`: SLUS `0x0038ba40` / PC `0x2383b0` (`data/chr/jms/jms_wpcsaw.anm`, `data/chr/wp/wp_csaw.mdl`)
//!
//! Every `jms_wp*.anm` file is 1024 frames (`540,672` bytes): frames `0..=721` hold James's base
//! locomotion/action clips carrying that weapon, and frames `722..=1021` hold that weapon's
//! ready/aim/lower/attack/rebound/reload clips.

use super::clip::{
    AnimationClip, AnimationStateKind, BlendMode, MODE4_POSE_BLEND_DURATION_SECS, PS2_BASE_FPS,
};
use super::tables::JamesBasicClips;
use crate::combat::{
    CombatMode, WeaponGrip, ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1,
    ATK_GREAT_KNIFE_OVERHEAD_2, ATK_GREAT_KNIFE_SWING_2, ATK_HYPER_SPRAY_2, ATK_PIPE_COMBO,
    ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO, ATK_PLANK_HEAVY,
};

/// Authentic PS2 6-frame blend (`uVar11 = 6` in `PlayerCheckAnimeUpper` `0x00109f90`).
pub const MODE6_WEAPON_BLEND_DURATION_SECS: f32 = 6.0 / PS2_BASE_FPS;

/// Authentic retail asset paths and PS2/PC model metadata for an equipped James weapon.
///
/// Matches `WeaponFunction` (`SLUS_202.28` `0x0011ffd0`) and `shUpdateWeaponMatrixAfterAnime`
/// (`0x00120120`, attaching `wp_*.mdl` to James right-hand bone `0x23` = `35`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponAssetSpec {
    /// Weapon grip enum variant.
    pub weapon: WeaponGrip,
    /// 16-bit model ID stored in `wp_*.mdl` header `+0x04` (`0x801..=0x808`).
    pub model_id: u16,
    /// Relative path to James's 1024-frame weapon `.anm` file (`data/chr/jms/jms_wp*.anm`).
    pub james_anm_rel_path: &'static str,
    /// Relative path to the 2-bone weapon `.mdl` mesh (`data/chr/wp/wp_*.mdl`).
    pub weapon_mdl_rel_path: &'static str,
    /// Static pose frame index inside `data/chr/wp/jms_weapon.anm` (`weapon_anim` `0x0038cb0c`).
    pub weapon_anm_frame: u8,
}

/// Complete retail weapon asset catalog for all 8 James weapons (`SLUS_202.28` `0x0011ffd0`).
pub const JAMES_WEAPON_ASSET_SPECS: [WeaponAssetSpec; 8] = [
    WeaponAssetSpec {
        weapon: WeaponGrip::Handgun,
        model_id: 0x801,
        james_anm_rel_path: "data/chr/jms/jms_wphand.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_handgun.mdl",
        weapon_anm_frame: 0,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::Shotgun,
        model_id: 0x802,
        james_anm_rel_path: "data/chr/jms/jms_wpshot.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_shotgun.mdl",
        weapon_anm_frame: 1,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::HuntingRifle,
        model_id: 0x803,
        james_anm_rel_path: "data/chr/jms/jms_wprifl.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_riflgun.mdl",
        weapon_anm_frame: 2,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::HyperSpray,
        model_id: 0x804,
        james_anm_rel_path: "data/chr/jms/jms_wpsp.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_sp.mdl",
        weapon_anm_frame: 3,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::WoodenPlank,
        model_id: 0x805,
        james_anm_rel_path: "data/chr/jms/jms_wpkaku.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_kakuzai.mdl",
        weapon_anm_frame: 4,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::SteelPipe,
        model_id: 0x806,
        james_anm_rel_path: "data/chr/jms/jms_wppipe.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_pipe.mdl",
        weapon_anm_frame: 5,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::GreatKnife,
        model_id: 0x808,
        james_anm_rel_path: "data/chr/jms/jms_wpnata.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_nata.mdl",
        weapon_anm_frame: 6,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::Chainsaw,
        model_id: 0x807,
        james_anm_rel_path: "data/chr/jms/jms_wpcsaw.anm",
        weapon_mdl_rel_path: "data/chr/wp/wp_csaw.mdl",
        weapon_anm_frame: 7,
    },
];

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

/// Returns the canonical 1024-frame James `.anm` relative path for `weapon`
/// (`data/chr/jms/jms_wpnone.anm` when unarmed).
#[must_use]
pub const fn james_weapon_anm_rel_path(weapon: WeaponGrip) -> &'static str {
    match james_weapon_asset_spec(weapon) {
        Some(spec) => spec.james_anm_rel_path,
        None => "data/chr/jms/jms_wpnone.anm",
    }
}

/// Handgun clips (`pjames_hg_anim` @ `SLUS_202.28` `0x0038b3e0` / `sh2pc.exe` `0x237d60`).
pub struct HandgunClips;
impl HandgunClips {
    /// `id=201` (`0x0c9`): Raise handgun (`724..=741`, speed `+3584` = `52.5 fps`).
    pub const RAISE: AnimationClip = AnimationClip::from_ps2_speed(724, 741, 3584, false);
    /// `id=202` (`0x0ca`): Lower handgun (`724..=741`, speed `-2560` = `-37.5 fps` reverse).
    pub const LOWER: AnimationClip = AnimationClip::from_ps2_speed(724, 741, -2560, false);
    /// `id=201` end-pose hold (`741..=741`): Aiming ready stance (`PlayerCheckAnimeUpper` `0x1a`).
    pub const READY_HOLD: AnimationClip = AnimationClip::from_ps2_speed(741, 741, 2048, true);
    /// `id=207` (`0x0cf`): Fire handgun (`772..=786`, speed `+1792` = `26.25 fps`).
    pub const SHOT: AnimationClip = AnimationClip::from_ps2_speed(772, 786, 1792, false);
    /// `id=208` (`0x0d0`): Fire handgun from low ready (`757..=786`, speed `+1792` = `26.25 fps`).
    pub const SHOT_ALT: AnimationClip = AnimationClip::from_ps2_speed(757, 786, 1792, false);
    /// `id=209` (`0x0d1`): Reload handgun (`792..=831`, speed `+1792` = `26.25 fps`).
    pub const RELOAD: AnimationClip = AnimationClip::from_ps2_speed(792, 831, 1792, false);
}

/// Shotgun clips (`pjames_sg_anim` @ `SLUS_202.28` `0x0038b470` / `sh2pc.exe` `0x237de8`).
pub struct ShotgunClips;
impl ShotgunClips {
    /// `id=251` (`0x0fb`): Raise shotgun level (`722..=736`, speed `+2048` = `30.0 fps`).
    pub const RAISE: AnimationClip = AnimationClip::from_ps2_speed(722, 736, 2048, false);
    /// `id=252` (`0x0fc`): Lower shotgun level (`722..=736`, speed `-1792` = `-26.25 fps` reverse).
    pub const LOWER: AnimationClip = AnimationClip::from_ps2_speed(722, 736, -1792, false);
    /// `id=251` end-pose hold (`736..=736`): Aiming ready stance.
    pub const READY_HOLD: AnimationClip = AnimationClip::from_ps2_speed(736, 736, 2048, true);
    /// `id=253` (`0x0fd`): Fire shotgun + pump (`736..=786`, speed `+1792` = `26.25 fps`).
    pub const SHOT: AnimationClip = AnimationClip::from_ps2_speed(736, 786, 1792, false);
    /// `id=260` (`0x104`): Reload shotgun (`917..=956`, speed `+1536` = `22.5 fps`).
    pub const RELOAD: AnimationClip = AnimationClip::from_ps2_speed(917, 956, 1536, false);
}

/// Hunting Rifle clips (`pjames_rg_anim` @ `SLUS_202.28` `0x0038b540` / `sh2pc.exe` `0x237eb4`).
pub struct HuntingRifleClips;
impl HuntingRifleClips {
    /// `id=301` (`0x12d`): Raise rifle (`722..=741`, speed `+2048` = `30.0 fps`).
    pub const RAISE: AnimationClip = AnimationClip::from_ps2_speed(722, 741, 2048, false);
    /// `id=302` (`0x12e`): Lower rifle (`722..=741`, speed `-1792` = `-26.25 fps` reverse).
    pub const LOWER: AnimationClip = AnimationClip::from_ps2_speed(722, 741, -1792, false);
    /// `id=301` end-pose hold (`741..=741`): Aiming ready stance.
    pub const READY_HOLD: AnimationClip = AnimationClip::from_ps2_speed(741, 741, 2048, true);
    /// `id=303` (`0x12f`): Fire rifle + bolt cycle (`741..=771`, speed `+1280` = `18.75 fps`).
    pub const SHOT: AnimationClip = AnimationClip::from_ps2_speed(741, 771, 1280, false);
    /// `id=304` (`0x130`): Reload rifle (`772..=811`, speed `+1536` = `22.5 fps`).
    pub const RELOAD: AnimationClip = AnimationClip::from_ps2_speed(772, 811, 1536, false);
}

/// Hyper Spray clips (`pjames_sp_anim` @ `SLUS_202.28` `0x0038b580` / `sh2pc.exe` `0x237ef0`).
pub struct HyperSprayClips;
impl HyperSprayClips {
    /// `id=501` (`0x1f5`): Raise spray canister (`722..=731`, speed `+1280` = `18.75 fps`).
    pub const RAISE: AnimationClip = AnimationClip::from_ps2_speed(722, 731, 1280, false);
    /// `id=502` (`0x1f6`): Lower spray canister (`722..=731`, speed `-1280` = `-18.75 fps` reverse).
    pub const LOWER: AnimationClip = AnimationClip::from_ps2_speed(722, 731, -1280, false);
    /// `id=505` (`0x1f9`): Ready-hold breathing loop (`732..=741`, speed `+256` = `3.75 fps`, loop).
    pub const READY_HOLD: AnimationClip = AnimationClip::from_ps2_speed(732, 741, 256, true);
    /// `id=508` (`0x1fc`): Initial spray burst (`742..=767`, speed `+1536` = `22.5 fps`).
    pub const SPRAY_BURST: AnimationClip = AnimationClip::from_ps2_speed(742, 767, 1536, false);
    /// `id=509` (`0x1fd`): Sustained spray (`748..=767`, speed `+1536` = `22.5 fps`).
    pub const SPRAY_SUSTAIN: AnimationClip = AnimationClip::from_ps2_speed(748, 767, 1536, false);
    /// `id=510` (`0x1fe`): Shake canister to recharge (`768..=799`, speed `+1536` = `22.5 fps`).
    pub const RELOAD_SHAKE: AnimationClip = AnimationClip::from_ps2_speed(768, 799, 1536, false);
}

/// Wooden Plank clips (`pjames_ka_anim` @ `SLUS_202.28` `0x0038b650` / `sh2pc.exe` `0x237fc0`).
pub struct WoodenPlankClips;
impl WoodenPlankClips {
    /// `id=353` (`0x161`): Raise plank right-stance (`734..=745`, speed `+2048` = `30.0 fps`).
    pub const RAISE_R: AnimationClip = AnimationClip::from_ps2_speed(734, 745, 2048, false);
    /// `id=351` (`0x15f`): Raise plank left-stance (`722..=733`, speed `+2048` = `30.0 fps`).
    pub const RAISE_L: AnimationClip = AnimationClip::from_ps2_speed(722, 733, 2048, false);
    /// `id=354` (`0x162`): Lower plank right-stance (`734..=745`, speed `-1794` = `-26.28 fps`).
    pub const LOWER_R: AnimationClip = AnimationClip::from_ps2_speed(734, 745, -1794, false);
    /// `id=352` (`0x160`): Lower plank left-stance (`722..=733`, speed `-1794` = `-26.28 fps`).
    pub const LOWER_L: AnimationClip = AnimationClip::from_ps2_speed(722, 733, -1794, false);
    /// `id=360` (`0x168`): Ready-hold breathing loop right (`756..=765`, speed `+320` = `4.69 fps`, loop).
    pub const READY_HOLD_R: AnimationClip = AnimationClip::from_ps2_speed(756, 765, 320, true);
    /// `id=359` (`0x167`): Ready-hold breathing loop left (`746..=755`, speed `+320` = `4.69 fps`, loop).
    pub const READY_HOLD_L: AnimationClip = AnimationClip::from_ps2_speed(746, 755, 320, true);
    /// `id=369` (`0x171`): Light horizontal swing from right (`810..=831`, speed `+1536` = `22.5 fps`).
    pub const LIGHT_SWING_R: AnimationClip = AnimationClip::from_ps2_speed(810, 831, 1536, false);
    /// `id=363` (`0x16b`): Light horizontal swing from left (`776..=797`, speed `+1536` = `22.5 fps`).
    pub const LIGHT_SWING_L: AnimationClip = AnimationClip::from_ps2_speed(776, 797, 1536, false);
    /// `id=371` (`0x173`): Combo follow-up swing from right (`814..=831`, speed `+1536` = `22.5 fps`).
    pub const COMBO_SWING_R: AnimationClip = AnimationClip::from_ps2_speed(814, 831, 1536, false);
    /// `id=365` (`0x16d`): Combo follow-up swing from left (`780..=797`, speed `+1536` = `22.5 fps`).
    pub const COMBO_SWING_L: AnimationClip = AnimationClip::from_ps2_speed(780, 797, 1536, false);
    /// `id=367` (`0x16f`): Swing follow-through recovery right (`800..=809`, speed `+1024` = `15.0 fps`).
    pub const RECOVER_R: AnimationClip = AnimationClip::from_ps2_speed(800, 809, 1024, false);
    /// `id=373` (`0x175`): Swing follow-through recovery left (`834..=843`, speed `+1536` = `22.5 fps`).
    pub const RECOVER_L: AnimationClip = AnimationClip::from_ps2_speed(834, 843, 1536, false);
    /// `id=379` (`0x17b`): Heavy overhead smash from right (`876..=903`, speed `+1024` = `15.0 fps`).
    pub const HEAVY_SMASH_R: AnimationClip = AnimationClip::from_ps2_speed(876, 903, 1024, false);
    /// `id=375` (`0x177`): Heavy overhead smash from left (`846..=873`, speed `+1024` = `15.0 fps`).
    pub const HEAVY_SMASH_L: AnimationClip = AnimationClip::from_ps2_speed(846, 873, 1024, false);
    /// `id=372` (`0x174`): Wall-bounce rebound right (`815..=831`, speed `-1024` = `-15.0 fps`).
    pub const REBOUND_R: AnimationClip = AnimationClip::from_ps2_speed(815, 831, -1024, false);
    /// `id=366` (`0x16e`): Wall-bounce rebound left (`781..=797`, speed `-1024` = `-15.0 fps`).
    pub const REBOUND_L: AnimationClip = AnimationClip::from_ps2_speed(781, 797, -1024, false);
}

/// Steel Pipe clips (`pjames_pi_anim` @ `SLUS_202.28` `0x0038b7e0` / `sh2pc.exe` `0x238150`).
pub struct SteelPipeClips;
impl SteelPipeClips {
    /// `id=403` (`0x193`): Raise pipe right (`732..=741`, speed `+2048` = `30.0 fps`).
    pub const RAISE_R: AnimationClip = AnimationClip::from_ps2_speed(732, 741, 2048, false);
    /// `id=401` (`0x191`): Raise pipe left (`722..=731`, speed `+2048` = `30.0 fps`).
    pub const RAISE_L: AnimationClip = AnimationClip::from_ps2_speed(722, 731, 2048, false);
    /// `id=404` (`0x194`): Lower pipe right (`732..=741`, speed `-2048` = `-30.0 fps`).
    pub const LOWER_R: AnimationClip = AnimationClip::from_ps2_speed(732, 741, -2048, false);
    /// `id=402` (`0x192`): Lower pipe left (`722..=731`, speed `-2048` = `-30.0 fps`).
    pub const LOWER_L: AnimationClip = AnimationClip::from_ps2_speed(722, 731, -2048, false);
    /// `id=406` (`0x196`): Ready-hold loop right (`752..=761`, speed `+256` = `3.75 fps`, loop).
    pub const READY_HOLD_R: AnimationClip = AnimationClip::from_ps2_speed(752, 761, 256, true);
    /// `id=405` (`0x195`): Ready-hold loop left (`742..=751`, speed `+256` = `3.75 fps`, loop).
    pub const READY_HOLD_L: AnimationClip = AnimationClip::from_ps2_speed(742, 751, 256, true);
    /// `id=415` (`0x19f`): Horizontal swing right (`807..=830`, speed `+1536` = `22.5 fps`).
    pub const SWING_R: AnimationClip = AnimationClip::from_ps2_speed(807, 830, 1536, false);
    /// `id=409` (`0x199`): Horizontal swing left (`772..=795`, speed `+1536` = `22.5 fps`).
    pub const SWING_L: AnimationClip = AnimationClip::from_ps2_speed(772, 795, 1536, false);
    /// `id=417` (`0x1a1`): Combo swing right (`813..=830`, speed `+1536` = `22.5 fps`).
    pub const COMBO_R: AnimationClip = AnimationClip::from_ps2_speed(813, 830, 1536, false);
    /// `id=411` (`0x19b`): Combo swing left (`778..=795`, speed `+1536` = `22.5 fps`).
    pub const COMBO_L: AnimationClip = AnimationClip::from_ps2_speed(778, 795, 1536, false);
    /// `id=413` (`0x19d`): Recovery right (`796..=806`, speed `+1536` = `22.5 fps`).
    pub const RECOVER_R: AnimationClip = AnimationClip::from_ps2_speed(796, 806, 1536, false);
    /// `id=419` (`0x1a3`): Recovery left (`831..=841`, speed `+1536` = `22.5 fps`).
    pub const RECOVER_L: AnimationClip = AnimationClip::from_ps2_speed(831, 841, 1536, false);
    /// `id=425` (`0x1a9`): Heavy overhead smash right (`877..=911`, speed `+1792` = `26.25 fps`).
    pub const OVERHEAD_R: AnimationClip = AnimationClip::from_ps2_speed(877, 911, 1792, false);
    /// `id=421` (`0x1a5`): Heavy overhead smash left (`842..=876`, speed `+1792` = `26.25 fps`).
    pub const OVERHEAD_L: AnimationClip = AnimationClip::from_ps2_speed(842, 876, 1792, false);
    /// `id=431` (`0x1af`): Forward lunge thrust right (`942..=971`, speed `+1024` = `15.0 fps`).
    pub const LUNGE_R: AnimationClip = AnimationClip::from_ps2_speed(942, 971, 1024, false);
    /// `id=429` (`0x1ad`): Forward lunge thrust left (`912..=941`, speed `+1024` = `15.0 fps`).
    pub const LUNGE_L: AnimationClip = AnimationClip::from_ps2_speed(912, 941, 1024, false);
    /// `id=418` (`0x1a2`): Wall-bounce rebound right (`813..=830`, speed `-768` = `-11.25 fps`).
    pub const REBOUND_R: AnimationClip = AnimationClip::from_ps2_speed(813, 830, -768, false);
    /// `id=412` (`0x19c`): Wall-bounce rebound left (`778..=795`, speed `-768` = `-11.25 fps`).
    pub const REBOUND_L: AnimationClip = AnimationClip::from_ps2_speed(778, 795, -768, false);
}

/// Great Knife clips (`pjames_na_anim` @ `SLUS_202.28` `0x0038b970` / `sh2pc.exe` `0x2382e0`).
pub struct GreatKnifeClips;
impl GreatKnifeClips {
    /// `id=453` (`0x1c5`): Raise Great Knife right (`742..=753`, speed `+1024` = `15.0 fps`).
    pub const RAISE_R: AnimationClip = AnimationClip::from_ps2_speed(742, 753, 1024, false);
    /// `id=451` (`0x1c3`): Raise Great Knife left (`722..=741`, speed `+1024` = `15.0 fps`).
    pub const RAISE_L: AnimationClip = AnimationClip::from_ps2_speed(722, 741, 1024, false);
    /// `id=454` (`0x1c6`): Lower Great Knife right (`742..=753`, speed `-1024` = `-15.0 fps`).
    pub const LOWER_R: AnimationClip = AnimationClip::from_ps2_speed(742, 753, -1024, false);
    /// `id=452` (`0x1c4`): Lower Great Knife left (`722..=741`, speed `-1024` = `-15.0 fps`).
    pub const LOWER_L: AnimationClip = AnimationClip::from_ps2_speed(722, 741, -1024, false);
    /// `id=458` (`0x1ca`): Ready-hold loop right (`784..=793`, speed `+256` = `3.75 fps`, loop).
    pub const READY_HOLD_R: AnimationClip = AnimationClip::from_ps2_speed(784, 793, 256, true);
    /// `id=457` (`0x1c9`): Ready-hold loop left (`774..=783`, speed `+256` = `3.75 fps`, loop).
    pub const READY_HOLD_L: AnimationClip = AnimationClip::from_ps2_speed(774, 783, 256, true);
    /// `id=461` (`0x1cd`): Horizontal cleave right (`829..=863`, speed `+768` = `11.25 fps`).
    pub const SWING_R: AnimationClip = AnimationClip::from_ps2_speed(829, 863, 768, false);
    /// `id=459` (`0x1cb`): Horizontal cleave left (`794..=828`, speed `+768` = `11.25 fps`).
    pub const SWING_L: AnimationClip = AnimationClip::from_ps2_speed(794, 828, 768, false);
    /// `id=465` (`0x1d1`): Overhead execution chop right (`904..=943`, speed `+768` = `11.25 fps`).
    pub const OVERHEAD_R: AnimationClip = AnimationClip::from_ps2_speed(904, 943, 768, false);
    /// `id=463` (`0x1cf`): Overhead execution chop left (`864..=903`, speed `+768` = `11.25 fps`).
    pub const OVERHEAD_L: AnimationClip = AnimationClip::from_ps2_speed(864, 903, 768, false);
    /// `id=462` (`0x1ce`): Wall-bounce rebound right (`829..=863`, speed `-768` = `-11.25 fps`).
    pub const REBOUND_R: AnimationClip = AnimationClip::from_ps2_speed(829, 863, -768, false);
    /// `id=460` (`0x1cc`): Wall-bounce rebound left (`794..=828`, speed `-768` = `-11.25 fps`).
    pub const REBOUND_L: AnimationClip = AnimationClip::from_ps2_speed(794, 828, -768, false);
}

/// Chainsaw clips (`pjames_cs_anim` @ `SLUS_202.28` `0x0038ba40` / `sh2pc.exe` `0x2383b0`).
pub struct ChainsawClips;
impl ChainsawClips {
    /// `id=555` (`0x22b`): Raise & rev chainsaw right (`762..=786`, speed `+1280` = `18.75 fps`).
    pub const RAISE_R: AnimationClip = AnimationClip::from_ps2_speed(762, 786, 1280, false);
    /// `id=551` (`0x227`): Raise & rev chainsaw left (`728..=746`, speed `+1280` = `18.75 fps`).
    pub const RAISE_L: AnimationClip = AnimationClip::from_ps2_speed(728, 746, 1280, false);
    /// `id=558` (`0x22e`): Lower chainsaw right (`787..=798`, speed `-2048` = `-30.0 fps`).
    pub const LOWER_R: AnimationClip = AnimationClip::from_ps2_speed(787, 798, -2048, false);
    /// `id=554` (`0x22a`): Lower chainsaw left (`747..=758`, speed `-2048` = `-30.0 fps`).
    pub const LOWER_L: AnimationClip = AnimationClip::from_ps2_speed(747, 758, -2048, false);
    /// `id=560` (`0x230`): Ready-hold idling vibration loop right (`812..=821`, speed `+2048` = `30.0 fps`, loop).
    pub const READY_HOLD_R: AnimationClip = AnimationClip::from_ps2_speed(812, 821, 2048, true);
    /// `id=559` (`0x22f`): Ready-hold idling vibration loop left (`802..=811`, speed `+2048` = `30.0 fps`, loop).
    pub const READY_HOLD_L: AnimationClip = AnimationClip::from_ps2_speed(802, 811, 2048, true);
    /// `id=567` (`0x237`): Horizontal saw sweep right (`892..=941`, speed `+1024` = `15.0 fps`).
    pub const SWING_R: AnimationClip = AnimationClip::from_ps2_speed(892, 941, 1024, false);
    /// `id=565` (`0x235`): Horizontal saw sweep left (`842..=891`, speed `+1024` = `15.0 fps`).
    pub const SWING_L: AnimationClip = AnimationClip::from_ps2_speed(842, 891, 1024, false);
    /// `id=571` (`0x23b`): Forward saw thrust right (`967..=991`, speed `+1024` = `15.0 fps`).
    pub const THRUST_R: AnimationClip = AnimationClip::from_ps2_speed(967, 991, 1024, false);
    /// `id=569` (`0x239`): Forward saw thrust left (`942..=966`, speed `+1024` = `15.0 fps`).
    pub const THRUST_L: AnimationClip = AnimationClip::from_ps2_speed(942, 966, 1024, false);
    /// `id=568` (`0x238`): Wall-bounce rebound right (`892..=941`, speed `-1536` = `-22.5 fps`).
    pub const REBOUND_R: AnimationClip = AnimationClip::from_ps2_speed(892, 941, -1536, false);
    /// `id=566` (`0x236`): Wall-bounce rebound left (`842..=891`, speed `-1536` = `-22.5 fps`).
    pub const REBOUND_L: AnimationClip = AnimationClip::from_ps2_speed(842, 891, -1536, false);
}

/// Resolved player combat animation command returned by [`resolve_player_combat_anim`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerCombatAnimCommand {
    /// Target high-level animation state kind.
    pub state: AnimationStateKind,
    /// Authentic `SLUS_202.28` / `sh2pc.exe` weapon or base animation clip.
    pub clip: AnimationClip,
    /// Authentic PS2 transition blend mode (`Mode 2` Cut for attacks, `Mode 4`/`6` crossfade for ready/lower).
    pub blend_mode: BlendMode,
    /// Relative path to the `.anm` file containing `clip` (`data/chr/jms/jms_wp*.anm`).
    pub anm_rel_path: &'static str,
}

/// Pure 1:1 resolver mapping `(weapon, mode, active_attack_id, is_heavy, shoulder_side)` to the
/// exact `SLUS_202.28` `PlayerCheckAnimeUpper` (`0x00109f90`) clip, blend mode, and `.anm` file.
///
/// Returns `None` when `mode == CombatMode::Free` (normal locomotion controls animation).
#[must_use]
pub fn resolve_player_combat_anim(
    weapon: WeaponGrip,
    mode: CombatMode,
    active_attack_id: Option<u32>,
    is_heavy: bool,
    shoulder_side: usize,
) -> Option<PlayerCombatAnimCommand> {
    let anm_rel_path = james_weapon_anm_rel_path(weapon);
    let left_side = (shoulder_side & 1) != 0;
    let mode4 = BlendMode::PoseCrossfade {
        duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
    };
    let mode6 = BlendMode::PoseCrossfade {
        duration_secs: MODE6_WEAPON_BLEND_DURATION_SECS,
    };

    let (state, clip, blend_mode) = match mode {
        CombatMode::Free => return None,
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
            melee_rebound_clip_for(weapon, left_side),
            mode6,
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
        CombatMode::Dying | CombatMode::Dead => {
            (AnimationStateKind::Fall, JamesBasicClips::FALL, mode4)
        }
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

const fn melee_rebound_clip_for(weapon: WeaponGrip, left_side: bool) -> AnimationClip {
    match weapon {
        WeaponGrip::WoodenPlank | WeaponGrip::MariaChineseCleaver => {
            if left_side {
                WoodenPlankClips::REBOUND_L
            } else {
                WoodenPlankClips::REBOUND_R
            }
        }
        WeaponGrip::SteelPipe => {
            if left_side {
                SteelPipeClips::REBOUND_L
            } else {
                SteelPipeClips::REBOUND_R
            }
        }
        WeaponGrip::GreatKnife => {
            if left_side {
                GreatKnifeClips::REBOUND_L
            } else {
                GreatKnifeClips::REBOUND_R
            }
        }
        WeaponGrip::Chainsaw => {
            if left_side {
                ChainsawClips::REBOUND_L
            } else {
                ChainsawClips::REBOUND_R
            }
        }
        _ => ready_hold_clip_for(weapon, left_side),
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
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => HandgunClips::SHOT,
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
