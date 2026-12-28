//! Creeper `.cld` wall probing, bounce/turnaround, and `enSetPath` steering (`SLUS_202.28`
//! `Enemy/en_tyu.c`: `enTYUCheckNearWall` `0x00167090`, `enTYUCheckWall` `0x001675f0`,
//! `enTYUCheckUnderWall` `0x00167880`).

use std::f32::consts::PI;

use glam::Vec3;

use crate::ai::pathfinding::{check_path_ray_with_source, PathEnemyType, RoomForbiddenAreas};
use crate::ai::sensory::{normalize_angle, AiWallSource};

use super::{
    CreeperController, TyuState, TYU_BODY_RADIUS_MM, TYU_CHECK_WALL_Y_OFFSET_MM,
    TYU_WALL_OFFSET_MM, TYU_WALL_PROBE_HALF_LEN_MM, TYU_WALL_PUSH_DIST_MM,
};

impl CreeperController {
    /// Authentic 4-ray `.cld` wall-normal probe (`enTYUCheckNearWall` `SLUS_202.28`
    /// `0x00167090:1215-1388`): casts 4 orthogonal `±500.0` mm rays around `self.position`, picks
    /// the closest wall hit, snaps `self.position` `50.0` mm off the wall surface, and sets
    /// `self.wall_rot_z = normalize_angle(PI - atan2(nx, nz))` + `self.yaw = 0.0`.
    pub fn probe_near_wall(&mut self, wall_source: AiWallSource<'_>) -> bool {
        if wall_source.is_empty() {
            return false;
        }
        let vx = self.yaw.sin() * TYU_WALL_PROBE_HALF_LEN_MM;
        let vz = self.yaw.cos() * TYU_WALL_PROBE_HALF_LEN_MM;
        let p = self.position;
        let rays = [
            (
                Vec3::new(p.x - vx, p.y, p.z - vz),
                Vec3::new(p.x + vx, p.y, p.z + vz),
            ),
            (
                Vec3::new(p.x + vz, p.y, p.z - vx),
                Vec3::new(p.x - vz, p.y, p.z + vx),
            ),
            (
                Vec3::new(p.x - vz, p.y, p.z + vx),
                Vec3::new(p.x + vz, p.y, p.z - vx),
            ),
            (
                Vec3::new(p.x + vx, p.y, p.z + vz),
                Vec3::new(p.x - vx, p.y, p.z - vz),
            ),
        ];

        let mut best: Option<(f32, Vec3, [f32; 2])> = None;
        for (from, to) in rays {
            if let Some((hit, normal)) = wall_source.check_hit_eyes_only_wall(from, to) {
                let dist = ((p.x - hit.x).powi(2) + (p.z - hit.z).powi(2)).sqrt();
                if best.is_none_or(|(bd, _, _)| dist < bd) {
                    best = Some((dist, hit, normal));
                }
            }
        }
        let Some((_, hit, mut normal)) = best else {
            return false;
        };
        if normal[0] * (p.x - hit.x) + normal[1] * (p.z - hit.z) < 0.0 {
            normal[0] = -normal[0];
            normal[1] = -normal[1];
        }
        self.position.x = hit.x + normal[0] * TYU_WALL_OFFSET_MM;
        self.position.z = hit.z + normal[1] * TYU_WALL_OFFSET_MM;
        self.yaw = 0.0;
        self.wall_rot_z = normalize_angle(PI - normal[0].atan2(normal[1]));
        self.path.init(0.0);
        true
    }

    /// Authentic forward/rear wall pushback & normal turnaround (`enTYUCheckWall` `SLUS_202.28`
    /// `0x001675f0`, `Enemy/en_tyu.c:1395-1485`).
    ///
    /// Casts a `±500.0 mm` ray along `self.yaw` offset by `-50.0 mm` Y (or `+50.0 mm` on ceiling).
    /// When a wall hit lies within `dist(from, hit) - 100.0 < 500.0` (`< 100.0 mm` ahead of the
    /// Creeper or behind it), computes `new_pos = hit + outward_unit_normal * 100.0`, verifies the
    /// segment from `self.position` to `new_pos` is unobstructed, snaps `self.position.{x, z}`,
    /// turns `self.yaw` to face along the wall normal (`shAtanV`), and resets `enInitPath(new_yaw)`.
    pub fn check_wall(&mut self, wall_source: AiWallSource<'_>, on_ceiling: bool) -> bool {
        if wall_source.is_empty() {
            return false;
        }
        let vx = self.yaw.sin() * TYU_WALL_PROBE_HALF_LEN_MM;
        let vz = self.yaw.cos() * TYU_WALL_PROBE_HALF_LEN_MM;
        let y_off = if on_ceiling {
            TYU_CHECK_WALL_Y_OFFSET_MM
        } else {
            -TYU_CHECK_WALL_Y_OFFSET_MM
        };
        let p = self.position;
        let from = Vec3::new(p.x - vx, p.y + y_off, p.z - vz);
        let to = Vec3::new(p.x + vx, p.y + y_off, p.z + vz);

        let Some((hit, mut normal)) = wall_source.check_hit_eyes_only_wall(from, to) else {
            return false;
        };
        let dx_from = from.x - hit.x;
        let dz_from = from.z - hit.z;
        let dist_from = (dx_from * dx_from + dz_from * dz_from).sqrt();
        if dist_from - TYU_WALL_PUSH_DIST_MM >= TYU_WALL_PROBE_HALF_LEN_MM {
            return false;
        }

        let n_len = (normal[0] * normal[0] + normal[1] * normal[1]).sqrt();
        if n_len <= 1e-5 {
            return false;
        }
        normal[0] /= n_len;
        normal[1] /= n_len;
        if normal[0] * (p.x - hit.x) + normal[1] * (p.z - hit.z) < 0.0 {
            normal[0] = -normal[0];
            normal[1] = -normal[1];
        }

        let new_x = hit.x + normal[0] * TYU_WALL_PUSH_DIST_MM;
        let new_z = hit.z + normal[1] * TYU_WALL_PUSH_DIST_MM;
        let verify_from = Vec3::new(p.x, p.y + y_off, p.z);
        let verify_to = Vec3::new(new_x, p.y + y_off, new_z);
        if wall_source
            .check_hit_eyes_only_wall(verify_from, verify_to)
            .is_some()
        {
            return false;
        }

        let new_yaw = normal[0].atan2(normal[1]);
        self.position.x = new_x;
        self.position.z = new_z;
        self.yaw = normalize_angle(new_yaw);
        self.path.init(self.yaw);
        true
    }

    /// Wall-cling stability check (`enTYUCheckUnderWall` `SLUS_202.28` `0x00167880`).
    /// Keeps the Creeper `50.0 mm` off the wall behind it, or transitions to `Down` (`sub_state = -1`)
    /// to fall when the wall surface ends.
    pub fn check_under_wall(&mut self, wall_source: AiWallSource<'_>) {
        if wall_source.is_empty() {
            return;
        }
        let ang = -self.wall_rot_z;
        let vx = ang.sin() * TYU_WALL_PROBE_HALF_LEN_MM;
        let vz = ang.cos() * TYU_WALL_PROBE_HALF_LEN_MM;
        let p = self.position;
        let from = Vec3::new(p.x - vx, p.y, p.z - vz);
        let to = Vec3::new(p.x + vx, p.y, p.z + vz);
        if let Some((hit, mut normal)) = wall_source.check_hit_eyes_only_wall(from, to) {
            if normal[0] * (p.x - hit.x) + normal[1] * (p.z - hit.z) < 0.0 {
                normal[0] = -normal[0];
                normal[1] = -normal[1];
            }
            self.position.x = hit.x + normal[0] * TYU_WALL_OFFSET_MM;
            self.position.z = hit.z + normal[1] * TYU_WALL_OFFSET_MM;
        } else {
            self.state = TyuState::Down;
            self.sub_state = -1;
        }
    }

    /// Runs `enSetPath` (`SLUS_202.28` `0x00144ae0`) for [`PathEnemyType::Creeper`] against
    /// `wall_source` and `forbidden_areas`, then steps `self.yaw` toward `self.path.target_angle`
    /// via `enMoveAngle(0.08726646)` (`max_turn`).
    pub(crate) fn steer_with_path(
        &mut self,
        goal_pos: Vec3,
        wall_source: AiWallSource<'_>,
        forbidden_areas: Option<&RoomForbiddenAreas>,
        sway_sample: f32,
        max_turn: f32,
    ) {
        self.path.cur_angle = self.yaw;
        let self_pos = self.position;
        self.path.set_path(
            PathEnemyType::Creeper,
            self_pos,
            goal_pos,
            sway_sample,
            1,
            |from, to| {
                check_path_ray_with_source(
                    from,
                    to,
                    TYU_BODY_RADIUS_MM,
                    wall_source,
                    forbidden_areas,
                )
            },
        );
        self.turn_towards(self.path.target_angle, max_turn);
    }
}
