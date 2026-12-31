//! Seamless warm-cache doorway transition hook on [`CampaignOrchestrator`] (`SH2-515`).

use crate::simulation::SimulationCore;

use super::super::io::CampaignEffects;
use super::super::room_name::room_name_for_stage_pos;
use super::super::stage_hooks::eval_room_init_hook;
use super::super::stage_loader::resolve_stage_manifest;
use super::super::state::{CampaignPhase, ScreenFadeState};
use super::CampaignOrchestrator;
use crate::events::engine::StageTransitionCommand;
use crate::fog::room_id_from_stage_code;

impl CampaignOrchestrator {
    /// Completes an already-preloaded intra-stage `EventExecMove` (`rslt == 4`) transition
    /// seamlessly without fading to black or activating `NowLoadingEnable` (`SH2-515`).
    ///
    /// Preserves every retail `Event_List` and `connectMain` (`0x0020bf80`) side-effect:
    /// - `event_exec_move_step3` (`0x0048df82`): stops `ev_open_se`, plays `ev_close_se` at
    ///   `se_pos`, unlocks `EventEngine` back to `Idle`.
    /// - `event_camera.reset_for_room_init()` (`0x0020be10` -> `vcInitCamera`).
    /// - `sim.apply_stage_transition(...)` (player snap + `.cam` switch).
    /// - `eval_room_init_hook(...)` + `stage_audio.on_stage_or_room_enter(...)` (BGM/SFX hooks).
    /// - Updates `active_manifest`, leaves `self.fade` clear (`alpha = 0.0`), unlocks player, and
    ///   returns to [`CampaignPhase::ActiveGameplay`].
    ///
    /// Returns `false` without mutating state unless currently in an active `DoorTransition`
    /// with `!fade_out_complete` for an intra-stage move.
    pub fn try_complete_seamless_door_transition(
        &mut self,
        sim: &mut SimulationCore,
        command: &StageTransitionCommand,
        target_room_id: &str,
        prefer_sh2ee: bool,
        effects: &mut CampaignEffects,
    ) -> bool {
        let target_stage = if command.dest_stage != 0 {
            u16::from(command.dest_stage)
        } else {
            sim.scenario.current_stage
        };
        if target_stage != sim.scenario.current_stage {
            return false;
        }
        if !matches!(
            self.phase,
            CampaignPhase::DoorTransition {
                fade_out_complete: false,
                ..
            }
        ) {
            return false;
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

        if let Some(move_effects) = self.event_engine.complete_seamless_move() {
            effects
                .stop_sound_effects
                .extend(move_effects.stop_sound_effects);
            effects
                .positional_sounds
                .extend(move_effects.positional_sounds);
        }

        self.stage_models
            .on_room_init(manifest.stage_id, numeric_room, &mut sim.scenario.flags);
        self.active_manifest = Some(manifest);
        self.fade = ScreenFadeState::new_clear();
        self.player_locked = false;
        self.phase = CampaignPhase::ActiveGameplay;
        effects.bgm_stage_id = Some(u32::from(target_stage));
        effects.hide_loading_screen = true;
        effects.fade_alpha = 0.0;
        effects.allow_gameplay_sim = true;
        true
    }
}
