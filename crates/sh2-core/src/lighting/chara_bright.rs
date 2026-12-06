//! Character room-brightness evaluation (`sh2gfw_Check_CharaDarkOrBright` @ `SLUS_202.28`
//! `0x0012f6d0` -> `FUN_0012f740` `0x0012f740`; `sh2pc.exe` `FUN_005081b0` `0x005081b0`).
//!
//! Evaluates Team Silent's per-character light influence pipeline:
//! - `sh2gfw_set_CommonCharacterLight` (`SLUS_202.28` `0x00130d20`) populates `light_work` from
//!   `DrawEnvData` spotlights (`+0x08`, `l <= spot_num`) and point lights (`+0x07`, `l < point_num`).
//! - `UpdateIntensity` (`SLUS_202.28` `0x00126120`) computes luminance
//!   `intensity = |dot(rgb, (0.3, 0.6, 0.1))|` using `0x002a9540`.
//! - `UpdateFParam` (`SLUS_202.28` `0x00126170`) & `sh_Kari_LightSetSpot` (`0x001265f0`)
//!   precompute linear distance falloff `(fparam_a, fparam_b)` and spotlight cone spread.
//! - `CalcInfluence` (`SLUS_202.28` `0x001269b0`) & `UpdateExtras` (`0x00127360`) rank active
//!   point (`type 2`) and spot (`type 3`) lights by `influence = intensity * atten` using
//!   `radius$946` (`0x002a9700` = `800.0` mm) and store the strongest light's influence in
//!   `_ShadowLightWork[i] + 0x0c` via `sh2gfw_Store_ShadowLight` (`0x0012f7f0`).
//! - `sh2gfw_Check_CharaDarkOrBright` returns `true` (BRIGHT) iff
//!   `strongest_influence - inf_hosei$1029 > 0.0`, where `inf_hosei$1029` (`SLUS_202.28`
//!   `0x002a97f8` / `sh2pc.exe` `_DAT_0089ff78` `0x0089ff78`) = `0.1f` (`0x3dcccccd`).

use glam::Vec3;

use super::draw_env::{
    lookup_draw_env_for_time, DrawEnvBgSpotlight, DrawEnvData, DrawEnvPointLight,
};

/// Brightness influence threshold `inf_hosei$1029` (`SLUS_202.28` `0x002a97f8` = `0x3dcccccd`,
/// `sh2pc.exe` `_DAT_0089ff78` `0x0089ff78` = `0x3dcccccd`).
///
/// A character or item subcharacter is considered BRIGHT (`sh2gfw_Check_CharaDarkOrBright` returns
/// `true`) when `strongest_influence - CHARA_BRIGHT_THRESHOLD > 0.0`.
pub const CHARA_BRIGHT_THRESHOLD: f32 = 0.1;

/// Luminance dot-product weights used by `UpdateIntensity` (`SLUS_202.28` `0x00126120`, vector at
/// `0x002a9540`: `(0.3f, 0.6f, 0.1f, 0.0f)`).
pub const LIGHT_INTENSITY_LUMA_WEIGHTS: [f32; 3] = [0.3, 0.6, 0.1];

/// Character bounding radius in PS2 mm passed to `LightUpdateInfoByPos` -> `UpdateExtras` ->
/// `CalcInfluence` (`SLUS_202.28` `radius$946` @ `0x002a9700` = `0x44480000`,
/// `Chacter_Draw/model3_sub_n.c:207`).
pub const CHARA_LIGHT_BOUNDING_RADIUS_MM: f32 = 800.0;

/// Spotlight cone spread bias factor in `sh_Kari_LightSetSpot` (`SLUS_202.28` `0x001265f0`,
/// `Chacter_Draw/light_n.c:257`: `__s[0x23] = -cos_outer * 0.8`).
pub const SPOT_SPREAD_BIAS_SCALE: f32 = 0.8;

/// Computes scalar light intensity matching `UpdateIntensity` (`SLUS_202.28` `0x00126120`,
/// `Chacter_Draw/light_n.c:74-84`): `|dot(rgb, (0.3, 0.6, 0.1))|`.
#[inline]
#[must_use]
pub fn update_light_intensity(rgb: [f32; 3]) -> f32 {
    (rgb[0] * LIGHT_INTENSITY_LUMA_WEIGHTS[0]
        + rgb[1] * LIGHT_INTENSITY_LUMA_WEIGHTS[1]
        + rgb[2] * LIGHT_INTENSITY_LUMA_WEIGHTS[2])
        .abs()
}

/// Evaluates linear distance attenuation matching `UpdateFParam` (`SLUS_202.28` `0x00126170`) and
/// `CalcInfluence` (`SLUS_202.28` `0x001269b0`, `Chacter_Draw/light_n.c:381-382`):
/// `clamp(fparam_b + fparam_a * (dist - char_radius), 0.0, 1.0)` where
/// `fparam_a = 1.0 / (near_dist - far_dist)` and `fparam_b = -(fparam_a * far_dist)`.
#[inline]
#[must_use]
pub fn calc_distance_attenuation(
    dist: f32,
    char_radius: f32,
    near_dist: f32,
    far_dist: f32,
) -> f32 {
    if far_dist <= 0.0 {
        return 0.0;
    }
    let denom = near_dist - far_dist;
    if denom.abs() <= 1e-6 {
        return if dist - char_radius <= near_dist {
            1.0
        } else {
            0.0
        };
    }
    let fparam_a = 1.0 / denom;
    let fparam_b = -(fparam_a * far_dist);
    (fparam_b + fparam_a * (dist - char_radius)).clamp(0.0, 1.0)
}

/// Evaluates `CalcInfluence` (`SLUS_202.28` `0x001269b0`) for a room `DrawEnvData` point light
/// (`type 2`, loaded by `sh2gfw_set_CommonCharacterLight` `0x00130d20` at `+0x07`).
#[inline]
#[must_use]
pub fn calc_point_light_influence(
    target_pos: Vec3,
    char_radius: f32,
    light: &DrawEnvPointLight,
) -> f32 {
    if !light.is_active() {
        return 0.0;
    }
    let dist = (target_pos - Vec3::from_array(light.position)).length();
    let f = calc_distance_attenuation(dist, char_radius, light.near_dist, light.far_dist);
    update_light_intensity(light.color) * f
}

/// Evaluates `CalcInfluence` (`SLUS_202.28` `0x001269b0`) + `sh_Kari_LightSetSpot` (`0x001265f0`)
/// for an active room `DrawEnvData` BG spotlight (`type 3`, loaded at `+0x08`).
///
/// Outside the spotlight cone (`dot(dir_to_target, spot_dir) <= cos_outer * 0.8`), cone
/// attenuation is `0.0` so unlit positions in rooms such as `ap30` (Wood Side Room 205) remain
/// dark.
#[inline]
#[must_use]
pub fn calc_bg_spot_influence(
    target_pos: Vec3,
    char_radius: f32,
    spot: &DrawEnvBgSpotlight,
) -> f32 {
    let intensity = update_light_intensity(spot.color);
    if intensity <= 0.0 || spot.far_dist <= 0.0 {
        return 0.0;
    }
    let to_target = target_pos - Vec3::from_array(spot.position);
    let dist = to_target.length();
    let f_dist = calc_distance_attenuation(dist, char_radius, spot.near_dist, spot.far_dist);
    if f_dist <= 0.0 {
        return 0.0;
    }
    let f_cone = if dist > 1e-4 {
        let dir_to_target = to_target / dist;
        let spot_dir = Vec3::from_array(spot.direction).normalize_or_zero();
        if spot_dir.length_squared() <= 1e-6 {
            0.0
        } else {
            (-(spot.cos_outer * SPOT_SPREAD_BIAS_SCALE) + dir_to_target.dot(spot_dir))
                .clamp(0.0, 1.0)
        }
    } else {
        1.0
    };
    if f_cone <= 0.0 {
        return 0.0;
    }
    intensity * f_dist * f_cone
}

/// Evaluates the strongest room light influence at `target_pos` (PS2 world mm), mirroring
/// `sh2gfw_set_CommonCharacterLight` (`0x00130d20`) -> `UpdateExtras` (`0x00127360`) ->
/// `CompareByInfluence` (`0x00126c00`) -> `sh2gfw_Store_ShadowLight` (`0x0012f7f0`).
#[must_use]
pub fn max_room_chara_light_influence(
    target_pos: Vec3,
    draw_env: &DrawEnvData,
    bg_spot_active: bool,
) -> f32 {
    let mut strongest = 0.0_f32;
    for pt in draw_env.active_point_lights() {
        let inf = calc_point_light_influence(target_pos, CHARA_LIGHT_BOUNDING_RADIUS_MM, pt);
        if inf > strongest {
            strongest = inf;
        }
    }
    if bg_spot_active {
        if let Some(spot) = draw_env.bg_spotlight.as_ref() {
            let inf = calc_bg_spot_influence(target_pos, CHARA_LIGHT_BOUNDING_RADIUS_MM, spot);
            if inf > strongest {
                strongest = inf;
            }
        }
    }
    strongest
}

/// Evaluates `sh2gfw_Check_CharaDarkOrBright` (`SLUS_202.28` `0x0012f6d0` -> `FUN_0012f740`
/// `0x0012f740`; `sh2pc.exe` `FUN_005081b0` `0x005081b0`) at `target_pos` (PS2 world mm).
///
/// Returns `true` (BRIGHT) iff the strongest room point/BG-spot light influence exceeds
/// [`CHARA_BRIGHT_THRESHOLD`] (`0.1f`, `inf_hosei$1029` @ `0x002a97f8` / `_DAT_0089ff78`
/// @ `0x0089ff78`).
///
/// Examples verified against retail `AP_DrawEnvData`:
/// - `ap22` (`AP_DrawEnvData[1]`, `0x003643c0`): `point_num = 5` lobby point lights -> **BRIGHT**
///   without flashlight.
/// - `ap30` (`AP_DrawEnvData[3]`, `0x003647a0`): `point_num = 0`, single narrow mannequin BG spot
///   disabled after pickup -> **DARK** outside the beam / with flashlight OFF.
#[inline]
#[must_use]
pub fn sh2gfw_check_chara_dark_or_bright(
    target_pos: Vec3,
    draw_env: &DrawEnvData,
    bg_spot_active: bool,
) -> bool {
    max_room_chara_light_influence(target_pos, draw_env, bg_spot_active) - CHARA_BRIGHT_THRESHOLD
        > 0.0
}

/// Evaluates `sh2gfw_Get_NightOrDay` from a room's `DrawEnvData` `+0x09` (`shadow_darkness` /
/// `night_or_day`, `SLUS_202.28` `SetupDrawEnvData` `0x00251370`).
///
/// Returns `true` when the room is a night/dark environment (`+0x09 != 0`), and `false` for
/// bright daytime environments (`+0x09 == 0`).
#[inline]
#[must_use]
pub const fn draw_env_is_night_or_day(draw_env: &DrawEnvData) -> bool {
    draw_env.shadow_darkness != 0
}

/// Parses a lowercase or uppercase room code (e.g. `"ap22"`, `"er01"`, `"cb54"`) into its
/// `(stage_code, room_no)` pair for [`lookup_draw_env_for_time`].
#[must_use]
pub fn parse_room_code_for_draw_env(room_code: &str) -> Option<(&str, u16)> {
    let trimmed = room_code.trim();
    let alpha_len = trimmed.bytes().take_while(u8::is_ascii_alphabetic).count();
    if alpha_len == 0 || alpha_len >= trimmed.len() {
        return None;
    }
    let prefix = &trimmed[..alpha_len];
    let room_no = trimmed[alpha_len..].parse::<u16>().ok()?;
    Some((prefix, room_no))
}

/// Resolves the active [`DrawEnvData`] for a room code (e.g. `"ap22"`, `"ap30"`, `"er01"`)
/// using [`lookup_draw_env_for_time`].
#[must_use]
pub fn lookup_draw_env_by_room_code(
    room_code: &str,
    is_night: bool,
) -> Option<&'static DrawEnvData> {
    let (prefix, room_no) = parse_room_code_for_draw_env(room_code)?;
    lookup_draw_env_for_time(prefix, room_no, is_night)
}

/// Returns `true` when the active room's `DrawEnvData` BG spotlight (`+0x08`) is currently active
/// (`SLUS_202.28` `sh2gde_CheckSpot_JmsOrBG` `0x00175700`, `sh2pc.exe` `0x0059bae0` / `0x0047c910`):
/// - `ap30` (Wood Side Room 205): active only before flashlight pickup (`!has_flashlight`).
/// - `ru05` / `ru09` (Lakeview Hotel Otherworld): permanently active.
#[inline]
#[must_use]
pub fn is_bg_spot_active_for_room(room_code: &str, has_flashlight: bool) -> bool {
    if room_code.eq_ignore_ascii_case("ap30") {
        !has_flashlight
    } else {
        room_code.eq_ignore_ascii_case("ru05") || room_code.eq_ignore_ascii_case("ru09")
    }
}

/// Resolves `(draw_env, is_night_or_day)` for the active stage/room using `DrawEnvData` `+0x09`
/// (`sh2gfw_Get_NightOrDay`), falling back to the stage's canonical default room if `room_code`
/// carries a stale prefix from a previous stage (e.g. `"er01"` after switching `current_stage` to
/// Stage 7 Apartments) and to `stage_is_night` when no `DrawEnvData` table matches.
#[must_use]
pub fn resolve_room_night_or_day(
    stage_id: u16,
    room_code: &str,
    stage_is_night: bool,
) -> (Option<&'static DrawEnvData>, bool) {
    let effective_room = match crate::room_loader::default_room_id_for_stage(stage_id) {
        Some(default_room) => {
            let cur_prefix = parse_room_code_for_draw_env(room_code).map(|(p, _)| p);
            let def_prefix = parse_room_code_for_draw_env(default_room).map(|(p, _)| p);
            match (cur_prefix, def_prefix) {
                (Some(cp), Some(dp)) if !cp.eq_ignore_ascii_case(dp) => default_room,
                _ => room_code,
            }
        }
        None => room_code,
    };
    let draw_env = lookup_draw_env_by_room_code(effective_room, stage_is_night);
    let is_night = draw_env.map_or(stage_is_night, draw_env_is_night_or_day);
    (draw_env, is_night)
}

/// Evaluates whether a character or item at `target_pos` (PS2 world mm) is lit by room point/spot
/// lights via [`sh2gfw_check_chara_dark_or_bright`] (`SLUS_202.28` `0x0012f6d0`, `sh2pc.exe`
/// `0x005081b0`).
#[must_use]
pub fn is_position_lit_by_room_lights(
    room_code: &str,
    stage_is_night: bool,
    target_pos: Vec3,
    has_flashlight: bool,
) -> bool {
    let Some(draw_env) = lookup_draw_env_by_room_code(room_code, stage_is_night) else {
        return false;
    };
    let bg_spot_active = is_bg_spot_active_for_room(room_code, has_flashlight);
    sh2gfw_check_chara_dark_or_bright(target_pos, draw_env, bg_spot_active)
}
