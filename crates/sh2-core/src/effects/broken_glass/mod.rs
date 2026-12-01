//! Shattering Glass Systems (`SH2-119` & `SH2-100`).
//!
//! Decomposed into two focused submodules with 1:1 PS2 parity:
//! - [`window_burst`][] — `Effect/ef_broken_glass.c` (`SLUS_202.28` `0x0013a8f0..0x0013bc80`,
//!   `sh2pc.exe` `0x004f23f0..0x004f2c20`) 300-shard window/street-car burst.
//! - [`glass_piece`][] — `Effect2/hh_class_glass_break_phenomenon_00.c` (`0x00258090..0x002581f0`)
//!   & `Effect2/hh_class_glass_piece_00.c` (`0x00258a10..0x002592e0`) 50-shard bouncing pieces.

pub mod glass_piece;
pub mod window_burst;

pub use glass_piece::{
    eval_glass_piece_rgba, eval_glass_piece_specular, GlassBreakPhenomenon, GlassBreakSystem,
    GlassPieceShape, GlassShard, GLASS_BOUNCE_ELASTIC, GLASS_BOUNCE_FRICTION,
    GLASS_BURST_DURATION_S, GLASS_CONE_HALF_ANGLE_RAD, GLASS_GRAVITY_MM_S2,
    GLASS_MAX_SHARDS_PER_BURST, GLASS_PIECE_BASE_RGBA, GLASS_PIECE_HALF_SIZE_MM,
    GLASS_PIECE_SPECULAR_RGBA, GLASS_PIECE_STQ_UVS, GLASS_SETTLE_DPOS_SQ_MM2,
    GLASS_SPAWN_INTERVAL_S, GLASS_SPECULAR_COS_MIN, MAX_GLASS_BURSTS, MAX_GLASS_SHARDS,
};
pub use window_burst::{
    BrokenGlassBurst, BrokenGlassParticle, BROKEN_GLASS_BASE_HALF_SIZE_MM,
    BROKEN_GLASS_BASE_RGBA_U8, BROKEN_GLASS_FLASH_ALPHA_ADD, BROKEN_GLASS_FLASH_RGB_ADD,
    BROKEN_GLASS_FLASH_WINDOW_RAD, BROKEN_GLASS_PARTICLE_COUNT, BROKEN_GLASS_PHASE1_GRAVITY_MM_S2,
    BROKEN_GLASS_PHASE2_GRAVITY_MM_S2, BROKEN_GLASS_TUMBLE_X_RAD_S, BROKEN_GLASS_TUMBLE_Y_RAD_S,
    GLASS_UV_STEP, MAX_ACTIVE_WINDOW_BURSTS,
};
