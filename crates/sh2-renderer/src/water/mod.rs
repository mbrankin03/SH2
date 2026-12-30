//! Toluca Lake, Forest Pond, and Flooded Hotel Basement water rendering subsystem (`SH2-80`, `SH2-104`, `SH2-199`).
//!
//! - `ClassicPs2`: Strict 1:1 Vanilla PS2 water (48×48 Toluca Lake `WaterGridSim`, 52×34 Forest Pond
//!   `ForestPondWaterSim`, `water02.tbn2` Hotel Basement `HH_Class_Water_10..15`).
//! - `EnhancedEdition`: SH2:EE `WaterEnhancement.cpp` DuDv refraction + scrolling caustics +
//!   `HotelWater.cpp` flashlight-off RGB/specular overrides.
//! - `NativeEnhanced`: SH2:EE DuDv + caustics + `HotelWater.cpp` + native depth-buffer shoreline
//!   blending (`400.0` mm exterior / `150.0` mm indoor) + planar reflections / oar ripples.

pub mod boatmask;
pub mod dudv_assets;
pub mod forest_pond;
pub mod indoor_water;
mod pipeline;
mod types;

pub use boatmask::{BoatMaskPipeline, BoatMaskUniforms, GpuBoatMaskVertex};
pub use dudv_assets::{
    generate_procedural_caustics_128_rgba8, generate_procedural_dudv_128_rgba8,
    WaterUtilityTextures, WATER_UTILITY_TEX_SIZE,
};
pub use forest_pond::{ForestPondWaterPipeline, ForestWaterUniforms, ForestWaterVertex};
pub use indoor_water::{
    build_indoor_water_mesh, IndoorWaterPipeline, IndoorWaterUniforms, IndoorWaterVertex,
};
pub use pipeline::LakeWaterPipeline;
pub use types::{
    mirrored_reflection_view_proj, GpuOarRipple, WaterRippleBuffer, WaterUniforms, WaterVertex,
};

use sh2_core::boat::{BOAT_WATER_BASE_OFFSET_PC, BOAT_WORLD_SCALE_MM};

/// Maximum simultaneous oar ripple rings tracked on the GPU.
pub const MAX_OAR_RIPPLES: usize = 8;

/// Planar reflection render target resolution (width/height).
pub const WATER_REFLECTION_SIZE: u32 = 512;

/// `hh_class_water_00.c` `Object_Draw` (`0x0025bd00`): `500.0` mm per grid cell.
pub const WATER_GRID_SPACING_MM: f32 = BOAT_WORLD_SCALE_MM;

/// Default retail PC Toluca Lake water height in mm (`7.38 * 500.0 = 3690.0`, `sh2pc.exe` `0x0053efa0`).
pub const DEFAULT_WATER_HEIGHT_MM: f32 = BOAT_WATER_BASE_OFFSET_PC * BOAT_WORLD_SCALE_MM;
