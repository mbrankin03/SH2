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

    /// Steps [`crate::camera::Ps2CameraController`] with full [`StageEventPriorityContext`]
    /// (`vcRetPrioStgEvnt` `SLUS_202.28` `0x00294ab0` / `sh2pc.exe` `FUN_005227c0` `0x005227c0`)
    /// so stage-gated `RoadType::Effect` / `RoadType::Event` volumes (such as `ap30.cam` Record
    /// `[4]` after Room 205 flashlight flag `62` = `game_flag[1] >> 30` is set) drop cleanly
    /// from priority `5`/`6` to `0` (`SH2-309`).
    pub(crate) fn tick_ps2_camera_with_stage_context(&mut self, neck_ang_x: f32, neck_ang_y: f32) {
        let pos = self.scenario.player_position;
        let yaw = self.scenario.player_yaw;
        let glb_crd = if self.camera.stage_glb_crd() != 0 {
            self.camera.stage_glb_crd()
        } else {
            crate::campaign::room_name::room_id_glb_crd(&self.scenario.current_room).unwrap_or_else(
                || crate::campaign::room_name::stage_glb_crd(self.scenario.current_stage),
            )
        };
        let block_number = crate::world::OutdoorArea::from_glb_crd(glb_crd)
            .and_then(|area| {
                let (gx, gz) = crate::world::OutdoorArea::world_to_grid(pos.x, pos.z);
                area.block_no_at(gx, gz)
            })
            .unwrap_or(0);
        let room_id = i32::from(crate::campaign::room_name::room_name(pos.x, pos.z, glb_crd));
        let mut flag_words = [0u32; 32];
        let flag_bytes = self.scenario.flags.as_bytes();
        for (i, word) in flag_words.iter_mut().enumerate() {
            let off = i * 4;
            *word = u32::from_le_bytes([
                flag_bytes[off],
                flag_bytes[off + 1],
                flag_bytes[off + 2],
                flag_bytes[off + 3],
            ]);
        }
        let ctx = crate::camera::road_priority::StageEventPriorityContext {
            stage_id: glb_crd,
            block_number,
            room_id,
            player_pos: pos,
            flag_words: &flag_words,
        };
        self.camera
            .tick_with_context(pos, yaw, neck_ang_x, neck_ang_y, Some(&ctx));
    }

    /// Synchronizes Search View (`PlayerSearchVIewButtonCheck` `0x00110e10`,
    /// `vcPreSetDataInVC_WORK` `0x00196be0` `view/vc_main.c:729-754`), steps smoothed right-stick
    /// neck angles (`PlayerCheckNeckAngle` `0x00108e10`, `Chacter/m3_play.c:1564-1573`), and ticks
    /// [`crate::camera::Ps2CameraController`] (`vcPreSetCharaDataForCamera` `0x0026f780`,
    /// `view/vc_play.c:37-38`).
    pub(crate) fn sync_search_view_and_tick_ps2_camera(&mut self, dt: f32) {
        let is_classic_ps2 = self.modern_camera.active_mode
            == crate::modern_camera::GameplayCameraMode::ClassicPs2Rail;
        // `PlayerSearchVIewButtonCheck` (`0x00110e10`, `m3_play.c:5534-5546`): Search View is
        // suppressed during cutscenes/events/combat states (`animation_locked`, `demo_event_active`,
        // `event_anim`, `ready_weapon_pressed`, or any non-`Free` `CombatMode`).
        let suppressed = !is_classic_ps2
            || self.animation_locked
            || self.demo_event_active
            || !matches!(self.event_anim, PlayerEventAnimState::None)
            || self.input.state.ready_weapon_pressed
            || self.combat_search_view_suppressed;
        let search_active = !suppressed && self.input.state.search_view_active;
        self.camera.search_button_pressed = search_active;

        let search_look = search_active.then_some((
            self.input.state.right_stick_x,
            self.input.state.right_stick_y,
        ));
        self.search_neck_look.step_with_search_view(
            self.scenario.player_position,
            self.scenario.player_yaw,
            None,
            search_look,
            suppressed,
            dt,
        );

        self.sync_camera_crouch_and_head_bone();
        self.tick_ps2_camera_with_stage_context(
            self.search_neck_look.pitch_rad,
            self.search_neck_look.yaw_rad,
        );
    }

    /// Advances the 60 Hz simulation clock, seated James pose, PS2 `.cam` rail camera
    /// (`camera.on_boat = true`), and modern camera rig during Stage 38 Toluca Lake rowing
    /// (`SH2-428`).
    ///
    /// While `RowboatController::tick_full` owns boat/James physics in `sh2-app` (bypassing
    /// walking locomotion), keeping `tick_counter` and the cameras ticking here prevents the
    /// pier `.cam #0` freeze (Note 24) and keeps `TolucaLakeWaterSim` advancing in 60 Hz lockstep.
    ///
    /// Ground truth:
    /// - `watch_mv_prm_on_boat` (`sh2pc.exe` `0x006c8300` / `SLUS_202.28` `0x00390540`)
    /// - `cam_mv_prm_on_boat` (`sh2pc.exe` `0x006c8340` / `SLUS_202.28` `0x00390590`)
    /// - `vc_ret_max_tgt_mv_xz_len` (`sh2pc.exe` `0x006c86e8` = `2244.0` mm/s)
    /// - `vc_make_normal_watch_tgt_pos` (`cir_r = 2550.0`, `min_dist = 5610.0`)
    pub fn tick_boat_camera_and_clock(&mut self, james_pos: glam::Vec3, james_yaw: f32) {
        const FIXED_DT: f32 = 1.0 / 60.0;
        self.tick_counter += 1;
        self.prev_player_position = self.scenario.player_position;
        self.prev_player_yaw = self.scenario.player_yaw;
        self.scenario.player_position = james_pos;
        self.scenario.player_yaw = james_yaw;
        self.camera.on_boat = true;
        self.input.update();
        self.sync_search_view_and_tick_ps2_camera(FIXED_DT);
        self.step_modern_camera_after_ps2_rail(&crate::locomotion::LocomotionOutput {
            delta_position: james_pos - self.prev_player_position,
            turn_speed_rad_per_sec: (james_yaw - self.prev_player_yaw) / FIXED_DT,
            state: crate::locomotion::LocomotionState::Stand,
            linear_speed: (james_pos - self.prev_player_position).length() / FIXED_DT,
            footstep_triggered: false,
            footstep_volume: 0.0,
        });
    }
}
