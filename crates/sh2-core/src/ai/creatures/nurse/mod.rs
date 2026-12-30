//! Bubble Head Nurse (`chr/nse`, kind 0x207) state machine and AI (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_nse.c` (`enNSECtrlWander`, `enNSECtrlPrecaution`, `enNSECtrlChase`, `enNSECtrlAttack`, `enNSECtrlDamage`, `enNSECtrlDown`)
//! - PC executable `sh2pc.exe`:
//!   - `0x4bb390`: Nurse state table (`NSE_WANDER`, `NSE_PRECAUTION`, `NSE_CHASE`, `NSE_ATTACK`, `NSE_DAMAGE`, `NSE_CONFUSE`, `NSE_DOWN`, `NSE_DYING`).
//!   - `0x892e18`: Sight table (4000/4000/3000/1000 by light, 80° view angle, attack 1500 within 5° or 900 within 30°).
//!   - Pipe swing attacks: reach 400–600 units, AP 12–18.
//!   - Erratic twitching locomotion: staggered burst steps alternating with sudden pauses.

use crate::ai::creatures::anim::{
    CreatureAnimStateKind, CreatureAnimationController, NurseAnimClips,
};
use crate::ai::creatures::reaction_tables::nse_clip_for_slot;
use crate::ai::creatures::{apply_stage_hp_multipliers, CreatureStats, EnemySpecies, StagePlace};
use crate::ai::pathfinding::{
    check_path_ray_for_enemy, wall_source_has_geometry, EnemyPathState, PathEnemyType,
    RoomForbiddenAreas,
};
use crate::ai::sensory::{
    evaluate_sensory_with_wall_source, normalize_angle, nse_walk_speed_scale, AiWallSource,
    DifficultyLevel, PerceivableTarget, RoomLighting, SensoryNotice, SensoryProfile,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sh2_assets::formats::cld::WallSegment;

mod fsm;

/// Authentic `SLUS_202.28` `enSetTransWalk` (`0x00146850`, `nse.anm` frames `17..=50`
/// planted-foot stride) base walk speed in mm/s.
pub const NSE_WALK_BASE_SPEED_MM_S: f32 = 326.8;

/// Authentic `SLUS_202.28` `enNSEGetFeelRange` (`0x00159ba0`, `0x2aa720`) proximity feel ranges (mm).
pub const NSE_FEEL_RANGE_MM: [f32; 4] = [1000.0, 1250.0, 1500.0, 1500.0];

/// Authentic `SLUS_202.28` `enNSEGetAttackProbability` (`0x00159c20`, `0x2aa740`) strike probability.
pub const NSE_ATTACK_PROBABILITY: [f32; 4] = [0.1, 0.5, 0.7, 0.9];

/// Authentic `SLUS_202.28` `enNSEGetAttackSpeed` (`0x00159c70`, `0x2aa760`) attack speed multipliers.
pub const NSE_ATTACK_SPEED_SCALE: [f32; 4] = [0.5, 0.8, 1.0, 1.1];

/// Authentic `SLUS_202.28` `EnNSEAnime[2]` (`nse_anim[1]` @ `0x003965b0`, `aid 5501`: 17 frames at 30 fps)
/// hesitation clip duration in seconds (`17.0 / 30.0 = 0.5667s`).
pub const NSE_HESITATION_DURATION_SECS: f32 = 17.0 / 30.0;

/// Authentic `SLUS_202.28` `enNSEGetRotSpeed` (`0x00159d10`, `0x2aa780`) turn scale × `0.05235988` rad/tick.
pub const NSE_ROT_SPEED_SCALE: [f32; 4] = [0.5, 0.8, 1.0, 1.2];

/// Base rotation quantum per 60 Hz tick (`0.05235988` rad = 3°/tick, `enNSEGetRotSpeed` `0x00159d10`).
pub const NSE_ROT_BASE_RAD_PER_TICK: f32 = 0.052_359_88;

/// Authentic `SLUS_202.28` `enNSESetDownTime` (`0x00159d70`, table `0x002aa798`, 5 × `i16`)
/// knockdown durations in 60 Hz ticks `[Beginner, Easy, Normal, Hard, Extra]`.
pub const NSE_DOWN_TIME_TICKS: [i16; 5] = [600, 480, 360, 300, 240];

/// Authentic Nurse state enum (`0x4bb390`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum NseState {
    #[default]
    Wander = 0,
    Precaution = 1,
    Chase = 2,
    Attack = 3,
    Damage = 4,
    Confuse = 5,
    Down = 6,
    Dying = 7,
}

/// Bubble Head Nurse controller and state machine.
#[derive(Debug, Clone)]
pub struct NurseController {
    pub id: u32,
    pub position: Vec3,
    pub origin_pos: Vec3,
    pub yaw: f32,
    pub state: NseState,
    pub stats: CreatureStats,
    pub state_timer: f32,
    pub twitch_timer: f32,
    /// Current speed modulation ramp (`work + 0xa0`, ramped `±0.01/tick` toward `speed_target`, `enNSECtrlWander`/`Chase`).
    pub speed_mod: f32,
    /// Target speed modulation (`work + 0xa4`, `1.0..1.5` in `enNSECtrlWander` `0x00157bf0`).
    pub speed_target: f32,
    /// Deterministic roll `[0.0, 1.0)` for `enNSECtrlAttack` (`0x001583a0`) probability & lunge selection.
    pub attack_roll: f32,
    /// Number of consecutive combo strikes executed in the current `Attack` state (`enNSECtrlAttack` `0x001583a0`).
    pub attack_combo_count: u8,
    /// Confuse countdown timer in 60 Hz ticks (`600 - 90 * mode`, `enNSECtrlConfuse` `SLUS 0x001589a0`).
    pub confuse_timer_ticks: f32,
    pub sub_state: u8,
    /// True for the `0x20b` Town Tough / Dark Nurse variant (`enNSEInitData` `0x001577b0`,
    /// uses retail attack IDs `48`/`49` instead of `46`/`47` in `enNSECtrlAttack` `0x001583a0`).
    pub is_dark_variant: bool,
    /// True when the active attack is a lunge strike (`anime == 4` -> retail `47`/`49`;
    /// close strike `anime == 3` -> retail `46`/`48`, `enNSECtrlAttack` `0x001583a0` lines 471–488).
    pub is_lunge_attack: bool,
    /// `false` = face-down (`lie_dir == 0`), `true` = face-up (`lie_dir == 1`; `enGetLieDirection` `0x00146160`).
    pub lie_face_up: bool,
    /// Obstacle-avoidance pathfinding state (`enInitPath` `0x00144aa0` / `enSetPath` `0x00144ae0`).
    pub path_state: EnemyPathState,
    pub sensory: SensoryProfile,
    pub anim: CreatureAnimationController,
}

impl NurseController {
    /// Create a Bubble Head Nurse (`NSE`, `0x207`) at default stage tier
    /// (`enNSEInitData`, `SLUS_202.28` `0x001577b0`).
    ///
    /// - HP table (`0x2aa680`, `i16[5]`): `[400.0, 500.0, 800.0, 1500.0]` (`× 1.2` for `0x20b` variant)
    /// - Endurance table (`0x2aa690`): `[10.0, 190.0, 285.0, 380.0]`
    /// - Auto-recovery (`enNSEAutoRecovery` `0x00159a90`, `0x2aa6f0`): `[0.0, 10.0, 30.0, 60.0]`
    pub fn new(id: u32, position: Vec3, yaw: f32, difficulty: DifficultyLevel) -> Self {
        Self::new_for_stage(id, position, yaw, difficulty, false, StagePlace::Default)
    }

    /// Create a Bubble Head Nurse with optional `0x20b` dark-nurse `1.2x` HP/Endurance multiplier
    /// and `enSetHP` (`0x001420c0`) stage multipliers.
    pub fn new_for_stage(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        is_dark_variant: bool,
        place: StagePlace,
    ) -> Self {
        Self::new_for_stage_with_subtype(id, position, yaw, difficulty, is_dark_variant, place, 0)
    }

    /// Create a Bubble Head Nurse with explicit `enNSEInitData` (`SLUS_202.28` `0x001577b0:68-100`)
    /// `sub_type` (`1 => 1.2x`, `2 => 0.5x`, `3|4 => 0.3x + Down`, `5 => Dying/0.0`) and optional
    /// `0x20b` dark-nurse `1.2x` multiplier.
    pub fn new_for_stage_with_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        is_dark_variant: bool,
        place: StagePlace,
        sub_type: i16,
    ) -> Self {
        const NSE_HP: [f32; 4] = [400.0, 500.0, 800.0, 1500.0];
        const NSE_END: [f32; 4] = [10.0, 190.0, 285.0, 380.0];
        const NSE_REC: [f32; 4] = [0.0, 10.0, 30.0, 60.0];
        let idx = difficulty.as_index();
        let sub_mult = match sub_type {
            1 => 1.2,
            2 => 0.5,
            3 | 4 => 0.3,
            5 => 0.0,
            _ => 1.0,
        };
        let mult = sub_mult * if is_dark_variant { 1.2 } else { 1.0 };
        let (hp, end) = if sub_type == 5 {
            (0.0, 0.0)
        } else {
            apply_stage_hp_multipliers(
                EnemySpecies::Nurse,
                NSE_HP[idx] * mult,
                NSE_END[idx] * mult,
                place,
            )
        };
        let initial_state = match sub_type {
            3 | 4 => NseState::Down,
            5 => NseState::Dying,
            _ => NseState::Wander,
        };

        Self {
            id,
            position,
            origin_pos: position,
            yaw,
            state: initial_state,
            stats: CreatureStats::new(hp, end, NSE_REC[idx]),
            state_timer: 0.0,
            twitch_timer: 0.0,
            speed_mod: 1.0,
            speed_target: 1.0,
            attack_roll: 0.0,
            attack_combo_count: 0,
            confuse_timer_ticks: 0.0,
            sub_state: 0,
            is_dark_variant,
            is_lunge_attack: false,
            lie_face_up: false,
            path_state: EnemyPathState::new(yaw),
            sensory: SensoryProfile::nurse(),
            anim: CreatureAnimationController::new_nurse(),
        }
    }

    /// Retail PC `sh2_attack_list` ID for this Nurse's current attack (`enNSECtrlAttack`
    /// `SLUS_202.28` `0x001583a0` lines 471–488, +6 shifted):
    /// - Normal Nurse (`0x207`): `46` (`0x2e`, proto `0x28`) close strike / `47` (`0x2f`, proto `0x29`) lunge
    /// - Dark Nurse (`0x20b`): `48` (`0x30`, proto `0x2a`) close strike / `49` (`0x31`, proto `0x2b`) lunge
    #[inline]
    pub const fn active_attack_id(&self) -> u16 {
        match (self.is_dark_variant, self.is_lunge_attack) {
            (false, false) => 46,
            (false, true) => 47,
            (true, false) => 48,
            (true, true) => 49,
        }
    }

    pub fn update(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        dt: f32,
    ) {
        self.update_with_world(target, lighting, difficulty, &[], None, 0.0, dt);
    }

    /// Update Nurse AI with `.cld` wall LOS (`enCheckHitEyes` `0x00145540`), `enSetPath`
    /// (`0x00144ae0`), and [`RoomForbiddenAreas`].
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_world(
        &mut self,
        target: &PerceivableTarget,
        lighting: RoomLighting,
        difficulty: DifficultyLevel,
        walls: &[WallSegment],
        forbidden: Option<&RoomForbiddenAreas>,
        path_sway_sample: f32,
        dt: f32,
    ) {
        self.update_with_wall_source(
            target,
            lighting,
            difficulty,
            AiWallSource::Slice(walls),
            forbidden,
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
        path_sway_sample: f32,
        dt: f32,
    ) {
        self.step_fsm(
            target,
            lighting,
            difficulty,
            wall_source,
            forbidden,
            path_sway_sample,
            dt,
        );

        // `enExecTask` (`0x001413f0`) + `enNSEAnimeExec`: unconditionally synchronize and advance
        // skeletal animation every tick across all states (including `Damage`, `Down`, `Dying`),
        // scaled by `enNSEGetWalkSpeed` (`0x00159b00`) × `speed_mod` so footwork stays locked to
        // world locomotion (`SH2-399`; `Attack` already scales `clip.fps`).
        self.anim.sync_nurse_with_sub(self.state, self.sub_state);
        let anim_speed_scale = match self.state {
            NseState::Wander | NseState::Chase => {
                self.speed_mod * nse_walk_speed_scale(difficulty, self.stats.hp_rate)
            }
            _ => 1.0,
        };
        self.anim.set_playback_rate_scale(anim_speed_scale);
        self.anim.update(dt, self.yaw);
    }

    /// Authentic `enNSEGetAttackSpeed` (`SLUS_202.28` `0x00159c70`, `en_nse.c:1152`) playback speed scale.
    #[inline]
    pub fn attack_speed_scale(&self, difficulty: DifficultyLevel) -> f32 {
        NSE_ATTACK_SPEED_SCALE[difficulty.as_index()] * (self.stats.hp_rate / 200.0 + 0.5)
    }

    fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }

    pub fn receive_hit(&mut self, ap: f32, sp: f32, roll: f32) {
        let knocked_down = self.stats.take_damage(ap, sp, roll);
        if self.stats.health <= 0.0 {
            self.state = NseState::Dying;
        } else if knocked_down {
            self.state = NseState::Down;
        } else {
            self.state = NseState::Damage;
        }
        self.anim.sync_nurse(self.state);
        if self.state == NseState::Damage {
            self.stats.flinch_timer = self.anim.current_clip().duration_seconds();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nurse_lifecycle() {
        let mut nurse = NurseController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        assert_eq!(nurse.state, NseState::Wander);

        // At 1000 mm straight ahead (`InAttackRange`), `enNSECtrlWander` (`0x00157bf0`) enters `Attack`.
        let close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1000.0), 0.0, false, false);
        nurse.update(&close, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
        assert_eq!(nurse.state, NseState::Attack);

        // Behind within feel range (1500 mm < 2500 mm Normal feel range) enters `Precaution`.
        let mut nurse_alert = NurseController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        let behind = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1500.0), 0.0, false, false);
        nurse_alert.update(&behind, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
        assert_eq!(nurse_alert.state, NseState::Precaution);
    }

    #[test]
    fn test_nurse_confuse_timer_to_precaution() {
        let mut nurse = NurseController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Hard);
        nurse.state = NseState::Confuse;
        nurse.sub_state = 0;
        // Behind within Hard feel range (3000 mm) so Precaution holds after Confuse expires.
        let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, -2000.0), 0.0, false, false);
        // Hard mode: 600 - 90*3 = 330 ticks.
        for _ in 0..330 {
            nurse.update(
                &target,
                RoomLighting::Lit,
                DifficultyLevel::Hard,
                1.0 / 60.0,
            );
        }
        assert_eq!(nurse.state, NseState::Precaution);
    }

    #[test]
    fn test_nurse_attack_combo_probability_table() {
        // `enNSECtrlAttack` (`SLUS_202.28` `0x00158550` / `en_nse.c:481`):
        // [Beginner=0.1, Easy=0.5, Normal=0.7, Hard=0.9]
        assert_eq!(NSE_ATTACK_PROBABILITY, [0.1, 0.5, 0.7, 0.9]);
        let mut nurse = NurseController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Hard);
        nurse.state = NseState::Attack;
        nurse.sub_state = 0;
        nurse.attack_roll = 0.2; // < 0.9 Hard probability -> commits to attack
        let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 900.0), 0.0, false, false);
        nurse.update(
            &target,
            RoomLighting::Lit,
            DifficultyLevel::Hard,
            1.0 / 60.0,
        );
        assert_eq!(nurse.state, NseState::Attack);
        assert!(nurse.sub_state > 0);
    }

    #[test]
    fn test_nurse_authentic_walk_base_speed_326_8() {
        // `enSetTransWalk` (`SLUS_202.28` `0x00146850`, `nse.anm` frames `17..=50`):
        // authentic base walk speed is `326.8 mm/s` (scaled by `nse_walk_speed_scale` & `speed_mod`).
        assert!((NSE_WALK_BASE_SPEED_MM_S - 326.8).abs() < 1e-4);

        let mut nurse = NurseController::new(4, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
        nurse.state = NseState::Chase;
        nurse.speed_mod = 1.0;
        nurse.speed_target = 1.0;
        // Straight ahead at 3000 mm (within Lit sight range, outside attack/lunge range)
        let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 3000.0), 0.0, false, false);
        let dt = 1.0 / 60.0;
        nurse.update(&target, RoomLighting::Lit, DifficultyLevel::Normal, dt);
        assert_eq!(nurse.state, NseState::Chase);
        let expected_step =
            NSE_WALK_BASE_SPEED_MM_S * nse_walk_speed_scale(DifficultyLevel::Normal, 100.0) * dt;
        assert!(
            (nurse.position.z - expected_step).abs() < 0.05,
            "expected z step ~{expected_step:.3} mm, got {:.3} mm",
            nurse.position.z
        );
    }
}
