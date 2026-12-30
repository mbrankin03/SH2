//! Ambush steering handler for [`LyingFigureController`] (`enSCUCtrlAmbush` `SLUS 0x00161600` /
//! `sh2pc 0x004c57f0`).

use super::*;

impl LyingFigureController {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_ambush(
        &mut self,
        notice: SensoryNotice,
        target_dir: f32,
        rot_speed_rad_s: f32,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        if let Some(entry) = self.active_ambush {
            let adx = entry.pos_x - self.position.x;
            let adz = entry.pos_z - self.position.z;
            let adist = (adx * adx + adz * adz).sqrt();
            if self.sub_state < 3 {
                if adist < 50.0 {
                    self.position.x = entry.pos_x;
                    self.position.z = entry.pos_z;
                    self.sub_state = 3;
                } else if adist > 1250.0 {
                    self.active_ambush = None;
                    self.state = ScuState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else {
                    // `enSCUCtrlAmbush` (`0x00161600`, `en_scu.c:744-764`): steer toward ambush
                    // point via `enSetPath` with standing `150.0` mm radius.
                    let ambush_goal = Vec3::new(entry.pos_x, self.position.y, entry.pos_z);
                    let steer_dir = if wall_source_has_geometry(wall_source)
                        || forbidden.is_some_and(|f| !f.rects.is_empty())
                    {
                        let ticks = (dt * 60.0).round().max(1.0) as i16;
                        self.path_state.cur_angle = self.yaw;
                        self.path_state.set_path(
                            PathEnemyType::LyingFigure,
                            self.position,
                            ambush_goal,
                            path_sway_sample,
                            ticks,
                            |a, b| {
                                check_path_ray_for_enemy(
                                    PathEnemyType::LyingFigure,
                                    a,
                                    b,
                                    150.0,
                                    wall_source,
                                    forbidden,
                                )
                            },
                        );
                        self.path_state.target_angle
                    } else {
                        adx.atan2(adz)
                    };
                    self.turn_towards(steer_dir, rot_speed_rad_s * dt);
                    self.position.x += self.yaw.sin() * 402.0 * dt;
                    self.position.z += self.yaw.cos() * 402.0 * dt;
                    if notice == SensoryNotice::VisualContact {
                        self.state = ScuState::Chase;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                    }
                }
            } else {
                // Sub 3: wait at ambush point, facing halfway between `entry.angle_rad` and `player_dir`.
                let half_yaw = normalize_angle(
                    entry.angle_rad + normalize_angle(target_dir - entry.angle_rad) * 0.5,
                );
                self.turn_towards(half_yaw, 3.0 * dt);
                if notice == SensoryNotice::InAttackRange {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }
        } else {
            self.state = ScuState::Wander;
            self.sub_state = 0;
        }
    }
}
