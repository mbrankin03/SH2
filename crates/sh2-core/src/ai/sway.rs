//! Exact ANSI-LCG `shSway1f` random sway generator (`SLUS_202.28` `0x0016f080` /
//! `0x0016f0a0`, `SH2_common/sh_vu0.c:690-721`; `sh2pc.exe` `FUN_00448770` `0x00448770`).

/// ANSI-LCG multiplier (`1_103_515_245 = 0x41c64e6d`).
///
/// Note on `sh2pc.exe` `0x00448787..0x00448794`: MSVC compiled `x * 0x41c64e6d + 0x3039` as
/// `0x3039 - x * 0x3e39b193` masked with `& 0x7fffffff`, which is algebraically identical mod
/// `2^31` because `(-0x3e39b193) mod 2^31 == 0x41c64e6d`.
const ANSI_LCG_MULT: u32 = 0x41c6_4e6d;

/// ANSI-LCG increment (`12_345 = 0x3039`).
const ANSI_LCG_INC: u32 = 0x3039;

/// Exact reciprocal `2^-31` (`sh2pc.exe` `0x0063d038` = `4.656613e-10`).
const INV_TWO_POW_31: f32 = 4.656_613e-10;

/// Advances the 31-bit ANSI-LCG PRNG state (`rand_seed = (rand_seed * 0x41c64e6d + 0x3039) & 0x7fffffff`).
#[inline]
pub fn sh_rand_step(rng_state: &mut u32) -> u32 {
    *rng_state = rng_state
        .wrapping_mul(ANSI_LCG_MULT)
        .wrapping_add(ANSI_LCG_INC)
        & 0x7fff_ffff;
    *rng_state
}

/// Evaluates `shSway1f(max_val, curve)` (`SLUS_202.28` `0x0016f080` / `sh2pc.exe` `0x00448770`):
/// - When `max_val < 0.0`, draws one LCG step and flips sign if bit `0x1000` is set
///   (`sh2pc.exe` `0x00448781..0x004487a0`; note `SLUS` `0x0016f0a0` checked `<= 0.0`,
///   `sh2pc` checks `< 0.0`).
/// - Draws a second LCG step `u = next_seed * 2^-31` in `[0.0, 1.0)`.
/// - Returns `(((curve + 1.0) * curve) / (u + curve) - curve) * amp` in `[-|max_val|, |max_val|]`.
#[inline]
pub fn sh_sway1f(rng_state: &mut u32, max_val: f32, curve: f32) -> f32 {
    let mut amp = max_val;
    if amp < 0.0 {
        let sign_bits = sh_rand_step(rng_state);
        if (sign_bits & 0x1000) != 0 {
            amp = -amp;
        }
    }
    let u = (sh_rand_step(rng_state) as f32) * INV_TWO_POW_31;
    let denom = u + curve;
    if denom.abs() < f32::EPSILON {
        return 0.0;
    }
    (((curve + 1.0) * curve) / denom - curve) * amp
}

/// Returns a uniform float in `[0.0, 1.0)` from the 31-bit ANSI-LCG (`shRandF`).
#[inline]
pub fn sh_rand_f32(rng_state: &mut u32) -> f32 {
    (sh_rand_step(rng_state) as f32) * INV_TWO_POW_31
}
