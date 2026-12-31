//! Seamless warm-cache doorway transition hook on [`CampaignOrchestrator`] (`SH2-515`).

use crate::events::engine::{
    EventExecMode, EventPositionalSound, PendingSeamlessDoorSe, StageTransitionCommand,
};
use crate::fog::room_id_from_stage_code;
use crate::simulation::SimulationCore;

use super::super::cutscene_handoff::{evaluate_auto_stage_demo, evaluate_auto_stage_fmv};
use super::super::io::CampaignEffects;
use super::super::room_name::room_name_for_stage_pos;
use super::super::stage_hooks::eval_room_init_hook;
use super::super::stage_loader::resolve_stage_manifest;
use super::super::stage_runtime::evaluate_room_fake_spot;
use super::super::state::{CampaignPhase, ScreenFadeState};
use super::step_loop::stage_assets::ResidentStageSyncArgs;
use super::CampaignOrchestrator;

impl CampaignOrchestrator {
    /// Completes an already-preloaded intra-stage `EventExecMove` (`rslt == 4`) transition
    /// seamlessly without fading to black or activating `NowLoadingEnable` (`SH2-515`).
    ///
    /// Preserves every retail `Event_List` and `connectMain` (`0x0020bf80`) side-effect:
    /// - Guards against `evaluate_auto_stage_fmv` / `evaluate_auto_stage_demo` (`connect.rs:231-235`)
    ///   **before** mutating state so auto-triggered cutscenes/FMVs fall back cleanly to the
    ///   standard transition pipeline (and also handles any newly enabled auto FMV/demo after
    ///   `eval_room_init_hook`).
    /// - Resets `EventEngine` back to `Idle` via
    ///   [`crate::events::engine::EventEngine::complete_seamless_move_deferred_se`], returning
    ///   the latched `ev_open_se` / `ev_close_se` cue so `door_se.open` plays cleanly until the
    ///   cross-fade completes instead of being cut off on frame `0` (`sh2pc.exe` `0x0048df82`).
    /// - `event_camera.reset_for_room_init()` (`0x0020be10` -> `vcInitCamera`),
    ///   `sim.apply_stage_transition(...)`, `eval_room_init_hook(...)`,
    ///   `stage_audio.on_stage_or_room_enter(...)`, `sync_stage_models_for_room_init(...)`, and
    ///   `sync_resident_stage_assets(...)` (plus `evaluate_room_fake_spot(...)`), populating
    ///   destination NPCs, props, pickups, stage models, `room_translations`, and
    ///   `map_visibility_filter` so frame `0` never evicts shared residents.
    ///
    /// Returns `None` without mutating state unless currently in an active `DoorTransition`
    /// with `!fade_out_complete`, `ev_m_step == Move && ev_e_step == 3`, an intra-stage target,
    /// and no pre-hook auto FMV/demo trigger.
    pub fn try_complete_seamless_door_transition(
        &mut self,
        sim: &mut SimulationCore,
        command: &StageTransitionCommand,
        target_room_id: &str,
        prefer_sh2ee: bool,
        enable_sh2ee_world_fixes: bool,
        effects: &mut CampaignEffects,
    ) -> Option<PendingSeamlessDoorSe> {
        let target_stage = if command.dest_stage != 0 {
            u16::from(command.dest_stage)
        } else {
            sim.scenario.current_stage
        };
        if target_stage != sim.scenario.current_stage {
            return None;
        }
        if !matches!(
            self.phase,
            CampaignPhase::DoorTransition {
                fade_out_complete: false,
                ..
            }
        ) {
            return None;
        }
        if self.event_engine.step_state.ev_m_step != EventExecMode::Move
            || self.event_engine.step_state.ev_e_step != 3
        {
            return None;
        }
        if evaluate_auto_stage_fmv(target_stage, &sim.scenario.flags, &self.triggered_demos)
            .is_some()
            || evaluate_auto_stage_demo(target_stage, &sim.scenario.flags, &self.triggered_demos)
                .is_some()
        {
            return None;
        }

        let manifest = resolve_stage_manifest(target_stage, Some(target_room_id), false, false);
        self.event_camera.reset_for_room_init();
        let _ = sim.apply_stage_transition(command, Some(&manifest.room_id), prefer_sh2ee);

        let mut numeric_room = room_name_for_stage_pos(manifest.stage_id, command.dest_pos);
        if numeric_room == 0 {
            numeric_room = room_id_from_stage_code(&manifest.room_id) as u16;
        }
        eval_room_init_hook(
            manifest.stage_id,
            numeric_room,
            &mut sim.scenario.flags,
            &mut self.horror_triggers,
            &mut self.rng,
        );
        self.stage_audio.on_stage_or_room_enter(
            manifest.stage_id,
            numeric_room,
            &mut sim.scenario.flags,
            &mut self.horror_triggers,
            &mut self.rng,
            effects,
        );

        let pending_se = self.event_engine.complete_seamless_move_deferred_se()?;
        self.sync_stage_models_for_room_init(sim);
        let dest_room_code = manifest.room_id.clone();
        self.active_manifest = Some(manifest);
        self.fade = ScreenFadeState::new_clear();
        effects.load_room = None;
        effects.bgm_stage_id = Some(u32::from(target_stage));
        effects.hide_loading_screen = true;
        effects.fade_alpha = 0.0;

        // Replace stale source-room resident slices while keeping Frame-N `positional_sounds`
        // (`door_se.open`) and other non-resident event effects intact.
        effects.active_npcs.clear();
        effects.active_stage_props.clear();
        effects.active_room_pickups.clear();
        effects.active_stage_models.clear();
        effects.room_translations.clear();
        effects.map_visibility_filter = None;
        effects.room_fake_spot = evaluate_room_fake_spot(
            target_stage,
            &dest_room_code,
            numeric_room,
            sim.scenario.has_flashlight(),
        );

        if let Some(fmv) =
            evaluate_auto_stage_fmv(target_stage, &sim.scenario.flags, &self.triggered_demos)
        {
            flush_pending_door_se(pending_se, effects);
            self.start_fmv(fmv, effects);
            self.sync_resident_stage_assets(
                sim,
                ResidentStageSyncArgs {
                    enable_sh2ee_world_fixes,
                    drama_demo_frame: None,
                    retract_doorway_piston: false,
                    drama_demo_dt_secs: None,
                    stage_runtime_ran: false,
                },
                effects,
            );
            return Some(PendingSeamlessDoorSe {
                open_se: 0,
                close_se: 0,
                se_pos: [0.0; 3],
            });
        }
        if let Some(demo) =
            evaluate_auto_stage_demo(target_stage, &sim.scenario.flags, &self.triggered_demos)
        {
            flush_pending_door_se(pending_se, effects);
            self.start_drama_demo(demo, effects);
            self.sync_resident_stage_assets(
                sim,
                ResidentStageSyncArgs {
                    enable_sh2ee_world_fixes,
                    drama_demo_frame: None,
                    retract_doorway_piston: false,
                    drama_demo_dt_secs: None,
                    stage_runtime_ran: false,
                },
                effects,
            );
            return Some(PendingSeamlessDoorSe {
                open_se: 0,
                close_se: 0,
                se_pos: [0.0; 3],
            });
        }

        self.player_locked = false;
        self.phase = CampaignPhase::ActiveGameplay;
        effects.allow_gameplay_sim = true;
        self.sync_resident_stage_assets(
            sim,
            ResidentStageSyncArgs {
                enable_sh2ee_world_fixes,
                drama_demo_frame: None,
                retract_doorway_piston: false,
                drama_demo_dt_secs: None,
                stage_runtime_ran: false,
            },
            effects,
        );
        Some(pending_se)
    }
}

fn flush_pending_door_se(pending: PendingSeamlessDoorSe, effects: &mut CampaignEffects) {
    if pending.open_se != 0 {
        effects.stop_sound_effects.push(pending.open_se);
    }
    if pending.close_se != 0 {
        effects.positional_sounds.push(EventPositionalSound {
            se_id: pending.close_se,
            volume: 1.0,
            pos: pending.se_pos,
            channel: 0,
        });
    }
}
