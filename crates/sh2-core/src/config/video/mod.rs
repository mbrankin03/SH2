//! Video, graphics, shadow, lighting, and outdoor streaming configuration options.

mod display;
mod effects;
mod fmv;

use serde::{Deserialize, Serialize};

pub use display::{
    FogQuality, FrameRateCap, InternalResolution, UiAspectLayoutMode, UiFontRenderer,
    WindowDisplayMode, WorldTextureQuality,
};
pub use effects::{
    AntiAliasingMode, CutawayQuality, FilmGrainStyle, FmvCutsceneSource, LightingProfile,
    OutdoorStreamingMode, ShadowQualityMode, WaterQualityMode,
};
pub use fmv::FmvSharpenLevel;

/// Minimum configurable HDR peak brightness in nits (`SH2-97`).
pub const HDR_PEAK_NITS_MIN: u32 = 400;
/// Maximum configurable HDR peak brightness in nits (`SH2-97`).
pub const HDR_PEAK_NITS_MAX: u32 = 1600;
/// Default HDR peak brightness in nits (QD-OLED 1000-nit Peak mode, `SH2-97`).
pub const HDR_PEAK_NITS_DEFAULT: u32 = 1000;
/// Step increment for HDR peak brightness slider in nits (`SH2-97`).
pub const HDR_PEAK_NITS_STEP: u32 = 100;

/// Minimum configurable HDR UI / subtitles paper-white luminance in nits (`SH2-97`).
pub const HDR_PAPER_WHITE_MIN: u32 = 100;
/// Maximum configurable HDR UI / subtitles paper-white luminance in nits (`SH2-97`).
pub const HDR_PAPER_WHITE_MAX: u32 = 300;
/// Default HDR UI / subtitles paper-white luminance in nits (`SH2-97`).
pub const HDR_PAPER_WHITE_DEFAULT: u32 = 200;
/// Step increment for HDR UI paper-white slider in nits (`SH2-97`).
pub const HDR_PAPER_WHITE_STEP: u32 = 25;

/// Minimum HDR shadow/mid-tone contrast multiplier (`0.80` = lifted shadows, `SH2-97`).
pub const HDR_CONTRAST_MIN: f32 = 0.80;
/// Maximum HDR shadow/mid-tone contrast multiplier (`1.25` = deeper CRT/OLED shadows, `SH2-97`).
pub const HDR_CONTRAST_MAX: f32 = 1.25;
/// Step increment for HDR contrast adjustment (`0.05`, `SH2-97`).
pub const HDR_CONTRAST_STEP: f32 = 0.05;
/// Default HDR contrast multiplier (`1.00` = pure Gamma 2.2 CRT/OLED response, `SH2-97`).
pub const HDR_CONTRAST_DEFAULT: f32 = 1.00;

/// Video and graphics options.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoOptions {
    pub resolution: InternalResolution,
    pub display_mode: WindowDisplayMode,
    /// Optional target display monitor name (`MonitorHandle::name()`, `SH2-370`).
    /// `None` (default) selects `"Auto (Primary)"`. Untouched by `Ps2Authentic`.
    #[serde(default)]
    pub display_monitor: Option<String>,
    pub vsync: bool,
    pub framerate_cap: FrameRateCap,
    /// Low-latency frame pacing (`native-upgrade`, `SH2-329`): configures swapchain
    /// `desired_maximum_frame_latency = 1` and prefers low-latency present modes (`Mailbox` when
    /// V-Sync is on, `Immediate` when V-Sync is off). Strictly `false` (`latency = 2`) in
    /// `Default`, `Ps2Authentic`, and `Sh2ee`; `true` in `NativeEnhanced`.
    #[serde(default)]
    pub low_latency_mode: bool,
    pub fog_quality: FogQuality,
    /// Procedural film grain noise intensity in percentage (0 to 100).
    pub grain_intensity: u32,
    pub volumetric_light: bool,
    pub lens_flare: bool,
    pub depth_of_field: bool,
    /// 3-tier World (`.map`) & Character (`.mdl`) texture quality (`SH2-92`).
    #[serde(default)]
    pub texture_quality: WorldTextureQuality,
    /// 3-tier Cutaway, Puzzle & Map image quality (`SH2-91`).
    #[serde(default)]
    pub cutaway_quality: CutawayQuality,
    /// SH2:EE `FullscreenImages.cpp` cutaway scaling (`4:3` pillarboxed vs `16:9` widescreen crop, `SH2-91`).
    #[serde(default)]
    pub cutaway_aspect_mode: crate::cutaway::CutawayAspectMode,
    /// Shadow rendering mode: Classic PS2 `.kg1`/`.kg2` stencil, SH2:EE soft stencil, or Native PCSS (`SH2-81`).
    #[serde(default)]
    pub shadow_quality: ShadowQualityMode,
    /// Room & character lighting parity profile (`SH2-81`).
    #[serde(default)]
    pub lighting_profile: LightingProfile,
    /// Outdoor `.map` tile residency mode: Classic PS2 `2x2`, Native `5x5`, or Whole-Town (`SH2-78`).
    #[serde(default)]
    pub outdoor_streaming_mode: OutdoorStreamingMode,
    /// Opt-in seamless indoor doorway streaming, warm-cache transition cross-fade, and stencil
    /// doorway portal preview (`native-upgrade`, `SH2-515`). No PS2/PC counterpart exists:
    /// defaults to `false`, strictly forced `false` in `Ps2Authentic`, `Sh2ee`, and
    /// `handheld_low_ram_mode` so strict 1:1 fade-to-black door transitions remain unchanged and
    /// allocate zero extra VRAM when disabled.
    #[serde(default)]
    pub seamless_door_streaming: bool,
    /// Modern ACES filmic tonemapping (`native-upgrade`, `SH2-136`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub aces_tonemapping: bool,
    /// Water surface quality mode (`ClassicPs2` / `EnhancedEdition` / `NativeEnhanced`, `SH2-104`).
    #[serde(default)]
    pub water_quality: WaterQualityMode,
    /// Real-time planar water reflections on Toluca Lake (`native-upgrade`, `SH2-80`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_water_reflections: bool,
    /// Interactive oar water ripple rings on Toluca Lake (`native-upgrade`, `SH2-80`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_oar_ripples: bool,
    /// Dynamic micro-point-light flash on metallic bullet impact sparks (`native-upgrade`, `SH2-100`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_spark_flash_lights: bool,
    /// SH2:EE 4-triangle tapered raindrop teardrops (`RainParticles.cpp`, `halfWidth = 1.0`,
    /// `halfHeight = 50.0` mm) with `45°` flashlight cone illumination (`SH2-119`).
    /// When `false` (`Ps2Authentic`), renders 1:1 PS2 thin vertical gradient streaks
    /// (`Effect/ef_rain.c` `efRainDropDrawLINE` `0x0022cce0`).
    #[serde(default)]
    pub enable_enhanced_rain: bool,
    /// Use SH2:EE title screen (`SILENT HILL 2 / ENHANCED EDITION`) when `true`, or original PS2 (`SILENT HILL 2`) when `false`.
    #[serde(default = "default_true")]
    pub enable_enhanced_title_screen: bool,
    /// Opt-in forward-Z camera-movement UV drift on the 2D screen-fog overlay (`SH2-229`).
    /// When `false` (default, strict 1:1 PS2 `fog_view_screen_fog` `0x0016c1c0`), screen-fog UV
    /// scrolling couples strictly to view-space `X`/`Y` displacement and wind.
    #[serde(default)]
    pub enable_forward_fog_parallax: bool,
    /// Compensate depth-fog bounds and radial distance for modern OTS / First-Person cameras
    /// so world-space fog density matches the PS2 Rail camera (`native-upgrade`, `SH2-339`).
    /// Always bypassed in `ClassicPs2Rail` and cutscenes; `false` in `Ps2Authentic`/`Sh2ee`,
    /// `true` in `NativeEnhanced`.
    #[serde(default)]
    pub modern_camera_fog_compensation: bool,
    /// Subtle screen-space grime Contact GTAO (`native-upgrade`, `SH2-102`).
    /// Disabled (`false`) in `Ps2Authentic` and `Sh2ee`; enabled (`true`) in `NativeEnhanced`.
    #[serde(default)]
    pub contact_gtao: bool,
    /// Clustered Forward+ multi-light grid, 4096x4096 dynamic shadow atlas, and multi-light
    /// volumetric fog god rays (`native-upgrade`, `SH2-11`).
    /// Disabled (`false`) in `Ps2Authentic` and `Sh2ee`; enabled (`true`) in `NativeEnhanced`.
    #[serde(default)]
    pub clustered_lighting: bool,
    /// Decouple baked PS2 per-vertex radiance (`v5 * c22`) on `.map` modes `{4, 5, 7}` while
    /// keeping `c26` intact on modes `{1, 2, 6}` (`native-upgrade`, `SH2-511`; `SH2-231` Path
    /// Tracing foundation). Strictly `false` by default and in `Ps2Authentic`, `Sh2ee`, and
    /// `NativeEnhanced`.
    #[serde(default)]
    pub decouple_baked_vertex_lighting: bool,
    /// Pre-grain morphological SMAA 1x (`SH2-86`) or hardware 4x/8x MSAA + A2C (`SH2-433`).
    /// `Off` in `Ps2Authentic` and `Sh2ee`; `Msaa4x` in `NativeEnhanced` (`SH2-486`).
    #[serde(default)]
    pub anti_aliasing: AntiAliasingMode,
    /// Film grain tiling & tint style (`SH2-86`).
    /// `Ps2Classic448p` in `Ps2Authentic`, `Sh2EeNative128px` in `Sh2ee`, `Sh2EeVirtualScaled` in `NativeEnhanced`.
    #[serde(default)]
    pub film_grain_style: FilmGrainStyle,
    /// Native 16-bit linear scRGB HDR swapchain output on supported Wayland/Vulkan/DXGI/Android
    /// displays (`native-upgrade`, `SH2-97`). Automatically falls back to SDR sRGB when unsupported.
    #[serde(default)]
    pub hdr_output: bool,
    /// Calibrated HDR peak specular luminance in nits (`400..=1600`, `SH2-97`).
    #[serde(default = "default_hdr_peak_nits")]
    pub hdr_peak_nits: u32,
    /// Calibrated HDR UI & subtitles paper-white luminance in nits (`100..=300`, `SH2-97`).
    #[serde(default = "default_hdr_paper_white_nits")]
    pub hdr_paper_white_nits: u32,
    /// HDR shadow/mid-tone contrast multiplier (`0.80..=1.25`, `1.00` = pure Gamma 2.2 CRT/OLED
    /// black floor without lifting `0.000 nit` black, `SH2-97`).
    #[serde(default = "default_hdr_contrast")]
    pub hdr_contrast: f32,
    /// QD-OLED Care Mode: automatic static HUD auto-dimming (`100% -> 25%`) and subtle `±2 px`
    /// sinusoidal pixel orbiting (`native-upgrade`, `SH2-97`).
    #[serde(default)]
    pub oled_care_mode: bool,
    /// Optional ultra-subtle dark pillarbar fill on `4:3` cutaways/viewports to mitigate
    /// differential QD-OLED aging (`native-upgrade`, `SH2-97`; active only with `oled_care_mode`).
    #[serde(default)]
    pub oled_pillarbar_guard: bool,
    /// FMV cutscene video source preference (`SH2-90`).
    #[serde(default)]
    pub fmv_source: FmvCutsceneSource,
    /// Procedural film grain overlay over non-vanilla FMVs (`native-upgrade`).
    ///
    /// Strictly `false` in `Default`, `Ps2Authentic`, and `Sh2ee` (matching `SLUS_202.28`
    /// `MovieMain` `0x002877b0` and `sh2pc.exe` `FUN_0043dd10` `0x0043dd10` / `_BinkDoFrame@4`
    /// `0x0056fc70`, IAT `0x024a6bcc`, which apply zero synthetic film grain). Scaled by
    /// `grain_intensity` when enabled on non-vanilla sources; always forced to `0.0` on
    /// `FmvCutsceneSource::VanillaPc`.
    #[serde(default)]
    pub fmv_film_grain_enabled: bool,
    /// Contrast-adaptive sharpening (CAS) tier over non-vanilla FMVs (`native-upgrade`).
    ///
    /// Strictly [`FmvSharpenLevel::Off`] in `Default`, `Ps2Authentic`, and `Sh2ee`;
    /// [`FmvSharpenLevel::Soft`] in `NativeEnhanced`. Always forced to `0.0` on
    /// `FmvCutsceneSource::VanillaPc`.
    #[serde(default)]
    pub fmv_sharpen_level: FmvSharpenLevel,
    /// UI text font rendering backend (`AuthenticBitmap` vs `HdVectorPalatino`, `SH2-124`).
    #[serde(default)]
    pub font_renderer: UiFontRenderer,
    /// Aspect-ratio layout mode for 2D UI screens and HUD overlays (`native-upgrade`, `SH2-512`).
    /// Always forced to [`UiAspectLayoutMode::Authentic4x3Pillarbox`] in `Ps2Authentic`/`Sh2ee`.
    #[serde(default)]
    pub ui_aspect_layout_mode: UiAspectLayoutMode,
    /// In-engine 3D cutscene aspect framing mode (`SH2-77`, `SH2-286`).
    /// Defaults strictly to [`crate::cutscene::CutsceneWidescreenMode::Pillarbox4x3`] in Vanilla PS2 mode.
    #[serde(default)]
    pub cutscene_widescreen_mode: crate::cutscene::CutsceneWidescreenMode,
    /// Top/bottom cutscene letterbox bar policy (`SH2-77`, `SH2-286`).
    /// Defaults strictly to [`crate::cutscene::CutsceneBorderMode::Enabled`] in Vanilla PS2 mode.
    #[serde(default)]
    pub cutscene_border_mode: crate::cutscene::CutsceneBorderMode,
    /// Optional path to an extracted custom Adreno Vulkan driver `.so` loaded via `libadrenotools`
    /// on Android (e.g., Mesa Turnip / Qualcomm Apex, `SH2-299`).
    /// `None` (default) uses the stock system Vulkan driver. Untouched by `Ps2Authentic`.
    #[serde(default)]
    pub custom_vulkan_driver_path: Option<String>,
    /// Handheld / Low-RAM & Thermal profile (`SH2-298`).
    ///
    /// When `true`, GPU initialization selects `wgpu::MemoryHints::MemoryUsage` and the profile
    /// configures low-VRAM / low-thermal rendering defaults (`720p`, `ClassicPs2LoadBg2x2`,
    /// `Sh2eeHd` textures, `EnhancedEditionSoft` shadows, and heavy GPU passes disabled).
    /// Defaults to `false` so desktop and strict 1:1 `Ps2Authentic` behavior remain untouched.
    #[serde(default)]
    pub handheld_low_ram_mode: bool,
}

const fn default_true() -> bool {
    true
}

const fn default_hdr_peak_nits() -> u32 {
    HDR_PEAK_NITS_DEFAULT
}

const fn default_hdr_paper_white_nits() -> u32 {
    HDR_PAPER_WHITE_DEFAULT
}

const fn default_hdr_contrast() -> f32 {
    HDR_CONTRAST_DEFAULT
}

impl Default for VideoOptions {
    fn default() -> Self {
        Self {
            resolution: InternalResolution::default(),
            display_mode: WindowDisplayMode::default(),
            display_monitor: None,
            vsync: true,
            framerate_cap: FrameRateCap::default(),
            low_latency_mode: false,
            fog_quality: FogQuality::default(),
            // Strict 1:1 PS2 `DAT_002adb52 = 0x60` (`32/128` blend weight in `sh2gfw_Set_Noise`).
            grain_intensity: 100,
            volumetric_light: false,
            lens_flare: true,
            depth_of_field: true,
            texture_quality: WorldTextureQuality::default(),
            cutaway_quality: CutawayQuality::default(),
            cutaway_aspect_mode: crate::cutaway::CutawayAspectMode::default(),
            shadow_quality: ShadowQualityMode::default(),
            lighting_profile: LightingProfile::default(),
            outdoor_streaming_mode: OutdoorStreamingMode::default(),
            seamless_door_streaming: false,
            aces_tonemapping: false,
            water_quality: WaterQualityMode::default(),
            enable_water_reflections: false,
            enable_oar_ripples: false,
            enable_spark_flash_lights: false,
            enable_enhanced_rain: false,
            enable_forward_fog_parallax: false,
            modern_camera_fog_compensation: false,
            contact_gtao: false,
            clustered_lighting: false,
            decouple_baked_vertex_lighting: false,
            anti_aliasing: AntiAliasingMode::default(),
            film_grain_style: FilmGrainStyle::default(),
            hdr_output: false,
            hdr_peak_nits: HDR_PEAK_NITS_DEFAULT,
            hdr_paper_white_nits: HDR_PAPER_WHITE_DEFAULT,
            hdr_contrast: HDR_CONTRAST_DEFAULT,
            oled_care_mode: false,
            oled_pillarbar_guard: false,
            enable_enhanced_title_screen: true,
            fmv_source: FmvCutsceneSource::default(),
            fmv_film_grain_enabled: false,
            fmv_sharpen_level: FmvSharpenLevel::default(),
            font_renderer: UiFontRenderer::default(),
            ui_aspect_layout_mode: UiAspectLayoutMode::default(),
            cutscene_widescreen_mode: crate::cutscene::CutsceneWidescreenMode::default(),
            cutscene_border_mode: crate::cutscene::CutsceneBorderMode::default(),
            custom_vulkan_driver_path: None,
            handheld_low_ram_mode: false,
        }
    }
}
