//! SH2-251: Act 2B Lakeview Hotel (Normal & Otherworld) & All 6 Endings (`Stages 39..=52`)
//! headless golden-path and retail-asset verification suite.

mod all_six_endings;
mod golden_path_hotel;

use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

pub(super) const DT_60HZ: f32 = 1.0 / 60.0;

/// Drives `CampaignOrchestrator` through `connectMain` (`RoomLoading`) until it reaches
/// `ActiveGameplay` (or another settled phase), asserting no infinite loop.
pub(super) fn drive_connect(
    orch: &mut CampaignOrchestrator,
    sim: &mut SimulationCore,
) -> CampaignPhase {
    for _ in 0..32 {
        if matches!(
            orch.phase,
            CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. }
        ) {
            orch.notify_room_assets_loaded();
            let _ = orch.step(sim, &CampaignTickInput::default(), DT_60HZ);
        } else {
            break;
        }
    }
    orch.phase.clone()
}

/// Creates a `SimulationCore` + `CampaignOrchestrator` positioned at `stage_id`/`room_id`
/// and drives `connectMain` to completion.
pub(super) fn make_stage_orch(
    stage_id: u16,
    room_id: &str,
) -> (SimulationCore, CampaignOrchestrator) {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        stage_id,
        Some(room_id.to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    let _ = drive_connect(&mut orch, &mut sim);
    (sim, orch)
}
