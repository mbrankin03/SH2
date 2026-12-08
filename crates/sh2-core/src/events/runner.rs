//! Step-based Stage Program Runner (`ev_prog` / `EventExecProgram`).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::{EndingPointTracker, MainEndingKind, PlayingInfo};
use crate::inventory::InventoryManager;
use crate::world::MultiFloorElevatorPanel;

use super::{riddle_level_index, EventFlags, PuzzleState};

/// Execution context for a running stage program (`Prog` in `prog_int.h`).
#[derive(Debug, Clone)]
pub struct ProgContext {
    /// Stage number (`2..=58`).
    pub stage: u8,
    /// Program index in the stage's `ev_prog` table (`1..`).
    pub prog_no: u8,
    /// Completion flag (`rslt1 & 0x3fff`) set when the program finishes with `flag_set == true`.
    pub completion_flag: u16,
    /// `ev_prog_flag_set` (`0x1f7d554`): cleared by inspection programs that should not set `completion_flag`.
    pub flag_set: bool,
    /// `JmsEventMode(jms, 1)`: whether player movement/control is locked by the running program.
    pub locked: bool,
    /// Primary coroutine step (`ev_p_step` at `0x1f7d548`).
    pub step: i32,
    /// Sub-step within the current operation (`ev_s_step` at `0x1f7d544`).
    pub sub: i32,
    /// Elapsed timer in seconds (`0x1f7d564`).
    pub timer: f32,
    /// Last question/choice answer (`0` = Yes / first choice).
    pub answer: i32,
    /// Per-program scratch registers (`work[4]`).
    pub work: [i32; 4],
}

impl ProgContext {
    pub fn new(stage: u8, prog_no: u8, completion_flag: u16) -> Self {
        Self {
            stage,
            prog_no,
            completion_flag,
            flag_set: true,
            locked: false,
            step: 0,
            sub: 0,
            timer: 0.0,
            answer: 0,
            work: [0; 4],
        }
    }
}

/// Step-based stage program runner (`EventExecProgram`) coordinating `ProgContext`, `EventFlags`,
/// `PuzzleState`, `InventoryManager`, and `CutawayOverlayEngine`.
#[derive(Debug, Clone, Default)]
pub struct StageProgramRunner {
    /// Currently running stage program context, if any.
    active: Option<ProgContext>,
    /// Currently displayed stage message ID (`-1` if none).
    active_message_id: Option<i32>,
    /// Active `fontSetMes(0..=9, str)` (`0x001b9850`) substitution strings for `0xFFE0..=0xFFE9`.
    message_var_slots: [Option<String>; 10],
    /// Sound effects queued during the current frame (`p_se`).
    sound_effects: Vec<u32>,
    /// Sound effects requested to stop during the current frame (`SeStop`, e.g. `0x4268`).
    stop_sound_effects: Vec<u32>,
    /// 3D positional sound effects queued during the current frame (`SeCallPos`, e.g. `0x426b`).
    positional_sound_effects: Vec<(u32, [f32; 3])>,
    /// Cutscene demo ID requested by `p_demo`, if any.
    requested_demo: Option<u32>,
    /// Optional catalog short ID paired with `requested_demo` to disambiguate variants sharing a
    /// retail `demo_no` (e.g. `demo_no = 4` -> `"haka_agl_h"` vs `"haka_agl_i"`).
    requested_demo_id: Option<&'static str>,
    /// Optional post-cutscene `(pos_mm, yaw_rad)` paired with `requested_demo`.
    requested_demo_post_pose: Option<([f32; 3], f32)>,
    /// Save point ID requested to open the Save Menu (`SavePointSet` + `mode = 9`, e.g. Stage 4 Well `2`).
    open_save_point_id: Option<u16>,
    /// Sub-scenario / main game ending bit triggered by `p_game_end`, if any.
    triggered_ending: Option<u8>,
    /// Main ending selected by `EvProgEndingJudge` (`Stage 44 #6`, `0x00576490`), if evaluated.
    evaluated_main_ending: Option<MainEndingKind>,
    /// Auto-walk displacement delta `[dx, dy, dz]` in PS2 mm requested by boundary warning
    /// programs (`0x005a0cb0` `-500.0 mm` Z, `0x005a0de0` `-500.0 mm` X, `0x0059d720` `+500.0 mm` X,
    /// `0x00592550` `+500.0 mm` Z via `PlayerEventMove` `0x0053b3c0`).
    pending_walkback_delta: Option<[f32; 3]>,
    /// Immediate player pose teleport `([x, y, z], yaw_rad)` (`CharaSetPos` `0x005396c0`), e.g.
    /// Stage 5 `ev_prog[3]` (`0x0059d37b` / `0x0059d5dc` / `0x0059d6ac`).
    pending_player_teleport: Option<([f32; 3], f32)>,
    /// Absolute world-space `PlayerEventMove` target `[x, y, z]` (`0x0053b3c0`), e.g. Stage 5
    /// `ev_prog[3]` (`0x0059d3ce` `[3144.163, 0.0, -38703.02]`).
    pending_event_move_target: Option<[f32; 3]>,
    /// Scripted camera lock/release command (`vcSetEventCamParamRefView` `0x0051d280` /
    /// `vcReturnPreAutoCamWork` `0x0051d520`), e.g. Stage 5 `ev_prog[3]` (`0x0059d3bc`).
    pending_camera_override: Option<super::CameraOverrideCommand>,
    /// Scripted event-actor spawns queued during the current frame (`CharaWorkCreate`
    /// `SLUS_202.28` `0x001cc350` / `sh2pc.exe` `FUN_0048f810`, e.g. Stage 5 `ev_prog[3]`
    /// `0x0059d4e3`).
    scripted_enemy_spawns: Vec<crate::campaign::ScriptedEnemySpawn>,
    /// Scripted event-actor despawns queued during the current frame (`shCharacter_Manage_Delete`
    /// `SLUS_202.28` `0x001c6610` / `sh2pc.exe` `FUN_0053a700`, e.g. Stage 5 `ev_prog[3]`
    /// `0x0059d69b`).
    scripted_enemy_despawns: Vec<crate::campaign::ScriptedEnemyDespawn>,
    /// Latched `PlayerEventMoveIsEnd()` (`0x00283ed0` / `0x0053b6d0`) completion signal delivered
    /// by the campaign/simulation loop so boundary turn-back programs unlock James only after he
    /// has finished turning around and stepping back.
    event_move_finished: bool,
    /// Whether SH2:EE world/puzzle fixes (e.g. `ElevatorCursorColorFix`, `MusicBoxVolume`,
    /// `VHSAudio`) are enabled (`AppConfig::game.enable_sh2ee_world_fixes`).
    enable_sh2ee_world_fixes: bool,
    /// Flashlight switch write (`sh2pc.exe` `0x01f7a806`: `Some(true)` -> ON, `Some(false)` -> OFF),
    /// e.g. Room 205 Flashlight (`Stage 7 #14`, `0x0059b2f0`).
    pending_enable_flashlight: Option<bool>,
    /// Player event pickup animation ID (`0x4e21` crouch / `0x0065` stand) emitted by
    /// `EvSubItemGetAndAnim` (`0x004a2440`).
    pending_player_pickup_anim: Option<u16>,
    /// World pickup sub-character ID (`item_to_chara[id]` at `0x0088fa58`) deleted on item pickup.
    pending_deleted_item_model: Option<i32>,
    /// Enemy wake command `(kind, arg)` emitted by `FUN_004a8be0(kind, arg)` (e.g. `(2, 1)` waking
    /// the dormant Room 205 Mannequin in Stage 7 #14 `0x0059b2f0`).
    pending_enemy_wake_kind: Option<(u8, u8)>,
    /// Persistent Lakeview Hotel 2F Employee Elevator cupboard stackable counts (`0x01f7adc0`).
    hotel_cupboard: super::stages_act2::ElevatorCupboardState,
    /// Active Director's Cut UFO Ending 35-slide comic player (`Stage 42 #5` `EvProgUfoMado` `0x00578c30`).
    ufo_slideshow: Option<crate::endings::UfoSlideShowPlayer>,
    /// Stage 21 `#3` (`EvProgTriheadOnRoof` `0x0058cad0`): pending roof push HP drop.
    pending_apply_roof_ph_push: bool,
}

impl StageProgramRunner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts stage program `(stage, prog_no)` with `completion_flag` (`rslt1 & 0x3fff`).
    pub fn start(&mut self, stage: u8, prog_no: u8, completion_flag: u16) {
        self.active = Some(ProgContext::new(stage, prog_no, completion_flag));
        self.active_message_id = None;
        self.message_var_slots = Default::default();
        self.sound_effects.clear();
        self.stop_sound_effects.clear();
        self.positional_sound_effects.clear();
        self.requested_demo = None;
        self.requested_demo_id = None;
        self.requested_demo_post_pose = None;
        self.open_save_point_id = None;
        self.pending_walkback_delta = None;
        self.pending_player_teleport = None;
        self.pending_event_move_target = None;
        self.pending_camera_override = None;
        self.scripted_enemy_spawns.clear();
        self.scripted_enemy_despawns.clear();
        self.event_move_finished = false;
        self.pending_enable_flashlight = None;
        self.pending_player_pickup_anim = None;
        self.pending_deleted_item_model = None;
        self.pending_enemy_wake_kind = None;
        self.pending_apply_roof_ph_push = false;
    }

    /// Aborts any running stage program and hides any active cutaway still.
    pub fn abort(&mut self, overlay: &mut CutawayOverlayEngine, flags: &EventFlags) {
        self.active = None;
        self.active_message_id = None;
        self.message_var_slots = Default::default();
        self.stop_sound_effects.clear();
        self.positional_sound_effects.clear();
        self.open_save_point_id = None;
        self.pending_walkback_delta = None;
        self.pending_player_teleport = None;
        self.pending_event_move_target = None;
        self.pending_camera_override = None;
        self.scripted_enemy_spawns.clear();
        self.scripted_enemy_despawns.clear();
        self.event_move_finished = false;
        self.pending_enable_flashlight = None;
        self.pending_player_pickup_anim = None;
        self.pending_deleted_item_model = None;
        self.pending_enemy_wake_kind = None;
        self.pending_apply_roof_ph_push = false;
        overlay.set_picture(None, flags);
    }

    /// Returns `true` if a stage program is currently executing.
    pub fn is_running(&self) -> bool {
        self.active.is_some()
    }

    /// Returns `true` if the player is locked (`JmsEventMode(jms, 1)`) by the active program.
    pub fn is_player_locked(&self) -> bool {
        self.active.as_ref().is_some_and(|p| p.locked)
    }

    /// Configures whether SH2:EE world/puzzle fixes (`ElevatorCursorColorFix`, `MusicBoxVolume`,
    /// `VHSAudio`) are enabled when stage programs run (`SH2-254`).
    pub fn set_sh2ee_world_fixes(&mut self, enabled: bool) {
        self.enable_sh2ee_world_fixes = enabled;
    }

    /// Returns a read-only [`super::stage_programs::ActivePuzzleHudSnapshot`] when an interactive
    /// puzzle stage program is currently active (`SH2-254`).
    #[must_use]
    pub fn active_puzzle_hud(
        &self,
        flags: &EventFlags,
        puzzle: &PuzzleState,
        inventory: &InventoryManager,
    ) -> Option<super::stage_programs::ActivePuzzleHudSnapshot> {
        let p = self.active.as_ref()?;
        super::stage_programs::build_active_puzzle_hud(p, flags, puzzle, inventory)
    }

    /// Returns a reference to the active `ProgContext`, if any.
    pub fn context(&self) -> Option<&ProgContext> {
        self.active.as_ref()
    }

    /// Returns the currently open stage message ID, if any.
    pub fn active_message_id(&self) -> Option<i32> {
        self.active_message_id
    }

    /// Returns the current `fontSetMes(0..=9, str)` (`0x001b9850`) substitution slots.
    pub fn message_var_slots(&self) -> &[Option<String>; 10] {
        &self.message_var_slots
    }

    /// Returns the sound effects triggered during the last `tick`.
    pub fn sound_effects(&self) -> &[u32] {
        &self.sound_effects
    }

    /// Returns sound effect IDs requested to stop (`SeStop`) during the last `tick`.
    pub fn stop_sound_effects(&self) -> &[u32] {
        &self.stop_sound_effects
    }

    /// Returns 3D positional sound effects `(se_id, pos_mm)` triggered during the last `tick`.
    pub fn positional_sound_effects(&self) -> &[(u32, [f32; 3])] {
        &self.positional_sound_effects
    }

    /// Consumes and returns any save point ID requesting the Save Menu (`SavePointSet` + `mode = 9`).
    pub fn take_open_save_point_id(&mut self) -> Option<u16> {
        self.open_save_point_id.take()
    }

    /// Returns any ending triggered by `p_game_end`.
    pub fn triggered_ending(&self) -> Option<u8> {
        self.triggered_ending
    }

    /// Consumes and returns any cutscene demo ID requested by `p_demo`.
    pub fn take_requested_demo(&mut self) -> Option<u32> {
        self.requested_demo.take()
    }

    /// Consumes and returns any catalog short ID paired with `requested_demo`.
    pub fn take_requested_demo_id(&mut self) -> Option<&'static str> {
        self.requested_demo_id.take()
    }

    /// Consumes and returns any post-cutscene `(pos_mm, yaw_rad)` paired with `requested_demo`.
    pub fn take_requested_demo_post_pose(&mut self) -> Option<([f32; 3], f32)> {
        self.requested_demo_post_pose.take()
    }

    /// Consumes and returns any ending bit triggered by `p_game_end`.
    pub fn take_triggered_ending(&mut self) -> Option<u8> {
        self.triggered_ending.take()
    }

    /// Returns the main ending evaluated by `EvProgEndingJudge` (`Stage 44 #6`, `0x00576490`).
    pub fn evaluated_main_ending(&self) -> Option<MainEndingKind> {
        self.evaluated_main_ending
    }

    /// Returns the active UFO Ending 35-slide slideshow player (`Stage 42 #5` `EvProgUfoMado`), if running.
    #[must_use]
    pub fn ufo_slideshow(&self) -> Option<&crate::endings::UfoSlideShowPlayer> {
        self.ufo_slideshow.as_ref()
    }

    /// Consumes and returns any auto-walk displacement delta `[dx, dy, dz]` in PS2 mm emitted by
    /// boundary warning programs (`0x005a0cb0`, `0x005a0de0`, `0x0059d720`, `0x00592550`).
    pub fn take_walkback_delta(&mut self) -> Option<[f32; 3]> {
        self.pending_walkback_delta.take()
    }

    /// Consumes and returns any immediate `CharaSetPos` (`0x005396c0`) player teleport `([x, y, z], yaw_rad)`.
    pub fn take_player_teleport(&mut self) -> Option<([f32; 3], f32)> {
        self.pending_player_teleport.take()
    }

    /// Consumes and returns any absolute `PlayerEventMove` (`0x0053b3c0`) world target `[x, y, z]`.
    pub fn take_event_move_target(&mut self) -> Option<[f32; 3]> {
        self.pending_event_move_target.take()
    }

    /// Consumes and returns any scripted camera override command (`0x0051d280` / `0x0051d520`).
    pub fn take_camera_override(&mut self) -> Option<super::CameraOverrideCommand> {
        self.pending_camera_override.take()
    }

    /// Consumes and returns any flashlight switch write (`sh2pc.exe` `0x01f7a806`).
    pub fn take_enable_flashlight(&mut self) -> Option<bool> {
        self.pending_enable_flashlight.take()
    }

    /// Consumes and returns any player event pickup animation ID (`0x4e21` / `0x0065`).
    pub fn take_player_pickup_anim(&mut self) -> Option<u16> {
        self.pending_player_pickup_anim.take()
    }

    /// Consumes and returns any deleted world pickup sub-character ID (`item_to_chara[id]`).
    pub fn take_deleted_item_model(&mut self) -> Option<i32> {
        self.pending_deleted_item_model.take()
    }

    /// Consumes and returns any enemy wake command `(kind, arg)` (`FUN_004a8be0`).
    pub fn take_enemy_wake_kind(&mut self) -> Option<(u8, u8)> {
        self.pending_enemy_wake_kind.take()
    }

    /// Consumes and returns whether Stage 21 `#3` (`EvProgTriheadOnRoof`) requested the roof push HP drop.
    pub fn take_apply_roof_ph_push(&mut self) -> bool {
        std::mem::take(&mut self.pending_apply_roof_ph_push)
    }

    /// Returns scripted event-actor spawns emitted during the last `tick` (`CharaWorkCreate`
    /// `0x001cc350` / `sh2pc.exe` `FUN_0048f810`).
    pub fn scripted_enemy_spawns(&self) -> &[crate::campaign::ScriptedEnemySpawn] {
        &self.scripted_enemy_spawns
    }

    /// Returns scripted event-actor despawns emitted during the last `tick`
    /// (`shCharacter_Manage_Delete` `0x001c6610` / `sh2pc.exe` `FUN_0053a700`).
    pub fn scripted_enemy_despawns(&self) -> &[crate::campaign::ScriptedEnemyDespawn] {
        &self.scripted_enemy_despawns
    }

    /// Notifies the active stage program that `PlayerEventMoveIsEnd()` (`0x00283ed0` / `0x0053b6d0`)
    /// has completed so boundary turn-back programs can unlock James (`JmsEventMode(jms, 0)`) and finish.
    pub fn notify_event_move_finished(&mut self) {
        self.event_move_finished = true;
    }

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
            super::stages_act1::act1_stage_descriptor(stage)?
                .ev_prog_addrs
                .get(idx)
                .copied()?
        } else {
            super::stages_act2::stage_table_act2(u16::from(stage))?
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
            let out = super::stage_programs::dispatch_stage_program(
                &mut p,
                down,
                held,
                dt,
                self.active_message_id,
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
            );
            let floor_mask = super::stage_programs::elevator_floor_mask(
                active_elevator.and_then(|slot| slot.as_ref()),
            );
            (out, floor_mask)
        };
        self.active_message_id = out.active_message_id;
        if let Some(slots) = out.message_var_slots {
            self.message_var_slots = slots;
        }
        self.sound_effects.extend(out.sound_effects);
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
        if let Some(chr_id) = out.deleted_item_model {
            self.pending_deleted_item_model = Some(chr_id);
        }
        if let Some(wake) = out.enemy_wake_kind {
            self.pending_enemy_wake_kind = Some(wake);
        }
        if out.apply_roof_ph_push {
            self.pending_apply_roof_ph_push = true;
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
