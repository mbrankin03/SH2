//! Eddie Dombrowski Boss (`chr/edb`, kind `0x205`) state machine and AI (1:1 PS2/PC parity).
//!
//! # Ground Truth:
//! - PS2 prototype (`SLUS_202.28`, `docs/decomp/slus/Enemy/en_edb.c`):
//!   - `0x001494c0` `enEDBInitData` — Room 1 (`phase=0, ammo=5`) vs Room 2 Meat Locker (`phase=1, ammo=6`).
//!   - `0x001496c0` `enEDBCtrlAutomatic` — 10-state dispatch (`0x002aa0f0`).
//!   - Exact binary timers: `Away` `120` (`0x78`), `Hidden` `60`/`600`, `Escape` `60`/`mode*60+180`,
//!     `Punch` `90` (`0x5a`), `Dead` `90` (`0x5a`). Animation clips complete via `anim_finished` (`*(i32*)(work+0x14) == -1`).
//! - Retail PC (`sh2pc.exe`) drift: see [`tables`].

mod away_hidden;
mod escape;
mod punch;
pub mod screen_check;
mod search_shoot;
pub mod tables;
mod update;

pub use screen_check::{
    eddie_check_into_screen, en_check_into_screen, is_point_into_screen, ScreenFrustum,
    EDB_SCREEN_CHECK_HEIGHT_MM,
};

pub use tables::{
    eddie_meat_obstacles_for_pos, ray_nearest_eddie_meat_hit, ray_nearest_eddie_meat_hit_indexed,
    ray_nearest_eddie_meat_hit_inflated, HangingMeatPendulum, EDB_AIM_ROT_MULT_PC,
    EDB_ATTACK_ID_PUNCH_PC, EDB_ATTACK_ID_SHOOT_PC, EDB_AUTO_RECOVERY, EDB_AWAY_FWD_PROBE_MM,
    EDB_AWAY_SIDE_PROBE_MM, EDB_AWAY_WALL_THRESHOLD_MM, EDB_DEF_AFFORD, EDB_ENDURANCE,
    EDB_HOLD_SPEED_PC, EDB_HP_ROOM1_PC, EDB_HP_ROOM2_PC, EDB_IN_PLACE_TURN_RATE_RAD_S,
    EDB_LOW_HP_HIDE_PCT_PC, EDB_MEAT_COVER_OFFSET_MM, EDB_MEAT_FLANK_ANGLE_RAD,
    EDB_MEAT_MIN_PLAYER_DIST_MM, EDB_PIVOT_TURN_THRESHOLD_RAD, EDB_PUNCH_CIRCLING_BREAKOUT_TICKS,
    EDB_PUNCH_LIMIT_PC, EDB_PUNCH_TIMER_PC_TICKS, EDB_ROOM1_DOOR_POS, EDB_ROOM2_CORNERS,
    EDB_RUN_SPEED_MULT_PC, EDB_SEARCH_CLOSE_PUNCH_GATE_TICKS, EDB_SEARCH_TIMER_PC_TICKS,
    EDB_TURN_ROTATE_START_SECS, EDB_TURN_STEP_RAD, EDB_WALK_SPEED_MULT_PC, NIK_MEAT_HEIGHT_MM,
    NIK_MEAT_POSITIONS_MM, NIK_MEAT_RADIUS_MM,
};

use crate::ai::creatures::{xz_dist, CreatureStats};
use crate::ai::pathfinding::{
    check_path2_ray, check_path_ray_for_enemy, EnemyPathState, PathEnemyType, RoomForbiddenAreas,
};
use crate::ai::sensory::{normalize_angle, AiWallSource, DifficultyLevel, PerceivableTarget};
use crate::combat::attack_list::WeaponGrip;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_6, PI};

/// Eddie Boss state machine enum matching `0x002aa0f0` (`enEDBCtrlAutomatic` `SLUS 0x001496c0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum EdbState {
    #[default]
    Approach = 0,
    Away = 1,
    Hidden = 2,
    Escape = 3,
    Search = 4,
    Shoot = 5,
    Punch = 6,
    Damage = 7,
    Escape2 = 8,
    Dead = 9,
}

/// Eddie Boss AI controller (`en_edb.c`, kind `0x205`).
#[derive(Debug, Clone)]
pub struct EddieController {
    pub id: u32,
    pub position: Vec3,
    pub yaw: f32,
    /// `0` = Room 1 corridor, `1` = Room 2 meat locker (`work+0x05`).
    pub phase: u8,
    pub state: EdbState,
    pub sub_state: u8,
    pub stats: CreatureStats,
    /// Set by animation driver when current clip finishes (`*(i32*)(work + 0x14) == -1`).
    pub anim_finished: bool,
    /// Speed multiplier recovering at `+0.5/s` up to `1.0` (`work+0xb8` `SLUS_202.28` /
    /// `work+0xc0` `sh2pc.exe`; slowed to `0.5` on non-stagger hits, or `0.1` on non-lethal
    /// Hyper Spray hits on retail PC).
    pub speed_scale: f32,
    /// Revolver chamber rounds (`5` in Room 1, `6` in Room 2, `work+0xbc`).
    pub ammo: u8,
    /// Remaining aggression budget before retreating (`work+0xc2`).
    pub afford: i8,
    /// Consecutive punch counter (`work+0xc4`).
    pub punch_count: u8,
    /// Collision radius (`200.0` normal, widens to `250.0` while aiming on retail PC `0x004b34a0`).
    pub radius_mm: f32,
    /// Exact binary state timer in 60 Hz ticks (`Away 120`, `Hidden 60/600`, `Escape 60/mode*60+180`, `Punch 300`, `Dead 90`).
    pub timer_ticks: f32,
    /// Authentic `enInitPath`/`enSetPath` steering state (`work+0x20..+0x2f`, `SLUS 0x00144ae0`).
    pub path: EnemyPathState,
    /// Direction of current in-place turn animation (`true` = `TURN_LEFT` slot `4` `+240°/s`,
    /// `false` = `TURN_RIGHT` slot `5` `-240°/s`, `enEDBAnimeExec` `0x0014d1d0:1973-1982`).
    pub turn_dir_left: bool,
    /// Elapsed seconds in the active in-place turn clip (`0x41a0` = `7/30 s` yaw-rotation start).
    pub turn_elapsed_secs: f32,
    /// Retail PC critical-state flag (`enFlagSetCritical` `sh2pc 0x004a6890` / `enFlagResetCritical`
    /// `0x004a68a0`, bit 3 `0x08` on `chara+0x148`; set during `Escape sub 0 -> 1` turn-away).
    pub is_critical_flag: bool,
    /// Chained corner-pivot counter in `enEDBCtrlEscape sub 4/5` (`work+0xc1` `SLUS` / `work+0xc9`
    /// `sh2pc 0x004b2fa4..0x004b2ffb`, max `3` turns).
    pub escape_turn_count: u8,
    /// Blocked-path stall counter cleared in `enEDBCtrlEscape sub 0/1/2` (`work+0xc3` `SLUS` /
    /// `work+0xcb` `sh2pc 0x004b2cb0`).
    pub escape_stall_count: u8,
    /// Monotonic counter incremented on `enEDBAnimeReset(4 | 5)` in `Escape sub 5` (`sh2pc 0x004b3034`
    /// / `0x004b3064`) so `boss_anim_sync/eddie_mary.rs` force-restarts the turn clip.
    pub turn_restart_seq: u32,
    /// `enEDBCtrlSearch` (`0x0014ac80`) wander sway angle offset (`work+0xb0`) and velocity (`work+0xb4`).
    pub search_sway_ang: f32,
    pub search_sway_vel: f32,
    /// Active aim-hold animation speed multiplier (`sh2pc.exe` `FUN_004b1110` + `0x004b34a0:1318`).
    pub hold_anim_speed_scale: f32,
    /// Selected Room 2 meat-carcass cover index (`0..11`, `enEDBGetNearMeat` `0x0014c880`).
    pub target_meat_idx: Option<usize>,
    /// Selected Room 2 cover world point `500 mm` behind `target_meat_idx` (`work+0xa0..+0xac`).
    pub target_meat_pos: Vec3,
    /// Last observed player weapon grip (`enGetPlayerWeapon` `0x00142c00` / `sh2pc 0x004a66b0`).
    pub last_player_weapon: WeaponGrip,
    /// Set by `receive_hit` when a hit landed without staggering Eddie (`enEDBSetDamage == 0`),
    /// allowing `Away` (`0x00149970` / `sh2pc 0x004b151b`) and `Punch sub 6` (`0x0014b6a0:1085`)
    /// to execute immediate counter-shot transitions.
    pub non_stagger_hit_pending: bool,
    pub target_corner_idx: usize,
    pub mark_ring: [i8; 3],
    pub mark_idx: usize,
    pub active_attack_id: Option<u16>,
    /// Set when Room 1 flee finishes (`_DAT_0112645c |= 0x200000`).
    pub room1_escaped_event: bool,
    /// Set when Room 2 death finishes (`_DAT_0112645c |= 0x400000`).
    pub room2_dead_event: bool,
    /// One-shot VFX event: Eddie fired revolver (`enEDBSetGunFire` `0x0014d780` -> `EFCTSetGunFireEddie` `0x0013c0d0`).
    pub gun_fire_fx_event: bool,
    /// One-shot VFX event: Eddie ejected 6 revolver casings on reload (`enEDBSetCartridge` `0x0014d8a0` -> `EFCTSetDischargeCartridgeEddie` `0x00222940`).
    pub cartridge_eject_fx_event: bool,
}

impl EddieController {
    /// Construct a new Eddie Boss controller (`enEDBInitData` `SLUS 0x001494c0` / `sh2pc 0x004b1360`).
    pub fn new(
        id: u32,
        position: Vec3,
        yaw: f32,
        is_room2: bool,
        difficulty: DifficultyLevel,
    ) -> Self {
        let idx = difficulty.as_index();
        let hp = if is_room2 {
            EDB_HP_ROOM2_PC[idx]
        } else {
            EDB_HP_ROOM1_PC[idx]
        };
        let norm_yaw = normalize_angle(yaw);
        Self {
            id,
            position,
            yaw: norm_yaw,
            phase: u8::from(is_room2),
            state: if is_room2 {
                EdbState::Search
            } else {
                EdbState::Approach
            },
            sub_state: 0,
            stats: CreatureStats::new(hp, EDB_ENDURANCE[idx], EDB_AUTO_RECOVERY[idx]),
            anim_finished: false,
            speed_scale: 1.0,
            ammo: if is_room2 { 6 } else { 5 },
            afford: EDB_DEF_AFFORD[idx],
            punch_count: 0,
            radius_mm: 200.0,
            timer_ticks: 0.0,
            path: EnemyPathState::new(norm_yaw),
            turn_dir_left: true,
            turn_elapsed_secs: 0.0,
            is_critical_flag: false,
            escape_turn_count: 0,
            escape_stall_count: 0,
            turn_restart_seq: 0,
            search_sway_ang: 0.0,
            search_sway_vel: 0.0,
            hold_anim_speed_scale: 1.0,
            target_meat_idx: None,
            target_meat_pos: position,
            last_player_weapon: WeaponGrip::None,
            non_stagger_hit_pending: false,
            target_corner_idx: 0,
            mark_ring: [-1, -1, -1],
            mark_idx: 0,
            active_attack_id: None,
            room1_escaped_event: false,
            room2_dead_event: false,
            gun_fire_fx_event: false,
            cartridge_eject_fx_event: false,
        }
    }

    /// Computes Eddie's revolver muzzle world position and horizontal aim direction
    /// (`enEDBSetGunFire` `SLUS_202.28` `0x0014d780`, `Enemy/en_edb.c:2081-2132`):
    /// midpoint of bones `0x1e` (`30`) and `0x1f` (`31`), plus local `(0.0, -75.0, +225.0)` mm,
    /// rotated by Eddie's Y yaw (`+0x34`) and added to `self.position` (`+0x20`).
    #[must_use]
    pub fn gun_fire_world_pose(&self, bone_30_local: Vec3, bone_31_local: Vec3) -> (Vec3, Vec3) {
        let local = (bone_30_local + bone_31_local) * 0.5 + Vec3::new(0.0, -75.0, 225.0);
        let (sin_y, cos_y) = self.yaw.sin_cos();
        let rotated = Vec3::new(
            local.x * cos_y + local.z * sin_y,
            local.y,
            -local.x * sin_y + local.z * cos_y,
        );
        let dir = Vec3::new(rotated.x, 0.0, rotated.z).normalize_or(Vec3::new(sin_y, 0.0, cos_y));
        (self.position + rotated, dir)
    }

    /// Computes Eddie's revolver reload casing ejection world position
    /// (`enEDBSetCartridge` `SLUS_202.28` `0x0014d8a0`, `Enemy/en_edb.c:2137-2161`):
    /// bone `0x1f` (`31`) plus local `(0.0, -40.0, +60.0)` mm, rotated by Eddie's Y yaw (`+0x34`)
    /// and added to `self.position` (`+0x20`).
    #[must_use]
    pub fn cartridge_eject_world_pos(&self, bone_31_local: Vec3) -> Vec3 {
        let local = bone_31_local + Vec3::new(0.0, -40.0, 60.0);
        let (sin_y, cos_y) = self.yaw.sin_cos();
        let rotated = Vec3::new(
            local.x * cos_y + local.z * sin_y,
            local.y,
            -local.x * sin_y + local.z * cos_y,
        );
        self.position + rotated
    }

    /// Walk speed in mm/s (`enEDBGetWalkSpeed` `SLUS 0x0014d9f0` / `sh2pc 0x004b1050`).
    pub fn walk_speed(&self, difficulty: DifficultyLevel) -> f32 {
        1000.0 * self.speed_scale * EDB_WALK_SPEED_MULT_PC[difficulty.as_index()]
    }

    /// Run speed in mm/s (`enEDBGetRunSpeed` `SLUS 0x0014da80` / `sh2pc 0x004b10b0`).
    pub fn run_speed(&self, difficulty: DifficultyLevel) -> f32 {
        1400.0 * self.speed_scale * EDB_RUN_SPEED_MULT_PC[difficulty.as_index()]
    }

    /// Retail PC `enEDBGetHoldSpeed` (`sh2pc.exe` `FUN_004b1110` `0x004b1110`, `0x004b34a0:1318`):
    /// returns `1.0` in Room 1 (`phase == 0`), `EDB_HOLD_SPEED_PC[diff]` (clamped `>= 1.0` against
    /// `WeaponGrip::Shotgun`) `* self.speed_scale` in Room 2 (`phase == 1`), and applies the
    /// `1/3×` full-HP first-aim slowdown strictly when `diff_idx < 3` (`difficulty < Hard`).
    #[must_use]
    pub fn compute_hold_speed_scale(
        &self,
        diff_idx: usize,
        player_weapon: WeaponGrip,
        apply_full_hp_slowdown: bool,
    ) -> f32 {
        let mut s = if self.phase == 0 {
            1.0
        } else {
            let mut mult = EDB_HOLD_SPEED_PC[diff_idx.min(4)];
            if player_weapon == WeaponGrip::Shotgun && mult < 1.0 {
                mult = 1.0;
            }
            mult * self.speed_scale
        };
        if apply_full_hp_slowdown && diff_idx < 3 {
            s /= 3.0;
        }
        s.max(0.0)
    }

    /// Public helper delegating `enEDBGetHoldSpeed` (`sh2pc.exe` `0x004b1110`) for `anim_and_motion`.
    #[must_use]
    pub fn hold_speed_scale(&self, difficulty: DifficultyLevel, player_weapon: WeaponGrip) -> f32 {
        let full_hp = self.state == EdbState::Shoot
            && self.sub_state == 2
            && self.stats.health >= self.stats.max_health;
        self.compute_hold_speed_scale(difficulty.as_index(), player_weapon, full_hp)
    }

    /// Evaluate sight without walls (`enEDBCanSeePlayer` `SLUS 0x0014ce50` / `sh2pc 0x004b1ca0`).
    pub fn can_see_player(&self, target_pos: Vec3) -> u8 {
        self.can_see_player_with_los(target_pos, true)
    }

    /// Evaluate sight with `.cld` wall + `ps193` hanging-meat LOS check (`enEDBCanSeePlayer`
    /// `SLUS_202.28` `0x0014ce50` / `sh2pc.exe` `FUN_004b1ca0` `0x004b1ca0`: returns `0` if
    /// `enCheckPath2` `0x004a9d20` -> `0x004a7550` `EyeRayMode::Thru` at `self.position.y - 750.0`
    /// mm hits; no forbidden-area check).
    pub fn can_see_player_with_walls(
        &self,
        target_pos: Vec3,
        wall_source: AiWallSource<'_>,
        _forbidden: Option<&RoomForbiddenAreas>,
    ) -> u8 {
        let wall_clear =
            check_path2_ray(PathEnemyType::Eddie, self.position, target_pos, wall_source) < 0.0;
        let meat_clear = if self.phase == 1 {
            let delta = Vec3::new(
                target_pos.x - self.position.x,
                0.0,
                target_pos.z - self.position.z,
            );
            let dist = delta.length();
            if dist > 1e-3 {
                let origin = Vec3::new(self.position.x, -1000.0, self.position.z);
                ray_nearest_eddie_meat_hit(origin, delta / dist, 0.0, dist).is_none()
            } else {
                true
            }
        } else {
            true
        };
        self.can_see_player_with_los(target_pos, wall_clear && meat_clear)
    }

    fn can_see_player_with_los(&self, target_pos: Vec3, has_los: bool) -> u8 {
        if !has_los {
            return 0;
        }
        let dx = target_pos.x - self.position.x;
        let dz = target_pos.z - self.position.z;
        let dist = xz_dist(self.position, target_pos);
        if dist > 5000.0 {
            return 0;
        }
        let ang = normalize_angle(dx.atan2(dz) - self.yaw).abs();
        if dist < 550.0 && ang < FRAC_PI_6 {
            3
        } else if dist < 4000.0 && ang < FRAC_PI_6 {
            2
        } else if ang <= 1.396_263_4 {
            1
        } else {
            0
        }
    }

    /// Evaluates `enCheckPlayerCondition` (`SLUS_202.28` `0x00142cc0` / `sh2pc.exe` `0x004a93e0`):
    /// - bit `0` (`1`): James is aiming/locked on target (`DAT_003c8403 != 0`).
    /// - bit `1` (`2`): James has a firearm equipped (`enGetPlayerWeapon() in 1..=3`).
    /// - bit `2` (`4`): `angle_diff(player_yaw + PI, eddie_yaw) >= PI/2` (turned away from Eddie).
    #[must_use]
    pub fn check_player_condition(
        &self,
        target: &PerceivableTarget,
        player_weapon: WeaponGrip,
        player_is_aiming: bool,
    ) -> u8 {
        let mut bits = u8::from(player_is_aiming);
        if Self::is_player_firearm(player_weapon) {
            bits |= 2;
        }
        if normalize_angle((target.yaw + PI) - self.yaw).abs() >= FRAC_PI_2 {
            bits |= 4;
        }
        bits
    }

    /// Returns `true` when `weapon` matches `enCheckPlayerWeapon` (`SLUS_202.28` `0x00142c10` /
    /// `sh2pc.exe` `0x004a66c0`: `DAT_003c8408 in 1..=3`, Handgun / Shotgun / Hunting Rifle).
    #[inline]
    #[must_use]
    pub const fn is_player_firearm(weapon: WeaponGrip) -> bool {
        matches!(
            weapon,
            WeaponGrip::Handgun | WeaponGrip::Shotgun | WeaponGrip::HuntingRifle
        )
    }

    /// Apply incoming damage (`enEDBSetDamage` `SLUS_202.28` `0x0014cc60` / `sh2pc.exe`
    /// `FUN_004b0c60` `0x004b0c60`).
    ///
    /// `spray_power` uses signed `FUN_004a67b0` (`0x004a67b0`) / `enGetSprayPower` (`0x00142e00`):
    /// Green `2`, Purple `-1`, White/Yellow `0`. Retail PC drift vs `SLUS_202.28` (`0x0014cc60`):
    /// PS2 prototype wrote `0.5f` and only ended Room 1 on `enGetSprayPower() > 1` (Green);
    /// retail PC `FUN_004b0c60` (`0x004b0c81..0x004b0cd5`) ends Room 1 on any `spray_power != 0`
    /// (Purple `-1` or Green `2`), ends Room 2 on `spray_power == 2`, leaves `speed_scale`
    /// unchanged on `0`, and slows Room 2 to `0.1f` (`0x3dcccccd`) on `-1`.
    pub fn receive_hit(
        &mut self,
        ap: f32,
        damage_kind: u8,
        is_spray: bool,
        spray_power: i8,
        difficulty: DifficultyLevel,
    ) {
        if self.state == EdbState::Dead {
            return;
        }
        let idx = difficulty.as_index();

        if is_spray {
            // `sh2pc.exe` `FUN_004b0c60` (`0x004b0c74..0x004b0cd5`) & `SLUS_202.28` `enEDBSetDamage`
            // (`0x0014cc60`, `Enemy/en_edb.c:1808-1816`) unconditionally call `enReduceHP`
            // (`FUN_004a6160`) before branching on signed `FUN_004a67b0` (`0x004a67b0`).
            let _ = self.stats.reduce_hp(ap);
            if (self.phase == 0 && spray_power != 0) || spray_power == 2 {
                self.stats.health = 0.0;
                self.stats.hp_rate = 0.0;
                self.transition(if self.phase == 0 {
                    EdbState::Escape2
                } else {
                    EdbState::Dead
                });
                return;
            }
            if spray_power != 0 {
                self.speed_scale = 0.1;
            }
            return;
        }

        let mut mult = match damage_kind {
            0x13..=0x16 => 2.0,
            0x17 => 5.0,
            _ => 1.0,
        };

        let aiming = self.state == EdbState::Shoot && self.sub_state == 2;
        let punching = self.state == EdbState::Punch && self.sub_state <= 3;
        if idx > 1 && aiming && matches!(damage_kind, 1 | 2 | 0x0c | 0x0d) {
            mult *= 0.4;
            self.stats.health = (self.stats.health - ap * mult).max(0.0);
            if self.stats.health > 0.0 {
                return;
            }
        } else if punching && matches!(damage_kind, 1 | 2 | 0x0c | 0x0d | 0x0f | 0x12) {
            mult *= 0.5;
            if self.phase == 1 && idx < 3 {
                self.speed_scale = 0.5;
            }
            self.stats.health = (self.stats.health - ap * mult).max(0.0);
            if self.stats.health > 0.0 {
                return;
            }
        } else {
            self.stats.health = (self.stats.health - ap * mult).max(0.0);
            self.stats.endurance = (self.stats.endurance - ap * mult).max(0.0);
        }

        self.afford = self.afford.saturating_sub(1);

        let staggers = idx == 0
            || self.phase == 0
            || self.stats.health <= 0.0
            || self.stats.endurance <= 0.0
            || matches!(damage_kind, 0x11 | 0x13..=0x18);

        if staggers {
            if self.stats.endurance <= 0.0 {
                self.stats.endurance = self.stats.max_endurance;
            }
            self.speed_scale = 1.0;
            self.non_stagger_hit_pending = false;
            self.is_critical_flag = false;
            self.state = EdbState::Damage;
            self.sub_state = 1;
            self.anim_finished = false;
        } else {
            self.speed_scale = 0.5;
            self.non_stagger_hit_pending = true;
        }
    }

    pub(super) fn add_afford(&mut self, idx: usize) {
        self.afford = self.afford.saturating_add(3).min(EDB_DEF_AFFORD[idx]);
    }

    pub(super) fn check_mark(&self, id: i8) -> bool {
        self.mark_ring.contains(&id)
    }

    pub(super) fn set_mark(&mut self, id: i8) {
        self.mark_idx = (self.mark_idx + 1) % self.mark_ring.len();
        self.mark_ring[self.mark_idx] = id;
    }

    pub(super) fn transition(&mut self, next: EdbState) {
        self.state = next;
        self.sub_state = 0;
        self.anim_finished = false;
        self.turn_elapsed_secs = 0.0;
        self.is_critical_flag = false;
    }

    pub(super) fn turn_towards(&mut self, desired_yaw: f32, max_step: f32) {
        let diff = normalize_angle(desired_yaw - self.yaw);
        let step = diff.clamp(-max_step, max_step);
        self.yaw = normalize_angle(self.yaw + step);
    }
}

#[cfg(test)]
mod tests;
