//! Shattering Glass Systems (`SH2-119` & `SH2-100`).
//!
//! Implements both Team Silent glass-shatter subsystems with 1:1 PS2 parity:
//! 1. [`BrokenGlassBurst`] — `Effect/ef_broken_glass.c` (`SLUS_202.28` `0x0013a8f0..0x0013bc80`,
//!    `sh2pc.exe` `0x004f23f0..0x004f2c20`): 300 irregular window/street-car glass quads with
//!    two-phase apex gravity, `4π` / `8π/3` rad/s tumble, and `CalcLightParam` glint flashes.
//! 2. [`GlassBreakSystem`] — `Effect2/hh_class_glass_break_phenomenon_00.c` (`0x00258090..0x002581f0`)
//!    & `Effect2/hh_class_glass_piece_00.c` (`0x00258a10..0x002592e0`): 50-shard `0.006 s` cone
//!    emitter with dual `±20.0 mm` XY/XZ quad shapes, `2450.0 mm/s²` parabolic motion, elastic
//!    floor bounce (`(1.0, -0.8, 1.0)` × `0.7` damping, `|dpos|² > 625.0`), and
//!    `Specular_Calculator` (`cos_beta_min = 0.996194`) over `data/pic/effect/glas03.tbn2`.

use glam::{Mat3, Vec3};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

use super::FxRng;

// ---------------------------------------------------------------------------
// 1. Effect/ef_broken_glass.c (`SLUS_202.28` `0x0013a8f0..0x0013bc80`)
// ---------------------------------------------------------------------------

/// Number of irregular glass quads in a single `ef_broken_glass.c` burst
/// (`InitEffectVertexBrokenGlass` `0x0013aa40`: `iVar1 < 300`, `0x4b0` = 1200 vertices).
pub const BROKEN_GLASS_PARTICLE_COUNT: usize = 300;

/// Base half-width/half-height in PS2 mm (`0x40a00000` = `5.0`,
/// `InitEffectObjectBrokenGlass` `0x0013a8f0`).
pub const BROKEN_GLASS_BASE_HALF_SIZE_MM: f32 = 5.0;

/// Phase-1 gravity acceleration in PS2 mm/s² (`GetParticleTrans` `0x0013b8b0`: `2450.0`,
/// half-gravity `1225.0`).
pub const BROKEN_GLASS_PHASE1_GRAVITY_MM_S2: f32 = 2450.0;

/// Phase-2 post-apex gravity scale base in PS2 mm/s² (`GetParticleTrans` `0x0013b8b0`:
/// `fall_scale * 0.5 * 4900.0 * dt²`).
pub const BROKEN_GLASS_PHASE2_GRAVITY_MM_S2: f32 = 4900.0;

/// Tumble angular velocity around X (`4π` = `12.566371` rad/s, `ReplaceParticlePos` `0x0013b750`).
pub const BROKEN_GLASS_TUMBLE_X_RAD_S: f32 = 12.566_371;

/// Tumble angular velocity around Y (`8π/3` = `8.377581` rad/s, `ReplaceParticlePos` `0x0013b750`).
pub const BROKEN_GLASS_TUMBLE_Y_RAD_S: f32 = 8.377_581;

/// Base RGBA (`0x62, 0x60, 0x58, 0x70`) for `CalcLightParam` (`0x0013bac0`).
pub const BROKEN_GLASS_BASE_RGBA_U8: [u8; 4] = [0x62, 0x60, 0x58, 0x70];

/// Specular flash angular half-window in radians (`0.2`, `CalcLightParam` `0x0013bac0`).
pub const BROKEN_GLASS_FLASH_WINDOW_RAD: f32 = 0.2;

/// Specular flash RGB delta (`+0x34` = `+52`) and alpha delta (`+8`) per matching axis
/// (`CalcLightParam` `0x0013bac0`).
pub const BROKEN_GLASS_FLASH_RGB_ADD: u8 = 0x34;
/// Specular flash alpha delta (`+8`) per matching axis (`CalcLightParam` `0x0013bac0`).
pub const BROKEN_GLASS_FLASH_ALPHA_ADD: u8 = 8;

/// UV tile step (`0.0625` = `1/16`, `SetBrokenGlassSTValue` `0x0013af40`).
pub const GLASS_UV_STEP: f32 = 0.0625;

/// Degree-to-radian multiplier (`0.017453292`, `InitParticleParam` `0x0013ad60`).
const DEG_TO_RAD: f32 = 0.017_453_292;

/// Single irregular shard in [`BrokenGlassBurst`] (`Effect/ef_broken_glass.c` `0x0013ad60..0x0013bc80`).
#[derive(Debug, Clone, Copy)]
pub struct BrokenGlassParticle {
    /// Initial local spawn offset `(±150, ±150, ±5)` mm (`InitParticleParam` `0x0013ad60`).
    pub local_offset: Vec3,
    /// Current ballistic displacement from `local_offset` in PS2 mm (`GetParticleTrans` `0x0013b8b0`).
    pub trans: Vec3,
    /// Initial velocity `(±440, -(rand*2880+120), rand*500+45)` mm/s (`0x0013ad60`).
    pub vel: Vec3,
    /// Current Euler tumble angles `(rx, ry, rz)` in radians (`ReplaceParticlePos` `0x0013b750`).
    pub rot_rad: Vec3,
    /// Four irregular local XY corner positions in PS2 mm (`SetGlassVertex` `0x0013bc80`).
    pub local_corners: [[f32; 2]; 4],
    /// Sub-atlas UV rect `[u_min, v_min, u_max, v_max]` in `glas03.tbn2` (`SetBrokenGlassSTValue` `0x0013af40`).
    pub uv_rect: [f32; 4],
    /// Recorded apex Y displacement once vertical velocity crosses `0.0` (`+0xa4`, `0x0013b8b0`).
    pub apex_y: f32,
    /// Post-apex gravity multiplier `rand * 0.45 + 0.05` (`+0xa8`, `0x0013b8b0`).
    pub fall_scale: f32,
    /// Elapsed burst time when apex was reached (`+0xac`, `0x0013b8b0`).
    pub apex_time: f32,
    /// Whether the shard has transitioned to phase-2 falling.
    pub past_apex: bool,
    /// World-space center position updated on each step.
    pub world_pos: Vec3,
    /// Evaluated `CalcLightParam` (`0x0013bac0`) RGBA in `0..255`.
    pub rgba_u8: [u8; 4],
}

impl BrokenGlassParticle {
    /// Evaluates `CalcLightParam` (`SLUS_202.28` `0x0013bac0`) for this shard against
    /// the burst's reference direction angle `(dir_angle_x, dir_angle_y)`.
    #[must_use]
    pub fn calc_light_param(&self, dir_angle_x: f32, dir_angle_y: f32) -> [u8; 4] {
        let mut rgb_add: u16 = 0;
        let mut alpha: u16 = u16::from(BROKEN_GLASS_BASE_RGBA_U8[3]);
        if self.rot_rad.x > dir_angle_x - BROKEN_GLASS_FLASH_WINDOW_RAD
            && self.rot_rad.x < dir_angle_x + BROKEN_GLASS_FLASH_WINDOW_RAD
        {
            rgb_add += u16::from(BROKEN_GLASS_FLASH_RGB_ADD);
            alpha += u16::from(BROKEN_GLASS_FLASH_ALPHA_ADD);
        }
        if self.rot_rad.y > dir_angle_y - BROKEN_GLASS_FLASH_WINDOW_RAD
            && self.rot_rad.y < dir_angle_y + BROKEN_GLASS_FLASH_WINDOW_RAD
        {
            rgb_add += u16::from(BROKEN_GLASS_FLASH_RGB_ADD);
            alpha += u16::from(BROKEN_GLASS_FLASH_ALPHA_ADD);
        }
        [
            (u16::from(BROKEN_GLASS_BASE_RGBA_U8[0]) + rgb_add).min(255) as u8,
            (u16::from(BROKEN_GLASS_BASE_RGBA_U8[1]) + rgb_add).min(255) as u8,
            (u16::from(BROKEN_GLASS_BASE_RGBA_U8[2]) + rgb_add).min(255) as u8,
            alpha.min(255) as u8,
        ]
    }
}

/// Full 300-shard shattering window/street-car glass burst
/// (`Effect/ef_broken_glass.c` `0x0013a8f0..0x0013bc80` / `sh2pc` `0x004f23f0..0x004f2c20`).
#[derive(Debug, Clone)]
pub struct BrokenGlassBurst {
    /// World-space burst origin in PS2 mm (Y-down).
    pub origin: Vec3,
    /// Burst orientation Euler angles `(pitch_x, yaw_y, roll_z)` derived from shatter direction
    /// (`GetAngleFromVec` `0x0013bc60`).
    pub dir_angle: Vec3,
    /// Total elapsed time `_total_time` in seconds (`DrawBrokenGlass` `0x0013b470`).
    pub total_time: f32,
    /// All 300 irregular shards (`InitEffectVertexBrokenGlass` `0x0013aa40`).
    pub particles: Vec<BrokenGlassParticle>,
    /// True once all shards have fallen past `floor_y_mm` (`IsBrokenGlassEffectFinished` `0x0013bbc0`).
    pub finished: bool,
}

impl BrokenGlassBurst {
    /// Spawns a 300-shard burst at `origin` directed along `direction`
    /// (`InitEffectObjectBrokenGlass` `0x0013a8f0`, `InitEffectVertexBrokenGlass` `0x0013aa40`,
    /// `InitParticleParam` `0x0013ad60`, `SetBrokenGlassSTValue` `0x0013af40`,
    /// `SetGlassVertex` `0x0013bc80`).
    #[must_use]
    pub fn spawn(origin: Vec3, direction: Vec3, rng: &mut FxRng) -> Self {
        let dir = direction.normalize_or_zero();
        let yaw_y = dir.x.atan2(dir.z);
        let horiz = (dir.x * dir.x + dir.z * dir.z).sqrt();
        let pitch_x = (-dir.y).atan2(horiz);
        let dir_angle = Vec3::new(pitch_x, yaw_y, 0.0);
        let dir_mat = Mat3::from_rotation_y(dir_angle.y) * Mat3::from_rotation_x(dir_angle.x);

        let mut particles = Vec::with_capacity(BROKEN_GLASS_PARTICLE_COUNT);
        for _ in 0..BROKEN_GLASS_PARTICLE_COUNT {
            // `InitEffectVertexBrokenGlass` (`0x0013aa40` line 118): base 5.0 * (rand*2.5 + 0.5)
            let half_w = BROKEN_GLASS_BASE_HALF_SIZE_MM * (rng.next_f32() * 2.5 + 0.5);
            let half_h = BROKEN_GLASS_BASE_HALF_SIZE_MM * (rng.next_f32() * 2.5 + 0.5);
            // `SetGlassVertex` (`0x0013bc80`): 4 irregular corners scaled by (rand*2.0 + 0.5)
            let local_corners = [
                [
                    -half_w * (rng.next_f32() * 2.0 + 0.5),
                    -half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
                [
                    half_w * (rng.next_f32() * 2.0 + 0.5),
                    -half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
                [
                    -half_w * (rng.next_f32() * 2.0 + 0.5),
                    half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
                [
                    half_w * (rng.next_f32() * 2.0 + 0.5),
                    half_h * (rng.next_f32() * 2.0 + 0.5),
                ],
            ];
            // `InitParticleParam` (`0x0013ad60`)
            let rot_rad = Vec3::new(
                rng.sway(-180.0, 180.0) * DEG_TO_RAD,
                rng.sway(-180.0, 180.0) * DEG_TO_RAD,
                rng.sway(-180.0, 180.0) * DEG_TO_RAD,
            );
            let local_offset = Vec3::new(
                rng.sway(-150.0, 150.0),
                rng.sway(-150.0, 150.0),
                rng.sway(-5.0, 5.0),
            );
            let vel = Vec3::new(
                rng.sway(-440.0, 440.0),
                -(rng.next_f32() * 2880.0 + 120.0),
                rng.next_f32() * 500.0 + 45.0,
            );
            // `SetBrokenGlassSTValue` (`0x0013af40`): 3x3 UV grid with 0.0625 step
            let tile = (rng.next_u32() % 9) as usize;
            let col = (tile % 3) as f32;
            let row = (tile / 3) as f32;
            let uv_rect = [
                col * GLASS_UV_STEP,
                row * GLASS_UV_STEP,
                (col + 1.0) * GLASS_UV_STEP,
                (row + 1.0) * GLASS_UV_STEP,
            ];

            let world_pos = origin + dir_mat * local_offset;
            let mut p = BrokenGlassParticle {
                local_offset,
                trans: Vec3::ZERO,
                vel,
                rot_rad,
                local_corners,
                uv_rect,
                apex_y: 0.0,
                fall_scale: 0.0,
                apex_time: 0.0,
                past_apex: false,
                world_pos,
                rgba_u8: BROKEN_GLASS_BASE_RGBA_U8,
            };
            p.rgba_u8 = p.calc_light_param(dir_angle.x, dir_angle.y);
            particles.push(p);
        }

        Self {
            origin,
            dir_angle,
            total_time: 0.0,
            particles,
            finished: false,
        }
    }

    /// Advances all 300 shards by `dt` seconds (`DrawBrokenGlass` `0x0013b470`,
    /// `GetParticleTrans` `0x0013b8b0`, `ReplaceParticlePos` `0x0013b750`,
    /// `CalcLightParam` `0x0013bac0`, `IsBrokenGlassEffectFinished` `0x0013bbc0`).
    pub fn step(&mut self, dt: f32, floor_y_mm: f32, rng: &mut FxRng) {
        if self.finished || dt <= 0.0 {
            return;
        }
        self.total_time += dt;
        let t = self.total_time;
        let dir_mat =
            Mat3::from_rotation_y(self.dir_angle.y) * Mat3::from_rotation_x(self.dir_angle.x);

        let mut all_below_floor = true;
        for p in &mut self.particles {
            // `GetParticleTrans` (`0x0013b8b0`)
            p.trans.x = p.vel.x * t;
            p.trans.z = p.vel.z * t;
            if !p.past_apex {
                p.trans.y = (BROKEN_GLASS_PHASE1_GRAVITY_MM_S2 * 0.5) * t * t + p.vel.y * t;
                if p.vel.y + t * BROKEN_GLASS_PHASE1_GRAVITY_MM_S2 >= 0.0 {
                    p.apex_y = p.trans.y;
                    p.fall_scale = rng.next_f32() * 0.45 + 0.05;
                    p.apex_time = t;
                    p.past_apex = true;
                }
            } else {
                let dt_apex = t - p.apex_time;
                p.trans.y = p.apex_y
                    + p.fall_scale * 0.5 * BROKEN_GLASS_PHASE2_GRAVITY_MM_S2 * dt_apex * dt_apex;
            }

            // `ReplaceParticlePos` (`0x0013b750`)
            p.rot_rad.x += dt * BROKEN_GLASS_TUMBLE_X_RAD_S;
            if p.rot_rad.x > PI {
                p.rot_rad.x -= TAU;
            }
            p.rot_rad.y += dt * BROKEN_GLASS_TUMBLE_Y_RAD_S;
            if p.rot_rad.y > PI {
                p.rot_rad.y -= TAU;
            }

            // `ConvertLocalToWorld` (`0x0013b130`): horizontal XZ rotated by burst direction,
            // vertical displacement applied in world Y.
            let local_xz = Vec3::new(
                p.local_offset.x + p.trans.x,
                p.local_offset.y,
                p.local_offset.z + p.trans.z,
            );
            p.world_pos = self.origin + dir_mat * local_xz + Vec3::new(0.0, p.trans.y, 0.0);
            p.rgba_u8 = p.calc_light_param(self.dir_angle.x, self.dir_angle.y);

            if p.world_pos.y < floor_y_mm {
                all_below_floor = false;
            }
        }
        self.finished = all_below_floor;
    }
}

// ---------------------------------------------------------------------------
// 2. Effect2/hh_class_glass_break_phenomenon_00.c & hh_class_glass_piece_00.c
//    (`SLUS_202.28` `0x00258090..0x002592e0`)
// ---------------------------------------------------------------------------

/// Gravity for shattering glass shards (`0x45192000` = `2450.0` mm/s²,
/// `hh_class_glass_piece_00.c` `Object_Initialize` `0x00258a10`).
pub const GLASS_GRAVITY_MM_S2: f32 = 2450.0;

/// Specular cosine threshold (`cos_beta_min$102` @ `0x0036ed00`, `Specular_Calculator` `0x00259060`).
pub const GLASS_SPECULAR_COS_MIN: f32 = 0.996_194;

/// Max shards per `hh_class_glass_break_phenomenon_00.c` burst (`0x32` = 50, `0x002581f0`).
pub const GLASS_MAX_SHARDS_PER_BURST: usize = 50;

/// Spawn interval between shards in seconds (`0.006`, `HH_Class_Glass_Break_Phenomenon_00` `0x002581f0`).
pub const GLASS_SPAWN_INTERVAL_S: f32 = 0.006;

/// Total burst emission duration in seconds (`0.3`, `HH_Class_Glass_Break_Phenomenon_00` `0x002581f0`).
pub const GLASS_BURST_DURATION_S: f32 = 0.3;

/// Velocity cone spread half-angle (`0x3ec90fdb` = `π/4`, `Object_Initialize` `0x00258090`).
pub const GLASS_CONE_HALF_ANGLE_RAD: f32 = FRAC_PI_4;

/// Half-size of both `hh_class_glass_piece_00.c` quad shapes in PS2 mm
/// (`_square_00_vertex` `0x0036e950` & `_square_01_vertex` `0x0036e990`).
pub const GLASS_PIECE_HALF_SIZE_MM: f32 = 20.0;

/// Elastic floor bounce reflection vector (`_elastic_vec` `0x0036e930`, `HH_Class_GlassPiece_00` `0x002592e0`).
pub const GLASS_BOUNCE_ELASTIC: [f32; 3] = [1.0, -0.8, 1.0];

/// Floor bounce velocity damping vector (`_friction_vec` `0x0036e940`, `HH_Class_GlassPiece_00` `0x002592e0`).
pub const GLASS_BOUNCE_FRICTION: [f32; 3] = [0.7, 0.7, 0.7];

/// Squared per-30Hz-step displacement threshold (`625.0` mm², `25.0` mm/step) above which a shard
/// bounces instead of settling (`HH_Class_GlassPiece_00` `0x002592e0` line 310).
pub const GLASS_SETTLE_DPOS_SQ_MM2: f32 = 625.0;

/// Base RGBA (`Base_Rgba$58` @ `0x0036ecf0`) for `SpecularRGBA_Calculator` (`0x002591b0`).
pub const GLASS_PIECE_BASE_RGBA: [f32; 4] = [0.0, 0.0, 0.0, 128.0];

/// Specular highlight RGBA (`Specular_Rgba$57` @ `0x0036ece0`) for `SpecularRGBA_Calculator` (`0x002591b0`).
pub const GLASS_PIECE_SPECULAR_RGBA: [f32; 4] = [128.0, 128.0, 128.0, 128.0];

/// Exact 9-tile `glas03.tbn2` UV rects from `_stq_list` (`SLUS_202.28` `0x0036ec90`,
/// `_square_stq_00..22` @ `0x0036ea50..0x0036ec50`, `0.0625` step, `0.0605` span).
pub const GLASS_PIECE_STQ_UVS: [[f32; 4]; 9] = [
    [0.0, 0.0, 0.0605, 0.0605],
    [0.0, 0.0625, 0.0605, 0.123],
    [0.0, 0.125, 0.0605, 0.1855],
    [0.0625, 0.0, 0.123, 0.0605],
    [0.0625, 0.0625, 0.123, 0.123],
    [0.0625, 0.125, 0.123, 0.1855],
    [0.125, 0.0, 0.1855, 0.0605],
    [0.125, 0.0625, 0.1855, 0.123],
    [0.125, 0.125, 0.1855, 0.1855],
];

/// Maximum simultaneous glass shards retained in [`GlassBreakSystem::shards`] (`SH2-176`).
///
/// Equals `4 × GLASS_MAX_SHARDS_PER_BURST` (`200`), capping 4 concurrent shatter bursts well within
/// the 600-instance global Effect2 pool at `Effect_Object_Initialize` (`0x0026a130`).
pub const MAX_GLASS_SHARDS: usize = 200;

/// Maximum simultaneous active burst emitters retained in [`GlassBreakSystem::bursts`] (`SH2-176`).
pub const MAX_GLASS_BURSTS: usize = 16;

/// Dual quad shape selector from `_vertex_info_list` (`SLUS_202.28` `0x0036ecc0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GlassPieceShape {
    /// `_square_00_vertex` (`0x0036e950`): `±20.0 mm` in XY plane, local normal `(0, 0, 1)`.
    Xy = 0,
    /// `_square_01_vertex` (`0x0036e990`): `±20.0 mm` in XZ plane, local normal `(0, -1, 0)`.
    Xz = 1,
}

impl GlassPieceShape {
    /// Returns the local surface normal (`_square_00_normal` `0x0036e9d0` /
    /// `_square_01_normal` `0x0036ea10`).
    #[must_use]
    pub const fn local_normal(self) -> Vec3 {
        match self {
            Self::Xy => Vec3::new(0.0, 0.0, 1.0),
            Self::Xz => Vec3::new(0.0, -1.0, 0.0),
        }
    }
}

/// Evaluates `Specular_Calculator` (`SLUS_202.28` `0x00259060`, `cos_beta_min = 0.996194`).
#[must_use]
pub fn eval_glass_piece_specular(light_dir: Vec3, view_dir: Vec3, world_normal: Vec3) -> f32 {
    let l = light_dir.normalize_or_zero();
    let v = view_dir.normalize_or_zero();
    let n = world_normal.normalize_or_zero();
    let ndl = l.dot(n).abs();
    let refl = (n * (ndl * 2.0) - l).normalize_or_zero();
    let vdr = refl.dot(v).abs();
    if vdr < GLASS_SPECULAR_COS_MIN {
        0.0
    } else {
        1.0 - (1.0 - vdr) / (1.0 - GLASS_SPECULAR_COS_MIN)
    }
}

/// Evaluates `SpecularRGBA_Calculator` (`SLUS_202.28` `0x002591b0`), returning PS2 RGBA in `0..255`.
///
/// Combines `Base_Rgba = (0, 0, 0, 128)` (`0x0036ecf0`) with
/// `Specular_Rgba = (128, 128, 128, 128)` (`0x0036ece0`) scaled by [`eval_glass_piece_specular`].
#[must_use]
pub fn eval_glass_piece_rgba(light_dir: Vec3, view_dir: Vec3, world_normal: Vec3) -> [f32; 4] {
    let spec = eval_glass_piece_specular(light_dir, view_dir, world_normal);
    [
        GLASS_PIECE_BASE_RGBA[0] + GLASS_PIECE_SPECULAR_RGBA[0] * spec,
        GLASS_PIECE_BASE_RGBA[1] + GLASS_PIECE_SPECULAR_RGBA[1] * spec,
        GLASS_PIECE_BASE_RGBA[2] + GLASS_PIECE_SPECULAR_RGBA[2] * spec,
        GLASS_PIECE_BASE_RGBA[3] + GLASS_PIECE_SPECULAR_RGBA[3] * spec,
    ]
}

/// Single tumbling & bouncing glass shard (`hh_class_glass_piece_00.c` `0x00258a10..0x002592e0`).
#[derive(Debug, Clone, Copy)]
pub struct GlassShard {
    /// Current parabolic arc origin in PS2 mm (updated on each floor bounce).
    pub origin: Vec3,
    /// Current world-space position in PS2 mm.
    pub pos: Vec3,
    /// Parabolic velocity `(vx, vy, vz)` in PS2 mm/s.
    pub vel: Vec3,
    /// Angular spin velocity around X in rad/s (`((rand % 360) * π/180 - π) * 15.0`).
    pub spin_x: f32,
    /// Angular spin velocity around Y in rad/s.
    pub spin_y: f32,
    /// Time elapsed along the current parabolic bounce arc (`param_1[7]`).
    pub age: f32,
    /// Accumulated spin time across prior bounces (`param_2 + 0x30`).
    pub total_spin_time: f32,
    /// Quad plane orientation (`_vertex_info_list` `0x0036ecc0`).
    pub shape: GlassPieceShape,
    /// Sub-atlas UV rect `[u_min, v_min, u_max, v_max]` from `_stq_list` (`0x0036ec90`).
    pub uv_rect: [f32; 4],
    /// True once `|dpos|² <= 625.0` at floor impact (`state = 2` in `0x002592e0`).
    pub settled: bool,
}

impl GlassShard {
    /// Returns the world-space normal of this shard at its current tumble angle
    /// (`Object_Draw` `0x00258be0`: `RotY(ry) * RotX(rx) * local_normal`).
    #[must_use]
    pub fn world_normal(&self) -> Vec3 {
        let t = self.age + self.total_spin_time;
        let rx = wrap_pi(self.spin_x * t);
        let ry = wrap_pi(self.spin_y * t);
        (Mat3::from_rotation_y(ry) * Mat3::from_rotation_x(rx) * self.shape.local_normal())
            .normalize_or_zero()
    }

    /// Evaluates the parabolic offset `(vx*t, vy*t + 2450*t², vz*t)`
    /// (`ParabolaMotion_Calculator` `0x00258b60`).
    #[must_use]
    pub fn eval_parabola(&self, t: f32) -> Vec3 {
        Vec3::new(
            self.vel.x * t,
            self.vel.y * t + GLASS_GRAVITY_MM_S2 * t * t,
            self.vel.z * t,
        )
    }
}

/// Burst emitter (`hh_class_glass_break_phenomenon_00.c` `0x00258090..0x002581f0`).
#[derive(Debug, Clone)]
pub struct GlassBreakPhenomenon {
    /// World-space shatter origin in PS2 mm.
    pub origin: Vec3,
    /// Base ejection velocity in PS2 mm/s.
    pub base_vel: Vec3,
    /// Elapsed emitter lifetime in seconds (terminates after `0.3 s`).
    pub elapsed: f32,
    /// Next shard spawn timestamp in seconds (advances by `0.006 s`).
    pub next_spawn: f32,
    /// Number of shards spawned so far (capped at `50`).
    pub spawned: usize,
    /// Pitch spread computed in `Object_Initialize` (`0x00258090`).
    pub pitch_spread_rad: f32,
}

/// Glass shatter simulation managing both `hh_class_glass_piece_00.c` bounce shards and
/// `ef_broken_glass.c` 300-shard window bursts.
#[derive(Debug, Clone, Default)]
pub struct GlassBreakSystem {
    /// Active `hh_class_glass_break_phenomenon_00.c` cone emitters.
    pub bursts: Vec<GlassBreakPhenomenon>,
    /// Active `hh_class_glass_piece_00.c` bouncing shards.
    pub shards: Vec<GlassShard>,
    /// Active `ef_broken_glass.c` 300-shard window bursts.
    pub window_bursts: Vec<BrokenGlassBurst>,
}

impl GlassBreakSystem {
    /// Clears all active burst emitters, bouncing shards, and window bursts on room transition
    /// (`HH_Effect_Object_DesignateClassInstance_Clear` `0x0026a220` / `MemoryPool_AllClear`
    /// `0x00269ff0`, `SH2-176`).
    pub fn clear(&mut self) {
        self.bursts.clear();
        self.shards.clear();
        self.window_bursts.clear();
    }

    /// Triggers an `Effect2/hh_class_glass_break_phenomenon_00.c` (`0x00258090`) glass-shatter
    /// burst at `origin` with initial velocity `base_vel`, evicting the oldest burst emitter if
    /// [`MAX_GLASS_BURSTS`] is reached (`SH2-176`).
    pub fn trigger_break(&mut self, origin: Vec3, base_vel: Vec3) {
        if self.bursts.len() >= MAX_GLASS_BURSTS {
            self.bursts.remove(0);
        }
        let speed = base_vel.length().max(1.0);
        let pitch_spread_rad = ((base_vel.y / speed).clamp(-1.0, 1.0).asin() * 4.0).abs();
        self.bursts.push(GlassBreakPhenomenon {
            origin,
            base_vel,
            elapsed: 0.0,
            next_spawn: 0.0,
            spawned: 0,
            pitch_spread_rad,
        });
    }

    /// Triggers an `Effect/ef_broken_glass.c` (`0x0013a8f0`) 300-shard shattering window /
    /// street-car glass burst at `origin` directed along `direction`.
    pub fn trigger_window_burst(&mut self, origin: Vec3, direction: Vec3, rng: &mut FxRng) {
        if self.window_bursts.len() >= 2 {
            self.window_bursts.remove(0);
        }
        self.window_bursts
            .push(BrokenGlassBurst::spawn(origin, direction, rng));
    }

    /// Advances all active `hh_class_glass_piece_00.c` emitters/shards and `ef_broken_glass.c`
    /// window bursts by `dt` seconds against `floor_y_mm`.
    pub fn step(&mut self, dt: f32, floor_y_mm: f32, rng: &mut FxRng) {
        for b in &mut self.bursts {
            while b.elapsed > b.next_spawn && b.spawned < GLASS_MAX_SHARDS_PER_BURST {
                let tile = (rng.next_u32() % 9) as usize;
                let shape = if (rng.next_u32() & 1) == 0 {
                    GlassPieceShape::Xy
                } else {
                    GlassPieceShape::Xz
                };
                // `HH_Class_Glass_Break_Phenomenon_00` (`0x002581f0`): π/4 cone rotation
                let yaw_spread = rng.sway(-GLASS_CONE_HALF_ANGLE_RAD, GLASS_CONE_HALF_ANGLE_RAD);
                let pitch_half = (b.pitch_spread_rad * 0.5).max(GLASS_CONE_HALF_ANGLE_RAD * 0.5);
                let pitch_spread = rng.sway(-pitch_half, pitch_half);
                let cone_rot =
                    Mat3::from_rotation_y(yaw_spread) * Mat3::from_rotation_x(pitch_spread);
                let vel = cone_rot * b.base_vel;

                if self.shards.len() >= MAX_GLASS_SHARDS {
                    self.shards.remove(0);
                }
                self.shards.push(GlassShard {
                    origin: b.origin,
                    pos: b.origin,
                    vel,
                    spin_x: ((rng.next_u32() % 360) as f32 * DEG_TO_RAD - PI) * 15.0,
                    spin_y: ((rng.next_u32() % 360) as f32 * DEG_TO_RAD - PI) * 15.0,
                    age: 0.0,
                    total_spin_time: 0.0,
                    shape,
                    uv_rect: GLASS_PIECE_STQ_UVS[tile],
                    settled: false,
                });
                b.spawned += 1;
                b.next_spawn += GLASS_SPAWN_INTERVAL_S;
            }
            b.elapsed += dt;
        }
        self.bursts.retain(|b| b.elapsed <= GLASS_BURST_DURATION_S);

        let ps2_step_dt = 1.0 / 30.0;
        for s in &mut self.shards {
            if s.settled {
                continue;
            }
            s.age += dt;
            let offset = s.eval_parabola(s.age);
            let next_pos = s.origin + offset;
            if next_pos.y >= floor_y_mm {
                // `HH_Class_GlassPiece_00` (`0x002592e0` lines 306-339):
                // compare `|pos(t) - pos(t - 1/30)|² > 625.0` for bounce vs settle.
                let prev_offset = s.eval_parabola((s.age - ps2_step_dt).max(0.0));
                let dpos = offset - prev_offset;
                if dpos.length_squared() > GLASS_SETTLE_DPOS_SQ_MM2 {
                    s.origin = Vec3::new(next_pos.x, floor_y_mm, next_pos.z);
                    s.pos = s.origin;
                    // Reflect displacement by `_elastic_vec = (1.0, -0.8, 1.0)` and recompute `vy`
                    let bounced_dir = Vec3::new(
                        dpos.x * GLASS_BOUNCE_ELASTIC[0],
                        dpos.y * GLASS_BOUNCE_ELASTIC[1],
                        dpos.z * GLASS_BOUNCE_ELASTIC[2],
                    )
                    .normalize_or_zero();
                    let horiz_bounced =
                        (bounced_dir.x * bounced_dir.x + bounced_dir.z * bounced_dir.z).sqrt();
                    let horiz_vel = (s.vel.x * s.vel.x + s.vel.z * s.vel.z).sqrt();
                    if horiz_bounced > 1e-4 && horiz_vel > 1e-4 {
                        s.vel.y = (bounced_dir.y / horiz_bounced) * horiz_vel;
                    } else {
                        s.vel.y = -s.vel.y.abs() * 0.8;
                    }
                    // Apply `_friction_vec = (0.7, 0.7, 0.7)` (`0x0036e940`)
                    s.vel.x *= GLASS_BOUNCE_FRICTION[0];
                    s.vel.y *= GLASS_BOUNCE_FRICTION[1];
                    s.vel.z *= GLASS_BOUNCE_FRICTION[2];
                    s.total_spin_time += s.age;
                    s.age = 0.0;
                } else {
                    s.pos = Vec3::new(next_pos.x, floor_y_mm, next_pos.z);
                    s.settled = true;
                }
            } else {
                s.pos = next_pos;
            }
        }

        for wb in &mut self.window_bursts {
            wb.step(dt, floor_y_mm, rng);
        }
        self.window_bursts.retain(|wb| !wb.finished);
    }
}

#[inline]
fn wrap_pi(angle: f32) -> f32 {
    let mut a = angle % TAU;
    if a > PI {
        a -= TAU;
    } else if a < -PI {
        a += TAU;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_glass_burst_spawns_300_shards_with_two_phase_gravity_and_flash() {
        let mut rng = FxRng::new(1);
        let mut burst = BrokenGlassBurst::spawn(
            Vec3::new(0.0, -1200.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            &mut rng,
        );
        assert_eq!(burst.particles.len(), BROKEN_GLASS_PARTICLE_COUNT);

        // Verify CalcLightParam (`0x0013bac0`) golden values:
        let mut p = burst.particles[0];
        // Neither axis within ±0.2 -> base (0x62, 0x60, 0x58, 0x70)
        p.rot_rad = Vec3::new(1.0, 1.0, 0.0);
        assert_eq!(p.calc_light_param(0.0, 0.0), [0x62, 0x60, 0x58, 0x70]);
        // One axis within ±0.2 -> +0x34 RGB, +8 alpha
        p.rot_rad = Vec3::new(0.1, 1.0, 0.0);
        assert_eq!(p.calc_light_param(0.0, 0.0), [0x96, 0x94, 0x8c, 0x78]);
        // Both axes within ±0.2 -> +0x68 RGB, +16 alpha
        p.rot_rad = Vec3::new(0.1, -0.1, 0.0);
        assert_eq!(p.calc_light_param(0.0, 0.0), [0xca, 0xc8, 0xc0, 0x80]);

        // Step past apex and verify phase-2 transition (`GetParticleTrans` `0x0013b8b0`)
        for _ in 0..60 {
            burst.step(1.0 / 30.0, 0.0, &mut rng);
        }
        assert!(burst.particles.iter().any(|q| q.past_apex));
        assert!(burst
            .particles
            .iter()
            .filter(|q| q.past_apex)
            .all(|q| (0.05..=0.50).contains(&q.fall_scale)));
    }

    #[test]
    fn glass_break_spawns_up_to_50_shards_with_parabolic_gravity_and_floor_bounce() {
        let mut rng = FxRng::new(13);
        let mut glass = GlassBreakSystem::default();
        glass.trigger_break(Vec3::new(0.0, -1500.0, 0.0), Vec3::new(0.0, 0.0, 400.0));
        for _ in 0..15 {
            glass.step(1.0 / 30.0, 0.0, &mut rng);
        }
        assert_eq!(glass.shards.len(), GLASS_MAX_SHARDS_PER_BURST);
        assert!(glass.shards.iter().any(|s| s.pos.y > -1500.0));

        // Verify floor bounce (`|dpos|² > 625.0`, `_elastic_vec`, `_friction_vec`)
        let mut bounced = false;
        for _ in 0..60 {
            glass.step(1.0 / 30.0, 0.0, &mut rng);
            if glass.shards.iter().any(|s| s.total_spin_time > 0.0) {
                bounced = true;
                break;
            }
        }
        assert!(bounced, "falling glass shards must bounce on floor impact");
    }

    #[test]
    fn glass_piece_specular_matches_slus_00259060_and_002591b0() {
        // Perfect mirror reflection: light_dir == view_dir == normal -> spec = 1.0
        assert!((eval_glass_piece_specular(Vec3::Z, Vec3::Z, Vec3::Z) - 1.0).abs() < 1e-6);
        // Perpendicular view: spec = 0.0
        assert_eq!(eval_glass_piece_specular(Vec3::Z, Vec3::X, Vec3::Z), 0.0);
        // SpecularRGBA_Calculator: base (0,0,0,128) + spec*(128,128,128,128)
        assert_eq!(
            eval_glass_piece_rgba(Vec3::Z, Vec3::Z, Vec3::Z),
            [128.0, 128.0, 128.0, 256.0]
        );
        assert_eq!(
            eval_glass_piece_rgba(Vec3::Z, Vec3::X, Vec3::Z),
            [0.0, 0.0, 0.0, 128.0]
        );
    }

    #[test]
    fn glass_break_enforces_pool_cap_and_clear_resets_state() {
        let mut rng = FxRng::new(99);
        let mut glass = GlassBreakSystem::default();
        for i in 0..6 {
            glass.trigger_break(Vec3::new(i as f32 * 100.0, -1500.0, 0.0), Vec3::ZERO);
        }
        for _ in 0..20 {
            glass.step(1.0 / 30.0, 0.0, &mut rng);
            assert!(glass.shards.len() <= MAX_GLASS_SHARDS);
        }
        assert_eq!(glass.shards.len(), MAX_GLASS_SHARDS);

        for _ in 0..(MAX_GLASS_BURSTS + 5) {
            glass.trigger_break(Vec3::ZERO, Vec3::ZERO);
        }
        assert_eq!(glass.bursts.len(), MAX_GLASS_BURSTS);

        glass.clear();
        assert!(glass.shards.is_empty());
        assert!(glass.bursts.is_empty());
        assert!(glass.window_bursts.is_empty());
    }
}
