//! Eddie Dombrowski Boss (`en_edb.c`) parameter tables & Hanging Meat pendulum (`enNIKCtrlMain`).
//!
//! # Ground Truth:
//! - `SLUS_202.28`: `0x002a9ce0` (`door_pos`), `0x002a9cf0` (`room_corner[6]`), `0x002aa070..0x002aa248`, `0x0014ddd0` (`enNIKCtrlMain`).
//! - `sh2pc.exe`: `0x004b1050..0x004b1360` (retail HP/speed/punch-limit retuning), `0x004b34a0`/`0x004b4220` (`+6` attack ID shift).

use crate::ai::creatures::PS2_ENEMY_TICK_HZ;
use glam::Vec3;

/// Retail PC Eddie Room 1 HP table (`sh2pc 0x004b1360`; SLUS `0x002aa070` had `500.0` for Beginner).
pub const EDB_HP_ROOM1_PC: [f32; 5] = [100.0, 1800.0, 2500.0, 4000.0, 5000.0];
/// Retail PC Eddie Room 2 HP table (`sh2pc 0x004b1360`; SLUS `0x002aa090` had `[2000, 4000, 5000, 7000, 10000]`).
pub const EDB_HP_ROOM2_PC: [f32; 5] = [1000.0, 4000.0, 5000.0, 10_000.0, 12_000.0];
/// Eddie endurance table (`SLUS 0x002aa0b0`, unchanged on PC).
pub const EDB_ENDURANCE: [f32; 5] = [200.0, 300.0, 350.0, 500.0, 600.0];
/// Eddie endurance recovery per second (`SLUS 0x002aa1b0` `enEDBAutoRecovery` `0x0014d950`).
pub const EDB_AUTO_RECOVERY: [f32; 5] = [10.0, 50.0, 70.0, 100.0, 150.0];
/// Retail PC walk speed multipliers (`sh2pc 0x004b1050`, base `1000.0` mm/s).
pub const EDB_WALK_SPEED_MULT_PC: [f32; 5] = [0.7, 0.8, 1.0, 1.2, 1.5];
/// Retail PC run speed multipliers (`sh2pc 0x004b10b0`, base `1400.0` mm/s).
pub const EDB_RUN_SPEED_MULT_PC: [f32; 5] = [0.7, 0.8, 1.0, 1.4, 1.5];
/// Retail PC aiming rotation multipliers (`sh2pc 0x004b11a0`, × `0.05235988` rad/tick).
pub const EDB_AIM_ROT_MULT_PC: [f32; 5] = [0.5, 0.6, 0.85, 1.2, 1.5];
/// Retail PC gun-hold / aim animation speed multipliers (`sh2pc.exe` `FUN_004b1110` `0x004b1110`,
/// clamped to `>= 1.0` when player equips Shotgun `weapon_id == 2`).
pub const EDB_HOLD_SPEED_PC: [f32; 5] = [0.5, 0.6, 0.72, 1.2, 1.5];
/// Default hits-before-retreat counter (`SLUS 0x002aa238` `enEDBGetDefAfford` `0x0014dc50`).
pub const EDB_DEF_AFFORD: [i8; 5] = [7, 10, 15, 20, 30];
/// Retail PC consecutive punch limit (`sh2pc 0x004b1230`; SLUS `0x002aa248` had `[2, 3, 3, 4, 5]`).
pub const EDB_PUNCH_LIMIT_PC: [u8; 5] = [2, 3, 3, 5, 10];

/// Base turn step (`3°` = `0.05235988` rad/tick, `SLUS 0x001497e0`).
pub const EDB_TURN_STEP_RAD: f32 = 0.052_359_88;
/// In-place turn clip angular velocity (`240°/s` = `4.1887903` rad/s, `enEDBAnimeExec`
/// `SLUS_202.28` `0x0014d1d0`, `en_edb.c:1978` / `sh2pc.exe` `0x004b1dc0:854`).
pub const EDB_IN_PLACE_TURN_RATE_RAD_S: f32 = 4.188_790_3;
/// Turn clip yaw-rotation start time (`0x41a0 / 0x960 = 7` frames @ `30` fps, `enEDBAnimeExec`
/// `SLUS_202.28` `0x0014d1d0`, `en_edb.c:1975`).
pub const EDB_TURN_ROTATE_START_SECS: f32 = 7.0 / 30.0;
/// `Away` wall proximity threshold triggering a 90° escape turn (`500.0` mm, `enEDBCtrlAway`
/// `SLUS_202.28` `0x00149970`, `en_edb.c:397` / `sh2pc.exe` `0x004b175c`).
pub const EDB_AWAY_WALL_THRESHOLD_MM: f32 = 500.0;
/// `Away` lateral clearance probe length (`400.0` mm = `0x43c80000`, `enEDBCtrlAway`
/// `SLUS_202.28` `0x00149970`, `en_edb.c:398` / `sh2pc.exe` `0x004b178d`).
pub const EDB_AWAY_SIDE_PROBE_MM: f32 = 400.0;
/// `Away` post-turn forward clearance check length (`500.0` mm = `0x43fa0000`, `enEDBCtrlAway`
/// `SLUS_202.28` `0x00149970`, `en_edb.c:344` / `sh2pc.exe` `0x004b1597`).
pub const EDB_AWAY_FWD_PROBE_MM: f32 = 500.0;
/// `Hidden` meat-slab cover offset behind carcass away from James (`500.0` mm = `0x43fa0000`,
/// `enEDBGetNearMeat` `SLUS_202.28` `0x0014c880`, `en_edb.c:1601` / `sh2pc.exe` `0x004b1ad0:686`).
pub const EDB_MEAT_COVER_OFFSET_MM: f32 = 500.0;
/// `Hidden` minimum distance from James for a valid meat-slab cover position (`2000.0` mm,
/// `enEDBGetNearMeat` `SLUS_202.28` `0x0014c880`, `en_edb.c:1610` / `sh2pc.exe` `0x004b1ad0:695`).
pub const EDB_MEAT_MIN_PLAYER_DIST_MM: f32 = 2000.0;
/// `Hidden` flanking cover-compromise angle (`120°` = `2.0943952` rad, `enEDBCtrlHidden`
/// `SLUS_202.28` `0x00149e30`, `en_edb.c:574` / `sh2pc.exe` `0x004b2700:1221`).
pub const EDB_MEAT_FLANK_ANGLE_RAD: f32 = 2.094_395_2;
/// `Hidden` / `Punch` pivot turn angle threshold (`50°` = `0.87266463` rad, `enEDBCtrlHidden`
/// `SLUS_202.28` `0x00149e30:479` & `enEDBCtrlPunch` `0x0014b6a0:1205`).
pub const EDB_PIVOT_TURN_THRESHOLD_RAD: f32 = 0.872_664_63;
/// Retail PC `Punch` approach timeout (`300` ticks = `0x12c`, `sh2pc.exe` `0x004b3c0f`;
/// `SLUS_202.28` `0x0014b6a0:1110` used `90` = `0x5a`).
pub const EDB_PUNCH_TIMER_PC_TICKS: f32 = 300.0;
/// Retail PC `Punch` circling breakout timer threshold (`180` ticks = `0xb4`, `sh2pc.exe`
/// `0x004b3de6`): in `sub 1 | 2`, when `|angle_diff(yaw, player_dir)| > PI/2` and
/// `timer_ticks < 180.0` (2.0 s elapsed out of 5.0 s), Eddie aborts rushing and enters `Shoot`.
pub const EDB_PUNCH_CIRCLING_BREAKOUT_TICKS: f32 = 180.0;
/// Retail PC `Search` state timeout (`600` ticks = `0x258` = `10.0` s, `sh2pc.exe` `0x004b32d8`;
/// `SLUS_202.28` `0x0014ac80` had no `Search` timer).
pub const EDB_SEARCH_TIMER_PC_TICKS: f32 = 600.0;
/// Retail PC `Search` close-range rush gate (`450` ticks = `0x1c2`, `sh2pc.exe` `0x004b337d`):
/// when `see == 0` (or `see == 1` at punch limit) and `dist < 1500.0`, transitions to `Punch`
/// only once `timer_ticks < 450.0` (after 2.5 s of searching).
pub const EDB_SEARCH_CLOSE_PUNCH_GATE_TICKS: f32 = 450.0;
/// Retail PC Room 2 low-HP hide percentage threshold (`30.0%`, `sh2pc.exe` `0x004b34a0`,
/// `0x004b4190`; `SLUS_202.28` used `20.0%`).
pub const EDB_LOW_HP_HIDE_PCT_PC: f32 = 30.0;
/// Retail PC attack IDs (`+6` over SLUS `0x34`/`0x35`).
pub const EDB_ATTACK_ID_SHOOT_PC: u16 = 0x3a;
pub const EDB_ATTACK_ID_PUNCH_PC: u16 = 0x3b;
/// Room 1 exit door position (`door_pos` `SLUS 0x002a9ce0`).
pub const EDB_ROOM1_DOOR_POS: Vec3 = Vec3::new(100_000.0, 0.0, -99_100.0);
/// Room 2 meat-locker 6 corner waypoints (`room_corner[6]` `SLUS 0x002a9cf0`).
pub const EDB_ROOM2_CORNERS: [Vec3; 6] = [
    Vec3::new(142_500.0, 0.0, -103_750.0),
    Vec3::new(142_500.0, 0.0, -96_250.0),
    Vec3::new(138_250.0, 0.0, -103_750.0),
    Vec3::new(138_250.0, 0.0, -97_500.0),
    Vec3::new(139_500.0, 0.0, -96_250.0),
    Vec3::new(142_500.0, 0.0, -97_000.0),
];

/// Hanging meat slab collision cylinder radius (`200.0` mm) and height (`2000.0` mm)
/// (`enNIKInitData` `SLUS_202.28` `0x0014dd40` / `sh2pc 0x004b12b0`: `enSetSize(200, 2000, 1250, 1250)`).
pub const NIK_MEAT_RADIUS_MM: f32 = 200.0;
pub const NIK_MEAT_HEIGHT_MM: f32 = 2000.0;

/// Exact 11 hanging meat carcass positions in `ps193` (Eddie Boss Room 2) extracted 1:1 from
/// `SLUS_202.28` `nik_pos_data` (`0x002a9d80`, stride `0x40`, translation at `+0x00`).
pub const NIK_MEAT_POSITIONS_MM: [Vec3; 11] = [
    Vec3::new(138_900.0, -2000.0, -97_760.61),
    Vec3::new(140_200.0, -2000.0, -97_561.61),
    Vec3::new(141_500.0, -2000.0, -96_916.05),
    Vec3::new(138_900.0, -2000.0, -98_986.56),
    Vec3::new(141_500.0, -2000.0, -98_202.31),
    Vec3::new(138_900.0, -2000.0, -100_236.04),
    Vec3::new(140_200.0, -2000.0, -99_800.35),
    Vec3::new(141_500.0, -2000.0, -101_270.47),
    Vec3::new(138_900.0, -2000.0, -102_965.66),
    Vec3::new(140_200.0, -2000.0, -102_423.51),
    Vec3::new(141_500.0, -2000.0, -102_587.93),
];

/// Returns the 11 `enNIK` hanging meat slab positions when `pos` is inside `ps193` (Eddie Room 2),
/// or an empty slice everywhere else (zero-allocation).
#[inline]
pub fn eddie_meat_obstacles_for_pos(pos: Vec3) -> &'static [Vec3] {
    if (137_000.0..=144_000.0).contains(&pos.x) && (-106_000.0..=-94_000.0).contains(&pos.z) {
        &NIK_MEAT_POSITIONS_MM
    } else {
        &[]
    }
}

/// Returns the closest `(meat_index, hit_distance_mm)` along ray `(origin, dir)` in
/// `[min_range, max_range]` against the 11 `ps193` `enNIK` hanging meat cylinders
/// (`radius = 200 mm`, `y in [-2000, 0]`, `enNIKInitData` `SLUS_202.28` `0x0014dd40`).
pub fn ray_nearest_eddie_meat_hit_indexed(
    origin: Vec3,
    dir: Vec3,
    min_range: f32,
    max_range: f32,
) -> Option<(usize, f32)> {
    let meats = eddie_meat_obstacles_for_pos(origin);
    if meats.is_empty() {
        return None;
    }
    let mut best: Option<(usize, f32)> = None;
    for (idx, &m) in meats.iter().enumerate() {
        let hb = crate::combat::hitboxes::CombatHitbox::new_y_range(
            m,
            NIK_MEAT_RADIUS_MM,
            -NIK_MEAT_HEIGHT_MM,
            0.0,
        );
        if let Some(d) = hb.intersects_ray(origin, dir, min_range, max_range) {
            if best.is_none_or(|(_, b)| d < b) {
                best = Some((idx, d));
            }
        }
    }
    best
}

/// Returns the closest hit distance along ray `(origin, dir)` in `[min_range, max_range]` against
/// the 11 `ps193` `enNIK` hanging meat cylinders (`radius = 200 mm`, `y in [-2000, 0]`).
pub fn ray_nearest_eddie_meat_hit(
    origin: Vec3,
    dir: Vec3,
    min_range: f32,
    max_range: f32,
) -> Option<f32> {
    ray_nearest_eddie_meat_hit_indexed(origin, dir, min_range, max_range).map(|(_, d)| d)
}

/// Checks segment `from -> to` in XZ against all 11 `ps193` `enNIK` hanging meat cylinders
/// inflated by `body_radius_mm` (`r_eff = NIK_MEAT_RADIUS_MM + body_radius_mm`, e.g. `400.0 mm`
/// for Eddie's `200.0 mm` body). Returns `-1.0` when clear or hit distance `>= 0.0` matching
/// `check_path_ray_with_source` (`enSetPath` `SLUS_202.28` `0x00144ae0`).
///
/// If `from` is already inside `r_eff` of a column, blocks only when moving deeper inward
/// (`dot(from - center, dir) < 0.0`) so Eddie can always steer out of grazing contact.
pub fn ray_nearest_eddie_meat_hit_inflated(from: Vec3, to: Vec3, body_radius_mm: f32) -> f32 {
    let meats = eddie_meat_obstacles_for_pos(from);
    if meats.is_empty() {
        return -1.0;
    }
    let dx = to.x - from.x;
    let dz = to.z - from.z;
    let seg_len_sq = dx * dx + dz * dz;
    if seg_len_sq < 1e-6 {
        return -1.0;
    }
    let seg_len = seg_len_sq.sqrt();
    let r_eff = NIK_MEAT_RADIUS_MM + body_radius_mm.max(0.0);
    let r_sq = r_eff * r_eff;
    let mut best_dist: f32 = -1.0;

    for &m in meats {
        let fx = from.x - m.x;
        let fz = from.z - m.z;
        let c = fx * fx + fz * fz - r_sq;
        let b = fx * dx + fz * dz;
        if c <= 0.0 {
            if b < 0.0 && (best_dist < 0.0 || 0.0 < best_dist) {
                best_dist = 0.0;
            }
            continue;
        }
        let disc = b * b - seg_len_sq * c;
        if disc < 0.0 {
            continue;
        }
        let t = (-b - disc.sqrt()) / seg_len_sq;
        if (0.0..=1.0).contains(&t) {
            let d = t * seg_len;
            if best_dist < 0.0 || d < best_dist {
                best_dist = d;
            }
        }
    }
    best_dist
}

/// Hanging meat slab pendulum physics (`enNIKCtrlMain` `SLUS 0x0014ddd0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HangingMeatPendulum {
    pub rest_pos: Vec3,
    pub disp_xz: (f32, f32),
    pub vel_xz: (f32, f32),
    pub pitch: f32,
    pub roll: f32,
}

impl HangingMeatPendulum {
    pub fn new(rest_pos: Vec3) -> Self {
        Self {
            rest_pos,
            disp_xz: (0.0, 0.0),
            vel_xz: (0.0, 0.0),
            pitch: 0.0,
            roll: 0.0,
        }
    }

    /// Injects a hitback impulse along `dir_xz` (`enNIKCtrlMain` `SLUS_202.28` `0x0014ddd0`,
    /// `Enemy/en_edb.c:2376-2395`: `vel_xz += normalize(hit_dir_xz) * sp`).
    pub fn apply_impulse(&mut self, dir_xz: [f32; 2], impulse: f32) {
        let len = dir_xz[0].hypot(dir_xz[1]);
        if len > 1e-4 && impulse.is_finite() {
            self.vel_xz.0 += (dir_xz[0] / len) * impulse;
            self.vel_xz.1 += (dir_xz[1] / len) * impulse;
        }
    }

    /// Computes carcass-local `(pitch_x, roll_z)` Euler swing angles in radians by rotating
    /// `disp_xz` into the carcass's `-base_yaw` frame (`shRotVectorY(-rot_y)` +
    /// `shAtan2(2000.0, local_z)` / `shAtan2(2000.0, -local_x)`, `enNIKCtrlMain` `0x0014ddd0:2414-2422`).
    #[must_use]
    pub fn local_pitch_roll(&self, base_yaw: f32) -> (f32, f32) {
        let (sin_y, cos_y) = (-base_yaw).sin_cos();
        let local_x = self.disp_xz.0 * cos_y + self.disp_xz.1 * sin_y;
        let local_z = -self.disp_xz.0 * sin_y + self.disp_xz.1 * cos_y;
        let pitch_x = local_z.atan2(NIK_MEAT_HEIGHT_MM);
        let roll_z = (-local_x).atan2(NIK_MEAT_HEIGHT_MM);
        (pitch_x, roll_z)
    }

    /// Update spring-damper pendulum (`enNIKCtrlMain` `SLUS_202.28` `0x0014ddd0`,
    /// `Enemy/en_edb.c:2398-2422`: `vel -= disp * dt * 2.0`, `vel *= 1.0 - dt * 3.0`,
    /// `disp += vel * (dt * 30.0)` matching 30 Hz PS2 `disp += vel` framerate-independently).
    pub fn update(&mut self, dt: f32) {
        let damp = (1.0 - dt * 3.0).max(0.0);
        self.vel_xz.0 = (self.vel_xz.0 - self.disp_xz.0 * dt * 2.0) * damp;
        self.vel_xz.1 = (self.vel_xz.1 - self.disp_xz.1 * dt * 2.0) * damp;
        let step = dt * PS2_ENEMY_TICK_HZ;
        self.disp_xz.0 += self.vel_xz.0 * step;
        self.disp_xz.1 += self.vel_xz.1 * step;
        self.roll = (-self.disp_xz.0).atan2(NIK_MEAT_HEIGHT_MM);
        self.pitch = self.disp_xz.1.atan2(NIK_MEAT_HEIGHT_MM);
    }
}
