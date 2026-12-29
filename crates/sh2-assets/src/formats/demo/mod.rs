//! Safe binary parser and state evaluator for Silent Hill 2 Cutscene Scripts (`.dds`, `Event/demoview.c`).
//!
//! # Ground Truth & Format Architecture
//! Verified against:
//! - **Primary Ground Truth**: PS2 Debug Prototype ELF (`SLUS_202.28`, DWARF compile unit `Event/demoview.c`:
//!   `DdsReadShort` `0x001b0d80`, `DdsReadFloat2` `0x001b0dd0`, `DdsReadFloat4` `0x001b0e70`,
//!   `DramaDemoInit` `0x001b1130`, `DdsPlay` `0x001b1980`, `DdsPlayKey` `0x001b2680`,
//!   `DdsPlayCamera` `0x001b2760`, `DdsPlayLight` `0x001b29d0`, `DdsPlayCharacter` `0x001b2d90`,
//!   `DramaDemoSkipLast` `0x001b2f10`, `RotationToInterest` `0x001b3280`).
//! - **Secondary Ground Truth**: Retail PC binary (`sh2pc.exe` NA v1.0: `0x49fbb0..0x4a2670`) and all
//!   130 retail `.dds` cutscene scripts across `data/demo/` and `data/demo2/`.
//!
//! ### `.dds` Header Layout (`25 + 16 * n_chars` bytes)
//! | Offset | Type | Field | Description |
//! |--------|------|-------|-------------|
//! | `0x00` | `[u8; 4]` | `magic` | `"dds\0"` (`[0x64, 0x64, 0x73, 0x00]`) |
//! | `0x04` | `f32` | `version_a` | `0.61f` (`f6 28 1c 3f`) |
//! | `0x08` | `f32` | `version_b` | `0.61f` (`f6 28 1c 3f`) |
//! | `0x0C` | `u32` | `reserved_0c` | `0` |
//! | `0x10` | `i16` | `total_frames` | Total duration in 30 FPS frames |
//! | `0x12` | `i16` | `total_objects` | Total animated objects in scene |
//! | `0x14` | `u8` | `point_lights` | Number of character point/omni lights |
//! | `0x15` | `u8` | `spot_lights` | Number of spot lights |
//! | `0x16` | `u8` | `inf_lights` | Number of parallel/directional lights |
//! | `0x17` | `u8` | `pad_17` | Reserved (`0`) |
//! | `0x18` | `u8` | `n_characters` | Number of actor/prop nodes (`0..=7`) |
//! | `0x19` | `[u8; 16] * n_characters` | `char_names` | 16-byte null-padded ASCII actor node names |

mod evaluator;
mod parser;

pub use evaluator::{DemoDdsEvaluator, DemoKeyframeState, DemoLightState};
pub use parser::parse_demo_dds;

/// `.dds` cutscene script header magic (`"dds\0"`).
pub const DEMO_DDS_MAGIC: [u8; 4] = *b"dds\0";

/// Maximum number of actor/prop nodes in a cutscene (`DEMO_MAX_CHARS = 8`).
pub const DEMO_MAX_CHARS: usize = 8;

/// Maximum number of dynamic lights in a cutscene (`DEMO_MAX_LIGHTS = 16`, `piano_lau.dds` has 16).
pub const DEMO_MAX_LIGHTS: usize = 16;

/// PS2 vertical screen height (`448.0`) used to convert projection distance `scr_z` to vertical FOV.
pub const DEMO_SCREEN_SY: f32 = 448.0;

/// Retail `DdsPlay` camera projection scale factor (`0x6b06ac` in `sh2pc.exe` = `1.14702`).
pub const DEMO_SCR_Z_SCALE: f32 = 1.147_02;

/// Defensive lower floor (`50.0`) below which degenerate `camera_plane` values fall back to
/// [`DEMO_SCREEN_SY`] (`448.0`).
///
/// Distinct from the binary fallback itself: `SLUS_202.28` `vcSetProjectionValue` (`0x0019db80`,
/// `0x0019db98` `448.0f`) checks `param_1 == 0.0` only (`view/vc_main.c:4104`); `50.0` is a
/// defensive `non-binary` floor preserved from the prior `demo/widescreen.rs` implementation.
pub const MIN_VALID_SCR_Z: f32 = 50.0;

/// Computes the unzoomed 1:1 PS2/PC projection focal distance `camera_plane * DEMO_SCR_Z_SCALE * scale`
/// (`DdsPlay` in `SLUS_202.28` `0x001b1980` `Event/demoview.c`, `sh2pc.exe` `0x004a17b1` /
/// `0x006b06ac`), normalizing non-finite or non-positive `demo_fov_scale` to `1.0`.
#[inline]
pub fn raw_demo_scr_z(camera_plane: f32, demo_fov_scale: f32) -> f32 {
    let scale = if demo_fov_scale.is_finite() && demo_fov_scale > 0.0 {
        demo_fov_scale
    } else {
        1.0
    };
    camera_plane * DEMO_SCR_Z_SCALE * scale
}

/// Normalizes a computed projection focal distance `scr_z`, falling back to [`DEMO_SCREEN_SY`]
/// (`448.0`, `vcSetProjectionValue` `0x0019db80` / `0x0019db98`) when non-finite (`NaN`/`±Inf`)
/// or below [`MIN_VALID_SCR_Z`] (`50.0`).
#[inline]
pub fn clamp_demo_scr_z(scr_z: f32) -> f32 {
    if !scr_z.is_finite() || scr_z < MIN_VALID_SCR_Z {
        DEMO_SCREEN_SY
    } else {
        scr_z
    }
}

/// Unpacks a custom 16-bit half-float (`u16` little-endian) into an IEEE-754 `f32`,
/// matching `DdsReadFloat2` (`0x001b0dd0` in `SLUS_202.28`, `0x49fbe0` in `sh2pc.exe`).
///
/// Note: Unlike IEEE-754 binary16, `DdsReadFloat2` unconditionally adds `0x70` (`112`) to the
/// 5-bit exponent without a zero check, so `0x0000` evaluates to `2^-14 = 0.00006103515625`.
#[inline]
pub fn dds_f16_to_f32(h: u16) -> f32 {
    let h32 = h as u32;
    let sign = (h32 & 0x8000) << 16;
    let exp = (((h32 >> 10) & 0x1F).wrapping_add(0x70) & 0xFF) << 23;
    let mant = (h32 & 0x03FF) << 13;
    f32::from_bits(sign | exp | mant)
}

/// Converts Euler angles `(rx, ry, rz)` and `position` into a look-at `interest` target,
/// matching `RotationToInterest` (`0x001b3280` in `SLUS_202.28`, `0x4a01c0` in `sh2pc.exe`).
#[inline]
pub fn dds_rotation_to_interest(pos: [f32; 3], rot: [f32; 3]) -> [f32; 3] {
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    [
        pos[0] + sy * cx * 1000.0,
        pos[1] - sx * 1000.0,
        pos[2] + cy * cx * 1000.0,
    ]
}

/// Light type classification inside a `.dds` cutscene script (`DdsPlay` light slots).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoLightKind {
    /// Character point / omni light with distance decay ramp (`0 .. point_lights`).
    Point,
    /// Spot light with cone angle and distance decay ramp (`point_lights .. point_lights + spot_lights`).
    Spot,
    /// Infinite / directional parallel light (`point_lights + spot_lights .. total_lights`).
    Directional,
}

/// Parsed header of a `.dds` cutscene script file.
#[derive(Debug, Clone, PartialEq)]
pub struct DemoDdsHeader {
    /// Exporter version float A (`0.61`).
    pub version_a: f32,
    /// Exporter version float B (`0.61`).
    pub version_b: f32,
    /// Total cutscene length in 30 FPS frames (`offset 0x10`).
    pub total_frames: u32,
    /// Total animated object count declared at `offset 0x12`.
    pub total_objects: i16,
    /// Count of character point/omni lights (`offset 0x14`).
    pub point_light_count: u8,
    /// Count of spot lights (`offset 0x15`).
    pub spot_light_count: u8,
    /// Count of directional/parallel lights (`offset 0x16`).
    pub inf_light_count: u8,
    /// Actor and prop node names (`offset 0x19..`, e.g. `"hhh_jms_pos"`, `"agl_pos"`).
    pub character_names: Vec<String>,
}

impl DemoDdsHeader {
    /// Total number of dynamic lights (`point_light_count + spot_light_count + inf_light_count`).
    #[inline]
    pub fn total_lights(&self) -> usize {
        (self.point_light_count as usize)
            + (self.spot_light_count as usize)
            + (self.inf_light_count as usize)
    }

    /// Returns the [`DemoLightKind`] for light slot `light_index` (`0..total_lights()`).
    #[inline]
    pub fn light_kind(&self, light_index: usize) -> DemoLightKind {
        let p = self.point_light_count as usize;
        let s = self.spot_light_count as usize;
        if light_index < p {
            DemoLightKind::Point
        } else if light_index < p + s {
            DemoLightKind::Spot
        } else {
            DemoLightKind::Directional
        }
    }
}

/// Camera operations inside Block `0x01` (`DdsPlayCamera`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DemoCameraOp {
    /// Sub-key `0x03`: Camera eye position (`is_raw == true` -> absolute `f32[3]`; `false` -> `f16[3]` delta from base).
    Position { values: [f32; 3], is_raw: bool },
    /// Sub-key `0x04`: Camera look-at interest (`is_raw == true` -> absolute `f32[3]`; `false` -> `f16[3]` delta from base).
    Interest { values: [f32; 3], is_raw: bool },
    /// Sub-key `0x05`: Camera Euler rotation `f16[3]` converted to interest + roll.
    Rotation([f32; 3]),
    /// Sub-key `0x06`: Camera roll angle in radians (`f16`).
    Roll(f32),
    /// Sub-key `0x07`: Camera projection focal plane distance (`f32`).
    Plane(f32),
}

/// Dynamic light operations inside Blocks `2 .. 2 + total_lights` (`DdsPlayLight`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DemoLightOp {
    /// Sub-keys `0x01` / `0x02`: Turn light on (`true`) or off (`false`).
    Visible(bool),
    /// Sub-key `0x03`: Light world position (`is_raw == true` -> absolute `f32[3]`; `false` -> `f16[3]` delta from base).
    Position { values: [f32; 3], is_raw: bool },
    /// Sub-key `0x04`: Light target interest (`is_raw == true` -> absolute `f32[3]`; `false` -> `f16[3]` delta from base).
    Interest { values: [f32; 3], is_raw: bool },
    /// Sub-key `0x05`: Light Euler orientation `f16[3]`.
    Rotation([f32; 3]),
    /// Sub-key `0x08`: Light RGB color (`f16[3]`).
    Color([f32; 3]),
    /// Sub-key `0x09`: Distance attenuation decay ramp `[start, end]` (`f16[2]`).
    Decay([f32; 2]),
    /// Sub-key `0x0A`: Spot light cone angle parameters `[inner, outer]` (`f16[2]`).
    Cone([f32; 2]),
}

/// Character / prop operations inside Blocks `>= 2 + total_lights` (`DdsPlayCharacter`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DemoCharOp {
    /// Sub-keys `0x01` / `0x02`: Show (`true`) or hide (`false`) character.
    Visible(bool),
    /// Sub-key `0x03`: Character world root position (`is_raw == true` -> absolute `f32[3]`; `false` -> `f16[3]` delta from base).
    Position { values: [f32; 3], is_raw: bool },
}

/// A single timestamped frame record in a `.dds` cutscene script.
#[derive(Debug, Clone, PartialEq)]
pub struct DemoFrameRecord {
    /// 30 FPS frame number (`0..total_frames`).
    pub frame: u16,
    /// Control key `0x10`: Hard camera cut (no interpolation into this frame; coordinates are raw `f32` that reset `base`).
    pub is_cut: bool,
    /// Control key `0x11`: Triggers the next set of character animations (`DramaDemoAnimationStart`).
    pub trigger_animations: bool,
    /// Control key `0x14`: Auxiliary flag present in some scripts.
    pub flag_14: bool,
    /// Camera operations in this frame record.
    pub camera_ops: Vec<DemoCameraOp>,
    /// Light operations `(light_index, op)` in this frame record.
    pub light_ops: Vec<(usize, DemoLightOp)>,
    /// Character operations `(char_index, op)` in this frame record.
    pub char_ops: Vec<(usize, DemoCharOp)>,
}

/// Complete parsed `.dds` cutscene script file.
#[derive(Debug, Clone, PartialEq)]
pub struct DemoDdsFile {
    /// Parsed `.dds` header metadata.
    pub header: DemoDdsHeader,
    /// Ordered frame keyframe records.
    pub records: Vec<DemoFrameRecord>,
    /// Frame numbers at which Control Key `0x11` (`DramaDemoAnimationStart`) fires.
    pub animation_trigger_frames: Vec<u16>,
}

#[cfg(test)]
mod tests;
