//! Aspect-aware cutscene field-of-view (FOV), widescreen framing modes (`CutsceneWidescreenMode`),
//! and 4:3 letterbox/pillarbox border policies (`CutsceneBorderMode`) (`SH2-77`).
//!
//! # Ground Truth & SH2:EE Reference
//! - **Native PS2/PC `DdsPlay` (`SLUS_202.28` `0x001b1980` `Event/demoview.c`, `sh2pc.exe`
//!   `0x004a176b` / `0x004a17b1` / `0x006b06ac`)**:
//!   - Authored for a `4:3` (`640x448` PS2 / `640x480` PC) frame:
//!     $$\text{scr\_z} = \text{plane} \times 1.14702 \times \text{demo\_fov\_scale}$$
//!     $$\text{fov\_y} = 2 \arctan\left(\frac{224.0}{\text{scr\_z}}\right)$$
//!   - Non-finite results or values below the defensive floor [`sh2_assets::formats::demo::MIN_VALID_SCR_Z`]
//!     (`50.0`, distinct from `vcSetProjectionValue`'s `param_1 == 0.0` check) fall back to
//!     [`DEMO_SCREEN_SY`] (`448.0`, matching `PS2_DEFAULT_PROJECTION_SCR_Z` in `SLUS_202.28`
//!     `vcSetProjectionValue` `0x0019db80` / `0x0019db98`, `view/vc_main.c:4104`).
//! - **SH2:EE `ReduceCutsceneFOV` (`ThirteenAG/WidescreenFixesPack`
//!   `source/SilentHill2.WidescreenFix/dllmain.cpp:595-612` pinned at commit
//!   `f3ef32b1856f27bd8d28cb01a1e4aaebd64ec115` by `Silent-Hill-2-Enhancements` `1df2812`;
//!   pre-FusionFix rename HEAD `aef0731a06cdf4ededd750f7cae4d329d8cc6fe4:734-762`;
//!   `native-upgrade`)**:
//!   - Scales the projection focal-distance multiplier linearly by `aspect / (4.0 / 3.0)` (exact
//!     Vert- scaling preserving the authored `4:3` horizontal FOV so off-screen actors parked
//!     outside the `4:3` frame stay hidden), clamping at `16:9` so `20:9`, `21:9`, and `32:9`
//!     ultrawide displays avoid further vertical cropping:
//!     - `f1472 = 1.14702f / (1.0f / (aspect / (4.0f / 3.0f)))` (clamped to `1.529359937f` above
//!       `1.78f` in upstream; clamped here at [`STANDARD_16X9_ASPECT`] `16.0 / 9.0 = 1.7777778f`
//!       to avoid the `+0.0022` overshoot between `16:9` and `1.78`).
//!     - `f1043 = 1.0437882f / (1.0f / (aspect / (4.0f / 3.0f)))` (clamped to `1.391717553f`).
//!   - Verified 1:1 against all four patched sites in retail `sh2pc.exe` (V10):
//!     - `pattern_1` (2 hits): `0x004A0B63` (`FUN_004a09f0` / `DramaDemoSkipLast` `0x001b2f10`,
//!       `sh2pc_004a0000.c:691`; v1.1 comment `0x004A0E13`) and `0x004A17B1` (`FUN_004a13c0` /
//!       `DdsPlay` `0x001b1980`, `sh2pc_004a0000.c:1170`; v1.1 comment `0x004A1A61`) — both
//!       multiply by `.rdata` `0x006B06AC` (`1.14701998f`, `0x3f92d18d`) into `DAT_01f80fc0`.
//!     - `pattern_2` (1 hit): `0x0059F70D` (Leave Ending extra demo `0x0059F6E0`, `demo_no = 90`
//!       / `0x5a`, `data/demo/mry_yarinaoshi_i/mry_yarinaoshi_i.dds`; v1.1 comment `0x0059FFBD`) —
//!       multiplies by `.rdata` `0x006B06AC` (`1.14701998f`) into `DAT_01f80fc0`.
//!     - `pattern_3` (1 hit): `0x005A1015` (Maria Ending extra demo `0x005A0F10`, `demo_no = 93`
//!       / `0x5d`, `data/demo/mar_isho_i/end_maria_i.dds`; v1.1 comment `0x005A18C5`) — multiplies
//!       `0x008E7BCC` (`918.79303f`) by `.rdata` `0x0074CBA4` (`1.04378819f`, `0x3f859ada`) into
//!       `DAT_01f80fc0`.
//!   - Note (`SH2-493`): The prior `SH2EE_16X9_SCR_Z_ZOOM = 1.125` value does not appear in
//!     `WidescreenFixesPack` or `Silent-Hill-2-Enhancements` and has been replaced with the exact
//!     upstream ratio `STANDARD_16X9_ASPECT / AUTHORED_4X3_ASPECT` (`4.0 / 3.0 = 1.3333333f`).
//! - **Modern Native Hor+ with Smart 4:3 Frustum Culling (`UltrawideHorPlusSmartCull`,
//!   `native-upgrade`)**:
//!   - Preserves the full authored vertical FOV (`scr_z` uncropped) across `16:9`, `21:9`, and `32:9`
//!     while computing the exact authored `4:3` horizontal frustum cone (`fov_x_4_3`) so stationary
//!     actors parked outside the `4:3` frame are automatically culled in the widescreen side margins.

use serde::{Deserialize, Serialize};
use sh2_assets::formats::demo::{clamp_demo_scr_z, raw_demo_scr_z, DEMO_SCREEN_SY};

/// Original authored 4:3 aspect ratio (`4.0 / 3.0 = 1.3333334`, math-derived PS2/PC reference frame).
pub const AUTHORED_4X3_ASPECT: f32 = 4.0 / 3.0;

/// Standard 16:9 widescreen aspect ratio (`16.0 / 9.0 = 1.7777778`, math-derived `native-upgrade`).
pub const STANDARD_16X9_ASPECT: f32 = 16.0 / 9.0;

/// Standard 21:9 ultrawide aspect ratio (`64.0 / 27.0 = 2.3703704`, e.g. `2560x1080` / `3440x1440`, math-derived `native-upgrade`).
pub const ULTRAWIDE_21X9_ASPECT: f32 = 64.0 / 27.0;

/// Super-ultrawide 32:9 aspect ratio (`32.0 / 9.0 = 3.5555556`, e.g. `5120x1440`, math-derived `native-upgrade`).
pub const SUPER_ULTRAWIDE_32X9_ASPECT: f32 = 32.0 / 9.0;

/// SH2:EE `ReduceCutsceneFOV` maximum focal-length zoom multiplier at `>= 16:9`
/// (`STANDARD_16X9_ASPECT / AUTHORED_4X3_ASPECT = 4.0 / 3.0 = 1.3333333`, `f32` `0x3faaaaaa`,
/// `native-upgrade`; `SH2-493`).
///
/// Verified against `ThirteenAG/WidescreenFixesPack` commit
/// `f3ef32b1856f27bd8d28cb01a1e4aaebd64ec115` (`source/SilentHill2.WidescreenFix/dllmain.cpp:595-612`):
/// `1.14702f * SH2EE_16X9_SCR_Z_ZOOM == 1.529359937f` (bit-exact `0x3fc3c211`) and
/// `1.0437882f * SH2EE_16X9_SCR_Z_ZOOM == 1.391717553f` (bit-exact `0x3fb223cd`).
pub const SH2EE_16X9_SCR_Z_ZOOM: f32 = STANDARD_16X9_ASPECT / AUTHORED_4X3_ASPECT;

/// Widescreen framing and off-screen actor culling mode for in-engine 3D cutscenes (`SH2-77`).
///
/// Defaults strictly to [`Self::Pillarbox4x3`] for 1:1 Vanilla PS2/PC parity (`SH2-286`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CutsceneWidescreenMode {
    /// Renders cutscenes inside an authentic `4:3` pillarboxed sub-viewport with black side bars
    /// (strict 1:1 Vanilla PS2/PC default).
    #[default]
    Pillarbox4x3,
    /// Scales `scr_z` by `viewport_aspect.clamp(4.0 / 3.0, 16.0 / 9.0) / (4.0 / 3.0)` (`1.0` at
    /// `4:3` up to `4.0 / 3.0 = 1.3333333` at `>= 16:9`, matching `ThirteenAG/WidescreenFixesPack`
    /// `ReduceCutsceneFOV` Vert- scaling without over-cropping `20:9`, `21:9`, or `32:9` displays).
    Sh2eeZoom16x9,
    /// Native Hor+ widescreen/ultrawide framing (`scr_z = plane * 1.14702 * demo_fov_scale`)
    /// preserving full vertical height across `16:9`, `21:9`, and `32:9`, paired with smart off-screen
    /// `4:3` parked actor frustum culling.
    UltrawideHorPlusSmartCull,
}

impl CutsceneWidescreenMode {
    /// Cycles to the next [`CutsceneWidescreenMode`] variant for interactive HUD/options toggling.
    #[inline]
    pub const fn next(self) -> Self {
        match self {
            Self::Pillarbox4x3 => Self::Sh2eeZoom16x9,
            Self::Sh2eeZoom16x9 => Self::UltrawideHorPlusSmartCull,
            Self::UltrawideHorPlusSmartCull => Self::Pillarbox4x3,
        }
    }

    /// Cycles to the previous [`CutsceneWidescreenMode`] variant for Options UI navigation.
    #[inline]
    pub const fn prev(self) -> Self {
        match self {
            Self::Pillarbox4x3 => Self::UltrawideHorPlusSmartCull,
            Self::Sh2eeZoom16x9 => Self::Pillarbox4x3,
            Self::UltrawideHorPlusSmartCull => Self::Sh2eeZoom16x9,
        }
    }

    /// Short human-readable label for debug HUDs and menus.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UltrawideHorPlusSmartCull => "Hor+ + Smart 4:3 Cull",
            Self::Sh2eeZoom16x9 => "SH2:EE 16:9 Zoom (1.333x)",
            Self::Pillarbox4x3 => "Authentic 4:3 Pillarbox",
        }
    }

    /// Returns `true` if off-screen stationary `4:3` actor frustum culling is active in this mode.
    #[inline]
    pub const fn uses_smart_offscreen_culling(self) -> bool {
        matches!(self, Self::UltrawideHorPlusSmartCull | Self::Sh2eeZoom16x9)
    }
}

/// Policy for top/bottom cutscene letterbox bars (`DisableCutsceneBorders` in
/// `WidescreenFixesPack/WidescreenFixesPack.cpp:88-98`).
///
/// Defaults strictly to [`Self::Enabled`] for 1:1 Vanilla PS2 `DramaDemoFade` (`0x001b3390`)
/// letterbox framing (`SH2-286`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CutsceneBorderMode {
    /// Always render original PS2 cutscene letterbox borders (`DramaDemoFade` `0x001b3390`,
    /// `Event/demoview.c:1067-1077`: Q12 bars `0xf000..0xf400` and `0x0c00..0x1000`, i.e.,
    /// `1024/8192 = 12.5%` per edge; Vanilla PS2 default). Note: `f0 = 0.395, f1 = 0.605` are
    /// SH2:EE `WidescreenFixesPack` values, not PS2 `DramaDemoFade`.
    #[default]
    Enabled,
    /// Automatically hides top/bottom `4:3` letterbox bars when `viewport_aspect > 4.0 / 3.0`
    /// so widescreen/ultrawide viewports are not double-cropped vertically, while preserving borders on `4:3`.
    Auto,
    /// Always hide cutscene letterbox borders regardless of aspect ratio.
    Disabled,
}

impl CutsceneBorderMode {
    /// Cycles to the next [`CutsceneBorderMode`] variant.
    #[inline]
    pub const fn next(self) -> Self {
        match self {
            Self::Enabled => Self::Auto,
            Self::Auto => Self::Disabled,
            Self::Disabled => Self::Enabled,
        }
    }

    /// Cycles to the previous [`CutsceneBorderMode`] variant.
    #[inline]
    pub const fn prev(self) -> Self {
        match self {
            Self::Enabled => Self::Disabled,
            Self::Auto => Self::Enabled,
            Self::Disabled => Self::Auto,
        }
    }

    /// Short human-readable label for Options UI.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enabled => "Enabled (PS2 1:1)",
            Self::Auto => "Auto (Hide in Wide)",
            Self::Disabled => "Disabled",
        }
    }

    /// Returns `true` if top/bottom letterbox bars should be hidden for the given `viewport_aspect` and `widescreen_mode`.
    #[inline]
    pub fn should_hide_letterbox_bars(
        self,
        viewport_aspect: f32,
        widescreen_mode: CutsceneWidescreenMode,
    ) -> bool {
        match self {
            Self::Disabled => true,
            Self::Enabled => false,
            Self::Auto => {
                widescreen_mode != CutsceneWidescreenMode::Pillarbox4x3
                    && viewport_aspect > AUTHORED_4X3_ASPECT + 1e-3
            }
        }
    }
}

/// Computes the aspect-aware projection focal distance `scr_z` for `camera_plane`, `demo_fov_scale`,
/// `viewport_aspect`, and [`CutsceneWidescreenMode`] (`SLUS_202.28` `DdsPlay` `0x001b1980` /
/// `DramaDemoSkipLast` `0x001b2f10`, `sh2pc.exe` `0x004a0b63` / `0x004a17b1` / `0x006b06ac`,
/// SH2:EE `ReduceCutsceneFOV` `f3ef32b1856f27bd8d28cb01a1e4aaebd64ec115`).
#[inline]
pub fn compute_widescreen_scr_z(
    camera_plane: f32,
    demo_fov_scale: f32,
    viewport_aspect: f32,
    mode: CutsceneWidescreenMode,
) -> f32 {
    let mut scr_z = raw_demo_scr_z(camera_plane, demo_fov_scale);
    if mode == CutsceneWidescreenMode::Sh2eeZoom16x9 {
        let clamped_aspect = if viewport_aspect.is_finite() {
            viewport_aspect.clamp(AUTHORED_4X3_ASPECT, STANDARD_16X9_ASPECT)
        } else {
            AUTHORED_4X3_ASPECT
        };
        let zoom = (clamped_aspect / AUTHORED_4X3_ASPECT).clamp(1.0, SH2EE_16X9_SCR_Z_ZOOM);
        // Apply `Sh2eeZoom16x9` zoom before `clamp_demo_scr_z` so `46.0 <= base_scr_z < 50.0`
        // at 16:9 scales above `MIN_VALID_SCR_Z` (`>= 61.33`) instead of snapping to `448.0`,
        // preserving prior `demo/widescreen.rs` ordering.
        scr_z *= zoom;
    }
    clamp_demo_scr_z(scr_z)
}

/// Computes aspect-aware vertical field-of-view in radians (`fov_y`) from `camera_plane`,
/// `demo_fov_scale`, `viewport_aspect`, and [`CutsceneWidescreenMode`] (`DdsPlay` in
/// `SLUS_202.28` `0x001b1980`, `sh2pc.exe` `0x004a176b` / `0x006b06ac`, `SH2-77`):
///
/// $$\text{scr\_z} = \text{compute\_widescreen\_scr\_z}(\text{plane}, \text{scale}, \text{aspect}, \text{mode})$$
/// $$\text{fov\_y} = 2 \arctan\left(\frac{224.0}{\text{scr\_z}}\right)$$
#[inline]
pub fn compute_widescreen_vertical_fov_radians(
    camera_plane: f32,
    demo_fov_scale: f32,
    viewport_aspect: f32,
    mode: CutsceneWidescreenMode,
) -> f32 {
    let scr_z = compute_widescreen_scr_z(camera_plane, demo_fov_scale, viewport_aspect, mode);
    2.0 * (DEMO_SCREEN_SY * 0.5 / scr_z).atan()
}

/// Computes the authored `4:3` vertical and horizontal field-of-view in radians `(fov_y_4x3, fov_x_4x3)`
/// for a given `camera_plane` and `demo_fov_scale`.
///
/// Used by smart off-screen actor frustum culling to determine whether an actor lies inside the
/// original `4:3` camera cone (`fov_x_4_3 = 2 * atan(tan(fov_y_4_3 / 2) * (4.0 / 3.0))`).
#[inline]
pub fn authored_4x3_fov_radians(camera_plane: f32, demo_fov_scale: f32) -> (f32, f32) {
    let scr_z = compute_widescreen_scr_z(
        camera_plane,
        demo_fov_scale,
        AUTHORED_4X3_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    let half_tan_y = DEMO_SCREEN_SY * 0.5 / scr_z;
    let fov_y = 2.0 * half_tan_y.atan();
    let fov_x = 2.0 * (half_tan_y * AUTHORED_4X3_ASPECT).atan();
    (fov_y, fov_x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_widescreen_scr_z_and_fov_across_aspects() {
        let plane = 300.0;
        let scale = 1.0;

        // 1. Pillarbox4x3 & UltrawideHorPlusSmartCull preserve vertical scr_z across all aspects
        let z_4_3 = compute_widescreen_scr_z(
            plane,
            scale,
            AUTHORED_4X3_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        for aspect in [
            1.0,
            AUTHORED_4X3_ASPECT,
            1.6,
            STANDARD_16X9_ASPECT,
            20.0 / 9.0,
            ULTRAWIDE_21X9_ASPECT,
            SUPER_ULTRAWIDE_32X9_ASPECT,
        ] {
            for mode in [
                CutsceneWidescreenMode::Pillarbox4x3,
                CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
            ] {
                let z = compute_widescreen_scr_z(plane, scale, aspect, mode);
                assert!((z - z_4_3).abs() < 1e-5, "{mode:?} @ {aspect}");
            }
        }

        // 2. Sh2eeZoom16x9 matches WidescreenFixesPack ReduceCutsceneFOV:
        //    1.0x at <= 4:3, aspect / (4/3) in (4:3, 16:9), clamped at 4/3 for >= 16:9
        let z_zoom_narrow =
            compute_widescreen_scr_z(plane, scale, 1.0, CutsceneWidescreenMode::Sh2eeZoom16x9);
        let z_zoom_4_3 = compute_widescreen_scr_z(
            plane,
            scale,
            AUTHORED_4X3_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        let z_zoom_16_10 =
            compute_widescreen_scr_z(plane, scale, 1.6, CutsceneWidescreenMode::Sh2eeZoom16x9);
        let z_zoom_16_9 = compute_widescreen_scr_z(
            plane,
            scale,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        let z_zoom_20_9 = compute_widescreen_scr_z(
            plane,
            scale,
            20.0 / 9.0,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        let z_zoom_21_9 = compute_widescreen_scr_z(
            plane,
            scale,
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        let z_zoom_32_9 = compute_widescreen_scr_z(
            plane,
            scale,
            SUPER_ULTRAWIDE_32X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );

        assert!((z_zoom_narrow - z_4_3).abs() < 1e-5);
        assert!((z_zoom_4_3 - z_4_3).abs() < 1e-5);
        assert!((z_zoom_16_10 / z_4_3 - 1.2).abs() < 1e-5);
        assert!((z_zoom_16_9 - z_4_3 * (4.0 / 3.0)).abs() < 1e-4);
        // 20:9, 21:9, and 32:9 must clamp to the 16:9 zoom factor (4/3)
        assert!((z_zoom_20_9 - z_zoom_16_9).abs() < 1e-5);
        assert!((z_zoom_21_9 - z_zoom_16_9).abs() < 1e-5);
        assert!((z_zoom_32_9 - z_zoom_16_9).abs() < 1e-5);

        // Golden-vector agreement with WidescreenFixesPack f1472 & f1043 clamps (dllmain.cpp:602-603):
        //   sh2pc.exe 0x006B06AC = 1.14702f -> 1.529359937f
        //   sh2pc.exe 0x0074CBA4 = 1.0437882f -> 1.391717553f
        let f1472_clamped = sh2_assets::formats::demo::DEMO_SCR_Z_SCALE * SH2EE_16X9_SCR_Z_ZOOM;
        assert!((f1472_clamped - 1.529_359_9_f32).abs() < 1e-5);
        let f1043_retail: f32 = 1.043_788_2; // sh2pc.exe .rdata 0x0074CBA4
        assert!((f1043_retail * SH2EE_16X9_SCR_Z_ZOOM - 1.391_717_6_f32).abs() < 1e-5);

        // 3. Authored 4:3 horizontal FOV is wider than vertical FOV by atan(tan(fov_y/2) * 4/3)
        let (fov_y, fov_x) = authored_4x3_fov_radians(plane, scale);
        assert!(fov_x > fov_y);
        let expected_fov_x = 2.0 * ((fov_y * 0.5).tan() * (4.0 / 3.0)).atan();
        assert!((fov_x - expected_fov_x).abs() < 1e-6);

        // 4. compute_widescreen_vertical_fov_radians matches native 4:3 formula in Pillarbox4x3/Hor+
        let fov_native = compute_widescreen_vertical_fov_radians(
            plane,
            scale,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::Pillarbox4x3,
        );
        assert!((fov_native - fov_y).abs() < 1e-6);
        let fov_zoom = compute_widescreen_vertical_fov_radians(
            plane,
            scale,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        let expected_zoom_fov = 2.0 * (DEMO_SCREEN_SY * 0.5 / z_zoom_16_9).atan();
        assert!((fov_zoom - expected_zoom_fov).abs() < 1e-6);

        // 5. Non-finite inputs fall back cleanly to DEMO_SCREEN_SY / unzoomed 4:3 aspect.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                compute_widescreen_scr_z(
                    bad,
                    1.0,
                    STANDARD_16X9_ASPECT,
                    CutsceneWidescreenMode::Sh2eeZoom16x9,
                ),
                DEMO_SCREEN_SY
            );
            assert!(
                (compute_widescreen_scr_z(
                    plane,
                    bad,
                    STANDARD_16X9_ASPECT,
                    CutsceneWidescreenMode::Pillarbox4x3,
                ) - z_4_3)
                    .abs()
                    < 1e-5
            );
            assert!(
                (compute_widescreen_scr_z(plane, 1.0, bad, CutsceneWidescreenMode::Sh2eeZoom16x9,)
                    - z_4_3)
                    .abs()
                    < 1e-5
            );
        }

        // 6. Zoom-before-fallback ordering: `46.0 <= base_scr_z < 50.0` zooms above floor at 16:9.
        let edge_plane = 46.0 / sh2_assets::formats::demo::DEMO_SCR_Z_SCALE;
        assert_eq!(
            compute_widescreen_scr_z(
                edge_plane,
                1.0,
                AUTHORED_4X3_ASPECT,
                CutsceneWidescreenMode::Sh2eeZoom16x9,
            ),
            DEMO_SCREEN_SY
        );
        let edge_zoomed = compute_widescreen_scr_z(
            edge_plane,
            1.0,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        );
        assert!((edge_zoomed - 46.0 * SH2EE_16X9_SCR_Z_ZOOM).abs() < 1e-4);
    }

    #[test]
    fn test_cutscene_border_mode_auto() {
        assert!(!CutsceneBorderMode::Auto.should_hide_letterbox_bars(
            AUTHORED_4X3_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull
        ));
        assert!(CutsceneBorderMode::Auto.should_hide_letterbox_bars(
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull
        ));
        assert!(CutsceneBorderMode::Auto.should_hide_letterbox_bars(
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9
        ));
        assert!(!CutsceneBorderMode::Auto.should_hide_letterbox_bars(
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::Pillarbox4x3
        ));
    }
}
