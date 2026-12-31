//! High-level Enemy AI subsystem orchestrating all creature instances, sensory perception,
//! radio noise modulation, and the Maria companion system (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_common.c`, `src/Chacter/m3_maria_sub.c`
//! - PC executable `sh2pc.exe`:
//!   - `0x4a88e0`: `enExecTask` - global enemy update loop across active slots.
//!   - `0x4aa5e0`: `enInitData` - spawn management.
//!   - `0x542ad0`: Companion targeting arbitration.

pub mod active_enemy;
pub mod boss_events;
mod camera_targets;
pub mod creatures;
pub mod enemy_actor;
pub mod maria;
pub mod npcs;
pub mod pathfinding;
pub mod radio;
pub mod sensory;
pub mod sfx;
pub mod spawn;
pub mod sway;
#[cfg(test)]
mod tests;
mod update;

pub use active_enemy::{ActiveEnemy, EnemyUpdateContext};
pub use boss_events::AiBossEvents;
pub use enemy_actor::{
    EnemyActor, EnemyHitSnapshot, MANDARIN_COL_Y_BOTTOM_OFFSET_MM, MANDARIN_COL_Y_TOP_OFFSET_MM,
};
pub use sfx::{
    assign_3d_sound_priority, en_check_water, en_water_threshold_y_mm, EnemySfxEvent, EnemySfxKind,
    EnemySoundState, EN_MAX_3D_SOUND_PRIORITY, SE_ENEMY_WATER_STEP,
};
pub use spawn::EnemySpawnVariant;

use crate::ai::creatures::creeper::TyuState;
use crate::ai::creatures::flesh_lips::IkeState;
use crate::ai::creatures::insects::InsectState;
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::twin_pyramid_head::TwinPartnerSnapshot;
use crate::ai::creatures::{
    en_check_sleep_in, en_check_sleep_out, EnemySpecies, StagePlace, TribeCommunicationBus,
};
use crate::ai::maria::MariaCompanionController;
use crate::ai::pathfinding::{en_room_forbidden_area, RoomForbiddenAreas};
use crate::ai::radio::{
    en_kind_from_species, RadioEnemySample, RadioNoiseEvaluator, RadioStaticOutput,
};
use crate::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use glam::Vec3;

/// Global AI and Companion subsystem (`en_common.c` / `m3_maria_sub.c`).
#[derive(Debug, Clone)]
pub struct AiSubsystem {
    /// Active enemies currently spawned in the stage/room (max 24-32 slots).
    pub enemies: Vec<EnemyActor>,
    /// Maria companion controller.
    pub maria: MariaCompanionController,
    /// Radio static evaluator.
    pub radio_evaluator: RadioNoiseEvaluator,
    /// Latest radio output state.
    pub radio_output: RadioStaticOutput,
    /// Active camera position (`vcWork.cam_pos` `0x010e5b40`) fed into `RadioNoise` (`0x001ab300`).
    pub radio_camera_pos: Option<Vec3>,
    /// Active PS2 `VbWvsMatrix` (`0x010e59d0` / `0x01f80e00`) fed into `RadioNoise` (`0x001ab300`).
    pub radio_wvs_matrix: Option<glam::Mat4>,
    /// Active camera viewport frustum for `enCheckIntoScreen` (`SLUS 0x001432d0` /
    /// `sh2pc FUN_004a6cb0` `0x004a6cb0`). `None` defaults to on-screen in headless tests.
    pub screen_frustum: Option<crate::ai::creatures::eddie::ScreenFrustum>,
    /// Current room lighting condition (`enGetWorldCondition` `0x00141ca0`).
    pub lighting: RoomLighting,
    /// Game difficulty setting (`enGetMode()` `0..=3`).
    pub difficulty: DifficultyLevel,
    /// Stage progression tier for `enSetHP` (`0x001420c0`) multipliers.
    pub stage_place: StagePlace,
    /// True when the active stage is outdoor (`BgIsOut()`, controls sleep culling & acid fog reach).
    pub is_outdoor: bool,
    /// Active numeric stage ID (used by `enCheckWater` `0x00141ed0` and Mannequin landing SFX
    /// `0x9d23` / `0x9d2e`).
    pub stage_id: u16,
    /// Spatialized enemy SFX events emitted during the current simulation tick (`enSoundCall` /
    /// `enSoundCall3D` / `SeCallPosChange` / `enSoundStop`).
    pub pending_sfx_events: Vec<EnemySfxEvent>,
    /// 8-slot tribe alert communication bus (`enSetCommunication` / `enCommunicateTribe`).
    pub tribe_bus: TribeCommunicationBus,
    /// Active room forbidden areas & flags (`enRoomForbiddenArea` `0x00147000` / `sh2pc 0x004a84a0`).
    pub forbidden_areas: RoomForbiddenAreas,
    /// Active 3D spray mist pool for Lying Figure acid spit (`enEfctSetPoisonFog` `0x0014e9b0`)
    /// and player Hyper Spray (`enEfctSetSpray` `0x0014fa70`).
    pub spray_emitter: crate::lighting::HyperSprayEmitter,
    /// Manifest indices already evaluated & spawned (or intentionally skipped as defeated) for the
    /// currently loaded room/stage so [`Self::sync_manifest_spawns_with_flags`] can dynamically
    /// spawn newly flag-unlocked enemies mid-stage (`ConnectCharaWorkAdminOut` `0x001cafe0`, e.g.
    /// Stage 5 `flag(43)` unlocking Town East street enemies) without duplicating or respawning.
    pub(crate) spawned_manifest_indices: std::collections::HashSet<usize>,
    /// True when the player has 0 firearm ammo (`enCheckPlayerBulletEmpty` for Mary Boss pity timer).
    pub player_ammo_empty: bool,
    /// True while the player is actively firing Hyper Spray (`enCheckPlayerSprayNow` for Moth Swarm escape).
    pub player_spraying: bool,
    /// Currently equipped player weapon (`enGetPlayerWeapon` `0x00142c00` / `sh2pc 0x004a66b0`).
    pub player_weapon: crate::combat::attack_list::WeaponGrip,
    /// True while the player is readying/aiming a weapon (`DAT_003c8403` in `enCheckPlayerCondition` `0x00142cc0`).
    pub player_is_aiming: bool,
    /// True while James is hurt, held, dying/dead, or post-hit invulnerable (`enCheckNoDamageHuman`
    /// `SLUS_202.28` `0x001427e0` -> `shBattleNoDamageHumanJames` `0x00124d10`).
    pub player_no_damage: bool,
    /// True while James is actively swinging a melee weapon (`sh2pc.exe` `FUN_004a6730`,
    /// `0x004b4940` Mary hover descent gate & `0x004b4790` Beginner/Easy mercy guard).
    pub player_melee_swinging: bool,
    /// Player collision radius in mm (`enGetPlayerSize()` `SLUS_202.28` `0x00142c80` ->
    /// `move_col.radius` `_DAT_003c81cc`, `175.0` mm base for James, `150.0` mm for Maria).
    pub player_radius_mm: f32,
    /// `--dev` 1-Hit Kill playtest assist (`SH2-380`): when `true`, any enemy hit deals lethal
    /// damage (`100_000.0` AP). Always `false` in normal Vanilla PS2 gameplay.
    pub dev_one_hit_kill: bool,
    /// Deterministic 31-bit ANSI-LCG state (`rand_seed` in `shSway1f` `SLUS 0x0016f0a0` / `sh2pc 0x00448770`).
    rng_state: u32,
    /// Next synthetic ID assigned to dynamically spawned Mary moth swarm insects.
    next_dynamic_id: u32,
    /// Reusable scratch buffers to keep `update_filtered` 100% zero-allocation per tick.
    scratch_hostile_positions: Vec<Vec3>,
    scratch_radio_samples: Vec<RadioEnemySample>,
    scratch_twin_snapshots: Vec<(u32, TwinPartnerSnapshot)>,
    scratch_flesh_lips_info: Vec<(u32, bool, bool)>,
    scratch_mandarin_positions: Vec<(u32, Vec3)>,
    scratch_pending_tribe_posts: Vec<(f32, u32, u32, Vec3, i32)>,
}

impl Default for AiSubsystem {
    fn default() -> Self {
        Self {
            enemies: Vec::with_capacity(32),
            maria: MariaCompanionController::default(),
            radio_evaluator: RadioNoiseEvaluator::default(),
            radio_output: RadioStaticOutput::default(),
            radio_camera_pos: None,
            radio_wvs_matrix: None,
            screen_frustum: None,
            lighting: RoomLighting::Lit,
            difficulty: DifficultyLevel::Normal,
            stage_place: StagePlace::Default,
            is_outdoor: false,
            stage_id: 0,
            pending_sfx_events: Vec::with_capacity(64),
            tribe_bus: TribeCommunicationBus::default(),
            forbidden_areas: RoomForbiddenAreas::default(),
            spray_emitter: crate::lighting::HyperSprayEmitter::new(),
            spawned_manifest_indices: std::collections::HashSet::new(),
            player_ammo_empty: false,
            player_spraying: false,
            player_weapon: crate::combat::attack_list::WeaponGrip::None,
            player_is_aiming: false,
            player_no_damage: false,
            player_melee_swinging: false,
            player_radius_mm: crate::collision::JAMES_MOVE_RADIUS,
            dev_one_hit_kill: false,
            rng_state: 0x1999_0901,
            next_dynamic_id: 10_000,
            scratch_hostile_positions: Vec::with_capacity(32),
            scratch_radio_samples: Vec::with_capacity(32),
            scratch_twin_snapshots: Vec::with_capacity(4),
            scratch_flesh_lips_info: Vec::with_capacity(8),
            scratch_mandarin_positions: Vec::with_capacity(8),
            scratch_pending_tribe_posts: Vec::with_capacity(8),
        }
    }
}

impl AiSubsystem {
    /// Load active room forbidden rectangles and room flags for `(stage_id, room_id)`
    /// (`enRoomForbiddenArea` `SLUS_202.28` `0x00147000` / `sh2pc.exe` `0x004a84a0`).
    pub fn set_room_forbidden_areas(&mut self, stage_id: u32, room_id: u32, retail_pc: bool) {
        self.forbidden_areas = en_room_forbidden_area(stage_id, room_id, retail_pc);
    }

    /// Updates the live camera position (`vcWork.cam_pos`) and PS2 `VbWvsMatrix` (`0x010e59d0`)
    /// consumed by [`Self::radio_evaluator`] (`RadioNoise` `0x001ab300`, `SH2-167`).
    #[inline]
    pub fn set_radio_listener(&mut self, camera_pos: Vec3, wvs_matrix: glam::Mat4) {
        self.radio_camera_pos = Some(camera_pos);
        self.radio_wvs_matrix = Some(wvs_matrix);
    }

    /// Updates the live camera viewport frustum consumed by `enCheckIntoScreen` (`SLUS 0x001432d0`
    /// / `sh2pc FUN_004a6cb0` `0x004a6cb0` + `FUN_00448090` `0x00448090`).
    #[inline]
    pub fn set_screen_frustum(&mut self, wvs_matrix: glam::Mat4, fov_y_rad: f32, aspect: f32) {
        self.screen_frustum = Some(crate::ai::creatures::eddie::ScreenFrustum::new(
            wvs_matrix, fov_y_rad, aspect,
        ));
    }

    /// Evaluates Pocket Radio proximity static (`RadioNoise` `0x001ab300` & `enSetRadioVolume`
    /// `0x00143890`) without advancing enemy AI, allowing menu/map ducking (`0.5` / `0.25`) to
    /// ramp smoothly while the game is paused (`SH2-167`).
    pub fn step_radio_only(&mut self, radio_enabled: bool, player_pos: Vec3, dt: f32) {
        self.scratch_radio_samples.clear();
        for e in &self.enemies {
            // `enSetRadioVolume` (`SLUS_202.28` `0x00143890`) / `FUN_004a7170` (`sh2pc.exe` `0x004a7170`)
            // reads `enLocalWork[5]`/`[4]` rather than raw `Enemy_List` `sub_type`. For Pyramid Head
            // (`enREDInitData` `0x0015d410` / `0x004bf760`), `0x0c` & default map to `0` (static ON),
            // `0x0f` maps to `1` (silent), and `6` maps to `2` (silent).
            let work_variant = match &e.controller {
                ActiveEnemy::PyramidHead(ph) => ph.work_variant,
                _ => e.sub_type,
            };
            self.scratch_radio_samples.push(RadioEnemySample {
                kind: en_kind_from_species(e.species()),
                sub_type: work_variant,
                position: e.position(),
                is_spawned_active: !e.is_sleeping,
                is_alive: !e.is_dead(),
                is_downed: e.controller.is_downed(),
            });
        }
        let camera_pos = self.radio_camera_pos.unwrap_or(player_pos);
        let wvs_matrix = self.radio_wvs_matrix.unwrap_or(glam::Mat4::IDENTITY);
        // Retail `sh2pc.exe` `FUN_0048c710` (`0x0048c710`) per-species radii, threat gating & Modes 0/1/2.
        self.radio_output = self.radio_evaluator.evaluate_enemies_retail_pc(
            radio_enabled,
            camera_pos,
            player_pos,
            wvs_matrix,
            &self.scratch_radio_samples,
            dt,
        );
    }

    /// Applies an event-triggered enemy wake / substate command (`sh2pc.exe` `FUN_004a8be0(kind, arg)`).
    ///
    /// - `(2, 1)` (`Stage 7 #14` `0x0059b2f0` Room 205 Flashlight pickup): sets `work[5] = 7` on
    ///   dormant Mannequins (`MknState::Event`), triggering `enMKNCtrlMannequin2` (`0x00153e40`,
    ///   `Enemy/en_mkn.c:434-450`) `sub_state = 2` stand-up animation (`slot 0x17`, frames
    ///   `471..=514`) and wake SFX (`0x30d9..=0x30dc`) before entering `Precaution`; wakes
    ///   `MknState::Stay` Mannequins cleanly as well.
    /// - `(4, arg)` (`0x004a8cc9`, Stage 27 `stg_hospital_pass` `#2..=#5`): writes chase speed
    ///   tier `arg` (`0..=3`) to `PyramidHeadController::sub_state` on every active Pyramid Head.
    pub fn apply_enemy_wake_kind(&mut self, kind: u8, arg: u8) {
        if kind == 2 && arg != 0 {
            for actor in &mut self.enemies {
                if let ActiveEnemy::Mannequin(mkn) = &mut actor.controller {
                    match mkn.state {
                        creatures::mannequin::MknState::Event => {
                            // `enMKNCtrlMannequin2` (`SLUS_202.28` `0x00153e40`, `en_mkn.c:434-450`):
                            // `FUN_004a8be0(2, 1)` sets `work[5] = 7` (`event_triggered = true`),
                            // letting `step_fsm` play `enMKNAnimeSet(0x17)` (`471..=514`) + wake
                            // SFX `0x30d9..=0x30dc` before transitioning to `MknState::Precaution`.
                            mkn.event_triggered = true;
                            actor.is_sleeping = false;
                        }
                        creatures::mannequin::MknState::Stay => {
                            mkn.event_dead_flag = false;
                            mkn.state = creatures::mannequin::MknState::Precaution;
                            mkn.sub_state = 0;
                            actor.is_sleeping = false;
                        }
                        _ => {}
                    }
                }
            }
        } else if kind == 4 {
            for enemy in &mut self.enemies {
                match &mut enemy.controller {
                    ActiveEnemy::PyramidHead(ph) => ph.sub_state = arg,
                    ActiveEnemy::TwinPyramidHead(oni) => oni.sub_state = arg,
                    _ => {}
                }
            }
        }
    }
}
