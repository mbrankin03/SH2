//! Playtest developer cheats state: Noclip free-cam, God Mode, and Movement Speed Multiplier.
//!
//! Strictly gated behind `DebugOptions::enable_dev_console` (`false` by default) so strict 1:1
//! Vanilla PS2 play is completely unaffected (`AGENTS.md` §3.4).

use crate::camera::FreeCam;

/// Supported developer playtest movement speed multipliers (`F7` hotkey cycle).
pub const DEV_SPEED_MULTIPLIERS: [f32; 3] = [1.0, 2.0, 4.0];

/// Live playtest cheat flags and free-cam controller.
#[derive(Debug, Clone)]
pub struct DevCheatsState {
    /// `F4`: Free-flying noclip camera that detaches James from `.cld` collision walls.
    pub noclip: bool,
    /// `F6`: Prevents James/Maria HP from dropping below full (`100.0`) during combat/hazards.
    pub god_mode: bool,
    /// `F7`: Movement speed multiplier (`1.0`, `2.0`, or `4.0`).
    pub speed_multiplier: f32,
    /// Free-cam controller used when `noclip` is active.
    pub free_cam: FreeCam,
    /// Dedicated held state for Noclip vertical ascent (`Q` key).
    pub noclip_ascend: bool,
    /// Dedicated held state for Noclip vertical descent (`E` key).
    pub noclip_descend: bool,
}

impl Default for DevCheatsState {
    fn default() -> Self {
        Self {
            noclip: false,
            god_mode: false,
            speed_multiplier: 1.0,
            free_cam: FreeCam::default(),
            noclip_ascend: false,
            noclip_descend: false,
        }
    }
}

impl DevCheatsState {
    /// Cycles movement speed multiplier through `1.0x -> 2.0x -> 4.0x -> 1.0x`.
    pub fn cycle_speed_multiplier(&mut self) -> f32 {
        let next = if self.speed_multiplier < 1.5 {
            2.0
        } else if self.speed_multiplier < 3.0 {
            4.0
        } else {
            1.0
        };
        self.speed_multiplier = next;
        next
    }

    /// Sets speed multiplier clamped to valid playtest bounds `[0.25, 8.0]`.
    pub fn set_speed_multiplier(&mut self, mult: f32) -> f32 {
        let clamped = if mult.is_finite() {
            mult.clamp(0.25, 8.0)
        } else {
            1.0
        };
        self.speed_multiplier = clamped;
        clamped
    }

    /// Resets all cheats back to strict Vanilla 1:1 defaults.
    pub fn reset_to_vanilla(&mut self) {
        self.noclip = false;
        self.god_mode = false;
        self.speed_multiplier = 1.0;
        self.noclip_ascend = false;
        self.noclip_descend = false;
    }

    /// Returns `true` if any cheat modifier is currently active.
    #[must_use]
    pub fn any_active(&self) -> bool {
        self.noclip || self.god_mode || (self.speed_multiplier - 1.0).abs() > 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_multiplier_cycles_1_2_4_1() {
        let mut cheats = DevCheatsState::default();
        assert!(!cheats.any_active());
        assert_eq!(cheats.cycle_speed_multiplier(), 2.0);
        assert!(cheats.any_active());
        assert_eq!(cheats.cycle_speed_multiplier(), 4.0);
        assert_eq!(cheats.cycle_speed_multiplier(), 1.0);
        assert!(!cheats.any_active());
    }

    #[test]
    fn reset_restores_strict_vanilla_defaults() {
        let mut cheats = DevCheatsState {
            noclip: true,
            god_mode: true,
            speed_multiplier: 4.0,
            ..Default::default()
        };
        cheats.reset_to_vanilla();
        assert!(!cheats.any_active());
        assert!(!cheats.noclip);
        assert!(!cheats.god_mode);
        assert_eq!(cheats.speed_multiplier, 1.0);
    }
}
