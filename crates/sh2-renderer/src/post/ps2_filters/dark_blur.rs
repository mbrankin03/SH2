//! PS2 `sh2gfw_Filter_Dark_Blur` (`SLUS_202.28` `0x00177680`) and retail stage `Swap_GlowSoft`
//! presets (`sh2pc.exe` `0x00578f80` Hotel Room 312 `rr91`) (`SH2-398`).

use super::{ps2_filter_blur_alpha_for_dt, SwapGlowSoftParams};

/// Retail `sh2pc.exe` (`0x00578f80` / `0x00579011..0x0057901d`) Hotel Room 312 (`rr91`,
/// `room_id = 0x0c005b`) `sh2gfw_Swap_GlowSoft` (`SLUS_202.28` `0x00178d60`) parameters:
/// - `grid_n = 3` (`[esi + 0x10] = 0x03`)
/// - `blend_alpha = 0x19` (`25`, `[esi + 0x11] = 0x19` -> `25 / 128.0 = 0.1953125`)
/// - `aref = 0xd8` (`216`, `[esi + 0x12] = 0xd8` -> `216 / 255.0 = 0.8470588`)
/// - `step_param = 0x0c` (`12`, `[esi + 0x14] = 0x0c` -> `12 * 0.25 = 3.0` PS2 px)
pub const RR91_GLOW_SOFT_PARAMS: SwapGlowSoftParams = SwapGlowSoftParams {
    grid_n: 3,
    blend_alpha: 0x19,
    aref: 0xd8,
    step_param: 0x0c,
};

/// Parameters for PS2 `sh2gfw_Filter_Dark_Blur` (`SLUS_202.28` `GFW/sh2gfw_2d_filters.c`
/// `0x00177680`, dispatched by `Make_Filter_Packet` `case 4` at `0x0017b280:2171-2176`).
///
/// Blends the previous displayed framebuffer (`sh2gfw_GetNowDispFBP`) over the current frame
/// with GS `ALPHA_1 = (blend_alpha << 32) | 0x64` (`A=Cs, B=Cd, C=FIX, D=Cd`, i.e.
/// `mix(curr, prev, blend_alpha / 128.0)`), restricted by GS `TEST_1 = (aref << 4) | 0x38007`
/// (`ATE = 1`, `ATST = 3 LEQUAL`, `ZTE = 1`, `ZTST = 1 ALWAYS`) so only dark/shadow pixels
/// (`metric <= aref / 255.0`) retain motion trails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterDarkBlurParams {
    /// Temporal blend FIX weight (`0..=0x80`, encoded as `(blend_alpha << 32) | 0x64` at `0x00177680:345`).
    pub blend_alpha: u8,
    /// Upper luminance/alpha cutoff `AREF` (`TEST_1 = (aref << 4) | 0x38007` at `0x00177680:334`).
    pub aref: u8,
}

impl FilterDarkBlurParams {
    /// Returns the exact PS2 GS `ALPHA_1` register (`(blend_alpha << 32) | 0x64`, `0x00177680:345`).
    #[must_use]
    pub const fn gs_alpha_1(self) -> u64 {
        ((self.blend_alpha as u64) << 32) | 0x64
    }

    /// Returns the exact PS2 GS `TEST_1` register (`(aref << 4) | 0x38007`, `0x00177680:334`).
    #[must_use]
    pub const fn gs_test_1(self) -> u64 {
        ((self.aref as u64) << 4) | 0x38007
    }

    /// Normalized `[0.0, 1.0]` `ATST = 3 (LEQUAL)` darkness threshold (`aref / 255.0`).
    #[must_use]
    pub fn threshold(self) -> f32 {
        f32::from(self.aref) / 255.0
    }

    /// Framerate-independent temporal blend weight for `dt_sec` (`0x00177680` at 30 Hz = `blend_alpha / 128.0`).
    #[must_use]
    pub fn blend_weight_for_dt(self, dt_sec: f32) -> f32 {
        ps2_filter_blur_alpha_for_dt(self.blend_alpha, dt_sec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_dark_blur_gs_registers_match_slus_00177680() {
        let params = FilterDarkBlurParams {
            blend_alpha: 0x60,
            aref: 0x7f,
        };
        assert_eq!(params.gs_alpha_1(), 0x0000_0060_0000_0064);
        assert_eq!(params.gs_test_1(), (0x7f << 4) | 0x38007);
        assert!((params.threshold() - (127.0 / 255.0)).abs() < 1e-6);
        assert!((params.blend_weight_for_dt(1.0 / 30.0) - 0.75).abs() < 1e-5);
    }

    #[test]
    fn rr91_glow_soft_preset_matches_sh2pc_00578f80() {
        assert_eq!(RR91_GLOW_SOFT_PARAMS.grid_n, 3);
        assert_eq!(RR91_GLOW_SOFT_PARAMS.blend_alpha, 0x19);
        assert_eq!(RR91_GLOW_SOFT_PARAMS.aref, 0xd8);
        assert_eq!(RR91_GLOW_SOFT_PARAMS.step_param, 0x0c);
        assert_eq!(RR91_GLOW_SOFT_PARAMS.gs_alpha_1(), ((0x19u64) << 32) | 0x68);
        assert_eq!(
            RR91_GLOW_SOFT_PARAMS.gs_test_1(),
            ((0xd8u64) << 4) | 0x3800b
        );
    }
}
