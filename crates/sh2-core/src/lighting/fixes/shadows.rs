//! SH2:EE soft shadow opacity, fade controller, Room 312 balcony shadow suppression,
//! cutscene shadow disable (`DisableShadowCutscene.cpp`), and Baldwin Mansion attic shadow cutoff
//! (`AtticShadowFixes.cpp`).

use crate::config::{LightingProfile, ShadowQualityMode};
use crate::lighting::DrawEnvData;

/// Authentic PlayStation 2 default stencil-shadow GS alpha (`0x50` = `80` in PS2 GS `0..=128`
/// alpha space, `SLUS_202.28` `GFW/sh2_DrawEnvData.c` `Get_NowRoomShadowColor` `0x00250ee0` ->
/// `0x2adb30[3]` passed to `sh2gfw_Set_FilterData` `0x00175f90`).
pub const PS2_DEFAULT_SHADOW_ALPHA_GS: u8 = 0x50;

/// PS2 GS unity alpha denominator (`0x80` = `128.0`, `GFW/sh2_shadow_filters.c`
/// `shdw_Composite_Shadow` `0x001761e0`: `ALPHA_1 = 0x8000000046` -> `Cd * (1 - As / 128)`).
pub const PS2_GS_ALPHA_UNIT: f32 = 128.0;

/// Exact Vanilla PS2 stencil-shadow darkening opacity (`0x50 / 0x80 = 80 / 128 = 0.625`).
///
/// Prototype vs. SH2:EE PC drift: `SLUS_202.28` `Get_NowRoomShadowColor` (`0x00250ee0`) defaults
/// to GS alpha `0x50` (`0.625`), whereas SH2:EE PC (`IDirect3DDevice8.cpp:4366`) uses `170 / 255`
/// (`~0.6667`).
pub const PS2_DEFAULT_SHADOW_OPACITY: f32 = PS2_DEFAULT_SHADOW_ALPHA_GS as f32 / PS2_GS_ALPHA_UNIT;

/// Default SH2:EE soft-shadow opacity (`170 / 255`, `IDirect3DDevice8.cpp:4366`).
pub const SH2EE_DEFAULT_SHADOW_OPACITY_U8: u8 = 170;

/// Approximate 33-frame fade-in step per 30 Hz frame (`~3` intensity percent/frame, `IDirect3DDevice8.cpp:4420`).
pub const SH2EE_SHADOW_FADE_IN_FRAMES_30HZ: f32 = 33.0;

/// Approximate fade-out step per 30 Hz frame (`~15` intensity percent/frame, `IDirect3DDevice8.cpp:4435`).
pub const SH2EE_SHADOW_FADE_OUT_FRAMES_30HZ: f32 = 7.0;

/// Scenario chapter selector for `EnableSoftShadows` per-room opacity lookup (`IDirect3DDevice8.cpp:4305`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadowChapter {
    /// Main Scenario ("Letter from Silent Heaven").
    #[default]
    MainScenario,
    /// Sub-scenario ("Born From a Wish").
    BornFromAWish,
}

/// Returns the SH2:EE per-room soft-shadow opacity in `0..=255` (`IDirect3DDevice8.cpp:4305-4367`).
///
/// Default is `170` (`170/255 ≈ 0.667`).
#[must_use]
pub fn sh2ee_room_shadow_opacity_u8(chapter: ShadowChapter, room_id: u32) -> u8 {
    match chapter {
        ShadowChapter::MainScenario => match room_id {
            0x27 => 40,         // R_APT_E_STAIRCASE_N
            0xA2 | 0xBF => 50,  // R_HTL_RM_312, R_END_DOG_RM
            0x7E => 70,         // R_LAB_BOTTOM_D
            0x19 | 0x3A => 110, // R_BOWL_MAIN, R_APT_W_STAIRCASE_N
            0xBD => 128,        // R_END_BEDROOM_LEAVE
            _ => SH2EE_DEFAULT_SHADOW_OPACITY_U8,
        },
        ShadowChapter::BornFromAWish => match room_id {
            0x36 => 30,  // R_APT_W_RM_203
            0xD5 => 60,  // R_MAN_LOUNGE_2F
            0xD8 => 128, // R_MAN_ATTIC
            // Heaven's Night / West Apts / Baldwin Mansion rooms
            0x1E | 0x1F | 0x39 | 0x3A | 0x33 | 0x34 | 0xC4..=0xDF => 90,
            _ => SH2EE_DEFAULT_SHADOW_OPACITY_U8,
        },
    }
}

/// Shadow fade-in / fade-out state machine (`IDirect3DDevice8.cpp:4413-4455`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadowFadePhase {
    #[default]
    Steady,
    FadingIn,
    FadingOut,
    RefadingAmbient,
}

/// Stateful controller for SH2:EE's `~33`-frame shadow opacity fade-in when toggling the flashlight
/// (`IDirect3DDevice8.cpp:4376-4455`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowFadeController {
    /// Current fade phase.
    pub phase: ShadowFadePhase,
    /// Normalized fade intensity in `0.0..=1.0`.
    pub intensity: f32,
    /// Last observed flashlight switch state.
    pub last_flashlight_on: bool,
}

impl Default for ShadowFadeController {
    fn default() -> Self {
        Self {
            phase: ShadowFadePhase::Steady,
            intensity: 1.0,
            last_flashlight_on: false,
        }
    }
}

impl ShadowFadeController {
    /// Advances the shadow fade state by `dt_seconds` (framerate-independent, calibrated to
    /// `33` frames @ 30 Hz = `1.1s` fade-in and `~7` frames @ 30 Hz = `0.233s` fade-out).
    pub fn update(&mut self, flashlight_on: bool, dt_seconds: f32) {
        let dt = dt_seconds.max(0.0);
        if flashlight_on != self.last_flashlight_on {
            self.last_flashlight_on = flashlight_on;
            if flashlight_on {
                self.phase = ShadowFadePhase::FadingIn;
                self.intensity = 0.0;
            } else {
                self.phase = ShadowFadePhase::FadingOut;
            }
        }

        match self.phase {
            ShadowFadePhase::Steady => {
                self.intensity = 1.0;
            }
            ShadowFadePhase::FadingIn => {
                let fade_duration = SH2EE_SHADOW_FADE_IN_FRAMES_30HZ / 30.0;
                self.intensity = (self.intensity + dt / fade_duration).min(1.0);
                if self.intensity >= 1.0 - 1e-5 {
                    self.intensity = 1.0;
                    self.phase = ShadowFadePhase::Steady;
                }
            }
            ShadowFadePhase::FadingOut => {
                let fade_duration = SH2EE_SHADOW_FADE_OUT_FRAMES_30HZ / 30.0;
                self.intensity = (self.intensity - dt / fade_duration).max(0.0);
                if self.intensity <= 1e-5 {
                    self.intensity = 0.0;
                    self.phase = ShadowFadePhase::RefadingAmbient;
                }
            }
            ShadowFadePhase::RefadingAmbient => {
                // `IDirect3DDevice8.cpp:4446`: 1% every other 30 Hz frame (~6.67s full ambient recovery)
                self.intensity = (self.intensity + dt * 0.15).min(1.0);
                if self.intensity >= 1.0 - 1e-5 {
                    self.intensity = 1.0;
                    self.phase = ShadowFadePhase::Steady;
                }
            }
        }
    }

    /// Computes effective shadow opacity in `0.0..=1.0` combining per-room SH2:EE opacity and fade.
    #[must_use]
    pub fn effective_opacity(
        &self,
        shadow_mode: ShadowQualityMode,
        chapter: ShadowChapter,
        room_id: u32,
    ) -> f32 {
        match shadow_mode {
            ShadowQualityMode::ClassicPs2Stencil => PS2_DEFAULT_SHADOW_OPACITY,
            ShadowQualityMode::EnhancedEditionSoft | ShadowQualityMode::NativePcss => {
                let base = f32::from(sh2ee_room_shadow_opacity_u8(chapter, room_id)) / 255.0;
                (base * self.intensity).clamp(0.0, 1.0)
            }
        }
    }
}

/// Resolves the effective room stencil/drop shadow darkening opacity in `[0.0, 1.0]`.
///
/// Ground truth:
/// - `SLUS_202.28` `Get_NowRoomShadowColor` (`0x00250ee0`) & `sh2pc.exe` `FUN_0047c2d0`
///   (`0x0047c2d0:9328-9337`): reads `DrawEnvData +0x0A shadow_color` (default `-1` -> `0x50` =
///   `80` in Main Scenario, `0x28` = `40` in Born From a Wish), divided by PS2 GS unity alpha
///   `128.0` ([`PS2_GS_ALPHA_UNIT`]).
/// - `SH2:EE` (`IDirect3DDevice8.cpp:4305-4367`): in `EnhancedEditionSoft` / `NativePcss`,
///   explicit SH2:EE per-room overrides (`!= SH2EE_DEFAULT_SHADOW_OPACITY_U8`) take precedence;
///   otherwise an explicit retail `DrawEnvData +0x0A` (`shadow_color >= 0`, e.g. `ps85 = 35` ->
///   `35 / 128 = 0.2734`) is honored instead of overriding it with `170 / 255`.
#[must_use]
pub fn resolve_room_shadow_opacity(
    draw_env: Option<&DrawEnvData>,
    is_bfw: bool,
    chapter: ShadowChapter,
    sh2ee_room_id: u32,
    lighting_profile: LightingProfile,
    shadow_mode: ShadowQualityMode,
) -> f32 {
    let ps2_opacity = draw_env.map_or(
        if is_bfw {
            0x28 as f32 / PS2_GS_ALPHA_UNIT
        } else {
            PS2_DEFAULT_SHADOW_OPACITY
        },
        |env| (f32::from(env.effective_shadow_color(is_bfw)) / PS2_GS_ALPHA_UNIT).clamp(0.0, 1.0),
    );
    if lighting_profile == LightingProfile::Ps2Authentic
        || shadow_mode == ShadowQualityMode::ClassicPs2Stencil
    {
        return ps2_opacity;
    }
    let sh2ee_u8 = sh2ee_room_shadow_opacity_u8(chapter, sh2ee_room_id);
    if sh2ee_u8 != SH2EE_DEFAULT_SHADOW_OPACITY_U8 {
        f32::from(sh2ee_u8) / 255.0
    } else if draw_env.is_some_and(|env| env.shadow_color >= 0) {
        ps2_opacity
    } else {
        f32::from(SH2EE_DEFAULT_SHADOW_OPACITY_U8) / 255.0
    }
}

/// Evaluates `Room312ShadowFix` (`Patches/Room312Shadow.cpp:32-89`):
/// returns `true` when outdoor balcony shadow bleed onto inner hotel walls in `R_HTL_RM_312` (`hp161`)
/// should be suppressed.
#[inline]
#[must_use]
pub fn should_suppress_room312_balcony_shadow(room_code: &str, room_id: u32) -> bool {
    room_id == 0xA2 || room_code.eq_ignore_ascii_case("hp161")
}

/// Evaluates `DisableShadowCutscene` (`Patches/DisableShadowCutscene.cpp:44-46`,
/// `Patches/Patches.h:53-146`): returns `true` when shadows must be disabled for the active
/// cutscene ID and camera X coordinate.
#[must_use]
pub fn should_disable_cutscene_shadows(cutscene_id: u32, camera_pos_x: f32) -> bool {
    const CS_ANGELA_CEMETERY: u32 = 0x03; // `Patches.h:53`
    const CS_APT_RPT_CLOSET: u32 = 0x0E; // `Patches.h:63`
    const CS_BOWL_MARIA: u32 = 0x18; // `Patches.h:73`
    const CS_HSP_ALT_RADIO_QUIZ: u32 = 0x2E; // `Patches.h:95`
    const CS_HSP_ALT_LAURA_LEAVES: u32 = 0x33; // `Patches.h:100`
    const CS_HTL_ALT_RPT_BOSS_INTRO: u32 = 0x54; // `Patches.h:133`
    const CS_END_MARIA_EPILOGUE: u32 = 0x5C; // `Patches.h:141`
    const CS_END_REBIRTH_EPILOGUE: u32 = 0x61; // `Patches.h:146`

    match cutscene_id {
        CS_ANGELA_CEMETERY
        | CS_HSP_ALT_RADIO_QUIZ
        | CS_BOWL_MARIA
        | CS_HSP_ALT_LAURA_LEAVES
        | CS_END_MARIA_EPILOGUE
        | CS_END_REBIRTH_EPILOGUE => true,
        CS_APT_RPT_CLOSET => (camera_pos_x - (-20_133.998)).abs() < 1.0,
        CS_HTL_ALT_RPT_BOSS_INTRO => (camera_pos_x - (-19_808.115)).abs() < 1.0,
        _ => false,
    }
}

/// Evaluates `BFaWAtticFix` (`Patches/AtticShadowFixes.cpp:73-83`):
/// returns `-10.0` in Baldwin Mansion attic (`R_MAN_ATTIC = 0xC7` in `Patches.h`, or `0xD8`)
/// when `camera_pos_y == -1450.0` to hide the dead shadow caster, and `10.0` otherwise.
#[must_use]
pub fn bfaw_attic_shadow_cutoff_y(room_id: u32, camera_pos_y: f32) -> f32 {
    const R_MAN_ATTIC_PATCHES_H: u32 = 0xC7;
    const R_MAN_ATTIC_LEGACY: u32 = 0xD8;
    if (room_id == R_MAN_ATTIC_PATCHES_H || room_id == R_MAN_ATTIC_LEGACY)
        && (camera_pos_y - (-1450.0)).abs() < 1.0
    {
        -10.0
    } else {
        10.0
    }
}

/// Evaluates `BFaWAtticFix` (`Patches/AtticShadowFixes.cpp:73-83`) gated on `enable_sh2ee_world_fixes`.
/// Returns `10.0` in strict 1:1 Vanilla PS2 mode (`enable_sh2ee_world_fixes == false`).
#[must_use]
pub fn bfaw_attic_shadow_cutoff_y_gated(
    room_id: u32,
    camera_pos_y: f32,
    enable_sh2ee_world_fixes: bool,
) -> f32 {
    if !enable_sh2ee_world_fixes {
        10.0
    } else {
        bfaw_attic_shadow_cutoff_y(room_id, camera_pos_y)
    }
}
