//! Per-frame stage program dispatch (`tick`, `tick_with_campaign`, and `resolve_ev_prog_va`).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::{EndingPointTracker, PlayingInfo};
use crate::inventory::InventoryManager;
use crate::world::MultiFloorElevatorPanel;

use super::super::{
    riddle_level_index, stage_programs, stages_act1, stages_act2, EventFlags, PuzzleState,
};
use super::StageProgramRunner;

impl StageProgramRunner {
    /// Resolves the retail `sh2pc.exe` `ev_prog` function VA for `(stage, prog_no)` from
    /// `stages_act1::act1_stage_descriptor` (`ev_prog_addrs`) or `stages_act2::stage_table_act2`
    /// (`ev_prog_vas`). Returns `None` if `prog_no == 0` or the entry is null/out-of-bounds.
    #[must_use]
    pub fn resolve_ev_prog_va(stage: u8, prog_no: u8) -> Option<u32> {
        let idx = usize::from(prog_no);
        if idx == 0 {
            return None;
        }
        let va = if stage <= 27 {
            stages_act1::act1_stage_descriptor(stage)?
                .ev_prog_addrs
                .get(idx)
                .copied()?
        } else {
            stages_act2::stage_table_act2(u16::from(stage))?
                .ev_prog_vas
                .get(idx)
                .copied()?
        };
        (va != 0).then_some(va)
    }

    /// Advances the active stage program by one frame (`dt` seconds, `down` newly pressed keys,
    /// `held` currently held keys). Returns `true` while the program continues running, or `false`
    /// when the program finishes (setting `completion_flag` if `flag_set` is still `true`).
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        down: u32,
        held: u32,
        dt: f32,
        flags: &mut EventFlags,
        puzzle: &mut PuzzleState,
        inventory: &mut InventoryManager,
        overlay: &mut CutawayOverlayEngine,
        riddle: RiddleDifficulty,
    ) -> bool {
        self.tick_with_campaign(
            down, held, dt, flags, puzzle, inventory, overlay, riddle, None, None, None,
        )
    }

    /// Advances the active stage program with full campaign context (`PlayingInfo`,
    /// `EndingPointTracker`, and `MultiFloorElevatorPanel` slot) for `EvProgEndingJudge`
    /// (`Stage 44 #6`, `0x00576490`) and multi-floor elevator panels.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with_campaign(
        &mut self,
        down: u32,
        held: u32,
        dt: f32,
        flags: &mut EventFlags,
        puzzle: &mut PuzzleState,
        inventory: &mut InventoryManager,
        overlay: &mut CutawayOverlayEngine,
        riddle: RiddleDifficulty,
        playing_info: Option<&PlayingInfo>,
        ending_tracker: Option<&EndingPointTracker>,
        active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    ) -> bool {
        self.sound_effects.clear();
        self.looping_se_starts.clear();
        self.looping_se_volumes.clear();
        self.stop_sound_effects.clear();
        self.positional_sound_effects.clear();
        self.scripted_enemy_spawns.clear();
        self.scripted_enemy_despawns.clear();
        let Some(mut p) = self.active.take() else {
            return false;
        };

        let event_move_finished = std::mem::take(&mut self.event_move_finished);
        let (out, floor_mask) = {
            let mut active_elevator = active_elevator;
            let out = stage_programs::dispatch_stage_program(
                &mut p,
                down,
                held,
                dt,
                self.active_message_id,
                self.active_common_message_id,
                event_move_finished,
                flags,
                puzzle,
                inventory,
                overlay,
                riddle,
                playing_info,
                ending_tracker,
                active_elevator.as_deref_mut(),
                &mut self.hotel_cupboard,
                &mut self.ufo_slideshow,
                self.enable_sh2ee_world_fixes,
                self.pickup_anim_ctx,
            );
            let floor_mask =
                stage_programs::elevator_floor_mask(active_elevator.and_then(|slot| slot.as_ref()));
            (out, floor_mask)
        };
        self.active_message_id = out.active_message_id;
        self.active_common_message_id = out.active_common_message_id;
        if let Some(slots) = out.message_var_slots {
            self.message_var_slots = slots;
        }
        self.sound_effects.extend(out.sound_effects);
        self.looping_se_starts.extend(out.looping_se_starts);
        self.looping_se_volumes.extend(out.looping_se_volumes);
        self.stop_sound_effects.extend(out.stop_sound_effects);
        self.positional_sound_effects
            .extend(out.positional_sound_effects);
        if let Some(demo_no) = out.requested_demo {
            self.requested_demo = Some(demo_no);
        }
        if let Some(demo_id) = out.requested_demo_id {
            self.requested_demo_id = Some(demo_id);
        }
        if let Some(pose) = out.requested_demo_post_pose {
            self.requested_demo_post_pose = Some(pose);
        }
        if let Some(save_id) = out.open_save_point_id {
            self.open_save_point_id = Some(save_id);
        }
        if let Some(map_id) = out.open_map_id {
            self.open_map_id = Some(map_id);
        }
        if let Some(delta) = out.walkback_delta {
            self.pending_walkback_delta = Some(delta);
        }
        if let Some(tp) = out.player_teleport {
            self.pending_player_teleport = Some(tp);
        }
        if let Some(target) = out.event_move_target {
            self.pending_event_move_target = Some(target);
        }
        if let Some(cam_cmd) = out.camera_override {
            self.pending_camera_override = Some(cam_cmd);
        }
        self.scripted_enemy_spawns.extend(out.scripted_enemy_spawns);
        self.scripted_enemy_despawns
            .extend(out.scripted_enemy_despawns);
        if let Some(ending_bit) = out.triggered_ending {
            self.triggered_ending = Some(ending_bit);
        }
        if let Some(main_ending) = out.evaluated_main_ending {
            self.evaluated_main_ending = Some(main_ending);
        }
        if let Some(on) = out.enable_flashlight {
            self.pending_enable_flashlight = Some(on);
        }
        if let Some(anim) = out.player_pickup_anim {
            self.pending_player_pickup_anim = Some(anim);
        }
        if let Some(sig) = out.player_anim_signal {
            self.pending_player_anim_signal = Some(sig);
        }
        if let Some(chr_id) = out.deleted_item_model {
            self.pending_deleted_item_model = Some(chr_id);
        }
        if let Some(wake) = out.enemy_wake_kind {
            self.pending_enemy_wake_kind = Some(wake);
        }
        if out.apply_roof_ph_push {
            self.pending_apply_roof_ph_push = true;
        }
        if let Some(dmg) = out.scripted_player_damage {
            self.pending_scripted_player_damage = Some(dmg);
        }
        if let Some(allow) = out.set_can_quicksave {
            self.pending_set_can_quicksave = Some(allow);
        }

        if out.finished {
            if p.flag_set && p.completion_flag != 0 {
                flags.set(p.completion_flag as usize, true);
            }
            false
        } else {
            overlay.evaluate_frame(flags, puzzle, riddle_level_index(riddle), floor_mask);
            self.active = Some(p);
            true
        }
    }
}
