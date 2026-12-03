//! Integration & state-machine parity tests for the Unified Campaign Game Loop (`SH2-112`,
//! `gamemain.c` / `PlayableMain` `0x0020b3c0` / `connectMain` `0x0020bf80`).

use sh2_core::campaign::{
    resolve_stage_manifest, room_area_dir, CampaignOrchestrator, CampaignPhase, CampaignTickInput,
    FmvTrigger, OverlayMenuKind, ScreenFadeState, MAIN_SCENARIO_START_STAGE,
    PS2_DEFAULT_FADE_SPEED, SE_GAME_OVER, SH2EE_DELAYED_FADE_IN_START, WISH_SCENARIO_START_STAGE,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutscene::{CS_INTRO_BATHROOM_DEMO_NO, CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO};
use sh2_core::events::StageTransitionCommand;
use sh2_core::scenario::{PlayableCharacter, ScenarioKind};
use sh2_core::simulation::SimulationCore;

/// Helper that drives `RoomLoading` / `DoorTransition` through all `connectMain` steps (`0..=7`),
/// simulating the thin `sh2-app` shell acknowledging `load_room`.
fn drive_connect_to_completion(
    orch: &mut CampaignOrchestrator,
    sim: &mut SimulationCore,
    dt_sec: f32,
) -> (bool, bool, Option<u16>) {
    let mut saw_loading_screen = false;
    let mut saw_load_room = false;
    let mut loaded_stage = None;
    let input = CampaignTickInput {
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };

    for _ in 0..48 {
        let eff = orch.step(sim, &input, dt_sec);
        if eff.show_loading_screen.is_some() {
            saw_loading_screen = true;
        }
        if let Some(manifest) = eff.load_room {
            saw_load_room = true;
            loaded_stage = Some(manifest.stage_id);
            orch.notify_room_assets_loaded();
        }
        if !matches!(
            orch.phase,
            CampaignPhase::Prologue { .. }
                | CampaignPhase::RoomLoading { .. }
                | CampaignPhase::DoorTransition { .. }
        ) {
            break;
        }
    }
    (saw_loading_screen, saw_load_room, loaded_stage)
}

mod fade_and_lifecycle;
mod prologue_and_sequences;
mod retail_navigation;
