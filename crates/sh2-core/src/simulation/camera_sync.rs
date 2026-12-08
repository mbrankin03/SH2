//! Live enemy proximity (`vcSetNearestEnemyDataInVC_WORK` `0x00196f20`), crouch blend
//! (`_VC_CAMERA_INTINFO::ev_cam_rate` `0x010f06d8` / `sh2pc.exe` `0x005190e0`), and bone-8
//! world transform (`vcPreSetCharaDataForCamera` `0x0026f780` -> `vcMakeHeroHeadPos` `0x0019e320`)
//! synchronization from [`SimulationCore`] into [`crate::camera::Ps2CameraController`].

use glam::Mat4;

use crate::ai::AiSubsystem;
use crate::animation::{JamesStageClips, PlayerEventAnimState};
use crate::event_camera::{
    evaluate_nearest_enemy, EnemyCameraTarget, EnemyProximityState, PlayerCameraSuppression,
};

use super::SimulationCore;

impl SimulationCore {
    /// Evaluates `vcSetNearestEnemyDataInVC_WORK` (`SLUS_202.28` `0x00196f20`,
    /// `view/vc_main.c:824-892`) against `enemies` and populates `self.camera.nearest_enemy`
    /// with `Some((xz_distance_mm, enemy_y_mm))` or `None` when clear / suppressed.
    pub fn sync_camera_enemies(
        &mut self,
        player_suppression: PlayerCameraSuppression,
        enemies: &[EnemyCameraTarget],
    ) {
        let proximity =
            evaluate_nearest_enemy(self.scenario.player_position, player_suppression, enemies);
        self.camera.nearest_enemy = match proximity {
            EnemyProximityState::Clear => None,
            EnemyProximityState::NearEnemy {
                slot_id,
                xz_distance_mm,
                ..
            } => {
                let target_y = enemies
                    .iter()
                    .find(|e| e.slot_id == slot_id)
                    .map_or(self.scenario.player_position.y, |e| e.position.y);
                Some((xz_distance_mm, target_y))
            }
        };
    }

    /// Extracts up to `20` (`0x14`) live enemies from `ai` (respecting `vcSetAllNpcDeadTimer`
    /// `0x001962a0` post-death timers) and populates `self.camera.nearest_enemy` via
    /// [`Self::sync_camera_enemies`].
    pub fn sync_camera_enemies_from_ai(
        &mut self,
        ai: &AiSubsystem,
        player_suppression: PlayerCameraSuppression,
    ) {
        let mut scratch = std::mem::take(&mut self.camera_enemy_scratch);
        ai.collect_camera_enemy_targets(&mut scratch);
        self.sync_camera_enemies(player_suppression, &scratch);
        self.camera_enemy_scratch = scratch;
    }

    /// Synchronizes live player crouch state (`sh2pc.exe` `0x005190e0`: `1.0` during
    /// `ITEM_PICKUP_CROUCH` `0x4e21`, `0.0` otherwise) and bone-8 world transform
    /// (`Mat4::from_translation(player_pos) * Mat4::from_rotation_y(player_yaw) * bone8_model`)
    /// into `self.camera` prior to `Ps2CameraController::tick`.
    pub(crate) fn sync_camera_crouch_and_head_bone(&mut self) {
        let is_crouching = matches!(
            self.event_anim,
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            }
        );
        self.camera.crouch_rate = if is_crouching { 1.0 } else { 0.0 };
        self.camera.hero_head_bone_world = self.hero_head_bone_model.map(|bone8_model| {
            Mat4::from_translation(self.scenario.player_position)
                * Mat4::from_rotation_y(self.scenario.player_yaw)
                * bone8_model
        });
    }
}
