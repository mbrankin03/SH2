//! SH2:EE (Enhanced Edition) and PS2 timing constants for decoupled 60 FPS gameplay
//! and high-refresh rate (120–240 Hz+) sub-frame interpolation.
//!
//! Ground truth references:
//! - `Silent-Hill-2-Enhancements/Patches/SixtyFPSPatch.cpp`
//! - `Silent-Hill-2-Enhancements/Patches/RowboatAnimation.cpp`
//! - `Silent-Hill-2-Enhancements/Patches/RowboatFix.cpp`
//! - `Silent-Hill-2-Enhancements/Patches/WaterMoveSpeed.cpp`
//! - Original PS2 frame rate base: 30 FPS / 60 Hz field timing.

use glam::{Quat, Vec3};

/// Timing constants and scaling coefficients applied during 60 Hz simulation updates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimingConstants {
    /// Water surface animation step per tick (original SH2:EE WaterOvrd = 0.0166665f).
    pub water_anim_step: f32,
    /// Low health red aura pulsation rate per tick (SH2:EE LowHealthOvrd = 0.0166665f).
    pub low_health_flash_rate: f32,
    /// Staircase flames lighting variation rate (SH2:EE StaircaseLightingOvrd = 0.00027777222565f).
    pub staircase_flames_rate: f32,
    /// Water draining step lowering rate (SH2:EE WaterLowOvrd = 20.0f).
    pub water_drain_rate: f32,
    /// Water filling step rising rate (SH2:EE WaterRisOvrd = 5.333333492f).
    pub water_rise_rate: f32,
    /// Bug room dying-flashlight linear battery drain per 60 Hz tick (`sh2pc.exe` `FUN_0050aa60`
    /// `0x0050aa60`: `0.18666667f` at 30 Hz; SH2:EE `BugRoomFlashlightOvrd = 0.093333332985f` at 60 Hz).
    pub bug_room_flashlight_rate: f32,
    /// Flashlight click/toggle cycle delay in ticks (SH2:EE FlashlightOnOvrd = 0x78 = 120 ticks at 60 Hz).
    pub flashlight_toggle_ticks: u16,
    /// Motion blur accumulation weight (SH2:EE MotionBlurOvrd = 0.125f for 60 FPS).
    pub motion_blur_factor: f32,
    /// Fog horizontal/vertical particle drift speed multiplier (halved for 60 FPS tick decoupled rate).
    pub fog_animation_rate: f32,
    /// Ejected bullet shell physics falling rate multiplier (doubled for 60 FPS).
    pub bullet_shell_rate: f32,
    /// Toluca lake rowboat physics propulsion factor per stroke at 60 Hz.
    pub boat_rowing_impulse: f32,
    /// Flashlight angular smoothing factor per 60 Hz tick (`SLUS_202.28` `close_to_angle_target`
    /// `0x00111160`, `Chacter/m3_play.c:4544-4545, 5664`: `30.0 / (3.0915928 * 60.0) = 0.16172895`).
    pub flashlight_sweep_rate: f32,
}

impl Default for TimingConstants {
    fn default() -> Self {
        Self {
            water_anim_step: 0.0166665,
            low_health_flash_rate: 0.0166665,
            staircase_flames_rate: 0.00027777223,
            water_drain_rate: 20.0,
            water_rise_rate: 5.3333335,
            bug_room_flashlight_rate: 0.09333333,
            flashlight_toggle_ticks: 120,
            motion_blur_factor: 0.125,
            fog_animation_rate: 0.5,
            bullet_shell_rate: 2.0,
            boat_rowing_impulse: 1.0,
            flashlight_sweep_rate: 30.0 / (3.091_592_8 * 60.0),
        }
    }
}

impl TimingConstants {
    /// Computes deterministic fog flow time in seconds from elapsed 60 Hz `tick_counter`
    /// and sub-frame remainder `alpha` (`0.0..1.0`), invariant of render frame rate (30–240 Hz+).
    #[inline]
    pub fn deterministic_fog_time(&self, tick_counter: u64, alpha: f32) -> f32 {
        let sim_seconds = (tick_counter as f64 + alpha.clamp(0.0, 1.0) as f64) / 60.0;
        (sim_seconds * self.fog_animation_rate as f64 * 2.0) as f32
    }
}

/// Shortest-arc angle interpolation in radians on $[-\pi, \pi]$.
#[inline]
pub fn lerp_angle_shortest(a: f32, b: f32, alpha: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut diff = (b - a) % two_pi;
    if diff > std::f32::consts::PI {
        diff -= two_pi;
    } else if diff < -std::f32::consts::PI {
        diff += two_pi;
    }
    a + diff * alpha.clamp(0.0, 1.0)
}

/// Deterministic 60 Hz pocket flashlight sweep and toggle controller (`sh2_JmsSpot_Man.c`).
///
/// Decouples flashlight beam sweep inertia, chest pocket offset, and Bug Room battery flicker
/// oscillation from render framerate, providing sub-frame Slerp interpolation at 120–240 Hz+.
#[derive(Debug, Clone, Copy)]
pub struct FlashlightSweepState {
    /// Previous 60 Hz tick flashlight origin in world space.
    pub prev_origin: Vec3,
    /// Current 60 Hz tick flashlight origin in world space.
    pub curr_origin: Vec3,
    /// Previous 60 Hz tick beam orientation quaternion.
    pub prev_orientation: Quat,
    /// Current 60 Hz tick beam orientation quaternion.
    pub curr_orientation: Quat,
    /// Smoothed flashlight yaw angle in radians.
    pub beam_yaw: f32,
    /// Smoothed flashlight pitch angle in radians.
    pub beam_pitch: f32,
    /// Bug room dying-flashlight battery intensity (`sh2pc.exe` `FUN_0050aa60` `0x0050aa60`:
    /// drains from `7.0` down to `< 0.002` by `bug_room_flashlight_rate` per 60 Hz tick).
    pub bug_room_battery_intensity: f32,
    /// Set to `true` on the tick the Bug Room battery hits `< 0.002` and triggers `sh2gfw_ForceOff_JmsSPOT` (`0x0050a670`).
    pub bug_room_forced_off: bool,
    /// Remaining toggle cooldown ticks (`FlashlightOnOvrd = 120` ticks at 60 Hz during battery replacement).
    pub toggle_cooldown_ticks: u16,
}

impl Default for FlashlightSweepState {
    fn default() -> Self {
        Self::new(Vec3::ZERO, 0.0)
    }
}

impl FlashlightSweepState {
    /// James skeletal bone index for chest pocket flashlight (`SLUS_202.28`
    /// `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`, `Chacter/m3_play.c:4492-4494`:
    /// `for (iVar4 = 0; iVar4 < 3; iVar4++) puVar7 = *puVar7;` -> bone 3).
    pub const JAMES_CHEST_BONE_INDEX: usize = 3;
    /// Exact local-space pocket flashlight bulb offset in James bone 3 coordinates (PS2 mm)
    /// from `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` (`0x0010f0f0`, `Chacter/m3_play.c:4511-4513`)
    /// and `SLPM_123.45` (`Chacter/m3_play.c:3858-3860`): `(60.98, -78.37, 94.97)`.
    pub const JAMES_POCKET_LOCAL_OFFSET_MM: Vec3 = Vec3::new(60.98, -78.37, 94.97);
    /// Exact local-space chest spotlight target point in James bone 3 coordinates (PS2 mm)
    /// from `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` (`0x0010f0f0`, `Chacter/m3_play.c:4521-4523`):
    /// `(-9.0, -34.0, 1117.0)`.
    pub const JAMES_POCKET_TARGET_LOCAL_MM: Vec3 = Vec3::new(-9.0, -34.0, 1117.0);
    /// Non-skinned fallback chest pocket vertical offset in PS2 mm (`-Y` is up; exact `hhh_jms.mdl`
    /// `initial_matrices[3]` × `JAMES_POCKET_LOCAL_OFFSET_MM` = `(-78.37, -693.52, +46.44)`,
    /// `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`).
    pub const CHEST_HEIGHT_OFFSET: f32 = -693.52;
    /// Lateral left-breast pocket offset in SH2 world units (`+X` in James's local frame,
    /// `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`: `60.98` mm).
    pub const CHEST_LATERAL_OFFSET: f32 = 60.98;
    /// Forward offset from torso centerline in SH2 world units (`+Z` in James's local frame,
    /// `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`: `94.97` mm).
    pub const CHEST_FORWARD_OFFSET: f32 = 94.97;
    /// Exact local downward beam pitch (`-atan2(44.37, hypot(-69.98, 1022.03)) = -0.04328535` rad
    /// around `+X`, so `rot * Vec3::Z` yields `+Y` downward in PS2 Y-down space) derived from
    /// `JAMES_POCKET_LOCAL_OFFSET_MM` -> `JAMES_POCKET_TARGET_LOCAL_MM` (`SLUS_202.28` `0x0010f0f0`).
    pub const BASE_BEAM_PITCH: f32 = -0.043_285_35;
    /// Initial/reset Bug Room flashlight battery intensity (`SLUS_202.28` `sh2gfw_ALLInit_SpotMan`
    /// `0x0028e0b0`: `0x40e00000` = `7.0`; `sh2pc.exe` `FUN_0050aa60` `0x0050aa60:7080`).
    pub const BUG_ROOM_BATTERY_MAX_INTENSITY: f32 = 7.0;
    /// Bug Room flashlight battery cutoff intensity (`sh2pc.exe` `FUN_0050aa60` `0x0050aa60:7074`: `0.002`).
    pub const BUG_ROOM_BATTERY_CUTOFF_INTENSITY: f32 = 0.002;
    /// Primary hand-held flashlight actor kind ID (`i_j_light_pos`, `SLUS_202.28`
    /// `shGetJamesLightPos_Calc_Hand` `0x0010f840`, `Chacter/m3_play.c:4676`; `sh2pc.exe`
    /// `FUN_00536b90` `0x00536b9d`, `push 0x418`, imm32 `0x00536b9e`).
    pub const HAND_FLASHLIGHT_CHARA_ID: u16 = 0x0418;
    /// Fallback hand-held flashlight actor kind ID (`SLUS_202.28` `shGetJamesLightPos_Calc_Hand`
    /// `0x0010f840`, `Chacter/m3_play.c:4678`; `sh2pc.exe` `FUN_00536b90` `0x00536bb0`, `push 0x705`,
    /// imm32 `0x00536bb1`).
    pub const HAND_FLASHLIGHT_FALLBACK_CHARA_ID: u16 = 0x0705;
    /// Local-space bulb origin on `i_j_light.mdl` bone `0` in PS2 mm (`(-15.0, 0.0, 13.0)`),
    /// identical in `SLUS_202.28` `shGetJamesLightPos_Calc_Hand` (`0x0010f840`,
    /// `Chacter/m3_play.c:4710-4713`: `0xc1700000, 0x0, 0x41500000`) and retail PC `sh2pc.exe`
    /// `FUN_00536b90` (`0x00536c19..0x00536c33`).
    ///
    /// Prototype-vs-prototype drift: `SLPM_123.45` (E3 2001, `0x001102b0`,
    /// `0x0025d540..0x0025d550`) used `(-1.0, -16.0, 15.0)`.
    pub const JAMES_HAND_LIGHT_LOCAL_ORIGIN_MM: Vec3 = Vec3::new(-15.0, 0.0, 13.0);
    /// Local-space beam target on `i_j_light.mdl` bone `0` in PS2 mm (`(0.0, 0.0, 500.0)`),
    /// identical in `SLUS_202.28` (`xv$3210` `0x003c7ed0` BSS `0.0`, `yv$3211` `0x003c7ed8` BSS
    /// `0.0`, `zv$3212` `0x002a8e00` `500.0`) and retail PC `sh2pc.exe` `FUN_00536b90`
    /// (`DAT_01d7f580` BSS `0.0`, `DAT_01d7f584` BSS `0.0`, `DAT_008ba4a4` `500.0`).
    ///
    /// Prototype-vs-prototype drift: `SLPM_123.45` (E3 2001, `0x001102b0`,
    /// `0x0025d558..0x0025d568`) used `(-1.0, -16.0, 515.0)`.
    pub const JAMES_HAND_LIGHT_LOCAL_TARGET_MM: Vec3 = Vec3::new(0.0, 0.0, 500.0);

    /// Returns `true` when `kind_id` matches the hand-held cutscene flashlight actor
    /// (`0x0418` `i_j_light_pos` or fallback `0x0705`, `SLUS_202.28` `0x0010f840` / `sh2pc.exe`
    /// `FUN_00536b90`).
    #[inline]
    #[must_use]
    pub const fn is_hand_flashlight_kind_id(kind_id: u16) -> bool {
        matches!(
            kind_id,
            Self::HAND_FLASHLIGHT_CHARA_ID | Self::HAND_FLASHLIGHT_FALLBACK_CHARA_ID
        )
    }

    /// Evaluates exact `SLUS_202.28` `shGetJamesLightPos_Calc_Hand` (`0x0010f840`,
    /// `Chacter/m3_play.c:4676-4737`) / retail PC `sh2pc.exe` `FUN_00536b90` (`0x00536b90`)
    /// from the animated row-major `world_mat * bone0` matrix of `i_j_light_pos` (`0x0418`/`0x0705`).
    ///
    /// Returns `(bulb_origin_world_mm, unit_beam_dir_world)`.
    #[inline]
    #[must_use]
    pub fn compute_hand_light_ray(world_bone0_row_major: &[[f32; 4]; 4]) -> (Vec3, Vec3) {
        let apply = |v: Vec3| -> Vec3 {
            Vec3::new(
                world_bone0_row_major[0][0] * v.x
                    + world_bone0_row_major[0][1] * v.y
                    + world_bone0_row_major[0][2] * v.z
                    + world_bone0_row_major[0][3],
                world_bone0_row_major[1][0] * v.x
                    + world_bone0_row_major[1][1] * v.y
                    + world_bone0_row_major[1][2] * v.z
                    + world_bone0_row_major[1][3],
                world_bone0_row_major[2][0] * v.x
                    + world_bone0_row_major[2][1] * v.y
                    + world_bone0_row_major[2][2] * v.z
                    + world_bone0_row_major[2][3],
            )
        };
        let origin = apply(Self::JAMES_HAND_LIGHT_LOCAL_ORIGIN_MM);
        let target = apply(Self::JAMES_HAND_LIGHT_LOCAL_TARGET_MM);
        let dir = (target - origin).normalize_or(Vec3::Z);
        (origin, dir)
    }

    /// Evaluates exact `SLUS_202.28` `shGetJamesLightPosOriginal` (`0x0010f0c0`) /
    /// `shGetJamesLightPos_Calc_Chest` (`0x0010f0f0`, `Chacter/m3_play.c:4511-4579`) from James's
    /// live world-space bone 3 (`JAMES_CHEST_BONE_INDEX`) position and 3×3 row-major rotation.
    ///
    /// Returns `(pocket_origin_world_mm, unit_beam_dir_world)`.
    #[inline]
    #[must_use]
    pub fn compute_chest_bone_light_original(
        bone3_world_pos: Vec3,
        bone3_world_rot: &[[f32; 3]; 3],
    ) -> (Vec3, Vec3) {
        let apply = |v: Vec3| -> Vec3 {
            Vec3::new(
                bone3_world_rot[0][0] * v.x
                    + bone3_world_rot[0][1] * v.y
                    + bone3_world_rot[0][2] * v.z,
                bone3_world_rot[1][0] * v.x
                    + bone3_world_rot[1][1] * v.y
                    + bone3_world_rot[1][2] * v.z,
                bone3_world_rot[2][0] * v.x
                    + bone3_world_rot[2][1] * v.y
                    + bone3_world_rot[2][2] * v.z,
            )
        };
        let origin = bone3_world_pos + apply(Self::JAMES_POCKET_LOCAL_OFFSET_MM);
        let target = bone3_world_pos + apply(Self::JAMES_POCKET_TARGET_LOCAL_MM);
        let dir = (target - origin).normalize_or(Vec3::Z);
        (origin, dir)
    }

    /// Creates a new flashlight sweep state aligned to the character's initial pose.
    pub fn new(player_position: Vec3, player_yaw: f32) -> Self {
        let origin = Self::compute_pocket_origin(player_position, player_yaw);
        let orient = Self::orientation_from_yaw_pitch(player_yaw, Self::BASE_BEAM_PITCH);
        Self {
            prev_origin: origin,
            curr_origin: origin,
            prev_orientation: orient,
            curr_orientation: orient,
            beam_yaw: player_yaw,
            beam_pitch: Self::BASE_BEAM_PITCH,
            bug_room_battery_intensity: Self::BUG_ROOM_BATTERY_MAX_INTENSITY,
            bug_room_forced_off: false,
            toggle_cooldown_ticks: 0,
        }
    }

    /// Computes the non-skinned fallback world-space left-breast pocket flashlight origin in PS2 mm.
    ///
    /// In `world_mat` (`+Z = (sin(yaw), 0, cos(yaw))`, `+Y = down`), James's left side is
    /// `(-cos(yaw), 0, sin(yaw))` matching bone 3's local `+X` in `hhh_jms.mdl` (`SH2-307`).
    #[inline]
    #[must_use]
    pub fn compute_pocket_origin(player_position: Vec3, yaw: f32) -> Vec3 {
        let (sy, cy) = yaw.sin_cos();
        player_position
            + Vec3::new(
                -cy * Self::CHEST_LATERAL_OFFSET + sy * Self::CHEST_FORWARD_OFFSET,
                Self::CHEST_HEIGHT_OFFSET,
                sy * Self::CHEST_LATERAL_OFFSET + cy * Self::CHEST_FORWARD_OFFSET,
            )
    }

    #[inline]
    fn orientation_from_yaw_pitch(yaw: f32, pitch: f32) -> Quat {
        Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0)
    }

    /// Snaps the flashlight beam immediately to the given character pose (e.g. room transition).
    pub fn reset(&mut self, player_position: Vec3, player_yaw: f32) {
        *self = Self::new(player_position, player_yaw);
    }

    /// Steps the flashlight sweep inertia and oscillation deterministically for one 60 Hz tick.
    pub fn tick(
        &mut self,
        player_position: Vec3,
        player_yaw: f32,
        in_bug_room: bool,
        constants: &TimingConstants,
    ) {
        self.prev_origin = self.curr_origin;
        self.prev_orientation = self.curr_orientation;

        if self.toggle_cooldown_ticks > 0 {
            self.toggle_cooldown_ticks -= 1;
        }

        // Smoothly sweep beam yaw toward player torso yaw at 60 Hz tick rate
        let sweep = constants.flashlight_sweep_rate.clamp(0.01, 1.0);
        self.beam_yaw = lerp_angle_shortest(self.beam_yaw, player_yaw, sweep);

        let target_pitch = Self::BASE_BEAM_PITCH;
        if in_bug_room {
            // Exact `sh2pc.exe` `FUN_0050aa60` (`0x0050aa60:7073-7082`): linear battery intensity
            // drain (`7.0 -> < 0.002`), resetting to `7.0` and triggering `sh2gfw_ForceOff_JmsSPOT`.
            self.bug_room_battery_intensity -= constants.bug_room_flashlight_rate;
            if self.bug_room_battery_intensity < Self::BUG_ROOM_BATTERY_CUTOFF_INTENSITY {
                self.bug_room_battery_intensity = Self::BUG_ROOM_BATTERY_MAX_INTENSITY;
                self.bug_room_forced_off = true;
            } else {
                self.bug_room_forced_off = false;
            }
        } else {
            self.bug_room_battery_intensity = Self::BUG_ROOM_BATTERY_MAX_INTENSITY;
            self.bug_room_forced_off = false;
        }
        self.beam_pitch += (target_pitch - self.beam_pitch) * sweep;

        self.curr_origin = Self::compute_pocket_origin(player_position, player_yaw);
        self.curr_orientation = Self::orientation_from_yaw_pitch(self.beam_yaw, self.beam_pitch);
    }

    /// Evaluates the sub-frame interpolated flashlight `(origin, unit_direction)` for `alpha` in `[0.0, 1.0]`.
    #[inline]
    pub fn interpolated_ray(&self, alpha: f32) -> (Vec3, Vec3) {
        let t = alpha.clamp(0.0, 1.0);
        let origin = self.prev_origin.lerp(self.curr_origin, t);
        let rot = self.prev_orientation.slerp(self.curr_orientation, t);
        let dir = (rot * Vec3::Z).normalize_or_zero();
        (origin, dir)
    }
}

pub use crate::boat::RowboatController;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_timing_constants() {
        let constants = TimingConstants::default();
        assert_eq!(constants.flashlight_toggle_ticks, 120);
        assert!((constants.motion_blur_factor - 0.125).abs() < f32::EPSILON);
        assert!((constants.fog_animation_rate - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn test_sh2_56_rowboat_flashlight_and_fog_tick_normalization() {
        let constants = TimingConstants::default();

        // 1. Fog time must depend purely on elapsed 60 Hz ticks + alpha, invariant of render FPS
        let fog_t_60 = constants.deterministic_fog_time(60, 0.0);
        let fog_t_half = constants.deterministic_fog_time(30, 0.5);
        assert!((fog_t_60 - 1.0).abs() < 1e-5);
        assert!((fog_t_half - (30.5 / 60.0)).abs() < 1e-5);

        // 2. Rowboat: Great Knife equipped must NOT slow rowing speed (`RowboatFix.cpp`),
        // and simultaneous forward+turn rowing must wrap cleanly at frame 0x4C = 76.0 (`RowboatAnimation.cpp`)
        let mut boat_normal = RowboatController::new(Vec3::ZERO, 0.0);
        let mut boat_great_knife = RowboatController::new(Vec3::ZERO, 0.0);
        for _ in 0..200 {
            boat_normal.tick(1.0, 0.5, false, &constants);
            boat_great_knife.tick(1.0, 0.5, true, &constants);
            assert!(
                boat_normal.oar_anim_frame <= RowboatController::MAX_OAR_STROKE_FRAME,
                "Oar frame {} exceeded 0x4C (76.0) cap!",
                boat_normal.oar_anim_frame
            );
        }
        assert_eq!(boat_normal.position, boat_great_knife.position);
        assert_eq!(boat_normal.yaw, boat_great_knife.yaw);
        assert!(boat_normal.position.length() > 100.0);

        // 3. Flashlight sweep: smoothly interpolates between 60 Hz ticks via Slerp
        let mut fl = FlashlightSweepState::new(Vec3::ZERO, 0.0);
        fl.tick(Vec3::new(0.0, 0.0, 50.0), 1.0, true, &constants);
        let (orig_0, dir_0) = fl.interpolated_ray(0.0);
        let (orig_half, dir_half) = fl.interpolated_ray(0.5);
        let (orig_1, dir_1) = fl.interpolated_ray(1.0);
        assert!((orig_half.z - 0.5 * (orig_0.z + orig_1.z)).abs() < 1e-3);
        assert!(dir_half.x > dir_0.x && dir_half.x < dir_1.x);
    }

    #[test]
    fn sh2_345_flashlight_sweep_pitch_and_bug_room_battery_drain_parity() {
        let constants = TimingConstants::default();
        // `SLUS_202.28` `close_to_angle_target` (`0x00111160`): 30 / (3.0915928 * 60)
        assert!((constants.flashlight_sweep_rate - 30.0 / (3.091_592_8 * 60.0)).abs() < 1e-6);
        // `hhh_jms.mdl` bone 3 rest-pose pocket Y
        assert!((FlashlightSweepState::CHEST_HEIGHT_OFFSET - (-693.52)).abs() < 1e-4);
        // Exact `-atan2(44.37, hypot(-69.98, 1022.03))` from `0x0010f0f0` pocket -> target
        let expected_pitch = -44.37_f32.atan2((-69.98_f32).hypot(1022.03));
        assert!((FlashlightSweepState::BASE_BEAM_PITCH - expected_pitch).abs() < 1e-6);

        // `sh2pc.exe` `FUN_0050aa60` (`0x0050aa60`): linear battery drain from 7.0 by 0.09333333
        // per 60 Hz tick without any sinusoidal pitch oscillation; hits < 0.002 on tick 75.
        let mut fl = FlashlightSweepState::new(Vec3::ZERO, 0.0);
        let initial_pitch = fl.beam_pitch;
        let mut forced_off_tick = None;
        for tick in 1..=80 {
            fl.tick(Vec3::ZERO, 0.0, true, &constants);
            assert!(
                (fl.beam_pitch - initial_pitch).abs() < 1e-6,
                "Bug room battery drain must not oscillate beam pitch"
            );
            if fl.bug_room_forced_off && forced_off_tick.is_none() {
                forced_off_tick = Some(tick);
            }
        }
        assert_eq!(forced_off_tick, Some(75));
    }

    #[test]
    fn sh2_425_hand_flashlight_ray_matches_slus_0010f840_and_sh2pc_00536b90() {
        assert!(FlashlightSweepState::is_hand_flashlight_kind_id(0x0418));
        assert!(FlashlightSweepState::is_hand_flashlight_kind_id(0x0705));
        assert!(!FlashlightSweepState::is_hand_flashlight_kind_id(0x0103));

        // Identity transform: origin = (-15, 0, 13), target = (0, 0, 500), delta = (15, 0, 487).
        let id = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let (orig, dir) = FlashlightSweepState::compute_hand_light_ray(&id);
        let expected_dir = Vec3::new(15.0, 0.0, 487.0).normalize();
        assert!((orig - Vec3::new(-15.0, 0.0, 13.0)).length() < 1e-4);
        assert!((dir - expected_dir).length() < 1e-6);

        // 180-degree Y rotation + translation (matching `edi_korosu_a` orientation convention).
        let t = Vec3::new(-59_944.62, -357.6032, 62_685.582);
        let rot_180_y = [
            [-1.0, 0.0, 0.0, t.x],
            [0.0, 1.0, 0.0, t.y],
            [0.0, 0.0, -1.0, t.z],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let (orig_r, dir_r) = FlashlightSweepState::compute_hand_light_ray(&rot_180_y);
        assert!((orig_r - (t + Vec3::new(15.0, 0.0, -13.0))).length() < 1e-3);
        let expected_dir_r = Vec3::new(-15.0, 0.0, -487.0).normalize();
        assert!((dir_r - expected_dir_r).length() < 1e-6);

        // 90-degree Z rotation + 90-degree Y rotation checks axis coupling without dropping components.
        let m = glam::Mat4::from_translation(Vec3::new(100.0, -200.0, 300.0))
            * glam::Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
            * glam::Mat4::from_rotation_x(-0.25);
        let row_major = m.transpose().to_cols_array_2d();
        let (orig_m, dir_m) = FlashlightSweepState::compute_hand_light_ray(&row_major);
        let exp_orig = m.transform_point3(Vec3::new(-15.0, 0.0, 13.0));
        let exp_tgt = m.transform_point3(Vec3::new(0.0, 0.0, 500.0));
        assert!((orig_m - exp_orig).length() < 1e-4);
        assert!((dir_m - (exp_tgt - exp_orig).normalize()).length() < 1e-6);
    }
}
