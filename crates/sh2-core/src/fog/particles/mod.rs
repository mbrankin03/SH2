//! 1:1 PS2/PC localized 3D proximity fog particle simulation (`SH2-32`).
//!
//! # Ground Truth Citations (`SLUS_202.28` & `sh2pc.exe`)
//! - `fogSetEnvironment` (`SLUS_202.28` `0x00168dd0`, `Fog/fog.c:213-327`) & `FUN_00488f40` (`sh2pc.exe` `0x00488f40`)
//! - `fogInitWind` (`0x00169330`) & `fogChangeWind` (`0x00169380` / `FUN_00487c40` `0x00487c40`)
//! - `fogInitParticle` (`0x00169d90`) & `fog_init_part_sub` (`0x00169e30` / `FUN_004858a0` `0x004858a0`)
//! - `fogMoveParticle` (`0x0016a540` / `FUN_00489100` `0x00489100`)
//! - `fog_part_grid` (`0x0016b230` / `FUN_00486260` `0x00486260`): 8×8×8 density-gradient repulsion
//!   scaled by `grid_repulsion / part_num` + `vel *= 0.9` damping
//! - `fog_part_obj` (`0x0016b780` / `FUN_004868c0` `0x004868c0`): radial parting around James
//! - `fog_part_alp` (`0x0016b9a0` / `FUN_00486c30` `0x00486c30`): spring-damped alpha with `shSway1f`
//! - `fog_part_clamp` (`0x0016ba50` / `FUN_00486d10` `0x00486d10`): toroidal wrap with X/Z flip & `300.0 mm` border fades
//! - SH2:EE `RunFogSpeed` (`Patches/FogAdjustments.cpp:238-306`, `sh2pc.exe` `0x0048683D`):
//!   replaces ONLY `FogEnv +0x14` (`grid_repulsion_f14`) inside `fog_part_grid`; NEVER scales `dt_scale` or wind.

use crate::cutscene::{OBSERVATION_DECK_FOG_BORDER_WIDTH, OBSERVATION_DECK_FOG_PARTICLE_MAX};

use super::constants::{
    PS2_DEFAULT_FOG_ENV_ALPHA_U8, PS2_DEFAULT_FOG_ENV_SUBDIV, PS2_DEFAULT_FOG_HEIGHT_BAND_MM,
    PS2_DEFAULT_FOG_PARTICLE_COUNT, PS2_DEFAULT_FOG_PARTICLE_SIZE_MM,
    PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM, PS2_FOG_BORDER_FADE_MM,
};
use super::wind::{FogWindState, Ps2FogRng};

mod step;
#[cfg(test)]
mod tests;

/// Exact 8×8×8 density grid cell count (`0x200 = 512`, `fogInitWind` `0x00169330`, `fog_part_grid` `0x0016b230`).
const FOG_GRID_CELLS: usize = 512;

/// Inverse of `PS2_FOG_BORDER_FADE_MM` (`1.0 / 300.0 = 0.0033333334`, `FUN_00486d10` `0x00486d10`).
const INV_FOG_BORDER_FADE_MM: f32 = 1.0 / PS2_FOG_BORDER_FADE_MM;

/// Maximum PS2 particle raw alpha (`127.0`, `FUN_00486c30` `sh2pc_00480000.c:4123,4135-4136`).
const FOG_ALPHA_RAW_MAX: f32 = 127.0;

/// Spring stiffness in `fog_part_alp` (`0.01`, `FUN_00486c30` `sh2pc_00480000.c:4127`).
const FOG_ALPHA_SPRING_K: f32 = 0.01;

/// Alpha velocity damping in `fog_part_alp` (`0.9`, `FUN_00486c30` `sh2pc_00480000.c:4127`).
const FOG_ALPHA_VEL_DAMPING: f32 = 0.9;

/// `shSway1f` bias in `fog_part_alp` (`0x3ca3d70a = 0.02`, `FUN_00486c30` `sh2pc_00480000.c:4125`).
const FOG_ALPHA_SWAY_BIAS: f32 = 0.02;

/// `shSway1f` amplitude scale in `fog_part_alp` (`-1.0 / 32.0 = -0.03125`, `fogSetEnvironment`
/// `Fog/fog.c:307`, `FUN_00486c30` `sh2pc_00480000.c:4125`).
const FOG_ALPHA_SWAY_SCALE: f32 = -0.031_25;

/// Outgoing velocity damping factor in `fog_part_obj` (`0.1`, `FUN_004868c0` `sh2pc_00480000.c:4016`).
const FOG_OBJ_OUTGOING_DAMPING: f32 = 0.1;

/// Anchor teleport distance threshold triggering re-init (`30000.0 mm`, `fogMoveParticle` `Fog/fog.c:1081`).
const FOG_TELEPORT_REINIT_DIST_MM: f32 = 30_000.0;

/// Active `.fcl` `FogEnv` environment parameters (`fogSetEnvironment` `0x00168dd0`,
/// `fog_defset_data` @ `0x002ab530` in `SLUS_202.28`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogEnvParams {
    /// Particle count (`+0x00`, default `500` from `fog_defset_data`).
    pub part_num: usize,
    /// Horizontal X volume half-extent in PS2 mm (`+0x02`, or `24500.0` for SH2:EE Observation Deck).
    pub range_x_mm: f32,
    /// Horizontal Z volume half-extent / canonical `.fcl` `area` in PS2 mm (`+0x02`, default `2000.0`).
    pub range_z_mm: f32,
    /// Billboard half-size/radius in PS2 mm (`+0x04`, default `300.0`).
    pub size_mm: f32,
    /// Wall/object soft boundary thickness in PS2 mm (`+0x06`, default `100.0`).
    pub soft_thickness_mm: f32,
    /// Fixed floor/anchor Y in PS2 mm (`+0x08`, default `0.0`).
    pub y_fix_mm: f32,
    /// Altitude fade upper Y threshold in PS2 mm when `flags & 0x01 != 0` (`+0x0a`).
    pub alt_fade_y_mm: f32,
    /// Altitude fade span in PS2 mm when `flags & 0x01 != 0` (`+0x0c`).
    pub alt_fade_span_mm: f32,
    /// Y threshold above which target alpha boosts to `127.0` (`+0x0e`, default `10000.0`).
    pub alpha_boost_y_mm: f32,
    /// Wind preset type `0..=0x12` (`+0x10`, default `0`).
    pub wind_type: u8,
    /// Environment bitflags (`+0x11`, default `0`).
    pub flags: u8,
    /// Vertical subdivision shift (`+0x12`, default `1`).
    pub subdiv: u8,
    /// Base particle alpha byte (`+0x13`, default `0x10 = 16`).
    pub alpha_u8: u8,
    /// `fog_part_grid` density-gradient repulsion strength (`+0x14`, default `2.0`).
    pub grid_repulsion: f32,
}

impl Default for FogEnvParams {
    fn default() -> Self {
        Self {
            part_num: PS2_DEFAULT_FOG_PARTICLE_COUNT,
            range_x_mm: PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            range_z_mm: PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            size_mm: PS2_DEFAULT_FOG_PARTICLE_SIZE_MM,
            soft_thickness_mm: PS2_DEFAULT_FOG_HEIGHT_BAND_MM,
            y_fix_mm: 0.0,
            alt_fade_y_mm: 0.0,
            alt_fade_span_mm: 0.0,
            alpha_boost_y_mm: 10_000.0,
            wind_type: 0,
            flags: 0,
            subdiv: PS2_DEFAULT_FOG_ENV_SUBDIV,
            alpha_u8: PS2_DEFAULT_FOG_ENV_ALPHA_U8,
            grid_repulsion: 2.0,
        }
    }
}

/// Single localized 3D proximity fog particle (`fwork` 96-byte `0x60` entry in `SLUS_202.28`
/// `fogInitParticle` `0x00169d90`, `fogMoveParticle` `0x0016a540`, `sh2pc.exe` `FUN_004858a0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogParticle {
    /// Local offset relative to `anchor_world` in PS2 mm `(x, y, z)`.
    pub local_pos: [f32; 3],
    /// Particle velocity in PS2 mm per 60 Hz frame `(vx, vy, vz)` (`unaff_ESI[4..7]`).
    pub velocity: [f32; 3],
    /// Per-particle grid-gradient sample jitter in `[-0.5, +0.5)` (`unaff_ESI[8..11]`).
    pub grid_jitter: [f32; 3],
    /// Billboard quad half-size in PS2 mm (`FogEnv +0x04`).
    pub radius_mm: f32,
    /// Unclamped spring-damped alpha in `0.0..=127.0` (`unaff_ESI[0x14]`, `fog_part_alp`).
    pub alpha_raw: f32,
    /// Alpha spring velocity (`unaff_ESI[0x15]`, `fog_part_alp`).
    pub alpha_vel: f32,
    /// Border-faded raw PS2/PC particle alpha in `0.0..=127.0` (`unaff_ESI[0x12]` / `+0x48`,
    /// written by `fog_part_clamp` `0x0016ba50` / `FUN_00486d10:4253` and consumed directly by
    /// `fogMakePacket` `0x0016bb70` / `FUN_004896e0:5684` without re-scaling by live `env.alpha_u8`).
    pub clamped_alpha_raw: f32,
    /// Evaluated normalized border-faded alpha in `0.0..=1.0` (`clamped_alpha / base_alpha`).
    pub alpha: f32,
    /// Collision hit counter (`unaff_ESI[0x16]`, `fog_part_obj`).
    pub hit_count: i32,
    /// Fade-out flag (`unaff_ESI[0x17]`, `fogMoveParticle`).
    pub fading_out: bool,
}

/// Wraps a coordinate into `[-half_extent, +half_extent]`, returning `(wrapped_value, odd_wrap_count)`
/// so X/Z wraps can flip the orthogonal axis (`fog_part_clamp` `0x0016ba50` / `FUN_00486d10` `0x00486d10`).
#[inline]
fn wrap_symmetric_with_parity(val: f32, half_extent: f32) -> (f32, bool) {
    let span = 2.0 * half_extent;
    if val >= -half_extent && val <= half_extent {
        return (val, false);
    }
    let shifted = val + half_extent;
    let wraps = shifted.div_euclid(span) as i64;
    let wrapped = shifted.rem_euclid(span) - half_extent;
    (wrapped, (wraps & 1) != 0)
}

/// Wraps a vertical local Y coordinate according to `subdiv` (`FUN_00486d10` `sh2pc_00480000.c:4172-4205`).
/// Returns `(wrapped_y, reset_alpha)` where `reset_alpha` is `true` on upper-bound wrap (`> 0.0` or `> area`).
#[inline]
fn wrap_vertical_ps2(val: f32, area_mm: f32, subdiv: u8) -> (f32, bool) {
    if subdiv == 0 {
        if val < -area_mm {
            let span = 2.0 * area_mm;
            let shifted = val + area_mm;
            (shifted.rem_euclid(span) - area_mm, false)
        } else if val > area_mm {
            let span = 2.0 * area_mm;
            let shifted = val + area_mm;
            (shifted.rem_euclid(span) - area_mm, true)
        } else {
            (val, false)
        }
    } else {
        let y_span = (2.0 * area_mm) / ((1u32 << (subdiv & 0x1f)) as f32);
        if val < -y_span {
            let shifted = val + y_span;
            (shifted.rem_euclid(y_span) - y_span, false)
        } else if val > 0.0 {
            let shifted = val + y_span;
            (shifted.rem_euclid(y_span) - y_span, true)
        } else {
            (val, false)
        }
    }
}

/// Deterministic 1:1 PS2/PC localized 3D proximity fog particle volume.
///
/// Mirrors `fogInitParticle` (`0x00169d90`), `fogMoveParticle` (`0x0016a540`),
/// `fogChangeWind` (`0x00169380`), `fog_part_grid` (`0x0016b230` / `FUN_00486260`),
/// `fog_part_obj` (`0x0016b780` / `FUN_004868c0`), `fog_part_alp` (`0x0016b9a0` / `FUN_00486c30`),
/// and `fog_part_clamp` (`0x0016ba50` / `FUN_00486d10`).
#[derive(Debug, Clone)]
pub struct FogParticleVolume {
    particles: Vec<FogParticle>,
    anchor_world: [f32; 3],
    prev_player_world: Option<[f32; 3]>,
    env: FogEnvParams,
    wind: FogWindState,
    rng: Ps2FogRng,
    /// Previous frame 8×8×8 density grid (`DAT_01f60f20` / `0x0057bd50`, initialized to `1.0`).
    grid_prev: [f32; FOG_GRID_CELLS],
    /// Current frame 8×8×8 density grid (`DAT_01f61720` / `0x70000800`).
    grid_curr: [f32; FOG_GRID_CELLS],
    /// Smoothly integrated world-space UV drift `[drift_u, drift_v]` in `[0.0, 1.0)` for
    /// `ModernVolumetric` fog, accumulated per frame at `wind.xz * (dt_scale * 0.005 * 0.25)`
    /// (`fog_view_screen_fog` `0x0016c1c0`) so `fogChangeWind` rotations never snap UVs.
    volumetric_wind_drift: [f32; 2],
    /// When `true` (SH2:EE ultrawide Observation Deck `ob01` fix, `ObservationDeckFogFix.cpp`),
    /// horizontal X wrapping and XZ border alpha fade use `observation_deck_fog_bounds_x`,
    /// `observation_deck_wrap_particle_x`, and `observation_deck_border_alpha_factor` inside
    /// [`Self::step_ps2`]. Always `false` in strict Vanilla PS2 mode.
    observation_deck_ultrawide_x: bool,
}

impl FogParticleVolume {
    /// Creates a deterministic particle volume initialized directly from a `.fcl` [`FogEnvParams`]
    /// preset, matching `SLUS_202.28` `fogInit` (`0x001687d0`, `Fog/fog.c:65-68`) where
    /// `fogSetAreaEnvironment()` runs before `fogInitScreen()` / `fogInitParticle()`.
    #[must_use]
    pub fn from_env(mut env: FogEnvParams) -> Self {
        env.part_num = env.part_num.min(OBSERVATION_DECK_FOG_PARTICLE_MAX);
        env.range_x_mm = env.range_x_mm.max(OBSERVATION_DECK_FOG_BORDER_WIDTH + 1.0);
        env.range_z_mm = env.range_z_mm.max(OBSERVATION_DECK_FOG_BORDER_WIDTH + 1.0);

        let mut rng = Ps2FogRng::new(0x51A2_F061);
        let mut wind = FogWindState::default();
        wind.init_wind(env.wind_type, &mut rng);

        let mut vol = Self {
            particles: Vec::with_capacity(env.part_num),
            anchor_world: [0.0, 0.0, 0.0],
            prev_player_world: None,
            env,
            wind,
            rng,
            grid_prev: [1.0; FOG_GRID_CELLS],
            grid_curr: [0.0; FOG_GRID_CELLS],
            volumetric_wind_drift: [0.0, 0.0],
            observation_deck_ultrawide_x: false,
        };
        vol.init_particles();
        vol
    }

    /// Creates a deterministic particle volume populated with `count` sprites inside
    /// `[-range_x_mm, +range_x_mm] × y_band × [-range_z_mm, +range_z_mm]`.
    #[must_use]
    pub fn new(count: usize, range_x_mm: f32, range_z_mm: f32) -> Self {
        Self::from_env(FogEnvParams {
            part_num: count,
            range_x_mm,
            range_z_mm,
            ..FogEnvParams::default()
        })
    }

    /// Spawns a single particle inside the active `self.env` volume with the specified initial raw
    /// alpha (`base_alpha` for `fog_init_part_sub` `0x00169e30` / `FUN_004858a0:3302-3307`, or
    /// `0.0` for incremental `fogSetPartNum` `0x0016c450` / `FUN_00487550:4436-4440`).
    fn spawn_particle(&mut self, initial_alpha: f32) -> FogParticle {
        let rx = self.env.range_x_mm;
        let rz = self.env.range_z_mm;
        let y_span = if self.env.subdiv == 0 {
            rz
        } else {
            (2.0 * rz) / ((1u32 << (self.env.subdiv & 0x1f)) as f32)
        };
        let pos_rand = self.rng.rand_v_scale(1.0);
        let x = pos_rand[0] * rx;
        let y = if self.env.subdiv == 0 {
            pos_rand[1] * rz
        } else {
            // `FUN_004858a0:3290-3291`: negative `|y|` in `[-y_span, 0.0]`
            -pos_rand[1].abs() * y_span
        };
        let z = pos_rand[2] * rz;
        let vel = self.rng.rand_v_scale(1.0);
        let jitter = self.rng.rand_v_scale(0.5);
        let base_alpha = f32::from(self.env.alpha_u8);
        FogParticle {
            local_pos: [x, y, z],
            velocity: vel,
            grid_jitter: jitter,
            radius_mm: self.env.size_mm,
            alpha_raw: initial_alpha,
            alpha_vel: 0.0,
            clamped_alpha_raw: initial_alpha,
            alpha: if base_alpha > 0.0 {
                (initial_alpha / base_alpha).clamp(0.0, 1.0)
            } else {
                0.0
            },
            hit_count: 0,
            fading_out: false,
        }
    }

    /// Initializes all `env.part_num` particles (`fog_init_part_sub` `0x00169e30` / `FUN_004858a0` `0x004858a0`).
    fn init_particles(&mut self) {
        self.particles.clear();
        let count = self.env.part_num.min(OBSERVATION_DECK_FOG_PARTICLE_MAX);
        let base_alpha = f32::from(self.env.alpha_u8);
        for _ in 0..count {
            let p = self.spawn_particle(base_alpha);
            self.particles.push(p);
        }
    }

    /// Reconfigures particle count and volume extents when switching rooms.
    pub fn reconfigure(&mut self, count: usize, range_x_mm: f32, range_z_mm: f32) {
        let clamped_count = count.min(OBSERVATION_DECK_FOG_PARTICLE_MAX);
        let rx = range_x_mm.max(OBSERVATION_DECK_FOG_BORDER_WIDTH + 1.0);
        let rz = range_z_mm.max(OBSERVATION_DECK_FOG_BORDER_WIDTH + 1.0);
        if self.particles.len() != clamped_count
            || (self.env.range_x_mm - rx).abs() > 1.0
            || (self.env.range_z_mm - rz).abs() > 1.0
        {
            self.env.part_num = clamped_count;
            self.env.range_x_mm = rx;
            self.env.range_z_mm = rz;
            self.init_particles();
        }
    }

    /// Applies an active `.fcl` `FogEnvParams` preset (`fogSetEnvironment` `0x00168dd0`,
    /// `FUN_00488f40` `0x00488f40`) and incremental `fogSetPartNum` (`0x0016c450`, `FUN_00487550`
    /// `0x00487550`).
    ///
    /// Automatically triggers `fogChangeWind` when `wind_type` changes (or `fogInitWind` when
    /// `reset_wind_on_type_change` is `true`, e.g., Observation Deck stage 5), updates particle
    /// count incrementally without wiping existing particles, and ONLY re-initializes all particles
    /// (`fogInitParticle` `0x00169d90`) when `area` expands by `> 2000.0 mm` (`Fog/fog.c:240,322-324`,
    /// `sh2pc_00480000.c:5144,5179-5181`).
    pub fn set_environment(&mut self, mut next: FogEnvParams, reset_wind_on_type_change: bool) {
        next.part_num = next.part_num.min(OBSERVATION_DECK_FOG_PARTICLE_MAX);
        let (_, ob_max_x) = crate::cutscene::observation_deck_fog_bounds_x();
        self.observation_deck_ultrawide_x =
            reset_wind_on_type_change && (next.range_x_mm - ob_max_x).abs() < 1.0;
        if self.observation_deck_ultrawide_x {
            next.range_x_mm = ob_max_x;
        }
        next.range_x_mm = next.range_x_mm.max(OBSERVATION_DECK_FOG_BORDER_WIDTH + 1.0);
        next.range_z_mm = next.range_z_mm.max(OBSERVATION_DECK_FOG_BORDER_WIDTH + 1.0);

        let area_expanded = next.range_z_mm > self.env.range_z_mm + 2000.0
            || next.range_x_mm > self.env.range_x_mm + 2000.0;
        let wind_changed = next.wind_type != self.env.wind_type;

        self.env = next;

        if wind_changed {
            if reset_wind_on_type_change {
                self.wind.init_wind(next.wind_type, &mut self.rng);
                self.grid_prev.fill(1.0);
            } else {
                self.wind.change_wind(next.wind_type, &mut self.rng);
            }
            for p in &mut self.particles {
                p.grid_jitter = self.rng.rand_v_scale(0.5);
            }
        }

        if area_expanded {
            self.init_particles();
        } else {
            // Exact `fogSetPartNum` (`0x0016c450`, `Fog/fog.c:2733-2755`) / `FUN_00487550`
            // (`0x00487550`, `sh2pc_00480000.c:4417-4446`): preserve existing particles on
            // shrink/grow instead of wiping the whole volume.
            if next.part_num < self.particles.len() {
                self.particles.truncate(next.part_num);
            } else if next.part_num > self.particles.len() {
                let to_add = next.part_num - self.particles.len();
                for _ in 0..to_add {
                    let spawned = self.spawn_particle(0.0);
                    self.particles.push(spawned);
                }
            }
            for p in &mut self.particles {
                p.radius_mm = next.size_mm;
            }
        }
    }

    /// Returns the active [`FogEnvParams`].
    #[must_use]
    pub const fn env(&self) -> &FogEnvParams {
        &self.env
    }

    /// Returns the live PS2 wind acceleration vector in mm/frame² (`_DAT_005814b0` / `_DAT_01f7a620`,
    /// unscaled by `FogSpeedFix`).
    #[must_use]
    pub const fn wind_vec(&self) -> [f32; 3] {
        self.wind.wind_vec
    }

    /// Returns the smoothly integrated `[drift_u, drift_v]` UV offset in `[0.0, 1.0)` for
    /// `ModernVolumetric` fog, accumulated per frame from the live unscaled wind vector.
    #[must_use]
    pub const fn volumetric_wind_drift(&self) -> [f32; 2] {
        self.volumetric_wind_drift
    }

    /// Returns the live [`FogWindState`] (for inspection and deterministic unit testing).
    #[must_use]
    pub const fn wind_state(&self) -> &FogWindState {
        &self.wind
    }

    /// Explicitly sets the wind acceleration vector in PS2 mm/frame² (used by deterministic tests).
    pub fn set_wind_accel_per_frame(&mut self, wind_mm_per_frame2: [f32; 3]) {
        self.wind.wind_vec = wind_mm_per_frame2;
    }

    /// Returns the immutable slice of localized particles.
    #[must_use]
    pub fn particles(&self) -> &[FogParticle] {
        &self.particles
    }

    /// Returns the current world-space anchor `(x, y, z)` in PS2 mm.
    #[must_use]
    pub const fn anchor_world(&self) -> [f32; 3] {
        self.anchor_world
    }
}
