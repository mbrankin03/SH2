//! Step-based Stage Program Runner (`ev_prog` / `EventExecProgram`).

mod tick;

use crate::cutaway::CutawayOverlayEngine;
use crate::endings::MainEndingKind;
use crate::inventory::InventoryManager;

use super::{EventFlags, PuzzleState};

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
    /// Item ID that triggered this program (`EventListElement(ev_p, 10)` in `SLUS_202.28`
    /// `EventCheck` `0x001a8330` / `sh2pc.exe` `0x0048e2d8`), if started by an item trigger.
    pub triggered_item_id: Option<u8>,
    /// `true` when `EventEngine::step` already removed `triggered_item_id` (`consume_item == 1`)
    /// before starting this program (`SH2-352`).
    pub triggered_item_consumed: bool,
    /// Saved player `(pos_mm, yaw_rad)` restored on exit by 3D closeup puzzles such as
    /// `EvProgControlCube` (`sh2pc.exe` `0x00581d69..0x00581d9e`, `0x00582408..0x00582431`, `SH2-521`).
    pub saved_player_pose: Option<([f32; 3], f32)>,
}

impl ProgContext {
    pub fn new(stage: u8, prog_no: u8, completion_flag: u16) -> Self {
        Self::new_with_item(stage, prog_no, completion_flag, None, false)
    }

    /// Creates a new program context recording any item trigger metadata latched by
    /// `EventEngine::step` (`SLUS_202.28` `0x001a8330` / `sh2pc.exe` `0x0048e2d8`).
    pub fn new_with_item(
        stage: u8,
        prog_no: u8,
        completion_flag: u16,
        triggered_item_id: Option<u8>,
        triggered_item_consumed: bool,
    ) -> Self {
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
            triggered_item_id,
            triggered_item_consumed,
            saved_player_pose: None,
        }
    }

    /// Returns `true` if `item_id` was already consumed by `EventEngine::step`
    /// (`consume_item == 1` in `EventCheck` `0x001a8330` / `0x0048e2d8`) before `ev_prog` started.
    #[inline]
    pub const fn was_item_pre_consumed(&self, item_id: u8) -> bool {
        self.triggered_item_consumed && matches!(self.triggered_item_id, Some(id) if id == item_id)
    }

    /// Restores any pre-consumed item back into `inventory` for the duration of `f` so pure
    /// riddle helpers that expect to verify and consume the item via `has_item`/`item_lose` work
    /// seamlessly whether called directly in unit tests or via `EventEngine` (`consume_item == 1`).
    ///
    /// Guarantees the pre-consumed item is never left duplicated if `f` does not consume it.
    pub fn with_pre_consumed_item<R>(
        &mut self,
        inventory: &mut InventoryManager,
        f: impl FnOnce(&mut InventoryManager) -> R,
    ) -> R {
        let restored = if self.triggered_item_consumed {
            self.triggered_item_consumed = false;
            self.triggered_item_id.map(|id| {
                inventory.restore_consumed_item(id);
                let is_combo = (crate::inventory::FIRST_COMBO_ITEM_ID
                    ..=crate::inventory::LAST_COMBO_ITEM_ID)
                    .contains(&id);
                (id, is_combo, inventory.count(id))
            })
        } else {
            None
        };
        let res = f(inventory);
        if let Some((id, is_combo, count_after_restore)) = restored {
            // If `f` did not consume the temporarily restored item/combo, remove it again so
            // `EventCheck`'s `consume_item == 1` removal stays 1:1 with retail without double-
            // consuming stackable items when the player carries >= 2 units.
            let still_unconsumed = if is_combo {
                inventory.owns_combo_parts(id)
            } else {
                inventory.count(id) >= count_after_restore
            };
            if still_unconsumed {
                inventory.item_lose(id);
            }
        }
        res
    }

    /// Transfers any pre-consumed item (or virtual combo `86..=96`) back into `inventory` once
    /// (clearing `triggered_item_consumed`) for interactive multi-step puzzle screens (e.g. Music
    /// Box, Prison Scaffold, BFW Gravestone) where the puzzle UI itself consumes on placement and
    /// returns unplaced items on cancel.
    pub fn restore_pre_consumed_item_for_puzzle(&mut self, inventory: &mut InventoryManager) {
        if self.triggered_item_consumed {
            self.triggered_item_consumed = false;
            if let Some(id) = self.triggered_item_id {
                inventory.restore_consumed_item(id);
            }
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
    /// Currently displayed `common_msg_<lang>.mes` index (`fontMessageNum(&common_msg, id)`).
    active_common_message_id: Option<u16>,
    /// Active `fontSetMes(0..=9, str)` (`0x001b9850`) substitution strings for `0xFFE0..=0xFFE9`.
    message_var_slots: [Option<String>; 10],
    /// Sound effects queued during the current frame (`p_se`).
    sound_effects: Vec<u32>,
    /// Looping 2D SE starts `(se_id, initial_volume)` queued during the current frame (`SH2-369`).
    looping_se_starts: Vec<(u32, f32)>,
    /// Live looping 2D SE volume updates `(se_id, volume)` queued during the current frame (`SH2-369`).
    looping_se_volumes: Vec<(u32, f32)>,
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
    /// Area Map sheet ID requested by a stage program (`sh2pc.exe` `FUN_0049c580` `0x0049c580`
    /// + `FUN_0049e060` `0x0049e060`, e.g., Stage 2 `ev_prog[4]` `0x005a1830` -> `map_id = 2`).
    open_map_id: Option<u8>,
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
    /// Pause/Restart signal (`shCharacterAnimePause` / `shCharacterAnimeRestart`) emitted by
    /// `EvSubItemGetAndAnim` (`0x001ac470` / `0x004a2440`).
    pending_player_anim_signal: Option<super::engine::PlayerAnimSignal>,
    /// Live player Y & crouch-pickup animation completion telemetry supplied by `SimulationCore`.
    pickup_anim_ctx: super::stage_programs::PickupAnimContext,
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
    /// Pending scripted player damage & knockback (`FUN_00545330` `0x00545330`).
    pending_scripted_player_damage: Option<crate::campaign::ScriptedPlayerDamage>,
    /// Pending retail PC `DAT_0079b830` (`can_quicksave`) lock/unlock write.
    pending_set_can_quicksave: Option<bool>,
}

impl StageProgramRunner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts stage program `(stage, prog_no)` with `completion_flag` (`rslt1 & 0x3fff`).
    pub fn start(&mut self, stage: u8, prog_no: u8, completion_flag: u16) {
        self.start_with_item(stage, prog_no, completion_flag, None, false);
    }

    /// Starts stage program `(stage, prog_no)` with `completion_flag` (`rslt1 & 0x3fff`) and
    /// item-trigger metadata from `EventEngine::step` (`SLUS_202.28` `0x001a8330`).
    pub fn start_with_item(
        &mut self,
        stage: u8,
        prog_no: u8,
        completion_flag: u16,
        triggered_item_id: Option<u8>,
        triggered_item_consumed: bool,
    ) {
        self.active = Some(ProgContext::new_with_item(
            stage,
            prog_no,
            completion_flag,
            triggered_item_id,
            triggered_item_consumed,
        ));
        self.active_message_id = None;
        self.active_common_message_id = None;
        self.message_var_slots = Default::default();
        self.sound_effects.clear();
        self.looping_se_starts.clear();
        self.looping_se_volumes.clear();
        self.stop_sound_effects.clear();
        self.positional_sound_effects.clear();
        self.requested_demo = None;
        self.requested_demo_id = None;
        self.requested_demo_post_pose = None;
        self.open_save_point_id = None;
        self.open_map_id = None;
        self.pending_walkback_delta = None;
        self.pending_player_teleport = None;
        self.pending_event_move_target = None;
        self.pending_camera_override = None;
        self.scripted_enemy_spawns.clear();
        self.scripted_enemy_despawns.clear();
        self.event_move_finished = false;
        self.pending_enable_flashlight = None;
        self.pending_player_pickup_anim = None;
        self.pending_player_anim_signal = None;
        self.pending_deleted_item_model = None;
        self.pending_enemy_wake_kind = None;
        self.pending_apply_roof_ph_push = false;
        self.pending_scripted_player_damage = None;
        self.pending_set_can_quicksave = None;
    }

    /// Aborts any running stage program and hides any active cutaway still.
    pub fn abort(&mut self, overlay: &mut CutawayOverlayEngine, flags: &EventFlags) {
        self.active = None;
        self.active_message_id = None;
        self.active_common_message_id = None;
        self.message_var_slots = Default::default();
        self.looping_se_starts.clear();
        self.looping_se_volumes.clear();
        self.stop_sound_effects.clear();
        self.positional_sound_effects.clear();
        self.open_save_point_id = None;
        self.open_map_id = None;
        self.pending_walkback_delta = None;
        self.pending_player_teleport = None;
        self.pending_event_move_target = None;
        self.pending_camera_override = None;
        self.scripted_enemy_spawns.clear();
        self.scripted_enemy_despawns.clear();
        self.event_move_finished = false;
        self.pending_enable_flashlight = None;
        self.pending_player_pickup_anim = None;
        self.pending_player_anim_signal = None;
        self.pending_deleted_item_model = None;
        self.pending_enemy_wake_kind = None;
        self.pending_apply_roof_ph_push = false;
        self.pending_scripted_player_damage = None;
        self.pending_set_can_quicksave = None;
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

    /// Returns the currently open `common_msg_<lang>.mes` ID, if any.
    pub fn active_common_message_id(&self) -> Option<u16> {
        self.active_common_message_id
    }

    /// Returns the current `fontSetMes(0..=9, str)` (`0x001b9850`) substitution slots.
    pub fn message_var_slots(&self) -> &[Option<String>; 10] {
        &self.message_var_slots
    }

    /// Returns the sound effects triggered during the last `tick`.
    pub fn sound_effects(&self) -> &[u32] {
        &self.sound_effects
    }

    /// Returns looping 2D SE starts `(se_id, initial_volume)` queued during the last `tick`.
    pub fn looping_se_starts(&self) -> &[(u32, f32)] {
        &self.looping_se_starts
    }

    /// Returns looping 2D SE volume updates `(se_id, volume)` queued during the last `tick`.
    pub fn looping_se_volumes(&self) -> &[(u32, f32)] {
        &self.looping_se_volumes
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

    /// Consumes and returns any Area Map sheet ID requested by a stage program (`FUN_0049c580`
    /// `0x0049c580` + `FUN_0049e060` `0x0049e060`).
    pub fn take_open_map_id(&mut self) -> Option<u8> {
        self.open_map_id.take()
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

    /// Consumes and returns any pause/restart animation signal (`shCharacterAnimePause` /
    /// `shCharacterAnimeRestart`) emitted by `EvSubItemGetAndAnim`.
    pub fn take_player_anim_signal(&mut self) -> Option<super::engine::PlayerAnimSignal> {
        self.pending_player_anim_signal.take()
    }

    /// Updates live player Y and crouch-pickup animation frame state from `SimulationCore`
    /// (`EvSubItemGetAndAnim` `0x001ac470` / `0x004a2440`).
    pub fn set_pickup_anim_context(&mut self, ctx: super::stage_programs::PickupAnimContext) {
        self.pickup_anim_ctx = ctx;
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

    /// Consumes and returns any pending scripted player damage & knockback (`FUN_00545330`).
    pub fn take_scripted_player_damage(&mut self) -> Option<crate::campaign::ScriptedPlayerDamage> {
        self.pending_scripted_player_damage.take()
    }

    /// Consumes and returns any pending retail PC `DAT_0079b830` (`can_quicksave`) lock/unlock write.
    pub fn take_set_can_quicksave(&mut self) -> Option<bool> {
        self.pending_set_can_quicksave.take()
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
}
