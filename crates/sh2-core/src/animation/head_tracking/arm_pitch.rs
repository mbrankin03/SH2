//! Procedural upper-arm & shoulder pitch rotation toward combat aim targets matching
//! `SLUS_202.28` `PlayerCheckBothArmsAngle` (`0x00109260`, `Chacter/m3_play.c:1592-1641`),
//! `sh2pc.exe` `FUN_00535e40` (`0x00535e40`, `sh2pc_00530000.c:2740-2803`), and
//! `shCharacterAnimeReconstruct` (`0x00100b10`, `Chacter/anime.c:584-592` / `sh2pc_00550000.c:1099-1110`).
//!
//! # Ground Truth Summary
//! - **Pitch equation (`m3_play.c:1602-1613`, `sh2pc_00530000.c:2764-2777`):**
//!   - Horizontal distance `horiz = hypot(target.x - player.x, target.z - player.z)`.
//!   - Vertical delta `dy = target_aim_y - (player.y - 800.0)` (world `+Y` down; `-800.0` mm is shoulder height).
//!   - Desired X-axis pitch = `-atan2(dy, horiz)` wrapped to `[-PI, +PI]`.
//! - **Clamps & slew speed (`m3_play.c:1618-1628`, `sh2pc_00530000.c:2779-2791`):**
//!   - Weapon 3 (`DAT_003c8408 == 3`): clamped to `[-0.8, +0.8]` rad (`0xbf4ccccd..0x3f4ccccd`).
//!   - Other eligible weapons (`1, 2, 4` on PS2; `1, 2, 3, 9` on PC): clamped to `[-1.0, +1.0]` rad (`0xbf800000..0x3f800000`).
//!   - Angular slew speed: `20.0` rad/s (`0x41a00000`) on PS2 `SLUS_202.28`, `30.0` rad/s (`0x41f00000`) on retail PC `sh2pc.exe`.
//! - **Target skeleton bones (`shCharacterAnimeReconstruct` `0x00100b10` L584-592 / `sh2pc_00550000.c:1099-1116`):**
//!   - Written to `param_1 + 0x240` (`shAnime3d` `+0x50` = `puVar13 + 0x14`, X-axis Euler `[pitch, 0.0, 0.0]`).
//!   - `PlayerGetJamesWeapon() == 3`: applied via `shCharacterAnimePartsControl` (`0x00100a40`) to bones `[8, 9, 10]`.
//!   - `PlayerGetJamesWeapon() == 1`: applied via `shCharacterAnimePartsControl` (`0x00100a40`) to bones `[27, 28]` (`0x1b, 0x1c`).
//!   - `PlayerGetJamesWeapon() == 9` (retail PC Maria Revolver, `sh2pc_00550000.c:1112-1115`): applied to bones `[21, 23]` (`0x15, 0x17`).

use glam::Vec3;

use super::pose::{apply_bone_yaw_pitch, apply_pose_bone_yaw_pitch};
use super::{close_to_angle_target, wrap_angle_pi};

/// Shoulder/chest height offset relative to James's feet in world mm (`+Y` down: `pos.y - 800.0`;
/// `PlayerCheckBothArmsAngle` `0x00109260`, `Chacter/m3_play.c:1606`).
pub const ARM_PITCH_SHOULDER_Y_OFFSET_MM: f32 = -800.0;

/// Default upper-arm pitch clamp magnitude in radians (`[-1.0, +1.0]`, `0xbf800000..0x3f800000`;
/// `PlayerCheckBothArmsAngle` `0x00109260:1627` / `sh2pc.exe` `0x00535e40:2788-2789`).
pub const ARM_PITCH_CLAMP_DEFAULT_RAD: f32 = 1.0;

/// Weapon 3 upper-arm pitch clamp magnitude in radians (`[-0.8, +0.8]`, `0xbf4ccccd..0x3f4ccccd`;
/// `PlayerCheckBothArmsAngle` `0x00109260:1623` / `sh2pc.exe` `0x00535e40:2784-2785`).
pub const ARM_PITCH_CLAMP_WEAPON3_RAD: f32 = 0.8;

/// Retail PC `sh2pc.exe` (`0x00535e40:2791`) upper-arm pitch slew speed (`0x41f00000` = `30.0` rad/s).
pub const ARM_PITCH_SLEW_SPEED_PC: f32 = 30.0;

/// PS2 prototype `SLUS_202.28` (`0x00109260:1623,1627`) upper-arm pitch slew speed (`0x41a00000` = `20.0` rad/s).
pub const ARM_PITCH_SLEW_SPEED_PS2: f32 = 20.0;

/// Weapon 2 high-aim elevation tier threshold (`> 0.2` rad -> tier `2`; `m3_play.c:1630-1631`).
pub const ARM_PITCH_TIER_HIGH_RAD: f32 = 0.2;

/// Weapon 2 low-aim elevation tier threshold (`< -0.5` rad -> tier `0`; `m3_play.c:1633-1634`).
pub const ARM_PITCH_TIER_LOW_RAD: f32 = -0.5;

/// Skeleton bones receiving `shCharacterAnimePartsControl(puVar13 + 0x14)` when
/// `PlayerGetJamesWeapon() == 3` (`shCharacterAnimeReconstruct` `0x00100b10:585-588`).
pub const ARM_PITCH_BONES_WEAPON3: &[usize] = &[8, 9, 10];

/// Skeleton bones receiving `shCharacterAnimePartsControl(puVar13 + 0x14)` when
/// `PlayerGetJamesWeapon() == 1` (`shCharacterAnimeReconstruct` `0x00100b10:590-592`, `0x1b, 0x1c`).
pub const ARM_PITCH_BONES_WEAPON1: &[usize] = &[27, 28];

/// Skeleton bones receiving `FUN_005503c0(param_1 + 0x13)` when `FUN_0053b5d0() == 9`
/// (retail PC Born From a Wish Maria Revolver; `sh2pc.exe` `sh2pc_00550000.c:1112-1115`, `0x15, 0x17`).
pub const ARM_PITCH_BONES_WEAPON9: &[usize] = &[21, 23];

/// Returns the skeleton bone indices rotated by `param_1 + 0x240` (`puVar13 + 0x14`) in
/// `shCharacterAnimeReconstruct` (`0x00100b10:584-592` / `sh2pc_00550000.c:1099-1116`).
#[inline]
#[must_use]
pub const fn arm_pitch_bones_for_weapon(weapon_id: u8) -> &'static [usize] {
    match weapon_id {
        3 => ARM_PITCH_BONES_WEAPON3,
        1 => ARM_PITCH_BONES_WEAPON1,
        9 => ARM_PITCH_BONES_WEAPON9,
        _ => &[],
    }
}

/// Computes the raw desired upper-arm pitch angle in radians matching
/// `PlayerCheckBothArmsAngle` (`0x00109260:1602-1613` / `sh2pc.exe` `0x00535e40:2764-2777`).
///
/// World coordinates use `+Y` downward: a target above James's shoulder (`player_feet_pos.y - 800.0`)
/// yields a positive pitch angle (`> 0.0`).
#[inline]
#[must_use]
pub fn compute_desired_arm_pitch(player_feet_pos: Vec3, target_aim_pos: Vec3) -> f32 {
    let dx = target_aim_pos.x - player_feet_pos.x;
    let dz = target_aim_pos.z - player_feet_pos.z;
    let horiz = (dx * dx + dz * dz).sqrt();
    let shoulder_y = player_feet_pos.y + ARM_PITCH_SHOULDER_Y_OFFSET_MM;
    let dy = target_aim_pos.y - shoulder_y;
    wrap_angle_pi(-dy.atan2(horiz))
}

/// Stateful procedural upper-arm pitch tracker (`PlayerCheckBothArmsAngle` `0x00109260`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BothArmsPitchTracker {
    /// Current smoothed X-axis arm pitch (`param_1 + 0x240`, radians).
    pub pitch_rad: f32,
    /// Previous-tick arm pitch for sub-frame interpolation.
    pub prev_pitch_rad: f32,
    /// Discrete weapon-2 elevation tier (`DAT_003c83b5`: `0` = low, `1` = mid, `2` = high).
    pub elevation_tier: u8,
    /// Optional manual vertical aim pitch override in radians (positive = aim up, `-Y` in world
    /// space) driven by `-first_person.look_pitch` when `ControlOptions::enable_modern_fps_aiming`
    /// is enabled (`SH2-312`). Always clamped to the exact PS2 `PlayerCheckBothArmsAngle`
    /// (`SLUS_202.28` `0x00109260`, `Chacter/m3_play.c:1618-1628`) bounds (`±0.8` rad for weapon 3,
    /// `±1.0` rad for other eligible weapons).
    pub manual_pitch_override: Option<f32>,
}

impl BothArmsPitchTracker {
    /// Steps arm pitch toward `target_aim_pos` (or `0.0` when `None` or not aiming/attacking).
    ///
    /// Matches `PlayerCheckBothArmsAngle` (`SLUS_202.28` `0x00109260` / `sh2pc.exe` `0x00535e40`).
    pub fn step(
        &mut self,
        player_feet_pos: Vec3,
        target_aim_pos: Option<Vec3>,
        weapon_id: u8,
        aiming_or_attacking: bool,
        dt: f32,
    ) {
        self.prev_pitch_rad = self.pitch_rad;

        let weapon_eligible = matches!(weapon_id, 1..=4 | 9);
        let desired = if aiming_or_attacking && weapon_eligible {
            self.manual_pitch_override
                .or_else(|| target_aim_pos.map(|t| compute_desired_arm_pitch(player_feet_pos, t)))
                .unwrap_or(0.0)
        } else {
            0.0
        };

        let clamp_rad = if weapon_id == 3 {
            ARM_PITCH_CLAMP_WEAPON3_RAD
        } else {
            ARM_PITCH_CLAMP_DEFAULT_RAD
        };

        self.pitch_rad = close_to_angle_target(
            desired,
            -clamp_rad,
            clamp_rad,
            ARM_PITCH_SLEW_SPEED_PC,
            self.pitch_rad,
            dt,
        );

        if weapon_id == 2 {
            self.elevation_tier = if desired > ARM_PITCH_TIER_HIGH_RAD {
                2
            } else if desired < ARM_PITCH_TIER_LOW_RAD {
                0
            } else {
                1
            };
        }
    }

    /// Applies the smoothed X-axis upper-arm pitch to local bone matrices `locals` for `weapon_id`
    /// (`shCharacterAnimeReconstruct` `0x00100b10:584-592` -> `shCharacterAnimePartsControl` `0x00100a40`).
    pub fn apply_to_locals(&self, locals: &mut [[[f32; 4]; 4]], weapon_id: u8, alpha: f32) {
        let t = alpha.clamp(0.0, 1.0);
        let pitch = self.prev_pitch_rad + (self.pitch_rad - self.prev_pitch_rad) * t;
        if pitch.abs() < 1e-5 {
            return;
        }
        for &bone_idx in arm_pitch_bones_for_weapon(weapon_id) {
            apply_bone_yaw_pitch(locals, bone_idx, 0.0, pitch);
        }
    }

    /// Applies the smoothed X-axis upper-arm pitch to evaluated model-space matrices `pose_world`
    /// for `weapon_id`, propagating each rotated bone's pivot transform to its descendants.
    pub fn apply_to_pose(
        &self,
        pose_world: &mut [[[f32; 4]; 4]],
        parents: &[u8],
        weapon_id: u8,
        alpha: f32,
    ) {
        let t = alpha.clamp(0.0, 1.0);
        let pitch = self.prev_pitch_rad + (self.pitch_rad - self.prev_pitch_rad) * t;
        if pitch.abs() < 1e-5 {
            return;
        }
        for &bone_idx in arm_pitch_bones_for_weapon(weapon_id) {
            apply_pose_bone_yaw_pitch(pose_world, parents, bone_idx, 0.0, pitch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arm_pitch_clamps_and_bones_match_decomp() {
        let feet = Vec3::new(0.0, 0.0, 0.0);
        // Target 1000 mm forward, 1000 mm above shoulder (-1800 mm in +Y down) -> +45 deg = +pi/4
        let high_target = Vec3::new(0.0, -1800.0, 1000.0);
        let desired = compute_desired_arm_pitch(feet, high_target);
        assert!((desired - std::f32::consts::FRAC_PI_4).abs() < 1e-4);

        // Extreme high target clamps to +0.8 for weapon 3 and +1.0 for weapon 1.
        let extreme = Vec3::new(0.0, -10_000.0, 100.0);
        let mut t3 = BothArmsPitchTracker::default();
        t3.step(feet, Some(extreme), 3, true, 1.0);
        assert!((t3.pitch_rad - ARM_PITCH_CLAMP_WEAPON3_RAD).abs() < 1e-5);

        let mut t1 = BothArmsPitchTracker::default();
        t1.step(feet, Some(extreme), 1, true, 1.0);
        assert!((t1.pitch_rad - ARM_PITCH_CLAMP_DEFAULT_RAD).abs() < 1e-5);

        assert_eq!(arm_pitch_bones_for_weapon(3), &[8, 9, 10]);
        assert_eq!(arm_pitch_bones_for_weapon(1), &[27, 28]);
        assert_eq!(arm_pitch_bones_for_weapon(9), &[21, 23]);
    }

    #[test]
    fn arm_pitch_applies_x_rotation_to_weapon_bones() {
        let mut locals = vec![
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ];
            32
        ];
        let tracker = BothArmsPitchTracker {
            pitch_rad: 0.5,
            prev_pitch_rad: 0.5,
            ..Default::default()
        };
        tracker.apply_to_locals(&mut locals, 1, 1.0);

        // Bones 27 and 28 rotated around X; bone 8 untouched for weapon 1.
        assert!((locals[27][1][1] - 0.5f32.cos()).abs() < 1e-5);
        assert!((locals[28][1][1] - 0.5f32.cos()).abs() < 1e-5);
        assert!((locals[8][1][1] - 1.0).abs() < 1e-6);
    }
}
