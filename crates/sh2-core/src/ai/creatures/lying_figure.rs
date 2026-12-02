//! Lying Figure (`chr/scu`, kind 0x200) state machine and AI behaviors (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_scu.c` (`enSCUCtrlMain`, `enSCUCtrlWander`, `enSCUCtrlChase`, `enSCUCtrlAttack`, `enSCUCtrlCrawl`)
//! - PC executable `sh2pc.exe`:
//!   - `0x4c7070` / `0x4c46c0`: `en_scu` control entry point and automatic dispatcher (`0x4c6f50`).
//!   - `0x4c4b30`: `SCU_WANDER` - walks forward +-45 deg, stays within 3500 of origin.
//!   - `0x4c4f50`: `SCU_PRECAUTION` - stands 2..4 loops, turns towards James.
//!   - `0x4c5070`: `SCU_CHASE` - advances at James, calls nearby enemies within 4000 units.
//!   - `0x4c5230`: `SCU_BACKWARD` - retreats when James is closer than 750 units.
//!   - `0x4c5800`: `SCU_CRAWL` - high-speed prone gliding dash (1500 units/s) grabbing at legs (attack 43).
//!   - `0x4c63f0`: `SCU_ATTACK` - bends torso forward and sprays acidic fluid (attack 42).
//!   - `0x4c6900`: `SCU_DOWN` - writhes on floor; regains health/endurance; 80% chance to crawl or get up.
//!
//! # Speeds & Frame Tuning:
//! - Walk root motion: 13.4 units per animation frame (`0x893130` anime 5002, 30 fps = 402 units/s).
//! - Crawl gliding speed: 1,500 units/s.
//! - Acid spray reach: 1,200 units (Normal difficulty).

use crate::ai::creatures::anim::{
    CreatureAnimStateKind, CreatureAnimationController, LyingFigureAnimClips,
};
use crate::ai::creatures::reaction_tables::scu_clip_for_slot;
use crate::ai::creatures::{apply_stage_hp_multipliers, CreatureStats, EnemySpecies, StagePlace};
use crate::ai::pathfinding::{
    check_path_ray_with_source, EnemyPathState, PathEnemyType, RoomForbiddenAreas,
};
use crate::ai::sensory::{
    evaluate_sensory_with_wall_source, normalize_angle, scu_walk_speed_scale, AiWallSource,
    DifficultyLevel, PerceivableTarget, RoomLighting, SensoryNotice, SensoryProfile,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sh2_assets::formats::cld::WallSegment;

/// Authentic Lying Figure specific state enum (`enCtrlSCUSubFunc` / `0x4c6f50`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ScuState {
    #[default]
    Wander = 0,
    Precaution = 1,
    Chase = 2,
    Backward = 3,
    Ambush = 4,
    WaitCar = 5,
    Crawl = 6,
    Attack = 7,
    Damage = 8,
    Confuse = 9,
    Down = 10,
    Dying = 11,
}

/// Authentic Lying Figure crawl recovery probability (`enSCUGetCrawlProbability` `SLUS 0x002ab280` / `sh2pc 0x004c4710`).
pub const SCU_CRAWL_PROBABILITY: f32 = 0.8;

/// Authentic `SLUS_202.28` `enSCUGetFeelRange` (`0x2ab150`) feel ranges by difficulty (mm).
pub const SCU_FEEL_RANGE_MM: [f32; 4] = [400.0, 750.0, 1000.0, 1500.0];

/// Authentic `SLUS_202.28` `enSCUGetRotSpeed` (`0x00164b00`, `0x2ab210`) turn scale × `0.05235988` rad/tick.
pub const SCU_ROT_SPEED_SCALE: [f32; 4] = [0.5, 0.7, 1.0, 1.2];

/// Base rotation quantum per 60 Hz tick (`0.05235988` rad = 3°/tick, `enSCUGetRotSpeed` `0x00164b00`).
pub const SCU_ROT_BASE_RAD_PER_TICK: f32 = 0.052_359_88;

/// Authentic `SLUS_202.28` `enSCUGetAttackProbability` (`0x00164930`, `0x2ab1b0`).
pub const SCU_ATTACK_PROBABILITY: [f32; 4] = [0.2, 0.5, 0.7, 0.8];

/// Authentic `SLUS_202.28` `enSCUGetRepertAttackProbability` (`0x00164a10`, `0x2ab1d0`).
pub const SCU_REPEAT_ATTACK_PROBABILITY: [f32; 4] = [0.0, 0.0, 0.2, 0.5];

/// Authentic `SLUS_202.28` `enSCUGetAttackSpeed` (`0x00164a60`, table `0x002ab1f0`)
/// attack animation speed multipliers `[Beginner, Easy, Normal, Hard]`.
///
/// Applied in `enSCUGetAttackSpeed` (`en_scu.c:2131`) as
/// `SCU_ATTACK_SPEED_SCALE[diff] * (hp_rate / 400.0 + 0.75)`.
pub const SCU_ATTACK_SPEED_SCALE: [f32; 4] = [0.5, 0.5, 0.6, 0.8];

/// Authentic `SLUS_202.28` `EnSCUAnime[2]` (`scu_anim[1]` @ `0x0038c8d0`, `aid 5001`: 15 frames at 30 fps)
/// single-loop hesitation clip duration in seconds (`15.0 / 30.0 = 0.50s`).
pub const SCU_HESITATION_DURATION_SECS: f32 = 15.0 / 30.0;

/// Computes the exact `SLUS_202.28` `enSCUSetMoveCount` (`0x00164cd0`, `en_scu.c:2250-2253`)
/// hesitation duration in seconds: `enSetAnimeCount((int)(6.0 - mode * 0.2) << 11)` loops of
/// `EnSCUAnime[2]` (`SCU_HESITATION_DURATION_SECS = 0.50s`).
#[must_use]
pub fn scu_hesitation_duration_secs(difficulty: DifficultyLevel) -> f32 {
    let mode = difficulty.as_index() as f32;
    let loops = (6.0 - mode * 0.2).floor().max(1.0);
    loops * SCU_HESITATION_DURATION_SECS
}

/// Authentic `SLUS_202.28` `enSCUSetDownTime` (`0x00164c20`, table `0x002ab268`, 5 × `i16`)
/// knockdown durations in 60 Hz ticks `[Beginner, Easy, Normal, Hard, Extra]`.
pub const SCU_DOWN_TIME_TICKS: [i16; 5] = [900, 400, 300, 240, 180];

/// Authentic `SLUS_202.28` `enSCUGetCrawlSpeed` (`0x00164740`, table `0x002ab130`, 5 × `f32`)
/// crawl speed multipliers `[Beginner, Easy, Normal, Hard, Extra]`.
pub const SCU_CRAWL_SPEED_SCALE: [f32; 5] = [1.0, 1.5, 2.0, 2.0, 2.0];

/// Authentic `SLUS_202.28` `EnSCUAnime[1]` (`scu_anim[2]` `aid 5002`: frames `15..=45`, 31 frames @ 30 fps)
/// walk cycle length used for the `enSCUCtrlChase` (`0x00161190`, `en_scu.c:588, 596`) `loop_count >= 1` gate.
pub const SCU_WALK_CYCLE_FRAMES: f32 = 31.0;

/// Leash return timer in 60 Hz ticks (`enSetTimer(param_1, 300)`, `enSCUCtrlWander` `0x001609d0:457`).
pub const SCU_WANDER_RETURN_TICKS: f32 = 300.0;

/// Ambush zone entry (`ambush_data` `SLUS 0x002aac30..0x002ab02c` / `sh2pc 0x00890a0c`, 0 diffs).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScuAmbushEntry {
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
    pub pos_x: f32,
    pub pos_z: f32,
    pub angle_rad: f32,
}

/// Lying Figure controller and state machine instance.
#[derive(Debug, Clone)]
pub struct LyingFigureController {
    pub id: u32,
    pub position: Vec3,
    pub origin_pos: Vec3,
    pub yaw: f32,
    pub state: ScuState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    pub alert_timer: f32,
    pub state_timer: f32,
    pub attack_cooldown: f32,
    pub is_crawling: bool,
    /// `false` = face-down (`lie_dir == 0`, eligible for 80/20 crawl), `true` = face-up (`lie_dir == 1`).
    pub lie_face_up: bool,
    /// True if an overhead obstacle (e.g., car) blocks standing up (`enSCUCheckUpper` `SLUS 0x00164070`).
    pub overhead_blocked: bool,
    /// `enSCUCtrlWaitCar` (`sh2pc.exe` `0x004c5c42`) `work+0x10 |= 8` bit while hiding under a
    /// vehicle (`true` in Vanilla PS2/PC, `false` when `Patches/CreatureVehicleSpawn.cpp` is active).
    pub under_vehicle_collision_bit: bool,
    /// Deterministic roll in `[0.0, 1.0)` used for the 80/20 crawl-vs-stand check (`enSCUCtrlDown` `0x00163010`).
    pub recovery_roll: f32,
    /// Deterministic roll `[0.0, 1.0)` for `enSCUCtrlAttack` (`0x00162910`) commit vs hesitation.
    pub attack_roll: f32,
    /// Deterministic roll `[0.0, 1.0)` for `enSCUCtrlAttack` (`0x00162910`) repeat-attack check.
    pub repeat_attack_roll: f32,
    /// Active ambush entry when in [`ScuState::Ambush`] (`work+0xc0` in `enSCUCtrlAmbush` `0x00161600`).
    pub active_ambush: Option<ScuAmbushEntry>,
    /// Confuse countdown timer in 60 Hz ticks (`600 - 90 * mode`, `enSCUCtrlConfuse` `0x00162ee0`).
    pub confuse_timer_ticks: f32,
    /// Obstacle-avoidance pathfinding state (`enInitPath` `0x00144aa0` / `enSetPath` `0x00144ae0`).
    pub path_state: EnemyPathState,
    /// Last tribe alert target received via `enCommunicateTribe` (`0x00146e40`).
    pub tribe_alert_target: Option<Vec3>,
    /// `true` when spawned with `sub_type == 0x0f` (`15`, `enSCUInitData` `SLUS_202.28` `0x001603b0`,
    /// `en_scu.c:150`) or `sub_type == 0x11` (`17`, `en_scu.c:160`, `*(work + 5) = 0x21`,
    /// `*(work + 2) = 4` `enSCUCtrlEvent` — Stage 5 `ev_prog[3]` `0x0059d4e3` `cb05` blood-trail
    /// transient silhouette): non-hostile cutscene actor (`enSCUCtrlEvent`).
    pub is_event_actor: bool,
    /// `true` when spawned with `sub_type == 0x11` (`17`, `enSCUInitData` `SLUS_202.28` `0x001603b0`,
    /// `en_scu.c:101, 160-163`): keeps `EnSCUAnime[1]` (Walk) and advances forward along `yaw` via
    /// `enSCUCtrlEvent` (`0x00160980`) -> `enSCUAnimeExec` (`0x001642f0`) -> `enSetTransWalk` +
    /// `enMoveExec` (`402.0 mm/s`, Stage 5 `cb05` fog silhouette walk-away, `SH2-227`).
    pub is_event_walk_actor: bool,
    /// `true` when spawned with `sub_type == 0x10` (`16`, `enSCUInitData` `SLUS_202.28` `0x001603b0`, `en_scu.c:156`):
    /// Stage 5 Vachss Rd tunnel First Lying Figure (`*(work + 5) = 0x20`, `0.8x` HP/Endurance).
    pub is_first_tunnel_scu: bool,
    /// One-shot signal emitted when [`Self::is_first_tunnel_scu`] dies (`enSCUCtrlDamage`
    /// `SLUS_202.28` `0x00162bf0:1242-1251`: `_DAT_01126434 |= 0x200` -> `flag(41)`).
    pub first_tunnel_defeated_event: bool,
    /// True once at least one full 31-frame walk cycle (`EnSCUAnime[1]`) has completed in
    /// [`ScuState::Chase`], matching `*(char *)(work + 0xb) != 0` in `enSCUCtrlChase`
    /// (`SLUS_202.28` `0x00161190`, `en_scu.c:588, 595-597`).
    pub walk_loop_completed: bool,
    pub sensory: SensoryProfile,
    pub anim: CreatureAnimationController,
}

impl LyingFigureController {
    /// Create a Lying Figure (`SCU`) at default stage tier (`enSCUInitData`, `SLUS_202.28` `0x001603b0`).
    ///
    /// - HP table (`0x2ab070`): `[120.0, 400.0, 700.0, 1500.0]`
    /// - Endurance table (`0x2ab090`): `[10.0, 190.0, 285.0, 380.0]`
    /// - Auto-recovery (`enSCUAutoRecovery` `0x00164630`, `0x2ab100`): `[0.0, 10.0, 30.0, 60.0]`
    pub fn new(id: u32, position: Vec3, yaw: f32, difficulty: DifficultyLevel) -> Self {
        Self::new_for_stage(id, position, yaw, difficulty, StagePlace::Default)
    }

    /// Create a Lying Figure applying `enSetHP` (`0x001420c0`) stage multipliers for `place`.
    pub fn new_for_stage(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        place: StagePlace,
    ) -> Self {
        Self::new_for_stage_with_subtype(id, position, yaw, difficulty, place, 0)
    }

    /// Create a Lying Figure applying `enSCUInitData` (`SLUS_202.28` `0x001603b0`, `en_scu.c:102..165`)
    /// `sub_type` scaling and special behavior flags:
    /// - `sub_type == 3 | 4`: starts downed/prone (`state = 10` `Down`, `0.3x` HP/END, `en_scu.c:112-120`).
    /// - `sub_type == 5 | 0xd | 0xe`: starts dead corpse (`state = 11` `Dying`, `HP = 0`, `en_scu.c:121-149`).
    /// - `sub_type == 7`: starts crawling (`work+5 |= 0x10`, `state = 6` `Crawl`, `en_scu.c:126-131`).
    /// - `sub_type == 8`: hides prone under a parked vehicle (`work+5 |= 8`, `state = 5` `WaitCar`,
    ///   `en_scu.c:132-137` -> `enSCUCtrlWaitCar` `0x00161b20`).
    /// - `sub_type == 0x0f` (`15`): passive `enSCUCtrlEvent` actor (`HP = 1.0, END = 1.0`).
    /// - `sub_type == 0x10` (`16`): Vachss Rd First Lying Figure (`*(work + 5) = 0x20`, `0.8x` HP/END).
    /// - `sub_type == 0x11` (`17`): passive `enSCUCtrlEvent` silhouette (`*(work + 5) = 0x21`,
    ///   `*(work + 2) = 4`, Stage 5 `ev_prog[3]` `0x0059d4e3`).
    pub fn new_for_stage_with_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        place: StagePlace,
        sub_type: i16,
    ) -> Self {
        const SCU_HP: [f32; 4] = [120.0, 400.0, 700.0, 1500.0];
        const SCU_END: [f32; 4] = [10.0, 190.0, 285.0, 380.0];
        const SCU_REC: [f32; 4] = [0.0, 10.0, 30.0, 60.0];
        let idx = difficulty.as_index();
        let (base_hp, base_end) =
            apply_stage_hp_multipliers(EnemySpecies::LyingFigure, SCU_HP[idx], SCU_END[idx], place);

        let is_event_actor = matches!(sub_type, 0x0f | 0x11);
        let is_event_walk_actor = sub_type == 0x11;
        let is_first_tunnel_scu = sub_type == 0x10;
        let (hp, end) = match sub_type {
            1 => (base_hp * 1.2, base_end * 1.2),
            2 => (base_hp * 0.5, base_end * 0.5),
            3 | 4 => (base_hp * 0.3, base_end * 0.3),
            5 | 0xd | 0xe => (0.0, 0.0),
            0x0f => (1.0, 1.0),
            0x10 => (base_hp * 0.8, base_end * 0.8),
            _ => (base_hp, base_end),
        };
        let (initial_state, initial_sub_state, is_crawling, overhead_blocked, under_vehicle_col) =
            match sub_type {
                3 | 4 => (ScuState::Down, 1, false, false, false),
                5 | 0xd | 0xe => (ScuState::Dying, 0, false, false, false),
                7 => (ScuState::Crawl, 0, true, false, false),
                8 => (ScuState::WaitCar, 0, false, true, true),
                _ => (ScuState::Wander, 0, false, false, false),
            };

        let mut ctrl = Self {
            id,
            position,
            origin_pos: position,
            yaw,
            state: initial_state,
            sub_state: initial_sub_state,
            stats: CreatureStats::new(hp, end, SCU_REC[idx]),
            alert_timer: 0.0,
            state_timer: 0.0,
            attack_cooldown: 0.0,
            is_crawling,
            lie_face_up: false,
            overhead_blocked,
            under_vehicle_collision_bit: under_vehicle_col,
            recovery_roll: 0.5,
            attack_roll: 0.0,
            repeat_attack_roll: 0.5,
            active_ambush: None,
            confuse_timer_ticks: 0.0,
            path_state: EnemyPathState::new(yaw),
            tribe_alert_target: None,
            is_event_actor,
            is_event_walk_actor,
            is_first_tunnel_scu,
            first_tunnel_defeated_event: false,
            walk_loop_completed: false,
            sensory: SensoryProfile::lying_figure(),
            anim: CreatureAnimationController::new_lying_figure(),
        };
        ctrl.anim
            .sync_lying_figure_with_sub(ctrl.state, ctrl.sub_state);
        ctrl
    }

    /// Update Lying Figure state machine and movement (open-arena convenience wrapper).
    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_world(target, lighting, difficulty, &[], None, None, 0.0, dt);
    }

    /// Update Lying Figure state machine with `.cld` wall LOS (`enCheckHitEyes` `0x00145540`),
    /// `enSetPath` (`0x00144ae0`) obstacle avoidance, [`RoomForbiddenAreas`], and tribe alerts
    /// (`enCommunicateTribe` `0x00146e40`, `en_scu.c:343,514,603,661`).
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_world(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        walls: &[WallSegment],
        forbidden: Option<&RoomForbiddenAreas>,
        tribe_alert_pos: Option<Vec3>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        self.update_with_wall_source(
            target,
            lighting,
            difficulty,
            AiWallSource::Slice(walls),
            forbidden,
            tribe_alert_pos,
            path_sway_sample,
            dt,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_wall_source(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        tribe_alert_pos: Option<Vec3>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        self.step_fsm(
            target,
            lighting,
            difficulty,
            wall_source,
            forbidden,
            tribe_alert_pos,
            path_sway_sample,
            dt,
        );

        // `enExecTask` (`0x001413f0`) + `enSCUAnimeExec`: unconditionally synchronize and advance
        // skeletal animation every tick across all states (including `Damage`, `Down`, `Dying`).
        self.anim
            .sync_lying_figure_with_sub(self.state, self.sub_state);
        self.anim.update(dt, self.yaw);
    }

    #[allow(clippy::too_many_arguments)]
    fn step_fsm(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        wall_source: AiWallSource<'_>,
        forbidden: Option<&RoomForbiddenAreas>,
        tribe_alert_pos: Option<Vec3>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        if self.state == ScuState::Dying {
            return;
        }
        if self.is_event_actor {
            // `SLUS_202.28` `enSCUCtrlEvent` (`0x00160980`, `en_scu.c:290-296`) ->
            // `enSCUAnimeExec` (`0x001642f0`) + `enMoveExec`:
            // `sub_type == 0x11` (`*(work + 5) = 0x21`, Stage 5 `cb05` blood-trail silhouette)
            // keeps `EnSCUAnime[1]` (Walk) and translates forward along `yaw` via `enSetTransWalk`
            // (`402.0 mm/s` base walk speed, `SH2-227`). `sub_type == 0x0f` stays stationary (`0x1f`).
            if self.is_event_walk_actor {
                let walk_speed = 402.0;
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;
            }
            return;
        }

        self.stats.update(dt);
        if self.attack_cooldown > 0.0 {
            self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
        }
        self.state_timer += dt;

        // Downed recovery check (`enSCUCtrlDown` `SLUS 0x00163010` / `sh2pc 0x004c6d90`).
        // Evaluated before the standing `health <= 0.0` check so a standing knockdown at 0 HP
        // (`enSCUCtrlDamage` `0x00162bf0`, `en_scu.c:1241-1255`) stays `Down` (writhing/stompable)
        // until finished by a ground hit/stomp or `Beginner` down-timer expiry.
        if self.state == ScuState::Down {
            if self.sub_state == 2 {
                // Case 2 (`en_scu.c:1486-1500`): playing get-up clip `0x16 + lie_dir` with `no_damage`.
                if self.anim.state() == CreatureAnimStateKind::Recovery
                    && self.anim.is_clip_finished()
                {
                    self.stats.no_damage = false;
                    let (notice, _) = evaluate_sensory_with_wall_source(
                        &self.sensory,
                        self.position,
                        self.yaw,
                        self.alert_timer,
                        target,
                        lighting,
                        difficulty,
                        wall_source,
                        0.0,
                    );
                    self.state = if notice == SensoryNotice::None {
                        ScuState::Precaution
                    } else {
                        ScuState::Chase
                    };
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            } else if self.stats.down_timer <= 0.0 {
                if difficulty == DifficultyLevel::Beginner {
                    // Beginner mode dies when down timer expires (`enSCUCtrlDown` `0x00163010` L1455-1462).
                    self.stats.health = 0.0;
                    self.stats.endurance = 0.0;
                    self.state = ScuState::Dying;
                    if self.is_first_tunnel_scu {
                        self.first_tunnel_defeated_event = true;
                    }
                    self.sub_state = 0;
                    return;
                }
                // `enAddHP(50.0)` (`0x00142290`, `en_scu.c:1464`): restores HP and resets endurance.
                self.stats.add_hp(50.0);
                // 80% crawl (`SCU_CRAWL_PROBABILITY = 0.8` `0x002ab280`) when face-down, or forced crawl if overhead blocked (`enSCUCheckUpper` `0x00164070`).
                let should_crawl = (!self.lie_face_up
                    && self.recovery_roll < SCU_CRAWL_PROBABILITY)
                    || self.overhead_blocked;
                if should_crawl {
                    self.is_crawling = true;
                    self.state = ScuState::Crawl;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else {
                    self.is_crawling = false;
                    self.stats.no_damage = true;
                    self.sub_state = 2;
                    self.state_timer = 0.0;
                    let getup_clip = scu_clip_for_slot(0x16 + u8::from(self.lie_face_up));
                    self.anim.restart_transition_to(
                        CreatureAnimStateKind::Recovery,
                        getup_clip,
                        0.0,
                        None,
                        None,
                    );
                }
            }
            return;
        }

        // Death check
        if self.stats.health <= 0.0 {
            self.state = ScuState::Dying;
            if self.is_first_tunnel_scu {
                self.first_tunnel_defeated_event = true;
            }
            self.sub_state = 0;
            return;
        }

        // Damage flinch check (`enSCUCtrlDamage` `0x00162bf0` L1259):
        // Exits when flinch clip finishes AND `hitback_speed == 0.0` -> `Precaution`.
        if self.state == ScuState::Damage || self.stats.flinch_timer > 0.0 {
            self.state = ScuState::Damage;
            if self.anim.state() == CreatureAnimStateKind::Flinch
                && self.anim.is_clip_finished()
                && self.stats.hitback_speed == 0.0
            {
                self.stats.flinch_timer = 0.0;
                self.state = ScuState::Precaution;
                self.sub_state = 0;
                self.state_timer = 0.0;
            }
            return;
        }

        // Sensory evaluation with `.cld` wall LOS (`enCheckHitEyes2` `0x00145770`)
        let (notice, new_alert) = evaluate_sensory_with_wall_source(
            &self.sensory,
            self.position,
            self.yaw,
            self.alert_timer,
            target,
            lighting,
            difficulty,
            wall_source,
            dt,
        );
        self.alert_timer = new_alert;
        if let Some(alert_pos) = tribe_alert_pos {
            self.tribe_alert_target = Some(alert_pos);
        }

        let dx = target.position.x - self.position.x;
        let dz = target.position.z - self.position.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let target_dir = dx.atan2(dz);

        let diff_idx = difficulty.as_index();
        let feel_range = SCU_FEEL_RANGE_MM[diff_idx];
        let rot_speed_rad_s = SCU_ROT_SPEED_SCALE[diff_idx] * SCU_ROT_BASE_RAD_PER_TICK * 60.0;

        match self.state {
            ScuState::Wander => {
                // `enSCUCtrlWander` (`SLUS_202.28` `0x001609d0` lines 343-482):
                // Tribe alert, sound, or `dist < feel_range` (non-Beginner) -> Precaution;
                // Direct sight -> Attack (`2`) or Chase (`1`); leash `3500.0` mm with `300`-tick return.
                if tribe_alert_pos.is_some()
                    || notice == SensoryNotice::AuditoryContact
                    || (dist < feel_range && difficulty != DifficultyLevel::Beginner)
                {
                    self.state = ScuState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                    return;
                }
                if notice == SensoryNotice::InAttackRange {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }
                if notice == SensoryNotice::VisualContact {
                    self.state = ScuState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                    return;
                }

                let odx = self.position.x - self.origin_pos.x;
                let odz = self.position.z - self.origin_pos.z;
                if odx * odx + odz * odz > 3500.0 * 3500.0 {
                    self.turn_towards((-odx).atan2(-odz), rot_speed_rad_s * dt);
                    if self.state_timer >= SCU_WANDER_RETURN_TICKS / 60.0 {
                        // `enSCUCtrlWander` (`0x001609d0:372-383`): reset wander origin after 300 ticks
                        self.origin_pos = self.position;
                        self.state_timer = 0.0;
                    }
                }
                self.position.x += self.yaw.sin() * 402.0 * dt;
                self.position.z += self.yaw.cos() * 402.0 * dt;
            }

            ScuState::Precaution => {
                // `enSCUCtrlPrecaution` (`SLUS_202.28` `0x00160fe0` lines 508-533):
                // Turns at `enSCUGetRotSpeed`; transitions on `enSCUCanSeePlayer` (`2`->Attack,
                // `1` && `dist > 500.0` -> Chase, else `dist > attack_range` -> Wander).
                let aim_dir = if notice == SensoryNotice::None {
                    self.tribe_alert_target.map_or(target_dir, |p| {
                        (p.x - self.position.x).atan2(p.z - self.position.z)
                    })
                } else {
                    target_dir
                };
                self.turn_towards(aim_dir, rot_speed_rad_s * dt);
                if notice == SensoryNotice::InAttackRange {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                } else if notice == SensoryNotice::VisualContact && dist > 500.0 {
                    self.state = ScuState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    self.path_state.init(self.yaw);
                } else if notice == SensoryNotice::None
                    && tribe_alert_pos.is_none()
                    && dist > self.sensory.attack_ranges[diff_idx]
                    // Transitional clip-end stand-in (`0.5s`): `enSCUCtrlPrecaution` (`0x00160fe0`)
                    // checks `.anm` completion (`*(short *)(work + 0x14) == -1`) once animation
                    // playback state is plumbed into `update()`.
                    && self.state_timer >= 0.5
                {
                    self.state = ScuState::Wander;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Chase => {
                // `enSCUCtrlChase` (`SLUS_202.28` `0x00161190` lines 566-613):
                // `sub_state == 0` starts `EnSCUAnime[1]` (31-frame walk loop @ 30 fps) and clears
                // `*(char *)(work + 0xb)` (`walk_loop_completed`). Both `Chase -> Attack` (`L588`)
                // and `Chase -> Backward` (`L595-597`) require `walk_loop_completed == true`.
                if self.sub_state == 0 {
                    self.walk_loop_completed = false;
                    self.sub_state = 1;
                }
                let walk_scale = scu_walk_speed_scale(difficulty, self.stats.hp_rate);
                let walk_cycle_secs = SCU_WALK_CYCLE_FRAMES / (30.0 * walk_scale.max(0.01));
                if self.state_timer >= walk_cycle_secs {
                    self.walk_loop_completed = true;
                }

                let steer_dir =
                    if !wall_source.is_empty() || forbidden.is_some_and(|f| !f.rects.is_empty()) {
                        let ticks = (dt * 60.0).round().max(1.0) as i16;
                        self.path_state.cur_angle = self.yaw;
                        self.path_state.set_path(
                            PathEnemyType::LyingFigure,
                            self.position,
                            target.position,
                            path_sway_sample,
                            ticks,
                            |a, b| check_path_ray_with_source(a, b, 150.0, wall_source, forbidden),
                        );
                        self.path_state.target_angle
                    } else {
                        target_dir
                    };
                self.turn_towards(steer_dir, rot_speed_rad_s * dt);

                // `enSCUCtrlChase` (`SLUS_202.28` `0x00161190`, `en_scu.c:588-600`):
                // Check `Chase -> Attack` FIRST (`lVar1 == 2 && *(char *)(work + 0xb) != 0`),
                // then `Chase -> Backward` in the `else if` branch (`dist < 750.0 &&
                // *(char *)(work + 0xb) != 0 && difficulty != Beginner`).
                let angle_diff = (normalize_angle(target_dir - self.yaw)).abs();
                if self.walk_loop_completed
                    && (notice == SensoryNotice::InAttackRange
                        || (wall_source.is_empty()
                            && dist <= self.sensory.attack_ranges[diff_idx]
                            && angle_diff <= self.sensory.attack_half_angles[diff_idx]))
                {
                    self.state = ScuState::Attack;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }

                if self.walk_loop_completed
                    && dist < 750.0
                    && difficulty != DifficultyLevel::Beginner
                {
                    self.state = ScuState::Backward;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                    return;
                }

                // HP-scaled walk speed (`enSCUGetWalkSpeed` `0x001646a0`)
                let speed_rate = normalize_angle(target_dir - self.yaw)
                    .cos()
                    .clamp(0.25, 1.0);
                let walk_speed = 402.0 * walk_scale * speed_rate;
                self.position.x += self.yaw.sin() * walk_speed * dt;
                self.position.z += self.yaw.cos() * walk_speed * dt;

                // Lost contact (`enSCUCtrlChase` `0x00161190:592-612`): immediate return when `notice == None && dist > feel_range`
                if notice == SensoryNotice::None && dist > feel_range {
                    self.state = if tribe_alert_pos.is_some() {
                        ScuState::Precaution
                    } else {
                        ScuState::Wander
                    };
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Backward => {
                // `enSCUCtrlBackward` (`SLUS_202.28` `0x00161420`)
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                let walk_speed = 402.0 * scu_walk_speed_scale(difficulty, self.stats.hp_rate);
                self.position.x -= self.yaw.sin() * walk_speed * dt;
                self.position.z -= self.yaw.cos() * walk_speed * dt;

                if dist >= 750.0 {
                    self.state = ScuState::Chase;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Crawl => {
                // `enSCUCtrlCrawl` (`SLUS_202.28` `0x00161c20` lines 913-975) +
                // `enSCUGetCrawlSpeed` (`0x00164740`, table `0x002ab130`):
                // `1500.0 * SCU_CRAWL_SPEED_SCALE[mode] * (hp_rate / 400.0 + 0.75)` mm/s.
                // Crawl timer is centered at `180` ticks (`3.0` s) and never resets on proximity;
                // on expiry: Beginner dies (`en_scu.c:957-964`), other modes call `enAddHP(10.0)`
                // (`0x41200000`) and play get-up clip `0x16` with `no_damage` (`en_scu.c:966-973`).
                let crawl_speed =
                    1500.0 * SCU_CRAWL_SPEED_SCALE[diff_idx] * (self.stats.hp_rate / 400.0 + 0.75);
                self.turn_towards(target_dir, rot_speed_rad_s * dt);
                self.position.x += self.yaw.sin() * crawl_speed * dt;
                self.position.z += self.yaw.cos() * crawl_speed * dt;

                if self.state_timer >= 180.0 / 60.0 {
                    self.is_crawling = false;
                    self.overhead_blocked = false;
                    if difficulty == DifficultyLevel::Beginner {
                        self.stats.health = 0.0;
                        self.stats.endurance = 0.0;
                        self.state = ScuState::Dying;
                        self.sub_state = 0;
                        self.state_timer = 0.0;
                    } else {
                        self.stats.add_hp(10.0);
                        self.stats.no_damage = true;
                        self.state = ScuState::Down;
                        self.sub_state = 2;
                        self.state_timer = 0.0;
                        let getup_clip = scu_clip_for_slot(0x16);
                        self.anim.restart_transition_to(
                            CreatureAnimStateKind::Recovery,
                            getup_clip,
                            0.0,
                            None,
                            None,
                        );
                    }
                }
            }

            ScuState::Attack => {
                // `enSCUCtrlAttack` (`SLUS_202.28` `0x00162910` lines 1158-1208):
                // - `sub_state == 0`: roll against `SCU_ATTACK_PROBABILITY[mode]` (`0x2ab1b0`).
                //   Commit -> restart `ACID_SPRAY` (`sub_state = 1`); else hesitate (`sub_state = 2`).
                // - `sub_state == 1`: aim at player (`enSCUGetAimingSpeed`), wait for `.anm` end;
                //   on finish, repeat if `roll < SCU_REPEAT_ATTACK_PROBABILITY[mode]` && still in
                //   attack range, else retreat `Backward` when `dist < 750.0` (non-Beginner) or `Chase`.
                // - `sub_state == 2`: hesitation (`STAND`) before re-evaluating range.
                match self.sub_state {
                    0 => {
                        if self.attack_roll < SCU_ATTACK_PROBABILITY[diff_idx] {
                            let mut clip = LyingFigureAnimClips::ACID_SPRAY;
                            clip.fps *= self.attack_speed_scale(difficulty);
                            self.anim.restart_transition_to(
                                CreatureAnimStateKind::AttackPrimary,
                                clip,
                                0.0,
                                Some((
                                    LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_START,
                                    LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_END,
                                )),
                                Some((
                                    LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_START,
                                    LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_END,
                                )),
                            );
                            self.sub_state = 1;
                            self.state_timer = 0.0;
                        } else {
                            self.sub_state = 2;
                            self.state_timer = 0.0;
                        }
                    }
                    1 => {
                        self.turn_towards(target_dir, rot_speed_rad_s * dt);
                        if self.anim.state() == CreatureAnimStateKind::AttackPrimary
                            && self.anim.is_clip_finished()
                        {
                            let in_range = notice == SensoryNotice::InAttackRange
                                || (wall_source.is_empty()
                                    && dist <= self.sensory.attack_ranges[diff_idx]
                                    && normalize_angle(target_dir - self.yaw).abs()
                                        <= self.sensory.attack_half_angles[diff_idx]);
                            if self.repeat_attack_roll < SCU_REPEAT_ATTACK_PROBABILITY[diff_idx]
                                && in_range
                            {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else if dist < 750.0 && difficulty != DifficultyLevel::Beginner {
                                self.state = ScuState::Backward;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = ScuState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                    _ => {
                        // `enSCUCtrlAttack` (`SLUS_202.28` `0x00162910`, `en_scu.c:1139-1156`):
                        // wait for `enSCUSetMoveCount` (`0x00164cd0`) Stand loops to complete, then
                        // only re-roll Attack immediately when `dist < 750.0` mm; otherwise return
                        // to `Chase` (requiring a full 31-frame walk cycle before attacking again).
                        if self.state_timer >= scu_hesitation_duration_secs(difficulty) {
                            if dist < 750.0 {
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            } else {
                                self.state = ScuState::Chase;
                                self.sub_state = 0;
                                self.state_timer = 0.0;
                            }
                        }
                    }
                }
            }

            ScuState::Damage => {}

            ScuState::Ambush => {
                // `enSCUCtrlAmbush` (`SLUS 0x00161600` / `sh2pc 0x004c57f0`).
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
                            self.turn_towards(adx.atan2(adz), 3.0 * dt);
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

            ScuState::WaitCar => {
                // `enSCUCtrlWaitCar` (`SLUS 0x00161b20` / `sh2pc 0x004c5bd0`):
                // lies under car until player enters 2000.0 mm, then faces player and enters Crawl.
                if dist < 2000.0 {
                    self.yaw = target_dir;
                    self.under_vehicle_collision_bit = false;
                    self.is_crawling = true;
                    self.state = ScuState::Crawl;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Confuse => {
                // `enSCUCtrlConfuse` (`SLUS 0x00162ee0` / `sh2pc 0x004c6cd0`):
                // stunned for `600 - 90 * mode` ticks, then transitions to Precaution.
                if self.sub_state == 0 {
                    self.confuse_timer_ticks = (600 - 90 * difficulty.as_index() as i32) as f32;
                    self.sub_state = 2;
                }
                self.confuse_timer_ticks -= dt * 60.0;
                if self.confuse_timer_ticks <= 0.0 {
                    self.state = ScuState::Precaution;
                    self.sub_state = 0;
                    self.state_timer = 0.0;
                }
            }

            ScuState::Down | ScuState::Dying => {}
        }
    }

    /// Authentic `enSCUGetAttackSpeed` (`SLUS_202.28` `0x00164a60`, `en_scu.c:2131`) playback speed scale.
    #[inline]
    pub fn attack_speed_scale(&self, difficulty: DifficultyLevel) -> f32 {
        SCU_ATTACK_SPEED_SCALE[difficulty.as_index()] * (self.stats.hp_rate / 400.0 + 0.75)
    }

    /// Places this Lying Figure into [`ScuState::WaitCar`] (`Enemy_List` `sub_type == 8`,
    /// `enSCUInitData` `0x001603b0:132-137` -> `enSCUCtrlWaitCar` `0x00161b20`),
    /// applying `Patches/CreatureVehicleSpawn.cpp` (`0x004c5c42`) when `enable_sh2ee_world_fixes` is `true`.
    pub fn spawn_under_car(&mut self, enable_sh2ee_world_fixes: bool) {
        self.state = ScuState::WaitCar;
        self.sub_state = 0;
        self.state_timer = 0.0;
        self.overhead_blocked = true;
        self.under_vehicle_collision_bit = !enable_sh2ee_world_fixes;
        self.anim
            .sync_lying_figure_with_sub(self.state, self.sub_state);
    }

    /// Turn smoothly towards desired direction.
    fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }

    /// Apply damage to Lying Figure.
    pub fn receive_hit(&mut self, ap: f32, sp: f32, roll: f32) {
        if self.is_event_actor {
            return;
        }
        let knocked_down = self.stats.take_damage(ap, sp, roll);
        if self.stats.health <= 0.0 {
            self.state = ScuState::Dying;
            if self.is_first_tunnel_scu {
                self.first_tunnel_defeated_event = true;
            }
        } else if knocked_down {
            self.state = ScuState::Down;
            self.is_crawling = false;
        } else {
            self.state = ScuState::Damage;
        }
        self.anim.sync_lying_figure(self.state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn test_lying_figure_state_transitions() {
        let mut scu =
            LyingFigureController::new(1, Vec3::new(0.0, 0.0, 0.0), 0.0, DifficultyLevel::Normal);
        assert_eq!(scu.state, ScuState::Wander);

        // Player appears ahead in lit room (1500 units): `enSCUCtrlWander` (`0x00161300`)
        // transitions immediately to `Chase` on visual contact.
        let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1500.0), PI, false, false);
        scu.update(&target, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
        assert_eq!(scu.state, ScuState::Chase);

        // Player behind within feel range (1000 mm < 2500 mm Normal feel range) triggers `Precaution`.
        let mut scu_alert =
            LyingFigureController::new(2, Vec3::new(0.0, 0.0, 0.0), 0.0, DifficultyLevel::Normal);
        let behind = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1000.0), 0.0, false, false);
        scu_alert.update(&behind, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
        assert_eq!(scu_alert.state, ScuState::Precaution);

        // Damage knockdown test (`enReduceHP` 0x00142200: AP reduces both HP and Endurance;
        // `enSetHitBack` 0x00142630: SP drives hitback impulse `sp * 2.0`).
        scu.receive_hit(300.0, 40.0, 0.5); // AP=300 exceeds endurance (285) -> Down
        assert_eq!(scu.state, ScuState::Down);
        assert_eq!(scu.stats.health, 400.0);
        assert_eq!(scu.stats.endurance, 0.0);
        assert_eq!(scu.stats.hitback_speed, 80.0);
    }

    #[test]
    fn test_lying_figure_wait_car_confuse_and_80_20_crawl_recovery() {
        let mut scu = LyingFigureController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        scu.state = ScuState::WaitCar;
        let far = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2500.0), 0.0, false, false);
        scu.update(&far, RoomLighting::Lit, DifficultyLevel::Normal, 1.0 / 60.0);
        assert_eq!(scu.state, ScuState::WaitCar);

        let near = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1500.0), 0.0, false, false);
        scu.update(
            &near,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(scu.state, ScuState::Crawl);

        // 80/20 crawl recovery: roll 0.85 (>= 0.8) enters get-up (`sub_state = 2`, `no_damage = true`)
        // and transitions to `Precaution` once the get-up clip (`0x16`) completes (`enSCUCtrlDown` `0x00163010`).
        scu.state = ScuState::Down;
        scu.sub_state = 1;
        scu.stats.down_timer = 0.0;
        scu.recovery_roll = 0.85;
        scu.overhead_blocked = false;
        let far_behind = PerceivableTarget::new(Vec3::new(0.0, 0.0, -2500.0), 0.0, false, false);
        scu.update(
            &far_behind,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(scu.state, ScuState::Down);
        assert_eq!(scu.sub_state, 2);
        assert!(scu.stats.no_damage);
        for _ in 0..100 {
            scu.update(
                &far_behind,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
            if scu.state != ScuState::Down {
                break;
            }
        }
        assert_eq!(scu.state, ScuState::Precaution);
        assert!(!scu.stats.no_damage);

        // Confuse expires after 600 - 90*2 = 420 ticks -> Precaution (tested with unseen target
        // outside Lit sight range so Precaution does not immediately transition to Chase).
        let unseen = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1000.0), 0.0, false, false);
        scu.state = ScuState::Confuse;
        scu.sub_state = 0;
        for _ in 0..421 {
            scu.update(
                &unseen,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
        }
        assert_eq!(scu.state, ScuState::Precaution);
    }

    #[test]
    fn test_lying_figure_chase_wall_los_gates_attack_and_crawl_exits_close_range() {
        use sh2_assets::formats::cld::WallSegment;

        // 1. `.cld` wall between Lying Figure and James blocks `Chase -> Attack` even inside range.
        let mut scu = LyingFigureController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        scu.state = ScuState::Chase;
        let wall = [WallSegment {
            start: [-1000.0, 500.0],
            end: [1000.0, 500.0],
            y_top: -2000.0,
            y_bottom: 200.0,
            group: 1,
            material: 0,
        }];
        let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 900.0), 0.0, true, false);
        scu.update_with_wall_source(
            &target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&wall),
            None,
            None,
            0.0,
            1.0 / 60.0,
        );
        assert_ne!(
            scu.state,
            ScuState::Attack,
            "Lying Figure must not transition Chase -> Attack through a blocking wall"
        );

        // 2. `ScuState::Crawl` exits cleanly even when James stands within 300.0 mm (`enSCUCtrlCrawl` `0x00161c20`).
        let mut crawler = LyingFigureController::new(4, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        crawler.state = ScuState::Crawl;
        crawler.is_crawling = true;
        crawler.state_timer = 0.0;
        let close_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 150.0), 0.0, true, false);
        for _ in 0..200 {
            crawler.update(
                &close_target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
            if crawler.state != ScuState::Crawl {
                break;
            }
        }
        assert_eq!(crawler.state, ScuState::Down);
        assert_eq!(crawler.sub_state, 2);
        assert!(!crawler.is_crawling);
        assert!(crawler.stats.no_damage);
    }

    #[test]
    fn test_lying_figure_chase_requires_full_walk_cycle_before_backward_or_attack() {
        // `enSCUCtrlChase` (`SLUS_202.28` `0x00161190`, `en_scu.c:588, 595-597`):
        // Both `Chase -> Attack` and `Chase -> Backward` are gated on `*(char *)(work + 0xb) != 0`
        // (1 full 31-frame walk cycle = `31 / (30 * walk_scale)` seconds).
        let mut scu = LyingFigureController::new(5, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        scu.state = ScuState::Chase;
        scu.sub_state = 0;
        scu.state_timer = 0.0;

        // Player stands right inside Wooden Plank reach (`600 mm < 750 mm` Backward threshold),
        // with LOS occluded (`notice != InAttackRange`) so `enSCUCtrlChase` (`en_scu.c:595-597`)
        // takes the `else if` Backward branch once `walk_loop_completed` becomes true.
        let close_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 600.0), PI, false, false);
        let wall = [WallSegment {
            start: [-1000.0, 550.0],
            end: [1000.0, 550.0],
            y_top: -2000.0,
            y_bottom: 200.0,
            group: 1,
            material: 0,
        }];

        // First 0.5s (< ~1.033s full walk cycle on Normal at 100% HP): MUST stay in Chase
        // rather than snapping immediately into Backward or Attack on frame 0.
        for _ in 0..30 {
            scu.update_with_wall_source(
                &close_target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                AiWallSource::Slice(&wall),
                None,
                None,
                0.0,
                1.0 / 60.0,
            );
            assert_eq!(
                scu.state,
                ScuState::Chase,
                "Lying Figure must complete 1 walk cycle before Backward/Attack"
            );
            assert!(!scu.walk_loop_completed);
        }

        // Advance past the 31-frame walk cycle (`~1.033s`): now `walk_loop_completed` flips true
        // and Lying Figure transitions to `Backward` (since `dist < 750.0` on Normal).
        for _ in 0..40 {
            scu.update_with_wall_source(
                &close_target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                AiWallSource::Slice(&wall),
                None,
                None,
                0.0,
                1.0 / 60.0,
            );
            if scu.state != ScuState::Chase {
                break;
            }
        }
        assert!(scu.walk_loop_completed);
        assert_eq!(scu.state, ScuState::Backward);

        // Same gate for `Chase -> Attack` at spit range (`1350 mm` -> after 1 walk cycle ~415 mm
        // forward, `dist ~935 mm`, inside Normal `1200 mm` attack range and outside `750 mm` Backward).
        let mut spitter = LyingFigureController::new(6, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        spitter.state = ScuState::Chase;
        spitter.sub_state = 0;
        spitter.state_timer = 0.0;
        let spit_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1350.0), PI, false, false);
        spitter.update(
            &spit_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(spitter.state, ScuState::Chase);
        assert!(!spitter.walk_loop_completed);

        for _ in 0..70 {
            spitter.update(
                &spit_target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
            if spitter.state != ScuState::Chase {
                break;
            }
        }
        assert!(spitter.walk_loop_completed);
        assert_eq!(spitter.state, ScuState::Attack);
    }

    #[test]
    fn test_sh2_227_cb05_event_subtype_0x11_walks_forward_into_fog() {
        // `SLUS_202.28` `enSCUInitData` `case 0x11` (`0x001603b0`, `en_scu.c:101, 160-163`) +
        // `enSCUCtrlEvent` (`0x00160980`): Stage 5 `cb05` blood-trail transient Lying Figure
        // keeps `EnSCUAnime[1]` (Walk) and shambling forward along `yaw = 0.0` (`+Z`) at `402.0 mm/s`.
        let spawn = Vec3::new(2125.0, 0.0, -32_300.0);
        let mut walker = LyingFigureController::new_for_stage_with_subtype(
            0,
            spawn,
            0.0,
            DifficultyLevel::Normal,
            StagePlace::Default,
            0x11,
        );
        assert!(walker.is_event_actor);
        assert!(walker.is_event_walk_actor);

        let target = PerceivableTarget::new(Vec3::new(3175.0, 0.0, -38_702.0), 0.0, false, false);
        for _ in 0..60 {
            walker.update(
                &target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
        }
        assert!(
            (walker.position.z - (spawn.z + 402.0)).abs() < 1.0,
            "sub_type 0x11 must advance +402 mm along +Z in 1.0s, got {:?}",
            walker.position
        );
        assert_eq!(walker.state, ScuState::Wander);

        // `sub_type == 0x0f` (pre-battle tunnel pose `0x1f`) must stay stationary.
        let mut stationary = LyingFigureController::new_for_stage_with_subtype(
            1,
            spawn,
            0.0,
            DifficultyLevel::Normal,
            StagePlace::Default,
            0x0f,
        );
        assert!(stationary.is_event_actor);
        assert!(!stationary.is_event_walk_actor);
        for _ in 0..60 {
            stationary.update(
                &target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
        }
        assert_eq!(stationary.position, spawn);
    }

    #[test]
    fn test_sub_type_8_spawns_prone_wait_car_and_crawls_out_on_approach() {
        // Stage 5 cb18/sb18 van Lying Figure (`id 264`, `sub_type == 8`, `enSCUInitData` `0x001603b0:132-137`)
        let van_pos = Vec3::new(-32_000.0, 0.0, 33_500.0);
        let mut scu = LyingFigureController::new_for_stage_with_subtype(
            264,
            van_pos,
            std::f32::consts::PI,
            DifficultyLevel::Normal,
            StagePlace::Default,
            8,
        );
        assert_eq!(scu.state, ScuState::WaitCar);
        assert!(scu.overhead_blocked);
        assert!(scu.under_vehicle_collision_bit);
        assert_eq!(
            scu.anim.current_clip(),
            LyingFigureAnimClips::WRITHING,
            "WaitCar must play prone WRITHING clip (slot 0x18, enSCUCtrlWaitCar 0x00161b20:825), not STAND"
        );

        // Far player (2500 mm away >= 2000 mm trigger) -> stays WaitCar & stationary
        let far_target =
            PerceivableTarget::new(van_pos + Vec3::new(0.0, 0.0, -2500.0), 0.0, false, false);
        for _ in 0..30 {
            scu.update(
                &far_target,
                RoomLighting::Lit,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
        }
        assert_eq!(scu.state, ScuState::WaitCar);
        assert_eq!(scu.position, van_pos);
        assert_eq!(scu.anim.current_clip(), LyingFigureAnimClips::WRITHING);

        // Player enters < 2000 mm -> transitions to Crawl (PRONE_CRAWL) and crawls toward player
        let near_target =
            PerceivableTarget::new(van_pos + Vec3::new(1500.0, 0.0, 0.0), 0.0, false, false);
        scu.update(
            &near_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(scu.state, ScuState::Crawl);
        assert!(scu.is_crawling);
        assert!(!scu.under_vehicle_collision_bit);
        assert_eq!(scu.anim.current_clip(), LyingFigureAnimClips::PRONE_CRAWL);

        // `sub_type == 7` spawns crawling (`enSCUInitData:126-131`)
        let crawler = LyingFigureController::new_for_stage_with_subtype(
            276,
            Vec3::ZERO,
            0.0,
            DifficultyLevel::Normal,
            StagePlace::Default,
            7,
        );
        assert_eq!(crawler.state, ScuState::Crawl);
        assert!(crawler.is_crawling);
        assert_eq!(
            crawler.anim.current_clip(),
            LyingFigureAnimClips::PRONE_CRAWL
        );
    }
}
