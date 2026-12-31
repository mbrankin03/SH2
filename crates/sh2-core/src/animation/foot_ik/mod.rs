//! Analytical 2-bone Foot IK on stairs and slopes (`SH2-85`).
//!
//! # Ground Truth & Binary References
//! - **`PlayerCheckFootLine` (`SLUS_202.28` `Chacter/m3_play.c` `0x001078f0`):**
//!   - Casts vertical floor probes from James's shin/knee bones (`0x0d = 13`, `0x0e = 14` in
//!     `hll_jms.mdl` / `hhh_jms.mdl`) using `clCheckHitEyesOnlyFloor` (`0x00138f10`) across
//!     `[foot_y - 250.0, foot_y + 750.0]` mm (`+Y` down).
//! - **`shGetJamesFootPos` (`SLUS_202.28` `Chacter/m3_play.c` `0x00110b60`):**
//!   - Reads James's ankle (`0x1a = 26`) and toe (`0x1e = 30`) world positions.
//! - **`MariaCheckFootLine` (`SLUS_202.28` `Chacter/m3_maria_sub.c` `0x002262f0`):**
//!   - Casts identical `[-250.0, +750.0]` mm `clCheckHitEyesOnlyFloor` probes from Maria's
//!     leg bones (`7`, `8` in `lll_mar.mdl`).
//! - **Native-Upgrade Gating (`AGENTS.md` Rule 3.4):**
//!   - Strictly gated behind `GameOptions::enable_foot_ik` (default `false` in `Ps2Authentic`
//!     and `Sh2ee`, `true` in `NativeEnhanced`) so 1:1 PS2 keyframed animations remain untouched
//!     when disabled.

mod math;
mod rigs;
#[cfg(test)]
mod tests;

pub(crate) use math::rotate_subtree_around;
pub use math::{
    clamped_normal_alignment, model_to_world_pos, solve_two_bone_ik_angles, world_to_model_dir,
};
pub use rigs::{is_enemy_foot_ik_active, FootIkRigSpec, LegChainSpec};

use glam::Vec3;

use crate::collision::{CollisionController, CollisionWorld};
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::contact_bvh::hybrid_ground_height;
use crate::presentation::StaticMapContactBvh;
use math::{bone_translation, solve_single_leg};

/// Upward floor-probe offset in SH2 world mm (`-250.0` along `+Y`-down,
/// `PlayerCheckFootLine` `0x001078f0` / `MariaCheckFootLine` `0x002262f0`).
pub const FOOT_PROBE_UP_MM: f32 = 250.0;

/// Downward floor-probe offset in SH2 world mm (`+750.0` along `+Y`-down,
/// `PlayerCheckFootLine` `0x001078f0` / `MariaCheckFootLine` `0x002262f0`).
pub const FOOT_PROBE_DOWN_MM: f32 = 750.0;

/// Maximum vertical foot adjustment in mm, matching `PlayerSetHeight` (`0x00107aa0`)
/// step/freefall threshold (`250.0` mm).
pub const MAX_FOOT_IK_STEP_MM: f32 = 250.0;

/// Maximum ankle surface-normal tilt (`pi / 4` = 45 degrees) to prevent hyper-flexion on walls.
pub const MAX_ANKLE_TILT_RAD: f32 = std::f32::consts::FRAC_PI_4;

/// Exponential smoothing slew rate (`20.0` s^-1, `0x41a00000`, matching
/// `PlayerCheckNeckAngle` `0x00108e10`).
pub const FOOT_IK_SMOOTH_SPEED: f32 = 20.0;

/// Output of a single floor probe at a foot's world XZ position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootGroundSample {
    /// Vertical offset relative to character `player_pos.y` (`+Y` down, clamped to `[-250, +250]` mm).
    pub delta_y_mm: f32,
    /// Upward-pointing surface normal in world space (`normal.y <= 0.0` in SH2 `+Y`-down coords).
    pub world_normal: Vec3,
}

/// Probes the `.cld` floor directly beneath a foot's world XZ coordinate using
/// `clCheckHitEyesOnlyFloor` (`SLUS_202.28` `0x00138f10`) across
/// `[player_pos.y - 250.0, player_pos.y + 750.0]` (`PlayerCheckFootLine` `0x001078f0`).
#[must_use]
pub fn probe_foot_ground(
    world: &CollisionWorld,
    foot_world_xz: Vec3,
    player_pos_y: f32,
) -> Option<FootGroundSample> {
    let origin = Vec3::new(
        foot_world_xz.x,
        player_pos_y - FOOT_PROBE_UP_MM,
        foot_world_xz.z,
    );
    let target = Vec3::new(
        foot_world_xz.x,
        player_pos_y + FOOT_PROBE_DOWN_MM,
        foot_world_xz.z,
    );
    let hit = world.check_hit_eyes_only_floor(origin, target)?;
    let delta_y_mm = (hit.point.y - player_pos_y).clamp(-MAX_FOOT_IK_STEP_MM, MAX_FOOT_IK_STEP_MM);
    let mut normal = hit.normal.normalize_or_zero();
    if normal.length_squared() < 1e-6 {
        normal = Vec3::NEG_Y;
    } else if normal.y > 0.0 {
        normal = -normal;
    }
    Some(FootGroundSample {
        delta_y_mm,
        world_normal: normal,
    })
}

/// Probes the floor using `.cld` (`clCheckHitEyesOnlyFloor` `0x00138f10`) refined by an optional
/// [`StaticMapContactBvh`] respecting `visibility_filter` (`SetDispOnOffMask` `0x005b4760`).
#[must_use]
pub fn probe_foot_ground_hybrid(
    world: &CollisionWorld,
    bvh: Option<&StaticMapContactBvh>,
    visibility_filter: Option<&MapPartVisibilityFilter>,
    foot_world_xz: Vec3,
    actor_pos_y: f32,
) -> Option<FootGroundSample> {
    let (hit_y, mut normal) = hybrid_ground_height(
        world,
        bvh,
        visibility_filter,
        (foot_world_xz.x, foot_world_xz.z),
        actor_pos_y - FOOT_PROBE_UP_MM,
        actor_pos_y + FOOT_PROBE_DOWN_MM,
        MAX_FOOT_IK_STEP_MM,
    )?;
    let delta_y_mm = (hit_y - actor_pos_y).clamp(-MAX_FOOT_IK_STEP_MM, MAX_FOOT_IK_STEP_MM);
    if normal.length_squared() < 1e-6 {
        normal = Vec3::NEG_Y;
    } else if normal.y > 0.0 {
        normal = -normal;
    }
    Some(FootGroundSample {
        delta_y_mm,
        world_normal: normal,
    })
}

/// Stateful analytical 2-bone Foot IK solver with exponential smoothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootIkSolver {
    /// Target character leg skeleton specification, or `None` for an unconfigured no-op solver.
    pub rig: Option<FootIkRigSpec>,
    /// Smoothed vertical pelvis offset in mm (`>= 0.0` in `+Y` down).
    pub smoothed_pelvis_y: f32,
    /// Smoothed left foot target vertical delta in mm.
    pub smoothed_left_y: f32,
    /// Smoothed right foot target vertical delta in mm.
    pub smoothed_right_y: f32,
    /// Smoothed left floor normal in world space (`Vec3::NEG_Y` when flat).
    pub smoothed_left_normal: Vec3,
    /// Smoothed right floor normal in world space (`Vec3::NEG_Y` when flat).
    pub smoothed_right_normal: Vec3,
}

impl Default for FootIkSolver {
    fn default() -> Self {
        Self::new()
    }
}

impl FootIkSolver {
    /// Creates an empty/unconfigured no-op Foot IK solver (`rig: None`).
    ///
    /// Calling [`Self::solve_if_enabled`], [`Self::solve_into`], or [`Self::solve_into_world`]
    /// on an unconfigured solver is a guaranteed zero-allocation, zero-mutation no-op (`SH2-422`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            rig: None,
            smoothed_pelvis_y: 0.0,
            smoothed_left_y: 0.0,
            smoothed_right_y: 0.0,
            smoothed_left_normal: Vec3::NEG_Y,
            smoothed_right_normal: Vec3::NEG_Y,
        }
    }

    /// Creates a new Foot IK solver configured for the given [`FootIkRigSpec`].
    #[must_use]
    pub const fn with_rig(rig: FootIkRigSpec) -> Self {
        Self {
            rig: Some(rig),
            smoothed_pelvis_y: 0.0,
            smoothed_left_y: 0.0,
            smoothed_right_y: 0.0,
            smoothed_left_normal: Vec3::NEG_Y,
            smoothed_right_normal: Vec3::NEG_Y,
        }
    }

    /// Creates a Foot IK solver configured for James Sunderland.
    #[must_use]
    pub const fn for_james() -> Self {
        Self::with_rig(FootIkRigSpec::JAMES)
    }

    /// Creates a Foot IK solver configured for Maria.
    #[must_use]
    pub const fn for_maria() -> Self {
        Self::with_rig(FootIkRigSpec::MARIA)
    }

    /// Returns `true` if this solver has a configured [`FootIkRigSpec`].
    #[must_use]
    pub const fn is_configured(&self) -> bool {
        self.rig.is_some()
    }

    /// Resets smoothed pelvis and foot offsets to flat rest state.
    pub fn reset(&mut self) {
        self.smoothed_pelvis_y = 0.0;
        self.smoothed_left_y = 0.0;
        self.smoothed_right_y = 0.0;
        self.smoothed_left_normal = Vec3::NEG_Y;
        self.smoothed_right_normal = Vec3::NEG_Y;
    }

    /// Applies Foot IK to `pose_world` only when `enabled` is `true` (`GameOptions::enable_foot_ik`).
    /// When `false`, resets state and leaves `pose_world` untouched for 1:1 PS2 parity.
    /// When `dt <= 0.0` (e.g. paused), holds the current smoothed offsets without snapping.
    #[allow(clippy::too_many_arguments)]
    pub fn solve_if_enabled(
        &mut self,
        enabled: bool,
        world: &CollisionWorld,
        player_pos: Vec3,
        player_yaw: f32,
        dt: f32,
        parents: &[u8],
        pose_world: &mut [[[f32; 4]; 4]],
    ) {
        if !enabled {
            self.reset();
            return;
        }
        self.solve_into_world(world, player_pos, player_yaw, dt, parents, pose_world);
    }

    /// Solves analytical 2-bone Foot IK against a [`CollisionController`].
    pub fn solve_into(
        &mut self,
        collision: &CollisionController,
        player_pos: Vec3,
        player_yaw: f32,
        dt: f32,
        parents: &[u8],
        pose_world: &mut [[[f32; 4]; 4]],
    ) {
        self.solve_into_world(
            &collision.world,
            player_pos,
            player_yaw,
            dt,
            parents,
            pose_world,
        );
    }

    /// Solves analytical 2-bone Foot IK against a [`CollisionWorld`].
    ///
    /// When `dt <= 0.0` (paused), `alpha = 0.0` so the current smoothed pose is held cleanly.
    pub fn solve_into_world(
        &mut self,
        world: &CollisionWorld,
        player_pos: Vec3,
        player_yaw: f32,
        dt: f32,
        parents: &[u8],
        pose_world: &mut [[[f32; 4]; 4]],
    ) {
        self.solve_into_world_with_bvh(
            world, None, None, player_pos, player_yaw, dt, parents, pose_world,
        );
    }

    /// Solves analytical 2-bone Foot IK using `.cld` refined by an optional
    /// [`StaticMapContactBvh`] and live [`MapPartVisibilityFilter`].
    #[allow(clippy::too_many_arguments)]
    pub fn solve_into_world_with_bvh(
        &mut self,
        world: &CollisionWorld,
        bvh: Option<&StaticMapContactBvh>,
        visibility_filter: Option<&MapPartVisibilityFilter>,
        actor_pos: Vec3,
        actor_yaw: f32,
        dt: f32,
        parents: &[u8],
        pose_world: &mut [[[f32; 4]; 4]],
    ) {
        let Some(rig) = self.rig else {
            return;
        };
        if pose_world.len() < parents.len() || !rig.matches_parents(parents) {
            return;
        }

        let left_ankle_orig = bone_translation(&pose_world[rig.left.ankle]);
        let right_ankle_orig = bone_translation(&pose_world[rig.right.ankle]);

        if dt > 0.0 {
            let left_world = model_to_world_pos(left_ankle_orig, actor_pos, actor_yaw);
            let right_world = model_to_world_pos(right_ankle_orig, actor_pos, actor_yaw);

            let (left_hit, right_hit) = if bvh.is_some() {
                (
                    probe_foot_ground_hybrid(
                        world,
                        bvh,
                        visibility_filter,
                        left_world,
                        actor_pos.y,
                    ),
                    probe_foot_ground_hybrid(
                        world,
                        bvh,
                        visibility_filter,
                        right_world,
                        actor_pos.y,
                    ),
                )
            } else {
                (
                    probe_foot_ground(world, left_world, actor_pos.y),
                    probe_foot_ground(world, right_world, actor_pos.y),
                )
            };

            let target_left_y = left_hit.map_or(0.0, |h| h.delta_y_mm);
            let target_right_y = right_hit.map_or(0.0, |h| h.delta_y_mm);
            let target_left_n = left_hit.map_or(Vec3::NEG_Y, |h| h.world_normal);
            let target_right_n = right_hit.map_or(Vec3::NEG_Y, |h| h.world_normal);

            let target_pelvis_y = target_left_y.max(target_right_y).max(0.0);
            let alpha = (dt * FOOT_IK_SMOOTH_SPEED).clamp(0.0, 1.0);

            self.smoothed_pelvis_y += (target_pelvis_y - self.smoothed_pelvis_y) * alpha;
            self.smoothed_left_y += (target_left_y - self.smoothed_left_y) * alpha;
            self.smoothed_right_y += (target_right_y - self.smoothed_right_y) * alpha;
            self.smoothed_left_normal = self
                .smoothed_left_normal
                .lerp(target_left_n, alpha)
                .normalize_or_zero();
            self.smoothed_right_normal = self
                .smoothed_right_normal
                .lerp(target_right_n, alpha)
                .normalize_or_zero();
        }

        if self.smoothed_pelvis_y.abs() > 1e-4 {
            for slot in pose_world.iter_mut() {
                slot[1][3] += self.smoothed_pelvis_y;
            }
        }

        let left_model_n = world_to_model_dir(self.smoothed_left_normal, actor_yaw);
        let right_model_n = world_to_model_dir(self.smoothed_right_normal, actor_yaw);

        solve_single_leg(
            pose_world,
            parents,
            rig.left,
            left_ankle_orig.y + self.smoothed_left_y,
            left_model_n,
        );
        solve_single_leg(
            pose_world,
            parents,
            rig.right,
            right_ankle_orig.y + self.smoothed_right_y,
            right_model_n,
        );
    }
}
