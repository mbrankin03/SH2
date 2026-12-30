//! Combo gating (`shBattleRequestNextAttackIsOk`) and authentic `_AnimeInfo` combat clip timing.
//!
//! # Ground Truth & Binary References
//! - **`shBattleRequestNextAttackIsOk` (`SLUS_202.28` `0x001231a0` lines 1559–1629) / `sh2pc.exe`
//!   `FUN_00544e70` (`0x00544e70` lines 3490–3565):**
//!   - `1, 2, 25, 26` (Handgun / Maria Revolver): `anim_frame in [first_hit + 9 ..= last_hit + 9]`.
//!   - `3..=7, 14, 17, 18, 19..=24, 27, 30`: always `false` (uncomboable: Shotgun, Rifle, Reloads,
//!     Plank Heavy, Pipe Overhead/Lunge, Great Knife, Chainsaw, Maria Cleaver Heavy).
//!   - `8..=11` (Hyper Spray): `anim_frame in [last_hit - 2 ..= last_hit]`.
//!   - `12, 13, 15, 16, 28, 29` (Plank light/combo, Pipe swing/combo, Maria Cleaver light/combo):
//!     `anim_frame in [last_hit + 2 ..= last_hit + 4]` OR rebounding (`anim_speed < 0` in
//!     `shCharacterAnimeSpeedGet_(_sh2jms, 1)`).
//!   - All other IDs: `anim_frame in [first_hit ..= last_hit]`.
//! - **Clip Timing (`PlayerCheckAnimeUpper` `0x00109f90`, `pjames_*_anim` `0x0038b3e0..0x0038bb50`):**
//!   `shBattleAttackByHuman*` queries `shCharacterAnimeFrameGet_(param_1, 1/2)` which advances at the
//!   exact `_AnimeInfo.speed` (`2048 = 30.0 fps`) over `[start_frame..=end_frame]`.

use super::attack_list::{get_attack_spec, WeaponGrip};
use super::controller::CombatMode;
use crate::animation::{resolve_player_combat_anim, PS2_BASE_FPS, PS2_SPEED_UNIT_30FPS};

/// Evaluates whether the player is allowed to buffer/request a follow-up attack on the current
/// 30 Hz animation frame, matching `sh2pc.exe` `FUN_00544e70` (`0x00544e70`) and `SLUS_202.28`
/// `shBattleRequestNextAttackIsOk` (`0x001231a0`) 1:1.
///
/// - `attack_id`: Retail PC `sh2_attack_list` index (`1..=40`).
/// - `anim_frame`: Current integer animation frame offset within the active clip (`shCharacterAnimeFrameGet_`).
/// - `is_rebounding`: `true` when the active clip is playing in reverse rebound (`shCharacterAnimeSpeedGet_ < 0`).
#[must_use]
pub fn request_next_attack_is_ok(attack_id: u32, anim_frame: u16, is_rebounding: bool) -> bool {
    let Some(spec) = get_attack_spec(attack_id as usize) else {
        return false;
    };
    let first = spec.first_hit_frame as u16;
    let last = spec.last_hit_frame as u16;

    match attack_id {
        // Handgun (`1`, `2`) & Maria Revolver (`25`, `26`): `[first + 9 ..= last + 9]`
        1 | 2 | 25 | 26 => anim_frame >= first + 9 && anim_frame <= last + 9,
        // Uncomboable attacks:
        // - `3..=7`: Handgun reload, Shotgun, Shotgun reload, Rifle, Rifle reload
        // - `14`: Wooden Plank Heavy
        // - `17, 18`: Steel Pipe Overhead, Steel Pipe Lunge
        // - `19..=24`: Great Knife (all 4), Chainsaw (both)
        // - `27`: Maria Revolver reload
        // - `30`: Maria Chinese Cleaver Heavy
        3..=7 | 14 | 17 | 18 | 19..=24 | 27 | 30 => false,
        // Hyper Spray (`8..=11`): `[last - 2 ..= last]`
        8..=11 => (anim_frame as i32) >= (last as i32 - 2) && anim_frame <= last,
        // Comboable light melee swings:
        // - `12, 13`: Wooden Plank light / combo
        // - `15, 16`: Steel Pipe swing / combo
        // - `28, 29`: Maria Chinese Cleaver light / combo
        12 | 13 | 15 | 16 | 28 | 29 => {
            (anim_frame >= last + 2 && anim_frame <= last + 4) || is_rebounding
        }
        // Default (`sh2pc.exe` `0x00544e70` default branch): `[first ..= last]`
        _ => anim_frame >= first && anim_frame <= last,
    }
}

/// Derives `(clip_length_frames, anim_speed_ps2)` directly from an [`crate::animation::AnimationClip`].
///
/// - `clip_length_frames`: `clip.frame_count().max(1) as f32` (`end_frame - start_frame + 1`).
/// - `anim_speed_ps2`: unsigned PS2 fixed-point speed magnitude (`2048.0 = 30.0 fps`,
///   `1536.0 = 22.5 fps`, `1024.0 = 15.0 fps`, `768.0 = 11.25 fps`, `512.0 = 7.5 fps`, etc.).
#[must_use]
pub fn clip_timing_for_clip(clip: crate::animation::AnimationClip) -> (f32, f32) {
    let frames = clip.frame_count().max(1) as f32;
    let abs_fps = clip.fps.abs();
    let speed_ps2 = if abs_fps > 0.0 {
        (abs_fps / PS2_BASE_FPS) * PS2_SPEED_UNIT_30FPS
    } else {
        PS2_SPEED_UNIT_30FPS
    };
    (frames, speed_ps2)
}

/// Resolves the authentic `(clip_length_frames, anim_speed_ps2)` pair for a player combat state
/// directly from the binary `_AnimeInfo` tables via [`resolve_player_combat_anim`].
///
/// - `clip_length_frames`: `clip.frame_count() as f32` (`end_frame - start_frame + 1`).
/// - `anim_speed_ps2`: unsigned PS2 fixed-point speed magnitude (`2048.0 = 30.0 fps`,
///   `1536.0 = 22.5 fps`, `1024.0 = 15.0 fps`, `768.0 = 11.25 fps`, `512.0 = 7.5 fps`, etc.).
#[must_use]
pub fn resolve_combat_clip_timing(
    weapon: WeaponGrip,
    mode: CombatMode,
    active_attack_id: Option<u32>,
    is_heavy: bool,
    shoulder_side: usize,
) -> (f32, f32) {
    let Some(cmd) =
        resolve_player_combat_anim(weapon, mode, active_attack_id, is_heavy, shoulder_side)
    else {
        return (1.0, PS2_SPEED_UNIT_30FPS);
    };
    clip_timing_for_clip(cmd.clip)
}
