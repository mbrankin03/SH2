//! Static LUTs and sprite atlas tables for `Lens/lens_flare.c` (`0x002b63c0..0x002b640c`)
//! and `Lens/kari_lf_draw.c` (`0x002ae0e0..0x002ae2e0`) extracted verbatim from `SLUS_202.28`.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

/// Number of legacy 7-sprite halo entries (`0x0018519c`).
pub const LENS_FLARE_SPRITE_COUNT: usize = 7;

/// Total quads emitted by the full 4-layer PS2 lens flare when `rate > 0.001`:
/// 3 (Layer 1) + 4 (Layer 2 primary) + 12 (Layer 2 secondary) + 6 (Layer 3 ghosts) + 2 (Layer 4) = 27.
pub const LENS_FLARE_4LAYER_QUAD_COUNT: usize = 27;

/// PS2 half-screen horizontal resolution (`512 / 2 = 256.0` px) for converting pixel offsets to NDC.
pub const PS2_LENS_FLARE_HALF_WIDTH_PX: f32 = 256.0;

/// PS2 half-screen vertical resolution (`448 / 2 = 224.0` px) used to normalize `0x002ae1e0`
/// pixel radii into NDC half-heights.
pub const PS2_LENS_FLARE_HALF_HEIGHT_PX: f32 = 224.0;

/// PS2 NTSC pixel aspect multiplier (`512.0 / 448.0`) from `kari_lf_draw.c` (`0x00184bf0`).
pub const PS2_LENS_FLARE_Y_ASPECT: f32 = 512.0 / 448.0;

/// Minimum view-to-light angle (`1.3613569` rad = `78°`, `0x3fae40f1`) for `shLensFlareSetLightSeed`
/// (`0x00187180` line 120) and `angle_tbl_7` (`0x00187500` line 177).
pub const LENS_FLARE_ANGLE_MIN_RAD: f32 = 1.361_356_9;

/// Maximum view-to-light angle (`2.9147` rad = `167°`, `0x403a8a72`) for `angle_tbl_7` (`0x00187500`).
pub const LENS_FLARE_ANGLE_MAX_RAD: f32 = 2.914_7;

/// Minimum distance (`204.8` mm, `0x434ccccd`) for `dist_tbl_7` (`0x00187500` line 175).
pub const LENS_FLARE_DIST_MIN_MM: f32 = 204.8;

/// Maximum distance (`3328.0` mm, `0x45500000`) for `dist_tbl_7` (`0x00187500` line 175).
pub const LENS_FLARE_DIST_MAX_MM: f32 = 3328.0;

/// Maximum target rate clamp (`2.0`) in `shLensFlareMakeEffectTargetRate` (`0x00187500` line 179).
pub const LENS_FLARE_MAX_TARGET_RATE: f32 = 2.0;

/// Brightness/time rate LUT (`rate_tbl_2` @ `SLUS_202.28` `0x002b63c0`).
pub const LENS_FLARE_RATE_TBL: [f32; 2] = [0.0, 1.0];

/// Distance attenuation LUT (`dist_tbl_7` @ `SLUS_202.28` `0x002b63d0`).
pub const LENS_FLARE_DIST_TBL: [f32; 7] = [4.0, 1.3, 0.9, 0.7, 0.5, 0.35, 0.2];

/// Angle attenuation LUT (`angle_tbl_7` @ `SLUS_202.28` `0x002b63f0`).
pub const LENS_FLARE_ANGLE_TBL: [f32; 7] = [0.15, 0.2, 0.25, 0.3, 0.35, 0.5, 1.3];

/// Exact 4 primary starburst ray base angles (`ang_dat_1030` @ `SLUS_202.28` `0x002ae2a0`).
pub const LENS_FLARE_PRIMARY_RAY_ANGLES: [f32; 4] = [-PI, -FRAC_PI_2, 0.0, FRAC_PI_2];

/// Exact 12 secondary twinkling starburst ray base angles (`ang_dat_1042` @ `SLUS_202.28` `0x002ae2b0`).
pub const LENS_FLARE_SECONDARY_RAY_ANGLES: [f32; 12] = [
    -2.932_153_2,
    -2.268_928,
    -FRAC_PI_3,
    -0.872_664_6,
    -0.261_799_4,
    0.349_065_9,
    0.698_131_7,
    1.221_730_6,
    2.129_301_8,
    2.565_634_3,
    2.879_793_4,
    0.0,
];

/// Layer 3 ghost axis positions (`_969` @ `SLUS_202.28` `0x002ae1c0`).
pub const LENS_FLARE_GHOST_POS: [f32; 6] = [0.4, 0.2, -0.3, -0.7, -1.4, -2.2];

/// Layer 3 ghost radii in PS2 pixels (`_970` @ `SLUS_202.28` `0x002ae1e0`).
pub const LENS_FLARE_GHOST_RADIUS_PX: [f32; 6] = [12.0, 10.0, 28.0, 20.0, 20.0, 58.0];

/// Layer 3 ghost texture atlas indices (`_971` @ `SLUS_202.28` `0x002ae200`).
pub const LENS_FLARE_GHOST_TEXIDX: [usize; 6] = [3, 2, 2, 3, 2, 3];

/// Layer 3 ghost RGB tints (`_973` @ `SLUS_202.28` `0x002ae230`).
pub const LENS_FLARE_GHOST_RGB_U8: [[u8; 3]; 6] = [
    [72, 48, 72],
    [40, 44, 44],
    [40, 46, 40],
    [36, 36, 36],
    [40, 40, 32],
    [64, 48, 40],
];

/// Exact atlas UV rectangles `[u_min, v_min, u_max, v_max]` from `_968` (`SLUS_202.28` `0x002ae0e0`)
/// in `lens_flare.tbn2` (`128×128`).
pub const LENS_FLARE_ATLAS_UVS: [[f32; 4]; 5] = [
    [0.0, 0.0, 0.5, 0.5],
    [0.5, 0.0, 1.0, 0.5],
    [0.25, 0.5, 0.625, 1.0],
    [0.625, 0.5, 1.0, 1.0],
    [7.0 / 128.0, 71.0 / 128.0, 0.25, 1.0],
];

/// Static UV rectangle, axis position, pixel radius, and RGB base tint for one of the 7 halo
/// sprites in `lens_flare.tbn2` (`SLUS_202.28` `0x002ae0e0`, `0x002ae1c0`, `0x002ae1e0`, `0x002ae230`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensFlareSpriteSpec {
    /// Minimum `(u, v)` in `lens_flare.tbn2` (`0x002ae0e0`).
    pub uv_min: [f32; 2],
    /// Maximum `(u, v)` in `lens_flare.tbn2` (`0x002ae0e0`).
    pub uv_max: [f32; 2],
    /// Base PS2 RGB tint (`0..255` from `0x002ae230`, normalized to `0.0..1.0`).
    pub color_rgb: [f32; 3],
    /// Axis multiplier from `SLUS_202.28` `0x002ae1c0` (`[0.4, 0.2, -0.3, -0.7, -1.4, -2.2, -2.5]`).
    pub axis_t: f32,
    /// Sprite radius in PS2 screen pixels from `SLUS_202.28` `0x002ae1e0` (`[12, 10, 28, 20, 20, 58, 50]`).
    pub radius_px: f32,
}

/// Exact 7-sprite `lens_flare.tbn2` table extracted verbatim from `SLUS_202.28`.
pub const LENS_FLARE_SPRITES: [LensFlareSpriteSpec; LENS_FLARE_SPRITE_COUNT] = [
    LensFlareSpriteSpec {
        uv_min: [0.0, 0.0],
        uv_max: [0.5, 0.5],
        color_rgb: [72.0 / 255.0, 48.0 / 255.0, 72.0 / 255.0],
        axis_t: 0.4,
        radius_px: 12.0,
    },
    LensFlareSpriteSpec {
        uv_min: [0.5, 0.0],
        uv_max: [1.0, 0.5],
        color_rgb: [40.0 / 255.0, 44.0 / 255.0, 44.0 / 255.0],
        axis_t: 0.2,
        radius_px: 10.0,
    },
    LensFlareSpriteSpec {
        uv_min: [0.25, 0.5],
        uv_max: [0.625, 1.0],
        color_rgb: [40.0 / 255.0, 46.0 / 255.0, 40.0 / 255.0],
        axis_t: -0.3,
        radius_px: 28.0,
    },
    LensFlareSpriteSpec {
        uv_min: [0.625, 0.5],
        uv_max: [1.0, 1.0],
        color_rgb: [36.0 / 255.0, 36.0 / 255.0, 36.0 / 255.0],
        axis_t: -0.7,
        radius_px: 20.0,
    },
    LensFlareSpriteSpec {
        uv_min: [7.0 / 128.0, 71.0 / 128.0],
        uv_max: [0.25, 1.0],
        color_rgb: [40.0 / 255.0, 40.0 / 255.0, 32.0 / 255.0],
        axis_t: -1.4,
        radius_px: 20.0,
    },
    LensFlareSpriteSpec {
        uv_min: [7.0 / 128.0, 71.0 / 128.0],
        uv_max: [0.25, 1.0],
        color_rgb: [64.0 / 255.0, 48.0 / 255.0, 40.0 / 255.0],
        axis_t: -2.2,
        radius_px: 58.0,
    },
    LensFlareSpriteSpec {
        uv_min: [0.0, 0.5],
        uv_max: [0.25, 1.0],
        color_rgb: [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0],
        axis_t: -2.5,
        radius_px: 50.0,
    },
];
