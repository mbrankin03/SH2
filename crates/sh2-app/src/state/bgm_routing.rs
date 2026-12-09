//! Stage BGM ID and [`BgmEventFlags`] resolution on [`AppState`].

use sh2_audio::BgmEventFlags;
use sh2_ui::menu::{LaunchTarget, TestRoomKind};

use super::AppState;

impl AppState {
    /// Maps the active Campaign [`ScenarioState`] (or [`TestRoomKind`] / user stage override)
    /// to a retail Silent Hill 2 stage ID and [`BgmEventFlags`] so `SeBgmChange` (`0x00515fd0`)
    /// and `SeBgmManager` (`0x00516430`) stream and spatially mix the authentic stage BGM / AIX layers.
    pub fn active_bgm_stage_and_flags(&self) -> (u32, BgmEventFlags) {
        let enable_restored_cut_audio = self
            .menu_ctrl
            .options_menu
            .original_config
            .audio
            .enable_restored_cut_audio;

        if matches!(self.active_launch_target, LaunchTarget::Campaign { .. })
            || self.campaign_orchestrator.is_some()
        {
            let stage_id = self
                .bgm_stage_override
                .unwrap_or_else(|| u32::from(self.sim_core.scenario.current_stage));
            // Match `sh2pc.exe` `0x00932194 & 0x40` (`EvBgmControl` event-mode gate): asserted
            // while any `DramaDemo` or stage `ev_prog` is active, and while transitioning into
            // Stage 3 (`ob01`) before `tenbou` (`flag(33)` = `0x21`) has played so `ob01` Calm
            // ambient tracks (`Tracks 2..4`) cannot bleed into `tenbou` before frame 0 (`SH2-160`).
            let in_campaign_demo_or_pending_tenbou =
                self.campaign_orchestrator.as_ref().is_some_and(|o| {
                    matches!(o.phase, sh2_core::campaign::CampaignPhase::DramaDemo { .. })
                        || (stage_id == 3
                            && !self.sim_core.scenario.has_flag(0x0021)
                            && matches!(
                                o.phase,
                                sh2_core::campaign::CampaignPhase::DoorTransition { .. }
                            ))
                });
            let event_mode_active = in_campaign_demo_or_pending_tenbou
                || self.sim_core.scenario.prog_runner.is_running()
                || self
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished);
            let hotel_music_box_active = stage_id == 40
                && self
                    .sim_core
                    .scenario
                    .cutaway_overlay
                    .active_picture()
                    .is_some();
            let mut flags = BgmEventFlags::from_event_flag_bytes(
                self.sim_core.scenario.flags.as_bytes(),
                hotel_music_box_active,
                event_mode_active,
                enable_restored_cut_audio,
            );
            flags.active_demo_no = self
                .campaign_orchestrator
                .as_ref()
                .and_then(|o| match o.phase {
                    sh2_core::campaign::CampaignPhase::DramaDemo { demo_no, .. } => Some(demo_no),
                    _ => None,
                })
                .or_else(|| {
                    self.drama_demo_session
                        .as_ref()
                        .filter(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished)
                        .map(|s| u32::from(s.player.info.demo_no))
                });
            return (stage_id, flags);
        }

        if let Some(stage_override) = self.bgm_stage_override {
            let mut flags = BgmEventFlags {
                enable_restored_cut_audio,
                ..Default::default()
            };
            if stage_override == 2 {
                flags.flag_5e4 = 0x02;
            }
            return (stage_override, flags);
        }

        let mut flags = BgmEventFlags {
            enable_restored_cut_audio,
            ..Default::default()
        };
        let stage_id = match self.active_test_room {
            TestRoomKind::RestroomStart => {
                // Stage 2 (`Stg_toilet`, `er01`): set `flag_5e4 = 0x02` so `SeBgmChange` selects Page 47 (`forest/bgm_114_b.aix`, 6 layers)
                flags.flag_5e4 = 0x02;
                2
            }
            TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => {
                // Stage 3 (`Stg_observation`, `ob01`): Page 47 (`forest/bgm_114_b.aix`, 6 layers with 5 spatial bounding boxes)
                3
            }
            TestRoomKind::HotelBoilerRoom => {
                // Stage 45 (`Stg_hotel_2f_b`, `ru`): Page 40 (`hotel/bgm_122.aix`, 5 layers) with active multi-channel spatial mixing
                45
            }
            TestRoomKind::CombatArena => {
                // Stage 24 (`Stg_hospital_3f_b`): Page 20 (`hospital/bgm_105.aix`, 5 layers) with dynamic Calm (0), LowHP (2) & EnemyNear (3) mixing
                24
            }
            TestRoomKind::SyntheticFogRunway | TestRoomKind::FallbackSandbox => {
                // Stage 4 (`Stg_forest`): Page 47 (`forest/bgm_114_b.aix`)
                4
            }
            TestRoomKind::ModelAndTextureViewer
            | TestRoomKind::FmvCutsceneViewer
            | TestRoomKind::GrappleAnimationRoom
            | TestRoomKind::LoadingScreenTest
            | TestRoomKind::SurfaceSfxTestRoom
            | TestRoomKind::InventoryAndItemsRoom
            | TestRoomKind::PuzzleAndCutawayRoom
            | TestRoomKind::HorrorTriggersRoom
            | TestRoomKind::StoryStagesAndEndingsRoom => 0,
        };
        (stage_id, flags)
    }
}
