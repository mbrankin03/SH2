//! Exact parameter bounds and step sizes from E3 2001 `SLPM_123.45`
//! `GFW/gfw_test/sh2gfw_cameractl.c`.
//!
//! Every constant in this module is cited directly from the unstripped `SLPM_123.45` decompilation.

// === `dbg_fogparm_ctl` (`0x0017cc20`, `sh2gfw_cameractl.c:636-680`) ===

/// Fog near/far distance step in PS2 world mm (`sh2gfw_cameractl.c:661-677`).
pub const ROSETTA_FOG_DIST_STEP_MM: f32 = 5.0;
/// Minimum fog near distance in PS2 world mm (`10.01 < DAT_002a2424`, `sh2gfw_cameractl.c:666`).
pub const ROSETTA_FOG_NEAR_MIN_MM: f32 = 10.01;
/// Maximum fog far distance guard in PS2 world mm (`DAT_002a2420 <= 19995.0`, max `20000.0`,
/// `sh2gfw_cameractl.c:675`).
pub const ROSETTA_FOG_FAR_MAX_MM: f32 = 20_000.0;
/// Fog min/max GS clamp step (`sh2gfw_cameractl.c:642-657`).
pub const ROSETTA_FOG_CLAMP_STEP: f32 = 0.1;
/// Minimum fog min clamp (`0.3 < DAT_002a2428`, `sh2gfw_cameractl.c:651`).
pub const ROSETTA_FOG_CLAMP_MIN: f32 = 0.3;
/// Maximum fog max clamp (`DAT_002a242c < 254.9`, max `255.0`, `sh2gfw_cameractl.c:641`).
pub const ROSETTA_FOG_CLAMP_MAX: f32 = 255.0;

// === `dbg_ambifog_ctl` (`0x0017c4f0`, `sh2gfw_cameractl.c:530-631`) ===

/// Ambient RGB scale step (`DAT_002a2250..258 += ±0.025`, `sh2gfw_cameractl.c:620-628`).
pub const ROSETTA_AMBIENT_SCALE_STEP: f32 = 0.025;
/// Minimum ambient RGB scale (`0.0 <= DAT_002a2250`, `sh2gfw_cameractl.c:619`).
pub const ROSETTA_AMBIENT_SCALE_MIN: f32 = 0.0;
/// Maximum ambient RGB scale (`DAT_002a2250 <= 3.475` + `0.025` = `3.5`, `sh2gfw_cameractl.c:625`).
pub const ROSETTA_AMBIENT_SCALE_MAX: f32 = 3.5;
/// Clear alpha coupling step (`DAT_002a225c += ±1.0`, `sh2gfw_cameractl.c:571-579`).
pub const ROSETTA_CLEAR_ALPHA_STEP: f32 = 1.0;
/// Minimum clear alpha coupling (`-1.0 <= DAT_002a225c`, `sh2gfw_cameractl.c:571`).
pub const ROSETTA_CLEAR_ALPHA_MIN: f32 = -1.0;
/// Maximum clear alpha coupling (`DAT_002a225c <= 254.0`, `sh2gfw_cameractl.c:577`).
pub const ROSETTA_CLEAR_ALPHA_MAX: f32 = 254.0;

// === `dbg_spotL_ctl` (`0x0017be80`, `sh2gfw_cameractl.c:388-525`) ===

/// Spotlight RGB color step (`pfVar1[0..3] += ±0.1`, `sh2gfw_cameractl.c:449-457`).
pub const ROSETTA_SPOT_COLOR_STEP: f32 = 0.1;
/// Spotlight range step (`pfVar1[3] += ±5.0`, `sh2gfw_cameractl.c:438, 445`).
pub const ROSETTA_SPOT_RANGE_STEP_MM: f32 = 5.0;
/// Minimum spotlight range (`6.0`, `sh2gfw_cameractl.c:435`).
pub const ROSETTA_SPOT_RANGE_MIN_MM: f32 = 6.0;
/// Maximum spotlight range (`7995.0`, `sh2gfw_cameractl.c:442`).
pub const ROSETTA_SPOT_RANGE_MAX_MM: f32 = 7_995.0;
/// Spotlight near/far attenuation and position offset step in PS2 world mm
/// (`sh2gfw_cameractl.c:408, 427, 431, 489-509`).
pub const ROSETTA_SPOT_DIST_STEP_MM: f32 = 50.0;
/// Minimum spotlight near attenuation (`50.0 < pfVar1[0xc]`, `sh2gfw_cameractl.c:407`).
pub const ROSETTA_SPOT_NEAR_MIN_MM: f32 = 50.0;
/// Spotlight outer cone half-angle step in radians (`0.013089959` = `0.75°`,
/// `sh2gfw_cameractl.c:418, 515`).
pub const ROSETTA_SPOT_CONE_STEP_RAD: f32 = 0.013_089_959;
/// Minimum spotlight outer cone half-angle in radians (`0.013089959`, `sh2gfw_cameractl.c:514`).
pub const ROSETTA_SPOT_CONE_MIN_RAD: f32 = 0.013_089_959;
/// Maximum spotlight outer cone half-angle in radians (`1.557705` ≈ `89.25°`,
/// `sh2gfw_cameractl.c:415`).
pub const ROSETTA_SPOT_CONE_MAX_RAD: f32 = 1.557_705;
/// Spotlight pitch/yaw step in radians (`0.026179917` = `1.5°`, `sh2gfw_cameractl.c:464-485`).
pub const ROSETTA_SPOT_ROT_STEP_RAD: f32 = 0.026_179_917;
/// Spotlight pitch/yaw limit in radians (`±3.14159`, `sh2gfw_cameractl.c:461-482`).
#[allow(clippy::approx_constant)]
pub const ROSETTA_SPOT_ROT_LIMIT_RAD: f32 = 3.141_59;

// === `dbg_gamma_ctl` (`0x0017da60`, `sh2gfw_cameractl.c:923-997`) ===

/// Active gamma mode value (`DAT_002a24b4 = 3`, `sh2gfw_cameractl.c:928`).
pub const ROSETTA_GAMMA_MODE_ACTIVE: u8 = 3;
/// Minimum gamma channel byte (`1 < DAT_002a24b0..b3`, `sh2gfw_cameractl.c:940-992`).
pub const ROSETTA_GAMMA_BYTE_MIN: u8 = 1;
/// Maximum gamma channel byte (`0xff`, `sh2gfw_cameractl.c:935-982`).
pub const ROSETTA_GAMMA_BYTE_MAX: u8 = 0xff;
/// Neutral PS2 GS gamma channel (`0x80 = 128` -> `1.0x` exposure scale).
pub const ROSETTA_GAMMA_NEUTRAL_BYTE: u8 = 0x80;
