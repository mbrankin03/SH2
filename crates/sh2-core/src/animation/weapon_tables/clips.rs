//! Authentic PS2/PC per-weapon `_AnimeInfo` clip tables (`pjames_{hg,sg,rg,sp,ka,pi,na,cs}_anim`).
//!
//! All 8 weapon tables are **100% byte-identical** between `SLUS_202.28` and retail PC `sh2pc.exe`
//! (`sh2pc.exe` file offsets `0x237d60..=0x2384cf`).

use super::super::clip::AnimationClip;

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
    /// `id=251` end-pose hold (`736..=736`): Aiming ready stance (level / mid).
    pub const READY_HOLD: AnimationClip = AnimationClip::from_ps2_speed(736, 736, 2048, true);
    /// `id=253` (`0x0fd`): Fire shotgun + pump level (`736..=786`, speed `+1792` = `26.25 fps`).
    pub const SHOT: AnimationClip = AnimationClip::from_ps2_speed(736, 786, 1792, false);
    /// `id=254` (`0x0fe`): Raise shotgun high (`787..=801`, speed `+2048` = `30.0 fps`; `DAT_003c83b5 == 2`).
    pub const RAISE_HIGH: AnimationClip = AnimationClip::from_ps2_speed(787, 801, 2048, false);
    /// `id=255` (`0x0ff`): Lower shotgun high (`787..=801`, speed `-2048` = `-30.0 fps` reverse).
    pub const LOWER_HIGH: AnimationClip = AnimationClip::from_ps2_speed(787, 801, -2048, false);
    /// `id=254` end-pose hold (`801..=801`): High-aim ready stance (`> 0.2 rad`, e.g. Flesh Lips / Mary).
    pub const READY_HOLD_HIGH: AnimationClip = AnimationClip::from_ps2_speed(801, 801, 2048, true);
    /// `id=256` (`0x100`): Fire shotgun + pump high (`801..=851`, speed `+1792` = `26.25 fps`).
    pub const SHOT_HIGH: AnimationClip = AnimationClip::from_ps2_speed(801, 851, 1792, false);
    /// `id=257` (`0x101`): Raise shotgun low (`852..=866`, speed `+2048` = `30.0 fps`; `DAT_003c83b5 == 0`).
    pub const RAISE_LOW: AnimationClip = AnimationClip::from_ps2_speed(852, 866, 2048, false);
    /// `id=258` (`0x102`): Lower shotgun low (`852..=866`, speed `-2048` = `-30.0 fps` reverse).
    pub const LOWER_LOW: AnimationClip = AnimationClip::from_ps2_speed(852, 866, -2048, false);
    /// `id=257` end-pose hold (`866..=866`): Low-aim ready stance (`< -0.5 rad`, e.g. Creeper / downed).
    pub const READY_HOLD_LOW: AnimationClip = AnimationClip::from_ps2_speed(866, 866, 2048, true);
    /// `id=259` (`0x103`): Fire shotgun + pump low (`866..=916`, speed `+1792` = `26.25 fps`).
    pub const SHOT_LOW: AnimationClip = AnimationClip::from_ps2_speed(866, 916, 1792, false);
    /// `id=260` (`0x104`): Reload shotgun (`917..=956`, speed `+1536` = `22.5 fps`).
    pub const RELOAD: AnimationClip = AnimationClip::from_ps2_speed(917, 956, 1536, false);

    /// Select the elevation-tier Shotgun clip (`DAT_003c83b5`: `0` = low, `1` = mid, `2` = high)
    /// matching `PlayerCheckAnimeUpper` (`SLUS_202.28` `0x00109f90`, `m3_play.c:2515-2552,2716-2725`).
    #[must_use]
    pub const fn clip_for_elevation(
        mode: crate::combat::CombatMode,
        elevation_tier: u8,
    ) -> Option<AnimationClip> {
        use crate::combat::CombatMode;
        match (mode, elevation_tier) {
            (CombatMode::Raise, 2) => Some(Self::RAISE_HIGH),
            (CombatMode::Ready, 2) => Some(Self::READY_HOLD_HIGH),
            (CombatMode::Shot, 2) => Some(Self::SHOT_HIGH),
            (CombatMode::Lower, 2) => Some(Self::LOWER_HIGH),
            (CombatMode::Raise, 0) => Some(Self::RAISE_LOW),
            (CombatMode::Ready, 0) => Some(Self::READY_HOLD_LOW),
            (CombatMode::Shot, 0) => Some(Self::SHOT_LOW),
            (CombatMode::Lower, 0) => Some(Self::LOWER_LOW),
            _ => None,
        }
    }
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
    /// `id=380` (`0x17c`): Heavy overhead smash rebound right (`876..=903`, speed `-1024` = `-15.0 fps`).
    pub const REBOUND_HEAVY_R: AnimationClip =
        AnimationClip::from_ps2_speed(876, 903, -1024, false);
    /// `id=376` (`0x178`): Heavy overhead smash rebound left (`846..=873`, speed `-1024` = `-15.0 fps`).
    pub const REBOUND_HEAVY_L: AnimationClip =
        AnimationClip::from_ps2_speed(846, 873, -1024, false);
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
    /// `id=426` (`0x1aa`): Heavy overhead smash rebound right (`877..=911`, speed `-1536` = `-22.5 fps`).
    pub const REBOUND_OVERHEAD_R: AnimationClip =
        AnimationClip::from_ps2_speed(877, 911, -1536, false);
    /// `id=422` (`0x1a6`): Heavy overhead smash rebound left (`842..=876`, speed `-1536` = `-22.5 fps`).
    pub const REBOUND_OVERHEAD_L: AnimationClip =
        AnimationClip::from_ps2_speed(842, 876, -1536, false);
    /// `id=432` (`0x1b0`): Forward lunge thrust rebound right (`942..=971`, speed `-896` = `-13.125 fps`).
    pub const REBOUND_LUNGE_R: AnimationClip = AnimationClip::from_ps2_speed(942, 971, -896, false);
    /// `id=430` (`0x1ae`): Forward lunge thrust rebound left (`912..=941`, speed `-896` = `-13.125 fps`).
    pub const REBOUND_LUNGE_L: AnimationClip = AnimationClip::from_ps2_speed(912, 941, -896, false);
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
    /// `id=466` (`0x1d2`): Overhead execution chop rebound right (`904..=943`, speed `-768` = `-11.25 fps`).
    pub const REBOUND_OVERHEAD_R: AnimationClip =
        AnimationClip::from_ps2_speed(904, 943, -768, false);
    /// `id=464` (`0x1d0`): Overhead execution chop rebound left (`864..=903`, speed `-768` = `-11.25 fps`).
    pub const REBOUND_OVERHEAD_L: AnimationClip =
        AnimationClip::from_ps2_speed(864, 903, -768, false);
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
    /// `id=572` (`0x23c`): Forward saw thrust rebound right (`967..=991`, speed `-1536` = `-22.5 fps`).
    pub const REBOUND_THRUST_R: AnimationClip =
        AnimationClip::from_ps2_speed(967, 991, -1536, false);
    /// `id=570` (`0x23a`): Forward saw thrust rebound left (`942..=966`, speed `-1536` = `-22.5 fps`).
    pub const REBOUND_THRUST_L: AnimationClip =
        AnimationClip::from_ps2_speed(942, 966, -1536, false);
}
