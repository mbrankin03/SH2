//! E3 2001 Rosetta Stone (`SLPM_123.45` `GFW/gfw_test/sh2gfw_cameractl.c`) live parameter tuners.
//!
//! Provides authentic, non-destructive Dev Mode parameter tuners ported from Team Silent's
//! `SLPM_123.45` debug controller (`kari_handle_ctl2` `0x0017b1e0`):
//! - [`RosettaFogTuner`] — `dbg_fogparm_ctl` (`0x0017cc20`): fog near/far/density bounds.
//! - [`RosettaAmbiFogTuner`] — `dbg_ambifog_ctl` (`0x0017c4f0`): fog color, clear color, fog enable, ambient scale.
//! - [`RosettaSpotLightTuner`] — `dbg_spotL_ctl` (`0x0017be80`): flashlight cone angle, falloff, range, RGB color.
//! - [`RosettaGammaTuner`] — `dbg_gamma_ctl` (`0x0017da60`): gamma mode (`0`/`3`) and RGB/curve bytes (`1..=255`).
//! - [`RosettaNoiseTuner`] — `dbg_noise_set` (`0x0017d910`): film grain enable, intensity, and X/Y scale bytes.
//!
//! When [`RosettaTunerState::active`] is `false` (default), zero overrides are applied so strict
//! 1:1 Vanilla PS2 presentation is 100% untouched.

pub mod command;
pub mod constants;

#[cfg(test)]
mod tests;

pub use command::{parse_rosetta_command, RosettaCommand};
pub use constants::*;

/// `dbg_fogparm_ctl` (`SLPM_123.45` `0x0017cc20`, `sh2gfw_cameractl.c:636-680`): live fog
/// distance and PS2 GS density clamp overrides.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RosettaFogTuner {
    /// Override fog near distance in PS2 world mm (`DAT_002a2424`, `>= 10.01`, `<= far - 5.0`).
    pub fog_near_mm: Option<f32>,
    /// Override fog far distance in PS2 world mm (`DAT_002a2420`, `> near + 5.0`, `<= 20000.0`).
    pub fog_far_mm: Option<f32>,
    /// Override PS2 GS fog min clamp (`DAT_002a2428`, `0.3..max - 0.1`).
    pub fog_min_clamp: Option<f32>,
    /// Override PS2 GS fog max clamp (`DAT_002a242c`, `min + 0.1..=255.0`).
    pub fog_max_clamp: Option<f32>,
}

impl RosettaFogTuner {
    /// Steps `fog_near_mm` by `steps * 5.0` mm (`dbg_fogparm_ctl` `0x0017cc20:660-669`).
    pub fn step_near(&mut self, steps: i32, base_near: f32, base_far: f32) {
        let far = self.fog_far_mm.unwrap_or(base_far);
        let cur = self.fog_near_mm.unwrap_or(base_near);
        let max_near = (far - ROSETTA_FOG_DIST_STEP_MM).max(ROSETTA_FOG_NEAR_MIN_MM);
        self.fog_near_mm = Some(
            (cur + (steps as f32) * ROSETTA_FOG_DIST_STEP_MM)
                .clamp(ROSETTA_FOG_NEAR_MIN_MM, max_near),
        );
    }

    /// Steps `fog_far_mm` by `steps * 5.0` mm (`dbg_fogparm_ctl` `0x0017cc20:670-677`).
    pub fn step_far(&mut self, steps: i32, base_near: f32, base_far: f32) {
        let near = self.fog_near_mm.unwrap_or(base_near);
        let cur = self.fog_far_mm.unwrap_or(base_far);
        let min_far = (near + ROSETTA_FOG_DIST_STEP_MM).min(ROSETTA_FOG_FAR_MAX_MM);
        self.fog_far_mm = Some(
            (cur + (steps as f32) * ROSETTA_FOG_DIST_STEP_MM)
                .clamp(min_far, ROSETTA_FOG_FAR_MAX_MM),
        );
    }

    /// Steps `fog_min_clamp` by `steps * 0.1` (`dbg_fogparm_ctl` `0x0017cc20:650-659`).
    pub fn step_min_clamp(&mut self, steps: i32) {
        let max_c = self.fog_max_clamp.unwrap_or(ROSETTA_FOG_CLAMP_MAX);
        let cur = self.fog_min_clamp.unwrap_or(ROSETTA_FOG_CLAMP_MIN);
        let upper = (max_c - ROSETTA_FOG_CLAMP_STEP).max(ROSETTA_FOG_CLAMP_MIN);
        self.fog_min_clamp = Some(
            (cur + (steps as f32) * ROSETTA_FOG_CLAMP_STEP).clamp(ROSETTA_FOG_CLAMP_MIN, upper),
        );
    }

    /// Steps `fog_max_clamp` by `steps * 0.1` (`dbg_fogparm_ctl` `0x0017cc20:640-649`).
    pub fn step_max_clamp(&mut self, steps: i32) {
        let min_c = self.fog_min_clamp.unwrap_or(ROSETTA_FOG_CLAMP_MIN);
        let cur = self.fog_max_clamp.unwrap_or(ROSETTA_FOG_CLAMP_MAX);
        let lower = (min_c + ROSETTA_FOG_CLAMP_STEP).min(ROSETTA_FOG_CLAMP_MAX);
        self.fog_max_clamp = Some(
            (cur + (steps as f32) * ROSETTA_FOG_CLAMP_STEP).clamp(lower, ROSETTA_FOG_CLAMP_MAX),
        );
    }

    /// Normalized density multiplier derived from `(fog_max_clamp - fog_min_clamp) / 254.7`
    /// when either clamp is overridden (`None` = inherit stage density).
    #[must_use]
    pub fn density_scale_override(&self) -> Option<f32> {
        if self.fog_min_clamp.is_none() && self.fog_max_clamp.is_none() {
            return None;
        }
        let min_c = self.fog_min_clamp.unwrap_or(ROSETTA_FOG_CLAMP_MIN);
        let max_c = self.fog_max_clamp.unwrap_or(ROSETTA_FOG_CLAMP_MAX);
        Some(((max_c - min_c) / (ROSETTA_FOG_CLAMP_MAX - ROSETTA_FOG_CLAMP_MIN)).clamp(0.0, 2.0))
    }
}

/// `dbg_ambifog_ctl` (`SLPM_123.45` `0x0017c4f0`, `sh2gfw_cameractl.c:530-631`): live fog enable,
/// fog/clear RGB color bytes, clear alpha coupling, and ambient RGB scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RosettaAmbiFogTuner {
    /// Fog enable flag (`kari_sh2setGS_changeFGE`, `sh2gfw_cameractl.c:606-617`, `None` = inherit).
    pub fog_enable: Option<bool>,
    /// Fog color RGB bytes (`DAT_002a2410..412`, `kari_sh2setGS_fogcolor`, `0..=255`).
    pub fog_color_rgb: Option<[u8; 3]>,
    /// Clear color RGB bytes (`DAT_002a2430..432`, `kari_sh2setGS_clearcolor`, `0..=255`).
    pub clear_color_rgb: Option<[u8; 3]>,
    /// Clear alpha coupling parameter (`DAT_002a225c`, `-1.0..=254.0`, step `1.0`).
    pub clear_alpha_param: f32,
    /// Ambient RGB scale (`DAT_002a2250..258`, `0.0..=3.5`, step `0.025`, `None` = inherit).
    pub ambient_scale: Option<f32>,
}

impl Default for RosettaAmbiFogTuner {
    fn default() -> Self {
        Self {
            fog_enable: None,
            fog_color_rgb: None,
            clear_color_rgb: None,
            clear_alpha_param: 0.0,
            ambient_scale: None,
        }
    }
}

impl RosettaAmbiFogTuner {
    /// Steps `ambient_scale` by `steps * 0.025` within `[0.0, 3.5]` (`dbg_ambifog_ctl:618-629`).
    pub fn step_ambient_scale(&mut self, steps: i32, base_ambient: f32) {
        let cur = self.ambient_scale.unwrap_or(base_ambient);
        self.ambient_scale = Some(
            (cur + (steps as f32) * ROSETTA_AMBIENT_SCALE_STEP)
                .clamp(ROSETTA_AMBIENT_SCALE_MIN, ROSETTA_AMBIENT_SCALE_MAX),
        );
    }

    /// Steps `clear_alpha_param` by `steps * 1.0` within `[-1.0, 254.0]` (`dbg_ambifog_ctl:570-581`).
    pub fn step_clear_alpha(&mut self, steps: i32) {
        self.clear_alpha_param = (self.clear_alpha_param
            + (steps as f32) * ROSETTA_CLEAR_ALPHA_STEP)
            .clamp(ROSETTA_CLEAR_ALPHA_MIN, ROSETTA_CLEAR_ALPHA_MAX);
    }

    /// Converts `fog_color_rgb` to normalized `[f32; 3]` (`0.0..=1.0`) when overridden.
    #[must_use]
    pub fn fog_color_norm(&self) -> Option<[f32; 3]> {
        self.fog_color_rgb.map(|[r, g, b]| {
            [
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
            ]
        })
    }
}

/// `dbg_spotL_ctl` (`SLPM_123.45` `0x0017be80`, `sh2gfw_cameractl.c:388-525`): live flashlight
/// spotlight cone angle, near/far falloff, range, RGB color, rotation, and position offset.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RosettaSpotLightTuner {
    /// Spotlight RGB color (`pfVar1[0..3]`, step `0.1`).
    pub color_rgb: Option<[f32; 3]>,
    /// Spotlight range in PS2 world mm (`pfVar1[3]`, `6.0..=7995.0`, step `5.0`).
    pub range_mm: Option<f32>,
    /// Spotlight near attenuation in PS2 world mm (`pfVar1[0xc]`, `>= 50.0`, step `50.0`).
    pub spot_near_mm: Option<f32>,
    /// Spotlight far attenuation in PS2 world mm (`pfVar1[0xe]`, `> near + 50.0`, step `50.0`).
    pub spot_far_mm: Option<f32>,
    /// Spotlight outer cone half-angle in radians (`pfVar1[0xf]`, `0.013089959..=1.557705`).
    pub outer_cone_rad: Option<f32>,
    /// Spotlight pitch/yaw angular offset in radians (`pfVar1[4..6]`, `±3.14159`, step `0.026179917`).
    pub pitch_yaw_rad: [f32; 2],
    /// Spotlight world position offset in PS2 mm (`DAT_002a2280/84/88`, step `50.0`).
    pub pos_offset_mm: [f32; 3],
}

impl RosettaSpotLightTuner {
    /// Steps `outer_cone_rad` by `steps * 0.013089959` (`0.75°`) within `[0.013089959, 1.557705]`
    /// (`dbg_spotL_ctl` `0x0017be80:414-422, 514-518`).
    pub fn step_outer_cone(&mut self, steps: i32, base_cone_rad: f32) {
        let cur = self.outer_cone_rad.unwrap_or(base_cone_rad);
        self.outer_cone_rad = Some(
            (cur + (steps as f32) * ROSETTA_SPOT_CONE_STEP_RAD)
                .clamp(ROSETTA_SPOT_CONE_MIN_RAD, ROSETTA_SPOT_CONE_MAX_RAD),
        );
    }

    /// Evaluates `pfVar1[0xd] = cosf(pfVar1[0xf])` (`dbg_spotL_ctl` `0x0017be80:419, 516`).
    #[must_use]
    pub fn outer_cos(&self) -> Option<f32> {
        self.outer_cone_rad.map(f32::cos)
    }

    /// Steps `range_mm` by `steps * 5.0` within `[6.0, 7995.0]` (`dbg_spotL_ctl:434-447`).
    pub fn step_range(&mut self, steps: i32, base_range_mm: f32) {
        let cur = self.range_mm.unwrap_or(base_range_mm);
        self.range_mm = Some(
            (cur + (steps as f32) * ROSETTA_SPOT_RANGE_STEP_MM)
                .clamp(ROSETTA_SPOT_RANGE_MIN_MM, ROSETTA_SPOT_RANGE_MAX_MM),
        );
    }

    /// Steps `spot_near_mm` by `steps * 50.0` (`dbg_spotL_ctl:406-410, 520-522`).
    pub fn step_near(&mut self, steps: i32, base_near: f32, base_far: f32) {
        let far = self.spot_far_mm.unwrap_or(base_far);
        let cur = self.spot_near_mm.unwrap_or(base_near);
        let upper = (far + ROSETTA_SPOT_DIST_STEP_MM).max(ROSETTA_SPOT_NEAR_MIN_MM);
        self.spot_near_mm = Some(
            (cur + (steps as f32) * ROSETTA_SPOT_DIST_STEP_MM)
                .clamp(ROSETTA_SPOT_NEAR_MIN_MM, upper),
        );
    }

    /// Steps `spot_far_mm` by `steps * 50.0` (`dbg_spotL_ctl:423-433`).
    pub fn step_far(&mut self, steps: i32, base_near: f32, base_far: f32) {
        let near = self.spot_near_mm.unwrap_or(base_near);
        let cur = self.spot_far_mm.unwrap_or(base_far);
        let lower = near + ROSETTA_SPOT_DIST_STEP_MM;
        self.spot_far_mm = Some((cur + (steps as f32) * ROSETTA_SPOT_DIST_STEP_MM).max(lower));
    }

    /// Steps uniform RGB spotlight color by `steps * 0.1` (`dbg_spotL_ctl:448-459`).
    pub fn step_color_uniform(&mut self, steps: i32, base_rgb: [f32; 3]) {
        let cur = self.color_rgb.unwrap_or(base_rgb);
        let delta = (steps as f32) * ROSETTA_SPOT_COLOR_STEP;
        self.color_rgb = Some([
            (cur[0] + delta).max(0.0),
            (cur[1] + delta).max(0.0),
            (cur[2] + delta).max(0.0),
        ]);
    }
}

/// `dbg_gamma_ctl` (`SLPM_123.45` `0x0017da60`, `sh2gfw_cameractl.c:923-997`): live gamma mode
/// and RGB/curve byte controls (`1..=255`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RosettaGammaTuner {
    /// `DAT_002a24b4`: `0` = off, `3` = active (`sh2gfw_cameractl.c:927-932`).
    pub mode: u8,
    /// `DAT_002a24b0..b2`: R, G, B gamma bytes (`1..=255`, neutral `128 = 0x80`).
    pub rgb: [u8; 3],
    /// `DAT_002a24b3`: gamma alpha/curve byte (`1..=255`).
    pub curve_alpha: u8,
}

impl Default for RosettaGammaTuner {
    fn default() -> Self {
        Self {
            mode: 0,
            rgb: [ROSETTA_GAMMA_NEUTRAL_BYTE; 3],
            curve_alpha: ROSETTA_GAMMA_NEUTRAL_BYTE,
        }
    }
}

impl RosettaGammaTuner {
    /// Toggles `mode` between `0` (off) and `3` (active) (`dbg_gamma_ctl:926-933`).
    pub fn toggle_mode(&mut self) {
        self.mode = if self.mode == 0 {
            ROSETTA_GAMMA_MODE_ACTIVE
        } else {
            0
        };
    }

    /// Steps all three RGB gamma bytes together within `1..=255` (`dbg_gamma_ctl:974-995`).
    pub fn step_rgb_uniform(&mut self, delta: i32) {
        for ch in &mut self.rgb {
            let next = (i32::from(*ch) + delta).clamp(
                i32::from(ROSETTA_GAMMA_BYTE_MIN),
                i32::from(ROSETTA_GAMMA_BYTE_MAX),
            ) as u8;
            *ch = next;
        }
    }

    /// Returns the exposure multiplier (`avg_rgb / 128.0`) when `mode == 3`, else `None`.
    #[must_use]
    pub fn effective_exposure_scale(&self) -> Option<f32> {
        if self.mode != ROSETTA_GAMMA_MODE_ACTIVE {
            return None;
        }
        let avg = (f32::from(self.rgb[0]) + f32::from(self.rgb[1]) + f32::from(self.rgb[2])) / 3.0;
        Some(avg / f32::from(ROSETTA_GAMMA_NEUTRAL_BYTE))
    }
}

/// `dbg_noise_set` (`SLPM_123.45` `0x0017d910`, `sh2gfw_cameractl.c:890-918`): live film grain
/// enable, intensity byte, and X/Y scale bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RosettaNoiseTuner {
    /// `DAT_002a24a4`: `Some(true)` = `1`, `Some(false)` = `0`, `None` = inherit.
    pub enabled: Option<bool>,
    /// `DAT_002a24a5`: noise intensity byte (`0..=255`, `None` = inherit).
    pub intensity_u8: Option<u8>,
    /// `DAT_002a24a2`: noise X frequency/scale byte (`0..=255`).
    pub scale_x_u8: u8,
    /// `DAT_002a24a3`: noise Y frequency/scale byte (`0..=255`).
    pub scale_y_u8: u8,
}

impl RosettaNoiseTuner {
    /// Evaluates effective normalized film grain intensity (`0.0..=1.0`) when overridden.
    #[must_use]
    pub fn effective_grain_intensity(&self, base_grain: f32) -> f32 {
        if self.enabled == Some(false) {
            return 0.0;
        }
        if let Some(u) = self.intensity_u8 {
            return f32::from(u) / 255.0;
        }
        base_grain
    }
}

/// Live Dev Mode slider descriptor for interactive Rosetta tuner UI/HUDs.
#[derive(Debug, Clone, PartialEq)]
pub struct RosettaSliderEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub value_text: String,
}

/// Master non-destructive state for all E3 2001 (`SLPM_123.45`) Rosetta Stone live tuners.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RosettaTunerState {
    /// Master enable gate (`false` by default -> strict 1:1 Vanilla PS2 untouched).
    pub active: bool,
    /// `dbg_fogparm_ctl` (`0x0017cc20`).
    pub fog: RosettaFogTuner,
    /// `dbg_ambifog_ctl` (`0x0017c4f0`).
    pub ambifog: RosettaAmbiFogTuner,
    /// `dbg_spotL_ctl` (`0x0017be80`).
    pub spot_light: RosettaSpotLightTuner,
    /// `dbg_gamma_ctl` (`0x0017da60`).
    pub gamma: RosettaGammaTuner,
    /// `dbg_noise_set` (`0x0017d910`).
    pub noise: RosettaNoiseTuner,
}

impl RosettaTunerState {
    /// Returns `true` only when both Dev Mode (`dev_console.enabled`) and [`Self::active`] are
    /// enabled, guaranteeing strict 1:1 Vanilla PS2 baseline protection whenever Dev Mode is off.
    #[inline]
    #[must_use]
    pub const fn is_effective(&self, dev_mode_enabled: bool) -> bool {
        dev_mode_enabled && self.active
    }

    /// Resets all 5 Rosetta tuners back to neutral defaults and deactivates overrides.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Returns a compact status summary string for Dev Console output.
    #[must_use]
    pub fn status_summary(&self) -> String {
        format!(
            "Rosetta [{}] | fog(near={:?}, far={:?}) ambifog(en={:?}, rgb={:?}, amb={:?}) spot(cone={:?}, range={:?}, rgb={:?}) gamma(mode={}, rgb={:?}) noise(en={:?}, int={:?})",
            if self.active { "ON" } else { "OFF" },
            self.fog.fog_near_mm,
            self.fog.fog_far_mm,
            self.ambifog.fog_enable,
            self.ambifog.fog_color_rgb,
            self.ambifog.ambient_scale,
            self.spot_light.outer_cone_rad,
            self.spot_light.range_mm,
            self.spot_light.color_rgb,
            self.gamma.mode,
            self.gamma.rgb,
            self.noise.enabled,
            self.noise.intensity_u8,
        )
    }

    /// Returns live Dev Mode slider descriptors for all 5 Rosetta Stone tuner groups.
    #[must_use]
    pub fn slider_entries(&self) -> Vec<RosettaSliderEntry> {
        vec![
            RosettaSliderEntry {
                id: "fog_near",
                label: "Fog Near (mm)",
                value_text: self
                    .fog
                    .fog_near_mm
                    .map_or_else(|| "STAGE".into(), |v| format!("{v:.1}")),
            },
            RosettaSliderEntry {
                id: "fog_far",
                label: "Fog Far (mm)",
                value_text: self
                    .fog
                    .fog_far_mm
                    .map_or_else(|| "STAGE".into(), |v| format!("{v:.1}")),
            },
            RosettaSliderEntry {
                id: "ambient_scale",
                label: "Ambient Scale",
                value_text: self
                    .ambifog
                    .ambient_scale
                    .map_or_else(|| "STAGE".into(), |v| format!("{v:.3}")),
            },
            RosettaSliderEntry {
                id: "spot_cone",
                label: "Spot Cone (deg)",
                value_text: self
                    .spot_light
                    .outer_cone_rad
                    .map_or_else(|| "STAGE".into(), |v| format!("{:.2}", v.to_degrees())),
            },
            RosettaSliderEntry {
                id: "gamma_rgb",
                label: "Gamma RGB (u8)",
                value_text: format!(
                    "m={} [{},{},{}]",
                    self.gamma.mode, self.gamma.rgb[0], self.gamma.rgb[1], self.gamma.rgb[2]
                ),
            },
            RosettaSliderEntry {
                id: "noise_int",
                label: "Noise Grain (u8)",
                value_text: self
                    .noise
                    .intensity_u8
                    .map_or_else(|| "STAGE".into(), |v| format!("{v}")),
            },
        ]
    }
}
