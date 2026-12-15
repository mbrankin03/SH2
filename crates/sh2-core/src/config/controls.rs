//! Controller, tank/2D movement, and modern 3D camera configuration options.

use serde::{Deserialize, Serialize};

pub use crate::modern_camera::{
    CameraCyclePreset, GameplayCameraMode, OtsShoulderSide, ReticleMode,
};
use crate::widescreen_rail::{
    AspectRailConfig, IntraRoomTransitionPolicy, WidescreenClearanceMode,
};

fn default_first_person_fov_deg() -> u32 {
    75
}

fn default_true() -> bool {
    true
}

/// Exact PS2/PC pressure-sensitive heavy-attack threshold (`0xC1 / 255.0`,
/// `sh2pc.exe` `FUN_005343a0` `0x005343a0` & `FUN_005345c0` `0x005345c0`: `0xC0 < pressure`).
pub const PS2_HEAVY_PRESSURE_THRESHOLD_NORM: f32 = 193.0 / 255.0;

fn default_r2_heavy_pressure_threshold() -> f32 {
    PS2_HEAVY_PRESSURE_THRESHOLD_NORM
}

/// Melee & stomp combat input dispatch mode (`SH2-83`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CombatInputMode {
    /// Strict 1:1 Vanilla PS2 / unpatched PC behavior (`SLUS_202.28` `0x00110530`, `sh2pc.exe` `0x005343a0` / `0x005345c0`):
    /// uses analog button pressure (`> 0xC0`) when available; digital presses default to heavy/stomp.
    Ps2Pressure,
    /// SH2:EE `HoldToStomp` & `SwapLightHeavyAttack` (`200 ms` tap = Light/Kick, hold = Heavy/Stomp).
    #[default]
    Sh2eeTapHold,
    /// Native zero-latency split bindings (dedicated Light/Kick & Heavy/Stomp inputs on frame 0)
    /// plus `R2` analog trigger pressure threshold (`> 0xC0 / 255.0`) and tap/hold fallback.
    NativeZeroLatency,
}

impl CombatInputMode {
    /// User-facing label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ps2Pressure => "Vanilla PS2 Pressure",
            Self::Sh2eeTapHold => "SH2:EE Tap/Hold (200ms)",
            Self::NativeZeroLatency => "Native Split / R2 Analog",
        }
    }

    /// Cycle forward.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Ps2Pressure => Self::Sh2eeTapHold,
            Self::Sh2eeTapHold => Self::NativeZeroLatency,
            Self::NativeZeroLatency => Self::Ps2Pressure,
        }
    }

    /// Cycle backward.
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Ps2Pressure => Self::NativeZeroLatency,
            Self::Sh2eeTapHold => Self::Ps2Pressure,
            Self::NativeZeroLatency => Self::Sh2eeTapHold,
        }
    }
}

/// Controller button prompt glyph style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ButtonGlyphStyle {
    /// PlayStation DualShock / DualSense glyphs (Cross, Circle, Square, Triangle).
    #[default]
    PlayStation,
    /// Xbox glyphs (A, B, X, Y).
    Xbox,
    /// Handheld style (AYN Thor / Steam Deck).
    HandheldThor,
}

impl ButtonGlyphStyle {
    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::PlayStation => "PlayStation (DualSense)",
            Self::Xbox => "Xbox / PC",
            Self::HandheldThor => "AYN Thor / Steam Deck",
        }
    }

    /// Next glyph style.
    pub fn next(&self) -> Self {
        match self {
            Self::PlayStation => Self::Xbox,
            Self::Xbox => Self::HandheldThor,
            Self::HandheldThor => Self::PlayStation,
        }
    }

    /// Previous glyph style.
    pub fn prev(&self) -> Self {
        match self {
            Self::PlayStation => Self::HandheldThor,
            Self::Xbox => Self::PlayStation,
            Self::HandheldThor => Self::Xbox,
        }
    }
}

/// PS2 Controller Config preset (`Item/otn_option.c` `key_type1` `0x00213610`,
/// `key_type2` `0x002136b0`, `key_type3` `0x00213750`).
///
/// Defaults to [`Self::Type2`], matching Western `SLUS_202.28` `shPadInit` (`0x001c5320`,
/// `SH2_common/pad.c:39-44`: Cross/South = Enter & Action, Square/West = Cancel & Run/Guard,
/// Circle/East = Light, Triangle/North = Map, Select = Pause/Save Delete).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ControllerPreset {
    /// Preset Type 1 (`key_type1` `0x00213610`, Japanese PS2 layout: Circle = Enter, Cross = Cancel).
    Type1 = 1,
    /// Preset Type 2 (`key_type2` `0x002136b0`, US/EU PS2 `shPadInit` default: Cross = Enter, Square = Cancel).
    #[default]
    Type2 = 2,
    /// Preset Type 3 (`key_type3` `0x00213750`).
    Type3 = 3,
}

impl ControllerPreset {
    /// User-facing label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Type1 => "Type 1",
            Self::Type2 => "Type 2",
            Self::Type3 => "Type 3",
        }
    }

    /// Returns the 13 action bitmasks from `key_type1/2/3` (`SLUS_202.28` `0x00213610..0x00213750`),
    /// using normalized pad bits from `shSysKeyNormalize` (`0x001be820`) / `shPadSet` (`0x001c5450`):
    /// `0x0001=L3, 0x0002=R3, 0x0004=START, 0x0008=SELECT, 0x1000=TR, 0x2000=CI, 0x4000=CR,
    /// 0x8000=SQ, 0x10000=L1, 0x20000=R1, 0x40000=L2, 0x80000=R2`.
    ///
    /// Order: `[Enter, Cancel, Skip, StepRight, StepLeft, Action, RunGuard, Light, Item, SearchView, Aim, Map, Pause]`.
    #[must_use]
    pub const fn bindings(self) -> [u32; 13] {
        match self {
            Self::Type1 => [
                0x2000,  // Enter (Circle)
                0x4000,  // Cancel (Cross)
                0x0004,  // Skip (Start)
                0x20000, // Step right (R1)
                0x10000, // Step left (L1)
                0x2000,  // Action (Circle)
                0x4000,  // Run/Guard (Cross)
                0x8000,  // Light (Square)
                0x000c,  // Item (Start + Select)
                0x40000, // Search View (L2)
                0x80000, // Aim (R2)
                0x1000,  // Map (Triangle)
                0x0000,  // Pause
            ],
            Self::Type2 => [
                0x4000,  // Enter (Cross)
                0x8000,  // Cancel (Square)
                0x0004,  // Skip (Start)
                0x20000, // Step right (R1)
                0x10000, // Step left (L1)
                0x4000,  // Action (Cross)
                0x8000,  // Run/Guard (Square)
                0x2000,  // Light (Circle)
                0x000c,  // Item (Start + Select)
                0x40000, // Search View (L2)
                0x80000, // Aim (R2)
                0x1000,  // Map (Triangle)
                0x0000,  // Pause
            ],
            Self::Type3 => [
                0xa004,  // Enter (Square + Circle + Start)
                0x4000,  // Cancel (Cross)
                0x0004,  // Skip (Start)
                0x80000, // Step right (R2)
                0x40000, // Step left (L2)
                0xa000,  // Action (Square + Circle)
                0x4000,  // Run/Guard (Cross)
                0x1000,  // Light (Triangle)
                0x0004,  // Item (Start)
                0x10000, // Search View (L1)
                0x20000, // Aim (R1)
                0x0008,  // Map (Select)
                0x0000,  // Pause
            ],
        }
    }
}

/// 13-action PS2 remappable button assignment table (`Item/otn_option.c` `config_main` `0x00213a50`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ps2ControllerBindings {
    /// Active preset (`Type1`, `Type2`, `Type3`).
    pub preset: ControllerPreset,
    /// Per-action PS2 pad bitmasks matching `key_type1/2/3` (`0x00213610..0x00213750`).
    pub actions: [u32; 13],
}

impl Default for Ps2ControllerBindings {
    fn default() -> Self {
        Self::from_preset(ControllerPreset::Type2)
    }
}

impl Ps2ControllerBindings {
    /// Action row labels matching `config_main` (`0x00213a50`, msgs `0x0a..0x16`).
    pub const ACTION_LABELS: [&'static str; 13] = [
        "Enter",
        "Cancel",
        "Skip",
        "Step right",
        "Step left",
        "Action",
        "Run / Guard",
        "Light",
        "Item",
        "Search View",
        "Aim",
        "Map",
        "Pause",
    ];

    /// Whether an action row is mandatory (cannot be cleared to `0`, `key_conf` `param_3 == 1`).
    pub const REQUIRED: [bool; 13] = [
        true,  // Enter
        true,  // Cancel
        false, // Skip
        false, // Step right
        false, // Step left
        true,  // Action
        false, // Run/Guard
        false, // Light
        true,  // Item
        false, // Search View
        true,  // Aim
        false, // Map
        false, // Pause
    ];

    /// Constructs bindings initialized to a PS2 preset (`key_type1/2/3`).
    #[must_use]
    pub const fn from_preset(preset: ControllerPreset) -> Self {
        Self {
            preset,
            actions: preset.bindings(),
        }
    }

    /// Applies a preset (`Type1`, `Type2`, or `Type3`).
    pub fn apply_preset(&mut self, preset: ControllerPreset) {
        self.preset = preset;
        self.actions = preset.bindings();
    }

    /// Toggles `button_bit` on `action_idx` (`0..13`) with `key_conf` (`0x002137f0`) and
    /// `key_conf_check` (`0x00213840`) conflict resolution so required actions never become `0`.
    pub fn toggle_button(&mut self, action_idx: usize, button_bit: u32) -> bool {
        if action_idx >= 13 || button_bit == 0 {
            return false;
        }
        let prev = self.actions[action_idx];
        let toggled = prev ^ button_bit;
        if toggled == 0 && Self::REQUIRED[action_idx] {
            return false;
        }

        // Conflict group: rows 0..=1 (Enter vs Cancel) vs rows 3..=12 (10 gameplay actions in `key_conf_check`).
        let group_range = if action_idx <= 1 {
            0..=1
        } else if action_idx >= 3 {
            3..=12
        } else {
            2..=2
        };

        // Adding a bit strips it from conflicting slots unless that would empty a required slot.
        if (toggled & button_bit) != 0 {
            for other in group_range.clone() {
                if other == action_idx {
                    continue;
                }
                if (self.actions[other] & button_bit) != 0 {
                    let cleared = self.actions[other] & !button_bit;
                    if cleared == 0 && Self::REQUIRED[other] {
                        return false;
                    }
                }
            }
            for other in group_range {
                if other != action_idx {
                    self.actions[other] &= !button_bit;
                }
            }
        }

        self.actions[action_idx] = toggled;
        true
    }
}

/// Control options matching SH2 / SH2:EE controls config plus modern 3D camera settings (`SH2-93`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlOptions {
    /// 3D Tank controls (authentic PS2) vs 2D camera-relative directional controls.
    pub tank_controls: bool,
    /// Button prompt visual theme.
    pub glyph_style: ButtonGlyphStyle,
    /// Analog stick deadzone ratio (0.0 to 0.5).
    pub stick_deadzone: f32,
    /// Stick sensitivity multiplier (0.5 to 3.0).
    pub stick_sensitivity: f32,
    /// Vibration / haptic feedback intensity (0.0 to 1.0).
    pub vibration_intensity: f32,
    /// Default gameplay camera mode (`ClassicPs2Rail`, `OverTheShoulder`, or `FirstPerson`) (`SH2-93`).
    #[serde(default)]
    pub default_camera_mode: GameplayCameraMode,
    /// Subset of camera modes cycled live via `R3` (`AllThree`, `ClassicAndOts`, etc.) (`SH2-93`).
    #[serde(default)]
    pub camera_cycle_preset: CameraCyclePreset,
    /// Preferred shoulder alignment in Over-the-Shoulder 3D mode (`Right` or `Left`) (`SH2-93`).
    #[serde(default)]
    pub ots_shoulder: OtsShoulderSide,
    /// Diegetic aiming reticle display mode (`AimOnly`, `AlwaysSubtle`, or `Off`) (`SH2-93`).
    #[serde(default)]
    pub ots_reticle: ReticleMode,
    /// Vertical field-of-view in degrees for First-Person mode (`55..=100`, default `75`) (`SH2-93`).
    #[serde(default = "default_first_person_fov_deg")]
    pub first_person_fov_deg: u32,
    /// Enable subtle stride head-bob and footstep sway in First-Person mode (`SH2-93`).
    #[serde(default = "default_true")]
    pub first_person_head_bob: bool,
    /// PS2 13-action controller preset & remapping table (`Item/otn_option.c` `config_main` `0x00213a50`).
    #[serde(default)]
    pub ps2_bindings: Ps2ControllerBindings,
    /// Native-upgrade L2/R2 analog trigger rowing on Toluca Lake (`SH2-80`). Disabled in strict 1:1 Vanilla PS2 mode.
    #[serde(default)]
    pub enable_analog_trigger_rowing: bool,
    /// Melee & stomp combat input dispatch mode (`Ps2Pressure`, `Sh2eeTapHold`, or `NativeZeroLatency`) (`SH2-83`).
    #[serde(default)]
    pub combat_input_mode: CombatInputMode,
    /// Normalized `R2` analog trigger threshold (`0.0..=1.0`, default `193.0 / 255.0` matching `0xC0 < bVar4`
    /// in `sh2pc.exe` `0x005343a0` / `0x005345c0`) above which a trigger pull registers as Heavy/Stomp (`SH2-83`).
    #[serde(default = "default_r2_heavy_pressure_threshold")]
    pub r2_heavy_pressure_threshold: f32,
    /// Dynamic widescreen camera rail clearance scaling (`SH2-53`, `SH2-169`). Defaults to authentic 4:3 PS2 margins.
    #[serde(default)]
    pub widescreen_rail_clearance: WidescreenClearanceMode,
    /// Native-upgrade First-Person aiming (`SH2-312`): `L2` ADS / `R2` Fire when armed in
    /// `FirstPerson`, smooth 2D analog strafe in `look_yaw` basis (`PlayerUpdatePosition2D`
    /// `SLUS_202.28` `0x001153d0`), manual vertical arm pitch tracking clamped to
    /// `PlayerCheckBothArmsAngle` (`0x00109260`, `±0.8` rad weapon 3 / `±1.0` rad default),
    /// and center-ray `.cld` eye-to-muzzle convergence. Disabled in strict 1:1 Vanilla PS2 preset.
    #[serde(default)]
    pub enable_modern_fps_aiming: bool,
    /// Native-upgrade First-Person head-bone tracking during locked scripted player event
    /// animations (`PlayerEventAnimeSet` `0x00283950`, e.g., `ITEM_PICKUP_CROUCH` `0x4e21`
    /// in `EventExecItem` `0x001aa260` / `EvSubItemGetAndAnim` `0x001ac470`, `SH2-312`).
    /// Disabled in strict 1:1 Vanilla PS2 preset.
    #[serde(default)]
    pub first_person_track_event_anim_head: bool,
}

impl ControlOptions {
    /// Builds the runtime [`AspectRailConfig`] from these options and the active `viewport_aspect`.
    ///
    /// Always preserves authentic 1:1 PS2 instant intra-room `.cam` cuts (`AuthenticPs2InstantWarp`)
    /// so cameras in tight rooms like `er01` never fly through walls or furniture.
    pub fn aspect_rail_config(&self, viewport_aspect: f32) -> AspectRailConfig {
        let base = match self.widescreen_rail_clearance {
            WidescreenClearanceMode::Authentic4x3Crt => AspectRailConfig::authentic_ps2_4x3(),
            WidescreenClearanceMode::DynamicAspectScaled => {
                AspectRailConfig::dynamic_widescreen(viewport_aspect)
            }
        };
        base.with_transition_policy(IntraRoomTransitionPolicy::AuthenticPs2InstantWarp)
    }
}

impl Default for ControlOptions {
    fn default() -> Self {
        Self {
            tank_controls: true,
            glyph_style: ButtonGlyphStyle::default(),
            stick_deadzone: 0.15,
            stick_sensitivity: 1.0,
            vibration_intensity: 1.0,
            default_camera_mode: GameplayCameraMode::default(),
            camera_cycle_preset: CameraCyclePreset::default(),
            ots_shoulder: OtsShoulderSide::default(),
            ots_reticle: ReticleMode::default(),
            first_person_fov_deg: default_first_person_fov_deg(),
            first_person_head_bob: true,
            ps2_bindings: Ps2ControllerBindings::default(),
            enable_analog_trigger_rowing: false,
            combat_input_mode: CombatInputMode::default(),
            r2_heavy_pressure_threshold: default_r2_heavy_pressure_threshold(),
            widescreen_rail_clearance: WidescreenClearanceMode::default(),
            enable_modern_fps_aiming: false,
            first_person_track_event_anim_head: false,
        }
    }
}
