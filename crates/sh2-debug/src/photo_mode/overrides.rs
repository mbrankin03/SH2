//! Non-destructive live atmosphere, flashlight, grain, and vignette overrides for Photo Mode (`SH2-89`).
//!
//! All overrides are strictly scoped to an active Photo Mode session and reset cleanly on exit
//! so strict 1:1 Vanilla PS2 presentation is completely untouched when Photo Mode is inactive.

use glam::Vec3;

/// Minimum Photo Mode fog density multiplier (`0.0` = fog disabled).
pub const PHOTO_FOG_DENSITY_MIN: f32 = 0.0;

/// Maximum Photo Mode fog density multiplier (`3.0` = 3× denser fog).
pub const PHOTO_FOG_DENSITY_MAX: f32 = 3.0;

/// Preset fog tint colors for quick Photo Mode atmosphere cycling.
pub const PHOTO_FOG_COLOR_PRESETS: [(&str, Option<[f32; 3]>); 5] = [
    ("STAGE DEFAULT", None),
    ("CLASSIC GREY", Some([0.62, 0.65, 0.68])),
    ("OTHERWORLD RUST", Some([0.42, 0.16, 0.10])),
    ("MIDNIGHT BLUE", Some([0.08, 0.12, 0.22])),
    ("SICKLY GREEN", Some([0.24, 0.34, 0.22])),
];

/// Non-destructive atmosphere and post-processing overrides active only during Photo Mode (`SH2-89`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoAtmosphereOverrides {
    /// Multiplier applied to active room fog density (`0.0..=3.0`, default `1.0`).
    pub fog_density_scale: f32,
    /// Index into [`PHOTO_FOG_COLOR_PRESETS`] (`0` = stage default / no override).
    pub fog_color_preset_index: usize,
    /// Optional RGB fog color override (`0.0..=1.0` linear/sRGB matching `FogUniforms::color`).
    pub fog_color_override: Option<[f32; 3]>,
    /// Optional flashlight on/off override (`None` = inherit gameplay/cutscene state).
    pub flashlight_override: Option<bool>,
    /// When `true`, decouples the flashlight from James and aims it from `flashlight_pos` / `flashlight_dir`.
    pub flashlight_detached: bool,
    /// Detached flashlight world-space position in PS2 mm.
    pub flashlight_pos: Vec3,
    /// Detached flashlight normalized world-space aim direction.
    pub flashlight_dir: Vec3,
    /// Optional film grain intensity percentage override (`0..=100`, `None` = inherit user options).
    pub grain_intensity_pct: Option<u32>,
    /// Photo Mode radial vignette strength (`0.0..=1.0`, default `0.0` = off).
    pub vignette_strength: f32,
    /// Hide Photo Mode HUD and gameplay HUD for clean 4K/ultrawide screenshots (`false` by default).
    pub hide_hud: bool,
}

impl Default for PhotoAtmosphereOverrides {
    fn default() -> Self {
        Self {
            fog_density_scale: 1.0,
            fog_color_preset_index: 0,
            fog_color_override: None,
            flashlight_override: None,
            flashlight_detached: false,
            flashlight_pos: Vec3::ZERO,
            flashlight_dir: Vec3::Z,
            grain_intensity_pct: None,
            vignette_strength: 0.0,
            hide_hud: false,
        }
    }
}

impl PhotoAtmosphereOverrides {
    /// Resets every override back to strict non-destructive stage defaults.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Adjusts `fog_density_scale` by `delta` within `[0.0, 3.0]`.
    pub fn adjust_fog_density(&mut self, delta: f32) {
        self.fog_density_scale =
            (self.fog_density_scale + delta).clamp(PHOTO_FOG_DENSITY_MIN, PHOTO_FOG_DENSITY_MAX);
    }

    /// Cycles the fog color preset forward or backward.
    pub fn cycle_fog_color_preset(&mut self, forward: bool) {
        let len = PHOTO_FOG_COLOR_PRESETS.len();
        self.fog_color_preset_index = if forward {
            (self.fog_color_preset_index + 1) % len
        } else {
            (self.fog_color_preset_index + len - 1) % len
        };
        self.fog_color_override = PHOTO_FOG_COLOR_PRESETS[self.fog_color_preset_index].1;
    }

    /// Human-readable label for the active fog color preset.
    #[inline]
    #[must_use]
    pub fn fog_color_label(&self) -> &'static str {
        PHOTO_FOG_COLOR_PRESETS
            .get(self.fog_color_preset_index)
            .map(|(name, _)| *name)
            .unwrap_or("CUSTOM")
    }

    /// Cycles `flashlight_override`: `Inherit -> Forced ON -> Forced OFF -> Inherit`.
    pub fn cycle_flashlight_override(&mut self, forward: bool) {
        self.flashlight_override = match (self.flashlight_override, forward) {
            (None, true) => Some(true),
            (Some(true), true) => Some(false),
            (Some(false), true) => None,
            (None, false) => Some(false),
            (Some(false), false) => Some(true),
            (Some(true), false) => None,
        };
    }

    /// Places/detaches the flashlight at the given world-space camera position and forward direction.
    pub fn place_detached_flashlight(&mut self, pos: Vec3, dir: Vec3) {
        self.flashlight_detached = true;
        self.flashlight_override = Some(true);
        self.flashlight_pos = pos;
        let norm = dir.normalize_or_zero();
        self.flashlight_dir = if norm.length_squared() > 1e-6 {
            norm
        } else {
            Vec3::Z
        };
    }

    /// Re-attaches the flashlight to James (clears `flashlight_detached`).
    pub fn reattach_flashlight(&mut self) {
        self.flashlight_detached = false;
    }

    /// Adjusts film grain override in percentage steps (`0..=100%`), initializing from `base_pct`
    /// if currently inheriting.
    pub fn adjust_grain_pct(&mut self, delta: i32, base_pct: u32) {
        let current = self.grain_intensity_pct.unwrap_or(base_pct) as i32;
        self.grain_intensity_pct = Some((current + delta).clamp(0, 100) as u32);
    }

    /// Returns effective normalized film grain intensity `[0.0, 1.0]`.
    #[inline]
    #[must_use]
    pub fn effective_grain_intensity(&self, base_pct: u32) -> f32 {
        (self.grain_intensity_pct.unwrap_or(base_pct).min(100) as f32) / 100.0
    }

    /// Adjusts vignette strength (`0.0..=1.0`).
    pub fn adjust_vignette(&mut self, delta: f32) {
        self.vignette_strength = (self.vignette_strength + delta).clamp(0.0, 1.0);
    }
}
