//! Retail PC (`sh2pc.exe`) 128-entry BGM dB attenuation LUT (`DAT_008a47d8`).
//!
//! Verified 1:1 against:
//! - Retail PC Binary (`sh2pc.exe` v1.0 Director's Cut):
//!   - `DAT_008a47d8` (`[i32; 128]`, tenths of a decibel `-960..=0`).
//!   - `FUN_00516430` (`SeBgmManager`, `0x0051687c..0x005168a9`): multiplies
//!     `DAT_008a47c8 * DAT_008a47cc * DAT_01f80bd4 * track.volume * -127.0` (`0x006c5d78`),
//!     truncates via `_ftol` (`FUN_0056fcc0`), negates to index `DAT_008a47d8[0..=127]`, and passes
//!     the result to `FUN_00514e40` -> `FUN_0055cc60` (`ADXT_SetOutVol`).
//!   - `0xfffffc40` (`-960` tenths of a dB = `-96.0 dB`): Criware ADXT silence sentinel
//!     (`FUN_00516430` line 4675).
//! - PS2 Debug Prototype (`SLUS_202.28`):
//!   - `SeBgmManager` (`0x00194300`, `sound/sh_sound.c`): passes `(int)(vol * 127.0)` to
//!     `shSdTrack` / `shSdCall(0x3fc, ...)`.

/// Criware ADXT silence sentinel (`-960` tenths of a dB = `-96.0 dB`, `0xfffffc40` in
/// `sh2pc.exe` `FUN_00516430` / `DAT_008a47d8[0]`).
pub const BGM_SILENCE_DB_TENTHS: i32 = -960;

/// Retail PC (`sh2pc.exe`) 128-entry BGM volume attenuation LUT (`DAT_008a47d8`),
/// storing Criware `ADXT_SetOutVol` attenuation in tenths of a decibel (`-960..=0`).
///
/// - Index `0` = `-960` (`-96.0 dB`, silence sentinel).
/// - Index `1` = `-361` (`-36.1 dB`).
/// - Indices `126..=127` = `0` (`0.0 dB`, unity gain).
pub const SH2PC_BGM_VOL_DB_TENTHS_LUT: [i32; 128] = [
    -960, -361, -326, -301, -281, -265, -252, -240, -230, -221, -213, -205, -198, -192, -186, -180,
    -175, -170, -165, -161, -156, -152, -149, -145, -141, -138, -135, -132, -128, -126, -123, -120,
    -117, -115, -112, -110, -107, -105, -103, -101, -98, -96, -94, -92, -90, -88, -87, -85, -83,
    -81, -79, -78, -76, -74, -73, -71, -70, -68, -67, -65, -64, -62, -61, -60, -58, -57, -56, -54,
    -53, -52, -51, -49, -48, -47, -46, -45, -44, -43, -41, -40, -39, -38, -37, -36, -35, -34, -33,
    -32, -31, -30, -29, -28, -27, -26, -25, -24, -24, -23, -22, -21, -20, -19, -18, -18, -17, -16,
    -15, -14, -13, -13, -12, -11, -10, -10, -9, -8, -7, -7, -6, -5, -4, -4, -3, -2, -2, -1, 0, 0,
];

/// Converts a normalized BGM linear level (`0.0..=1.0`, representing
/// `track.volume * file_master_volume * global_bgm_fade`) to the retail `sh2pc.exe`
/// `DAT_008a47d8` attenuation value in tenths of a decibel (`-960..=0`).
///
/// Matches `sh2pc.exe` `FUN_00516430` (`0x0051687c..0x005168a5`: `-(int)(level * -127.0)`
/// via `_ftol` `FUN_0056fcc0`, indexing `DAT_008a47d8[0..=127]`) and `SLUS_202.28`
/// `SeBgmManager` (`0x00194300`: `(int)(vol * 127.0)`).
#[inline]
#[must_use]
pub fn bgm_linear_to_db_tenths(level: f32) -> i32 {
    if !level.is_finite() || level <= 0.0 {
        return SH2PC_BGM_VOL_DB_TENTHS_LUT[0];
    }
    let idx = ((level.clamp(0.0, 1.0) * 127.0) as usize).min(127);
    SH2PC_BGM_VOL_DB_TENTHS_LUT[idx]
}

/// Converts a normalized BGM linear level (`0.0..=1.0`) to a linear audio amplitude (`0.0..=1.0`)
/// using the exact retail `sh2pc.exe` `DAT_008a47d8` dB attenuation curve (`10^(db_tenths / 200.0)`
/// with `-960` mapped to exact `0.0`).
#[inline]
#[must_use]
pub fn bgm_level_to_amplitude(level: f32) -> f32 {
    let db_tenths = bgm_linear_to_db_tenths(level);
    if db_tenths <= BGM_SILENCE_DB_TENTHS {
        0.0
    } else {
        10.0_f32.powf(db_tenths as f32 / 200.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lut_endpoints_and_key_samples_match_sh2pc_dat_008a47d8() {
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT.len(), 128);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[0], -960);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[1], -361);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[2], -326);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[64], -58);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[125], -1);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[126], 0);
        assert_eq!(SH2PC_BGM_VOL_DB_TENTHS_LUT[127], 0);

        assert_eq!(bgm_linear_to_db_tenths(0.0), -960);
        assert_eq!(bgm_level_to_amplitude(0.0), 0.0);
        assert_eq!(bgm_level_to_amplitude(-0.5), 0.0);
        assert_eq!(bgm_level_to_amplitude(f32::NAN), 0.0);

        assert_eq!(bgm_linear_to_db_tenths(1.0 / 127.0), -361);
        let amp_1 = bgm_level_to_amplitude(1.0 / 127.0);
        assert!((amp_1 - 10.0_f32.powf(-361.0 / 200.0)).abs() < 1e-6);

        assert_eq!(bgm_linear_to_db_tenths(126.0 / 127.0), 0);
        assert_eq!(bgm_level_to_amplitude(126.0 / 127.0), 1.0);
        assert_eq!(bgm_linear_to_db_tenths(1.0), 0);
        assert_eq!(bgm_level_to_amplitude(1.0), 1.0);
        assert_eq!(bgm_level_to_amplitude(2.0), 1.0);
    }

    #[test]
    fn lut_and_amplitude_curve_are_monotonically_non_decreasing() {
        for i in 1..128 {
            assert!(
                SH2PC_BGM_VOL_DB_TENTHS_LUT[i] >= SH2PC_BGM_VOL_DB_TENTHS_LUT[i - 1],
                "LUT regression at index {i}: {} < {}",
                SH2PC_BGM_VOL_DB_TENTHS_LUT[i],
                SH2PC_BGM_VOL_DB_TENTHS_LUT[i - 1]
            );
            let prev_amp = bgm_level_to_amplitude((i - 1) as f32 / 127.0);
            let cur_amp = bgm_level_to_amplitude(i as f32 / 127.0);
            assert!(
                cur_amp >= prev_amp,
                "Amplitude regression at index {i}: {cur_amp} < {prev_amp}"
            );
        }
    }
}
