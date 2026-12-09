//! Category tab definitions, display formatting, and value adjustment logic for [`super::OptionsMenu`].

mod adjust;
mod adjust_graphics;
mod display_extra;

use std::borrow::Cow;

use super::{OptionsMenu, OptionsTab};

impl OptionsMenu {
    /// Number of items in the currently active tab.
    pub fn item_count(&self) -> usize {
        match self.active_tab {
            OptionsTab::Root => 11,
            OptionsTab::Video => 38,
            OptionsTab::Audio => {
                if self.audio_pack_status.both_detected() {
                    13
                } else {
                    12
                }
            }
            OptionsTab::Controls => 16,
            OptionsTab::Game => 14,
            OptionsTab::Enhanced => {
                let credits_row = self.enhanced_credits_row_index();
                if self.enhanced_sh2ee_action_row_index().is_some() {
                    credits_row + 2
                } else {
                    credits_row + 1
                }
            }
            OptionsTab::Mods => self.mods.len().max(1),
            OptionsTab::Debug => 10,
        }
    }

    /// Returns true if the currently selected row is the interactive FMV Cutscene Viewer launcher.
    pub fn is_fmv_viewer_selected(&self) -> bool {
        self.active_tab == OptionsTab::Video && self.selected_index == 10
    }

    /// Returns true if the currently selected row is the Test Rooms launcher.
    pub fn is_test_rooms_selected(&self) -> bool {
        (self.active_tab == OptionsTab::Game && self.selected_index == 6)
            || (self.active_tab == OptionsTab::Debug && self.selected_index == 4)
    }

    /// Returns true if the currently selected row is the Loading Screen Preview launcher.
    pub fn is_loading_test_selected(&self) -> bool {
        self.active_tab == OptionsTab::Debug && self.selected_index == 3
    }

    /// Retrieve the title and string value of an item in the active tab (`Cow::Borrowed` for static labels).
    pub fn item_display(&self, index: usize) -> Option<(&'static str, Cow<'static, str>)> {
        match self.active_tab {
            OptionsTab::Root => self.root_item_display(index),
            OptionsTab::Video => self.video_item_display(index),
            OptionsTab::Audio => self.audio_item_display(index),
            OptionsTab::Controls => self.controls_item_display(index),
            OptionsTab::Game => self.game_item_display(index),
            OptionsTab::Enhanced => self.enhanced_item_display(index),
            OptionsTab::Mods => {
                if self.mods.is_empty() && index == 0 {
                    Some(("Installed Mods", Cow::Borrowed("None (Drop into mods/)")))
                } else {
                    None
                }
            }
            OptionsTab::Debug => self.debug_item_display(index),
        }
    }

    /// Retrieve the title (supporting dynamic mod names) and string value of an item in the active tab.
    pub fn item_display_cow(&self, index: usize) -> Option<(Cow<'static, str>, Cow<'static, str>)> {
        if self.active_tab == OptionsTab::Mods && !self.mods.is_empty() {
            return self.mods.get(index).map(|m| {
                let state = if m.enabled { "ENABLED" } else { "DISABLED" };
                (
                    Cow::Owned(m.name.clone()),
                    Cow::Owned(format!("{state}  Load #{}", index + 1)),
                )
            });
        }
        self.item_display(index)
            .map(|(label, val)| (Cow::Borrowed(label), val))
    }

    /// Formats the bottom description box text for the `MOD MANAGER` tab (`SH2-29`).
    #[must_use]
    pub fn mod_help_text(&self, index: usize) -> String {
        let Some(m) = self.mods.get(index) else {
            return "Drop mod folders or .zip archives into mods/ to install.".to_string();
        };
        if m.description.is_empty() {
            format!(
                "v{} by {}  [^/v or PgUp/PgDn: Load Order]",
                m.version, m.author
            )
        } else {
            let max_desc = 28usize;
            let desc: String = if m.description.chars().count() > max_desc {
                let clipped: String = m.description.chars().take(max_desc - 3).collect();
                format!("{clipped}...")
            } else {
                m.description.clone()
            };
            format!("v{} by {} - {}  [^/v: Order]", m.version, m.author, desc)
        }
    }

    /// 1:1 10-row SH2/SH2:EE root `O P T I O N S` layout (`Item/otn_option.c`).
    fn root_item_display(&self, index: usize) -> Option<(&'static str, Cow<'static, str>)> {
        let g = &self.draft_config.game;
        let c = &self.draft_config.controls;
        let a = &self.draft_config.audio;
        match index {
            0 => Some(("Game Options", Cow::Borrowed(""))),
            1 => Some(("Advanced Options", Cow::Borrowed(""))),
            2 => Some(("Audio Options", Cow::Borrowed(""))),
            3 => Some(("Control Options", Cow::Borrowed(""))),
            4 => Some((
                "Control Type",
                Cow::Borrowed(if c.tank_controls {
                    "Rotational (3D)"
                } else {
                    "Directional (2D)"
                }),
            )),
            5 => Some((
                "Vibration",
                Cow::Borrowed(if c.vibration_intensity >= 0.85 {
                    "Hard"
                } else if c.vibration_intensity >= 0.45 {
                    "Normal"
                } else if c.vibration_intensity > 0.05 {
                    "Soft"
                } else {
                    "Off"
                }),
            )),
            6 => Some(("Language", Cow::Borrowed(g.language.label()))),
            7 => Some((
                "Subtitles",
                Cow::Borrowed(if g.subtitles { "On" } else { "Off" }),
            )),
            8 => Some((
                "Master Volume",
                Cow::Owned(format!("{}%", (a.master_volume * 100.0).round() as i32)),
            )),
            9 => Some((
                "BGM Volume",
                Cow::Owned(format!("{}%", (a.bgm_volume * 100.0).round() as i32)),
            )),
            10 => Some((
                "SFX Volume",
                Cow::Owned(format!("{}%", (a.sfx_volume * 100.0).round() as i32)),
            )),
            _ => None,
        }
    }

    fn video_item_display(&self, index: usize) -> Option<(&'static str, Cow<'static, str>)> {
        let v = &self.draft_config.video;
        match index {
            0 => Some(("Resolution", Cow::Borrowed(v.resolution.label()))),
            1 => Some(("Display Mode", Cow::Borrowed(v.display_mode.label()))),
            2 => Some((
                "V-Sync",
                Cow::Borrowed(if v.vsync { "Enabled" } else { "Disabled" }),
            )),
            3 => Some(("Frame Rate Cap", Cow::Borrowed(v.framerate_cap.label()))),
            4 => Some(("Fog Quality", Cow::Borrowed(v.fog_quality.label()))),
            5 => Some((
                "Film Grain / Noise",
                Cow::Owned(format!("{}%", v.grain_intensity)),
            )),
            6 => Some((
                "Volumetric Lighting",
                Cow::Borrowed(if v.volumetric_light { "ON" } else { "OFF" }),
            )),
            7 => Some((
                "Lens Flare",
                Cow::Borrowed(if v.lens_flare { "ON" } else { "OFF" }),
            )),
            8 => Some((
                "Depth of Field",
                Cow::Borrowed(if v.depth_of_field { "ON" } else { "OFF" }),
            )),
            9 => Some((
                "World & Character Textures",
                Cow::Borrowed(v.texture_quality.label()),
            )),
            10 => Some((
                "FMV Cutscene Viewer",
                Cow::Borrowed("[Press Enter / Right to Launch]"),
            )),
            11 => Some((
                "Brightness Calibration",
                Cow::Owned(format!(
                    "Level {} (0..7)",
                    self.draft_config.game.brightness_level
                )),
            )),
            12 => Some((
                "ACES Tonemapping",
                Cow::Borrowed(if v.aces_tonemapping {
                    "ON (Filmic HDR)"
                } else {
                    "OFF (PS2 Linear)"
                }),
            )),
            13 => Some((
                "Water Reflections",
                Cow::Borrowed(if v.enable_water_reflections {
                    "ON (Planar)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            14 => Some((
                "Oar Water Ripples",
                Cow::Borrowed(if v.enable_oar_ripples {
                    "ON (Native)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            15 => Some(("Enhanced Options", Cow::Borrowed(""))),
            16 => Some((
                "Title Screen Style",
                Cow::Borrowed(if v.enable_enhanced_title_screen {
                    "Enhanced Edition"
                } else {
                    "Original (SILENT HILL 2)"
                }),
            )),
            17 => Some(("Mod Manager", Cow::Borrowed(""))),
            18 => Some((
                "Cutaway & Puzzle Quality",
                Cow::Borrowed(v.cutaway_quality.label()),
            )),
            19 => Some((
                "Cutaway Aspect Scaling",
                Cow::Borrowed(v.cutaway_aspect_mode.label()),
            )),
            20 => Some(("FMV Cutscene Source", Cow::Borrowed(v.fmv_source.label()))),
            21 => Some(("Water Quality", Cow::Borrowed(v.water_quality.label()))),
            22 => Some((
                "Rain Particles",
                Cow::Borrowed(if v.enable_enhanced_rain {
                    "Enhanced (SH2:EE Teardrops)"
                } else {
                    "Original (PS2 Streaks)"
                }),
            )),
            23 => Some((
                "Forward Fog Drift",
                Cow::Borrowed(if v.enable_forward_fog_parallax {
                    "ON (Native Parallax)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            24 => Some((
                "Contact GTAO",
                Cow::Borrowed(if v.contact_gtao {
                    "ON (Native Grime)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            25 => Some(("Anti-Aliasing", Cow::Borrowed(v.anti_aliasing.label()))),
            26 => Some((
                "Film Grain Style",
                Cow::Borrowed(v.film_grain_style.label()),
            )),
            27 => Some((
                "HDR Output (scRGB)",
                Cow::Borrowed(if v.hdr_output {
                    "ON (16-bit HDR)"
                } else {
                    "OFF (SDR 8-bit)"
                }),
            )),
            28 => Some((
                "HDR Peak Brightness",
                Cow::Owned(format!("{} nits", v.hdr_peak_nits)),
            )),
            29 => Some((
                "HDR UI Paper-White",
                Cow::Owned(format!("{} nits", v.hdr_paper_white_nits)),
            )),
            30 => Some((
                "QD-OLED Care Mode",
                Cow::Borrowed(if v.oled_care_mode {
                    "ON (Auto-Dim + Orbit)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            31 => Some((
                "OLED 4:3 Pillarbar Guard",
                Cow::Borrowed(if v.oled_pillarbar_guard {
                    "ON (Subtle Fog Fill)"
                } else {
                    "OFF (Pure Black)"
                }),
            )),
            32 => Some((
                "HDR & Display Wizard",
                Cow::Borrowed("Launch Visual Calibration"),
            )),
            33 => Some((
                "Clustered Multi-Light & Atlas",
                Cow::Borrowed(if v.clustered_lighting {
                    "ON (Forward+ 4K Atlas)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            34 => Some(("Font Renderer", Cow::Borrowed(v.font_renderer.label()))),
            35 => Some((
                "Cutscene Framing",
                Cow::Borrowed(v.cutscene_widescreen_mode.label()),
            )),
            36 => Some((
                "Cutscene Letterbox",
                Cow::Borrowed(v.cutscene_border_mode.label()),
            )),
            37 => Some((
                "Handheld / Low-RAM Mode",
                Cow::Borrowed(if v.handheld_low_ram_mode {
                    "ON (720p / Low-VRAM)"
                } else {
                    "OFF (Desktop)"
                }),
            )),
            _ => None,
        }
    }

    fn audio_item_display(&self, index: usize) -> Option<(&'static str, Cow<'static, str>)> {
        let a = &self.draft_config.audio;
        match index {
            0 => Some((
                "Master Volume",
                Cow::Owned(format!("{:.0}%", a.master_volume * 100.0)),
            )),
            1 => Some((
                "BGM Volume",
                Cow::Owned(format!("{:.0}%", a.bgm_volume * 100.0)),
            )),
            2 => Some((
                "SFX Volume",
                Cow::Owned(format!("{:.0}%", a.sfx_volume * 100.0)),
            )),
            3 => Some((
                "Dialogue Volume",
                Cow::Owned(format!("{:.0}%", a.dialogue_volume * 100.0)),
            )),
            4 => Some((
                "Output Device",
                match a.selected_output_device.as_ref() {
                    Some(dev) => Cow::Owned(dev.clone()),
                    None => Cow::Borrowed("Default (System)"),
                },
            )),
            5 => Some(("Speaker Config", Cow::Borrowed(a.speaker_config.label()))),
            6 => Some((
                "3D Spatial Audio",
                Cow::Borrowed(a.spatial_audio_mode.label()),
            )),
            7 => Some((
                "Wall Occlusion",
                Cow::Borrowed(if a.enable_acoustic_occlusion {
                    "ON (.cld Raycast)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            8 => Some((
                "Mute in Background",
                Cow::Borrowed(if a.mute_in_background { "YES" } else { "NO" }),
            )),
            9 => Some((
                "Restored Cut Audio",
                Cow::Borrowed(if a.enable_restored_cut_audio {
                    "ON (Restored)"
                } else {
                    "OFF (Vanilla)"
                }),
            )),
            10 => Some((
                "Dynamic Room Acoustics",
                Cow::Borrowed(if a.enable_dynamic_room_acoustics {
                    "ON (.cam Reverb)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            11 => Some((
                "Chainsaw Sound Fix",
                Cow::Borrowed(if a.enable_chainsaw_sound_fix {
                    "ON (SH2:EE Loop)"
                } else {
                    "OFF (Vanilla)"
                }),
            )),
            12 if self.audio_pack_status.both_detected() => {
                Some(("Audio Pack", Cow::Borrowed(a.audio_pack_source.label())))
            }
            _ => None,
        }
    }

    fn controls_item_display(&self, index: usize) -> Option<(&'static str, Cow<'static, str>)> {
        let c = &self.draft_config.controls;
        match index {
            0 => Some((
                "Movement Style",
                Cow::Borrowed(if c.tank_controls {
                    "3D Tank (Authentic)"
                } else {
                    "2D Directional (Modern)"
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
            _ => None,
        }
    }
}
