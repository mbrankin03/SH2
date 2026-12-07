//! PS2 / SH2:EE grimy window & hospital glass door flashlight specular glint (`SH2-103`).
//!
//! # Attribution & Ground-Truth References
//! Restores the PS2 grimy glass flashlight specular highlight missing from the retail PC port,
//! ported 1:1 from the **Silent Hill 2: Enhanced Edition** team's `Patches/FlashlightReflection.cpp`
//! and `Patches/FlashlightReflection.h`, and cross-checked against PS2 `SLUS_202.28`
//! `sh2gfw_Set_SpecularAlpha` (`0x00181be0` in `GFW/sh2gfw_parse_and_packet.c`):
//! - `SPECULAR_POWER = 400.0` (`FlashlightReflection.cpp:20`)
//! - `specColor = { 0.4, 0.4, 0.4, 1.0 }` (`FlashlightReflection.cpp:19`)
//! - `windowVertexShader` / `vcolorVertexShader` (`FlashlightReflection.h:111-125, 355-369`):
//!   `H = normalize(normalize(flashLightPos - worldPos) + normalize(cameraPos - worldPos))`
//! - `windowPixelShader` (`FlashlightReflection.h:217-249`):
//!   `spec = pow(saturate(dot(H, N)), 400.0) * specColor * (1.0 - tex.a)`, masked by
//!   flashlight cone/attenuation and forward-facing check (`dot(frag - lightPos, spotDir) > 0`),
//!   with D3D8 `mul_x2` (`* 2.0`, line 242).
//! - `hospitalDoorPixelShader_stage0..3` (`FlashlightReflection.h:701-721`) &
//!   `FlashlightReflection.cpp:176-178`:
//!   `flashlightIntensity = GetConditionalFlashlightBrightnessRed() / 7.0`,
//!   `specColorInt = specColor * flashlightIntensity`.
//! - `CheckFlashlightAvailable` (`FlashlightReflection.cpp:297-316`):
//!   disables flashlight reflection in `R_TOWN_EAST (0x04)`, `R_TOWN_WEST (0x08)`, and
//!   `R_TOWN_LAKE (0x0E)` whenever daytime `WorldColor` has `R > 0 && G > 0 && B > 0`.

use glam::Vec3;

/// Specular Blinn-Phong exponent (`SPECULAR_POWER` in `FlashlightReflection.cpp:20`).
pub const FLASHLIGHT_REFLECTION_SPECULAR_POWER: f32 = 400.0;

/// Base specular reflection color scalar (`specColor = { 0.4, 0.4, 0.4 }` in `FlashlightReflection.cpp:19`).
pub const FLASHLIGHT_REFLECTION_SPEC_COLOR: f32 = 0.4;

/// Hospital door flashlight intensity divisor (`GetConditionalFlashlightBrightnessRed() / 7.0f`
/// in `FlashlightReflection.cpp:176`).
pub const HOSPITAL_DOOR_BRIGHTNESS_DIVISOR: f32 = 7.0;

/// D3D8 `mul_x2` multiplier applied in `windowPixelShader` (`FlashlightReflection.h:242`).
pub const WINDOW_SPECULAR_MUL_X2: f32 = 2.0;

/// Bit 8 flag packed into `MapVertex::shader_mode` (`in.shader_mode & 0x100u != 0u`) indicating
/// that a `.map` geometry batch uses an SH2:EE `D3DFMT_DXT4` (`fmt == 3`) grimy-glass texture
/// with a lit window/vcolor vertex shader (`mode & 0xff` in `{1, 2, 4, 5, 6, 7}`, matching
/// `WINDOW_VSHADER_ORIGINAL | VCOLOR_VSHADER_ORIGINAL` in `FlashlightReflection.cpp:98`).
pub const MAP_SHADER_FLAG_DXT4_GRIME_GLASS: u32 = 1 << 8;

/// Room ID for Silent Hill Town East (`R_TOWN_EAST = 0x04` in `Patches.h:162`).
pub const R_TOWN_EAST: u32 = 0x04;

/// Room ID for Silent Hill Town West (`R_TOWN_WEST = 0x08` in `Patches.h:166`).
pub const R_TOWN_WEST: u32 = 0x08;

/// Room ID for Toluca Lake (`R_TOWN_LAKE = 0x0E` in `Patches.h:172`).
pub const R_TOWN_LAKE: u32 = 0x0E;

/// Returns `true` when `MapMaterial::mode` (`mode & 0xff`) corresponds to a lit `.map` window or
/// vertex-colored geometry shader (`WINDOW_VSHADER_ORIGINAL` = `VS[5]`/`VS[7]` modes `1, 2, 6` or
/// `VCOLOR_VSHADER_ORIGINAL` = `VS[6]`/`VS[8]` modes `4, 5, 7`, `FlashlightReflection.cpp:98`).
#[inline]
#[must_use]
pub const fn is_lit_map_glass_shader_mode(raw_mode: u16) -> bool {
    matches!(raw_mode & 0xff, 1 | 2 | 4 | 5 | 6 | 7)
}

/// Evaluates SH2:EE `CheckFlashlightAvailable` (`FlashlightReflection.cpp:297-316`):
/// returns `true` (disabled) when in outdoor town/lake rooms (`R_TOWN_EAST`, `R_TOWN_WEST`,
/// `R_TOWN_LAKE`) during daytime (`world_color_rgb` has all three channels `> 0`).
#[inline]
#[must_use]
pub const fn is_flashlight_reflection_disabled_outdoor_day(
    room_id: u32,
    world_color_rgb: [u8; 3],
) -> bool {
    let is_outdoor_town = matches!(room_id, R_TOWN_EAST | R_TOWN_WEST | R_TOWN_LAKE);
    let is_daytime_world_color =
        world_color_rgb[0] > 0 && world_color_rgb[1] > 0 && world_color_rgb[2] > 0;
    is_outdoor_town && is_daytime_world_color
}

/// Evaluates the SH2:EE hospital-door specular intensity scalar (`FlashlightReflection.cpp:176, 267-275`):
/// `0.0` when disabled in daytime outdoors, otherwise `max(brightness_red, 0.0) / 7.0`.
#[inline]
#[must_use]
pub fn hospital_door_flashlight_intensity(brightness_red: f32, disabled_outdoor_day: bool) -> f32 {
    if disabled_outdoor_day || !brightness_red.is_finite() || brightness_red <= 0.0 {
        0.0
    } else {
        brightness_red / HOSPITAL_DOOR_BRIGHTNESS_DIVISOR
    }
}

/// Pure CPU reference evaluator for the SH2:EE `FlashlightReflection.{cpp,h}` Blinn-Phong grimy
/// glass specular equation (`windowPixelShader:217-245` & `hospitalDoorPixelShader:672-721`).
///
/// - `world_pos`, `flashlight_pos`, `camera_pos`: PS2 world millimeters.
/// - `normal`: unit surface normal.
/// - `spot_dir`: unit flashlight aim direction.
/// - `tex_alpha`: sampled albedo alpha (`[0.0, 1.0]`); specular is modulated by `(1.0 - tex_alpha)`.
/// - `flashlight_mask`: combined spotlight cone × distance attenuation × shadow visibility (`[0.0, 1.0]`).
/// - `intensity_scale`: `WINDOW_SPECULAR_MUL_X2` (`2.0`) for `.map` windows, or
///   `hospital_door_flashlight_intensity(...)` for `.mdl` hospital doors.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn eval_flashlight_grime_specular(
    world_pos: Vec3,
    normal: Vec3,
    flashlight_pos: Vec3,
    spot_dir: Vec3,
    camera_pos: Vec3,
    tex_alpha: f32,
    flashlight_mask: f32,
    intensity_scale: f32,
) -> Vec3 {
    if flashlight_mask <= 0.0 || intensity_scale <= 0.0 {
        return Vec3::ZERO;
    }
    let light_to_frag = world_pos - flashlight_pos;
    if light_to_frag.dot(spot_dir) <= 0.0 {
        return Vec3::ZERO;
    }
    let to_light = (flashlight_pos - world_pos).normalize_or_zero();
    let n = normal.normalize_or_zero();
    if n.dot(to_light) <= 0.0 {
        return Vec3::ZERO;
    }
    let to_cam = (camera_pos - world_pos).normalize_or_zero();
    let half_vec = (to_light + to_cam).normalize_or_zero();
    let n_dot_h = half_vec.dot(n).clamp(0.0, 1.0);
    let spec_lut = n_dot_h.powf(FLASHLIGHT_REFLECTION_SPECULAR_POWER);
    let grime_mask = (1.0 - tex_alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let scalar = FLASHLIGHT_REFLECTION_SPEC_COLOR
        * spec_lut
        * grime_mask
        * flashlight_mask.clamp(0.0, 1.0)
        * intensity_scale;
    Vec3::splat(scalar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_vector_blinn_phong_window_and_door_specular() {
        // Exact specular alignment: light and camera both directly along +Z normal at 1000 mm.
        let world_pos = Vec3::ZERO;
        let normal = Vec3::Z;
        let light_pos = Vec3::new(0.0, 0.0, 1000.0);
        let spot_dir = Vec3::NEG_Z;
        let cam_pos = Vec3::new(0.0, 0.0, 1000.0);

        // Grime alpha = 0.25 -> (1 - a) = 0.75, dot(H, N) = 1.0 -> 1^400 = 1.0.
        // Window (mul_x2 = 2.0): 0.4 * 1.0 * 0.75 * 1.0 * 2.0 = 0.6.
        let win = eval_flashlight_grime_specular(
            world_pos,
            normal,
            light_pos,
            spot_dir,
            cam_pos,
            0.25,
            1.0,
            WINDOW_SPECULAR_MUL_X2,
        );
        assert!((win.x - 0.6).abs() < 1e-6);
        assert!((win.y - 0.6).abs() < 1e-6);
        assert!((win.z - 0.6).abs() < 1e-6);

        // Fully opaque grime/frame (alpha = 1.0) -> (1 - a) = 0.0 -> zero specular.
        let opaque = eval_flashlight_grime_specular(
            world_pos,
            normal,
            light_pos,
            spot_dir,
            cam_pos,
            1.0,
            1.0,
            WINDOW_SPECULAR_MUL_X2,
        );
        assert_eq!(opaque, Vec3::ZERO);

        // Hospital door with brightness_red = 7.0 -> intensity = 1.0 -> 0.4 * 1.0 * 0.75 = 0.3.
        let door_int = hospital_door_flashlight_intensity(7.0, false);
        assert!((door_int - 1.0).abs() < 1e-6);
        let door = eval_flashlight_grime_specular(
            world_pos, normal, light_pos, spot_dir, cam_pos, 0.25, 1.0, door_int,
        );
        assert!((door.x - 0.3).abs() < 1e-6);

        // Off-axis angle: cos(theta) = 0.99 -> 0.99^400 ≈ 0.01795055.
        let cos_angle = 0.99_f32;
        let sin_angle = (1.0 - cos_angle * cos_angle).sqrt();
        let tilted_normal = Vec3::new(sin_angle, 0.0, cos_angle);
        let off_axis = eval_flashlight_grime_specular(
            world_pos,
            tilted_normal,
            light_pos,
            spot_dir,
            cam_pos,
            0.0,
            1.0,
            1.0,
        );
        let expected = 0.4 * cos_angle.powf(400.0);
        assert!((off_axis.x - expected).abs() < 1e-5);
    }

    #[test]
    fn forward_check_rejects_fragments_behind_flashlight() {
        let spec = eval_flashlight_grime_specular(
            Vec3::new(0.0, 0.0, 2000.0), // behind light aiming along -Z from z=1000
            Vec3::NEG_Z,
            Vec3::new(0.0, 0.0, 1000.0),
            Vec3::NEG_Z,
            Vec3::new(0.0, 0.0, 1500.0),
            0.0,
            1.0,
            WINDOW_SPECULAR_MUL_X2,
        );
        assert_eq!(spec, Vec3::ZERO);
    }

    #[test]
    fn outdoor_daytime_disable_matches_check_flashlight_available() {
        // Daytime outdoors (`R_TOWN_EAST`, `R_TOWN_WEST`, `R_TOWN_LAKE` with RGB > 0): disabled.
        assert!(is_flashlight_reflection_disabled_outdoor_day(
            R_TOWN_EAST,
            [128, 128, 128]
        ));
        assert!(is_flashlight_reflection_disabled_outdoor_day(
            R_TOWN_WEST,
            [1, 1, 1]
        ));
        assert!(is_flashlight_reflection_disabled_outdoor_day(
            R_TOWN_LAKE,
            [64, 64, 64]
        ));
        assert_eq!(hospital_door_flashlight_intensity(7.0, true), 0.0);

        // Nighttime outdoors (any WorldColor channel == 0): enabled.
        assert!(!is_flashlight_reflection_disabled_outdoor_day(
            R_TOWN_EAST,
            [0, 0, 0]
        ));
        assert!(!is_flashlight_reflection_disabled_outdoor_day(
            R_TOWN_WEST,
            [10, 0, 10]
        ));

        // Indoor rooms (Apartments / Brookhaven Hospital): always enabled even with non-zero WorldColor.
        assert!(!is_flashlight_reflection_disabled_outdoor_day(
            0x06,
            [128, 128, 128]
        ));
        assert!(!is_flashlight_reflection_disabled_outdoor_day(
            0x0B,
            [128, 128, 128]
        ));
    }
}
