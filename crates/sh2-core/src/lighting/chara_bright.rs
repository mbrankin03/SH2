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
/// - `ru05` / `ru09` (Lakeview Hotel Otherworld): permanently active (`*piVar1 != 0xd0005 && != 0xd0009`).
/// - `ma*` (Born From a Wish Baldwin Mansion, `0x10xxxx`): permanently exempt from `FUN_0047c910`
///   reset (`(*puVar2 & 0xff0000) != 0x100000`, `sh2pc_00470000.c:9577`).
#[inline]
#[must_use]
pub fn is_bg_spot_active_for_room(room_code: &str, has_flashlight: bool) -> bool {
    if room_code.eq_ignore_ascii_case("ap30") {
        !has_flashlight
    } else if room_code.eq_ignore_ascii_case("ru05") || room_code.eq_ignore_ascii_case("ru09") {
        true
    } else {
        room_code
            .trim()
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("ma"))
    }
}

/// Resolves raw `(&'static DrawEnvData, is_night_or_day)` matching `SLUS_202.28`
/// `Set_DrawEnvData` (`0x00251060`, `GFW/sh2_DrawEnvData.c:220-252`) -> `SetLightMode`
/// (`0x0017e1c0`) -> `sh2gfw_Get_NightOrDay` (`0x0017e1a0`) and retail `sh2pc.exe`
/// `FUN_0047c2d0` (`0x0047c2d0:9270-9325`):
///
/// - Town East (`"CB"`, `uVar3 == 2`) & Town West (`"CC"`, `uVar3 == 3`): Born From a Wish
///   (`DAT_01dbc00c == 1`) forces Daytime (`SetLightMode(0)`, `0xFFFFFFFE`); otherwise Event Flag
///   `251` (`_DAT_0112644c >> 0x1b & 1` / `DAT_01f7a9fc & 0x8000000`) directly drives both
///   `SetLightMode` and the Day/Night wildcard lookup.
/// - East Restroom / Outdoor Interior (`"ER"`, `uVar3 == 6`): Event Flag `251` directly drives
///   `SetLightMode(0)` / `SetLightMode(1)` even when the fallback `ER_DrawEnvData[3]` (`0xFFFF`)
///   entry has `shadow_darkness == 0`.
/// - All other stages: `DrawEnvData.shadow_darkness` (`+0x09`) directly determines
///   `SetLightMode` (`sh2gfw_Get_NightOrDay() != 0`) via [`draw_env_is_night_or_day`].
#[must_use]
pub fn resolve_raw_draw_env_and_night_mode(
    stage_code: &str,
    room_num: u16,
    stage_is_night: bool,
    scenario: crate::scenario::ScenarioKind,
) -> (Option<&'static DrawEnvData>, bool) {
    let is_town = stage_code.eq_ignore_ascii_case("CB") || stage_code.eq_ignore_ascii_case("CC");
    let is_er = stage_code.eq_ignore_ascii_case("ER");
    let is_bfw_town = scenario == crate::scenario::ScenarioKind::BornFromAWish && is_town;
    let lookup_night = stage_is_night && !is_bfw_town;
    let draw_env = lookup_draw_env_for_time(stage_code, room_num, lookup_night);
    let is_night = if is_town || is_er {
        lookup_night
    } else {
        draw_env.map_or(lookup_night, draw_env_is_night_or_day)
    };
    (draw_env, is_night)
}

/// Resolves `(draw_env, is_night_or_day)` with [`crate::lighting::apply_draw_env_fixes`] applied,
/// matching `SLUS_202.28` `Set_DrawEnvData` (`0x00251060:220-252`) -> `sh2gfw_Get_NightOrDay`
/// (`0x0017e1a0`) and `sh2pc.exe` `FUN_0047c2d0` (`0x0047c2d0:9270-9325`).
#[must_use]
pub fn resolve_room_draw_env_and_night_mode(
    stage_code: &str,
    room_num: u16,
    effective_room_code: &str,
    stage_is_night: bool,
    scenario: crate::scenario::ScenarioKind,
    lighting_profile: crate::config::LightingProfile,
) -> (Option<DrawEnvData>, bool) {
    let (raw_env, is_night) =
        resolve_raw_draw_env_and_night_mode(stage_code, room_num, stage_is_night, scenario);
    let draw_env = raw_env.map(|raw| {
        let mut env =
            crate::lighting::apply_draw_env_fixes(raw, effective_room_code, lighting_profile);
        crate::lighting::stage_draw_hooks::apply_bfwa_apartment_ambient_rescale(&mut env, scenario);
        env
    });
    (draw_env, is_night)
}

/// Computes the normalized ambient multiplier (`1.0` in strict Vanilla PS2, or clamped
/// `EnemyRevealLighting` scale when active in Enhanced/Native modes).
///
/// Actual per-room ambient brightness comes 1:1 from `DrawEnvData.ambient` via
/// `SpotlightUniforms::set_draw_env_constants` (`sh2pc.exe` `FUN_0047a090` / `FUN_00479da0`
/// and `SLUS_202.28` `Model3UpdateGlobalAmbient` `0x00128e70`), with zero invented scale factors.
#[inline]
#[must_use]
pub fn resolve_base_ambient_scale(enemy_reveal_scale: f32) -> f32 {
    if enemy_reveal_scale < 1.0 {
        enemy_reveal_scale.max(crate::lighting::ENEMY_REVEAL_MIN_LEVEL)
    } else {
        1.0
    }
}

/// Resolves `(draw_env, is_night_or_day)` for the active stage/room using exact `Set_DrawEnvData`
/// (`0x00251060`) / `FUN_0047c2d0` (`0x0047c2d0`) `SetLightMode` rules (`sh2gfw_Get_NightOrDay`),
/// falling back to the stage's canonical default room if `room_code` carries a stale prefix from a
/// previous stage (e.g. `"er01"` after switching `current_stage` to Stage 7 Apartments) and to
/// `stage_is_night` when no `DrawEnvData` table matches.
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
    let Some((prefix, room_no)) = parse_room_code_for_draw_env(effective_room) else {
        return (None, stage_is_night);
    };
    resolve_raw_draw_env_and_night_mode(
        prefix,
        room_no,
        stage_is_night,
        crate::scenario::ScenarioKind::LetterFromSilentHeaven,
    )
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LightingProfile;
    use crate::scenario::ScenarioKind;

    #[test]
    fn night_or_day_matches_set_draw_env_data_00251060_and_fun_0047c2d0() {
        // `HP[2]` rm=125 (`amb=0.50, sd=1`), `RR[19]` rm=91 (`amb=0.65, sd=1`), `RU[2]` rm=21
        // (`amb=0.60, sd=1`) are Night (`sh2gfw_Get_NightOrDay() == 1`) despite ambient >= 0.45.
        for (stage, room, code) in [("HP", 125, "hp125"), ("RR", 91, "rr91"), ("RU", 21, "ru21")] {
            let (env, is_night) = resolve_room_draw_env_and_night_mode(
                stage,
                room,
                code,
                false,
                ScenarioKind::LetterFromSilentHeaven,
                LightingProfile::Ps2Authentic,
            );
            assert!(env.is_some(), "{code} must resolve DrawEnvData");
            assert!(is_night, "{code} must be Night (shadow_darkness == 1)");
        }

        // `RU[10]` rm=73 Final Boss Rooftop (`amb=0.15, sd=0`) is Day despite ambient < 0.45.
        let (ru73, ru73_night) = resolve_room_draw_env_and_night_mode(
            "RU",
            73,
            "ru73",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(ru73.is_some());
        assert!(!ru73_night, "ru73 must be Day (shadow_darkness == 0)");

        // Stage `ER` (`uVar3 == 6`) sets `SetLightMode` directly from Flag 251 (`stage_is_night`),
        // even when `ER_DrawEnvData[3]` (`0xFFFF`) fallback has `shadow_darkness == 0`.
        let (_, er01_day) = resolve_room_draw_env_and_night_mode(
            "ER",
            1,
            "er01",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(!er01_day);
        let (_, er01_night) = resolve_room_draw_env_and_night_mode(
            "ER",
            1,
            "er01",
            true,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(
            er01_night,
            "ER with Flag 251 set must be Night per Set_DrawEnvData 0x00251060:241"
        );
        let (_, er01_night_unified) = resolve_room_night_or_day(6, "er01", true);
        assert!(er01_night_unified);

        // `CB`/`CC` obey Flag 251 in Main Scenario, while Born From a Wish forces Day
        // (`sh2pc.exe` `FUN_0047c2d0` `0x0047c2d0:9271-9279`).
        let (_, cb_day) = resolve_room_draw_env_and_night_mode(
            "CB",
            54,
            "cb54",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(!cb_day);
        let (_, cb_night) = resolve_room_draw_env_and_night_mode(
            "CB",
            54,
            "cb54",
            true,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(cb_night);
        let (_, cb_bfw) = resolve_room_draw_env_and_night_mode(
            "CB",
            54,
            "cb54",
            true,
            ScenarioKind::BornFromAWish,
            LightingProfile::Ps2Authentic,
        );
        assert!(!cb_bfw);
    }

    #[test]
    fn base_ambient_scale_has_no_heuristic_multiplier() {
        assert!((resolve_base_ambient_scale(1.0) - 1.0).abs() < 1e-6);
        assert!((resolve_base_ambient_scale(0.7) - 0.7).abs() < 1e-6);
        assert!(
            (resolve_base_ambient_scale(0.01) - crate::lighting::ENEMY_REVEAL_MIN_LEVEL).abs()
                < 1e-6
        );
    }
}
