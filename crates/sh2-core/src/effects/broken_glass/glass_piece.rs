//! Effect2 Shattering Glass Pieces & Cone Phenomenon
//! (`Effect2/hh_class_glass_break_phenomenon_00.c` `0x00258090..0x002581f0`,
//! `Effect2/hh_class_glass_piece_00.c` `0x00258a10..0x002592e0`).

use glam::{Mat3, Vec3};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

use super::super::FxRng;
use super::window_burst::{BrokenGlassBurst, DEG_TO_RAD, MAX_ACTIVE_WINDOW_BURSTS};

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

/// Velocity cone spread half-angle around X (`0x3ec90fdb` = `π/4`,
/// `Object_Initialize` `0x00258090` line 36: `param_1[9]`, `sceVu0RotMatrixX` in `0x002581f0` line 149).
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

/// Exact 9-tile `glas03.tbn2` (`512×512`) UV rects from `_stq_list` (`SLUS_202.28` `0x0036ec90`,
/// `_square_stq_00..22` @ `0x0036ea50..0x0036ec50`): `32/512` (`0.0625`) tile stride,
/// `31/512`, `63/512`, `95/512` max texel coordinates.
pub const GLASS_PIECE_STQ_UVS: [[f32; 4]; 9] = [
    [0.0, 0.0, 31.0 / 512.0, 31.0 / 512.0],
    [0.0, 32.0 / 512.0, 31.0 / 512.0, 63.0 / 512.0],
    [0.0, 64.0 / 512.0, 31.0 / 512.0, 95.0 / 512.0],
    [32.0 / 512.0, 0.0, 63.0 / 512.0, 31.0 / 512.0],
    [32.0 / 512.0, 32.0 / 512.0, 63.0 / 512.0, 63.0 / 512.0],
    [32.0 / 512.0, 64.0 / 512.0, 63.0 / 512.0, 95.0 / 512.0],
    [64.0 / 512.0, 0.0, 95.0 / 512.0, 31.0 / 512.0],
    [64.0 / 512.0, 32.0 / 512.0, 95.0 / 512.0, 63.0 / 512.0],
    [64.0 / 512.0, 64.0 / 512.0, 95.0 / 512.0, 95.0 / 512.0],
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
    /// Y-axis cone spread span `|asin(vy / |v|) * 4.0|` (`param_1[7]` in `Object_Initialize` `0x00258090`).
    pub yaw_spread_span_rad: f32,
}

/// Glass shatter simulation managing both `hh_class_glass_piece_00.c` bounce shards and
/// `ef_broken_glass.c` 300-shard window bursts.
#[derive(Debug, Clone, Default)]
pub struct GlassBreakSystem {
    /// Active `hh_class_glass_break_phenomenon_00.c` cone emitters.
    pub bursts: Vec<GlassBreakPhenomenon>,
    /// Active `hh_class_glass_piece_00.c` bouncing shards.
    pub shards: Vec<GlassShard>,
    /// Active `ef_broken_glass.c` 300-shard window burst (capped at [`MAX_ACTIVE_WINDOW_BURSTS`]).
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

    /// Returns `true` when there are no active emitters, shards, or window bursts.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bursts.is_empty() && self.shards.is_empty() && self.window_bursts.is_empty()
    }

    /// Triggers an `Effect2/hh_class_glass_break_phenomenon_00.c` (`0x00258090`) glass-shatter
    /// burst at `origin` with initial velocity `base_vel`, evicting the oldest burst emitter if
    /// [`MAX_GLASS_BURSTS`] is reached (`SH2-176`).
    pub fn trigger_break(&mut self, origin: Vec3, base_vel: Vec3) {
        if self.bursts.len() >= MAX_GLASS_BURSTS {
            self.bursts.remove(0);
        }
        let speed = base_vel.length().max(1.0);
        // `Object_Initialize` (`0x00258090` lines 28-34): `param_1[7] = |asin(vy / |v|) * 4.0|`
        let yaw_spread_span_rad = ((base_vel.y / speed).clamp(-1.0, 1.0).asin() * 4.0).abs();
        self.bursts.push(GlassBreakPhenomenon {
            origin,
            base_vel,
            elapsed: 0.0,
            next_spawn: 0.0,
            spawned: 0,
            yaw_spread_span_rad,
        });
    }

    /// Triggers an `Effect/ef_broken_glass.c` (`0x0013a8f0`) 300-shard shattering window /
    /// street-car glass burst at `origin` directed along `direction`, enforcing
    /// [`MAX_ACTIVE_WINDOW_BURSTS`] (`1`, matching PS2's single global `particle[300]` array).
    pub fn trigger_window_burst(&mut self, origin: Vec3, direction: Vec3, rng: &mut FxRng) {
        while self.window_bursts.len() >= MAX_ACTIVE_WINDOW_BURSTS {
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
                // `HH_Class_Glass_Break_Phenomenon_00` (`0x002581f0` lines 91-150):
                // - `fVar9` -> `sceVu0RotMatrixX`: `[-param_1[9], +param_1[9]]` = `[-π/4, +π/4]`
                // - `fVar11` -> `sceVu0RotMatrixY`: `[-param_1[7]*0.5, +param_1[7]*0.5]` (0 when span == 0)
                let rot_x = rng.sway(-GLASS_CONE_HALF_ANGLE_RAD, GLASS_CONE_HALF_ANGLE_RAD);
                let rot_y = if b.yaw_spread_span_rad > 0.0 {
                    let half = b.yaw_spread_span_rad * 0.5;
                    rng.sway(-half, half)
                } else {
                    0.0
                };
                let cone_rot =
                    Mat3::from_rotation_y(wrap_pi(rot_y)) * Mat3::from_rotation_x(wrap_pi(rot_x));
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
    fn glass_break_spawns_up_to_50_shards_with_parabolic_gravity_and_floor_bounce() {
        let mut rng = FxRng::new(13);
        let mut glass = GlassBreakSystem::default();
        glass.trigger_break(Vec3::new(0.0, -1500.0, 0.0), Vec3::new(0.0, 0.0, 400.0));
        for _ in 0..15 {
            glass.step(1.0 / 30.0, 0.0, &mut rng);
        }
        assert_eq!(glass.shards.len(), GLASS_MAX_SHARDS_PER_BURST);
        assert!(glass.shards.iter().any(|s| s.pos.y > -1500.0));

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
        assert!((eval_glass_piece_specular(Vec3::Z, Vec3::Z, Vec3::Z) - 1.0).abs() < 1e-6);
        assert_eq!(eval_glass_piece_specular(Vec3::Z, Vec3::X, Vec3::Z), 0.0);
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
    fn glass_break_enforces_pool_cap_and_single_window_burst_limit() {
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

        glass.trigger_window_burst(Vec3::ZERO, Vec3::Z, &mut rng);
        glass.trigger_window_burst(Vec3::ZERO, Vec3::Z, &mut rng);
        assert_eq!(glass.window_bursts.len(), MAX_ACTIVE_WINDOW_BURSTS);

        glass.clear();
        assert!(glass.is_empty());
    }
}
