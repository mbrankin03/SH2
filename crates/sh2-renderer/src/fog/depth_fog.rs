//! 1:1 port of `sh2gfw_Set_DepthFog` (`0x00175df0`) and `sh2gfw_Set_DepthFogFAFB` (`0x00175e70`)
//! from `GFW/sh2_set_drawenv.c` (`SLUS_202.28`).
//!
//! Computes exact perspective (`FA / z + FB`) and linear (`lin_fa * z + lin_fb`) depth-fog
//! coefficients passing through control points `(fog_near, fog_min)` and `(fog_far, fog_max)`,
//! clamped by PS2 GS / D3D8 hardware to `[0.0, 1.0]` (or `[0.0, 255.0]` for raw GS `F`).

/// Default PS2 fog near distance in mm (`2000.0` mm = 2 m, fixing the previous `2.0` meter bug).
pub const PS2_DEFAULT_FOG_NEAR_MM: f32 = 2000.0;

/// Default PS2 fog far distance in mm (`25000.0` mm = 25 m, fixing the previous `25.0` meter bug).
pub const PS2_DEFAULT_FOG_FAR_MM: f32 = 25_000.0;

/// Default normalized minimum fog blend factor (`FogMin` = `0.0`, clear near camera).
pub const PS2_DEFAULT_FOG_MIN: f32 = 0.0;

/// Default normalized maximum fog blend factor (`FogMax` = `1.0`, full fog at far plane).
pub const PS2_DEFAULT_FOG_MAX: f32 = 1.0;

/// Exact coefficients produced by `sh2gfw_Set_DepthFog` (`SLUS_202.28` `0x00175df0`).
///
/// In `SLUS_202.28` `0x00175df0`:
/// - `param_1 = fog_far`, `param_2 = fog_near`, `param_3 = fog_max`, `param_4 = fog_min`
/// - `_DAT_00e4934c` (`persp_fa`) = `(fog_far * fog_near * (fog_min - fog_max)) / (fog_far - fog_near)`
/// - `_DAT_00e49348` (`persp_fb`) = `(fog_far * fog_max - fog_near * fog_min) / (fog_far - fog_near)`
/// - `_DAT_00e49340` (`lin_fa`)   = `(fog_min - fog_max) / (fog_near - fog_far)`
/// - `_DAT_00e49344` (`lin_fb`)   = `fog_min - fog_near * lin_fa`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthFogCoeffs {
    /// Perspective hyperbolic slope `FA` (`_DAT_00e4934c`): `fog(z) = clamp(persp_fa / z + persp_fb, 0.0, 1.0)`.
    pub persp_fa: f32,
    /// Perspective hyperbolic bias `FB` (`_DAT_00e49348`).
    pub persp_fb: f32,
    /// Linear slope (`_DAT_00e49340`): `fog(z) = clamp(lin_fa * z + lin_fb, 0.0, 1.0)`.
    pub lin_fa: f32,
    /// Linear intercept (`_DAT_00e49344`).
    pub lin_fb: f32,
    /// Lower fog bound (`sh2gfw_Set_FogMin` `0x00175de0`).
    pub fog_min: f32,
    /// Upper fog bound (`sh2gfw_Set_FogMax` `0x00175dd0`).
    pub fog_max: f32,
}

impl DepthFogCoeffs {
    /// Exact port of `sh2gfw_Set_DepthFog(fog_far, fog_near, fog_max, fog_min)` (`0x00175df0`).
    #[must_use]
    pub fn from_ps2_params(fog_far: f32, fog_near: f32, fog_max: f32, fog_min: f32) -> Self {
        let span = fog_far - fog_near;
        if span.abs() < 1e-4 {
            return Self {
                persp_fa: 0.0,
                persp_fb: fog_min,
                lin_fa: 0.0,
                lin_fb: fog_min,
                fog_min,
                fog_max,
            };
        }
        let persp_fa = (fog_far * fog_near * (fog_min - fog_max)) / span;
        let persp_fb = (fog_far * fog_max - fog_near * fog_min) / span;
        let lin_fa = (fog_min - fog_max) / (fog_near - fog_far);
        let lin_fb = fog_min - fog_near * lin_fa;
        Self {
            persp_fa,
            persp_fb,
            lin_fa,
            lin_fb,
            fog_min,
            fog_max,
        }
    }

    /// Evaluates the exact PS2/PC hyperbolic depth-fog equation `clamp(FA / z + FB, 0.0, hw_max)`.
    ///
    /// Per `SLUS_202.28` `sh2gfw_Set_DepthFog` (`0x00175df0`, `GFW/sh2_set_drawenv.c:254-264`) and
    /// `sh2pc.exe` `FUN_00458b80` (`0x00458b80`, `sh2pc_00450000.c:5916-5930`), `fog_min` and
    /// `fog_max` are the two control points at `fog_near` and `fog_far` used to solve `FA / z + FB`,
    /// which PS2 GS (`[0.0, 255.0]`) and D3D8 `oFog.x` (`[0.0, 1.0]`) hardware clamp to the full
    /// hardware range rather than `[fog_min, fog_max]` (`SH2-194`).
    #[must_use]
    #[inline]
    pub fn eval_hyperbolic(&self, z_mm: f32) -> f32 {
        let hw_max = if self.fog_min > 1.0 || self.fog_max > 1.0 {
            255.0
        } else {
            1.0
        };
        if z_mm <= 1e-4 {
            return if self.persp_fa < 0.0 {
                0.0
            } else if self.persp_fa > 0.0 {
                hw_max
            } else {
                self.persp_fb.clamp(0.0, hw_max)
            };
        }
        (self.persp_fa / z_mm + self.persp_fb).clamp(0.0, hw_max)
    }

    /// Evaluates the exact PS2 linear depth-fog equation `clamp(lin_fa * z + lin_fb, 0.0, hw_max)`.
    #[must_use]
    #[inline]
    pub fn eval_linear(&self, z_mm: f32) -> f32 {
        let hw_max = if self.fog_min > 1.0 || self.fog_max > 1.0 {
            255.0
        } else {
            1.0
        };
        (self.lin_fa * z_mm + self.lin_fb).clamp(0.0, hw_max)
    }

    /// Returns the view-space distance in PS2 mm where the normalized hyperbolic curve
    /// `FA / z + FB` reaches `0.0` (clear near-field cutoff), or `None` if it does not cross `0.0`
    /// at a finite positive distance.
    ///
    /// For daytime outdoor defaults (`3000..5500 mm`, `20/255..235/255`), returns `2878.30 mm`.
    #[must_use]
    #[inline]
    pub fn hyperbolic_zero_distance_mm(&self) -> Option<f32> {
        if self.persp_fa < -1e-4 && self.persp_fb > 1e-4 {
            Some(-self.persp_fa / self.persp_fb)
        } else {
            None
        }
    }

    /// Returns the view-space distance in PS2 mm where the normalized hyperbolic curve
    /// `FA / z + FB` saturates to `1.0` (100% fog), or `None` if `FB <= 1.0`.
    ///
    /// For daytime outdoor defaults (`3000..5500 mm`, `20/255..235/255` from `SLUS_202.28`
    /// `SetupDrawEnvData` `0x00251370:347-350`), returns `5962.18 mm` (strictly inside the
    /// `7500.0 mm` vanilla far-clip plane at `0x00251370:414`).
    #[must_use]
    #[inline]
    pub fn hyperbolic_saturation_distance_mm(&self) -> Option<f32> {
        if self.persp_fa < -1e-4 && self.persp_fb > 1.0 + 1e-4 {
            Some(self.persp_fa / (1.0 - self.persp_fb))
        } else {
            None
        }
    }

    /// Packs `[persp_fa, persp_fb, fog_min, fog_max]` for GPU uniform upload.
    #[must_use]
    #[inline]
    pub fn to_gpu_vec4(&self) -> [f32; 4] {
        [self.persp_fa, self.persp_fb, self.fog_min, self.fog_max]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sh2gfw_set_depth_fog_exact_boundaries() {
        // Test normalized 0..1 fog_factor convention (fog_min = 0.0, fog_max = 1.0)
        let c = DepthFogCoeffs::from_ps2_params(25_000.0, 2000.0, 1.0, 0.0);
        assert!((c.eval_hyperbolic(2000.0) - 0.0).abs() < 1e-5);
        assert!((c.eval_hyperbolic(25_000.0) - 1.0).abs() < 1e-5);
        assert!((c.eval_linear(2000.0) - 0.0).abs() < 1e-5);
        assert!((c.eval_linear(25_000.0) - 1.0).abs() < 1e-5);
        // Hyperbolic fog rises faster than linear at intermediate depth (e.g. z = 5000 mm)
        let hyp_mid = c.eval_hyperbolic(5000.0);
        let lin_mid = c.eval_linear(5000.0);
        assert!(hyp_mid > lin_mid && hyp_mid < 1.0);

        // Test PS2 GS inverted F convention (fog_min = 255.0 at near, fog_max = 0.0 at far)
        let gs = DepthFogCoeffs::from_ps2_params(25_000.0, 2000.0, 0.0, 255.0);
        assert!((gs.eval_hyperbolic(2000.0) - 255.0).abs() < 1e-3);
        assert!((gs.eval_hyperbolic(25_000.0) - 0.0).abs() < 1e-3);
    }

    #[test]
    fn test_sh2_194_daytime_outdoor_clamps_to_hardware_zero_one() {
        // Exact `SLUS_202.28` `SetupDrawEnvData` (`0x00251370:347-350`) / `sh2pc.exe`
        // `FUN_00458b80` (`0x00458b80`): `fog_near = 3000.0`, `fog_far = 5500.0`,
        // `fog_min = 20/255`, `fog_max = 235/255`.
        let fog_min = 20.0 / 255.0;
        let fog_max = 235.0 / 255.0;
        let c = DepthFogCoeffs::from_ps2_params(5500.0, 3000.0, fog_max, fog_min);

        // Control points at `fog_near` and `fog_far` match `20/255` and `235/255` verbatim.
        assert!((c.eval_hyperbolic(3000.0) - fog_min).abs() < 1e-5);
        assert!((c.eval_hyperbolic(5500.0) - fog_max).abs() < 1e-5);

        // Exact zero crossing (`2878.30 mm`) and full-fog saturation (`5962.18 mm`).
        let z_zero = c.hyperbolic_zero_distance_mm().expect("z_zero");
        let z_sat = c.hyperbolic_saturation_distance_mm().expect("z_sat");
        assert!((z_zero - 2878.296).abs() < 0.05, "z_zero={z_zero}");
        assert!((z_sat - 5962.185).abs() < 0.05, "z_sat={z_sat}");

        // Hardware `[0.0, 1.0]` clamp: near camera clamps to `0.0` (NOT `20/255`);
        // beyond `z_sat` (including `6051 mm`, `7500 mm` vanilla far-clip, `11000 mm` SH2:EE)
        // clamps to `1.0` (NOT `235/255`), eliminating the 7.8% terrain silhouette step.
        assert_eq!(c.eval_hyperbolic(0.0), 0.0);
        assert_eq!(c.eval_hyperbolic(1000.0), 0.0);
        assert_eq!(c.eval_hyperbolic(2878.0), 0.0);
        assert!((c.eval_hyperbolic(5962.2) - 1.0).abs() < 1e-5);
        assert_eq!(c.eval_hyperbolic(6051.0), 1.0);
        assert_eq!(c.eval_hyperbolic(7500.0), 1.0);
        assert_eq!(c.eval_hyperbolic(11_000.0), 1.0);
        assert_eq!(c.eval_hyperbolic(40_000.0), 1.0);

        // Strictly inside vanilla PS2 far-clip (`7500.0 mm`, `SetupDrawEnvData` `0x00251370:414`).
        assert!(z_sat < 7500.0);

        // Raw PS2 GS `[0.0, 255.0]` F-register convention reaches `255.0` near and `0.0` at `z_sat`.
        let gs = DepthFogCoeffs::from_ps2_params(5500.0, 3000.0, 20.0, 235.0);
        assert!((gs.eval_hyperbolic(3000.0) - 235.0).abs() < 1e-3);
        assert!((gs.eval_hyperbolic(5500.0) - 20.0).abs() < 1e-3);
        assert_eq!(gs.eval_hyperbolic(1000.0), 255.0);
        assert_eq!(gs.eval_hyperbolic(6051.0), 0.0);
        assert_eq!(gs.eval_hyperbolic(7500.0), 0.0);
    }
}
