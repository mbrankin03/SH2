//! Full 1:1 4-layer PS2 Lens Flare projector (`Lens/lens_flare.c` `0x00187020..0x00187af0`,
//! `Lens/kari_lf_draw.c` `0x00184710..0x00186fd0`).
//!
//! Uses the exact LUTs and sprite tables extracted from `SLUS_202.28` targeting
//! `data/pic/effect/lens_flare.tbn2` (`128x128`):
//! - 3-LUT target rate (`rate_tbl_2` `0x002b63c0`, `dist_tbl_7` `0x002b63d0`, `angle_tbl_7` `0x002b63f0`)
//! - Layer 1: 3 core glow sprites (`UV[0]`, `UV[1]`, `128 - sqrt(z * 1.5)`)
//! - Layer 2: 4 primary starburst rays (`0x002ae2a0`) + 12 twinkling secondary rays (`0x002ae2b0`)
//! - Layer 3: 6 axis ghost sprites (`0x002ae1c0`, `0x002ae1e0`, `0x002ae200`, `0x002ae230`)
//! - Layer 4: 2 final center overlays (`160 - sqrt(2 * z)` white + `10 px` purple `(64, 24, 94)`)

use crate::collision::{CollisionWorld, EyeRayMode};
use glam::{Mat4, Vec2, Vec3, Vec4};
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
/// in `lens_flare.tbn2` (`128×128`):
/// - `[0]`: core glow `(0.0, 0.0)..(0.5, 0.5)`
/// - `[1]`: secondary glow `(0.5, 0.0)..(1.0, 0.5)`
/// - `[2]`: ghost ring A `(0.25, 0.5)..(0.625, 1.0)`
/// - `[3]`: ghost ring B `(0.625, 0.5)..(1.0, 1.0)`
/// - `[4]`: starburst ray `(7/128, 71/128)..(0.25, 1.0)`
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

/// Exact 7-sprite `lens_flare.tbn2` table extracted verbatim from `SLUS_202.28`:
/// - UVs @ `0x002ae0e0` (7 × 32 bytes)
/// - `axis_t` @ `0x002ae1c0` (`[0.4, 0.2, -0.3, -0.7, -1.4, -2.2, -2.5]`)
/// - `radius_px` @ `0x002ae1e0` (`[12.0, 10.0, 28.0, 20.0, 20.0, 58.0, 50.0]`)
/// - RGB @ `0x002ae230` (7 × 16 bytes)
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

/// World-space street/tunnel light emitter that produces a lens flare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensFlareSource {
    /// World-space position in PS2 mm (Y-down).
    pub position: Vec3,
    /// Linear RGB tint multiplier.
    pub color: Vec3,
    /// Maximum visibility distance in PS2 mm.
    pub max_distance: f32,
    /// Intensity multiplier (`0.0..=2.0`).
    pub intensity: f32,
}

/// Directional flashlight / spotlight lens-flare emitter for full 1:1 4-layer PS2 evaluation
/// (`shGetJamesLightInfo` `0x00187850`, `shLensFlareExec` `0x00187af0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ps2DirectionalLensFlareInput {
    /// World-space light origin in PS2 mm (Y-down).
    pub light_pos_world: Vec3,
    /// World-space normalized light forward direction.
    pub light_dir_world: Vec3,
    /// Linear RGB tint multiplier (default `Vec3::ONE`).
    pub color: Vec3,
    /// Normalized light brightness level in `[0.0, 1.0]` (`fVar5 / 7.0` in `0x00187af0`).
    pub brightness_norm: f32,
}

/// Evaluated screen-space flare quad ready for additive GPU rendering.
///
/// Supports both axis-aligned sprites (`corners_ndc` computed from `ndc_center ± ndc_half_size`)
/// and arbitrary 4-corner rotated quads (Layer 2's 16 starburst rays in `kari_shLensFlareEffect_Draw`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensFlareQuad {
    /// Center position in Normalized Device Coordinates (`-1..1`).
    pub ndc_center: [f32; 2],
    /// Half-size `(half_w, half_h)` in NDC (for axis-aligned sprites).
    pub ndc_half_size: [f32; 2],
    /// Four explicit NDC corners `[top_left, top_right, bottom_left, bottom_right]` matching
    /// `(u_min, v_min)`, `(u_max, v_min)`, `(u_min, v_max)`, `(u_max, v_max)`.
    pub corners_ndc: [[f32; 2]; 4],
    /// Minimum `(u, v)` in `lens_flare.tbn2`.
    pub uv_min: [f32; 2],
    /// Maximum `(u, v)` in `lens_flare.tbn2`.
    pub uv_max: [f32; 2],
    /// Pre-scaled additive RGBA color.
    pub color_rgba: [f32; 4],
}

impl LensFlareQuad {
    /// Constructs an axis-aligned screen-space flare sprite from center and half-extents.
    #[must_use]
    pub fn axis_aligned(
        ndc_center: [f32; 2],
        ndc_half_size: [f32; 2],
        uv_min: [f32; 2],
        uv_max: [f32; 2],
        color_rgba: [f32; 4],
    ) -> Self {
        let [cx, cy] = ndc_center;
        let [hw, hh] = ndc_half_size;
        Self {
            ndc_center,
            ndc_half_size,
            // NDC +Y is up, texture V=0 is top -> top corners are cy + hh, bottom corners cy - hh
            corners_ndc: [
                [cx - hw, cy + hh],
                [cx + hw, cy + hh],
                [cx - hw, cy - hh],
                [cx + hw, cy - hh],
            ],
            uv_min,
            uv_max,
            color_rgba,
        }
    }

    /// Constructs an arbitrary 4-corner rotated screen-space quad (`shLensFlarePolyFT4AddPacketGif`
    /// `0x001847e0`) from `[top_left, top_right, bottom_left, bottom_right]` in NDC.
    #[must_use]
    pub fn rotated_corners(
        corners_ndc: [[f32; 2]; 4],
        uv_min: [f32; 2],
        uv_max: [f32; 2],
        color_rgba: [f32; 4],
    ) -> Self {
        let cx =
            0.25 * (corners_ndc[0][0] + corners_ndc[1][0] + corners_ndc[2][0] + corners_ndc[3][0]);
        let cy =
            0.25 * (corners_ndc[0][1] + corners_ndc[1][1] + corners_ndc[2][1] + corners_ndc[3][1]);
        let hw = corners_ndc
            .iter()
            .map(|c| (c[0] - cx).abs())
            .fold(0.0f32, f32::max);
        let hh = corners_ndc
            .iter()
            .map(|c| (c[1] - cy).abs())
            .fold(0.0f32, f32::max);
        Self {
            ndc_center: [cx, cy],
            ndc_half_size: [hw, hh],
            corners_ndc,
            uv_min,
            uv_max,
            color_rgba,
        }
    }
}

/// Piecewise-linear LUT interpolation (`shLensFlareOresenHokan` `SLUS_202.28` `0x001873c0`).
#[must_use]
pub fn sh_lens_flare_oresen_hokan(x: f32, x_min: f32, x_max: f32, table: &[f32]) -> f32 {
    if table.is_empty() {
        return 0.0;
    }
    let last = table.len() - 1;
    if last == 0 || x <= x_min {
        return table[0];
    }
    if x >= x_max {
        return table[last];
    }
    let step = (x_max - x_min) / (last as f32);
    let rel = x - x_min;
    let idx = ((rel / step).floor() as usize).min(last - 1);
    let frac = ((rel - (idx as f32) * step) / step).clamp(0.0, 1.0);
    table[idx] * (1.0 - frac) + table[idx + 1] * frac
}

/// Evaluates `shLensFlareMakeEffectTargetRate` (`SLUS_202.28` `0x00187500`):
/// multiplies 3 LUT lookups (`rate_tbl_2`, `dist_tbl_7`, `angle_tbl_7`) and clamps to `2.0`.
#[must_use]
pub fn sh_lens_flare_make_effect_target_rate(
    brightness_norm: f32,
    view_z_mm: f32,
    view_angle_rad: f32,
) -> f32 {
    let r = sh_lens_flare_oresen_hokan(brightness_norm, 0.0, 1.0, &LENS_FLARE_RATE_TBL);
    let d = sh_lens_flare_oresen_hokan(
        view_z_mm,
        LENS_FLARE_DIST_MIN_MM,
        LENS_FLARE_DIST_MAX_MM,
        &LENS_FLARE_DIST_TBL,
    );
    let a = sh_lens_flare_oresen_hokan(
        view_angle_rad,
        LENS_FLARE_ANGLE_MIN_RAD,
        LENS_FLARE_ANGLE_MAX_RAD,
        &LENS_FLARE_ANGLE_TBL,
    );
    (d * a * r).min(LENS_FLARE_MAX_TARGET_RATE)
}

/// Evaluates `shLensFlareMakeScreenAngle` (`SLUS_202.28` `0x00187720`):
/// returns `(roll_angle_rad, view_angle_rad)` from view-space light position and direction.
#[must_use]
pub fn sh_lens_flare_make_screen_angle(light_pos_view: Vec3, light_dir_view: Vec3) -> (f32, f32) {
    let p = light_pos_view.normalize_or_zero();
    let d = light_dir_view.normalize_or_zero();
    let cross_pd = p.cross(d).normalize_or_zero();
    let roll_angle = cross_pd.y.atan2(cross_pd.x);
    let dot_pd = p.dot(d);
    let ortho = cross_pd.cross(p);
    let sin_pd = d.dot(ortho);
    let view_angle = sin_pd.atan2(dot_pd);
    (roll_angle, view_angle)
}

/// Deterministic `.cld` raycast occlusion check replacing PS2 GS depth-buffer readback
/// (`shLensFlareLightCenterIsVisible` `0x00187090`) with zero GPU pipeline stall.
///
/// Returns `true` when the line-of-sight segment from `cam_pos` to `light_pos` is unoccluded
/// by `.cld` walls, floors, ceilings, or BG columns (`EyeRayMode::Thru`).
#[must_use]
pub fn is_lens_flare_center_visible(
    cam_pos: Vec3,
    light_pos: Vec3,
    collision: Option<&CollisionWorld>,
) -> bool {
    let Some(world) = collision else {
        return true;
    };
    world
        .check_hit_eyes(cam_pos, light_pos, EyeRayMode::Thru, None, &[])
        .is_none()
}

/// Evaluates the full 1:1 4-layer PS2 lens flare (`kari_shLensFlareEffect_Draw` `0x00185140`,
/// `shLensFlareDrawCommon` `0x00184bf0`) for a directional flashlight / spotlight emitter,
/// writing up to [`LENS_FLARE_4LAYER_QUAD_COUNT`] (27) quads into `out`.
///
/// `smoothed_rate` is the output of `LensFlareSmoother::step_dt` (`0.0..=2.0`).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_ps2_lens_flare_4layer_into(
    input: &Ps2DirectionalLensFlareInput,
    view: Mat4,
    proj: Mat4,
    aspect_ratio: f32,
    smoothed_rate: f32,
    out: &mut Vec<LensFlareQuad>,
) {
    out.clear();
    let aspect = aspect_ratio.max(0.1);
    let clip = proj
        * view
        * Vec4::new(
            input.light_pos_world.x,
            input.light_pos_world.y,
            input.light_pos_world.z,
            1.0,
        );
    if clip.w <= 1e-4 {
        return;
    }
    let ndc = Vec2::new(clip.x / clip.w, clip.y / clip.w);
    if ndc.x.abs() > 1.25 || ndc.y.abs() > 1.25 {
        return;
    }

    let pos_view = (view
        * Vec4::new(
            input.light_pos_world.x,
            input.light_pos_world.y,
            input.light_pos_world.z,
            1.0,
        ))
    .truncate();
    let dir_view = (view
        * Vec4::new(
            input.light_dir_world.x,
            input.light_dir_world.y,
            input.light_dir_world.z,
            0.0,
        ))
    .truncate();
    let view_z = pos_view.z.abs().max(1.0);
    let (roll_ang, view_ang) = sh_lens_flare_make_screen_angle(pos_view, dir_view);

    // Convert PS2 pixel offsets to NDC respecting viewport aspect ratio (`512x448` -> NDC)
    let px_to_ndc_y = 1.0 / PS2_LENS_FLARE_HALF_HEIGHT_PX;
    let px_to_ndc_x = px_to_ndc_y / aspect;
    let tint = input.color;

    let rgb_norm = |r: f32, g: f32, b: f32| -> [f32; 4] {
        [
            ((r.clamp(0.0, 255.0) / 255.0) * tint.x).clamp(0.0, 1.0),
            ((g.clamp(0.0, 255.0) / 255.0) * tint.y).clamp(0.0, 1.0),
            ((b.clamp(0.0, 255.0) / 255.0) * tint.z).clamp(0.0, 1.0),
            1.0,
        ]
    };

    // Base core radius: `128.0 - sqrt(z * 1.5)` (`kari_shLensFlareEffect_Draw` line 431)
    let core_r_px = (128.0 - (view_z * 1.5).sqrt()).max(0.0);
    let (sin_roll, cos_roll) = roll_ang.sin_cos();
    let sin_view = view_ang.sin();
    let sc_roll = sin_roll * cos_roll;

    // --- Layer 1: 3 Core Glow Sprites (`0x00185140` lines 441-552) ---
    if input.brightness_norm >= 0.002 {
        // 1a. Outer warm core (`UV[0]`)
        let c1_scale = (smoothed_rate + 3.0) * 0.25;
        let c1_rgb = rgb_norm(c1_scale * 40.0, c1_scale * 40.0, c1_scale * 38.0);
        let r1 = core_r_px * (smoothed_rate + 2.0) * 0.25;
        let ox1 = sc_roll * 5.0 * px_to_ndc_x;
        let oy1 = -(sin_view * sin_roll * 5.0) * px_to_ndc_y;
        out.push(LensFlareQuad::axis_aligned(
            [ndc.x + ox1, ndc.y + oy1],
            [r1 * px_to_ndc_x, r1 * PS2_LENS_FLARE_Y_ASPECT * px_to_ndc_y],
            [LENS_FLARE_ATLAS_UVS[0][0], LENS_FLARE_ATLAS_UVS[0][1]],
            [LENS_FLARE_ATLAS_UVS[0][2], LENS_FLARE_ATLAS_UVS[0][3]],
            c1_rgb,
        ));

        // 1b. Fixed inner bulb core (`UV[0]`, `±0xb0/16 = 11.0 px`, `±0xc9/16 = 12.5625 px`, RGB 32)
        out.push(LensFlareQuad::axis_aligned(
            [ndc.x, ndc.y],
            [11.0 * px_to_ndc_x, 12.5625 * px_to_ndc_y],
            [LENS_FLARE_ATLAS_UVS[0][0], LENS_FLARE_ATLAS_UVS[0][1]],
            [LENS_FLARE_ATLAS_UVS[0][2], LENS_FLARE_ATLAS_UVS[0][3]],
            rgb_norm(32.0, 32.0, 32.0),
        ));

        // 1c. Secondary directional glow (`UV[1]`)
        let c3_scale = (smoothed_rate * 2.0).min(1.0);
        let r3 = core_r_px * 0.5 * ((smoothed_rate + 3.0) * 0.25) * 2.0;
        let ox3 = sc_roll * 9.0 * px_to_ndc_x;
        let oy3 = -(sin_view * sin_roll * 9.0) * px_to_ndc_y;
        out.push(LensFlareQuad::axis_aligned(
            [ndc.x + ox3, ndc.y + oy3],
            [r3 * px_to_ndc_x, r3 * PS2_LENS_FLARE_Y_ASPECT * px_to_ndc_y],
            [LENS_FLARE_ATLAS_UVS[1][0], LENS_FLARE_ATLAS_UVS[1][1]],
            [LENS_FLARE_ATLAS_UVS[1][2], LENS_FLARE_ATLAS_UVS[1][3]],
            rgb_norm(c3_scale * 40.0, c3_scale * 40.0, c3_scale * 40.0),
        ));
    }

    if smoothed_rate <= 0.001 {
        return;
    }

    // --- Layer 2: 4 Primary + 12 Secondary Rotated Starburst Rays (`0x00185140` lines 553-668) ---
    let sx_px = (ndc.x + 1.0) * PS2_LENS_FLARE_HALF_WIDTH_PX;
    let sy_px = (1.0 - ndc.y) * PS2_LENS_FLARE_HALF_HEIGHT_PX;
    // Local ray corners (`lines 554-561`): (-0.061*s, -0.03*s) .. (0.939*s, 0.97*s)
    let local_ray: [[f32; 2]; 4] = [
        [-core_r_px * 0.061, -core_r_px * 0.03],
        [core_r_px - core_r_px * 0.061, -core_r_px * 0.03],
        [-core_r_px * 0.061, core_r_px - core_r_px * 0.03],
        [core_r_px - core_r_px * 0.061, core_r_px - core_r_px * 0.03],
    ];
    let ray_uv = LENS_FLARE_ATLAS_UVS[4];

    let emit_ray = |angle: f32, col: [f32; 4], dst: &mut Vec<LensFlareQuad>| {
        let (s, c) = angle.sin_cos();
        let mut corners = [[0.0f32; 2]; 4];
        for (i, &[lx, ly]) in local_ray.iter().enumerate() {
            let rx = lx * c - ly * s;
            let ry = ly * c + lx * s;
            // PS2 screen Y is down -> negate ry for NDC +Y up
            corners[i] = [
                ndc.x + rx * px_to_ndc_x,
                ndc.y - (ry * PS2_LENS_FLARE_Y_ASPECT) * px_to_ndc_y,
            ];
        }
        dst.push(LensFlareQuad::rotated_corners(
            corners,
            [ray_uv[0], ray_uv[1]],
            [ray_uv[2], ray_uv[3]],
            col,
        ));
    };

    let base_ray_rot = -view_ang * 0.5 + (sx_px + sy_px) * 0.006_136 + FRAC_PI_3;
    // 2a. 4 primary starburst rays (`ang_dat_1030` @ `0x002ae2a0`)
    let primary_col = rgb_norm(
        smoothed_rate * 28.0,
        smoothed_rate * 28.0,
        smoothed_rate * 28.0,
    );
    for &ang_off in &LENS_FLARE_PRIMARY_RAY_ANGLES {
        emit_ray(base_ray_rot + ang_off, primary_col, out);
    }

    // 2b. 12 secondary twinkling starburst rays (`ang_dat_1042` @ `0x002ae2b0`)
    let twinkle_phase = view_z * 0.006_136 + (sx_px + sy_px) * 0.024_544;
    for &ang_off in &LENS_FLARE_SECONDARY_RAY_ANGLES {
        let a = base_ray_rot + ang_off;
        let tw = (((a - roll_ang).cos() + 0.85) * ((a * 12.0 + twinkle_phase).cos() + 0.5) * 0.5)
            .clamp(0.0, 0.75);
        let intensity = smoothed_rate * tw * 16.0;
        emit_ray(a, rgb_norm(intensity, intensity, intensity), out);
    }

    // --- Layer 3: 6 Axis Ghost Sprites (`shLensFlareDrawCommon` `0x00184bf0`, lines 669-675) ---
    let ghost_size_scale = (smoothed_rate + 3.0) * 0.25;
    for i in 0..6 {
        let axis_t = LENS_FLARE_GHOST_POS[i];
        let r_px = LENS_FLARE_GHOST_RADIUS_PX[i] * ghost_size_scale;
        let uv = LENS_FLARE_ATLAS_UVS[LENS_FLARE_GHOST_TEXIDX[i]];
        let [gr, gg, gb] = LENS_FLARE_GHOST_RGB_U8[i];
        let center = ndc * axis_t;
        out.push(LensFlareQuad::axis_aligned(
            [center.x, center.y],
            [
                r_px * px_to_ndc_x,
                r_px * PS2_LENS_FLARE_Y_ASPECT * px_to_ndc_y,
            ],
            [uv[0], uv[1]],
            [uv[2], uv[3]],
            rgb_norm(
                f32::from(gr) * smoothed_rate,
                f32::from(gg) * smoothed_rate,
                f32::from(gb) * smoothed_rate,
            ),
        ));
    }

    // --- Layer 4: 2 Final Center Overlays (`0x00185140` lines 676-730) ---
    // 4a. White center halo (`160 - sqrt(2 * z)`, RGB `rate * 32`)
    let r_overlay = (160.0 - (view_z * 2.0).sqrt()).max(0.0);
    out.push(LensFlareQuad::axis_aligned(
        [ndc.x, ndc.y],
        [
            r_overlay * px_to_ndc_x,
            r_overlay * PS2_LENS_FLARE_Y_ASPECT * px_to_ndc_y,
        ],
        [LENS_FLARE_ATLAS_UVS[0][0], LENS_FLARE_ATLAS_UVS[0][1]],
        [LENS_FLARE_ATLAS_UVS[0][2], LENS_FLARE_ATLAS_UVS[0][3]],
        rgb_norm(
            smoothed_rate * 32.0,
            smoothed_rate * 32.0,
            smoothed_rate * 32.0,
        ),
    ));

    // 4b. Purple center hotspot (`10.0 px`, `10 * 512/448`, RGB `rate * (64, 24, 94)`)
    out.push(LensFlareQuad::axis_aligned(
        [ndc.x, ndc.y],
        [
            10.0 * px_to_ndc_x,
            10.0 * PS2_LENS_FLARE_Y_ASPECT * px_to_ndc_y,
        ],
        [LENS_FLARE_ATLAS_UVS[0][0], LENS_FLARE_ATLAS_UVS[0][1]],
        [LENS_FLARE_ATLAS_UVS[0][2], LENS_FLARE_ATLAS_UVS[0][3]],
        rgb_norm(
            smoothed_rate * 64.0,
            smoothed_rate * 24.0,
            smoothed_rate * 94.0,
        ),
    ));
}

/// Convenience allocating wrapper around [`evaluate_ps2_lens_flare_4layer_into`].
#[must_use]
pub fn evaluate_ps2_lens_flare_4layer(
    input: &Ps2DirectionalLensFlareInput,
    view: Mat4,
    proj: Mat4,
    aspect_ratio: f32,
    smoothed_rate: f32,
) -> Vec<LensFlareQuad> {
    let mut out = Vec::with_capacity(LENS_FLARE_4LAYER_QUAD_COUNT);
    evaluate_ps2_lens_flare_4layer_into(input, view, proj, aspect_ratio, smoothed_rate, &mut out);
    out
}

/// Evaluates all visible [`LensFlareSource`] emitters against the active camera and writes
/// 7 screen-space [`LensFlareQuad`]s per visible light into `out` (`shLensFlareExec` @ `0x00187af0`).
///
/// Reusing `out` across frames avoids per-frame heap allocations.
pub fn evaluate_lens_flares_into(
    sources: &[LensFlareSource],
    view_proj: Mat4,
    cam_pos: Vec3,
    aspect_ratio: f32,
    out: &mut Vec<LensFlareQuad>,
) {
    out.clear();
    let aspect = aspect_ratio.max(0.1);

    for src in sources {
        if src.intensity <= 1e-4 || src.max_distance <= 1.0 {
            continue;
        }
        let dist = (src.position - cam_pos).length();
        if dist >= src.max_distance {
            continue;
        }

        let clip = view_proj * Vec4::new(src.position.x, src.position.y, src.position.z, 1.0);
        if clip.w <= 1e-4 {
            continue;
        }
        let ndc = Vec2::new(clip.x / clip.w, clip.y / clip.w);
        // Cull flares far outside the viewport (`shLensFlareLightCenterIsVisible` @ 0x00187090)
        if ndc.x.abs() > 1.25 || ndc.y.abs() > 1.25 {
            continue;
        }

        let dist_fade = (1.0 - dist / src.max_distance).clamp(0.0, 1.0);
        let edge_fade = (1.0 - (ndc.length() / 1.35).clamp(0.0, 1.0)).powf(0.75);
        let alpha = (src.intensity * dist_fade * edge_fade).clamp(0.0, 1.0);
        if alpha <= 1e-4 {
            continue;
        }

        for spec in &LENS_FLARE_SPRITES {
            let center = ndc * spec.axis_t;
            let half_h = (spec.radius_px / PS2_LENS_FLARE_HALF_HEIGHT_PX) * (0.5 + 0.5 * dist_fade);
            let half_w = half_h / aspect;
            out.push(LensFlareQuad::axis_aligned(
                [center.x, center.y],
                [half_w, half_h],
                spec.uv_min,
                spec.uv_max,
                [
                    (spec.color_rgb[0] * src.color.x * alpha).clamp(0.0, 1.0),
                    (spec.color_rgb[1] * src.color.y * alpha).clamp(0.0, 1.0),
                    (spec.color_rgb[2] * src.color.z * alpha).clamp(0.0, 1.0),
                    alpha,
                ],
            ));
        }
    }
}

/// Evaluates all visible [`LensFlareSource`] emitters against the active camera and produces
/// 7 screen-space [`LensFlareQuad`]s per visible light (`shLensFlareExec` @ `0x00187af0`).
#[must_use]
pub fn evaluate_lens_flares(
    sources: &[LensFlareSource],
    view_proj: Mat4,
    cam_pos: Vec3,
    aspect_ratio: f32,
) -> Vec<LensFlareQuad> {
    if sources.is_empty() {
        return Vec::new();
    }
    let mut quads = Vec::with_capacity(sources.len() * LENS_FLARE_SPRITE_COUNT);
    evaluate_lens_flares_into(sources, view_proj, cam_pos, aspect_ratio, &mut quads);
    quads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_light_emits_exact_seven_halo_sprites() {
        let proj = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 50.0, 20_000.0);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1000.0), Vec3::Y);
        let src = LensFlareSource {
            position: Vec3::new(150.0, -100.0, -2500.0),
            color: Vec3::ONE,
            max_distance: 10_000.0,
            intensity: 1.0,
        };
        let quads = evaluate_lens_flares(&[src], proj * view, Vec3::ZERO, 16.0 / 9.0);
        assert_eq!(quads.len(), LENS_FLARE_SPRITE_COUNT);
        assert!((quads[6].ndc_center[0] / -2.5 - quads[0].ndc_center[0] / 0.4).abs() < 1e-3);
    }

    #[test]
    fn light_behind_camera_is_culled() {
        let proj = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 50.0, 20_000.0);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1000.0), Vec3::Y);
        let src = LensFlareSource {
            position: Vec3::new(0.0, 0.0, 1500.0),
            color: Vec3::ONE,
            max_distance: 10_000.0,
            intensity: 1.0,
        };
        let quads = evaluate_lens_flares(&[src], proj * view, Vec3::ZERO, 16.0 / 9.0);
        assert!(quads.is_empty());
    }

    #[test]
    fn oresen_hokan_and_target_rate_match_slus_001873c0_and_00187500() {
        // Boundary clamps on `dist_tbl_7` (`0x002b63d0`)
        assert!(
            (sh_lens_flare_oresen_hokan(100.0, 204.8, 3328.0, &LENS_FLARE_DIST_TBL) - 4.0).abs()
                < 1e-6
        );
        assert!(
            (sh_lens_flare_oresen_hokan(5000.0, 204.8, 3328.0, &LENS_FLARE_DIST_TBL) - 0.2).abs()
                < 1e-6
        );
        // Exact midpoint of first interval `[204.8, 725.3333]`: (4.0 + 1.3) * 0.5 = 2.65
        let mid_01 = 204.8 + (3328.0 - 204.8) / 12.0;
        assert!(
            (sh_lens_flare_oresen_hokan(mid_01, 204.8, 3328.0, &LENS_FLARE_DIST_TBL) - 2.65).abs()
                < 1e-5
        );
        // Target rate clamp at `2.0` (`4.0 * 1.3 * 1.0 = 5.2 -> 2.0`)
        assert!((sh_lens_flare_make_effect_target_rate(1.0, 204.8, 2.9147) - 2.0).abs() < 1e-6);
        // Far & glancing: `0.2 * 0.15 * 1.0 = 0.03`
        assert!(
            (sh_lens_flare_make_effect_target_rate(1.0, 3328.0, 1.3613569) - 0.03).abs() < 1e-6
        );
    }

    #[test]
    fn four_layer_flare_emits_27_quads_with_rotated_starburst_rays() {
        let proj = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 50.0, 20_000.0);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1000.0), Vec3::Y);
        let input = Ps2DirectionalLensFlareInput {
            light_pos_world: Vec3::new(150.0, -100.0, -1500.0),
            light_dir_world: Vec3::new(0.0, 0.0, 1.0),
            color: Vec3::ONE,
            brightness_norm: 1.0,
        };
        let quads = evaluate_ps2_lens_flare_4layer(&input, view, proj, 16.0 / 9.0, 1.0);
        assert_eq!(quads.len(), LENS_FLARE_4LAYER_QUAD_COUNT);
        // Layer 4 purple hotspot (last quad) has exact `(64, 24, 94) / 255` ratio
        let purple = quads.last().unwrap();
        assert!((purple.color_rgba[0] - 64.0 / 255.0).abs() < 1e-5);
        assert!((purple.color_rgba[1] - 24.0 / 255.0).abs() < 1e-5);
        assert!((purple.color_rgba[2] - 94.0 / 255.0).abs() < 1e-5);
        // Deterministic `.cld` check without world returns visible
        assert!(is_lens_flare_center_visible(
            Vec3::ZERO,
            input.light_pos_world,
            None
        ));
    }
}
