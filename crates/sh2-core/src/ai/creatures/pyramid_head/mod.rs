//! Pyramid Head (`chr/red`, `chr/oni`, kind 0x208/0x209) AI (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_red.c`, `src/Enemy/en_oni.c`
//! - PC executable `sh2pc.exe`:
//!   - `0x4c0b00`: Pyramid Head state table (`RED_WANDER`, `RED_CHASE`, `RED_HUNT`, `RED_ATTACK`, `RED_GRAB`, `RED_STAND`).
//!   - Unflinching relentless advance (immune to standard stagger/flinch).
//!   - Great Knife execution swings (AP 1000 - instant kill) and choke grab attacks.

use crate::ai::creatures::CreatureStats;
use crate::ai::pathfinding::{
    check_path2_ray, check_path_ray_for_enemy, wall_source_has_geometry, EnemyPathState,
    PathEnemyType, RoomForbiddenAreas,
};
use crate::ai::sensory::{
    evaluate_sensory_with_wall_source, normalize_angle, AiWallSource, DifficultyLevel,
    PerceivableTarget, RoomLighting, SensoryNotice, SensoryProfile,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sh2_assets::formats::cld::WallSegment;

mod fsm;
mod special_states;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum RedState {
    #[default]
    Wander = 0,
    Chase = 1,
    Hunt = 2,
    Stairs = 3,
    Attack = 4,
    Grab = 5,
    Confuse = 6,
    Leave = 7,
    Stand = 8,
}

/// Blue Creek Apartments boss stairwell waypoints (`ap_boss_point[3]` `SLUS 0x002aa9d0`).
pub const RED_AP_STAIR_POINTS: [Vec3; 3] = [
    Vec3::new(100_000.0, -1700.0, -101_000.0),
    Vec3::new(98_850.0, -1700.0, -99_400.0),
    Vec3::new(99_200.0, -1700.0, -99_000.0),
];

/// Blue Creek Apartments boss retreat waypoints (`ap_boss_end_point[6]` `SLUS 0x002aaa00` / `sh2pc 0x00890418`, 0 diffs).
pub const RED_AP_BATTLE_END_POINTS: [Vec3; 6] = [
    Vec3::new(98_850.0, -1700.0, -99_400.0),
    Vec3::new(98_800.0, -1700.0, -99_000.0),
    Vec3::new(101_136.0, -850.0, -98_992.0),
    Vec3::new(101_136.0, -850.0, -99_820.0),
    Vec3::new(98_800.0, 0.0, -99_800.0),
    Vec3::new(98_800.0, 0.0, -98_620.0),
];

/// Retail PC Pyramid Head Great Knife, shove & seize/choke attack IDs (`+6` over SLUS `0x2c..0x30`, `sh2pc 0x004c03a0`/`0x004c0530`).
pub const RED_ATTACK_ID_SWING_PC: u16 = 0x32;
pub const RED_ATTACK_ID_CLEAVE_PC: u16 = 0x33;
/// Close-range shove / quick-swing (`SH2_ATTACK_LIST[52]` `0x34`, SLUS `0x2e`, `EnREDAnime[5]` `aid 5305`).
pub const RED_ATTACK_ID_SHOVE_PC: u16 = 0x34;
pub const RED_ATTACK_ID_SEIZE_PC: u16 = 0x35;
pub const RED_ATTACK_ID_CHOKE_PC: u16 = 0x36;

/// Difficulty-indexed slow timer in 60 Hz ticks before `+200.0/s` endurance recovery (`enREDSetSlowTime` `SLUS 0x001601c0`: `[180, 90, 60, 30, 1] << 1`).
pub const RED_SLOW_TIME_TICKS: [f32; 5] = [360.0, 180.0, 120.0, 60.0, 2.0];
/// Difficulty-indexed walk speed multipliers (`enREDGetWalkSpeed` `SLUS 0x0015ffa0`).
pub const RED_WALK_SPEED_MULT: [f32; 5] = [0.3, 0.5, 0.8, 1.0, 1.2];
/// Retail PC difficulty-indexed attack speed multipliers (`enREDGetAttackSpeed` `sh2pc 0x004bf060`).
pub const RED_ATTACK_SPEED_MULT_PC: [f32; 5] = [0.5, 0.8, 1.0, 1.2, 1.5];
/// Difficulty-indexed rotation speed multipliers (`enREDGetRotSpeed` `SLUS 0x00160160`, × `0.05235988` rad/tick).
pub const RED_ROT_SPEED_MULT: [f32; 5] = [0.5, 0.7, 1.0, 1.5, 2.0];
/// Difficulty-indexed feel range in mm (`enREDGetFeelRange` `SLUS 0x001600e0`, × `0.75` in dark world).
pub const RED_FEEL_RANGE_MM: [f32; 5] = [1000.0, 1500.0, 2000.0, 2500.0, 4000.0];

/// Blue Creek Apartments stairwell survival timer (`work+0xa4` in `enREDInitData` `SLUS 0x0015d410`).
/// - Easy/Normal/Hard (`mode < 3`): `0x2a30` = `10800` ticks (180 s at 60 Hz).
/// - Extra (`mode >= 3`): `18000` ticks (300 s at 60 Hz).
pub const RED_STAIRWELL_TIMER_TICKS: f32 = 10_800.0;
pub const RED_STAIRWELL_TIMER_EXTRA_TICKS: f32 = 18_000.0;

#[derive(Debug, Clone)]
pub struct PyramidHeadController {
    pub id: u32,
    pub position: Vec3,
    pub yaw: f32,
    pub state: RedState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    /// True for Blue Creek Apartments boss encounter (`sub_type == 6` / `work+0x05 == 2`, `enREDInitData` `0x0015d410`).
    pub is_boss_encounter: bool,
    /// True for passive event actor (`sub_type == 0x0c | 0x0f`, `enREDInitData` `0x0015d410:71-82`:
    /// `*(work + 2) = 4` `enREDCtrlEvent`, e.g. Stage 7 `ap50` motionless behind bars, `HP = 1_000_000.0`).
    pub is_event_actor: bool,
    /// Runtime `enLocalWork[5]` (`SLUS_202.28` `0x0015d410`) / `enLocalWork[4]` (`sh2pc.exe` `0x004bf760`)
    /// encounter variant mapped from raw `Enemy_List` `sub_type` (`chara+0x100` / `chara+0xec`):
    /// - `0`: Wood Side `ap50` behind bars (`sub_type == 0x0c`) & roaming Labyrinth/Hospital (`default`)
    ///   — emits full Pocket Radio static (`1.0f`) in `enSetRadioVolume` / `FUN_004a7170`.
    /// - `1`: Hospital roof event (`sub_type == 0x0f`) — silent on Pocket Radio.
    /// - `2`: Blue Creek Apartments stairwell boss (`sub_type == 6`) — silent on Pocket Radio.
    pub work_variant: u8,
    /// Stairwell survival countdown in 60 Hz ticks (`work+0xa4` in `enREDCtrlAutomatic` `0x0015d6d0`).
    pub stairwell_timer_ticks: f32,
    /// Set by animation driver when current clip finishes (`*(i32*)(work + 0x14) == -1`).
    pub anim_finished: bool,
    pub state_timer: f32,
    /// Exact binary timer in 60 Hz ticks for Confuse (`600 - 90 * mode`) and Leave stair-guard (`300` ticks).
    pub timer_ticks: f32,
    /// True while choking the player in [`RedState::Grab`] (`enREDCtrlSeize` `0x0015e7d0`).
    pub is_hugging_player: bool,
    /// Optional nearby enemy for Hyper Spray friendly-fire in [`RedState::Confuse`] (`0x0015eb40`).
    pub confuse_friendly_target: Option<Vec3>,
    /// Active attack ID (e.g. `0x35` seize, `0x36` choke).
    pub active_attack_id: Option<u16>,
    /// Set when [`RedState::Leave`] begins (`_DAT_01126440 |= 0x10000`, `enREDCtrlBattleEnd` `0x0015eeb0:921`).
    pub battle_end_started: bool,
    /// Set when [`RedState::Leave`] reaches `ap_boss_end_point[5]` (`_DAT_01126440 |= 0x40000`).
    pub battle_end_complete: bool,
    /// Consecutive attack counter (`work+0xa0`, `enREDInitData`: `0` for boss, `2` for non-boss;
    /// overhead cleave `51` requires `attack_count >= 3` per `enREDCanSeePlayer` `0x0015f530`).
    pub attack_count: u8,
    /// Slow timer in 60 Hz ticks before `+200.0/s` endurance recovery (`enREDSetSlowTime` `0x001601c0`).
    pub slow_timer_ticks: f32,
    /// Q12 animation playback speed (`work+0xc`, `4096.0` = `1.0×`, `enREDGetWalkSpeed`/`enREDGetAttackSpeed`).
    pub anim_speed_q12: f32,
    /// Fixed-point walk animation progress counter (`*(i32*)(work + 0x14)` in `enAnimeExec`
    /// `SLUS_202.28` `0x001463e0`: `0x960 = 2400` per frame, wraps at `30 * 2400 = 72000`).
    /// Both `enREDCanSeePlayer` (`0x0015f530` / `sh2pc 0x004bf340`) and `enREDCtrlStair`
    /// (`0x0015e0a0`, retail PC `sh2pc.exe` `cmpl $0xbb80, 0x14(%esi)`) require
    /// `walk_anim_progress > 47999.0` (~20 walk frames) before starting another attack.
    pub walk_anim_progress: f32,
    /// Accumulated root-motion forward displacement in mm (`enSetTransWalk` `0x00146850`).
    pub root_motion_mm: f32,
    /// Obstacle-avoidance pathfinding state (`enInitPath` `0x00144aa0` / `enSetPath` `0x00144ae0`).
    pub path_state: EnemyPathState,
    pub sensory: SensoryProfile,
}

impl PyramidHeadController {
    /// Create Pyramid Head (`RED`, `0x208`) with authentic Normal boss HP/Endurance
    /// (`enREDInitData` `SLUS_202.28` `0x0015d410`).
    pub fn new(id: u32, position: Vec3, yaw: f32) -> Self {
        Self::new_with_difficulty(id, position, yaw, DifficultyLevel::Normal, true)
    }

    /// Create Pyramid Head (`RED`) with exact `SLUS_202.28` `enREDInitData` (`0x0015d410`) tables:
    /// - Boss (subtype 6) HP (`0x2aaa70`): `[1200.0, 3000.0, 4000.0, 5000.0]`
    /// - Non-boss invincible wander HP (`0x49742400`): `1_000_000.0`
    /// - Endurance (`0x2aaa90`): `[500.0, 700.0, 1000.0, 2000.0]` (`× 0.3` in apartment boss subtype 6)
    /// - Stairwell timer `work+0xa4`: `0x2a30` (`10800` ticks) if `mode < 3`, else `18000` ticks
    pub fn new_with_difficulty(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        is_boss_encounter: bool,
    ) -> Self {
        const RED_HP: [f32; 4] = [1200.0, 3000.0, 4000.0, 5000.0];
        const RED_END: [f32; 4] = [500.0, 700.0, 1000.0, 2000.0];
        let idx = difficulty.as_index();
        let (hp, end) = if is_boss_encounter {
            (RED_HP[idx], RED_END[idx] * 0.3)
        } else {
            (1_000_000.0, RED_END[idx])
        };
        let stairwell_timer_ticks = if !is_boss_encounter {
            0.0
        } else if idx >= 3 {
            RED_STAIRWELL_TIMER_EXTRA_TICKS
        } else {
            RED_STAIRWELL_TIMER_TICKS
        };

        Self {
            id,
            position,
            yaw,
            // `enREDInitData` (`SLUS_202.28` `0x0015d410:86`): boss `sub_type == 6` starts in
            // `RedState::Chase` (`*(work+3) = 1`), non-boss starts in `RedState::Wander` (`0`).
            state: if is_boss_encounter {
                RedState::Chase
            } else {
                RedState::Wander
            },
            sub_state: 0,
            stats: CreatureStats::new(hp, end, 0.0),
            is_boss_encounter,
            is_event_actor: false,
            work_variant: if is_boss_encounter { 2 } else { 0 },
            stairwell_timer_ticks,
            anim_finished: false,
            state_timer: 0.0,
            timer_ticks: 0.0,
            is_hugging_player: false,
            confuse_friendly_target: None,
            active_attack_id: None,
            battle_end_started: false,
            battle_end_complete: false,
            attack_count: if is_boss_encounter { 0 } else { 2 },
            slow_timer_ticks: 0.0,
            anim_speed_q12: 4096.0,
            walk_anim_progress: 0.0,
            root_motion_mm: 0.0,
            path_state: EnemyPathState::new(yaw),
            sensory: SensoryProfile::pyramid_head(),
        }
    }

    /// Create Pyramid Head (`RED`, `0x208`) with explicit `enREDInitData`
    /// (`SLUS_202.28` `0x0015d410:70-115` / `sh2pc.exe` `0x004bf760`) `sub_type`:
    /// - `0x0c` (`12`, Stage 7 `ap50` behind bars): passive `enREDCtrlEvent` with `work_variant = 0`
    ///   (radio static ON), `is_event_actor = true`, `state = RedState::Stand`, `HP = END = 1_000_000.0`.
    /// - `0x0f` (`15`, Hospital roof): passive `enREDCtrlEvent` with `work_variant = 1`
    ///   (radio static OFF), `is_event_actor = true`, `state = RedState::Stand`, `HP = END = 1_000_000.0`.
    /// - `6`: Blue Creek stairwell boss encounter (`is_boss_encounter = true`, `work_variant = 2`, radio static OFF).
    /// - Other: invincible roaming wanderer (`work_variant = 0`, radio static ON, `HP = 1_000_000.0`).
    pub fn new_with_subtype(
        id: u32,
        position: Vec3,
        yaw: f32,
        difficulty: DifficultyLevel,
        sub_type: i16,
    ) -> Self {
        if matches!(sub_type, 0x0c | 0x0f) {
            let mut ctrl = Self::new_with_difficulty(id, position, yaw, difficulty, false);
            ctrl.is_event_actor = true;
            ctrl.work_variant = if sub_type == 0x0f { 1 } else { 0 };
            ctrl.state = RedState::Stand;
            ctrl.stats = CreatureStats::new(1_000_000.0, 1_000_000.0, 0.0);
            return ctrl;
        }
        Self::new_with_difficulty(id, position, yaw, difficulty, sub_type == 6)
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

    /// Update Pyramid Head AI with `.cld` wall LOS (`enCheckHitEyes` `0x00145540`), `enSetPath`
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
            false,
            dt,
        );
    }

    fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }

    /// Apply incoming hit (`enREDSetDamage` `SLUS_202.28` `0x0015f480`).
    ///
    /// In `variant == 2` (`is_boss_encounter`), `enReduceHP` drains HP and `enCheckDeath` (`<= 0.0`)
    /// immediately transitions Pyramid Head into [`RedState::Leave`] (`state = 7, sub_state = 0`).
    pub fn receive_hit(&mut self, ap: f32, _sp: f32) {
        // Pyramid Head never flinches or falls down from gunfire or melee swings
        self.stats.health = (self.stats.health - ap).max(0.0);
        if self.is_boss_encounter && self.stats.health <= 0.0 && self.state != RedState::Leave {
            self.state = RedState::Leave;
            self.sub_state = 0;
            self.active_attack_id = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pyramid_head_grab_confuse_and_leave() {
        let mut red = PyramidHeadController::new(1, Vec3::new(98_850.0, -1700.0, -99_400.0), 0.0);
        let player =
            PerceivableTarget::new(Vec3::new(98_850.0, -1700.0, -100_500.0), 0.0, true, false);

        red.state = RedState::Grab;
        red.is_hugging_player = true;
        red.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        red.anim_finished = true;
        red.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        red.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(red.active_attack_id, Some(RED_ATTACK_ID_CHOKE_PC));

        // Leave stair-guard counter-attack (sub 2/3) when player approaches z > -99400.
        red.state = RedState::Leave;
        red.sub_state = 1;
        let stair_player =
            PerceivableTarget::new(Vec3::new(98_850.0, -1700.0, -99_000.0), 0.0, true, false);
        red.update(
            &stair_player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert!(matches!(red.sub_state, 2 | 3));

        red.state = RedState::Confuse;
        red.sub_state = 0;
        red.confuse_friendly_target = Some(red.position + Vec3::new(400.0, 0.0, 0.0));
        red.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(red.sub_state, 4);

        red.state = RedState::Leave;
        red.sub_state = 9;
        red.position = RED_AP_BATTLE_END_POINTS[5];
        red.update(
            &player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert!(red.battle_end_complete);
    }

    #[test]
    fn pyramid_head_enforces_en_red_can_see_player_cone_and_reach() {
        let mut red = PyramidHeadController::new(1, Vec3::new(100_000.0, -1700.0, -101_000.0), 0.0);
        red.state = RedState::Chase;

        // 1600 mm directly ahead (> 1500 mm cleave reach) -> must keep chasing, not swing.
        let far_player =
            PerceivableTarget::new(Vec3::new(100_000.0, -1700.0, -99_400.0), 0.0, true, false);
        red.update(
            &far_player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(red.state, RedState::Chase);

        // 1200 mm off to the side (90° > 7° cleave cone) -> must turn and chase, not swing.
        red.position = Vec3::new(100_000.0, -1700.0, -101_000.0);
        red.yaw = 0.0;
        let side_player =
            PerceivableTarget::new(Vec3::new(101_200.0, -1700.0, -101_000.0), 0.0, true, false);
        red.update(
            &side_player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(red.state, RedState::Chase);

        // 800 mm directly ahead (0° < 10° swing cone, < 900 mm):
        // First tick with `walk_anim_progress == 0` stays in `Chase` due to the authentic
        // `47999 < *(i32*)(work + 0x14)` gate (`enREDCanSeePlayer` `0x0015f530` / `sh2pc 0x004bf340`).
        red.position = Vec3::new(100_000.0, -1700.0, -101_000.0);
        red.yaw = 0.0;
        red.walk_anim_progress = 0.0;
        let close_player =
            PerceivableTarget::new(Vec3::new(100_000.0, -1700.0, -100_200.0), 0.0, true, false);
        red.update(
            &close_player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(red.state, RedState::Chase);

        // Once 20 walk frames have elapsed (`walk_anim_progress > 47999.0`), transitions to Attack.
        red.position = Vec3::new(100_000.0, -1700.0, -101_000.0);
        red.yaw = 0.0;
        red.walk_anim_progress = 48_000.0;
        red.update(
            &close_player,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        assert_eq!(red.state, RedState::Attack);
    }
}
