//! Per-room PS2 `DrawEnvData` lighting & atmosphere lookup (`GFW/sh2_DrawEnvData.c`,
//! `SLUS_202.28` `Set_DrawEnvData` @ `0x00251060`, `SetupDrawEnvData` @ `0x00251370`,
//! `Get_NowDrawEnvData` @ `0x00250e30`).

use super::draw_env_tables::ALL_STAGE_DRAW_ENV_TABLES;

/// Default PS2 / retail PC camera perspective near-clip plane in PS2 world mm (`100.0` mm)
/// when `DrawEnvData::clip_near` (`+0x98`) is `0.0` (`SLUS_202.28` `SetupDrawEnvData`
/// `0x00251370`, `GFW/sh2_DrawEnvData.c:399-402` `DAT_002ad7dc = 100.0`; retail `sh2pc.exe`
/// `FUN_0047b990` `0x0047b990`, `sh2pc_00470000.c:9215-9220` `DAT_0094294c = 0x42c80000`,
/// copied into active projection `DAT_01f80fdc` at `0x0047cba0` / `0x0047cbe0`).
pub const PS2_DEFAULT_CLIP_NEAR_MM: f32 = 100.0;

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
#[derive(Debug, Clone, Copy, Default, PartialEq)]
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
    /// Directional light suppression count (`+0x04`, `flags & 0xff`; `SLUS_202.28`
    /// `Get_NowParallelNum` `0x00250e40`, `SetupDrawEnvData` `0x00251370:308-323`; `sh2pc.exe`
    /// `FUN_0047b600`, `FUN_0047b990:9009-9032`): `1` zeros `directional_lights[2]` (`ap72`,
    /// `ap84`, `ap199`); `>= 2` zeros both `directional_lights[1]` and `directional_lights[2]`.
    pub para_num: u8,
    /// Number of room fake point lights embedded after `point_light_count` (`+0x06`,
    /// `(flags >> 16) & 0xff`; `SLUS_202.28` `Get_NowFakePointNum` `0x00250e60`,
    /// `sh2gfw_set_CommonCharacterLight` `0x00130d20:1085-1093`; `sh2pc.exe` `FUN_0047b610`,
    /// `FUN_00508e40:6042-6060`; active in `PS[12]` `ps97`, `PS[16]` `ps189`, `PS[17]` `ps193`,
    /// `RU[15]` `ru73`).
    pub fake_point_light_count: u8,
    /// Number of populated room point lights in [`Self::point_lights`] (`+0x07`, `0..=5`).
    pub point_light_count: u8,
    /// Background / fake spotlight mode byte (`+0x08`, `sh2gde_CheckSpot_JmsOrBG` `0x00175700`,
    /// `sh2gde_SetSpot_JmsOrBG` `0x00175eb0`): `0x00` = BG spotlight slot 0 active (e.g. `ap30`,
    /// `ru05`, `ru09`), `0x01` = directional BG spotlight, `0xff` = disabled / James flashlight.
    pub bg_spot_mode: u8,
    /// Day/Night lighting mode byte (`+0x09`, `SLUS_202.28` `Set_DrawEnvData` `0x00251060` ->
    /// `SetLightMode`: `0` = Daytime/lit, `1` = Nighttime/dark). Stencil vs. floor drop-shadow
    /// selection in dark rooms is controlled by [`Self::shadow_dense`] (`+0x0E`), NOT `+0x09`.
    pub shadow_darkness: u8,
    /// Room stencil shadow color/density (`+0x0A`, `SLUS_202.28` `Get_NowRoomShadowColor`
    /// `0x00250ee0`, `sh2pc.exe` `FUN_0047c2d0:9328-9337`): `-1` defaults to `0x50` (`80`, or
    /// `0x28` in Born From a Wish); positive values override per-room shadow density (e.g. `50`
    /// in `ap88`, `45` in `bw01`, `30` in `rr91`).
    pub shadow_color: i16,
    /// Forced room shadow-casting light selector (`+0x0C`, `SLUS_202.28`
    /// `Get_NowRoomShadowForceLight` `0x00250f40` / `Check_IgnoreJmsSpot_for_Shadow` `0x00250fc0`,
    /// `sh2pc.exe` `FUN_0047b680` `0x0047b680` / `FUN_0047b6e0` `0x0047b6e0`):
    /// high byte = light kind (`0` = none, `1` = directional `+0x10`, `2` = point `+0xB0`,
    /// `4` = ignore James's spotlight for shadows); low byte = 1-based light index.
    pub shadow_force_light: i16,
    /// Room stencil shadow mode / density flag (`+0x0E`, `SLUS_202.28` `Get_NowRoomShadowDense`
    /// `0x00250ec0`, `sh2gfw_ShadowControl_Main` `0x00176ac0:19-40`, `sh2pc.exe` `FUN_0047b650`
    /// `0x0047b650` / `FUN_005a81a0:2695-2720`):
    /// - `0`: floor drop shadow ONLY (`drop_shadow_main`), never stencil volumes / `.kg2`
    ///   (e.g. `PS[16]` `ps189`, `PS[17]` `ps193`, `PS[6]` `ps53`, `PS[7]` `ps55`).
    /// - `2`: stencil shadow volumes with `.kg2` BG shadows disabled when `check_bg_light_exist() == 9`
    ///   (e.g. `RR[16]` `rr71`).
    /// - `-1` (other non-zero): standard stencil shadow volumes in dark rooms (`shadow_main`).
    pub shadow_dense: i16,
    /// Framebuffer clear color RGB (`+0x08..+0x0b` legacy packed slice; use
    /// [`Self::effective_fog_color_rgb`] / [`Self::effective_clear_color_rgba`] for authentic
    /// `+0x9c` / `+0x1a0` `SetupDrawEnvData` colors).
    pub clear_color_rgb: [u8; 3],
    /// Custom fog & clear-color intensity multiplier (`+0x9c`, `SetupDrawEnvData`
    /// `0x00251370:357,385`, `sh2pc.exe` `FUN_0047b990:9146,9181`). When `0.0`, PS2/PC uses the
    /// default Day (`0x46`) or Night (`0x00`) `FOGCOL` / `clearcolor`.
    pub fog_color_scale: f32,
    /// Custom unscaled RGBA fog / particle color vector (`+0x1a0..+0x1af`, `SetupDrawEnvData`
    /// `0x00251370:364,392,423-427`, `sh2pc.exe` `FUN_0047b990:9156-9162,9230-9236`). Multiplied
    /// by [`Self::fog_color_scale`] for `FOGCOL` / `clearcolor`, and passed unscaled to
    /// `fogSetColor` (`0x00487510`) when `fog_color_rgba[0] != 0.0` (excluding `0x0010_001d`).
    pub fog_color_rgba: [f32; 4],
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
    /// Unpacked room fake point lights (`+0xb0 + decoded_point_light_count * 0x30`, up to 2 slots
    /// matching `sh2gfw_set_CommonCharacterLight` `0x00130d20:1085-1093`), preserved independently
    /// when a stage `PreDraw` hook overrides `point_light_count` (e.g. `ru73` `0x00440814`).
    pub fake_point_lights: [DrawEnvPointLight; 2],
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
    /// Returns the packed PS2/PC `NowMapId` (`(stage_id << 16) | room_no`, `DrawEnvData+0x00`).
    #[inline]
    #[must_use]
    pub const fn packed_map_id(&self) -> u32 {
        ((self.stage_id as u32) << 16) | (self.room_no as u32)
    }

    /// Resolves `FOGCOL` RGB (`DAT_002adab0` / `DAT_00942c20..22`) matching `SLUS_202.28`
    /// `SetupDrawEnvData` (`0x00251370:357-399,420-422`) and `sh2pc.exe` `FUN_0047b990`
    /// (`0x0047b990:9146-9205`, disassembly `0x0047c0ac..0x0047c11c`).
    #[inline]
    #[must_use]
    pub fn effective_fog_color_rgb(&self, is_night: bool) -> [u8; 3] {
        if self.fog_color_scale == 0.0 {
            if is_night {
                [0x00, 0x00, 0x00]
            } else {
                [0x46, 0x46, 0x46]
            }
        } else {
            [
                (self.fog_color_rgba[0] * self.fog_color_scale) as i32 as u8,
                (self.fog_color_rgba[1] * self.fog_color_scale) as i32 as u8,
                (self.fog_color_rgba[2] * self.fog_color_scale) as i32 as u8,
            ]
        }
    }

    /// Resolves framebuffer `clearcolor` RGBA (`DAT_002adae0..e3` / `DAT_00942c50..53`) matching
    /// `SLUS_202.28` `SetupDrawEnvData` (`0x00251370:357-399,429`) and retail `sh2pc.exe`
    /// `FUN_0047b990` (`0x0047b990:9146-9215,9239`, including Born From a Wish `FOG_ROOM` overrides).
    #[inline]
    #[must_use]
    pub fn effective_clear_color_rgba(
        &self,
        is_night: bool,
        is_bfw: bool,
        is_fog_room: bool,
    ) -> [u8; 4] {
        if self.fog_color_scale == 0.0 {
            if !is_night {
                [0x46, 0x46, 0x46, 0x40]
            } else if is_bfw && is_fog_room {
                [0x46, 0x46, 0x46, 0x7c]
            } else {
                [0x00, 0x00, 0x00, 0x7c]
            }
        } else if is_night && is_bfw && is_fog_room && self.packed_map_id() != 0x0010_0031 {
            [0x5a, 0x5a, 0x5a, 0x5a]
        } else {
            [
                (self.fog_color_rgba[0] * self.fog_color_scale) as i32 as u8,
                (self.fog_color_rgba[1] * self.fog_color_scale) as i32 as u8,
                (self.fog_color_rgba[2] * self.fog_color_scale) as i32 as u8,
                (self.fog_color_rgba[3] * self.fog_color_scale) as i32 as u8,
            ]
        }
    }

    /// Resolves the custom `fogSetColor` RGBA (`SLUS_202.28` `SetupDrawEnvData` `0x00251370:423-427`,
    /// `sh2pc.exe` `FUN_0047b990:9230-9237`, `0x00487510`) passed to the 3D fog particle renderer.
    ///
    /// Returns `None` when `+0x1a0 == 0.0` or on `0x0010_001d` (`ma29`, whose 5th point light
    /// overlaps `+0x1a0`, explicitly skipped by `sh2pc.exe` `0x0047c1b6`).
    #[inline]
    #[must_use]
    pub fn effective_fog_particle_color_rgba(&self) -> Option<[u8; 4]> {
        if self.fog_color_rgba[0] != 0.0 && self.packed_map_id() != 0x0010_001d {
            Some([
                (self.fog_color_rgba[0] as i32) as u8,
                (self.fog_color_rgba[1] as i32) as u8,
                (self.fog_color_rgba[2] as i32) as u8,
                (self.fog_color_rgba[3] as i32) as u8,
            ])
        } else {
            None
        }
    }

    /// Returns `true` when this room uses flattened floor drop shadows rather than spotlight
    /// stencil volumes (`SLUS_202.28` `sh2gfw_ShadowControl_Main` `0x00176ac0:19-35`,
    /// `Get_NowRoomShadowDense` `0x00250ec0`, `sh2pc.exe` `FUN_005a81a0:2695-2720`):
    /// true for daytime/lit rooms (`shadow_darkness == 0`) OR dark rooms with `shadow_dense == 0`
    /// (`+0x0E == 0`, e.g. Eddie Meat Locker `ps189` / `ps193`).
    #[inline]
    #[must_use]
    pub const fn uses_drop_shadow_mode(&self) -> bool {
        self.shadow_darkness == 0 || self.shadow_dense == 0
    }

    /// Resolves effective room shadow density (`SLUS_202.28` `Get_NowRoomShadowColor` `0x00250ee0`,
    /// retail PC drift in `sh2pc.exe` `FUN_0047c2d0:9328-9337`: `-1` -> `0x50` = `80` in Main
    /// Scenario or `0x28` = `40` in Born From a Wish).
    #[inline]
    #[must_use]
    pub const fn effective_shadow_color(&self, is_bfw: bool) -> i16 {
        if self.shadow_color == -1 {
            if is_bfw {
                0x28
            } else {
                0x50
            }
        } else {
            self.shadow_color
        }
    }

    /// Returns the forced shadow light kind from `+0x0C` high byte (`SLUS_202.28`
    /// `Get_NowRoomShadowForceLight` `0x00250f40`, `sh2pc.exe` `FUN_0047b680` `0x0047b680`):
    /// `0` = none, `1` = directional light, `2` = point light, `4` = ignore James's spotlight.
    #[inline]
    #[must_use]
    pub const fn shadow_force_light_kind(&self) -> u8 {
        ((self.shadow_force_light as u16) >> 8) as u8
    }

    /// Returns the 0-based forced shadow light index from `+0x0C` low byte when `shadow_force_light != 0`
    /// (`SLUS_202.28` `Get_NowRoomShadowForceLight` `0x00250f40:127`: `(val & 0xFF) - 1`;
    /// `sh2pc.exe` `FUN_0047b680` `0x0047b680:8789-8791`).
    #[inline]
    #[must_use]
    pub const fn shadow_force_light_index(&self) -> Option<usize> {
        if self.shadow_force_light == 0 {
            return None;
        }
        let low = (self.shadow_force_light as u16) & 0x00FF;
        Some(low.saturating_sub(1) as usize)
    }

    /// Evaluates `Check_IgnoreJmsSpot_for_Shadow` (`SLUS_202.28` `0x00250fc0`, `sh2pc.exe`
    /// `FUN_0047b6e0` `0x0047b6e0`): `true` when `(+0x0C & 0xFF00) == 0x0400` (e.g. `bw01`, `qp`).
    #[inline]
    #[must_use]
    pub const fn ignores_jms_spot_for_shadow(&self) -> bool {
        self.shadow_force_light_kind() == 4
    }

    /// Returns the slice of active room point lights declared by `point_light_count` (`+0x07`).
    #[inline]
    #[must_use]
    pub fn active_point_lights(&self) -> &[DrawEnvPointLight] {
        let count = usize::from(self.point_light_count).min(self.point_lights.len());
        &self.point_lights[..count]
    }

    /// Returns the slice of active room fake point lights declared by `fake_point_light_count`
    /// (`+0x06`, `SLUS_202.28` `Get_NowFakePointNum` `0x00250e60`, `sh2pc.exe` `FUN_0047b610`).
    ///
    /// Populated on `PS[12]` (`ps97`), `PS[16]` (`ps189`), `PS[17]` (`ps193`), and `RU[15]`
    /// (`ru73`: `(60000, 600, 60000)`, `col = (0.4, 0.42, 0.46)`, `4000..8000` mm).
    #[inline]
    #[must_use]
    pub fn active_fake_point_lights(&self) -> &[DrawEnvPointLight] {
        let count = usize::from(self.fake_point_light_count).min(self.fake_point_lights.len());
        &self.fake_point_lights[..count]
    }

    /// Returns the effective directional light color for `slot` (`0..=2`) after applying
    /// `DrawEnvData +0x04` (`para_num`) suppression (`SLUS_202.28` `SetupDrawEnvData`
    /// `0x00251370:308-323`, `sh2pc.exe` `FUN_0047b990` `0x0047b990:9009-9032`):
    /// - `para_num == 0`: all 3 directional slots active.
    /// - `para_num == 1` (`ap72`, `ap84`, `ap199`): zeros `directional_lights[2]`.
    /// - `para_num >= 2`: zeros both `directional_lights[1]` and `directional_lights[2]`.
    #[inline]
    #[must_use]
    pub const fn effective_directional_light_color(&self, slot: usize) -> [f32; 3] {
        if slot >= 3 {
            return [0.0, 0.0, 0.0];
        }
        if (self.para_num == 1 && slot == 2) || (self.para_num >= 2 && slot >= 1) {
            [0.0, 0.0, 0.0]
        } else {
            self.directional_lights[slot].color
        }
    }

    /// Resolves `(fog_far, fog_near, fog_max, fog_min)` matching retail `sh2pc.exe`
    /// `FUN_0047b990` (`sh2pc_00470000.c:9134-9180`) and `SLUS_202.28` `SetupDrawEnvData`
    /// (`0x00251370`, `GFW/sh2_DrawEnvData.c:344-385`).
    ///
    /// Prototype vs. Retail PC drift:
    /// - Daytime default (`fog_far == 0.0`, `!is_night`): `(5500.0, 3000.0, 20.0, 235.0)` (identical).
    /// - Nighttime default (`fog_far == 0.0`, `is_night`): retail `sh2pc.exe` (`FUN_0047b990:9176-9179`)
    ///   uses `(7500.0, 3000.0, 0.0, 255.0)` (`0x45ea6000`, `0x453b8000`, `0.0`, `0x437f0000`),
    ///   whereas prototype `SLUS_202.28` had `(8000.0, 3000.0, 100.0, 255.0)`.
    #[inline]
    #[must_use]
    pub const fn effective_fog_bounds(&self, is_night: bool) -> (f32, f32, f32, f32) {
        if self.fog_far == 0.0 {
            if is_night {
                (7500.0, 3000.0, 0.0, 255.0)
            } else {
                (5500.0, 3000.0, 20.0, 235.0)
            }
        } else {
            (self.fog_far, self.fog_near, self.fog_max, self.fog_min)
        }
    }

    /// Resolves the camera projection near-clip plane in PS2 mm matching `SLUS_202.28`
    /// `SetupDrawEnvData` (`0x00251370`, `GFW/sh2_DrawEnvData.c:399-402`, `DAT_002ad7dc`) and
    /// retail `sh2pc.exe` `FUN_0047b990` (`0x0047b990`, `sh2pc_00470000.c:9215-9220`,
    /// `DAT_0094294c = 0x42c80000` when `DrawEnvData+0x98 == 0.0`).
    ///
    /// - When `self.clip_near > 0.0` (e.g. `OB_DrawEnvData` `500.0` mm, `PS[16]` `ps189` `2.0` mm),
    ///   returns `self.clip_near` verbatim.
    /// - When `self.clip_near <= 0.0` (e.g. `HP_DrawEnvData` `hp25`), returns
    ///   [`PS2_DEFAULT_CLIP_NEAR_MM`] (`100.0` mm).
    #[inline]
    #[must_use]
    pub const fn effective_clip_near(&self) -> f32 {
        if self.clip_near > 0.0 {
            self.clip_near
        } else {
            PS2_DEFAULT_CLIP_NEAR_MM
        }
    }

    /// Resolves the camera projection far-clip plane in PS2 mm matching `SLUS_202.28`
    /// `SetupDrawEnvData` (`0x00251370`, `GFW/sh2_DrawEnvData.c:411-419`, `DAT_002ad7e8`),
    /// `sh2pc.exe` `FUN_0047bf00` (`sh2pc_00470000.c:9224-9229`, `DAT_00942958 = 0x45ea6000`),
    /// and SH2:EE `PatchDrawDistance` (`Patches/DrawDistance.cpp:90`, `11000.0f`).
    ///
    /// - When `enable_sh2ee_world_fixes == true` on Final Boss Rooftop `ru73` (`0x000d_0049`,
    ///   `RU_DrawEnvData[15]` `0x00800580`), extends `clip_far` (`0x00800614`) from `14_000.0` mm
    ///   to `30_000.0` mm matching SH2:EE `PatchFinalBossRoom` (`FinalBossRoomFix.cpp:71`) so the
    ///   20 m stairwell shaft beneath the metal grating never far-clips into clear-color void.
    ///   Strict 1:1 Vanilla PS2 (`enable_sh2ee_world_fixes == false`) preserves verbatim `14_000.0` mm.
    /// - When `self.clip_far > 0.0` (e.g. `OB_DrawEnvData` `34_000.0`, `CA_DrawEnvData[0]` `18_000.0`,
    ///   `BW` `19_000.0`, `RU` `10_000.0..14_000.0`), returns `self.clip_far` verbatim.
    /// - When `self.clip_far == 0.0` (e.g. Forest Trail `CA_DrawEnvData[1]`, Town East `CB`,
    ///   Town West `CC`, Restroom `ER`), returns `7500.0` mm in strict 1:1 Vanilla PS2 mode or
    ///   `11_000.0` mm when `enable_sh2ee_world_fixes` is enabled (`SH2-194`).
    #[inline]
    #[must_use]
    pub const fn effective_far_clip_mm(&self, enable_sh2ee_world_fixes: bool) -> f32 {
        if enable_sh2ee_world_fixes && self.packed_map_id() == 0x000d_0049 {
            crate::cutscene::FINAL_BOSS_EXTENDED_DRAW_DISTANCE
        } else if self.clip_far > 0.0 {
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
#[path = "draw_env_tests.rs"]
mod tests;
