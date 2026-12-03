//! Layer-4 regression & visual parity tests for `SH2-234`:
//! 1. `ca25` tunnel ceiling/corner z-fighting eliminated across FPS (`fov = 75 deg`, `near = 8.0 mm`,
//!    `far = 11_000.0 mm`) and PS2 Rail (`near = 25.0 mm`, `far = 11_000.0 mm`) in both Vanilla PS2
//!    and Enhanced modes via full Reverse-Z (`Depth32Float`, `near=1.0 -> far=0.0`, `GreaterEqual`).

mod ca12;
mod ca25;

use std::time::{Duration, Instant};

use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::{GpuOutdoorTilePool, RenderContext};

pub(super) fn wait_until_resident(
    pool: &mut GpuOutdoorTilePool,
    streamer: &mut OutdoorTileStreamer,
    ctx: &RenderContext,
    expected_blocks: &[u16],
    timeout_secs: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        pool.poll_uploads(ctx, 16);
        for &b in expected_blocks {
            if pool.get(b).is_some() {
                streamer.mark_resident(b);
            }
        }
        if expected_blocks.iter().all(|&b| pool.get(b).is_some()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("Timed out waiting for ca tiles {expected_blocks:?}");
}
