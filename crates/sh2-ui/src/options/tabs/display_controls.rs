//! Controls tab display formatting for [`super::super::OptionsMenu`] (`SH2-93`, `SH2-312`).
//!
//! Row 0 clarifies the PS2 `3D Type` (`PlayerUpdateStatus3D` `SLUS_202.28` `0x0011a340`) vs
//! `2D Type` (`PlayerUpdateStatus2D` `SLUS_202.28` `0x00113410`) control scheme while preserving
//! the Root Options `.mes` strings (`0x54..0x57`, `Item/otn_option.c`) for 1:1 PS2 parity.

use std::borrow::Cow;

use super::super::OptionsMenu;

impl OptionsMenu {
    pub(super) fn controls_item_display(
        &self,
        index: usize,
    ) -> Option<(&'static str, Cow<'static, str>)> {
        let c = &self.draft_config.controls;
        match index {
            0 => Some((
                "Movement Style",
                Cow::Borrowed(if c.tank_controls {
                    "3D Tank (Character-Relative)"
                } else {
                    "2D Modern (Camera-Relative)"
                }),
            )),
            1 => Some(("Button Prompt Glyphs", Cow::Borrowed(c.glyph_style.label()))),
            2 => Some((
                "Stick Deadzone",
                Cow::Owned(format!("{:.0}%", c.stick_deadzone * 100.0)),
            )),
            3 => Some((
                "Stick Sensitivity",
                Cow::Owned(format!("{:.1}x", c.stick_sensitivity)),
            )),
            4 => Some((
                "Vibration Intensity",
                Cow::Owned(format!("{:.0}%", c.vibration_intensity * 100.0)),
            )),
            5 => Some(("Camera Mode", Cow::Borrowed(c.default_camera_mode.label()))),
            6 => Some((
                "R3 Camera Cycle",
                Cow::Borrowed(c.camera_cycle_preset.label()),
            )),
            7 => Some(("OTS Shoulder", Cow::Borrowed(c.ots_shoulder.label()))),
            8 => Some(("Aiming Reticle", Cow::Borrowed(c.ots_reticle.label()))),
            9 => Some((
                "First-Person FOV",
                Cow::Owned(format!("{} deg", c.first_person_fov_deg)),
            )),
            10 => Some((
                "First-Person Sway",
                Cow::Borrowed(if c.first_person_head_bob {
                    "Subtle Sway"
                } else {
                    "Disabled"
                }),
            )),
            11 => Some((
                "Controller Config (PS2)",
                Cow::Owned(format!("{} [Right/Enter]", c.ps2_bindings.preset.label())),
            )),
            12 => Some((
                "Combat Input Mode",
                Cow::Borrowed(c.combat_input_mode.label()),
            )),
            13 => Some((
                "R2 Heavy Threshold",
                Cow::Owned(format!("{:.0}%", c.r2_heavy_pressure_threshold * 100.0)),
            )),
            14 => Some((
                "Analog Trigger Rowing",
                Cow::Borrowed(if c.enable_analog_trigger_rowing {
                    "ON (L2/R2)"
                } else {
                    "OFF (PS2 Sticks)"
                }),
            )),
            15 => Some((
                "Widescreen Rail Clearance",
                Cow::Borrowed(c.widescreen_rail_clearance.label()),
            )),
            16 => Some((
                "Modern FPS Aiming",
                Cow::Borrowed(if c.enable_modern_fps_aiming {
                    "ON (L2/R2 + Pitch)"
                } else {
                    "OFF (Classic PS2)"
                }),
            )),
            17 => Some((
                "FPS Event Head Tracking",
                Cow::Borrowed(if c.first_person_track_event_anim_head {
                    "ON (Follow Crouch)"
                } else {
                    "OFF (Classic PS2)"
                }),
            )),
            _ => None,
        }
    }
}
