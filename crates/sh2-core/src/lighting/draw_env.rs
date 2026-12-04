//! Per-room PS2 `DrawEnvData` lighting & atmosphere lookup (`GFW/sh2_DrawEnvData.c`,
//! `SLUS_202.28` `Set_DrawEnvData` @ `0x00251060`, `SetupDrawEnvData` @ `0x00251370`,
//! `Get_NowDrawEnvData` @ `0x00250e30`).

use super::draw_env_tables::ALL_STAGE_DRAW_ENV_TABLES;

/// Event flag index (`625`) indicating the Wood Side Room 205 mannequin flashlight pickup
/// (`sh2pc.exe` `0x50a010` / `env_flash_off_level`).
pub const FLAG_WOODSIDE_FLASHLIGHT_PICKUP: u16 = 625;

/// Room ambient scale before picking up the flashlight in Wood Side Apartments Room 205 (`0x50a010`).
pub const ENV_FLASH_OFF_PRE_PICKUP: f32 = 1.0;

/// Room ambient scale after picking up the flashlight (or when Flag `625` is set) (`0x50a010`).
pub const ENV_FLASH_OFF_POST_PICKUP: f32 = 0.3;

/// One of the 3 directional lights embedded in `DrawEnvData` (`+0x10..+0x6f`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawEnvDirectionalLight {
    /// Light direction vector in PS2 world space (Y-down).
    pub direction: [f32; 3],
    /// Linear RGB light color.
    pub color: [f32; 3],
}

/// One of the up to 4 room-local point/fake lights embedded in `DrawEnvData` (`+0xb0..+0x1af`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawEnvPointLight {
    /// Linear RGB light color.
    pub color: [f32; 3],
    /// Near attenuation distance in PS2 mm.
    pub near_dist: f32,
    /// Far attenuation cutoff distance in PS2 mm.
    pub far_dist: f32,
    /// World-space light position in PS2 mm (Y-down).
    pub position: [f32; 3],
}

impl DrawEnvPointLight {
    /// Returns `true` when this point light slot has non-zero color and a positive far radius.
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.far_dist > 1.0
            && (self.color[0].abs() > 1e-4
                || self.color[1].abs() > 1e-4
                || self.color[2].abs() > 1e-4)
    }
}

/// Background / fake spotlight embedded in `DrawEnvData` (`+0xb0..+0xef`, 64 bytes) when
/// `bg_spot_mode` (`+0x08`) != `0xff` (`SLUS_202.28` `sh2gde_CheckSpot_JmsOrBG` `0x00175700`,
/// `sh2gde_Get_BGSpotPos` `0x00175750` `+0xd0`, `sh2gde_Get_BGSpotDir` `0x00175780` `+0xe0`,
/// `SetupDrawEnvData` `0x00251370:324-330`, `AP_DrawEnvData[3]` `0x003641d0 + 3 * 0x1f0`).
///
/// Used for Wood Side Room 205 (`ap30`) glowing flashlight on Mary's dress (`[-20000, -720, 20000]`),
/// toggled off once Flashlight (`item 18`) is acquired (`sh2pc.exe` `0x0059bae0` / `0x0047c8f0` /
/// `0x0047c910`), as well as permanent BG spotlights in Lakeview Hotel `ru05` (`0xd0005`) and `ru09`
/// (`0xd0009`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawEnvBgSpotlight {
    /// Linear RGB spotlight color (`+0xb0..+0xbb`, e.g. `[7.0, 7.0, 7.0]` in `ap30`).
    pub color: [f32; 3],
    /// Inner cone / intensity parameter (`+0xbc`, e.g. `1500.0` in `ap30`).
    pub inner_dist: f32,
    /// Outer cone cosine (`+0xc0`, e.g. `0.642` in `ap30`).
    pub cos_outer: f32,
    /// Near attenuation distance in PS2 mm (`+0xc8`, e.g. `1500.0` in `ap30`).
    pub near_dist: f32,
    /// Far attenuation cutoff distance in PS2 mm (`+0xcc`, e.g. `5000.0` in `ap30`).
    pub far_dist: f32,
    /// World-space spotlight origin in PS2 mm (`+0xd0..+0xdb`, `sh2gde_Get_BGSpotPos`).
    pub position: [f32; 3],
    /// Normalized world-space spotlight direction (`+0xe0..+0xeb`, `sh2gde_Get_BGSpotDir`).
    pub direction: [f32; 3],
}

/// Authentic PS2 `DrawEnvData` (`0x1f0` = 496 bytes in `SLUS_202.28` `GFW/sh2_DrawEnvData.c`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawEnvData {
    /// Target room number (`+0x00`, or `0xFFFF` for stage-wide wildcard/default).
    pub room_no: u16,
    /// PS2 stage identifier (`+0x02`, e.g. `6` = ER, `9` = AP, `0xFFFF` = wildcard).
    pub stage_id: u16,
    /// Stage environment flags (`+0x04..+0x06`).
    pub flags: u32,
    /// Number of populated room point lights in [`Self::point_lights`] (`+0x07`, `0..=5`).
    pub point_light_count: u8,
    /// Background / fake spotlight mode byte (`+0x08`, `sh2gde_CheckSpot_JmsOrBG` `0x00175700`,
    /// `sh2gde_SetSpot_JmsOrBG` `0x00175eb0`): `0x00` = BG spotlight slot 0 active (e.g. `ap30`,
    /// `ru05`, `ru09`), `0x01` = directional BG spotlight, `0xff` = disabled / James flashlight.
    pub bg_spot_mode: u8,
    /// Room shadow darkness byte (`+0x09`; `0` triggers floor drop-shadow flattening instead of
    /// spotlight stencil shadow volumes, `sh2pc.exe` `0x5a7c90`).
    pub shadow_darkness: u8,
    /// Framebuffer clear color RGB (`+0x08..+0x0b` legacy packed slice).
    pub clear_color_rgb: [u8; 3],
    /// 3 directional lights (`+0x10..+0x6f`).
    pub directional_lights: [DrawEnvDirectionalLight; 3],
    /// Flashlight spotlight RGB color (`+0x70..+0x7b`).
    pub flashlight_color: [f32; 3],
    /// Flashlight inner attenuation distance in PS2 mm (`+0x7c`, typically `1500.0`).
    pub flashlight_inner_dist: f32,
    /// Flashlight start distance in PS2 mm (`+0x80`, typically `1500.0`).
    pub flashlight_start_dist: f32,
    /// Flashlight maximum reach in PS2 mm (`+0x88`, `6000.0` on PS2, `8500.0` with SH2:EE).
    pub flashlight_range: f32,
    /// Flashlight outer cone half-angle in radians (`+0x8c`, typically `0.785398` = $\pi/4$).
    pub flashlight_outer_rad: f32,
    /// Camera near clip plane in PS2 mm (`+0x98`).
    pub clip_near: f32,
    /// Camera far clip plane in PS2 mm (`+0x94`).
    pub clip_far: f32,
    /// Fog near distance in PS2 mm (`+0xa4`).
    pub fog_near: f32,
    /// Fog far distance in PS2 mm (`+0xa0`).
    pub fog_far: f32,
    /// Fog maximum alpha/density floor in PS2 GS 0..255 units (`+0xa8`, `DAT_002adac8`,
    /// `SetupDrawEnvData` `0x00251370:354,382`; Day default `20.0`, Night default `100.0`).
    pub fog_max: f32,
    /// Fog minimum alpha/density ceiling in PS2 GS 0..255 units (`+0xac`, `DAT_002adacc`,
    /// `SetupDrawEnvData` `0x00251370:355,383`; Day default `235.0`, Night default `255.0`).
    pub fog_min: f32,
    /// Up to 5 room-local point/fake lights (`+0xb0, +0xe0, +0x110, +0x140, +0x170`, stride `0x30` = 48 bytes).
    pub point_lights: [DrawEnvPointLight; 5],
    /// Optional 64-byte BG spotlight (`+0xb0 + point_light_count * 0x30`) when `bg_spot_mode != 0xff`.
    pub bg_spotlight: Option<DrawEnvBgSpotlight>,
    /// Room ambient color RGB (`+0x1b0..+0x1bb`, e.g. `0.9` in OB, `0.65` in ER, `0.15` in AP).
    pub ambient: [f32; 3],
    /// Ambient scale / fog parameter (`+0x1bc`).
    pub ambient_scale: f32,
    /// Base ambient floor color RGB (`+0x1c0..+0x1cb`, typically `0.045`).
    pub base_ambient: [f32; 3],
    /// Base world color RGB (`+0x1d0..+0x1db`, typically `22.4`).
    pub base_color: [f32; 3],
    /// Vertex ambient multiplier RGB (`+0x1e0..+0x1eb`, `4.0` default; patched by `CatacombsMeatRoomFix`).
    pub vertex_ambient: [f32; 3],
    /// Vertex ambient W / alpha (`+0x1ec`).
    pub vertex_ambient_w: f32,
}

impl DrawEnvData {
    /// Returns `true` when this room uses flattened floor drop shadows rather than spotlight
    /// stencil volumes (`shadow_darkness == 0`, `sh2pc.exe` `0x5a7c90`).
    #[inline]
    #[must_use]
    pub const fn uses_drop_shadow_mode(&self) -> bool {
        self.shadow_darkness == 0
    }

    /// Returns the slice of active room point lights declared by `point_light_count` (`+0x07`).
    #[inline]
    #[must_use]
    pub fn active_point_lights(&self) -> &[DrawEnvPointLight] {
        let count = usize::from(self.point_light_count).min(self.point_lights.len());
        &self.point_lights[..count]
    }

    /// Resolves `(fog_far, fog_near, fog_max, fog_min)` matching `SLUS_202.28` `SetupDrawEnvData`
    /// (`0x00251370`, `GFW/sh2_DrawEnvData.c:344-385`).
    ///
    /// When `self.fog_far == 0.0`, returns the PS2 Day (`5500.0, 3000.0, 20.0, 235.0`) or Night
    /// (`8000.0, 3000.0, 100.0, 255.0`) defaults. Otherwise returns the verbatim per-room table values.
    #[inline]
    #[must_use]
    pub const fn effective_fog_bounds(&self, is_night: bool) -> (f32, f32, f32, f32) {
        if self.fog_far == 0.0 {
            if is_night {
                (8000.0, 3000.0, 100.0, 255.0)
            } else {
                (5500.0, 3000.0, 20.0, 235.0)
            }
        } else {
            (self.fog_far, self.fog_near, self.fog_max, self.fog_min)
        }
    }

    /// Resolves the camera projection far-clip plane in PS2 mm matching `SLUS_202.28`
    /// `SetupDrawEnvData` (`0x00251370`, `GFW/sh2_DrawEnvData.c:411-419`, `DAT_002ad7e8`),
    /// `sh2pc.exe` `FUN_0047bf00` (`sh2pc_00470000.c:9224-9229`, `DAT_00942958 = 0x45ea6000`),
    /// and SH2:EE `PatchDrawDistance` (`Patches/DrawDistance.cpp:90`, `11000.0f`).
    ///
    /// - When `self.clip_far > 0.0` (e.g. `OB_DrawEnvData` `34_000.0`, `CA_DrawEnvData[0]` `18_000.0`,
    ///   `BW` `19_000.0`, `RU` `10_000.0..14_000.0`), returns `self.clip_far` verbatim.
    /// - When `self.clip_far == 0.0` (e.g. Forest Trail `CA_DrawEnvData[1]`, Town East `CB`,
    ///   Town West `CC`, Restroom `ER`), returns `7500.0` mm in strict 1:1 Vanilla PS2 mode or
    ///   `11_000.0` mm when `enable_sh2ee_world_fixes` is enabled (`SH2-194`).
    #[inline]
    #[must_use]
    pub const fn effective_far_clip_mm(&self, enable_sh2ee_world_fixes: bool) -> f32 {
        if self.clip_far > 0.0 {
            self.clip_far
        } else if enable_sh2ee_world_fixes {
            crate::fog::SH2EE_EXTENDED_DRAW_DISTANCE_MM
        } else {
            crate::fog::DEFAULT_DRAW_DISTANCE_MM
        }
    }
}

/// Resolves the active camera projection far-clip plane in PS2 mm for gameplay and cutscenes
/// (`SLUS_202.28` `SetupDrawEnvData` `0x00251370:411-419`, `sh2pc.exe` `FUN_0047cba0`
/// `sh2pc_00470000.c:9687` -> `FUN_00458ca0` `sh2pc_00450000.c:6020`, `SH2-194`).
///
/// Precedence:
/// 1. Explicit positive cutscene `far_clip_override` (e.g. `30_000.0` mm for Final Boss `ru73`).
/// 2. Active room [`DrawEnvData::effective_far_clip_mm`].
/// 3. `fallback_z_far_mm` when no PS2 stage `DrawEnvData` is active (e.g. synthetic test rooms).
#[inline]
#[must_use]
pub fn resolve_room_far_clip_mm(
    draw_env: Option<&DrawEnvData>,
    cutscene_far_clip_override: Option<f32>,
    enable_sh2ee_world_fixes: bool,
    fallback_z_far_mm: f32,
) -> f32 {
    if let Some(override_far) = cutscene_far_clip_override.filter(|&v| v > 0.0) {
        return override_far;
    }
    if let Some(env) = draw_env {
        return env.effective_far_clip_mm(enable_sh2ee_world_fixes);
    }
    fallback_z_far_mm
}

/// Evaluates `env_flash_off_level` (`sh2pc.exe` `0x50a010`):
/// - Returns `1.0` before James picks up the flashlight in Wood Side Apartments Room 205.
/// - Returns `0.3` once the flashlight has been acquired or event Flag `625` is set.
#[inline]
#[must_use]
pub const fn env_flash_off_level(has_flashlight: bool, flag_625_set: bool) -> f32 {
    if has_flashlight || flag_625_set {
        ENV_FLASH_OFF_POST_PICKUP
    } else {
        ENV_FLASH_OFF_PRE_PICKUP
    }
}

/// Stage-wide Daytime wildcard `room_no` (`0xFFFE` / `65534`, packed `0xFFFFFFFE`) used by
/// `CB_DrawEnvData` (`0x00361ef0`) and `CC_DrawEnvData` (`0x003622d0`) in `SLUS_202.28`
/// `Set_DrawEnvData` (`0x00251060`, `GFW/sh2_DrawEnvData.c:220-231`) and `sh2pc.exe`
/// `FUN_0047c2d0` (`0x0047c2d0`, `sh2pc_00470000.c:9270-9298`).
pub const DRAW_ENV_ROOM_DAYTIME_WILDCARD: u16 = 0xFFFE;

/// Stage-wide default / Nighttime wildcard `room_no` (`0xFFFF` / `65535`, packed `0xFFFFFFFF`)
/// in `SLUS_202.28` `Set_DrawEnvData` (`0x00251060`) and `sh2pc.exe` `FUN_0047c2d0` (`0x0047c2d0`).
pub const DRAW_ENV_ROOM_WILDCARD: u16 = 0xFFFF;

/// Looks up the matching [`DrawEnvData`] entry for a 2-letter PS2 stage code (e.g. `"OB"`, `"ER"`,
/// `"CA"`, `"CB"`, `"AP"`, `"HP"`, `"PS"`, `"RR"`), room index, and daytime/nighttime state
/// (`SLUS_202.28` `Set_DrawEnvData` @ `0x00251060`, `sh2pc.exe` `FUN_0047c2d0` @ `0x0047c2d0`).
///
/// - For Town East (`"CB"`, `uVar3 == 2`) and Town West (`"CC"`, `uVar3 == 3`):
///   - Daytime (`!is_night`, `(_DAT_0112644c >> 0x1b & 1) == 0` / `(DAT_01f7a9fc & 0x8000000) == 0`):
///     matches the first `room_no == 0xFFFE` (`0xFFFFFFFE`) entry (`ambient = 0.65`, `shadow_darkness = 0`).
///   - Nighttime (`is_night`): matches `room_no == 0xFFFF` (`0xFFFFFFFF`) (`ambient = 0.15`, `shadow_darkness = 1`).
///   - Retail PC drift (`sh2pc.exe` `0x0047c2d0:9271-9279`): Born From a Wish (`DAT_01dbc00c == 1`)
///     also forces the Daytime `0xFFFFFFFE` entry.
/// - For East Restroom / Outdoor Interior (`"ER"`, `uVar3 == 6`, `SLUS_202.28` `0x00251060:232-247`,
///   `sh2pc.exe` `0x0047c2d0:9299-9316`):
///   - Daytime (`!is_night`): matches the first entry where `room_no == room_index` AND
///     `shadow_darkness` (`+0x09`) == `0`, falling back to `room_no == 0xFFFF` (`0xFFFFFFFF`).
///   - Nighttime (`is_night`): matches the first entry where `room_no == room_index` AND
///     `shadow_darkness` (`+0x09`) == `1`, falling back to `room_no == 0xFFFF` (`0xFFFFFFFF`).
///   - Lookup logic is identical between `SLUS_202.28` and `sh2pc.exe`; note that `ER_DrawEnvData`
///     table entries expanded from 4 entries in `SLUS_202.28` (`0x00363060`) to 5 entries in retail
///     `sh2pc.exe` (`0x007f5720`).
/// - For all other stages (including `"OB"` and `"CA"` Forest Trail): matches exact
///   `room_no == room_index` (excluding `0xFFFE`/`0xFFFF`), then falls back to `room_no == 0xFFFF`
///   or entry `0`.
#[must_use]
pub fn lookup_draw_env_for_time(
    stage_code: &str,
    room_index: u16,
    is_night: bool,
) -> Option<&'static DrawEnvData> {
    let table = ALL_STAGE_DRAW_ENV_TABLES
        .iter()
        .find(|t| t.stage_code.eq_ignore_ascii_case(stage_code))?;

    // `SLUS_202.28` `Set_DrawEnvData` (`0x00251060:220-231`) & `sh2pc.exe` `FUN_0047c2d0`
    // (`0x0047c2d0:9270-9298`): `CB` (2) and `CC` (3) select `0xFFFE` for Day and `0xFFFF` for Night.
    if stage_code.eq_ignore_ascii_case("CB") || stage_code.eq_ignore_ascii_case("CC") {
        if !is_night {
            if let Some(day) = table
                .entries
                .iter()
                .find(|e| e.room_no == DRAW_ENV_ROOM_DAYTIME_WILDCARD)
            {
                return Some(day);
            }
        }
        return table
            .entries
            .iter()
            .find(|e| e.room_no == DRAW_ENV_ROOM_WILDCARD)
            .or_else(|| table.entries.first());
    }

    // `SLUS_202.28` `Set_DrawEnvData` (`0x00251060:232-247`) & `sh2pc.exe` `FUN_0047c2d0`
    // (`0x0047c2d0:9299-9316`): `ER` (`uVar3 == 6`) requires `shadow_darkness` (`+0x09`) to match
    // Day (`0`) or Night (`1`) alongside exact `room_no`, falling back to `0xFFFF` (`0xFFFFFFFF`).
    if stage_code.eq_ignore_ascii_case("ER") {
        let target_shadow_darkness = u8::from(is_night);
        if let Some(exact) = table.entries.iter().find(|e| {
            e.room_no != DRAW_ENV_ROOM_DAYTIME_WILDCARD
                && e.room_no != DRAW_ENV_ROOM_WILDCARD
                && e.room_no == room_index
                && e.shadow_darkness == target_shadow_darkness
        }) {
            return Some(exact);
        }
        return table
            .entries
            .iter()
            .find(|e| e.room_no == DRAW_ENV_ROOM_WILDCARD)
            .or_else(|| table.entries.first());
    }

    // 1. Exact room_no match (excluding 0xFFFE / 0xFFFF wildcards)
    if let Some(exact) = table.entries.iter().find(|e| {
        e.room_no != DRAW_ENV_ROOM_DAYTIME_WILDCARD
            && e.room_no != DRAW_ENV_ROOM_WILDCARD
            && e.room_no == room_index
    }) {
        return Some(exact);
    }

    // 2. Stage-wide wildcard (0xFFFF) or default entry 0
    table
        .entries
        .iter()
        .find(|e| e.room_no == DRAW_ENV_ROOM_WILDCARD)
        .or_else(|| table.entries.first())
}

/// Looks up the matching [`DrawEnvData`] entry for a 2-letter PS2 stage code and room index
/// in daytime mode (`is_night = false`). See [`lookup_draw_env_for_time`] for nighttime town stages.
#[must_use]
pub fn lookup_draw_env(stage_code: &str, room_index: u16) -> Option<&'static DrawEnvData> {
    lookup_draw_env_for_time(stage_code, room_index, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_flash_off_level_matches_0x50a010() {
        assert_eq!(env_flash_off_level(false, false), 1.0);
        assert_eq!(env_flash_off_level(true, false), 0.3);
        assert_eq!(env_flash_off_level(false, true), 0.3);
        assert_eq!(env_flash_off_level(true, true), 0.3);
    }

    #[test]
    fn lookup_draw_env_resolves_ob_er_ap_from_slus_202_28() {
        let ob = lookup_draw_env("OB", 0).expect("OB_DrawEnvData");
        assert!((ob.ambient[0] - 0.9).abs() < 1e-4);
        assert!((ob.flashlight_range - 6000.0).abs() < 1e-2);
        assert!((ob.fog_far - 33000.0).abs() < 1e-2);
        // `SetupDrawEnvData` (`0x00251370:344-385`): `OB_DrawEnvData` fog_max (+0xa8) = 40.0, fog_min (+0xac) = 230.0
        assert!((ob.fog_max - 40.0).abs() < 1e-4);
        assert!((ob.fog_min - 230.0).abs() < 1e-4);
        let (_eff_far, _eff_near, eff_max, eff_min) = ob.effective_fog_bounds(false);
        assert!((eff_max - 40.0).abs() < 1e-4);
        assert!((eff_min - 230.0).abs() < 1e-4);

        // ER_DrawEnvData[0] is room_no=9, stage_id=6, point_light_count=1
        let er = lookup_draw_env("ER", 9).expect("ER_DrawEnvData room 9");
        assert_eq!(er.room_no, 9);
        assert_eq!(er.stage_id, 6);
        assert!((er.ambient[0] - 0.65).abs() < 1e-4);
        assert_eq!(er.active_point_lights().len(), 1);
        assert!(er.active_point_lights()[0].is_active());

        // AP_DrawEnvData[0] is room_no=18, stage_id=9; room 12 must NOT match room 18!
        let ap18 = lookup_draw_env("AP", 18).expect("AP_DrawEnvData room 18");
        assert_eq!(ap18.room_no, 18);
        assert!((ap18.ambient[0] - 0.15).abs() < 1e-4);
        assert_eq!(ap18.shadow_darkness, 1);

        let ap12 = lookup_draw_env("AP", 12).expect("AP_DrawEnvData fallback");
        assert_ne!(ap12.room_no, 18);

        // `CA_DrawEnvData` (`0x00361b10` / `0x007f41d0`): ca14 exact vs wildcard ca11/ca20
        let ca14 = lookup_draw_env("CA", 14).expect("CA_DrawEnvData room 14");
        assert_eq!(ca14.room_no, 14);
        assert!((ca14.ambient[0] - 0.9).abs() < 1e-4);
        assert!((ca14.fog_near - 10_000.0).abs() < 1e-2);
        assert!((ca14.fog_far - 17_635.0).abs() < 1e-2);

        let ca11 = lookup_draw_env("CA", 11).expect("CA_DrawEnvData wildcard");
        assert_eq!(ca11.room_no, DRAW_ENV_ROOM_WILDCARD);
        assert!((ca11.ambient[0] - 0.65).abs() < 1e-4);
        assert_eq!(ca11.shadow_darkness, 0);
        assert_eq!(
            ca11.effective_fog_bounds(false),
            (5500.0, 3000.0, 20.0, 235.0)
        );

        // `CB_DrawEnvData` (`0x00361ef0` / `0x007f45b0`): Daytime `0xFFFE` vs Nighttime `0xFFFF`
        let cb54_day = lookup_draw_env("CB", 54).expect("CB_DrawEnvData daytime");
        assert_eq!(cb54_day.room_no, DRAW_ENV_ROOM_DAYTIME_WILDCARD);
        assert!((cb54_day.ambient[0] - 0.65).abs() < 1e-4);
        assert_eq!(cb54_day.shadow_darkness, 0);

        let cb54_night = lookup_draw_env_for_time("CB", 54, true).expect("CB_DrawEnvData night");
        assert_eq!(cb54_night.room_no, DRAW_ENV_ROOM_WILDCARD);
        assert!((cb54_night.ambient[0] - 0.15).abs() < 1e-4);
        assert_eq!(cb54_night.shadow_darkness, 1);
    }

    #[test]
    fn lookup_draw_env_for_time_er_day_night_shadow_darkness_parity() {
        // `Set_DrawEnvData` (`0x00251060:232-247`) & `FUN_0047c2d0` (`0x0047c2d0:9299-9316`):
        // ER (`uVar3 == 6`) matches `room_no` AND `shadow_darkness` (`+0x09`) == 0 (Day) / 1 (Night).
        let er9_day = lookup_draw_env_for_time("ER", 9, false).expect("ER room 9 day");
        assert_eq!(er9_day.room_no, 9);
        assert_eq!(er9_day.stage_id, 6);
        assert_eq!(er9_day.shadow_darkness, 0);
        assert!((er9_day.ambient[0] - 0.65).abs() < 1e-4);

        let er9_night = lookup_draw_env_for_time("ER", 9, true).expect("ER room 9 night");
        assert_eq!(er9_night.room_no, 9);
        assert_eq!(er9_night.stage_id, 6);
        assert_eq!(er9_night.shadow_darkness, 1);
        assert!((er9_night.ambient[0] - 0.15).abs() < 1e-4);

        // Room 1 has only a Daytime (`shadow_darkness == 0`) entry in `ER_DrawEnvData`; Nighttime
        // scans to the `0xFFFF` wildcard sentinel (`0x00251060:242-245`, `0x0047c2d0:9311-9314`).
        let er1_day = lookup_draw_env_for_time("ER", 1, false).expect("ER room 1 day");
        assert_eq!(er1_day.room_no, 1);
        assert_eq!(er1_day.shadow_darkness, 0);
        assert!((er1_day.ambient[0] - 0.5).abs() < 1e-4);

        let er1_night = lookup_draw_env_for_time("ER", 1, true).expect("ER room 1 night fallback");
        assert_eq!(er1_night.room_no, DRAW_ENV_ROOM_WILDCARD);
        assert_eq!(er1_night.shadow_darkness, 0);

        // Verify OB, CA, CB, CC behavior remains unchanged across Day/Night.
        let ob_day = lookup_draw_env_for_time("OB", 0, false).expect("OB day");
        let ob_night = lookup_draw_env_for_time("OB", 0, true).expect("OB night");
        assert_eq!(ob_day, ob_night);
        assert!((ob_day.ambient[0] - 0.9).abs() < 1e-4);

        let ca14_day = lookup_draw_env_for_time("CA", 14, false).expect("CA 14 day");
        let ca14_night = lookup_draw_env_for_time("CA", 14, true).expect("CA 14 night");
        assert_eq!(ca14_day, ca14_night);
        assert_eq!(ca14_day.room_no, 14);

        let cb_day = lookup_draw_env_for_time("CB", 54, false).expect("CB day");
        let cb_night = lookup_draw_env_for_time("CB", 54, true).expect("CB night");
        assert_eq!(cb_day.room_no, DRAW_ENV_ROOM_DAYTIME_WILDCARD);
        assert_eq!(cb_day.shadow_darkness, 0);
        assert_eq!(cb_night.room_no, DRAW_ENV_ROOM_WILDCARD);
        assert_eq!(cb_night.shadow_darkness, 1);

        let cc_day = lookup_draw_env_for_time("CC", 49, false).expect("CC day");
        let cc_night = lookup_draw_env_for_time("CC", 49, true).expect("CC night");
        assert_eq!(cc_day.room_no, DRAW_ENV_ROOM_DAYTIME_WILDCARD);
        assert_eq!(cc_day.shadow_darkness, 0);
        assert_eq!(cc_night.room_no, DRAW_ENV_ROOM_WILDCARD);
        assert_eq!(cc_night.shadow_darkness, 1);
    }

    #[test]
    fn effective_far_clip_matches_setup_draw_env_data_and_sh2ee_toggle() {
        // Forest Trail `ca11` (`CA_DrawEnvData[1]`, `clip_far == 0.0`) and Town East `cb54`
        // (`CB_DrawEnvData[0]`, `clip_far == 0.0`) default to `7500.0` mm (`SetupDrawEnvData`
        // `0x00251370:414,417`, `sh2pc.exe` `0x0047c199`) in Vanilla PS2 mode and `11_000.0` mm
        // (`Patches/DrawDistance.cpp:90`) when SH2:EE fixes are enabled.
        let ca11 = lookup_draw_env("CA", 11).expect("CA 11");
        assert_eq!(ca11.effective_far_clip_mm(false), 7500.0);
        assert_eq!(ca11.effective_far_clip_mm(true), 11_000.0);

        let cb54 = lookup_draw_env("CB", 54).expect("CB 54");
        assert_eq!(cb54.effective_far_clip_mm(false), 7500.0);
        assert_eq!(cb54.effective_far_clip_mm(true), 11_000.0);

        let cc49 = lookup_draw_env("CC", 49).expect("CC 49");
        assert_eq!(cc49.effective_far_clip_mm(false), 7500.0);
        assert_eq!(cc49.effective_far_clip_mm(true), 11_000.0);

        // Explicit per-room `clip_far > 0.0` entries (`CA_DrawEnvData[0]` `ca14 = 18_000.0`,
        // `OB_DrawEnvData[0]` `ob01 = 34_000.0`) are preserved verbatim in both modes.
        let ca14 = lookup_draw_env("CA", 14).expect("CA 14");
        assert_eq!(ca14.effective_far_clip_mm(false), 18_000.0);
        assert_eq!(ca14.effective_far_clip_mm(true), 18_000.0);

        let ob01 = lookup_draw_env("OB", 0).expect("OB 0");
        assert_eq!(ob01.effective_far_clip_mm(false), 34_000.0);
        assert_eq!(ob01.effective_far_clip_mm(true), 34_000.0);

        // Cutscene override (`30_000.0` mm Final Boss), non-positive override defensive fallthrough,
        // and synthetic fallback (`150_000.0` mm).
        assert_eq!(
            resolve_room_far_clip_mm(Some(ca11), Some(30_000.0), false, 150_000.0),
            30_000.0
        );
        assert_eq!(
            resolve_room_far_clip_mm(Some(ca11), Some(0.0), false, 150_000.0),
            7500.0
        );
        assert_eq!(
            resolve_room_far_clip_mm(Some(ca11), Some(-10.0), true, 150_000.0),
            11_000.0
        );
        assert_eq!(
            resolve_room_far_clip_mm(None, None, false, 150_000.0),
            150_000.0
        );
    }
}
