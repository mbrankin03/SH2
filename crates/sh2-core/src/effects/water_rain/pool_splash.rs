//! Flooded-corridor water ripples (`Effect2/hh_class_water_pool_00.c`), 10-droplet radial splashes
//! (`Effect2/hh_class_water_splash_phenomenon_00.c` -> `Effect2/hh_class_water_20.c`), and
//! retail room-gated footstep dispatch (`Effect2/hh_class_plural_phenomenon_01.c`).
//!
//! Verified 1:1 against `SLUS_202.28` (`0x00266400..0x00266b20`, `0x00268ad0..0x00268b80`,
//! `0x00282ec0..0x00283660`, `0x00286ea0`) and retail PC `sh2pc.exe` (`0x004c7c10`,
//! `0x004d0a60..0x004d0e20` class `0x2c`, `0x004d5de0..0x004d6965` class `0x13` `Water_20`,
//! `0x004e8db0..0x004e9170` class `0x12`, `0x004ebd74..0x004ec120`; class table base `0x00890bb0`).

use glam::Vec3;
use std::f32::consts::PI;

use super::super::FxRng;

/// `hh_class_water_pool_00.c` `_motion_info` (`SLUS_202.28` `0x00379e70`):
/// `(duration_s, scale_weight, rgba_weight)`.
pub const WATER_POOL_MOTION_INFO: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [0.4, 0.5, 0.3],
    [0.8, 0.5, 0.5],
    [1.2, 0.5, 0.2],
];

/// `_scale_end_list` (`SLUS_202.28` `0x00379e30`) in PS2 mm for 3 ripple size variants.
pub const WATER_POOL_SCALE_END: [[f32; 3]; 3] = [
    [200.0, 1.0, 200.0],
    [250.0, 1.0, 250.0],
    [275.0, 1.0, 275.0],
];

/// `_rgba_start_list` (`SLUS_202.28` `0x00379de0`) & `_rgba_end_list` (`0x00379df0`).
pub const WATER_POOL_RGBA_START: [f32; 4] = [255.0, 255.0, 255.0, 255.0];
pub const WATER_POOL_RGBA_END: [f32; 4] = [188.0, 188.0, 218.0, 50.0];

/// 4x4 UV grid (`0.25` step, `0.24804688` max) from `_square_stq_list` (`SLUS_202.28` `0x00379da0`)
/// for `water00..40.tbn2`.
pub const WATER_POOL_UV_GRID: [[f32; 4]; 16] = {
    let mut out = [[0.0f32; 4]; 16];
    let mut i = 0;
    while i < 16 {
        let col = (i % 4) as f32;
        let row = (i / 4) as f32;
        out[i] = [
            col * 0.25,
            row * 0.25,
            col * 0.25 + 0.24804688,
            row * 0.25 + 0.24804688,
        ];
        i += 1;
    }
    out
};

/// `HH_Class_Water_20` velocity multiplier (`SLUS_202.28` `Object_Initialize` `0x00266400`;
/// retail PC `sh2pc.exe` class `0x13` `0x004d5fb4..0x004d5fdc` -> `0x006bc1a0` = `0.5494505167`).
pub const WATER_20_VEL_SCALE: f32 = 0.549_450_5;

/// `HH_Class_Water_20` parabolic gravity coefficient `0.5 * g` in PS2 Y-down mm/s²
/// (`SLUS_202.28` `Object_Initialize` `0x00266400`: `0x457c6761` = `4038.461181640625`;
/// retail PC `sh2pc.exe` class `0x13` `0x004d5fcf`: `mov dword ptr [esi+0x20], 0x457c6761`).
/// Effective acceleration is `2 * 4038.4612 = 8076.9224` mm/s², giving a `58.40 mm` peak at
/// `t = 0.1203 s` and floor-kill at `t = 0.2405 s` for `[0.0, -2500.0, 0.0]` mm/s impact.
pub const WATER_20_GRAVITY_HALF_MM_S2: f32 = f32::from_bits(0x457c_6761);

/// Maximum lifetime cap in seconds alongside the `pos.y > floor_y` floor-kill (`0x00266b20` /
/// `0x004d6911`).
///
/// Prototype vs. retail PC drift:
/// - `SLUS_202.28` `_motion_info` (`0x00370340`) spanned `0.05 + 0.40 = 0.45 s`.
/// - Retail PC `sh2pc.exe` class `0x13` (`0x004d6090` / `0x004d68b0`) has no stage-3 timer kill;
///   its 3 segments span `0.05 + 0.05 + 0.10 = 0.20 s` and then hold `(scale_t = 1.0, alpha_t = 0.9)`
///   until `alpha <= 0.0` (`0x004d68f7`) or `pos.y >= floor_y` (`0x004d6911`, `~0.2405 s` for
///   [`WATER_FOOTSTEP_SPLASH_VEL_MM_S`]). Keeping `0.45 s` as a safety ceiling preserves that tail.
pub const WATER_20_MAX_LIFE_SEC: f32 = 0.45;

/// Number of `HH_Class_Water_20` droplets spawned per footstep splash.
///
/// Prototype vs. retail PC drift:
/// - `SLUS_202.28` `0x00268b80` spawned `6`.
/// - Retail PC `sh2pc.exe` class `0x12` (`0x004e8df9`: `mov [esp+0x18], 0x0a`) spawns `10`
///   instances of class `0x13` (`0x004e911c`).
pub const WATER_SPLASH_DROPLET_COUNT: usize = 10;

/// Angular spin speed for `HH_Class_Water_20` droplets in rad/s
/// (`sh2pc.exe` class `0x13` `0x004d60f4`/`0x004d60fc`: `ds:0x6bc1dc = 0x3cfa35dd` =
/// `0.030543262` rad per 60 Hz tick = `1.75°/tick`, added when `spin_rad >= 0.0` and subtracted
/// when `spin_rad < 0.0`).
pub const WATER_20_SPIN_RAD_PER_SEC: f32 = f32::from_bits(0x3cfa_35dd) * 60.0;

/// Initial impact velocity `[x, y, z]` in PS2 mm/s passed to `HH_Class_Water_Splash_Phenomenon_00`
/// (`0x12`) by `HH_Class_Plural_Phenomenon_01` (`SLUS_202.28` `0x00286ea0` -> `0x0037b430`;
/// retail PC `sh2pc.exe` `0x004ebd37` -> `0x0089e7d4..0x0089e7e0`).
pub const WATER_FOOTSTEP_SPLASH_VEL_MM_S: [f32; 3] = [0.0, -2500.0, 0.0];

/// Number of `HH_Class_Water_Pool_00` ripples posted per footstep in rooms `0x25`, `0x26`, `0x62`
/// (`SLUS_202.28` `0x00286ea0` lines 106-116; retail PC `sh2pc.exe` `0x004ebe20..0x004ebe3d`).
pub const WATER_POOL_FOOTSTEP_COUNT: usize = 4;

/// Single expanding concentric water ripple (`hh_class_water_pool_00.c` `0x00282ec0`).
#[derive(Debug, Clone, Copy)]
pub struct WaterPoolRipple {
    pub pos: Vec3,
    pub quadrant: u8,
    pub size_variant: u8,
    pub stage: u8,
    pub age: f32,
    pub yaw_rad: f32,
    pub scale_mm: [f32; 3],
    pub rgba: [f32; 4],
    pub active: bool,
}

impl WaterPoolRipple {
    /// Spawns a new ripple (`Object_Initialize` `0x00282ec0`).
    #[must_use]
    pub fn new(pos: Vec3, rng: &mut FxRng) -> Self {
        let quadrant = (rng.next_u32() & 0xf) as u8;
        let size_variant = (rng.next_u32() % 3) as u8;
        let yaw_rad = ((rng.next_u32() % 360) as f32 * 0.017_453_292) - PI;
        Self {
            pos,
            quadrant,
            size_variant,
            stage: 0,
            age: 0.0,
            yaw_rad,
            scale_mm: [0.0, 0.0, 0.0],
            rgba: WATER_POOL_RGBA_START,
            active: true,
        }
    }

    /// Evaluates `Object_Motion_00` (`0x00283020`).
    pub fn step(&mut self, dt: f32) {
        if !self.active {
            return;
        }
        let clamped_stage = (self.stage as usize).min(2);
        let mut t_accum = 0.0f32;
        let mut s_accum = 0.0f32;
        let mut c_accum = 0.0f32;
        for row in WATER_POOL_MOTION_INFO.iter().take(clamped_stage + 1) {
            t_accum += row[0];
            s_accum += row[1];
            c_accum += row[2];
        }
        let next = WATER_POOL_MOTION_INFO[clamped_stage + 1];
        let t_end = t_accum + next[0];
        if self.age > t_end {
            self.stage += 1;
            if self.stage > 2 {
                self.active = false;
                return;
            }
        }
        let frac = ((self.age - t_accum) / (t_end - t_accum).max(1e-4)).clamp(0.0, 1.0);
        let s_t = (s_accum + frac * next[1]).clamp(0.0, 1.0);
        let c_t = (c_accum + frac * next[2]).clamp(0.0, 1.0);
        let end_scale = WATER_POOL_SCALE_END[self.size_variant as usize % 3];
        for i in 0..3 {
            self.scale_mm[i] = end_scale[i] * s_t;
        }
        for i in 0..4 {
            self.rgba[i] = WATER_POOL_RGBA_START[i]
                + (WATER_POOL_RGBA_END[i] - WATER_POOL_RGBA_START[i]) * c_t;
        }
        self.age += dt;
    }
}

/// Maximum concurrent water pool ripples (`SLUS_202.28` `HH_Effect_Object_MemoryBlock_Allocate`
/// `0x0026a300`, `MemoryPool` table `0x00370910` entry `0x29` `HH_Class_Water_Pool_00` at
/// `0x003710c0`: `max = 400`).
pub const MAX_WATER_POOL_RIPPLES: usize = 400;

/// Maximum concurrent water splash droplets (`SLUS_202.28` `HH_Effect_Object_MemoryBlock_Allocate`
/// `0x0026a300`, `MemoryPool` table `0x00370910` entry `0x13` `HH_Class_Water_20` at
/// `0x00370ca0`: `max = 160`, posted by `HH_Class_Water_Splash_Phenomenon_00` `0x00268b80`).
pub const MAX_WATER_SPLASH_DROPLETS: usize = 160;

/// Manages active footstep/rain water pool ripples (`hh_class_water_pool_00.c`).
#[derive(Debug, Clone, Default)]
pub struct WaterPoolSystem {
    pub ripples: Vec<WaterPoolRipple>,
}

impl WaterPoolSystem {
    pub fn spawn_ripple(&mut self, pos: Vec3, rng: &mut FxRng) {
        if self.ripples.len() >= MAX_WATER_POOL_RIPPLES {
            let excess = self.ripples.len() + 1 - MAX_WATER_POOL_RIPPLES;
            self.ripples.drain(0..excess);
        }
        self.ripples.push(WaterPoolRipple::new(pos, rng));
    }

    pub fn step(&mut self, dt: f32) {
        for r in &mut self.ripples {
            r.step(dt);
        }
        self.ripples.retain(|r| r.active);
    }
}

/// Droplet from `hh_class_water_splash_phenomenon_00.c` (`sh2pc.exe` class `0x12` `0x004e8db0`)
/// -> `hh_class_water_20.c` (`sh2pc.exe` class `0x13` `0x004d5de0..0x004d6965`, `SLUS_202.28`
/// `0x00266400..0x00266b20`).
#[derive(Debug, Clone, Copy)]
pub struct WaterSplashDroplet {
    /// Initial world-space spawn position in PS2 mm (Y-down).
    pub spawn_pos: Vec3,
    /// Current world-space position in PS2 mm evaluated by `ParabolaMotion_Calculator`
    /// (`0x00266490` / `0x004d6030`).
    pub pos: Vec3,
    /// Scaled initial velocity in PS2 mm/s (`impact_vel * 0.5494505`, `0x00266400` / `0x004d5fb4`).
    pub vel: Vec3,
    /// Floor cutoff Y in PS2 mm (Y-down): killed when `pos.y > floor_y_mm`.
    ///
    /// Prototype vs. retail PC drift:
    /// - `SLUS_202.28` `HH_Class_Water_20` (`0x00266b20:301`) and retail PC `sh2pc.exe` class `0x13`
    ///   (`0x004d6911..0x004d6922`) compare `offset_y + spawn_y` against `param_2[0x30]`, where
    ///   `0x00286ea0:97` passes `0.0`.
    /// - For ground-level puddles (`y = 0`), `spawn_pos.y` matches identically; on `ap92` (`p_pos.y = -10`,
    ///   `spawn_y = -60`) and upper floors (`y = -2000`), using `spawn_pos.y` prevents an extra `60 mm`
    ///   fall-through below the splash origin (or instant kill on upper floors), keeping the exact
    ///   `0.2405 s` parabola flight duration for `WATER_FOOTSTEP_SPLASH_VEL_MM_S`.
    pub floor_y_mm: f32,
    /// UV crop selector `rand() & 1` (`0x004d5f88..0x004d5f8f`): `0` = full `[0..1]`, `1` = `[0.15..0.85]`.
    pub uv_variant: u8,
    /// Scale table selector `rand() % 3` (`0x004d5f92..0x004d5fa0` indexing `0x00893e7c`/`0x00893e88`).
    pub scale_variant: u8,
    /// Alpha table selector `rand() % 3` (`0x004d5fa3..0x004d5fb1` indexing `0x00893e64`/`0x00893e70`).
    pub alpha_variant: u8,
    /// Billboard Z-roll angle in radians (`0x004d5fdf..0x004d601e`, stepped at `0x004d60db..0x004d6105`).
    pub spin_rad: f32,
    pub age: f32,
    pub life: f32,
}

/// Radial footstep splash (`sh2pc.exe` class `0x12` `0x004e8db0` -> class `0x13` `0x004d68b0`;
/// prototype `SLUS_202.28` `0x00268b80` -> `0x00266b20`).
#[derive(Debug, Clone, Default)]
pub struct WaterSplashSystem {
    pub droplets: Vec<WaterSplashDroplet>,
}

/// Wraps an angle in radians into `[-PI, PI]` matching `sh2pc.exe` `0x004d5d40..0x004d5d92`
/// (called by `HH_Class_Water_20` `Object_Initialize` at `0x004d5ffe` before the `rand() & 1`
/// sign flip at `0x004d6009..0x004d601e`).
///
/// Exact constants: `0x006bc1b8 = +2π` (`f64`), `0x006bc1b0 = -2π` (`f64`),
/// `0x006a7938 = +π` (`f32`), `0x006bc1a8 = -π` (`f32`), `0x00630e14 = 2π` (`f32`).
pub(super) fn wrap_water_20_angle_rad(angle_rad: f32) -> f32 {
    if angle_rad > 0.0 {
        let wrapped = (f64::from(angle_rad) % f64::from(std::f32::consts::TAU)) as f32;
        if wrapped > PI {
            wrapped - std::f32::consts::TAU
        } else {
            wrapped
        }
    } else {
        let wrapped = (f64::from(angle_rad) % (-f64::from(std::f32::consts::TAU))) as f32;
        if wrapped < -PI {
            wrapped + std::f32::consts::TAU
        } else {
            wrapped
        }
    }
}

impl WaterSplashSystem {
    /// Spawns [`WATER_SPLASH_DROPLET_COUNT`] (`10`, `sh2pc.exe` `0x004e8df9`; prototype `6` at
    /// `0x00268b80`) radial droplets scaled by [`WATER_20_VEL_SCALE`] (`0.5494505`, `0x004d5fb4`)
    /// with randomized UV/scale/alpha variants (`0x004d5f88..0x004d5fb1`) and `0x004d5d40`-wrapped
    /// spin (`0x004d5fdf..0x004d601e`).
    pub fn spawn_footstep_splash(&mut self, pos: Vec3, impact_vel: Vec3, rng: &mut FxRng) {
        let speed = impact_vel.length().max(250.0);
        let base_pitch = (impact_vel.y / speed).asin().abs() * 0.5;
        for _ in 0..WATER_SPLASH_DROPLET_COUNT {
            let yaw = ((rng.next_u32() % 360) as f32 * 0.017_453_292) - PI;
            let radial_r = (rng.next_u32() % 30) as f32 + 10.0;
            let pitch = base_pitch + ((rng.next_u32() % 10) as f32 * 0.017_453_292 - 0.087_266_46);
            let dir = Vec3::new(
                yaw.sin() * pitch.cos(),
                -pitch.sin().abs(),
                yaw.cos() * pitch.cos(),
            );
            let uv_variant = (rng.next_u32() & 1) as u8;
            let scale_variant = (rng.next_u32() % 3) as u8;
            let alpha_variant = (rng.next_u32() % 3) as u8;
            let mut spin_rad =
                wrap_water_20_angle_rad((rng.next_u32() % 360) as f32 * 0.017_453_292);
            if (rng.next_u32() & 1) != 0 {
                spin_rad = -spin_rad;
            }
            if self.droplets.len() >= MAX_WATER_SPLASH_DROPLETS {
                let excess = self.droplets.len() + 1 - MAX_WATER_SPLASH_DROPLETS;
                self.droplets.drain(0..excess);
            }
            let spawn_pos = pos + Vec3::new(yaw.sin() * radial_r, 0.0, yaw.cos() * radial_r);
            self.droplets.push(WaterSplashDroplet {
                spawn_pos,
                pos: spawn_pos,
                vel: dir * speed * WATER_20_VEL_SCALE,
                floor_y_mm: spawn_pos.y,
                uv_variant,
                scale_variant,
                alpha_variant,
                spin_rad,
                age: 0.0,
                life: WATER_20_MAX_LIFE_SEC,
            });
        }
    }

    /// Evaluates exact `ParabolaMotion_Calculator` (`SLUS_202.28` `0x00266490` / `sh2pc.exe`
    /// `0x004d6030`) displacement `pos(t) = spawn_pos + vel * t + (0, 4038.4612 * t^2, 0)`,
    /// advances `spin_rad` (`0x004d60db..0x004d6105`), and applies the `floor_y_mm` kill check
    /// (`0x00266b20` / `0x004d6911`).
    pub fn step(&mut self, dt: f32) {
        let spin_step = WATER_20_SPIN_RAD_PER_SEC * dt;
        for d in &mut self.droplets {
            d.age += dt;
            let t = d.age;
            d.pos = Vec3::new(
                d.spawn_pos.x + d.vel.x * t,
                d.spawn_pos.y + d.vel.y * t + WATER_20_GRAVITY_HALF_MM_S2 * t * t,
                d.spawn_pos.z + d.vel.z * t,
            );
            if d.spin_rad < 0.0 {
                d.spin_rad -= spin_step;
            } else {
                d.spin_rad += spin_step;
            }
        }
        self.droplets
            .retain(|d| d.age < d.life && d.pos.y <= d.floor_y_mm);
    }
}

/// Footstep water effect dispatch derived 1:1 from retail PC `sh2pc.exe` `FUN_004c7c10` (`0x004c7c10`)
/// and `HH_Class_Plural_Phenomenon_01` (`0x004ebc90..0x004ec120`; prototype `SLUS_202.28` `0x00286ea0`).
///
/// Prototype vs. retail PC drift:
/// - `0x6a` was added in retail `sh2pc.exe` (`0x004c7c10`, `0x004ebca4`) for water splash (`0x12`)
///   without emitting `4×` `Water_Pool_00` (`0x4ebdaf` checks `room <= 0x26 || room == 0x62`).
/// - `0xbb` was present in `SLUS_202.28` (`0x00286ea0`) and removed in retail `sh2pc.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WaterFootstepDispatch {
    /// Number of `HH_Class_Water_Pool_00` concentric ripple spawns (`0` or `4`).
    pub pool_ripple_count: usize,
    /// Emit `HH_Class_Water_Splash_Phenomenon_00` (`0x12`, 10 radial `Water_20` droplets in
    /// retail PC `sh2pc.exe` `0x004e8df9`; 6 in prototype `SLUS_202.28` `0x00268b80`).
    pub emit_splash: bool,
}

/// Evaluates `HH_Class_Plural_Phenomenon_01` water ripple/splash gating for `room_id`
/// (`sh2pc.exe` `0x004c7c10` + `0x004ebc90..0x004ec120`; `SLUS_202.28` `0x00286ea0`).
///
/// - `0x25 | 0x26` (e.g. Blue Creek Apartments 1F `ap92` = `0x25`, `align_2x2(0x2ac) = 0x28c`,
///   verified live via `sh2-retail-bridge`): `4×` pool ripples, plus `0x12` splash
///   only when standing on `SurfaceMaterial::Water` (`mat == 6`).
/// - `0x6a` (retail PC addition): `0x12` splash only when standing on `SurfaceMaterial::Water`.
/// - `0x62`: `4×` pool ripples + `0x12` splash unconditionally.
/// - `0x63`: `0x12` splash only when standing on `SurfaceMaterial::Water` (no pool ripples).
/// - `0x7a | 0x7c | 0x7e | 0x80 | 0x82 | 0x85 | 0xb6 | 0xb7 | 0xb9`: `0x12` splash.
/// - `0xab`: `0x12` splash unless both foot points are `<= -10.0 mm` (`0x004c7c10:2565`).
/// - `0xb8`: `0x12` splash when `flag(502)` (`DAT_01f7aa1c & 0x400000`, `0x004c7c10:2570`) is set.
/// - `0x21` and all other rooms (including removed prototype room `0xbb`): none.
#[must_use]
pub fn water_footstep_dispatch_for_room(
    room_id: u16,
    floor_mat_is_water: bool,
    foot_y_a_mm: f32,
    foot_y_b_mm: f32,
    room_0xb8_flag_set: bool,
) -> WaterFootstepDispatch {
    match room_id {
        0x25 | 0x26 => WaterFootstepDispatch {
            pool_ripple_count: WATER_POOL_FOOTSTEP_COUNT,
            emit_splash: floor_mat_is_water,
        },
        0x6a => WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: floor_mat_is_water,
        },
        0x62 => WaterFootstepDispatch {
            pool_ripple_count: WATER_POOL_FOOTSTEP_COUNT,
            emit_splash: true,
        },
        0x63 => WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: floor_mat_is_water,
        },
        0x7a | 0x7c | 0x7e | 0x80 | 0x82 | 0x85 | 0xb6 | 0xb7 | 0xb9 => WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: true,
        },
        0xab => WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: !(foot_y_a_mm <= -10.0 && foot_y_b_mm <= -10.0),
        },
        0xb8 => WaterFootstepDispatch {
            pool_ripple_count: 0,
            emit_splash: room_0xb8_flag_set,
        },
        _ => WaterFootstepDispatch::default(),
    }
}
