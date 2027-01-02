//! Stage BGM ID and [`BgmEventFlags`] resolution on [`AppState`].

use sh2_audio::BgmEventFlags;
use sh2_ui::menu::{LaunchTarget, TestRoomKind};

use super::AppState;

/// Resolves `sh2pc.exe` `DAT_00932194 & 0x40` (`EvBgmControl` event-mode gate) for Campaign mode.
///
/// Ground truth:
/// - `EventMain` (`FUN_0048e800`, `0x0048e800`, `sh2pc_00480000.c:9027`): clears bit `0x40`
///   unconditionally at the top of every frame (`DAT_00932194 &= 0xffffff3f`).
/// - `EvSubDemo` (`FUN_004a2110`, `0x004a2110`, `sh2pc_004a0000.c:1411`): sets bit `0x40`
///   (`DAT_00932194 |= 0x40`) — the **only** site in `sh2pc.exe` that asserts `0x40`.
/// - Non-demo stage `ev_prog` scripts such as Stage 3 `out_p_incar` (`ev_prog[2]`, `0x005a09b0`)
///   never set `0x00932194 & 0x40`, so Stage 3 `EvBgmControl` (`0x005a1390..0x005a13b8`) must
///   stay on `(flag_5e4 >> 4) & 1` (`0` = Calm `T2+T4`) instead of re-entering `tenbou` Track 1
///   (`4`) when `tenbou` was skipped before frame `1400.0` (`SH2-340`).
/// - Also held during `DoorTransition` into Stage 3 (`ob01`) before `tenbou` (`flag(33)` = `0x21`)
///   has played so `ob01` Calm tracks cannot bleed in before frame 0 (`SH2-160`).
#[must_use]
pub(crate) fn compute_campaign_event_mode_active(
    stage_id: u32,
    phase: Option<&sh2_core::campaign::CampaignPhase>,
    tenbou_completed: bool,
    drama_demo_active: bool,
) -> bool {
    let in_campaign_demo_or_pending_tenbou = phase.is_some_and(|p| {
        matches!(p, sh2_core::campaign::CampaignPhase::DramaDemo { .. })
            || (stage_id == 3
                && !tenbou_completed
                && matches!(p, sh2_core::campaign::CampaignPhase::DoorTransition { .. }))
    });
    in_campaign_demo_or_pending_tenbou || drama_demo_active
}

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
            let event_mode_active = compute_campaign_event_mode_active(
                stage_id,
                self.campaign_orchestrator.as_ref().map(|o| &o.phase),
                self.sim_core.scenario.has_flag(0x0021),
                self.drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.step != sh2_core::cutscene::DramaDemoStep::Finished),
            );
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
            flags.game_mode = if self.menu_ctrl.pause_menu.is_open
                || self.ingame_menus.is_any_open()
                || matches!(
                    self.campaign_orchestrator.as_ref().map(|o| &o.phase),
                    Some(sh2_core::campaign::CampaignPhase::OverlayMenu(_))
                ) {
                5
            } else if let Some(sh2_core::campaign::CampaignPhase::EndingCredits {
                showing_results,
                ..
            }) = self.campaign_orchestrator.as_ref().map(|o| &o.phase)
            {
                if *showing_results {
                    0x0b
                } else {
                    0x0a
                }
            } else if matches!(
                self.campaign_orchestrator.as_ref().map(|o| &o.phase),
                Some(sh2_core::campaign::CampaignPhase::GameOver)
            ) {
                0x0c
            } else {
                4
            };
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
