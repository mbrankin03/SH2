//! Visual lighting effects pipelines (`SH2-81`):
//! - [`lens_flare`]: Additive screen-space 7-sprite halo flares (`lens_flare.tbn2`).
//! - [`spray_mist`]: Alpha-blended 3D billboard clouds for Hyper Spray & Lying Figure mist.

pub mod billboard_fx;
pub mod blood;
pub mod cartridge;
pub mod dust;
pub mod gun_fx;
pub mod lens_flare;
pub mod lighthouse_beacon;
pub mod rain;
pub mod spray_mist;
pub mod vfx_batches;

pub use billboard_fx::{
    BillboardFxPipeline, FxDrawBatches, FxDrawRange, FxTextureSlot, GpuFxQuad,
    FX_TEXTURE_SLOT_COUNT, MAX_GPU_FX_QUADS,
};
pub use blood::{
    blood_pool_specular_mask, blood_quad_corner_uv, BloodEffectPipeline, GpuBloodQuad,
    BLOOD_02_POOL_SPOKE_RADII, MAX_GPU_BLOOD_QUADS,
};
pub use cartridge::{
    append_shell_casing_cylinder_quads, append_single_shell_cylinder_quads,
    evaluate_cartridge_face_rgb, evaluate_cartridge_fog_keep, shell_cylinder_dimensions,
    ShellCasingLighting, CARTRIDGE_BASE_RGB_U8, CARTRIDGE_CYLINDER_SIDES, CARTRIDGE_FACET_DEG_STEP,
    CARTRIDGE_FACE_RGB_STEP_U8,
};
pub use dust::{DustParticlePipeline, GpuDustParticle, MAX_GPU_DUST_PARTICLES};
pub use gun_fx::{
    append_gun_fire_quads, append_gun_fx_quads, gun_fx_gs_rgba_to_norm, gun_smoke_to_quad,
    GUN_FX_ATLAS_FALLBACK_PATH, GUN_FX_ATLAS_PATH, GUN_FX_PS2_GS_ALPHA_ADDITIVE,
    GUN_FX_TEXTURE_SLOT,
};

pub use lens_flare::{
    apply_ps2_lens_flare_smoothing, generate_procedural_lens_flare_rgba,
    project_lens_flare_prism_uvz, GpuLensFlareQuad, LensFlarePipeline, LensFlareSmoother,
    MAX_GPU_LENS_FLARE_QUADS, PC_LENS_FLARE_PRISM_STRIP_OFFSETS_MM,
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM, PS2_LENS_FLARE_FLICKER_FRAMES,
    PS2_LENS_FLARE_SMOOTH_RATE, PS2_LENS_FLARE_Y_ASPECT,
};
pub use rain::{GpuRainSegment, RainParticlePipeline, RainUniforms, MAX_GPU_RAIN_SEGMENTS};
pub use spray_mist::{GpuSprayParticle, SprayMistPipeline, MAX_GPU_SPRAY_PARTICLES};
pub use vfx_batches::{
    append_fire_phenomenon_quads, append_flame_emitter_quads, append_impact_spark_quads,
    append_shell_casing_quads, append_smoke_systems_quads, append_squashed_creeper_quads,
    append_water_pool_quads, append_water_splash_quads, solid_white_fx_slot,
    water_splash_droplet_to_quad, EFFECT2_PS2_GS_ALPHA_STANDARD, FIRE_FX_ATLAS_FALLBACK_PATH,
    FIRE_FX_ATLAS_PATH, SPARK_FX_ATLAS_PATH, WATER_20_ADD_ALPHA_SPOT_OFF,
    WATER_20_ADD_ALPHA_SPOT_ON, WATER_20_ALPHA_END, WATER_20_ALPHA_START, WATER_20_BASE_RGB,
    WATER_20_HALF_SIZE_MM, WATER_20_MOTION_INFO, WATER_20_PS2_GS_ALPHA_ADDITIVE,
    WATER_20_SCALE_END, WATER_20_SCALE_START, WATER_20_UV_RECTS, WATER_POOL_FX_ATLAS_FALLBACK_PATH,
    WATER_POOL_FX_ATLAS_PATH, WATER_POOL_MIN_SPOT_SCALE, WATER_POOL_PC_ALPHA_SCALE,
    WATER_SPLASH_FX_ATLAS_PATH,
};
