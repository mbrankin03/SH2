//! Stage-resident NPC, `Model_List` prop, pickup, and Toluca Lake rowboat synchronization.

use crate::simulation::SimulationCore;
use crate::world::resolve_active_room_pickups_into;

use super::super::super::boat_state::{
    CampaignBoatPhase, CampaignBoatRenderState, CampaignBoatTracker, LAKE_BOAT_HOTEL_PARKED_POS_MM,
    LAKE_BOAT_HOTEL_PARKED_YAW_RAD, LAKE_BOAT_PIER_PARKED_POS_MM, LAKE_BOAT_PIER_PARKED_YAW_RAD,
    LAKE_BOAT_ROW_START_POS_MM, LAKE_BOAT_ROW_START_YAW_RAD,
};
use super::super::super::io::CampaignEffects;
use super::super::super::npc_spawns::evaluate_stage_room_npcs_into;
use super::super::super::room_name::room_name_for_stage_pos;
use super::super::super::stage_props::evaluate_stage_model_props_for_room_into;
use super::super::super::state::CampaignPhase;
use super::super::CampaignOrchestrator;

impl CampaignOrchestrator {
    /// Keeps stage-resident NPCs (`EvRoomInit` `CharaSet` `0x0048f810`), `Model_List` props
    /// (`ConnectCharaWorkAdminOut` `0x001cafe0`), uncollected room pickups, and Stage 38 Toluca
    /// Lake rowboat state synchronized across active phases (`SLUS_202.28` `PlayableMain` `0x0020b3c0`).
    pub(super) fn sync_resident_stage_assets(
        &mut self,
        sim: &mut SimulationCore,
        effects: &mut CampaignEffects,
    ) {
        let keep_stage_assets_resident = match self.phase {
            CampaignPhase::ActiveGameplay
            | CampaignPhase::OverlayMenu(_)
            | CampaignPhase::SavePointFadeOut { .. }
            | CampaignPhase::SaveMenuFadeOut
            | CampaignPhase::DramaDemo { .. }
            | CampaignPhase::FmvPlayback { .. }
            | CampaignPhase::GameOverFadeOut => true,
            CampaignPhase::DoorTransition {
                ref command,
                fade_out_complete,
                ..
            } => {
                !fade_out_complete
                    || command.dest_stage == 0
                    || u16::from(command.dest_stage) == sim.scenario.current_stage
            }
            CampaignPhase::RoomLoading { ref target, .. } => {
                target.stage_id == sim.scenario.current_stage
                    && self
                        .active_manifest
                        .as_ref()
                        .is_some_and(|m| m.stage_id == target.stage_id)
            }
            CampaignPhase::Prologue { .. }
            | CampaignPhase::GameOver
            | CampaignPhase::EndingCredits { .. } => false,
        };
        if !keep_stage_assets_resident {
            return;
        }

        evaluate_stage_room_npcs_into(
            sim.scenario.current_stage,
            &sim.scenario.flags,
            &mut effects.active_npcs,
        );
        let current_room_name =
            if crate::world::outdoor_grid::OutdoorArea::from_stage_id(sim.scenario.current_stage)
                .is_none()
            {
                Some(room_name_for_stage_pos(
                    sim.scenario.current_stage,
                    sim.scenario.player_position.to_array(),
                ))
            } else {
                None
            };
        evaluate_stage_model_props_for_room_into(
            sim.scenario.current_stage,
            &sim.scenario.flags,
            current_room_name,
            &mut effects.active_stage_props,
        );
        if let Some(ref manifest) = self.active_manifest {
            if manifest.stage_id == sim.scenario.current_stage {
                resolve_active_room_pickups_into(
                    &manifest.room_pickups,
                    &sim.scenario.flags,
                    sim.scenario.action_difficulty,
                    manifest.is_outdoor,
                    sim.scenario.player_position.to_array(),
                    &mut effects.active_room_pickups,
                );
            }
        }

        // Stage 38 Toluca Lake rowboat render/lifecycle sync (`sh2pc.exe` `0x0057e5d0`/`0x0057db50`/`0x0057dc70`).
        let boat_phase =
            CampaignBoatTracker::evaluate_phase(sim.scenario.current_stage, &sim.scenario.flags);
        match boat_phase {
            CampaignBoatPhase::Inactive => {
                self.boat_tracker.reset();
            }
            CampaignBoatPhase::ParkedAtPier => {
                self.boat_tracker.rowing_initialized = false;
                effects.boat_state = Some(CampaignBoatRenderState {
                    phase: boat_phase,
                    position_mm: LAKE_BOAT_PIER_PARKED_POS_MM,
                    yaw_rad: LAKE_BOAT_PIER_PARKED_YAW_RAD,
                    pitch_rad: 0.0,
                    roll_rad: 0.0,
                });
            }
            CampaignBoatPhase::Rowing => {
                if !self.boat_tracker.rowing_initialized {
                    self.boat_tracker.rowing_initialized = true;
                    let start_pos = glam::Vec3::from_array(LAKE_BOAT_ROW_START_POS_MM);
                    if sim.rowboat.position == glam::Vec3::ZERO {
                        sim.rowboat = crate::boat::RowboatController::new(
                            start_pos,
                            LAKE_BOAT_ROW_START_YAW_RAD,
                        );
                    }
                }
                effects.boat_state = Some(CampaignBoatRenderState {
                    phase: boat_phase,
                    position_mm: sim.rowboat.position.to_array(),
                    yaw_rad: sim.rowboat.yaw,
                    pitch_rad: sim.rowboat.pitch,
                    roll_rad: sim.rowboat.roll,
                });
            }
            CampaignBoatPhase::ParkedAtHotelDock => {
                self.boat_tracker.rowing_initialized = false;
                effects.boat_state = Some(CampaignBoatRenderState {
                    phase: boat_phase,
                    position_mm: LAKE_BOAT_HOTEL_PARKED_POS_MM,
                    yaw_rad: LAKE_BOAT_HOTEL_PARKED_YAW_RAD,
                    pitch_rad: 0.0,
                    roll_rad: 0.0,
                });
            }
        }
    }
}
