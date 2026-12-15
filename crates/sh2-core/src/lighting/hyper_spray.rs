//! Hyper Spray & Lying Figure mist particle simulation (`SLUS_202.28` `enEfctSetSpray` @ `0x0014fa70`,
//! `enEfctMoveSpray` @ `0x0014fcb0`, `shBattleAttackByHumanFog` @ `0x00121da0`, `sh2pc.exe` `0x4a4c00` /
//! `0x4a3f60`, and SH2:EE `Patches/SprayEffect.cpp` 60 Hz speed parity).

use glam::Vec3;

/// Maximum simultaneous spray mist puff particles in the pool.
pub const MAX_SPRAY_PARTICLES: usize = 128;

/// Authentic PS2 Hyper Spray lifetime in 30 Hz frames (`0x00121e44`: `addiu $7, $zero, 0x0c` = 12 frames = 0.40 s).
pub const HYPER_SPRAY_LIFETIME_30HZ: f32 = 12.0;

/// Authentic PS2 Hyper Spray full-pressure center-ray reach in PS2 mm (`SLUS_202.28`
/// `sh2_attack_list[8..=9]` `0x0038cb90`: `min_range = -125.0`, `max_range = 1000.0`;
/// `shBattleAttackByHumanFog` `0x00121a40:864`: center ray `+150.0` -> `1150.0 - (-125.0) = 1275.0`).
pub const HYPER_SPRAY_FULL_REACH_MM: f32 = 1275.0;

/// Player Hyper Spray per-axis velocity jitter amplitude in PS2 mm (`SLUS_202.28` `Enemy/en_effect.c`
/// `enEfctSetSpray` `0x0014fa70:871-876`: `shSway1f(-50.0, 1.0)`).
pub const HYPER_SPRAY_JITTER_MM: f32 = 50.0;

/// Player Hyper Spray integer 30 Hz phase thresholds derived from `param_4 = 12` (`0x0c`) in
/// `SLUS_202.28` `enEfctSetSpray` (`0x0014fa70:894-899`) & `enEfctMoveSpray` (`0x0014fcb0:957,984,1006`):
/// - Phase 0: `0..3` ticks (`(int)(12 * 0.3) = 3`)
/// - Phase 1: `3..7` ticks (`(int)(12 * 0.6) = 7`, divisor `(int)(12 * 0.3) = 3`)
/// - Phase 2: `7..14` ticks (`7 << 1 = 14`, divisor `7`)
pub const HYPER_SPRAY_PHASE0_TICKS_30HZ: f32 = 3.0;
pub const HYPER_SPRAY_PHASE1_END_TICKS_30HZ: f32 = 7.0;
pub const HYPER_SPRAY_PHASE1_DIV_TICKS_30HZ: f32 = 3.0;
pub const HYPER_SPRAY_TOTAL_TICKS_30HZ: f32 = 14.0;

/// Player Hyper Spray downward gravity in PS2 mm/s during phases 1 & 2 (`SLUS_202.28` `Enemy/en_effect.c`
/// `enEfctMoveSpray` `0x0014fcb0:945, 973`: `+ shGetDT() * 100.0`; `sh2pc.exe` `0x006a91ec` = `100.0`).
pub const HYPER_SPRAY_GRAVITY_MM_S: f32 = 100.0;

/// Player Hyper Spray peak alpha (`0x20 / 0x80` = `32.0 / 128.0` = `0.25`, `SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctMoveSpray` `0x0014fcb0:951, 979, 1000`; `sh2pc.exe` `0x0069c538` = `32.0`).
pub const HYPER_SPRAY_MAX_ALPHA: f32 = 32.0 / 128.0;

/// Player Hyper Spray billboard world radius scale (`total_len * 0.25 * scale`, `SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctDrawSpray` `0x00150000:1065`).
pub const HYPER_SPRAY_RADIUS_SCALE: f32 = 0.25;

/// Lying Figure (`scu`) acid-spit vertical origin offset in PS2 mm (Y-down; `SLUS_202.28`
/// `Enemy/en_scu.c` `enSCUAnimeExec` `0x001642f0` line 1891: `pos.y - 700.0`).
pub const POISON_FOG_ORIGIN_Y_OFFSET_MM: f32 = -700.0;

/// Lying Figure (`scu`) indoor acid-spit reach distance in PS2 mm (`SLUS_202.28`
/// `Enemy/en_scu.c` `enSCUAnimeExec` `0x001642f0` line 1894: `0x449c4000` = `1250.0`).
pub const POISON_FOG_REACH_INDOOR_MM: f32 = 1250.0;

/// Lying Figure (`scu`) outdoor acid-spit reach distance in PS2 mm (`SLUS_202.28`
/// `Enemy/en_scu.c` `enSCUAnimeExec` `0x001642f0` line 1897: `0x451c4000` = `2500.0`).
pub const POISON_FOG_REACH_OUTDOOR_MM: f32 = 2500.0;

/// Lying Figure (`scu`) poison-fog per-axis velocity jitter amplitude in PS2 mm (`SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctSetPoisonFog` `0x0014e9b0` lines 336–341: `shSway1f(-100.0, 10.0)`).
pub const POISON_FOG_JITTER_MM: f32 = 100.0;

/// Lying Figure poison-fog phase durations in 30 Hz ticks (`SLUS_202.28` `Enemy/en_effect.c`
/// `enEfctMovePoisonFog` `0x0014eb70` lines 398–480: `enCalcTimer(6)`, `enCalcTimer(6)`, `enCalcTimer(10)`).
pub const POISON_FOG_PHASE0_TICKS_30HZ: f32 = 6.0;
pub const POISON_FOG_PHASE1_TICKS_30HZ: f32 = 6.0;
pub const POISON_FOG_PHASE2_TICKS_30HZ: f32 = 10.0;

/// Lying Figure poison-fog downward gravity in PS2 mm/s during phases 1 & 2 (`SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctMovePoisonFog` `0x0014eb70` lines 412, 444: `+ shGetDT() * 100.0`).
pub const POISON_FOG_GRAVITY_MM_S: f32 = 100.0;

/// Lying Figure poison-fog peak alpha (`0x20 / 0x80` = `32.0 / 128.0` = `0.25`, `SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctMovePoisonFog` `0x0014eb70` lines 418, 450, 474).
pub const POISON_FOG_MAX_ALPHA: f32 = 32.0 / 128.0;

/// Lying Figure poison-fog billboard world radius scale (`total_len * 0.25 * scale`, `SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctDrawPoisonFog` `0x0014efa0` line 532).
pub const POISON_FOG_RADIUS_SCALE: f32 = 0.25;

/// Lying Figure poison-fog UV disc radius around random `(u0, v0)` (`SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctDrawPoisonFog` `0x0014efa0` lines 582–585; `sh2pc.exe`
/// `FUN_004a4190` `0x004a4190` lines 2794–2795: `sintable * 0.25`).
pub const POISON_FOG_UV_RADIUS: f32 = 0.25;

/// Player Hyper Spray UV disc radius around random `(u0, v0)` (`SLUS_202.28`
/// `Enemy/en_effect.c` `enEfctDrawSpray` `0x00150000` lines 1132–1134: `sintable * 0.125`).
pub const HYPER_SPRAY_UV_RADIUS: f32 = 0.125;

/// SH2:EE 60 Hz spray speed factors (`Patches/SprayEffect.cpp:23-28`).
pub const HYPER_SPRAY_SPEED_FACTOR_0_1: f32 = 0.15;
pub const HYPER_SPRAY_SPEED_FACTOR_2: f32 = 0.25;
pub const LYING_FIGURE_SPEED_FACTOR_0: f32 = 0.1;
pub const LYING_FIGURE_SPEED_FACTOR_1: f32 = 0.125;
pub const LYING_FIGURE_SPEED_FACTOR_2: f32 = 0.15;
pub const SPRAY_Y_ADJUST_60HZ: f32 = 50.0;

/// 4 unlockable Hyper Spray color tiers (`SLUS_202.28` `shBattleAttackByHumanFog` @ `0x00121da0`,
/// `sh2pc.exe` `0x1dbeb89` signed byte `-1, 0, 1, 2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HyperSprayColorTier {
    /// `spray_power == -1`: `0xff400040` (`R=64, G=0, B=64`, `0x00121dd8`).
    Purple,
    /// `spray_power == 0`: `0xffc0c0c0` (`R=192, G=192, B=192`, `0x00121de8`).
    #[default]
    White,
    /// `spray_power == 1`: `0xff40c0c0` (`R=192, G=192, B=64`, `0x00121df8`).
    Yellow,
    /// `spray_power == 2`: `0xff40ff40` (`R=64, G=255, B=64`, `0x00121e08`).
    Green,
}

impl HyperSprayColorTier {
    /// Decodes the signed byte stored at `SLUS_202.28` `0x0122b319` / `sh2pc.exe` `0x1dbeb89`.
    #[must_use]
    pub const fn from_spray_power(power: i8) -> Self {
        match power {
            -1 => Self::Purple,
            1 => Self::Yellow,
            2 => Self::Green,
            _ => Self::White,
        }
    }

    /// Returns the exact PS2 GS linear RGB color (`0.0..=1.0`) from `shBattleAttackByHumanFog` (`0x00121dd8..0x00121e0c`).
    #[must_use]
    pub const fn rgb(self) -> [f32; 3] {
        match self {
            Self::Purple => [0x40 as f32 / 255.0, 0.0, 0x40 as f32 / 255.0],
            Self::White => [
                0xc0 as f32 / 255.0,
                0xc0 as f32 / 255.0,
                0xc0 as f32 / 255.0,
            ],
            Self::Yellow => [
                0xc0 as f32 / 255.0,
                0xc0 as f32 / 255.0,
                0x40 as f32 / 255.0,
            ],
            Self::Green => [
                0x40 as f32 / 255.0,
                0xff as f32 / 255.0,
                0x40 as f32 / 255.0,
            ],
        }
    }
}

/// Lifecycle phase of a single spray particle (`enEfctSetSpray` @ `0x0014fbb0`: `0.6 / 0.3 / 0.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprayParticlePhase {
    /// Phase 0 (`0.6 * lifetime`): rapid jet expansion.
    Expand,
    /// Phase 1 (`0.3 * lifetime`): cloud linger & slow drift.
    Linger,
    /// Phase 2 (`0.3 * lifetime`): dissipation & alpha fade-out.
    Dissipate,
}

/// One active 3D spray mist billboard particle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SprayParticle {
    /// World-space position in PS2 mm (Y-down).
    pub position: Vec3,
    /// Velocity vector in PS2 mm per 30 Hz frame.
    pub velocity: Vec3,
    /// Current billboard radius in PS2 mm.
    pub radius_mm: f32,
    /// Rotation angle in radians.
    pub rotation: f32,
    /// Elapsed age in seconds.
    pub age_secs: f32,
    /// Total lifetime in seconds.
    pub lifetime_secs: f32,
    /// Base RGB color (including dark-world modulation `48/128` or `24/128`, `0x0014fc58` / `0x0014fc74`).
    pub color_rgb: [f32; 3],
    /// Current alpha opacity (`0.0..=1.0`).
    pub alpha: f32,
    /// Random UV center `[u0, v0]` in `[0.0, 1.0)` (`enEfctSetPoisonFog` `0x0014e9b0` lines 355–358).
    pub uv_origin: [f32; 2],
    /// UV disc sampling radius (`0.25` for poison fog `0x0014efa0:582-585`, `0.125` for Hyper Spray
    /// `0x00150000:1132-1134`).
    pub uv_radius: f32,
    /// True for player Hyper Spray; false for Lying Figure acid mist.
    pub is_hyper_spray: bool,
}

impl SprayParticle {
    /// Returns the current lifecycle phase (`enEfctSetSpray` `0x0014fa70` & `enEfctMoveSpray` `0x0014fcb0`:
    /// Hyper Spray `0..3 / 3..7 / 7..14` 30 Hz ticks; Poison Fog `0..6 / 6..12 / 12..22` 30 Hz ticks).
    #[must_use]
    pub fn phase(&self) -> SprayParticlePhase {
        let t = (self.age_secs / self.lifetime_secs.max(1e-4)).clamp(0.0, 1.0);
        let (p0_end, p1_end) = if self.is_hyper_spray {
            (
                HYPER_SPRAY_PHASE0_TICKS_30HZ / HYPER_SPRAY_TOTAL_TICKS_30HZ,
                HYPER_SPRAY_PHASE1_END_TICKS_30HZ / HYPER_SPRAY_TOTAL_TICKS_30HZ,
            )
        } else {
            let total = POISON_FOG_PHASE0_TICKS_30HZ
                + POISON_FOG_PHASE1_TICKS_30HZ
                + POISON_FOG_PHASE2_TICKS_30HZ;
            (
                POISON_FOG_PHASE0_TICKS_30HZ / total,
                (POISON_FOG_PHASE0_TICKS_30HZ + POISON_FOG_PHASE1_TICKS_30HZ) / total,
            )
        };
        if t < p0_end {
            SprayParticlePhase::Expand
        } else if t < p1_end {
            SprayParticlePhase::Linger
        } else {
            SprayParticlePhase::Dissipate
        }
    }
}

/// Fixed-capacity pool managing Hyper Spray and Lying Figure mist clouds.
#[derive(Debug, Clone)]
pub struct HyperSprayEmitter {
    particles: Vec<SprayParticle>,
    rng_state: u32,
    spawn_frame_parity: bool,
    /// Per-tick 60 Hz -> 30 Hz gate flipped once in [`Self::update`] so multiple concurrent
    /// Lying Figures spitting on the same tick all emit or skip together without starving each other.
    poison_fog_tick_parity: bool,
}

impl Default for HyperSprayEmitter {
    fn default() -> Self {
        Self::new()
    }
}

impl HyperSprayEmitter {
    /// Creates an empty spray particle pool.
    #[must_use]
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_SPRAY_PARTICLES),
            rng_state: 0x51A7_2001,
            spawn_frame_parity: false,
            poison_fog_tick_parity: true,
        }
    }

    /// Returns the slice of currently active spray particles.
    #[inline]
    #[must_use]
    pub fn particles(&self) -> &[SprayParticle] {
        &self.particles
    }

    /// Clears all active spray particles.
    pub fn clear(&mut self) {
        self.particles.clear();
    }

    /// Spawns a Hyper Spray puff (`enEfctSetSpray` @ `0x0014fa70`, `sh2pc.exe` `0x4a4c00`).
    ///
    /// Applies SH2:EE's every-other-60Hz-frame spawn gate (`SprayEffect.cpp:42`) when `rate_limit_60hz`
    /// is true, and dark-world color modulation (`0x30/0x80` lit, `0x18/0x80` unlit, `0x0014fc58`).
    pub fn spawn_hyper_spray(
        &mut self,
        origin: Vec3,
        forward_dir: Vec3,
        tier: HyperSprayColorTier,
        dark_world: bool,
        flashlight_on: bool,
        rate_limit_60hz: bool,
    ) {
        if rate_limit_60hz {
            self.spawn_frame_parity = !self.spawn_frame_parity;
            if !self.spawn_frame_parity && !self.particles.is_empty() {
                return;
            }
        }
        if self.particles.len() >= MAX_SPRAY_PARTICLES {
            self.particles.remove(0);
        }

        let dir = forward_dir.normalize_or(Vec3::NEG_Z);
        // `shBattleAttackByHumanFog` (`0x00121a40:864`) + `enEfctSetSpray` (`0x0014fa70:871-876`):
        // `aim_vel = dir * 1275.0` + `shSway1f(-50.0, 1.0)` jitter per axis.
        let jitter = Vec3::new(
            self.next_signed() * HYPER_SPRAY_JITTER_MM,
            self.next_signed() * HYPER_SPRAY_JITTER_MM,
            self.next_signed() * HYPER_SPRAY_JITTER_MM,
        );
        let velocity = dir * HYPER_SPRAY_FULL_REACH_MM + jitter;

        let mut rgb = tier.rgb();
        if dark_world {
            let scale = if flashlight_on {
                48.0 / 128.0
            } else {
                24.0 / 128.0
            };
            rgb = [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale];
        }

        // `enEfctSetSpray` (`0x0014fa70:894`) & `enEfctMoveSpray` (`0x0014fcb0:957`):
        // `t_half = (int)(12 * 0.6) = 7`, total lifetime = `t_half << 1 = 14` ticks @ 30 Hz.
        let lifetime_secs = HYPER_SPRAY_TOTAL_TICKS_30HZ / 30.0;
        let uv_origin = [self.next_unit(), self.next_unit()];
        self.particles.push(SprayParticle {
            position: origin,
            velocity,
            radius_mm: 0.0,
            rotation: 0.0,
            age_secs: 0.0,
            lifetime_secs,
            color_rgb: rgb,
            alpha: 0.0,
            uv_origin,
            uv_radius: HYPER_SPRAY_UV_RADIUS,
            is_hyper_spray: true,
        });
    }

    /// Spawns a Lying Figure (`scu`) acid-spit poison-fog puff (`SLUS_202.28` `Enemy/en_effect.c`
    /// `enEfctSetPoisonFog` `0x0014e9b0` & `Enemy/en_scu.c` `enSCUAnimeExec` `0x001642f0`).
    ///
    /// Adds `shSway1f(-100.0, 10.0)` jitter per axis to `aim_vel`, preserves the resulting
    /// `total_len` in `velocity` (`dir * total_len`), and applies the exact PS2 dark-world RGB
    /// modulation (`0x808080` lit world, `0x303030` dark+flashlight, `0x181818` dark unlit).
    pub fn spawn_poison_fog(
        &mut self,
        origin: Vec3,
        aim_vel: Vec3,
        dark_world: bool,
        flashlight_on: bool,
        rate_limit_60hz: bool,
    ) {
        if rate_limit_60hz && !self.poison_fog_tick_parity {
            return;
        }
        if self.particles.len() >= MAX_SPRAY_PARTICLES {
            self.particles.remove(0);
        }

        // `enEfctSetPoisonFog` (`0x0014e9b0` lines 336–341): `shSway1f(-100.0, 10.0)` per axis.
        let jitter = Vec3::new(
            self.next_signed() * POISON_FOG_JITTER_MM,
            self.next_signed() * POISON_FOG_JITTER_MM,
            self.next_signed() * POISON_FOG_JITTER_MM,
        );
        let vel_with_jitter = aim_vel + jitter;
        // `enEfctSetPoisonFog` (`0x0014e9b0` lines 359–371):
        // Normal world: `0x808080` (PS2 GS neutral 1.0); Dark world: `0x303030` (`48/128`) with
        // flashlight or `0x181818` (`24/128`) without flashlight.
        let shade = if dark_world {
            if flashlight_on {
                48.0 / 128.0
            } else {
                24.0 / 128.0
            }
        } else {
            1.0
        };
        let total_ticks_30hz = POISON_FOG_PHASE0_TICKS_30HZ
            + POISON_FOG_PHASE1_TICKS_30HZ
            + POISON_FOG_PHASE2_TICKS_30HZ;
        let lifetime_secs = total_ticks_30hz / 30.0;
        let rotation = self.next_unit() * std::f32::consts::TAU;
        let uv_origin = [self.next_unit(), self.next_unit()];
        self.particles.push(SprayParticle {
            position: origin,
            velocity: vel_with_jitter,
            radius_mm: 0.0,
            rotation,
            age_secs: 0.0,
            lifetime_secs,
            color_rgb: [shade, shade, shade],
            alpha: 0.0,
            uv_origin,
            uv_radius: POISON_FOG_UV_RADIUS,
            is_hyper_spray: false,
        });
    }

    /// Advances all active spray particles by `dt_seconds` (`enEfctMoveSpray` @ `0x0014fcb0`,
    /// `enEfctMovePoisonFog` @ `0x0014eb70`, `sh2pc.exe` `0x4a43f0`, SH2:EE `SprayEffect.cpp`).
    pub fn update(&mut self, dt_seconds: f32) {
        self.poison_fog_tick_parity = !self.poison_fog_tick_parity;
        let dt = dt_seconds.max(0.0);
        let t0_dur = POISON_FOG_PHASE0_TICKS_30HZ / 30.0;
        let t1_dur = POISON_FOG_PHASE1_TICKS_30HZ / 30.0;
        let t2_dur = POISON_FOG_PHASE2_TICKS_30HZ / 30.0;
        let hs_t0_end = HYPER_SPRAY_PHASE0_TICKS_30HZ / 30.0;
        let hs_t1_end = HYPER_SPRAY_PHASE1_END_TICKS_30HZ / 30.0;
        let hs_t1_div = HYPER_SPRAY_PHASE1_DIV_TICKS_30HZ / 30.0;
        let hs_t2_div = HYPER_SPRAY_PHASE1_END_TICKS_30HZ / 30.0;

        self.particles.retain_mut(|p| {
            p.age_secs += dt;
            if p.age_secs >= p.lifetime_secs {
                return false;
            }
            let total_len = p.velocity.length();
            let dir = if total_len > 1e-4 {
                p.velocity / total_len
            } else {
                Vec3::ZERO
            };
            if !p.is_hyper_spray {
                // Exact 1:1 `enEfctMovePoisonFog` (`SLUS_202.28` `0x0014eb70` lines 397–484)
                // + `enEfctDrawPoisonFog` (`0x0014efa0` line 532):
                let (speed_per_sec, apply_gravity, scale, alpha) = if p.age_secs < t0_dur {
                    let frac = (p.age_secs / t0_dur).clamp(0.0, 1.0);
                    (
                        (total_len * 0.2) / t0_dur,
                        false,
                        frac * 0.5,
                        frac * POISON_FOG_MAX_ALPHA,
                    )
                } else if p.age_secs < t0_dur + t1_dur {
                    let frac = ((p.age_secs - t0_dur) / t1_dur).clamp(0.0, 1.0);
                    (
                        (total_len * 0.25) / t1_dur,
                        true,
                        frac * 0.5 + 0.5,
                        POISON_FOG_MAX_ALPHA,
                    )
                } else {
                    let frac = ((p.age_secs - t0_dur - t1_dur) / t2_dur).clamp(0.0, 1.0);
                    (
                        (total_len * 0.3) / t2_dur,
                        true,
                        frac * 0.2 + 1.0,
                        (1.0 - frac) * POISON_FOG_MAX_ALPHA,
                    )
                };
                p.position += dir * (speed_per_sec * dt);
                if apply_gravity {
                    p.position.y += POISON_FOG_GRAVITY_MM_S * dt;
                }
                p.radius_mm = total_len * POISON_FOG_RADIUS_SCALE * scale;
                p.alpha = alpha;
                return true;
            }

            // Exact 1:1 `enEfctMoveSpray` (`SLUS_202.28` `0x0014fcb0:934-1009`, `sh2pc.exe`
            // `0x004a43f0`) + `enEfctDrawSpray` (`0x00150000:1065`):
            let (speed_per_sec, apply_gravity, scale, alpha) = if p.age_secs < hs_t0_end {
                let frac = (p.age_secs / hs_t0_end).clamp(0.0, 1.0);
                (
                    (total_len * 0.3) / hs_t0_end,
                    false,
                    frac * 0.2,
                    frac * HYPER_SPRAY_MAX_ALPHA,
                )
            } else if p.age_secs < hs_t1_end {
                let frac = (p.age_secs - hs_t0_end) / hs_t1_div;
                (
                    (total_len * 0.3) / hs_t1_div,
                    true,
                    frac * 0.2 + 0.2,
                    HYPER_SPRAY_MAX_ALPHA,
                )
            } else {
                let frac = ((p.age_secs - hs_t1_end) / hs_t2_div).clamp(0.0, 1.0);
                (
                    (total_len * 0.5) / hs_t2_div,
                    true,
                    frac * 0.4 + 0.4,
                    (1.0 - frac) * HYPER_SPRAY_MAX_ALPHA,
                )
            };
            p.position += dir * (speed_per_sec * dt);
            if apply_gravity {
                p.position.y += HYPER_SPRAY_GRAVITY_MM_S * dt;
            }
            p.radius_mm = total_len * HYPER_SPRAY_RADIUS_SCALE * scale;
            p.alpha = alpha;
            true
        });
    }

    fn next_unit(&mut self) -> f32 {
        // Xorshift32 deterministic PRNG (zero external RNG dependencies)
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x as f32) / (u32::MAX as f32)
    }

    fn next_signed(&mut self) -> f32 {
        self.next_unit() * 2.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyper_spray_color_tiers_match_slus_202_28_0x121da0() {
        assert_eq!(
            HyperSprayColorTier::from_spray_power(-1),
            HyperSprayColorTier::Purple
        );
        assert_eq!(
            HyperSprayColorTier::from_spray_power(0),
            HyperSprayColorTier::White
        );
        assert_eq!(
            HyperSprayColorTier::from_spray_power(1),
            HyperSprayColorTier::Yellow
        );
        assert_eq!(
            HyperSprayColorTier::from_spray_power(2),
            HyperSprayColorTier::Green
        );

        let green = HyperSprayColorTier::Green.rgb();
        assert!((green[1] - 1.0).abs() < 1e-4);
        assert!((green[0] - 64.0 / 255.0).abs() < 1e-4);
    }

    #[test]
    fn emitter_spawns_advances_and_expires_particles() {
        let mut emitter = HyperSprayEmitter::new();
        emitter.spawn_hyper_spray(
            Vec3::ZERO,
            Vec3::NEG_Z,
            HyperSprayColorTier::Green,
            false,
            true,
            false,
        );
        assert_eq!(emitter.particles().len(), 1);
        let initial_r = emitter.particles()[0].radius_mm;

        emitter.update(0.1);
        assert_eq!(emitter.particles().len(), 1);
        assert!(emitter.particles()[0].radius_mm > initial_r);

        emitter.update(1.0);
        assert!(emitter.particles().is_empty());
    }

    #[test]
    fn sh2_345_hyper_spray_exact_slus_202_28_phases_gravity_and_radius() {
        let mut emitter = HyperSprayEmitter::new();
        emitter.spawn_hyper_spray(
            Vec3::ZERO,
            Vec3::Z,
            HyperSprayColorTier::White,
            false,
            true,
            false,
        );
        let p0 = emitter.particles()[0];
        let total_len = p0.velocity.length();
        // `shBattleAttackByHumanFog` (`0x00121a40:864`) 1275.0 mm ± 50.0 mm per-axis jitter
        assert!((total_len - HYPER_SPRAY_FULL_REACH_MM).abs() < 90.0);
        assert!((p0.lifetime_secs - 14.0 / 30.0).abs() < 1e-6);
        assert_eq!(p0.rotation, 0.0);
        assert_eq!(p0.radius_mm, 0.0);
        assert_eq!(p0.alpha, 0.0);

        // Mid phase 0 (1.5 / 30 s = 0.05 s): frac = 0.5 -> alpha = 0.125, scale = 0.1, no gravity
        emitter.update(0.05);
        let p = emitter.particles()[0];
        assert_eq!(p.phase(), SprayParticlePhase::Expand);
        assert!((p.alpha - 0.125).abs() < 1e-5);
        assert!((p.radius_mm - total_len * 0.25 * 0.1).abs() < 1e-3);
        assert_eq!(p.rotation, 0.0);

        // Phase 1 (5 / 30 s): alpha = 0.25 (`32/128`), downward gravity active (+Y in PS2 Y-down)
        let y_before_p1 = p.position.y;
        emitter.update(3.5 / 30.0);
        let p = emitter.particles()[0];
        assert_eq!(p.phase(), SprayParticlePhase::Linger);
        assert!((p.alpha - HYPER_SPRAY_MAX_ALPHA).abs() < 1e-5);
        // Velocity Y jitter could be slightly negative, but gravity adds +100 * (3.5/30) = +11.67 mm
        let vel_y_contrib =
            (p.velocity.y / total_len) * (total_len * 0.3 / (3.0 / 30.0)) * (3.5 / 30.0);
        assert!((p.position.y - (y_before_p1 + vel_y_contrib + 100.0 * (3.5 / 30.0))).abs() < 1e-2);

        // Phase 2 (10.5 / 30 s -> halfway through 7..14 ticks): alpha = 0.125, scale = 0.6
        emitter.update(5.5 / 30.0);
        let p = emitter.particles()[0];
        assert_eq!(p.phase(), SprayParticlePhase::Dissipate);
        assert!((p.alpha - 0.125).abs() < 1e-5);
        assert!((p.radius_mm - total_len * 0.25 * 0.6).abs() < 1e-2);
    }
}
