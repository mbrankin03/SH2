//! Camera target extraction and `vcSetAllNpcDeadTimer` (`SLUS_202.28` `0x001962a0`) stepping
//! for [`AiSubsystem`].

use crate::ai::AiSubsystem;
use crate::event_camera::{
    EnemyCameraAlertState, EnemyCameraTarget, EnemyLifeCameraState, VC_DEAD_ENEMY_TIMER_MAX_SECS,
    VC_MAX_CAMERA_TARGETS,
};

impl AiSubsystem {
    /// Advances per-enemy post-death camera timers matching `vcSetAllNpcDeadTimer`
    /// (`SLUS_202.28` `0x001962a0`, `view/vc_main.c:447-474`):
    /// - Alive (`(flags_170 & 2) == 0`): reset `camera_dead_timer_secs` (`+0x134`) to `0.0`.
    /// - Dead (`(flags_170 & 2) != 0`): increment by `dt_secs` and clamp to `10.0` s (`0x41200000`).
    pub fn step_camera_dead_timers(&mut self, dt_secs: f32) {
        let safe_dt = dt_secs.max(0.0);
        for enemy in self.enemies.iter_mut().take(VC_MAX_CAMERA_TARGETS) {
            if enemy.is_dead() {
                enemy.camera_dead_timer_secs =
                    (enemy.camera_dead_timer_secs + safe_dt).min(VC_DEAD_ENEMY_TIMER_MAX_SECS);
            } else {
                enemy.camera_dead_timer_secs = 0.0;
            }
        }
    }

    /// Populates `out` with up to `VC_MAX_CAMERA_TARGETS` (`20`, `0x14`) [`EnemyCameraTarget`]
    /// entries from live `SubCharacter` enemies for `vcSetNearestEnemyDataInVC_WORK` (`SLUS_202.28`
    /// `0x00196f20`, `view/vc_main.c:848-853`).
    ///
    /// Excludes non-`SubCharacter` ambient/boss `RoomInsect` (`0x0f`) moths (`SH2-375`) so Room 202
    /// moths never trigger `VC_RD_USE_NEAR_ENEMY_F` combat camera roads.
    pub fn collect_camera_enemy_targets(&self, out: &mut Vec<EnemyCameraTarget>) {
        out.clear();
        for (idx, enemy) in self
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_subcharacter_targetable())
            .take(VC_MAX_CAMERA_TARGETS)
        {
            let life_state = if enemy.is_sleeping {
                EnemyLifeCameraState::CameraIgnored
            } else if enemy.is_dead() {
                EnemyLifeCameraState::DyingOrDead {
                    dead_timer_secs: enemy.camera_dead_timer_secs,
                }
            } else {
                EnemyLifeCameraState::Alive
            };
            let alert_state = if enemy.is_aggroed() {
                EnemyCameraAlertState::Alerted
            } else {
                EnemyCameraAlertState::Passive
            };
            out.push(EnemyCameraTarget {
                slot_id: idx as u16,
                position: enemy.position(),
                alert_state,
                life_state,
            });
        }
    }
}
