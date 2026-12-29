//! Mannequin (`chr/mkn`, kind 0x201) state machine and AI behaviors (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_mkn.c` (`enMKNCtrlMannequin`, `enMKNCtrlWander`, `enMKNCtrlChase`, `enMKNCtrlAround`, `enMKNCtrlAttack`)
//! - PC executable `sh2pc.exe`:
//!   - `0x4c0d70`..`0x4c38dc`: Mannequin control logic.
//!   - `0x4c18f0`: `MKN_STAY` - motionless pose. Wakes when flashlight beam enters 2,250 units and 40° angle, or player approaches within 900 units (`0x4c0eb0`). Alerts nearby mannequins within 1,000 units.
//!   - `0x4c2420`: `MKN_WANDER` - wander targets 1,500 units away, stays within 5,000 units of spawn.
//!   - `0x4c2950`: `MKN_CHASE` - advances at player.
//!   - `0x4c2a90`: `MKN_CIRCLE` - when line of sight is broken, flanks to a point 1,000 units away, 120° off player's facing.
//!   - `0x4c2c70`: `MKN_ATTACK` - alternates arm swing (attack 44) and kick (attack 45).
//!
//! # Speeds:
//! - Walk root motion: 19.2 units per frame (`0x893070` anime 1, 30 fps = 576 units/s).
//! - Normal health: 490 HP (70% of Lying Figure).

use crate::ai::creatures::anim::{
    CreatureAnimStateKind, CreatureAnimationController, MannequinAnimClips,
};
use crate::ai::creatures::reaction_tables::mkn_clip_for_slot;
use crate::ai::creatures::{apply_stage_hp_multipliers, CreatureStats, EnemySpecies, StagePlace};
use crate::ai::pathfinding::{
    check_path2_ray, check_path_ray_for_enemy, wall_source_has_geometry, EnemyPathState,
    PathEnemyType, RoomForbiddenAreas,
};
use crate::ai::sensory::{
    evaluate_sensory_with_wall_source, is_lit_by_flashlight, mkn_walk_speed_scale, normalize_angle,
    AiWallSource, DifficultyLevel, PerceivableTarget, RoomLighting, SensoryNotice, SensoryProfile,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sh2_assets::formats::cld::WallSegment;

mod combat_states;
mod fsm;
#[cfg(test)]
mod tests;

/// Authentic `SLUS_202.28` `enMKNGetFeelRange` (`0x00157330`, `0x2aa560`) feel ranges (mm).
pub const MKN_FEEL_RANGE_MM: [f32; 4] = [400.0, 750.0, 1000.0, 1500.0];

/// Authentic `SLUS_202.28` `enMKNGetAttackProbability` (`0x001573a0`, `0x2aa580`).
pub const MKN_ATTACK_PROBABILITY: [f32; 4] = [0.02, 0.5, 0.8, 0.9];

/// Authentic `SLUS_202.28` `enMKNGetRepertAttackProbability` (`0x00157410`, `0x2aa5a0`).
pub const MKN_REPEAT_ATTACK_PROBABILITY: [f32; 4] = [0.0, 0.0, 0.2, 0.6];

/// Authentic `SLUS_202.28` `enMKNGetAttackSpeed` (`0x00157460`, table `0x002aa5c0`)
/// attack animation speed multipliers `[Beginner, Easy, Normal, Hard]`.
///
/// Applied in `enMKNGetAttackSpeed` (`en_mkn.c:1932`) as
/// `MKN_ATTACK_SPEED_SCALE[diff] * (hp_rate / 400.0 + 0.75)`.
pub const MKN_ATTACK_SPEED_SCALE: [f32; 4] = [0.5, 0.8, 1.0, 1.2];

/// Authentic `SLUS_202.28` `EnMKNAnime[2]` (`mkn_anim[1]` @ `0x0038ae7c`, `aid 5101`: 24 frames at 30 fps)
/// single-loop hesitation clip duration in seconds (`24.0 / 30.0 = 0.80s`).
pub const MKN_HESITATION_DURATION_SECS: f32 = 24.0 / 30.0;

/// Computes the exact `SLUS_202.28` `enMKNSetMoveCount` (`0x001575c0`, `en_mkn.c:1990-2000`) /
/// `sh2pc.exe` `FUN_004c1890` (`0x004c1890`) + `enSetAnimeCount` (`0x00146b40` / `sh2pc.exe`
/// `FUN_004a80e0` `0x004a80e0`) deterministic (zero-sway mean) hesitation duration in seconds.
///
/// `enMKNSetMoveCount` draws `shSway1f(-2.0, 0.5)` (`sh2pc.exe` `FUN_00448770`, symmetric
/// zero-mean hyperbolic sway in `(-2.0, +2.0]`, giving `3..=7` half-cycles around the
/// deterministic zero-sway mean `n = (int)(6.0 - mode * 0.2)`) and passes `n << 11` into
/// `enSetAnimeCount`, which computes `(param_2 * frames * 0x960) >> 12 = (n * 0.5) * (frames * 0x960)`,
/// yielding `n * 0.5` cycles of `EnMKNAnime[2]` (`mkn_anim[1]` @ `0x0038ae7c`, 24 frames @ 30 fps
/// = `0.80s` per cycle): `[2.40s, 2.00s, 2.00s, 2.00s]` for `[Beginner, Easy, Normal, Hard]`.
#[must_use]
pub fn mkn_hesitation_duration_secs(difficulty: DifficultyLevel) -> f32 {
    let mode = difficulty.as_index() as f32;
    let half_cycles = (6.0 - mode * 0.2).floor().max(1.0);
    (half_cycles * 0.5) * MKN_HESITATION_DURATION_SECS
}

/// Authentic `SLUS_202.28` `EnMKNAnime[1]` (`mkn_anim[2]` @ `0x0038ae88`, `aid 5102`: frames `24..=54`,
/// 31 frames @ 30 fps) walk cycle length used for the `enMKNCtrlChase` (`0x001551a0`, `en_mkn.c:944, 951`)
/// and `enMKNCtrlAround` (`0x001553d0`, `en_mkn.c:1022`) `*(char *)(work + 0xb) != 0` gate.
pub const MKN_WALK_CYCLE_FRAMES: f32 = 31.0;

/// Authentic `SLUS_202.28` `enMKNGetRotSpeed` (`0x00157500`, `0x2aa5e0`) turn scale × `0.05235988` rad/tick.
pub const MKN_ROT_SPEED_SCALE: [f32; 4] = [0.5, 0.8, 1.0, 1.2];

/// Base rotation quantum per 60 Hz tick (`0.05235988` rad = 3°/tick, `enMKNGetRotSpeed` `0x00157500`).
pub const MKN_ROT_BASE_RAD_PER_TICK: f32 = 0.052_359_88;

/// Leash return timer in 60 Hz ticks (`enSetTimer(param_1, 300)`, `enMKNCtrlWander` `0x00154a10:824`).
pub const MKN_WANDER_RETURN_TICKS: f32 = 300.0;

/// Authentic `SLUS_202.28` `enMKNSetDownTime` (`0x00157560`, table `0x002aa5f8`, 5 × `i16`)
/// knockdown durations in 60 Hz ticks `[Beginner, Easy, Normal, Hard, Extra]`.
pub const MKN_DOWN_TIME_TICKS: [i16; 5] = [900, 500, 400, 300, 240];

/// Authentic Mannequin state enum (`0x4c3790`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MknState {
    #[default]
    Stay = 0,
    Event = 1,
    Fall = 2,
    Fall2 = 3,
    Wander = 4,
    Precaution = 5,
    Chase = 6,
    Circle = 7,
    Attack = 8,
    Damage = 9,
    Confuse = 10,
    Down = 11,
    Dying = 12,
}

/// Mannequin controller and state machine.
#[derive(Debug, Clone)]
pub struct MannequinController {
    pub id: u32,
    pub position: Vec3,
    pub origin_pos: Vec3,
    pub yaw: f32,
    pub state: MknState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    pub state_timer: f32,
    pub is_kick_next: bool,
    /// `false` = face-down (`lie_dir == 0`), `true` = face-up (`lie_dir == 1`; `enGetLieDirection` `0x00146160`).
    pub lie_face_up: bool,
    /// Deterministic roll `[0.0, 1.0)` for `enMKNCtrlAttack` (`0x00155620`) commit vs hesitation.
    pub attack_roll: f32,
    /// Deterministic roll `[0.0, 1.0)` for `enMKNCtrlAttack` (`0x00155620`) repeat-attack check.
    pub repeat_attack_roll: f32,
    /// Set by `enEventDriven(2)` to wake a mannequin in [`MknState::Event`] (`enMKNCtrlMannequin2` `0x00153e40`).
    pub event_triggered: bool,
    /// One-shot wake SFX (`0x30d9..=0x30dc`) emitted when [`MknState::Event`] transitions
    /// `sub_state 1 -> 2` (`SLUS_202.28` `enMKNCtrlMannequin2` `0x00153e40`, `en_mkn.c:440-441`).
    pub pending_wake_sfx: Option<u32>,
    /// Mirrors `enFlagSetDead` / `enFlagResetDead` while dormant in [`MknState::Event`] (`sub_state`
    /// `0 | 1`, `SLUS_202.28` `enMKNCtrlMannequin2` `0x00153e40`, `en_mkn.c:439,455`).
    /// Keeps the Room 205 (`ap30`) mannequin radio-silent and untargetable until flashlight pickup.
    pub event_dead_flag: bool,
    /// Set by animation driver when current clip finishes (`*(i32*)(work + 0x14) == -1`).
    pub anim_finished: bool,
    /// Vertical velocity in mm/s (Y-down gravity `+9800.0` mm/s²) for [`MknState::Fall`] / [`MknState::Fall2`].
    pub vel_y: f32,
    /// Exact binary timer in 60 Hz ticks (`30` landing pause in `Fall`/`Fall2`, `600 - 90 * mode` in `Confuse`).
    pub timer_ticks: f32,
    /// Optional nearby enemy position for Hyper Spray friendly-fire in [`MknState::Confuse`] (`0x00155b20`).
    pub confuse_friendly_target: Option<Vec3>,
    /// True once at least one full 31-frame walk cycle (`EnMKNAnime[1]`) has completed in
    /// [`MknState::Chase`] or [`MknState::Circle`], matching `*(char *)(work + 0xb) != 0` in
    /// `enMKNCtrlChase` (`SLUS_202.28` `0x001551a0`, `en_mkn.c:944, 951`).
    pub walk_loop_completed: bool,
    /// Obstacle-avoidance pathfinding state (`enInitPath` `0x00144aa0` / `enSetPath` `0x00144ae0`).
    pub path_state: EnemyPathState,
    /// Active wander goal in PS2 mm (`work+0xb0` in `enMKNCtrlWander` `0x00154a10:770-835`).
    pub wander_target: Vec3,
    pub sensory: SensoryProfile,
    pub anim: CreatureAnimationController,
}

impl MannequinController {
    /// Create a Mannequin (`MKN`) with default `1.0x` HP/Endurance (`enMKNInitData`, `SLUS_202.28` `0x00153410`).
    ///
    /// - HP table (`0x2aa480`): `[400.0, 400.0, 700.0, 1500.0]`
    /// - Endurance table (`0x2aa4a0`): `[10.0, 190.0, 285.0, 380.0]`
    /// - Auto-recovery (`enMKNAutoRecovery` `0x00157220`, `0x2aa528`): `[0.0, 10.0, 30.0, 60.0]`
    ///
    /// Note: The `0.7x` multiplier applies ONLY to subtype `9` (`work_type == 9`, see [`Self::new_with_subtype`]).
    pub fn new(id: u32, position: Vec3, yaw: f32, difficulty: DifficultyLevel) -> Self {
        Self::new_with_subtype(id, position, yaw, difficulty, 0, StagePlace::Default)
    }

    /// Create a Mannequin with explicit `enMKNInitData` (`0x00153410`) `work_type` subtype and stage place.
    ///
    /// Subtype multipliers (`0x00153410`): `1 => 1.2x`, `2 => 0.5x`, `3|4 => 0.3x`, `9 => 0.7x`, default `1.0x`.
    pub fn new_with_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        subtype: u32,
        place: StagePlace,
    ) -> Self {
        const MKN_HP: [f32; 4] = [400.0, 400.0, 700.0, 1500.0];
        const MKN_END: [f32; 4] = [10.0, 190.0, 285.0, 380.0];
        const MKN_REC: [f32; 4] = [0.0, 10.0, 30.0, 60.0];
        let idx = difficulty.as_index();
        let mult = match subtype {
            1 => 1.2,
            2 => 0.5,
            3 | 4 => 0.3,
            5 | 13 | 14 => 0.0,
            9 => 0.7,
            _ => 1.0,
        };
        let (hp, end) = if matches!(subtype, 5 | 13 | 14) {
            (0.0, 0.0)
        } else {
            apply_stage_hp_multipliers(
                EnemySpecies::Mannequin,
                MKN_HP[idx] * mult,
                MKN_END[idx] * mult,
                place,
            )
        };
        // `enMKNInitData` (`SLUS_202.28` `0x00153410:95-155`):
        // - `3 | 4`: `Down` (prone, `0.3x`)
        // - `5 | 13 | 14`: `Dying` (corpse, `HP = 0`)
        // - `9`: `Event` (`enMKNCtrlMannequin2`, Stage 7 Rm 205 dormant until flashlight pickup)
        // - `10`: `Fall` (`WaitFall` ambush), `11`: `Fall2` (`WaitJump` ambush)
        let initial_state = match subtype {
            3 | 4 => MknState::Down,
            5 | 13 | 14 => MknState::Dying,
            9 => MknState::Event,
            10 => MknState::Fall,
            11 => MknState::Fall2,
            _ => MknState::Stay,
        };

        let mut ctrl = Self {
            id,
            position,
            origin_pos: position,
            yaw,
            state: initial_state,
            sub_state: 0,
            stats: CreatureStats::new(hp, end, MKN_REC[idx]),
            state_timer: 0.0,
            is_kick_next: false,
            lie_face_up: false,
            attack_roll: 0.0,
            repeat_attack_roll: 0.5,
            event_triggered: false,
            pending_wake_sfx: None,
            event_dead_flag: initial_state == MknState::Event,
            anim_finished: false,
            vel_y: 0.0,
            timer_ticks: 0.0,
            confuse_friendly_target: None,
            walk_loop_completed: false,
            path_state: EnemyPathState::new(yaw),
            wander_target: position + Vec3::new(yaw.sin() * 1500.0, 0.0, yaw.cos() * 1500.0),
            sensory: SensoryProfile::mannequin(),
            anim: CreatureAnimationController::new_mannequin(),
        };
        if initial_state == MknState::Event {
            // Mirror `enMKNCtrlMannequin2` `sub_state == 0` (`0x00153e40`, `en_mkn.c:453`)
            // immediately on spawn so frame 0 renders prone (`slot 0x1b`, frame 355).
            ctrl.anim.sync_mannequin_with_sub(MknState::Event, 0, false);
        } else if initial_state == MknState::Dying {
            // Mirror `enMKNInitData` (`SLUS_202.28` `0x00153410`, `en_mkn.c:114-154`):
            // - `case 0xd` (`status == 13`): `enMKNAnimeSet(work, 0x1e)` (`aid 5131`, `716..=717`)
            // - `case 0xe` (`status == 14`): `enMKNAnimeSet(work, 0x1f)` (`aid 5132`, `718..=719`)
            // - `case 5` (`status == 5`): `enMKNAnimeSet(work, 0x1a)` (`aid 5134`, `371..=371`)
            let dead_slot = match subtype {
                13 => 0x1e,
                14 => 0x1f,
                _ => 0x1a,
            };
            ctrl.anim = CreatureAnimationController::new(
                CreatureAnimStateKind::Knockdown,
                mkn_clip_for_slot(dead_slot),
                0.0,
            );
        }
        ctrl
    }

    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_world(target, lighting, difficulty, &[], None, None, 0.0, dt);
    }

    /// Update Mannequin AI with `.cld` wall LOS (`enCheckHitEyes` `0x00145540`), `enSetPath`
    /// (`0x00144ae0`), [`RoomForbiddenAreas`], and tribe alerts (`enCommunicateTribe` `0x00146e40`,
    /// `en_mkn.c:395`).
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

        // `enExecTask` (`0x001413f0`) + `enMKNAnimeExec`: unconditionally synchronize and advance
        // skeletal animation every tick across all states (including `Damage`, `Down`, `Dying`),
        // scaled by `enMKNGetWalkSpeed` (`0x00157290`) so footwork stays locked to world locomotion
        // (`SH2-399`; `Attack` already scales `clip.fps`).
        self.anim
            .sync_mannequin_with_sub(self.state, self.sub_state, self.is_kick_next);
        let anim_speed_scale = match self.state {
            MknState::Wander | MknState::Chase | MknState::Circle => {
                mkn_walk_speed_scale(difficulty, self.stats.hp_rate)
            }
            _ => 1.0,
        };
        self.anim.set_playback_rate_scale(anim_speed_scale);
        self.anim.update(dt, self.yaw);
    }

    /// Authentic `enMKNGetAttackSpeed` (`SLUS_202.28` `0x00157460`, `en_mkn.c:1932`) playback speed scale.
    #[inline]
    pub fn attack_speed_scale(&self, difficulty: DifficultyLevel) -> f32 {
        MKN_ATTACK_SPEED_SCALE[difficulty.as_index()] * (self.stats.hp_rate / 400.0 + 0.75)
    }

    fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }

    pub fn receive_hit(&mut self, ap: f32, sp: f32, roll: f32) {
        let knocked_down = self.stats.take_damage(ap, sp, roll);
        if self.stats.health <= 0.0 {
            self.state = MknState::Dying;
        } else if knocked_down {
            self.state = MknState::Down;
        } else {
            self.state = MknState::Damage;
        }
        self.anim.sync_mannequin(self.state, self.is_kick_next);
        if self.state == MknState::Damage {
            self.stats.flinch_timer = self.anim.current_clip().duration_seconds();
        }
    }

    /// SH2:EE `Patches/WoodsideMannequinState.cpp` (`0x0059BA35`):
    /// In Wood Side Room 205 (`0x17`), if James has not yet acquired the flashlight,
    /// corrects a mannequin mistakenly marked dead (`MknState::Dying`) back to dormant (`MknState::Stay`).
    pub fn fix_woodside_205_mannequin_state(
        &mut self,
        room_id: u16,
        flashlight_acquired: bool,
        enable_sh2ee_world_fixes: bool,
    ) {
        const R_APT_E_RM_205: u16 = 0x17;
        if enable_sh2ee_world_fixes
            && room_id == R_APT_E_RM_205
            && !flashlight_acquired
            && self.state == MknState::Dying
        {
            self.state = MknState::Stay;
        }
    }
}

/// SH2:EE `Patches/RotatingMannequinGlitch.cpp` (`0x0048CBC5`):
/// In Wood Side 2F Hallway (`R_APT_E_HALLWAY_2F = 0x15`) once the flashlight is acquired,
/// transitions stuck mannequin animation state `0x206` to `0x207`.
#[must_use]
pub const fn fix_rotating_mannequin_glitch(
    room_id: u16,
    flashlight_acquired: bool,
    anim_state: u32,
    enable_sh2ee_world_fixes: bool,
) -> u32 {
    const R_APT_E_HALLWAY_2F: u16 = 0x15;
    if enable_sh2ee_world_fixes
        && room_id == R_APT_E_HALLWAY_2F
        && flashlight_acquired
        && anim_state == 0x206
    {
        0x207
    } else {
        anim_state
    }
}
