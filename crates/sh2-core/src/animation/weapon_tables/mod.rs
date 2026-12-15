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

pub mod clips;
pub mod resolver;

pub use clips::{
    ChainsawClips, GreatKnifeClips, HandgunClips, HuntingRifleClips, HyperSprayClips, ShotgunClips,
    SteelPipeClips, WoodenPlankClips,
};
pub use resolver::{
    james_weapon_anm_rel_path, james_weapon_asset_spec, maria_weapon_anm_rel_path,
    maria_weapon_asset_spec, melee_rebound_clip_for, player_weapon_asset_spec,
    resolve_player_combat_anim, resolve_rebound_clip_from_impact, stage_james_gameplay_model_path,
};

use super::clip::{AnimationClip, AnimationStateKind, BlendMode, PS2_VBLANK_HZ};
use crate::combat::WeaponGrip;

/// Authentic PS2 Mode 6 weapon-action snap blend (`1 / 60.0 = 0.01667s`, 1 VBlank).
///
/// Ground truth: `SLUS_202.28` `PlayerCheckAnimeUpper` (`0x00109f90`, `Chacter/m3_play.c:2490`)
/// passes `param_3 = 6` to `shCharacterAnimeSet` (`0x0011eac0`). In `shCharacterPlayingAnimeExecMain`
/// (`0x00101f30`, `Chacter/anime.c:1404-1439,1350-1358`), `case '\x06'` snapshots the outgoing pose
/// and decrements mode to `5`, and `case '\x05'` sets step `0x1000` to complete in 1 VBlank.
pub const MODE6_WEAPON_BLEND_DURATION_SECS: f32 = 1.0 / PS2_VBLANK_HZ;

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

/// Complete retail PC Director's Cut weapon asset catalog for *Born from a Wish* playable Maria
/// (`data/chr2/mar/xmar_wp{colt,knif}.anm` & `data/chr2/wp/{wp_colt,wp_chinanife}.mdl`).
///
/// Model IDs (`0x809`, `0x80a`) verified directly from retail `.mdl` headers `+0x04`.
pub const MARIA_WEAPON_ASSET_SPECS: [WeaponAssetSpec; 2] = [
    WeaponAssetSpec {
        weapon: WeaponGrip::MariaRevolver,
        model_id: 0x809,
        james_anm_rel_path: "data/chr2/mar/xmar_wpcolt.anm",
        weapon_mdl_rel_path: "data/chr2/wp/wp_colt.mdl",
        weapon_anm_frame: 0,
    },
    WeaponAssetSpec {
        weapon: WeaponGrip::MariaChineseCleaver,
        model_id: 0x80a,
        james_anm_rel_path: "data/chr2/mar/xmar_wpknif.anm",
        weapon_mdl_rel_path: "data/chr2/wp/wp_chinanife.mdl",
        weapon_anm_frame: 1,
    },
];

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
