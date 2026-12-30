//! Maria companion following logic and companion safety states — 1:1 `SLUS_202.28` `Chacter/m3_maria_sub.c`.
//!
//! # Ground Truth (`SLUS_202.28` `Chacter/m3_maria_sub.c`):
//! - 7 main states (`MariaUpdateStatusExecPhase1` `0x00226e40` / `func_list_main`):
//!   `0 = Stand` (`mar_main_stand` `0x00224b40`), `1 = CloseTo` (`mar_main_close_to` `0x00224bd0`),
//!   `2 = Alert` (`mar_main_alert` `0x00224cf0`), `3 = Discover` (`mar_main_discover` `0x00224d60`),
//!   `4 = Recover` (`mar_main_recover` `0x00224d70`), `5 = Boredom` (`mar_main_boredom` `0x00224e00`),
//!   `6 = Damaged` (`mar_main_damaged` `0x00224e90`).
//! - 9 sub-states (`mar_sub_*` `0x00224ef0..0x00225690`):
//!   `0 = Stand`, `1 = Relax`, `2 = RelaxOff`, `3 = Afraid`, `4 = Tired`,
//!   `5 = OneStep`, `6 = Walk`, `7 = Run`, `8 = Damage`.
//! - Exact follow distance thresholds (`mar_main_close_to` `0x00224bd0` & `MariaUpdateStatusExecPhase1` `0x00226e40`):
//!   - `> 1000.0` mm (or LOS blocked): `CloseTo` -> `Walk`
//!   - `>= 2000.0` mm: `CloseTo` -> `Run`
//!   - `< 1000.0` mm (with LOS): `Stand`
//! - Exact speeds (`mar_sub_walk` `0x002253b0`, `mar_sub_run` `0x00225540`, `MariaSpeedDownToStand` `0x00223e30`):
//!   - Walk speed factor `1.4` (`+2.0*dt` accel / `-4.0*dt` decel), Run speed factor `3.5` (`+3.0*dt` accel),
//!     deceleration to stand `-10.0*dt` from `Run` else `-8.0*dt`.
//! - Exact timers: `6.0s` idle -> `Boredom`/`Alert`, `10.0s` relax cycle (`mar_sub_relax` `0x00224f70`),
//!   `> 399` fatigue ticks -> `Recover`/`Tired` (`MariaUpdateStatusExecPhase1` `0x00226e40:1913`),
//!   `2.0s` invulnerability after damage (`mar_muteki_set` `0x002249c0`), `+1.0 HP/s` passive recovery
//!   (`MariaCheckDamage` `0x002270d0:2051`), `0.1x` friendly fire (`MariaCheckDamage` `0x002270d0:2026`).
//! - Room-connect spawn (`MariaInitOnConnect` `SLUS_202.28` `0x00227e30`):
//!   places Maria `500.0 mm` from James along James's yaw (`x + sin(yaw)*500`, `y`, `z + cos(yaw)*500`)
//!   with collision cylinder radius `150.0 mm` (`_DAT_011b6ddc = 0x43160000`).
//! - Health (`shCharacterMariaWorkInitAtGameStart` `SLUS_202.28` `0x002205b0`):
//!   `160.0` HP (Beginner / Easy), `80.0` HP (Normal / Hard).

mod update;

#[cfg(test)]
mod tests;

use crate::ai::creatures::anim::CreatureAnimationController;
use crate::ai::sensory::{normalize_angle, DifficultyLevel};
use crate::combat::hitboxes::CombatHitbox;
use crate::timing::lerp_angle_shortest;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f32::consts::PI;

/// Exact `mar_main_close_to` (`0x00224bd0:685`) / `MariaUpdateStatusExecPhase1` (`0x00226e40:1909`) walk/stop threshold (mm).
pub const MARIA_WALK_DISTANCE_MM: f32 = 1000.0;

/// Exact `mar_main_close_to` (`0x00224bd0:683`) run threshold (mm).
pub const MARIA_RUN_DISTANCE_MM: f32 = 2000.0;

/// Exact `MariaUpdateStatusExecPhase1` (`0x00226e40:1917,1926`) idle threshold for `Alert` / `Boredom` (seconds).
pub const MARIA_IDLE_THRESHOLD_SECS: f32 = 6.0;

/// Exact `mar_sub_relax` (`0x00224f70:853`) relax cycle duration (seconds).
pub const MARIA_RELAX_CYCLE_SECS: f32 = 10.0;

/// Exact `MariaUpdateStatusExecPhase1` (`0x00226e40:1913`) fatigue tick threshold (`399 < fatigue` -> `Recover`).
pub const MARIA_FATIGUE_TRIGGER_TICKS: i32 = 400;

/// Exact `mar_muteki_set` (`0x002249c0:600`) post-damage invulnerability timer (`0x40000000 = 2.0` seconds).
pub const MARIA_INVULN_SECS: f32 = 2.0;

/// Exact `mar_sub_walk` (`0x002253b0:971`) max walk speed parameter (`1.4` -> `700.0` mm/s via
/// `* SH2_WORLD_UNIT_SCALE` = `500.0` in `MariaUpdatePosition` `0x00227a30:2286,2297,2303-2305`).
pub const MARIA_WALK_SPEED_PARAM: f32 = 1.4;

/// Exact `mar_sub_run` (`0x00225540:1019`) max run speed parameter (`3.5` -> `1750.0` mm/s via
/// `* SH2_WORLD_UNIT_SCALE` = `500.0` in `MariaUpdatePosition` `0x00227a30:2286,2297,2303-2305`).
pub const MARIA_RUN_SPEED_PARAM: f32 = 3.5;

/// Exact `MariaInitOnConnect` (`SLUS_202.28` `0x00227e30:2370-2373`) room-transition offset from James (mm).
pub const MARIA_CONNECT_OFFSET_MM: f32 = 500.0;

/// Exact `MariaInitOnConnect` (`SLUS_202.28` `0x00227e30:2386`) standard collision cylinder radius (`0x43160000 = 150.0` mm).
pub const MARIA_COL_RADIUS_MM: f32 = 150.0;

/// Exact `MariaSetColumn_CloseToTarget` (`SLUS_202.28` `0x00226680:1705,1713`) cylinder vertical span (`-50.0` to `-850.0` mm, full body height `1600.0` mm).
pub const MARIA_HITBOX_HEIGHT_MM: f32 = 1600.0;

/// Authentic Maria starting/max HP (`shCharacterMariaWorkInitAtGameStart`, `SLUS_202.28` `0x002205b0`).
pub const fn maria_max_hp_for_difficulty(difficulty: DifficultyLevel) -> f32 {
    match difficulty {
        DifficultyLevel::Beginner | DifficultyLevel::Easy => 160.0,
        DifficultyLevel::Normal | DifficultyLevel::Hard => 80.0,
    }
}

/// Authentic 7 main states (`MariaUpdateStatusExecPhase1` `SLUS_202.28` `0x00226e40` / `func_list_main`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MariaMainState {
    #[default]
    Stand = 0,
    CloseTo = 1,
    Alert = 2,
    Discover = 3,
    Recover = 4,
    Boredom = 5,
    Damaged = 6,
}

/// Authentic 9 sub-states (`mar_sub_*` `SLUS_202.28` `0x00224ef0..0x00225690`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MariaSubState {
    #[default]
    Stand = 0,
    Relax = 1,
    RelaxOff = 2,
    Afraid = 3,
    Tired = 4,
    OneStep = 5,
    Walk = 6,
    Run = 7,
    Damage = 8,
}

/// High-level companion animation/behavior state (mapped directly from [`MariaSubState`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MariaState {
    #[default]
    Stand,
    Walk,
    Run,
    Panic,
    Downed,
    Dead,
}

/// History breadcrumb point recorded from James' trajectory (`MariaSetStraightRoot` `0x00225bb0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreadcrumbPoint {
    pub position: Vec3,
    pub yaw: f32,
}

/// Maria companion controller (`Chacter/m3_maria_sub.c`).
#[derive(Debug, Clone)]
pub struct MariaCompanionController {
    /// Whether Maria is actively following James in the current scenario/room (flag 15 / `0x8000`).
    pub is_present: bool,
    /// Previous 60 Hz tick position in PS2 mm (for sub-frame render interpolation).
    pub prev_position: Vec3,
    pub position: Vec3,
    /// Previous 60 Hz tick yaw in radians (for sub-frame render interpolation).
    pub prev_yaw: f32,
    pub yaw: f32,
    pub health: f32,
    pub max_health: f32,
    /// High-level animation state derived from [`Self::sub_state`].
    pub state: MariaState,
    /// Authentic 7-state main FSM (`DAT_011b6be8`, `0x00226e40`).
    pub main_state: MariaMainState,
    /// Authentic 9-state sub FSM (`DAT_011b6bea`, `0x00224ef0..0x00225690`).
    pub sub_state: MariaSubState,
    /// Relax animation phase (`DAT_011b6e34`: `0`, `1`, `2`, `mar_sub_relax` `0x00224f70`).
    pub relax_phase: u8,
    /// Current locomotion speed parameter (`*(f32*)(work + 0xac)`: `0.0..=3.5`).
    pub speed_param: f32,
    /// Idle timer (`_DAT_011b6e10`, seconds; `>= 6.0` triggers `Alert` or `Boredom`).
    pub idle_timer: f32,
    /// Move timer (`_DAT_011b6e14`, seconds).
    pub move_timer: f32,
    /// Relax timer (`_DAT_011b6e1c` PS2 / `_DAT_01fb0f2c` PC `0x0052aa58`; `>= 10.0s` triggers
    /// relax phase 2; note Ghidra omitted `0x0052a9c0` from `sh2pc_00520000.c`).
    ///
    /// Note on intentionally unmodeled dead timer: `_DAT_011b6e20` (PS2 `m3_maria_sub.c:618,624,
    /// 630,636,2398`) / `_DAT_01fb0f30` (PC `FUN_0052ab20` `sh2pc_00520000.c:5810`, `FUN_0052c3b0`
    /// `sh2pc_00520000.c:6566`) is incremented only in `Afraid` and zeroed elsewhere, never read.
    pub relax_timer: f32,
    /// Post-damage invulnerability timer (`_DAT_011b6e18` PS2 / `_DAT_01fb0f28` PC, armed to
    /// `2.0s` on exiting `Damaged` -> `Stand` in `mar_muteki_set` `0x002249c0`, PC `0x0052a60c`
    /// in `mar_main_stand` `0x0052a5a0`, `0x0052a8fb` in `mar_main_damaged` `0x0052a890`, and
    /// helper `0x0052a470` called by `mar_main_close_to` `0x0052a630`).
    pub invuln_timer: f32,
    /// Fatigue tick counter (`_DAT_011b6e2c`, `> 399` triggers `Recover`/`Tired`).
    pub fatigue_ticks: i32,
    /// Maximum fatigue capacity (`_DAT_011b6e30`, default `600`).
    pub max_fatigue_ticks: i32,
    /// Whether Maria has direct line-of-sight to James (`DAT_011b6e3c`).
    pub has_los_to_james: bool,
    /// `true` when James bumped into Maria on the most recent physics tick (`MariaTouchJamesCheck` `0x00226190`).
    pub bumped_this_tick: bool,
    /// FIFO breadcrumb ring of James's recent positions (`O(1)` pop_front/push_back).
    pub trail: VecDeque<BreadcrumbPoint>,
    pub distance_to_james: f32,
    /// Stop/walk threshold (`1000.0` mm, `mar_main_close_to` `0x00224bd0:685`).
    pub stop_distance: f32,
    /// Walk threshold (`1000.0` mm, `mar_main_close_to` `0x00224bd0:685`).
    pub walk_distance: f32,
    /// Run threshold (`2000.0` mm, `mar_main_close_to` `0x00224bd0:683`).
    pub run_distance: f32,
    /// Panic/Alert enemy proximity threshold (`1500.0` mm).
    ///
    /// Note: this `1500.0` mm radius is an uncited approximation that differs semantically from
    /// `DAT_011b6e3a` (`m3_maria_sub.c:1870`), which copies `DAT_003c8400` populated by
    /// `shBattleAroundTargetEnemy()` (`m3_play.c:4919`, `sh_character_status.c:134-149`,
    /// distance-agnostic scan around Maria; retail PC: `DAT_01fb0f4d = DAT_01fb8104` at
    /// `sh2pc_00520000.c:6222`, from `FUN_00542660()` in `sh2pc_00530000.c:1502`). Line `1869`
    /// (`shBattleCheckTargetChara`) populates `DAT_011b6e3b`, not `DAT_011b6e3a`.
    pub panic_distance: f32,
    pub anim: CreatureAnimationController,
    /// Queued `(attack_id, effective_damage)` records emitted by [`Self::receive_damage`] for
    /// [`crate::endings::PlayingInfo::record_maria_damage_by_attack`]
    /// (`MariaCheckDamage` `0x002270d0` -> `GameMariaDamagedCountUp` `0x00290500` / `0x00539bd0`).
    pub pending_damage_events: Vec<(u16, f32)>,
    /// Persistent post-freefall pushback clamp counter (`chara + 0x104` / `sh2pc +0xf0`)
    /// armed by `MariaSetHeight` (`Chacter/m3_maria_sub.c:1765`, `sh2pc_00520000.c:6152`) and
    /// decremented by `clMakeWallHitCollectVector` (`0x001341a0` / `0x005254f0`).
    ///
    /// Intentional quirk fix vs original binaries: `MariaSetHeight` compares `maria.pos.y + 100.0`
    /// against James's floor-height global (`_DAT_003c7f04` / `DAT_01fb7c98`) instead of Maria's
    /// own `_DAT_011b6b54`; here we compare against Maria's own sampled `floor_y`.
    pub post_flag_timer: i32,
    /// Sticky fatal-damage latch (`SLUS_202.28` `DAT_011b6e36` `0x002270d0` / `sh2pc.exe`
    /// `DAT_01fb0f4c` `0x0052d630`); survives `+1.0 HP/s` regen until fatal clip completion.
    pub fatal_damage_latched: bool,
    /// Set when Maria's fatal clip finishes (`mar_sub_damage` `0x00225690:1132` -> `DAT_003c8410 = 2`
    /// / `DAT_01fb8117 = 2`), signaling `PlayerEventDeadAnimeFinish` (`0x00283820` / `0x0053b0d0`).
    pub death_anim_finished: bool,
}

impl Default for MariaCompanionController {
    fn default() -> Self {
        Self::new(DifficultyLevel::Normal)
    }
}

impl MariaCompanionController {
    /// Create Maria companion controller initialized for `difficulty`
    /// (`shCharacterMariaWorkInitAtGameStart` `0x002205b0`: `160.0` Beginner/Easy, `80.0` Normal/Hard).
    pub fn new(difficulty: DifficultyLevel) -> Self {
        let hp = maria_max_hp_for_difficulty(difficulty);
        Self {
            is_present: false,
            prev_position: Vec3::ZERO,
            position: Vec3::ZERO,
            prev_yaw: 0.0,
            yaw: 0.0,
            health: hp,
            max_health: hp,
            state: MariaState::Stand,
            main_state: MariaMainState::Stand,
            sub_state: MariaSubState::Stand,
            relax_phase: 0,
            speed_param: 0.0,
            idle_timer: 0.0,
            move_timer: 0.0,
            relax_timer: 0.0,
            invuln_timer: 0.0,
            fatigue_ticks: 0,
            max_fatigue_ticks: 600,
            has_los_to_james: true,
            bumped_this_tick: false,
            trail: VecDeque::with_capacity(64),
            distance_to_james: 0.0,
            stop_distance: MARIA_WALK_DISTANCE_MM,
            walk_distance: MARIA_WALK_DISTANCE_MM,
            run_distance: MARIA_RUN_DISTANCE_MM,
            panic_distance: 1500.0,
            anim: CreatureAnimationController::new_maria(),
            pending_damage_events: Vec::new(),
            post_flag_timer: 0,
            fatal_damage_latched: false,
            death_anim_finished: false,
        }
    }

    /// Spawns Maria at an explicit world pose `(spawn_pos, spawn_yaw)`.
    pub fn spawn(&mut self, spawn_pos: Vec3, spawn_yaw: f32) {
        self.is_present = true;
        self.prev_position = spawn_pos;
        self.position = spawn_pos;
        self.prev_yaw = spawn_yaw;
        self.yaw = spawn_yaw;
        self.state = MariaState::Stand;
        self.main_state = MariaMainState::Stand;
        self.sub_state = MariaSubState::Stand;
        self.speed_param = 0.0;
        self.bumped_this_tick = false;
        self.post_flag_timer = 0;
        self.fatal_damage_latched = false;
        self.death_anim_finished = false;
        self.trail.clear();
    }

    /// Places and resets Maria on room/stage connect (`MariaInitOnConnect` `SLUS_202.28` `0x00227e30`).
    ///
    /// Computes the default fallback placement `500.0 mm` along James's yaw
    /// (`x + sin(yaw) * 500.0`, `y`, `z + cos(yaw) * 500.0`) and resets locomotion/timers while
    /// preserving Maria's persistent HP across room transitions.
    ///
    /// Note: `SLUS_202.28` line 2374 has a prototype typo (`_sh2jms + 0x24 + PI` using Y instead of
    /// yaw `+0x34`); retail PC faces James (`normalize_angle(james_yaw + PI)`).
    pub fn teleport_on_room_connect(&mut self, james_pos: Vec3, james_yaw: f32) {
        let (sy, cy) = james_yaw.sin_cos();
        let pos = Vec3::new(
            james_pos.x + sy * MARIA_CONNECT_OFFSET_MM,
            james_pos.y,
            james_pos.z + cy * MARIA_CONNECT_OFFSET_MM,
        );
        let yaw = normalize_angle(james_yaw + PI);
        self.is_present = true;
        self.prev_position = pos;
        self.position = pos;
        self.prev_yaw = yaw;
        self.yaw = yaw;
        self.state = MariaState::Stand;
        self.main_state = MariaMainState::Stand;
        self.sub_state = MariaSubState::Stand;
        self.relax_phase = 0;
        self.speed_param = 0.0;
        self.idle_timer = 0.0;
        self.move_timer = 0.0;
        self.relax_timer = 0.0;
        self.invuln_timer = 0.0;
        self.fatigue_ticks = 0;
        self.has_los_to_james = true;
        self.bumped_this_tick = false;
        self.fatal_damage_latched = false;
        self.death_anim_finished = false;
        self.distance_to_james = MARIA_CONNECT_OFFSET_MM;
        self.trail.clear();
        self.anim.sync_maria(self.state);
    }

    /// Resets Maria to despawned default state (e.g. when `flag(15)` clears or returning to Title).
    pub fn reset(&mut self) {
        self.is_present = false;
        self.health = self.max_health;
        self.state = MariaState::Stand;
        self.main_state = MariaMainState::Stand;
        self.sub_state = MariaSubState::Stand;
        self.relax_phase = 0;
        self.speed_param = 0.0;
        self.idle_timer = 0.0;
        self.move_timer = 0.0;
        self.relax_timer = 0.0;
        self.invuln_timer = 0.0;
        self.fatigue_ticks = 0;
        self.bumped_this_tick = false;
        self.post_flag_timer = 0;
        self.fatal_damage_latched = false;
        self.death_anim_finished = false;
        self.trail.clear();
        self.distance_to_james = 0.0;
        self.pending_damage_events.clear();
    }

    /// Returns `true` when Maria latched fatal damage (`PlayerEventMariaDeadly` `0x00283880` /
    /// `FUN_0053b100` `0x0053b100`: `DAT_011b6e36 != 0` / `DAT_01fb0f4c != 0`).
    #[must_use]
    pub fn is_fatal_latched(&self) -> bool {
        self.is_present && self.fatal_damage_latched
    }

    /// Returns `true` when Maria's fatal clip completed (`mar_sub_damage` `0x00225690` ->
    /// `DAT_003c8410 = 2` / `PlayerEventDeadAnimeFinish` `0x00283820` / `FUN_0053b0d0` `0x0053b0d0`).
    #[must_use]
    pub fn is_death_anim_finished(&self) -> bool {
        self.is_present && self.death_anim_finished
    }

    /// Returns `true` when Maria is fatally downed or dead (`PlayerEventMariaDeadly` `0x00283880` /
    /// `FUN_0053b100` `0x0053b100`), excluding her from combat and separation during collapse.
    #[must_use]
    pub fn is_dead(&self) -> bool {
        self.is_present
            && (self.fatal_damage_latched
                || self.death_anim_finished
                || self.state == MariaState::Dead)
    }

    /// Evaluates sub-frame interpolated `(position, yaw)` for rendering at `alpha` in `[0.0, 1.0]`.
    #[must_use]
    pub fn interpolated_pose(&self, alpha: f32) -> (Vec3, f32) {
        let t = alpha.clamp(0.0, 1.0);
        (
            self.prev_position.lerp(self.position, t),
            lerp_angle_shortest(self.prev_yaw, self.yaw, t),
        )
    }

    /// Returns Maria's combat cylinder hitbox (`MariaInitOnConnect` `0x00227e30`: `radius = 150.0` mm).
    #[must_use]
    pub fn hitbox(&self) -> CombatHitbox {
        CombatHitbox::new_standing(self.position, MARIA_COL_RADIUS_MM, MARIA_HITBOX_HEIGHT_MM)
    }

    /// Appends a James breadcrumb if James moved `>= 200.0 mm` from the last recorded point.
    pub fn record_breadcrumb(&mut self, player_pos: Vec3, player_yaw: f32) {
        if let Some(last) = self.trail.back() {
            let dx = player_pos.x - last.position.x;
            let dz = player_pos.z - last.position.z;
            if dx * dx + dz * dz < 200.0 * 200.0 {
                return;
            }
        }
        if self.trail.len() >= 64 {
            self.trail.pop_front();
        }
        self.trail.push_back(BreadcrumbPoint {
            position: player_pos,
            yaw: player_yaw,
        });
    }

    /// Apply damage to Maria (`MariaCheckDamage` `SLUS_202.28` `0x002270d0`: `0.1x` friendly fire,
    /// `mar_muteki_set` `2.0s` invulnerability) and queue `(attack_id, effective_dmg)` for
    /// `GameMariaDamagedCountUp` (`0x00290500` PS2 / `0x00539bd0` PC).
    pub fn receive_damage(&mut self, damage: f32, is_player_friendly_fire: bool) {
        let attack_id = if is_player_friendly_fire {
            // Canonical player melee attack ID (`0x08` in `MariaCheckDamage` `0x002270d0`, `< 0x2a`).
            0x08
        } else {
            crate::endings::PC_PLAYER_ATTACK_ID_LIMIT
        };
        self.receive_damage_with_attack_id(damage, attack_id);
    }

    /// Apply damage to Maria with an explicit retail attack ID (`sh2pc.exe` `FUN_0052d630`
    /// `0x0052d630` / `SLUS_202.28` `MariaCheckDamage` `0x002270d0`):
    /// - Stomp attack IDs (`0x1f..=0x29` in `FUN_0052d630:7286`, shifted `+6` from `SLUS_202.28`
    ///   `0x19..=0x23`) are ignored.
    /// - Player melee attacks (`0x08..=0x1e`, `(7 < id) && (id < 0x1f)` in `FUN_0052d630`,
    ///   shifted `+6` from `SLUS_202.28`'s `< 0x19` for Born From a Wish) are scaled by `0.1x`
    ///   before `FUN_00539bd0` (`0x00539bd0`) routes them to `mar_damage_by_jms` (`id < 0x2a`).
    /// - Player firearm attacks (`0x01..=0x07`) deal full `1.0x` damage and route to
    ///   `mar_damage_by_jms`.
    /// - Enemy attacks (`>= 0x2a`) deal full `1.0x` damage and route to `mar_damage_by_enemy`.
    /// - Instant-fatal attack IDs (`1 | 2 | 4 | 6 | 0x13..=0x16 | 0x32 | 0x33` in
    ///   `FUN_0052d630:7300-7315`, shifted `+6` from `SLUS_202.28` `0x2c`/`0x2d` -> `0x32`/`0x33`)
    ///   or `health <= 0.0` latch `fatal_damage_latched` (`DAT_011b6e36` / `DAT_01fb0f4c`) and
    ///   play the damage collapse clip before `mar_sub_damage` (`0x00225690`) sets
    ///   `death_anim_finished` (`DAT_003c8410 = 2`).
    pub fn receive_damage_with_attack_id(&mut self, damage: f32, attack_id: u16) {
        // `FUN_0052d630` (`sh2pc_00520000.c:7285`) checks `DAT_01fb0f4b == 0 && DAT_01fb0f4c == 0`;
        // the upstream hit-detection gate `shBattleNoDamageHumanMaria` (`SLUS_202.28` `0x00124d60`,
        // `sh_character_status.c:543`) / `FUN_005431e0` (`0x005431e0`, `sh2pc_00540000.c:2095`)
        // blocks hits whenever `DAT_01fb0f4b != 0 || _DAT_01fb0f28 != 0.0` (in `Damaged` or
        // post-damage invulnerability).
        if !self.is_present
            || self.fatal_damage_latched
            || self.death_anim_finished
            || self.state == MariaState::Dead
            || self.main_state == MariaMainState::Damaged
            || self.invuln_timer > 0.0
        {
            return;
        }
        // `FUN_0052d630` (`sh2pc_00520000.c:7286`): ignore stomp attack IDs `0x1f..=0x29`
        // (shifted `+6` from `SLUS_202.28` `MariaCheckDamage` `0x002270d0:2013` `0x19..=0x23`).
        if (0x1f..=0x29).contains(&attack_id) {
            return;
        }
        let is_melee_friendly_fire = (8..0x1f).contains(&attack_id);
        let effective_dmg = if is_melee_friendly_fire {
            damage * 0.1
        } else {
            damage
        };
        if effective_dmg > 0.0 {
            self.pending_damage_events.push((attack_id, effective_dmg));
        }
        self.health = (self.health - effective_dmg).max(0.0);
        // `FUN_0052d630` (`sh2pc_00520000.c:7300-7315`) / `MariaCheckDamage` (`0x002270d0:2030-2039`):
        // latch `DAT_01fb0f4c` / `DAT_011b6e36` on instant-fatal attack IDs or `health <= 0.0`.
        if self.health <= 0.0 || matches!(attack_id, 1 | 2 | 4 | 6 | 0x13..=0x16 | 0x32 | 0x33) {
            self.fatal_damage_latched = true;
        }
        // `MariaCheckDamage` (`0x002270d0:2015`) / `FUN_0052d630` (`sh2pc_00520000.c:7289`):
        // reset `relax_phase` and `relax_timer` on hit; `invuln_timer` is armed on exiting
        // `Damaged` -> `Stand` (`mar_muteki_set` `0x002249c0:600` / `sh2pc.exe` `0x0052a60c`).
        // Enter `Downed` (not `Dead`) so `mar_sub_damage` (`0x00225690`) advances the collapse
        // clip to completion before setting `death_anim_finished` (`DAT_003c8410 = 2`).
        self.relax_phase = 0;
        self.relax_timer = 0.0;
        self.main_state = MariaMainState::Damaged;
        self.sub_state = MariaSubState::Damage;
        self.state = MariaState::Downed;
        self.anim.sync_maria(self.state);
    }

    /// Drains all queued `(attack_id, effective_damage)` records since the previous tick.
    pub fn drain_damage_events(&mut self) -> Vec<(u16, f32)> {
        std::mem::take(&mut self.pending_damage_events)
    }

    /// Target arbitration check (`0x542ad0`).
    pub fn should_enemy_target_maria(&self, enemy_pos: Vec3, player_pos: Vec3) -> bool {
        if !self.is_present || self.state == MariaState::Dead || self.state == MariaState::Downed {
            return false;
        }
        let m_dx = self.position.x - enemy_pos.x;
        let m_dz = self.position.z - enemy_pos.z;
        let m_dist_sq = m_dx * m_dx + m_dz * m_dz;
        let p_dx = player_pos.x - enemy_pos.x;
        let p_dz = player_pos.z - enemy_pos.z;
        let p_dist_sq = p_dx * p_dx + p_dz * p_dz;
        m_dist_sq < p_dist_sq
    }
}
