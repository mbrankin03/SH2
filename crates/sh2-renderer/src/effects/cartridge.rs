//! 1:1 PS2/PC 8-sided 3D brass shell casing renderer (`SH2-306`).
//!
//! Ported 1:1 from:
//! - `SLUS_202.28` `Effect/ef_cartridge.c`:
//!   - `efCartridgeDrawCart` (`0x002230e0`): 8-sided 3D cylinder (`0..360°` in `45°` = `0x2d` steps),
//!     `Z -> Y -> X` Euler rotation (`shRotMatrixZ/Y/X`), per-weapon `(radius_mm, half_length_mm)`.
//!   - `efCartridgeDischargeDrawPolyF4` (`0x002237b0`): PS2 GS distance fog (`DAT_002adac0..acc`),
//!     daytime/flashlight-off `base * ambient`, nighttime + flashlight-on `max(base * spot_ratio, ambient_2x * 128)`.
//! - `SLUS_202.28` `Effect2/hh_class_wrapper.c`:
//!   - `HH_ClassWrapper_AmbientColor_Get` (`0x002697b0`): `2.0 * DAT_002ad8e0` (`DrawEnvData::ambient`).
//!   - `HH_ClassWrapper_SpotLight_ColorRatio_Calculator` (`0x00269840`): delegated to
//!     [`sh2_core::lighting::spotlight_color_ratio`].
//! - `sh2pc.exe` `FUN_004f0910` (`0x004f0910`, `sh2pc_004f0000.c:533-737`) & `FUN_004f0440`
//!   (`0x004f0440`, `sh2pc_004f0000.c:443-505`): retail PC base brass RGBA `(0xb6, 0x95, 0x10, 0x80)`
//!   with per-face gradient `+(10, 8, 1)` (`'\n', '\b', '\x01'`), plus Maria Revolver (`case 9`:
//!   radius `1.5 mm`, half-length `3.5 mm`).

use glam::{Mat3, Vec3};
use sh2_core::effects::{ShellCasing, ShellCasingSystem, ShellWeaponKind};
use sh2_core::lighting::{spotlight_color_ratio, DustSpotlightParams};

use super::GpuFxQuad;

/// Number of cylinder facets per shell casing (`0..0x168` in `0x2d` = `45°` steps;
/// `SLUS_202.28` `efCartridgeDrawCart` `0x002230e0:677`, `sh2pc.exe` `FUN_004f0910` `0x004f0910:710,735`).
pub const CARTRIDGE_CYLINDER_SIDES: usize = 8;

/// Angular step in degrees between cylinder facets (`0x2d` = `45°`; `SLUS_202.28` `0x002230e0:677`).
pub const CARTRIDGE_FACET_DEG_STEP: f32 = 45.0;

/// Initial brass RGB `(0xb6, 0x95, 0x10)` = `(182, 149, 16)` for facet `0`
/// (`sh2pc.exe` `FUN_004f0910` `0x004f0910`, `sh2pc_004f0000.c:657-659`).
pub const CARTRIDGE_BASE_RGB_U8: [f32; 3] = [182.0, 149.0, 16.0];

/// Per-facet brass RGB gradient increment `+(10, 8, 1)` (`'\n', '\b', '\x01'`) across facets `0..8`
/// (`sh2pc.exe` `FUN_004f0910` `0x004f0910`, `sh2pc_004f0000.c:732-734`).
pub const CARTRIDGE_FACE_RGB_STEP_U8: [f32; 3] = [10.0, 8.0, 1.0];

/// Scene lighting and PS2 GS distance-fog inputs for [`append_shell_casing_cylinder_quads`].
///
/// Matches the globals sampled by `efCartridgeDrawCart` (`0x002230e0:595-600`) and
/// `efCartridgeDischargeDrawPolyF4` (`0x002237b0:945-982`).
#[derive(Debug, Clone, Copy)]
pub struct ShellCasingLighting {
    /// Room ambient RGB from `DrawEnvData::ambient` (`SLUS_202.28` `0x002ad8e0`, `[0.0..1.0]`).
    /// `HH_ClassWrapper_AmbientColor_Get` (`0x002697b0`) scales this by `2.0` (`0x40000000`).
    pub ambient_rgb: [f32; 3],
    /// `true` when `sh2gfw_Get_NightOrDay()` (`SLUS_202.28` `0x0017e1a0`) is non-zero (dark/night).
    pub is_night: bool,
    /// Active flashlight spotlight (`HH_ClassWrapper_SpotLight_Enable_Check` `0x002697e0` +
    /// `HH_ClassWrapper_SpotLight_EnvironmentParameter_Get` `0x002697f0`).
    pub spotlight: DustSpotlightParams,
    /// Active camera world position in PS2 mm for PS2 GS distance-fog evaluation.
    pub camera_pos: Vec3,
    /// PS2 fog near distance in mm (`DAT_002adac4`).
    pub fog_near: f32,
    /// PS2 fog far distance in mm (`DAT_002adac0`).
    pub fog_far: f32,
    /// PS2 GS fog `F` value at `fog_far` in `0..255` (`DAT_002adac8`; Day default `20.0`, Night `100.0`).
    pub fog_max_gs: f32,
    /// PS2 GS fog `F` value at `fog_near` in `0..255` (`DAT_002adacc`; Day default `235.0`, Night `255.0`).
    pub fog_min_gs: f32,
    /// Room fog color RGB in `[0.0..1.0]`.
    pub fog_color_rgb: [f32; 3],
}

impl Default for ShellCasingLighting {
    fn default() -> Self {
        Self {
            ambient_rgb: [0.15, 0.15, 0.15],
            is_night: true,
            spotlight: DustSpotlightParams::default(),
            camera_pos: Vec3::ZERO,
            fog_near: 3000.0,
            fog_far: 8000.0,
            fog_max_gs: 100.0,
            fog_min_gs: 255.0,
            fog_color_rgb: [0.0, 0.0, 0.0],
        }
    }
}

/// Returns `(radius_mm, half_length_mm)` for `weapon` matching `SLUS_202.28` `efCartridgeDrawCart`
/// (`0x002230e0:617-629`) and `sh2pc.exe` `FUN_004f0910` (`0x004f0910`, `sh2pc_004f0000.c:619-638`).
///
/// - [`ShellWeaponKind::Handgun`] (`1`): radius `2.0 mm` (`0x40000000`), half-length `5.0 mm` (`0x40a00000`)
/// - [`ShellWeaponKind::Shotgun`] (`2`): radius `4.0 mm` (`0x40800000`), half-length `5.0 mm` (`0x40a00000`)
/// - [`ShellWeaponKind::Rifle`] (`3`): radius `2.5 mm` (`0x40200000`), half-length `7.5 mm` (`0x40f00000`)
/// - (Retail PC `sh2pc.exe` `FUN_004f0910:635-637` also defines Maria Revolver `9`: `1.5 mm` / `3.5 mm`.)
#[inline]
#[must_use]
pub const fn shell_cylinder_dimensions(weapon: ShellWeaponKind) -> (f32, f32) {
    match weapon {
        ShellWeaponKind::Handgun => (2.0, 5.0),
        ShellWeaponKind::Shotgun => (4.0, 5.0),
        ShellWeaponKind::Rifle => (2.5, 7.5),
    }
}

/// Evaluates the PS2 GS fog keep factor (`F / 255.0` in `[0.0, 1.0]`, where `1.0` = un-fogged and
/// `0.0` = 100% fog color) from `efCartridgeDischargeDrawPolyF4` (`SLUS_202.28` `0x002237b0:945-956`).
#[must_use]
pub fn evaluate_cartridge_fog_keep(dist_mm: f32, lighting: &ShellCasingLighting) -> f32 {
    let denom = lighting.fog_far - lighting.fog_near;
    if denom <= 1e-3 || dist_mm <= 1e-3 {
        return 1.0;
    }
    let far = lighting.fog_far;
    let near = lighting.fog_near;
    let f_max = lighting.fog_max_gs;
    let f_min = lighting.fog_min_gs;
    let a = (far * f_max - near * f_min) / denom;
    let b = (far * near * (f_min - f_max)) / denom;
    let f_gs = (a + b / dist_mm.max(1.0)).clamp(0.0, 255.0);
    f_gs / 255.0
}

/// Evaluates the lit, fog-blended RGB `[0.0, 1.0]` for cylinder facet `face_idx` (`0..8`) at
/// world-space position `sample_pos` in PS2 mm.
///
/// Exact 1:1 port of `efCartridgeDrawCart` (`0x002230e0:595-600`) + `efCartridgeDischargeDrawPolyF4`
/// (`0x002237b0:957-982`) + `sh2pc.exe` `FUN_004f0910` (`0x004f0910:657-660,732-735`):
/// - Daytime (`!is_night`) or flashlight off (`!spotlight.enabled`):
///   `lit_u8 = clamp(base_u8 * (ambient_2x / 2.0), 0, 255)` = `clamp(base_u8 * ambient_rgb, 0, 255)`
/// - Nighttime (`is_night`) and flashlight on (`spotlight.enabled`):
///   `spot_u8 = clamp(base_u8 * spot_ratio, 0, 255)`
///   `amb_floor_u8 = ambient_2x * 128.0` (`0x002237b0:975`)
///   `lit_u8 = clamp(max(spot_u8, amb_floor_u8), 0, 255)`
/// - PS2 GS distance fog blend: `lerp(fog_color_rgb, lit_u8 / 255.0, fog_keep)`.
#[must_use]
pub fn evaluate_cartridge_face_rgb(
    face_idx: usize,
    sample_pos: Vec3,
    lighting: &ShellCasingLighting,
) -> [f32; 3] {
    let k = (face_idx % CARTRIDGE_CYLINDER_SIDES) as f32;
    let base_u8 = [
        CARTRIDGE_BASE_RGB_U8[0] + CARTRIDGE_FACE_RGB_STEP_U8[0] * k,
        CARTRIDGE_BASE_RGB_U8[1] + CARTRIDGE_FACE_RGB_STEP_U8[1] * k,
        CARTRIDGE_BASE_RGB_U8[2] + CARTRIDGE_FACE_RGB_STEP_U8[2] * k,
    ];
    // `HH_ClassWrapper_AmbientColor_Get` (`0x002697b0`): `2.0 * DrawEnvData::ambient`.
    let amb_2x = [
        lighting.ambient_rgb[0] * 2.0,
        lighting.ambient_rgb[1] * 2.0,
        lighting.ambient_rgb[2] * 2.0,
    ];

    let lit_u8 = if !lighting.is_night || !lighting.spotlight.enabled {
        [
            (base_u8[0] * (amb_2x[0] * 0.5)).clamp(0.0, 255.0),
            (base_u8[1] * (amb_2x[1] * 0.5)).clamp(0.0, 255.0),
            (base_u8[2] * (amb_2x[2] * 0.5)).clamp(0.0, 255.0),
        ]
    } else {
        let spot_ratio = spotlight_color_ratio(&lighting.spotlight, sample_pos);
        [
            (base_u8[0] * spot_ratio)
                .clamp(0.0, 255.0)
                .max(amb_2x[0] * 128.0)
                .clamp(0.0, 255.0),
            (base_u8[1] * spot_ratio)
                .clamp(0.0, 255.0)
                .max(amb_2x[1] * 128.0)
                .clamp(0.0, 255.0),
            (base_u8[2] * spot_ratio)
                .clamp(0.0, 255.0)
                .max(amb_2x[2] * 128.0)
                .clamp(0.0, 255.0),
        ]
    };

    let dist_mm = (sample_pos - lighting.camera_pos).length();
    let fog_keep = evaluate_cartridge_fog_keep(dist_mm, lighting);
    let inv_fog = 1.0 - fog_keep;
    [
        (lit_u8[0] / 255.0) * fog_keep + lighting.fog_color_rgb[0] * inv_fog,
        (lit_u8[1] / 255.0) * fog_keep + lighting.fog_color_rgb[1] * inv_fog,
        (lit_u8[2] / 255.0) * fog_keep + lighting.fog_color_rgb[2] * inv_fog,
    ]
}

/// Appends the 8-sided 3D cylinder quads for a single [`ShellCasing`] (`efCartridgeDrawCart`
/// `SLUS_202.28` `0x002230e0` / `sh2pc.exe` `FUN_004f0910` `0x004f0910`).
///
/// The cylinder cross-section lies in local `XY` with radius `radius_mm` and axis along local `Z`
/// (`±half_length_mm`), rotated `Z -> Y -> X` (`shRotMatrixZ`, `shRotMatrixY`, `shRotMatrixX`).
/// When resting on the floor (`rot_rad.x == 0`, `rot_rad.z == 0`), the casing lies horizontally
/// along `rot_rad.y`.
pub fn append_single_shell_cylinder_quads(
    s: &ShellCasing,
    lighting: &ShellCasingLighting,
    out: &mut Vec<GpuFxQuad>,
) {
    let (radius, half_len) = shell_cylinder_dimensions(s.weapon);
    let rot = Mat3::from_rotation_x(s.rot_rad.x)
        * Mat3::from_rotation_y(s.rot_rad.y)
        * Mat3::from_rotation_z(s.rot_rad.z);
    let world_axis = rot * Vec3::new(0.0, 0.0, half_len);

    out.reserve(CARTRIDGE_CYLINDER_SIDES);
    for k in 0..CARTRIDGE_CYLINDER_SIDES {
        let a0 = (k as f32 * CARTRIDGE_FACET_DEG_STEP).to_radians();
        let a1 = ((k + 1) as f32 * CARTRIDGE_FACET_DEG_STEP).to_radians();
        let p0 = Vec3::new(radius * a0.cos(), radius * a0.sin(), 0.0);
        let p1 = Vec3::new(radius * a1.cos(), radius * a1.sin(), 0.0);

        let world_center = s.pos + rot * ((p0 + p1) * 0.5);
        let world_chord_half = rot * ((p1 - p0) * 0.5);
        let rgb = evaluate_cartridge_face_rgb(k, world_center, lighting);

        out.push(GpuFxQuad {
            pos_mode: [world_center.x, world_center.y, world_center.z, 1.0],
            basis_x: [
                world_chord_half.x,
                world_chord_half.y,
                world_chord_half.z,
                0.0,
            ],
            basis_y: [world_axis.x, world_axis.y, world_axis.z, 0.0],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [rgb[0], rgb[1], rgb[2], 1.0],
        });
    }
}

/// Appends 8-sided 3D cylinder quads for every alive shell in [`ShellCasingSystem`] into `out`.
pub fn append_shell_casing_cylinder_quads(
    shells: &ShellCasingSystem,
    lighting: &ShellCasingLighting,
    out: &mut Vec<GpuFxQuad>,
) {
    out.reserve(shells.shells.len() * CARTRIDGE_CYLINDER_SIDES);
    for s in &shells.shells {
        if s.alive {
            append_single_shell_cylinder_quads(s, lighting, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::effects::FxRng;

    #[test]
    fn shell_dimensions_match_slus_and_sh2pc_tables() {
        assert_eq!(
            shell_cylinder_dimensions(ShellWeaponKind::Handgun),
            (2.0, 5.0)
        );
        assert_eq!(
            shell_cylinder_dimensions(ShellWeaponKind::Shotgun),
            (4.0, 5.0)
        );
        assert_eq!(
            shell_cylinder_dimensions(ShellWeaponKind::Rifle),
            (2.5, 7.5)
        );
    }

    #[test]
    fn resting_shell_emits_eight_horizontal_cylinder_facets() {
        let mut rng = FxRng::new(7);
        let mut sys = ShellCasingSystem::default();
        sys.spawn_shell(
            Vec3::new(100.0, -50.0, 200.0),
            ShellWeaponKind::Handgun,
            &mut rng,
        );
        sys.shells[0].pos = Vec3::new(100.0, 0.0, 200.0);
        sys.shells[0].rot_rad = Vec3::new(0.0, std::f32::consts::FRAC_PI_2, 0.0);
        sys.shells[0].moving = false;

        let mut quads = Vec::new();
        append_shell_casing_cylinder_quads(&sys, &ShellCasingLighting::default(), &mut quads);
        assert_eq!(quads.len(), 8);

        for q in &quads {
            // Oriented 3D quad mode, opaque alpha
            assert_eq!(q.pos_mode[3], 1.0);
            assert_eq!(q.color_alpha[3], 1.0);
            // Resting along yaw = +90 deg (+X axis): half-length is 5.0 mm along X, 0 along Y
            assert!((q.basis_y[0].abs() - 5.0).abs() < 1e-3);
            assert!(q.basis_y[1].abs() < 1e-4);
            // Center stays within cylinder radius (2.0 mm) of casing origin
            let dy = (q.pos_mode[1] - 0.0).abs();
            assert!(dy <= 2.0 + 1e-3);
        }
    }

    #[test]
    fn dark_room_unlit_vs_flashlight_lit_brass_matches_ef_cartridge() {
        let pos = Vec3::new(0.0, 0.0, 1000.0);
        let mut lighting = ShellCasingLighting {
            ambient_rgb: [0.05, 0.05, 0.05],
            is_night: true,
            spotlight: DustSpotlightParams {
                enabled: true,
                position_mm: Vec3::ZERO,
                direction: Vec3::Z,
                outer_cos: 0.7,
                range_mm: 4000.0,
            },
            camera_pos: Vec3::ZERO,
            fog_near: 3000.0,
            fog_far: 8000.0,
            fog_max_gs: 100.0,
            fog_min_gs: 255.0,
            fog_color_rgb: [0.0, 0.0, 0.0],
        };

        // Inside flashlight cone at 1000 mm along +Z:
        // spot_ratio = (1 - 1000/4000) * ((1 - 0.7) / (1 - 0.7)) = 0.75
        // facet 0 base = (182, 149, 16) -> lit = (136.5, 111.75, max(12.0, 12.8)=12.8) / 255
        let lit_f0 = evaluate_cartridge_face_rgb(0, pos, &lighting);
        let lit_f7 = evaluate_cartridge_face_rgb(7, pos, &lighting);
        assert!((lit_f0[0] - (182.0 * 0.75 / 255.0)).abs() < 1e-4);
        assert!((lit_f0[1] - (149.0 * 0.75 / 255.0)).abs() < 1e-4);
        assert!((lit_f0[2] - ((0.05 * 2.0 * 128.0) / 255.0)).abs() < 1e-4);
        // Facet 7 is brighter than facet 0 via +(10, 8, 1)*7 brass gradient
        assert!(lit_f7[0] > lit_f0[0]);
        assert!(lit_f7[1] > lit_f0[1]);

        // Outside flashlight cone (behind spotlight): drops to dark ambient floor (0.05 * 2 * 128 / 255)
        let dark_out = evaluate_cartridge_face_rgb(0, Vec3::new(0.0, 0.0, -1000.0), &lighting);
        let expected_floor = (0.05 * 2.0 * 128.0) / 255.0;
        for ch in dark_out {
            assert!((ch - expected_floor).abs() < 1e-4);
        }

        // Daytime (`is_night = false`): `base * ambient_rgb`
        lighting.is_night = false;
        lighting.ambient_rgb = [0.6, 0.6, 0.6];
        let day_f0 = evaluate_cartridge_face_rgb(0, pos, &lighting);
        assert!((day_f0[0] - (182.0 * 0.6 / 255.0)).abs() < 1e-4);
        assert!((day_f0[1] - (149.0 * 0.6 / 255.0)).abs() < 1e-4);
        assert!((day_f0[2] - (16.0 * 0.6 / 255.0)).abs() < 1e-4);
    }

    #[test]
    fn ps2_distance_fog_blends_toward_fog_color() {
        let lighting = ShellCasingLighting {
            ambient_rgb: [1.0, 1.0, 1.0],
            is_night: false,
            spotlight: DustSpotlightParams::default(),
            camera_pos: Vec3::ZERO,
            fog_near: 3000.0,
            fog_far: 8000.0,
            fog_max_gs: 100.0,
            fog_min_gs: 255.0,
            fog_color_rgb: [0.2, 0.2, 0.2],
        };
        let keep_near = evaluate_cartridge_fog_keep(3000.0, &lighting);
        let keep_far = evaluate_cartridge_fog_keep(8000.0, &lighting);
        assert!((keep_near - 1.0).abs() < 1e-4);
        assert!((keep_far - (100.0 / 255.0)).abs() < 1e-4);
    }
}
