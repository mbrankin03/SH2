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
    check_path_ray_for_enemy, wall_source_has_geometry, EnemyPathState, PathEnemyType,
    RoomForbiddenAreas,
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

mod ambush;
mod down_and_crawl;
mod fsm;
#[cfg(test)]
mod tests;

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

/// Authentic `SLUS_202.28` `EnSCUAnime[2]` (`scu_anim[1]` @ `0x0038c8dc`, `aid 5001`: 15 frames at 30 fps)
/// single-loop hesitation clip duration in seconds (`15.0 / 30.0 = 0.50s`).
pub const SCU_HESITATION_DURATION_SECS: f32 = 15.0 / 30.0;

/// Computes the exact `SLUS_202.28` `enSCUSetMoveCount` (`0x00164cd0`, `en_scu.c:2250-2253`) /
/// `sh2pc.exe` `FUN_004c4750` (`0x004c4750`) + `enSetAnimeCount` (`0x00146b40` / `sh2pc.exe`
/// `FUN_004a80e0` `0x004a80e0`) deterministic (zero-sway mean) hesitation duration in seconds.
///
/// `enSCUSetMoveCount` draws `shSway1f(-2.0, 0.5)` (`sh2pc.exe` `FUN_00448770`, symmetric
/// zero-mean hyperbolic sway in `(-2.0, +2.0]`, giving `3..=7` half-cycles around the
/// deterministic zero-sway mean `n = (int)(6.0 - mode * 0.2)`) and passes `n << 11` into
/// `enSetAnimeCount`, which computes `(param_2 * frames * 0x960) >> 12 = (n * 0.5) * (frames * 0x960)`,
/// yielding `n * 0.5` cycles of `EnSCUAnime[2]` (`scu_anim[1]` @ `0x0038c8dc`, 15 frames @ 30 fps
/// = `0.50s` per cycle): `[1.50s, 1.25s, 1.25s, 1.25s]` for `[Beginner, Easy, Normal, Hard]`.
#[must_use]
pub fn scu_hesitation_duration_secs(difficulty: DifficultyLevel) -> f32 {
    let mode = difficulty.as_index() as f32;
    let half_cycles = (6.0 - mode * 0.2).floor().max(1.0);
    (half_cycles * 0.5) * SCU_HESITATION_DURATION_SECS
}

/// Authentic `SLUS_202.28` `enSCUSetDownTime` (`0x00164c20`, table `0x002ab268`, 5 × `i16`)
/// knockdown durations in 60 Hz ticks `[Beginner, Easy, Normal, Hard, Extra]`.
pub const SCU_DOWN_TIME_TICKS: [i16; 5] = [900, 400, 300, 240, 180];

/// Authentic `SLUS_202.28` `enSCUCtrlDown` (`0x00163010`, `en_scu.c:1399, 1548`) downed-hit
/// recovery countdown in 60 Hz ticks (`0x5a` = `90` ticks = `1.5s`).
pub const SCU_DOWNED_HIT_RECOVERY_TICKS: f32 = 90.0;

/// Authentic `SLUS_202.28` `enSCUCtrlDown` (`0x00163010`, `en_scu.c:1429`) writhe-to-crawl
/// transition countdown in 60 Hz ticks (`0x3c` = `60` ticks = `1.0s`).
pub const SCU_WRITHE_TO_CRAWL_TICKS: f32 = 60.0;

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
    /// Active wander goal in PS2 mm (`work+0xb0` in `enSCUCtrlWander` `0x001609d0:400-468`).
    pub wander_target: Vec3,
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
    /// - `sub_type == 6`: Prison South standing variant (`sh2pc.exe` `0x004c4e1a`: clears `work+4` bit 1, `1.0x` HP/END).
    /// - `sub_type == 7 | 0x12`: starts crawling (`en_scu.c:126-131` / `sh2pc.exe` `0x004c4d38`:
    ///   `0x12` = Stage 54 BFaW sets `work+4 |= 0x20` and falls through into `7` `ScuState::Crawl`).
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
                7 | 0x12 => (ScuState::Crawl, 0, true, false, false),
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
            wander_target: position + Vec3::new(yaw.sin() * 1000.0, 0.0, yaw.cos() * 1000.0),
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
        // skeletal animation every tick across all states (including `Damage`, `Down`, `Dying`),
        // scaled by `enSCUGetWalkSpeed` (`0x001646a0`) or `enSCUGetCrawlSpeed` (`0x00164740`)
        // so locomotion playback matches world speed (`SH2-399`; `Attack` already scales `clip.fps`).
        self.anim
            .sync_lying_figure_with_sub(self.state, self.sub_state);
        let anim_speed_scale = match self.state {
            ScuState::Wander | ScuState::Chase | ScuState::Backward => {
                scu_walk_speed_scale(difficulty, self.stats.hp_rate)
            }
            ScuState::Crawl => {
                SCU_CRAWL_SPEED_SCALE[difficulty.as_index()] * (self.stats.hp_rate / 400.0 + 0.75)
            }
            _ => 1.0,
        };
        self.anim.set_playback_rate_scale(anim_speed_scale);
        self.anim.update(dt, self.yaw);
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
        if self.state == ScuState::Damage {
            self.stats.flinch_timer = self.anim.current_clip().duration_seconds();
        }
    }
}
