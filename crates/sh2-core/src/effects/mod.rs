//! Core 1:1 PS2 effect simulations (`SH2-79` & `SH2-100`):
//! - [`blood`]: Subtractive Impact Queue blood system (`hh_class_blood_*.c`), hit sprays,
//!   falling drops, 3-stage expanding death pools, bloody footprints (`hh_class_blood_footmark_00.c`),
//!   and optional Persistent Room Decals & Coagulation mode (`SH2-79`).
//! - [`fire_smoke`]: Angela's staircase fire (`stg_hotel_fire.c`, `hh_class_fire_phenomenon_00.c`,
//!   `hh_class_flame_00..03.c`), dark rising smoke (`hh_class_smoke_00.c`), and generic smoke (`ef_smoke.c`).
//! - [`water_rain`]: Flooded corridor ripples (`hh_class_water_pool_00.c`, `hh_class_water_00.c`,
//!   `hh_class_water_common.c`), splashes (`hh_class_water_splash_phenomenon_00.c`), and rain (`ef_rain.c`).
//! - [`combat_fx`]: Brass shell casings (`ef_cartridge.c`), metallic impact sparks (`ef_sparks.c`),
//!   and shattering glass shards (`ef_broken_glass.c`, `hh_class_glass_break_phenomenon_00.c`,
//!   `hh_class_glass_piece_00.c`).

pub mod blood;
pub mod boatmask;
pub mod broken_glass;
pub mod combat_fx;
pub mod creeper_decal;
pub mod fire_smoke;
pub mod forest_water;
pub mod gun_fx;
pub mod indoor_water;
pub mod lake_water;
pub mod lighthouse_beacon;
pub mod water_rain;

pub use blood::{
    blood_color_non_subtractive_rgba_norm, blood_color_subtractive_rgb_norm,
    resolve_blood_size_scale, BloodColorMode, BloodEffectSystem, BloodQuadKind,
    BloodQuadRenderItem, BloodSystemConfig, ImpactDescriptor, ImpactKind, MAX_BLOODY_STEPS,
    MAX_BLOOD_DROPS, MAX_BLOOD_FOOTMARKS, MAX_BLOOD_POOLS, MAX_BLOOD_STAINS,
    SH2EE_BLOOD_SIZE_SCALE,
};
pub use boatmask::{
    boatmask_world_matrix_from_row_major, build_boatmask_grid_mesh, BoatMaskVertex, BOATMASK_DIV_I,
    BOATMASK_DIV_J, BOATMASK_GS_ALPHA_1, BOATMASK_GS_TEST_1_PREFIX, BOATMASK_GS_TEST_1_SUFFIX,
    BOATMASK_RGBA, BOATMASK_SQUARE_STQ, BOATMASK_SQUARE_VERTEX, BOATMASK_SUBCHAR_ID,
    BOATMASK_TEXTURE_FALLBACK_PATH, BOATMASK_TEXTURE_ID, BOATMASK_TEXTURE_PATH,
};
pub use broken_glass::{
    eval_glass_piece_rgba, eval_glass_piece_specular, BrokenGlassBurst, BrokenGlassParticle,
    GlassBreakPhenomenon, GlassBreakSystem, GlassPieceShape, GlassShard,
    BROKEN_GLASS_BASE_HALF_SIZE_MM, BROKEN_GLASS_BASE_RGBA_U8, BROKEN_GLASS_FLASH_ALPHA_ADD,
    BROKEN_GLASS_FLASH_RGB_ADD, BROKEN_GLASS_FLASH_WINDOW_RAD, BROKEN_GLASS_PARTICLE_COUNT,
    BROKEN_GLASS_PHASE1_GRAVITY_MM_S2, BROKEN_GLASS_PHASE2_GRAVITY_MM_S2,
    BROKEN_GLASS_TUMBLE_X_RAD_S, BROKEN_GLASS_TUMBLE_Y_RAD_S, GLASS_BOUNCE_ELASTIC,
    GLASS_BOUNCE_FRICTION, GLASS_BURST_DURATION_S, GLASS_CONE_HALF_ANGLE_RAD, GLASS_GRAVITY_MM_S2,
    GLASS_MAX_SHARDS_PER_BURST, GLASS_PIECE_BASE_RGBA, GLASS_PIECE_HALF_SIZE_MM,
    GLASS_PIECE_SPECULAR_RGBA, GLASS_PIECE_STQ_UVS, GLASS_SETTLE_DPOS_SQ_MM2,
    GLASS_SPAWN_INTERVAL_S, GLASS_SPECULAR_COS_MIN, GLASS_UV_STEP, MAX_ACTIVE_WINDOW_BURSTS,
    MAX_GLASS_BURSTS, MAX_GLASS_SHARDS,
};
pub use combat_fx::{
    ImpactSpark, ImpactSparkSystem, ShellCasing, ShellCasingSystem, ShellWeaponKind,
    SparkFlashLight, EDDIE_REVOLVER_CASING_COUNT,
};
pub use creeper_decal::{
    SquashedCreeperDecal, SquashedCreeperDecalSystem, MAX_SQUASHED_CREEPER_DECALS,
    SQUASHED_CREEPER_HALF_EXTENT_MM, SQUASHED_CREEPER_TEX_FALLBACK_PATH,
    SQUASHED_CREEPER_TEX_INDEX, SQUASHED_CREEPER_TEX_PATH, SQUASHED_CREEPER_Y_OFFSET_MM,
};
pub use fire_smoke::{
    FirePhenomenon, FlameClassKind, FlameEmitter, FlameInitParams, FlameParticle,
    HotelFireDemoEntry, HotelFirePostInfo, SmokeParticle, SmokeSystem, FLAME_00_PARM_TABLE,
    FLAME_GRAVITY_ACCEL_MM_S2, FLAME_UV_QUADRANTS, HOTEL_FIRE_POST_INFO_DEMO,
    HOTEL_FIRE_POST_INFO_NORMAL, SMOKE_00_PARM_TABLE, SMOKE_00_UV_RECTS,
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
pub use gun_fx::{
    efct_decrease_alpha_rate, efct_decrease_alpha_step, gun_fire_color, gun_fire_dir_angles,
    gun_fire_object_size, gun_fire_vane_matrix, gun_smoke_color, gun_smoke_object_size,
    sprite_rot_angle, GunFireEffect, GunFireVane, GunFxSystem, GunFxWeaponKind, GunSmokeEffect,
    EFCT_DEG_TO_RAD, GUN_FIRE_COLOR_INDOOR_GS, GUN_FIRE_COLOR_OUTDOOR_GS,
    GUN_FIRE_FRAME_DURATION_S, GUN_FIRE_JITTER_DEG, GUN_FIRE_UV_RECT, GUN_FIRE_VANE_COUNT,
    GUN_SMOKE_COLOR_INDOOR_GS, GUN_SMOKE_COLOR_OUTDOOR_GS, GUN_SMOKE_EXPAND_PER_LIFETIME_MM,
    GUN_SMOKE_FRAME_COUNT, GUN_SMOKE_FRAME_DURATION_S, GUN_SMOKE_LAYER_COUNT, GUN_SMOKE_LIFETIME_S,
    GUN_SMOKE_UV_TILES,
};
pub use indoor_water::{
    frac_part, hotel_water_override, indoor_water_spec_for_room, indoor_water_specular,
    indoor_water_spotlight_ratio, shoreline_alpha_factor, water_base_uv_offset,
    water_dudv_uv_addition, water_room_profile, HotelWaterOverride, IndoorWaterAreaRect,
    IndoorWaterRoomSpec, StairwellWaterDrainState, WaterRoomProfile, CS_END_LEAVE_LETTER,
    CS_END_REBIRTH_EPILOGUE, INDOOR_WATER_COS_BETA_MIN, LAKE_WATER_CULL_DIST_Z_MM,
    ROOM_APT_W_STAIRCASE_N, ROOM_FINAL_BOSS_RM, ROOM_FOREST_CEMETERY, ROOM_HTL_ALT_BAR,
    ROOM_HTL_ALT_BAR_KITCHEN, ROOM_HTL_ALT_ELEVATOR, ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
    ROOM_HTL_ALT_EMPLOYEE_STAIRS, ROOM_LAB_BOTTOM_C, ROOM_LAB_BOTTOM_E, ROOM_LAB_BOTTOM_F,
    ROOM_LAB_BOTTOM_G, ROOM_LAB_BOTTOM_H, ROOM_LAB_BOTTOM_I, ROOM_STRANGE_AREA_2_B, ROOM_TOWN_EAST,
    ROOM_TOWN_LAKE, WATER_01_COS_BETA_MIN, WATER_01_STRANGE_AREA_2B, WATER_03_04_COS_BETA_MIN,
    WATER_03_LAB_BOTTOM_E, WATER_04_LAB_BOTTOM_I, WATER_06_07_COS_BETA_MIN, WATER_06_LAB_BOTTOM_H,
    WATER_07_LAB_BOTTOM_G, WATER_08_LAB_BOTTOM_F, WATER_09_LAB_BOTTOM_C, WATER_10_FINAL_BOSS,
    WATER_11_HOTEL_BAR, WATER_12_HOTEL_KITCHEN, WATER_13_HOTEL_STAIRS, WATER_14_HOTEL_ELEVATOR,
    WATER_15_HOTEL_HALL_BF, WATER_30_APART_STAIRWELL, WATER_30_COS_BETA_MIN,
    WATER_30_DRAIN_MAX_OFFSET_MM, WATER_30_DRAIN_SPEED_MM_PER_SEC,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_SHORELINE_DEPTH_INDOOR_MM, WATER_WORLD_SCALE,
};
pub use lake_water::{
    TolucaLakeWaterSim, LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_BASE_Y_MM, LAKE_WATER_DELTA_Y_DEMO_MM,
    LAKE_WATER_DELTA_Y_MM, LAKE_WATER_DEMO_CENTER_XZ_MM, LAKE_WATER_GRID_NX, LAKE_WATER_GRID_NZ,
    LAKE_WATER_GRID_SPACING_MM, LAKE_WATER_HALF_EXTENT_MM, LAKE_WATER_LIGHT_ALPHA,
    LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, LAKE_WATER_VANILLA_CULL_Z_MM,
    LAKE_WATER_VERTEX_COUNT, LAKE_WATER_WAVE_INTERVAL_S, LAKE_WATER_WAVE_PRESETS,
};
pub use lighthouse_beacon::{
    evaluate_lighthouse_beacon, project_lighthouse_beacon_quad_ndc, LighthouseBeaconState,
    LIGHTHOUSE_BEACON_ALPHA_BIAS, LIGHTHOUSE_BEACON_BASE_HALF_PX, LIGHTHOUSE_BEACON_BASE_RGB,
    LIGHTHOUSE_BEACON_COLOR_MODULATE2X, LIGHTHOUSE_BEACON_INIT_SCALE, LIGHTHOUSE_BEACON_INNER_FRAC,
    LIGHTHOUSE_BEACON_LEN_EPS, LIGHTHOUSE_BEACON_MAX_ALPHA, LIGHTHOUSE_BEACON_MID_SPAN,
    LIGHTHOUSE_BEACON_OUTER_FRAC, LIGHTHOUSE_BEACON_P0_MM, LIGHTHOUSE_BEACON_P1_MM,
    LIGHTHOUSE_BEACON_ROT_MUL, LIGHTHOUSE_BEACON_SCALE_MUL,
    LIGHTHOUSE_BEACON_TEXTURE_FALLBACK_PATH, LIGHTHOUSE_BEACON_TEXTURE_PATH,
};
pub use water_rain::{
    compute_ps2_rain_alpha, water_footstep_dispatch_for_room, RainDrop, RainDropSystem,
    RainSegment, WaterFootstepDispatch, WaterGrid2D, WaterPoolRipple, WaterPoolSystem,
    WaterSplashDroplet, WaterSplashSystem, WaveElement, MAX_RAIN_DROPS, RAIN_DESPAWN_BELOW_CAM_MM,
    RAIN_DROPS_PER_TASK, RAIN_FALL_SPEED_MM_S, RAIN_PS2_BOTTOM_RGB_U8,
    RAIN_PS2_SPOTLIGHT_BASE_BIAS, RAIN_PS2_SPOTLIGHT_MAX_ALPHA_U8, RAIN_PS2_TOP_RGB_U8,
    RAIN_SH2EE_FLASHLIGHT_COS_45, RAIN_SH2EE_HALF_HEIGHT_MM, RAIN_SH2EE_HALF_WIDTH_MM,
    RAIN_SPAWN_FORWARD_MM, RAIN_SPAWN_Y_OFFSET_MM, RAIN_SPRAY_XZ_SPREAD_MM, RAIN_SPRAY_Y_OFFSET_MM,
    RAIN_STREAK_LEN_MM, RAIN_VOLUME_XZ_MM, RAIN_VOLUME_Y_MM, WATER_20_GRAVITY_HALF_MM_S2,
    WATER_20_MAX_LIFE_SEC, WATER_20_SPIN_RAD_PER_SEC, WATER_20_VEL_SCALE,
    WATER_FOOTSTEP_SPLASH_VEL_MM_S, WATER_POOL_FOOTSTEP_COUNT, WATER_POOL_MOTION_INFO,
    WATER_POOL_RGBA_END, WATER_POOL_RGBA_START, WATER_POOL_SCALE_END, WATER_POOL_UV_GRID,
    WATER_SPLASH_DROPLET_COUNT,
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
