//! Stage-resident NPC, `Model_List` prop, pickup, and Toluca Lake rowboat synchronization.

use crate::simulation::SimulationCore;
use crate::world::resolve_active_room_pickups_into;

use super::super::super::boat_state::{
    apply_boat_water_height, CampaignBoatPhase, CampaignBoatRenderState, CampaignBoatTracker,
    LAKE_BOAT_HOTEL_PARKED_POS_MM, LAKE_BOAT_HOTEL_PARKED_YAW_RAD, LAKE_BOAT_PIER_PARKED_POS_MM,
    LAKE_BOAT_PIER_PARKED_YAW_RAD, LAKE_BOAT_ROW_START_POS_MM, LAKE_BOAT_ROW_START_YAW_RAD,
};
use super::super::super::io::CampaignEffects;
use super::super::super::npc_spawns::evaluate_stage_room_npcs_into;
use super::super::super::prop_transform::sh2ee_floor_clip_pickup_target_y_mm;
use super::super::super::room_name::room_name_for_stage_pos;
use super::super::super::stage_props::evaluate_stage_model_props_for_room_into;
use super::super::super::stage_runtime::evaluate_map_visibility_filter;
use super::super::super::state::CampaignPhase;
use super::super::CampaignOrchestrator;
use crate::events::stagemdl::StageModelTickInput;

/// Bundled arguments for [`CampaignOrchestrator::sync_resident_stage_assets`].
pub(in crate::campaign::orchestrator) struct ResidentStageSyncArgs {
    pub(in crate::campaign::orchestrator) enable_sh2ee_world_fixes: bool,
    pub(in crate::campaign::orchestrator) drama_demo_frame: Option<f32>,
    pub(in crate::campaign::orchestrator) retract_doorway_piston: bool,
    pub(in crate::campaign::orchestrator) drama_demo_dt_secs: Option<f32>,
    pub(in crate::campaign::orchestrator) stage_runtime_ran: bool,
}

impl CampaignOrchestrator {
    /// Runs `StageModelManager::on_room_init` (`sh2pc.exe` `0x00582a97..0x00582b66`) for the
    /// destination stage/room immediately after `connectMain` executes `ConnectStep::RoomInit`.
    pub(in crate::campaign::orchestrator) fn sync_stage_models_for_room_init(
        &mut self,
        sim: &mut SimulationCore,
    ) {
        let mut numeric_room = room_name_for_stage_pos(
            sim.scenario.current_stage,
            sim.scenario.player_position.to_array(),
        );
        if numeric_room == 0 {
            numeric_room = crate::fog::room_id_from_stage_code(&sim.scenario.current_room) as u16;
        }
        self.stage_models.on_room_init(
            sim.scenario.current_stage,
            numeric_room,
            &mut sim.scenario.flags,
        );
    }

    /// Keeps stage-resident NPCs (`EvRoomInit` `CharaSet` `0x0048f810`), `Model_List` props
    /// (`ConnectCharaWorkAdminOut` `0x001cafe0`), uncollected room pickups, `stagemdl.c` animated
    /// stage models + `FUN_0047d260` room translations (frozen at `dt = 0.0` outside
    /// `ActiveGameplay`), and Stage 38 Toluca Lake rowboat state synchronized across active phases
    /// (`SLUS_202.28` `PlayableMain` `0x0020b3c0`).
    pub(in crate::campaign::orchestrator) fn sync_resident_stage_assets(
        &mut self,
        sim: &mut SimulationCore,
        args: ResidentStageSyncArgs,
        effects: &mut CampaignEffects,
    ) {
        let ResidentStageSyncArgs {
            enable_sh2ee_world_fixes,
            drama_demo_frame,
            retract_doorway_piston,
            drama_demo_dt_secs,
            stage_runtime_ran,
        } = args;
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
                if enable_sh2ee_world_fixes {
                    for pickup in &mut effects.active_room_pickups {
                        if let Some(target_y) = sh2ee_floor_clip_pickup_target_y_mm(
                            sim.scenario.current_stage,
                            pickup.flag_id,
                            pickup.chr_id,
                            pickup.position_mm[1],
                            true,
                        ) {
                            pickup.position_mm[1] = target_y;
                        }
                    }
                }
            }
        }

        // Preserve frozen `active_stage_models` (`b_ell.mdl`, `cub.mdl`, `fan.mdl`, etc.) and
        // `room_translations` (`FUN_0047d260`, e.g. `ps67..=ps69` at `-45600.0 mm`) across all
        // resident fade/overlay phases without advancing animations, RNG, audio, or flags.
        if !stage_runtime_ran {
            let mut numeric_room = current_room_name.unwrap_or_else(|| {
                room_name_for_stage_pos(
                    sim.scenario.current_stage,
                    sim.scenario.player_position.to_array(),
                )
            });
            if numeric_room == 0 {
                numeric_room =
                    crate::fog::room_id_from_stage_code(&sim.scenario.current_room) as u16;
            }
            let camera_eye_mm = sim.active_camera_snapshot(1.0).eye.to_array();
            // Advance Stage 35 (`cda.mdl` pistons) live during `DramaDemo` while keeping all
            // other stages/phases strictly frozen (`dt_secs = 0.0`, cloned `StageModelManager`)
            // so zero non-Stage-35 RNG, audio, or flags mutate outside `ActiveGameplay` (`SH2-474`).
            let advance_stage35_in_demo = matches!(self.phase, CampaignPhase::DramaDemo { .. })
                && sim.scenario.current_stage == 35
                && drama_demo_dt_secs.is_some_and(|d| d > 0.0);
            let mdl_input = StageModelTickInput {
                stage_id: sim.scenario.current_stage,
                dt_secs: if advance_stage35_in_demo {
                    drama_demo_dt_secs.unwrap_or(0.0)
                } else {
                    0.0
                },
                flags: &sim.scenario.flags,
                enable_sh2ee_fixes: enable_sh2ee_world_fixes,
                sixty_fps_mode: true,
                room_id: Some(numeric_room),
                camera_pos_mm: Some(camera_eye_mm),
                player_pos_mm: Some(sim.scenario.player_position.to_array()),
                retract_doorway_piston,
            };
            let mdl_out = if advance_stage35_in_demo {
                self.stage_models.tick(&mdl_input)
            } else {
                let mut frozen_models = self.stage_models.clone();
                frozen_models.tick(&mdl_input)
            };
            effects.active_stage_models = mdl_out.instances;
            effects.room_translations = mdl_out.room_translations;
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
                    position_mm: apply_boat_water_height(
                        LAKE_BOAT_PIER_PARKED_POS_MM,
                        crate::boat::BOAT_WATER_BASE_OFFSET_PC,
                    ),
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
                    position_mm: apply_boat_water_height(
                        LAKE_BOAT_HOTEL_PARKED_POS_MM,
                        crate::boat::BOAT_WATER_BASE_OFFSET_PC,
                    ),
                    yaw_rad: LAKE_BOAT_HOTEL_PARKED_YAW_RAD,
                    pitch_rad: 0.0,
                    roll_rad: 0.0,
                });
            }
        }

        // Preserve `.map` `geo_id` display-control visibility filtering across resident
        // non-gameplay phases (`DramaDemo`, `OverlayMenu`, save fades) matching `sh2pc.exe`
        // `EvDispControlModelExec` (`0x004a2f60`) -> `SetDispOnOffMask` (`0x005b4760`) so
        // mutually-exclusive coplanar `geo_id` variants (e.g. Room 208 `ap42` TV-off/TV-on walls
        // during `kao.dds`) never render simultaneously (`SH2-362`).
        if effects.map_visibility_filter.is_none() {
            let mut numeric_room = current_room_name.unwrap_or_else(|| {
                room_name_for_stage_pos(
                    sim.scenario.current_stage,
                    sim.scenario.player_position.to_array(),
                )
            });
            if numeric_room == 0 {
                numeric_room =
                    crate::fog::room_id_from_stage_code(&sim.scenario.current_room) as u16;
            }
            let cutscene_id = match self.phase {
                CampaignPhase::DramaDemo { demo_no, .. } => demo_no as u16,
                _ => 0,
            };
            let cutscene_frame = drama_demo_frame.unwrap_or(0.0);
            effects.map_visibility_filter = evaluate_map_visibility_filter(
                sim,
                &mut self.stage_parts,
                sim.scenario.current_stage,
                numeric_room,
                cutscene_id,
                cutscene_frame,
                0.0,
                enable_sh2ee_world_fixes,
                &[],
            );
        }
    }
}
