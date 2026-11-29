//! Core 1:1 PS2 effect simulations (`SH2-79` & `SH2-100`):
//! - [`blood`]: Subtractive Impact Queue blood system (`hh_class_blood_*.c`), hit sprays,
//!   falling drops, 3-stage expanding death pools, bloody footprints (`hh_class_blood_footmark_00.c`),
//!   and optional Persistent Room Decals & Coagulation mode (`SH2-79`).
//! - [`fire_smoke`]: Angela's staircase fire (`stg_hotel_fire.c`, `hh_class_fire_phenomenon_00.c`,
//!   `hh_class_flame_00..03.c`), rising smoke (`ef_smoke.c`), and toggleable native fire embers/light.
//! - [`water_rain`]: Flooded corridor ripples (`hh_class_water_pool_00.c`, `hh_class_water_00.c`,
//!   `hh_class_water_common.c`), splashes (`hh_class_water_splash_phenomenon_00.c`), and rain (`ef_rain.c`).
//! - [`combat_fx`]: Brass shell casings (`ef_cartridge.c`), metallic impact sparks (`ef_sparks.c`),
//!   and shattering glass shards (`ef_broken_glass.c`, `hh_class_glass_break_phenomenon_00.c`,
//!   `hh_class_glass_piece_00.c`).

pub mod blood;
pub mod combat_fx;
pub mod fire_smoke;
pub mod forest_water;
pub mod water_rain;

pub use blood::{
    blood_color_non_subtractive_rgba_norm, blood_color_subtractive_rgb_norm, BloodColorMode,
    BloodEffectSystem, BloodQuadKind, BloodQuadRenderItem, BloodSystemConfig, ImpactDescriptor,
    ImpactKind, MAX_BLOODY_STEPS, MAX_BLOOD_DROPS, MAX_BLOOD_FOOTMARKS, MAX_BLOOD_POOLS,
    MAX_BLOOD_STAINS, SH2EE_BLOOD_SIZE_SCALE,
};
pub use combat_fx::{
    GlassBreakPhenomenon, GlassBreakSystem, GlassShard, ImpactSpark, ImpactSparkSystem,
    ShellCasing, ShellCasingSystem, ShellWeaponKind, SparkFlashLight, GLASS_GRAVITY_MM_S2,
    GLASS_MAX_SHARDS_PER_BURST, GLASS_SPECULAR_COS_MIN, GLASS_UV_STEP, MAX_GLASS_BURSTS,
    MAX_GLASS_SHARDS,
};
pub use fire_smoke::{
    FireEmber, FirePhenomenon, FlameClassKind, FlameEmitter, FlameInitParams, FlameParticle,
    HotelFireDemoEntry, HotelFirePostInfo, SmokeParticle, SmokeSystem, FLAME_00_PARM_TABLE,
    FLAME_02_PARM_TABLE, FLAME_GRAVITY_ACCEL_MM_S2, FLAME_UV_QUADRANTS, HOTEL_FIRE_POST_INFO_DEMO,
    HOTEL_FIRE_POST_INFO_NORMAL,
};
pub use forest_water::{
    ForestPondWaterSim, ForestWaveElement, FOREST_WATER_AMBIENT_ALPHA, FOREST_WATER_AMBIENT_RGB,
    FOREST_WATER_CULL_MIN_X_MM, FOREST_WATER_CULL_MIN_Z_MM, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
    FOREST_WATER_DEG_TO_RAD, FOREST_WATER_GRID_NX, FOREST_WATER_GRID_NZ,
    FOREST_WATER_GRID_SPACING_MM, FOREST_WATER_LIGHT_ALPHA, FOREST_WATER_LIGHT_BASE_RGB,
    FOREST_WATER_LIGHT_DIR, FOREST_WATER_MAX_WAVES, FOREST_WATER_ORIGIN_MM,
    FOREST_WATER_PC_FOG_RGB, FOREST_WATER_PS2_ALPHA_SCALE, FOREST_WATER_SIZE_XZ_MM,
    FOREST_WATER_VERTEX_COUNT, FOREST_WATER_WAVE_AMPLITUDE_MM, FOREST_WATER_WAVE_DISTANCE_MM,
    FOREST_WATER_WAVE_INTERVAL_S, FOREST_WATER_WAVE_LOST_TIME_S, FOREST_WATER_WAVE_OMEGA_DEG_S,
    FOREST_WATER_WAVE_VELOCITY_MM_S,
};
pub use water_rain::{
    RainDrop, RainDropSystem, WaterGrid2D, WaterPoolRipple, WaterPoolSystem, WaterSplashDroplet,
    WaterSplashSystem, WaveElement, MAX_RAIN_DROPS, RAIN_DROPS_PER_TASK, RAIN_FALL_SPEED_MM_S,
    RAIN_STREAK_LEN_MM, WATER_POOL_MOTION_INFO, WATER_POOL_RGBA_END, WATER_POOL_RGBA_START,
    WATER_POOL_SCALE_END, WATER_POOL_UV_GRID,
};

/// Deterministic LCG PRNG matching Team Silent's `shRandI` / `shRandF` usage for particle spawning.
#[derive(Debug, Clone, Copy)]
pub struct FxRng {
    state: u32,
}

impl FxRng {
    /// Creates a new deterministic PRNG from `seed`.
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x1234_5678 } else { seed },
        }
    }

    /// Advances the LCG and returns a 31-bit non-negative integer.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.state >> 1) & 0x7fff_ffff
    }

    /// Returns a uniform float in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (0x8000_0000u32 as f32)
    }

    /// Returns a uniform float in `[min_val, max_val]` (`shSway1f`).
    #[inline]
    pub fn sway(&mut self, min_val: f32, max_val: f32) -> f32 {
        min_val + self.next_f32() * (max_val - min_val)
    }

    /// Returns a centered integer offset `(rand % span) - (span >> 1)` as `f32`
    /// (`hh_class_flame_00.c` `Particle_Initialize` `0x00281110`).
    #[inline]
    pub fn centered_i32(&mut self, span: i32) -> f32 {
        if span <= 1 {
            return 0.0;
        }
        let r = (self.next_u32() as i32) % span;
        (r - (span >> 1)) as f32
    }
}
