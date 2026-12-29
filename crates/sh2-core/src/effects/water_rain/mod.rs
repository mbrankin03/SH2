//! Flooded Corridors, Rain & Footstep Water Ripples/Splashes (`SH2-100`).
//!
//! Split into cohesive submodules per `AGENTS.md` §2:
//! - `pool_splash`: `hh_class_water_pool_00.c`, `hh_class_water_splash_phenomenon_00.c`,
//!   `hh_class_water_20.c`, and `hh_class_plural_phenomenon_01.c` room-gated dispatch.
//! - `rain_grid`: `hh_class_water_common.c`, `hh_class_water_00.c`, and `ef_rain.c`.

mod pool_splash;
mod rain_grid;

pub use pool_splash::{
    water_footstep_dispatch_for_room, WaterFootstepDispatch, WaterPoolRipple, WaterPoolSystem,
    WaterSplashDroplet, WaterSplashSystem, MAX_WATER_POOL_RIPPLES, MAX_WATER_SPLASH_DROPLETS,
    WATER_20_GRAVITY_HALF_MM_S2, WATER_20_MAX_LIFE_SEC, WATER_20_SPIN_RAD_PER_SEC,
    WATER_20_VEL_SCALE, WATER_FOOTSTEP_SPLASH_VEL_MM_S, WATER_POOL_FOOTSTEP_COUNT,
    WATER_POOL_MOTION_INFO, WATER_POOL_RGBA_END, WATER_POOL_RGBA_START, WATER_POOL_SCALE_END,
    WATER_POOL_UV_GRID, WATER_SPLASH_DROPLET_COUNT,
};
pub use rain_grid::{
    compute_ps2_rain_alpha, RainDrop, RainDropSystem, RainSegment, WaterGrid2D, WaveElement,
    MAX_RAIN_DROPS, RAIN_DESPAWN_BELOW_CAM_MM, RAIN_DROPS_PER_TASK, RAIN_FALL_SPEED_MM_S,
    RAIN_PS2_BOTTOM_RGB_U8, RAIN_PS2_SPOTLIGHT_BASE_BIAS, RAIN_PS2_SPOTLIGHT_MAX_ALPHA_U8,
    RAIN_PS2_TOP_RGB_U8, RAIN_SH2EE_FLASHLIGHT_COS_45, RAIN_SH2EE_HALF_HEIGHT_MM,
    RAIN_SH2EE_HALF_WIDTH_MM, RAIN_SPAWN_FORWARD_MM, RAIN_SPAWN_Y_OFFSET_MM,
    RAIN_SPRAY_XZ_SPREAD_MM, RAIN_SPRAY_Y_OFFSET_MM, RAIN_STREAK_LEN_MM, RAIN_VOLUME_XZ_MM,
    RAIN_VOLUME_Y_MM,
};

#[cfg(test)]
mod tests;
