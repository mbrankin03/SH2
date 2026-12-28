//! Layer 4 retail-asset & offscreen visual proof tests for `SH2-425`:
//! - [`ps21_edi_korosu`]: `ps21` (`edi_korosu_a.dds` frame `433.1`) plus all 7 retail `.dds`
//!   cutscenes containing `i_j_light_pos` (`0x0418`).
//! - [`rr25_fps_fog`]: `rr25` (Lakeview Hotel 1F, exact Note 14 pose) proving `rr25.kg2`
//!   (`flag = 999, dist = 8000.0`) does not black out FPS mode, pre-`SH2-429` linear fog `(450, 4950)`
//!   reproduces Note 14's darkness, and current `SH2-429` `apply_modern_camera_compensation` restores
//!   visibility while strict Vanilla PS2 Rail cam #1 stays unchanged.

mod ps21_edi_korosu;
mod rr25_fps_fog;

pub(super) fn luma_stats(rgba: &[u8]) -> (f32, f32, f32, u8) {
    let mut vals: Vec<f32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]))
        .collect();
    let mean = vals.iter().sum::<f32>() / vals.len().max(1) as f32;
    vals.sort_by(f32::total_cmp);
    let p50 = vals[vals.len() / 2];
    let p95 = vals[(vals.len() * 95) / 100];
    let max = *vals.last().unwrap_or(&0.0) as u8;
    (mean, p50, p95, max)
}
