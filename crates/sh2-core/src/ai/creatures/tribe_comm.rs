//! 8-slot tribe alert communication bus (`enSetCommunication` / `enCommunicateTribe`).
//!
//! # Ground Truth & Binary References
//! - **`SLUS_202.28` (`docs/decomp/slus/Enemy/en_common.c`):**
//!   - `enExecTask` (`0x001413f0`, lines 272–282): decrements active slot TTLs by `1` per 30 Hz tick.
//!   - `enSetCommunication` (`0x00146d80`): allocates a free slot in the 8-entry table at `0x005522a0`.
//!   - `enCommunicateTribe` (`0x00146e40`): returns the closest matching alert within `radius_mm`.
//! - **`sh2pc.exe` (`docs/decomp/sh2pc/sh2pc_004a0000.c`):**
//!   - `FUN_004a8d70` (`0x004a8d70`, lines 6833–6844): decrements active slot TTLs by `1` per 30 Hz frame.
//!   - `FUN_004a82f0` (`0x004a82f0`): posts an alert to the 8-entry table at `0x01f7cc20`.
//!   - `FUN_004a83b0` (`0x004a83b0`): returns the closest matching alert within `radius_mm`.

use super::common::PS2_ENEMY_TICK_HZ;
use glam::Vec3;

/// Maximum number of concurrent tribe alert messages (`enSetCommunication` `0x00146d80`, `0x005522a0`).
pub const MAX_TRIBE_COMM_SLOTS: usize = 8;

/// Single tribe alert slot (`0x005522a0`, 32 bytes per slot in `enSetCommunication` `0x00146d80`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TribeAlert {
    /// World position of the alert source (`+0x00..+0x0c`).
    pub position: Vec3,
    /// Tribe / species group identifier (`+0x10`, non-zero = active).
    pub tribe_id: u32,
    /// Alert message kind (`+0x14`).
    pub message_type: u32,
    /// Remaining lifetime in 30 Hz PS2 ticks (`+0x18`, decremented by 1 each `enExecTask`).
    pub ttl_ticks: i32,
    /// Alert broadcast radius in mm (`+0x1c`).
    pub radius_mm: f32,
}

/// 8-slot tribe alert communication bus (`enSetCommunication` `0x00146d80` &
/// `enCommunicateTribe` `0x00146e40` in `en_common.c`; `FUN_004a82f0` `0x004a82f0` &
/// `FUN_004a83b0` `0x004a83b0` in `sh2pc.exe`).
#[derive(Debug, Clone, Default)]
pub struct TribeCommunicationBus {
    slots: [Option<TribeAlert>; MAX_TRIBE_COMM_SLOTS],
    /// Fractional 30 Hz tick accumulator (`f64` avoids single-precision lag at e.g. 144 Hz).
    tick_accum: f64,
}

impl TribeCommunicationBus {
    /// Post an alert to the first free slot (`enSetCommunication` `0x00146d80`).
    ///
    /// Returns `true` if a slot was allocated, or `false` if all 8 slots are occupied.
    pub fn post(
        &mut self,
        radius_mm: f32,
        tribe_id: u32,
        message_type: u32,
        position: Vec3,
        ttl_ticks: i32,
    ) -> bool {
        if tribe_id == 0 {
            return false;
        }
        for slot in &mut self.slots {
            if slot.is_none() {
                *slot = Some(TribeAlert {
                    position,
                    tribe_id,
                    message_type,
                    ttl_ticks,
                    radius_mm,
                });
                return true;
            }
        }
        false
    }

    /// Find the closest active alert matching `tribe_id` within its `radius_mm`
    /// (`enCommunicateTribe` `0x00146e40` / `FUN_004a83b0` `0x004a83b0`).
    pub fn query_nearest(&self, tribe_id: u32, listener_pos: Vec3) -> Option<TribeAlert> {
        let mut best: Option<(f32, TribeAlert)> = None;
        for alert in self.slots.iter().flatten() {
            if alert.tribe_id != tribe_id {
                continue;
            }
            let dist = (listener_pos - alert.position).length();
            if dist < alert.radius_mm && best.is_none_or(|(best_d, _)| dist < best_d) {
                best = Some((dist, *alert));
            }
        }
        best.map(|(_, alert)| alert)
    }

    /// Decrement active slot TTLs by `ticks` PS2 30 Hz ticks and expire slots `<= 0`
    /// (`enExecTask` `0x001413f0` lines 272–282 / `FUN_004a8d70` `0x004a8d70` lines 6833–6844).
    pub fn tick_n(&mut self, ticks: i32) {
        if ticks <= 0 {
            return;
        }
        for slot in &mut self.slots {
            if let Some(alert) = slot {
                if alert.ttl_ticks > 0 {
                    alert.ttl_ticks = alert.ttl_ticks.saturating_sub(ticks);
                    if alert.ttl_ticks < 1 {
                        *slot = None;
                    }
                }
            }
        }
    }

    /// Decrement active slot TTLs by 1 PS2 30 Hz tick and expire slots `<= 0`
    /// (`enExecTask` `0x001413f0` lines 272–282 / `FUN_004a8d70` `0x004a8d70` lines 6833–6844).
    pub fn tick(&mut self) {
        self.tick_n(1);
    }

    /// Advance the 30 Hz PS2 tick accumulator by `dt` seconds and decrement active slot TTLs
    /// once per elapsed 30 Hz tick in O(1) (`enExecTask` `0x001413f0` / `FUN_004a8d70` `0x004a8d70`).
    ///
    /// Both binaries decrement `ttl_ticks` by `1` per 30 Hz task frame without multiplying by
    /// `shGetDT()` / `FUN_00447830()`; accumulating in `f64` preserves exact wall-clock expiry at
    /// 30/60/120/144/240 Hz. When `f32` `1.0_f32 / hz` rounds slightly down (e.g., `165 Hz`:
    /// 55 frames sum to `9.999999683350` -> 9 ticks), expiry occurs 1 frame late. Non-positive or
    /// non-finite `dt` values are ignored, and huge finite `dt` (e.g., `f32::MAX`) clamps elapsed
    /// ticks to `i32::MAX` without looping.
    pub fn tick_with_dt(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.tick_accum += f64::from(dt) * f64::from(PS2_ENEMY_TICK_HZ);
        let elapsed_f = self.tick_accum.floor();
        if elapsed_f >= 1.0 {
            self.tick_accum -= elapsed_f;
            let elapsed_ticks = if elapsed_f >= f64::from(i32::MAX) {
                i32::MAX
            } else {
                elapsed_f as i32
            };
            self.tick_n(elapsed_ticks);
        }
    }

    /// Clear all tribe alert slots and reset the 30 Hz tick accumulator.
    pub fn clear(&mut self) {
        self.slots = [None; MAX_TRIBE_COMM_SLOTS];
        self.tick_accum = 0.0;
    }

    /// Number of currently active tribe alert slots.
    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }
}
