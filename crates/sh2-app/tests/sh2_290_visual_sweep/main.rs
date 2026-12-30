//! Calibration / mutation self-tests and fast headless GPU integration tests for the
//! autonomous 214-room visual, luminance & `16x16`-tile oscillation flicker sweep (`SH2-290`).

#![cfg(feature = "dev-tools")]

mod calibration;
mod gpu_rooms;
mod spawn_parity;

use sh2_app::stage_sweep::{SpatialInvariants, SWEEP_HEIGHT, SWEEP_WIDTH};

/// Generates a deterministic clean smooth-panning synthetic RGBA8 frame sequence (`640x352`).
///
/// Simulates a slow horizontal camera pan across a softly lit architectural gradient with wall
/// seams so monotonic camera motion produces **zero** false-positive oscillation flags.
pub(crate) fn make_clean_panning_sequence(num_frames: usize) -> Vec<Vec<u8>> {
    let w = SWEEP_WIDTH as usize;
    let h = SWEEP_HEIGHT as usize;
    let mut frames = Vec::with_capacity(num_frames);
    for t in 0..num_frames {
        let mut rgba = vec![0u8; w * h * 4];
        let pan = t as f32 * 0.75;
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + pan) / w as f32;
                let v = y as f32 / h as f32;
                let wall = 70.0 + 50.0 * (u * std::f32::consts::TAU).sin().abs();
                let shade = 0.7 + 0.3 * (1.0 - v);
                let val = (wall * shade).clamp(20.0, 200.0) as u8;
                let o = (y * w + x) * 4;
                rgba[o] = val;
                rgba[o + 1] = val.saturating_sub(6);
                rgba[o + 2] = val.saturating_sub(12);
                rgba[o + 3] = 255;
            }
        }
        frames.push(rgba);
    }
    frames
}

/// Returns clean spatial invariants (grounded floor, unobstructed camera, finite matrices).
pub(crate) fn clean_spatial() -> SpatialInvariants {
    SpatialInvariants {
        player_floor_delta_mm: Some(0.0),
        camera_wall_occluded: false,
        matrices_finite: true,
    }
}
