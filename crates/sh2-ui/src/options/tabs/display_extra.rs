use std::borrow::Cow;

use super::super::OptionsMenu;

impl OptionsMenu {
    pub(super) fn game_item_display(
        &self,
        index: usize,
    ) -> Option<(&'static str, Cow<'static, str>)> {
        let g = &self.draft_config.game;
        let extra_unlocked = self.are_extra_options_visible();
        match index {
            0 => Some((
                "Action Difficulty",
                Cow::Borrowed(g.action_difficulty.label()),
            )),
            1 => Some((
                "Riddle Difficulty",
                Cow::Borrowed(g.riddle_difficulty.label()),
            )),
            2 => Some((
                "Subtitles",
                Cow::Borrowed(if g.subtitles { "ON" } else { "OFF" }),
            )),
            3 => Some((
                "Bullet Multiplier",
                Cow::Borrowed(g.bullet_multiplier.label()),
            )),
            4 => Some((
                "Save Anywhere",
                Cow::Borrowed(if g.save_anywhere {
                    "ENABLED (PC)"
                } else {
                    "DISABLED (PS2)"
                }),
            )),
            5 => Some((
                "Delayed Fade-In (SH2:EE)",
                Cow::Borrowed(if !self.sh2ee_installed {
                    "LOCKED (Requires SH2:EE)"
                } else if g.enable_delayed_fade_in {
                    "ON (SH2:EE)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            6 => Some(("Test Rooms", Cow::Borrowed("[Press Enter to Select]"))),
            7 => Some((
                "Auto Load",
                Cow::Borrowed(if !extra_unlocked {
                    "LOCKED (Hold L1+R1)"
                } else if g.auto_load {
                    "ON"
                } else {
                    "OFF"
                }),
            )),
            8 => Some((
                "Blood Color",
                Cow::Borrowed(if extra_unlocked {
                    g.blood_color.label()
                } else {
                    "LOCKED (Hold L1+R1)"
                }),
            )),
            9 => Some((
                "View Control",
                Cow::Borrowed(if extra_unlocked {
                    g.view_control.label()
                } else {
                    "LOCKED (Hold L1+R1)"
                }),
            )),
            10 => Some((
                "Retreat Turn",
                Cow::Borrowed(if extra_unlocked {
                    g.retreat_turn.label()
                } else {
                    "LOCKED (Hold L1+R1)"
                }),
            )),
            11 => Some((
                "Walk/Run Control",
                Cow::Borrowed(if extra_unlocked {
                    g.walk_run_control.label()
                } else {
                    "LOCKED (Hold L1+R1)"
                }),
            )),
            12 => Some((
                "Low-Health Red Cross",
                Cow::Borrowed(if g.show_low_health_cross {
                    "ON (PC)"
                } else {
                    "OFF (PS2)"
                }),
            )),
            13 => Some((
                "Loading Screen",
                Cow::Borrowed(self.draft_config.effective_loading_screen_style().label()),
            )),
            _ => None,
        }
    }

    pub(super) fn enhanced_item_display(
        &self,
        index: usize,
    ) -> Option<(&'static str, Cow<'static, str>)> {
        let v = &self.draft_config.video;
        let a = &self.draft_config.audio;
        let c = &self.draft_config.controls;
        match index {
            0 => Some((
                "Version Preset",
                Cow::Borrowed(self.draft_config.detect_enhanced_preset().label()),
            )),
            1 => Some(("Textures", Cow::Borrowed(v.texture_quality.label()))),
            2 => Some(("Fog Engine", Cow::Borrowed(v.fog_quality.label()))),
            3 => Some((
                "Volumetric Lighting",
                Cow::Borrowed(if v.volumetric_light { "ON" } else { "OFF" }),
            )),
            4 => Some(("Shadow Mode", Cow::Borrowed(v.shadow_quality.label()))),
            5 => Some((
                "Lighting Profile",
                Cow::Borrowed(v.lighting_profile.label()),
            )),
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
                "Restored Cut Audio",
                Cow::Borrowed(if a.enable_restored_cut_audio {
                    "ON (Restored)"
                } else {
                    "OFF (Vanilla)"
                }),
            )),
            9 => Some(("Camera Mode", Cow::Borrowed(c.default_camera_mode.label()))),
            10 => Some((
                "Secondary Cloth Physics",
                Cow::Borrowed(if self.draft_config.game.enable_secondary_physics {
                    "ON (Native)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            11 => Some((
                "ACES Tonemapping",
                Cow::Borrowed(if v.aces_tonemapping {
                    "ON (Filmic HDR)"
                } else {
                    "OFF (PS2 Linear)"
                }),
            )),
            12 => Some((
                "Dynamic Room Acoustics",
                Cow::Borrowed(if a.enable_dynamic_room_acoustics {
                    "ON (.cam Reverb)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            13 => Some((
                "Unlimited Save Slots",
                Cow::Borrowed(if self.draft_config.game.enable_unlimited_save_slots {
                    "ON (Native + Export)"
                } else {
                    "OFF (PS2 2x15)"
                }),
            )),
            14 => Some((
                "Quicksave & Autosave",
                Cow::Borrowed(if self.draft_config.game.enable_quicksave_autosave {
                    "ON (Native)"
                } else {
                    "OFF (Manual Only)"
                }),
            )),
            15 => Some((
                "Save Thumbnails",
                Cow::Borrowed(if self.draft_config.game.enable_save_thumbnails {
                    "ON (3D + Tracker)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            16 => Some((
                "Free 3D Item Orbit",
                Cow::Borrowed(if self.draft_config.game.enable_free_item_orbit {
                    "ON (Orbit + Zoom)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            17 => Some((
                "Cutscene Unequip",
                Cow::Borrowed(if !self.sh2ee_installed {
                    "LOCKED (Requires SH2:EE)"
                } else if self.draft_config.game.enable_cutscene_unequip {
                    "ON (Hide Weapon)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            18 => Some((
                "Foot IK (Stairs)",
                Cow::Borrowed(if self.draft_config.game.enable_foot_ik {
                    "ON (Native)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            19 => Some((
                "Persistent Blood Decals",
                Cow::Borrowed(if self.draft_config.game.enable_persistent_blood_decals {
                    "ON (Coagulate)"
                } else {
                    "OFF (PS2 Clear)"
                }),
            )),
            20 => Some(("Font Renderer", Cow::Borrowed(v.font_renderer.label()))),
            21 => Some((
                "World Fixes (SH2:EE)",
                Cow::Borrowed(if !self.sh2ee_installed {
                    "LOCKED (Requires SH2:EE)"
                } else if self.draft_config.game.enable_sh2ee_world_fixes {
                    "ON (SH2:EE)"
                } else {
                    "OFF (PS2 1:1)"
                }),
            )),
            22 => Some((
                "Hit-Reaction Springs",
                Cow::Borrowed(if self.draft_config.game.enable_hit_reaction_springs {
                    "ON (Native)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            23 => Some((
                "Corpse Ragdoll (Dead)",
                Cow::Borrowed(if self.draft_config.game.enable_corpse_ragdoll {
                    "ON (XPBD Opt-In)"
                } else {
                    "OFF (Original PS2)"
                }),
            )),
            24 if self.audio_pack_status.both_detected() => {
                Some(("Audio Pack", Cow::Borrowed(a.audio_pack_source.label())))
            }
            idx if idx == self.enhanced_credits_row_index() => {
                Some(("Credits & Attribution", Cow::Borrowed("[Press Enter]")))
            }
            idx if Some(idx) == self.enhanced_sh2ee_action_row_index() => {
                if self.sh2ee_installed {
                    Some((
                        "Import SH2:EE d3d8.ini",
                        Cow::Borrowed("[Press Enter / Right]"),
                    ))
                } else {
                    Some((
                        "SH2:EE Enhancements",
                        Cow::Borrowed("LOCKED (Download SH2:EE)"),
                    ))
                }
            }
            _ => None,
        }
    }

    pub(super) fn debug_item_display(
        &self,
        index: usize,
    ) -> Option<(&'static str, Cow<'static, str>)> {
        let d = &self.draft_config.debug;
        match index {
            0 => Some((
                "Instant Room Cuts",
                Cow::Borrowed(
                    if self.draft_config.effective_loading_screen_style()
                        == sh2_core::config::LoadingScreenStyle::Instant
                    {
                        "ON (Fast / Skip)"
                    } else {
                        "OFF (Authentic)"
                    },
                ),
            )),
            1 => Some((
                "Min Loading Display",
                Cow::Owned(format!("{} seconds", d.min_loading_screen_seconds)),
            )),
            2 => Some((
                "Prompt To Continue",
                Cow::Borrowed(if d.require_press_to_continue {
                    "ENABLED (Press Key)"
                } else {
                    "AUTO (Fade In)"
                }),
            )),
            3 => Some((
                "Loading Screen Preview",
                Cow::Borrowed("[Press Enter to Test]"),
            )),
            4 => Some((
                "Test Rooms Launcher",
                Cow::Borrowed("[Press Enter to Open]"),
            )),
            5 => Some((
                "Collision Wireframe",
                Cow::Borrowed(if d.show_collision_wireframe {
                    "VISIBLE"
                } else {
                    "HIDDEN"
                }),
            )),
            6 => Some((
                "Playtest Debug Overlay",
                Cow::Borrowed(if d.show_playtest_overlay {
                    "ON (F3)"
                } else {
                    "OFF (F3)"
                }),
            )),
            7 => Some((
                "Developer Console & Cheats",
                Cow::Borrowed(if d.enable_dev_console {
                    "ON (` / F4-F9)"
                } else {
                    "OFF"
                }),
            )),
            8 => Some((
                "Ending Tracker HUD",
                Cow::Borrowed(d.ending_tracker_mode.label()),
            )),
            9 => Some((
                "Photo Mode & Director",
                Cow::Borrowed(if d.enable_photo_mode {
                    "ON (F11)"
                } else {
                    "OFF"
                }),
            )),
            10 => Some((
                "Bug Report Upload (Opt-In)",
                Cow::Borrowed(if d.report_upload_enabled {
                    "ON (E2E ENCRYPTED)"
                } else {
                    "OFF (LOCAL ONLY)"
                }),
            )),
            11 => Some((
                "Crash Dump Upload (Opt-In)",
                Cow::Borrowed(if d.crash_upload_enabled {
                    "ON (NEXT LAUNCH)"
                } else {
                    "OFF"
                }),
            )),
            12 => Some((
                "Keep Local Reports",
                Cow::Borrowed(if d.keep_local_reports_after_upload {
                    "KEEP AFTER UPLOAD"
                } else {
                    "DELETE AFTER UPLOAD"
                }),
            )),
            _ => None,
        }
    }
}
