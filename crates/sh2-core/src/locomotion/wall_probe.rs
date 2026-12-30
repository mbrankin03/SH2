//! Pure forward wall-probe helper invoking [`player_check_straight_line_with_len`] for live
//! locomotion input builders (`SH2-482`).
//!
//! # Ground Truth
//! - `SLUS_202.28` `Chacter/m3_play.c`: `PlayerCheckStraightLine` (`0x00110890`).
//! - `SLUS_202.28` `Chacter/m3_play_2d.c`: `PlayerUpdateStatusLower2D` (`0x00113470:1419-1425, 1526, 1570`).
//! - `SLUS_202.28` `Chacter/m3_play_3d.c`: `PlayerUpdateStatusLower3D` (`0x0011a430:2416-2462, 2564, 2608`).
//! - `sh2pc.exe` `FUN_005353c0` (`0x005353c0`, `sh2pc_00530000.c:2405`): `*(player + 0xa0) = pos.y - 830.0`.
//! - `sh2pc.exe` `FUN_00536dd0` (`0x00536dd0`, `sh2pc_00530000.c:3291-3330`):
//!   - Forward ray length: `750.0` mm (`0x443b8000`) for playable Maria (`0x10e`), `900.0` mm (`0x44610000`) for James.
//!   - Writes `*(player + 0x160)` (`wall_head_hit`, `*(player + 400)` in `SLUS_202.28`),
//!     `_DAT_01fb7cc8` (`wall_normal_dot`, `_DAT_003c7f34`), and `DAT_01fb8109` (`wall_ahead`, `DAT_003c8405`
//!     when `hit_xz_dist < 250.0` mm).
//! - `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0:5051-5055`) & `FUN_0054e4a0` (`0x0054e4a0:7796-7800`):
//!   - Retail PC additionally gates `WallF` entry behind `DAT_01dbbff4 >= 3` (Action Difficulty `Hard`,
//!     `0x5484c8` / `0x54e6d8`), whereas `SLUS_202.28` has no difficulty gate.

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;

use crate::collision::{
    player_check_straight_line_with_len, CollisionWorld, PLAYER_STRAIGHT_LINE_LEN_MARIA_MM,
    PLAYER_STRAIGHT_LINE_LEN_MM,
};

use super::control_2d::STICK_2D_ACTIVE_EPSILON;
use super::tables::LocomotionState;
use super::wrap_angle;

/// Horizontal eye-height probe Y offset in PS2 mm (`+Y` down) relative to player feet.
///
/// Ground truth: `sh2pc.exe` `FUN_005353c0` (`0x005353c0`, `sh2pc_00530000.c:2405`):
/// `*(float *)(player + 0xa0) = *(float *)(player + 0x20) - 830.0`.
///
/// Drift note: `SLUS_202.28` `PlayerSetHitColumn` (`0x00108260`, `m3_play.c:1174-1175`) populated
/// `*(player + 0xa4)` from `GetPlayerPartsWorldMatrix(..., 0x14)`.
pub const PLAYER_STRAIGHT_LINE_HEAD_Y_OFFSET_MM: f32 = -830.0;

/// Live wall-probe results forwarded into [`super::LocomotionInput`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LocomotionWallProbe {
    /// `true` when `hit_xz_dist < 250.0` mm (`DAT_003c8405` / `DAT_01fb8109`), blocking sprint entry.
    pub wall_ahead: bool,
    /// `true` when the horizontal head-height ray hit a wall (`*(player + 400)` / `*(player + 0x160)`).
    pub wall_head_hit: bool,
    /// Dot product of normalized sloped forward ray with hit wall normal (`_DAT_003c7f34` / `_DAT_01fb7cc8`).
    pub wall_normal_dot: f32,
}

/// Parameters describing the current tick's pending locomotion input for [`probe_locomotion_wall`].
#[derive(Debug, Clone, Copy)]
pub struct WallProbeQuery {
    /// Player world position in PS2 mm (`+Y` down).
    pub player_pos: Vec3,
    /// Player facing yaw in radians.
    pub player_yaw: f32,
    /// Camera yaw in radians used to orient 2D directional movement (`!is_tank`).
    pub camera_yaw: f32,
    /// Stick X axis (`[-1.0, 1.0]`).
    pub stick_x: f32,
    /// Stick Y axis (`[-1.0, 1.0]`).
    pub stick_y: f32,
    /// Digital left-strafe intent (used in 3D tank mode).
    pub strafe_left: bool,
    /// Digital right-strafe intent (used in 3D tank mode).
    pub strafe_right: bool,
    /// `true` for 3D/Tank controls, `false` for 2D/camera-relative controls.
    pub is_tank: bool,
    /// `true` for playable Maria (`0x10e`, uses `750.0` mm ray length per `FUN_00536dd0`).
    pub is_playable_maria: bool,
    /// Previous tick's active locomotion state.
    pub current_state: LocomotionState,
    /// Previous tick's locomotion direction offset relative to facing yaw (radians).
    pub current_direction_offset: f32,
}

/// Casts `PlayerCheckStraightLine` (`SLUS_202.28` `0x00110890` / `sh2pc.exe` `FUN_00536dd0`
/// `0x00536dd0`) against `world` using the exact heading, `head_y` (`pos.y - 830.0`), and character
/// ray length (`750.0` mm Maria / `900.0` mm James).
///
/// Heading note: in 2D mode (`!is_tank`), passes `camera_yaw + stick_angle` directly when the
/// stick is active (matching `PlayerUpdateStatusLower2D` `0x00113470:1425`, avoiding the prototype's
/// fixed world-axis `±PI/2` literal at `0x00113470:1526,1570` so free-orbit/FPS strafe probes align
/// with the active camera yaw).
pub fn probe_locomotion_wall(world: &CollisionWorld, query: WallProbeQuery) -> LocomotionWallProbe {
    let head_y = query.player_pos.y + PLAYER_STRAIGHT_LINE_HEAD_Y_OFFSET_MM;
    let ray_len_mm = if query.is_playable_maria {
        PLAYER_STRAIGHT_LINE_LEN_MARIA_MM
    } else {
        PLAYER_STRAIGHT_LINE_LEN_MM
    };

    let (angle_offset, is_2d_control) = if query.is_tank {
        let offset = if query.stick_y > STICK_2D_ACTIVE_EPSILON {
            if matches!(
                query.current_state,
                LocomotionState::Walk
                    | LocomotionState::Run1
                    | LocomotionState::Run2
                    | LocomotionState::Run3
                    | LocomotionState::StrafeLeftWalk
                    | LocomotionState::StrafeRightWalk
                    | LocomotionState::StrafeLeftRun
                    | LocomotionState::StrafeRightRun
            ) {
                query.current_direction_offset
            } else {
                0.0
            }
        } else if query.strafe_left && !query.strafe_right {
            if matches!(
                query.current_state,
                LocomotionState::Walk
                    | LocomotionState::StrafeLeftWalk
                    | LocomotionState::Run1
                    | LocomotionState::Run2
                    | LocomotionState::Run3
                    | LocomotionState::StrafeLeftRun
            ) {
                query.current_direction_offset
            } else {
                -FRAC_PI_2
            }
        } else if query.strafe_right && !query.strafe_left {
            if matches!(
                query.current_state,
                LocomotionState::Walk
                    | LocomotionState::StrafeRightWalk
                    | LocomotionState::Run1
                    | LocomotionState::Run2
                    | LocomotionState::Run3
                    | LocomotionState::StrafeRightRun
            ) {
                query.current_direction_offset
            } else {
                FRAC_PI_2
            }
        } else {
            query.current_direction_offset
        };
        (offset, false)
    } else {
        let mag = (query.stick_x * query.stick_x + query.stick_y * query.stick_y).sqrt();
        let world_angle = if mag >= STICK_2D_ACTIVE_EPSILON {
            wrap_angle(query.camera_yaw + query.stick_x.atan2(query.stick_y))
        } else {
            query.player_yaw
        };
        (world_angle, true)
    };

    let res = player_check_straight_line_with_len(
        world,
        query.player_pos,
        head_y,
        query.player_yaw,
        angle_offset,
        is_2d_control,
        ray_len_mm,
        None,
    );

    LocomotionWallProbe {
        wall_ahead: res.wall_ahead,
        wall_head_hit: res.head_hit.is_some(),
        wall_normal_dot: res.normal_dot,
    }
}

impl crate::simulation::SimulationCore {
    /// Returns `true` when the active non-looping lower-body animation clip for `WallF` or `Fall`
    /// has finished (`shCharacterAnimeIsEnd` / `(_DAT_003c7f70 & 1)` / `(DAT_01fb7d0c & 1)`),
    /// matching `lower_wall_f_3d` (`0x0011a170`), `lower_wall_f_2d` (`0x001132c0`), and `lower_fall`
    /// (`0x0021f5c0`) so `WallF`/`Fall` exit cleanly back to `Stand` in live gameplay (`SH2-482`).
    #[inline]
    pub(crate) fn is_lower_state_anim_finished(&self) -> bool {
        use crate::animation::AnimationStateKind;
        matches!(
            (self.locomotion.state, self.animation.state()),
            (LocomotionState::WallF, AnimationStateKind::WallF)
                | (LocomotionState::Fall, AnimationStateKind::Fall)
        ) && self.animation.is_clip_finished()
    }

    /// Invokes [`probe_locomotion_wall`] against `self.collision` for a pending camera-bridge
    /// [`super::LocomotionInput`] builder (`SH2-482`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn probe_locomotion_wall_for_tick(
        &self,
        camera_yaw: f32,
        stick_x: f32,
        stick_y: f32,
        strafe_left: bool,
        strafe_right: bool,
        is_tank: bool,
        is_playable_maria: bool,
    ) -> LocomotionWallProbe {
        let effective_camera_yaw = if !is_tank && self.locomotion.control_2d.latched {
            self.locomotion.control_2d.active_read_yaw()
        } else {
            camera_yaw
        };
        probe_locomotion_wall(
            &self.collision,
            WallProbeQuery {
                player_pos: self.scenario.player_position,
                player_yaw: self.scenario.player_yaw,
                camera_yaw: effective_camera_yaw,
                stick_x,
                stick_y,
                strafe_left,
                strafe_right,
                is_tank,
                is_playable_maria,
                current_state: self.locomotion.state,
                current_direction_offset: self.locomotion.direction_offset,
            },
        )
    }
}
