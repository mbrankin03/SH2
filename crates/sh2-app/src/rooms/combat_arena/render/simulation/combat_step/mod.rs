//! Per-tick 60 Hz combat arena stepping, FPS muzzle convergence wiring, damage/blood VFX,
//! and gun ballistic FX emission (`SH2-13`, `SH2-312`).

mod post_tick_fx;
#[cfg(test)]
mod tests;

use crate::state::AppState;

use super::audio::sync_pocket_radio_inputs;

#[cfg(test)]
pub(super) use post_tick_fx::maybe_emit_firearm_ballistic_fx;

/// Returns `false` for actor kinds `0x208` (`PyramidHead`), `0x209` (`TwinPyramidHead`), and
/// `0x421` (hanging meat, handled separately via `pending_meat_impulses`) which suppress hit blood
/// splash in both `SLUS_202.28` `shBattleSetEffectDamage` (`0x00120660`) and retail PC
/// `sh2pc.exe` `FUN_00543500` (`sh2pc_00540000.c:2290-2291`).
#[inline]
pub(crate) const fn species_emits_hit_blood_splash(
    species: sh2_core::ai::creatures::EnemySpecies,
) -> bool {
    !matches!(
        species,
        sh2_core::ai::creatures::EnemySpecies::PyramidHead
            | sh2_core::ai::creatures::EnemySpecies::TwinPyramidHead
    )
}

/// Resolves physical Run / Guard rising-edge (`shPadTrigger`) and held (`shPadPress`) inputs
/// from desktop keyboard (`ShiftLeft`/`ShiftRight`) and gamepad (`Button::West`, PS2 Type 2
/// Square `0x8000`) matching `_DAT_0116db3c` in `SLUS_202.28` `PlayerChectGuardSuccess`
/// (`0x001101d0`) and `DAT_00932ca4` in `sh2pc.exe` `FUN_00534210` (`0x00534210`).
#[inline]
pub(super) fn resolve_guard_inputs(
    key_guard_pressed: bool,
    key_guard_held: bool,
    gamepad_guard_pressed: bool,
    gamepad_guard_held: bool,
) -> (bool, bool) {
    (
        key_guard_pressed || gamepad_guard_pressed,
        key_guard_held || gamepad_guard_held,
    )
}

/// Converts `r2_analog_pressure` into a PS2 `0..=255` melee attack pressure sample **only** when
/// `R2` (`0x80000`) is bound to the `Action` slot (`ps2_bindings.actions[5]`) or Modern FPS aiming
/// remaps `R2 -> Attack` (`modern_fps_r2_is_attack`).
///
/// On standard PS2 Type 1/2/3 (`Action = Cross`, `Aim = R2`), holding `R2` to aim must return
/// `None` so digital face-button taps use the `200 ms` Light/Heavy tap-vs-hold timer instead of
/// synthesizing `255 >= 193` (`0xC0 < pressure`, `sh2pc.exe` `0x005343a0`).
pub(crate) fn resolve_controller_attack_pressure(
    r2_analog_pressure: f32,
    ps2_action_binding_mask: u32,
    modern_fps_r2_is_attack: bool,
) -> Option<u8> {
    const PS2_PAD_R2_MASK: u32 = 0x80000;
    let r2_is_attack = (ps2_action_binding_mask & PS2_PAD_R2_MASK) != 0 || modern_fps_r2_is_attack;
    if r2_is_attack && r2_analog_pressure > 0.0 {
        Some((r2_analog_pressure * 255.0).round().clamp(1.0, 255.0) as u8)
    } else {
        None
    }
}

/// Drains both player (vocal + strike impact) and spatialized enemy SFX emitted on a single
/// 60 Hz combat tick so multi-tick catch-up frames (`ticks_processed >= 2`) never overwrite
/// earlier SFX events (`PlayerCheckSoundUpper` `0x00284fd0` / `sh2pc.exe` `FUN_0054a1d0`).
pub(super) fn drain_tick_combat_sfx(
    arena: &mut sh2_core::combat::CombatArena,
    out_player_sfx: &mut Vec<u32>,
    out_player_vol_sfx: &mut Vec<(u32, f32)>,
    out_enemy_sfx: &mut Vec<sh2_core::ai::EnemySfxEvent>,
) {
    let pending_vol = arena.player.pending_sfx_volume.take();
    if let Some(sfx_id) = arena.player.pending_sfx.take() {
        if let Some(vol) = pending_vol {
            out_player_vol_sfx.push((sfx_id, vol));
        } else {
            out_player_sfx.push(sfx_id);
        }
    }
    if let Some(impact_sfx_id) = arena.player.pending_impact_sfx.take() {
        out_player_sfx.push(impact_sfx_id);
    }
    if !arena.pending_enemy_sfx.is_empty() {
        out_enemy_sfx.append(&mut arena.pending_enemy_sfx);
    }
}

/// Reusable per-step scratch `Vec` buffers for 60 Hz combat arena stepping, audio SFX
/// draining, and post-tick hit/blood VFX dispatch (`SH2-506`).
#[derive(Default)]
pub(crate) struct CombatSimScratch {
    pub triggered_sfx: Vec<u32>,
    pub triggered_vol_sfx: Vec<(u32, f32)>,
    pub triggered_enemy_sfx: Vec<sh2_core::ai::EnemySfxEvent>,
    pub residual_sfx: Vec<u32>,
    pub residual_vol_sfx: Vec<(u32, f32)>,
    pub residual_enemy_sfx: Vec<sh2_core::ai::EnemySfxEvent>,
    pub prev_enemy_states: Vec<(f32, bool)>,
    pub newly_queued_hit_sfx: Vec<(u32, f32)>,
    pub impact_handled_mask: Vec<bool>,
}

impl CombatSimScratch {
    /// Clears all scratch buffers while retaining their heap capacities across 60 Hz ticks.
    pub(crate) fn clear_for_step(&mut self) {
        self.triggered_sfx.clear();
        self.triggered_vol_sfx.clear();
        self.triggered_enemy_sfx.clear();
        self.residual_sfx.clear();
        self.residual_vol_sfx.clear();
        self.residual_enemy_sfx.clear();
        self.prev_enemy_states.clear();
        self.newly_queued_hit_sfx.clear();
        self.impact_handled_mask.clear();
    }
}

/// Chainsaw edge flags drained from a batch of 60 Hz combat arena ticks.
pub(super) struct CombatTickFlags {
    pub chainsaw_attack_started: bool,
    pub chainsaw_hit: bool,
}

pub(super) fn step_combat_arena_ticks(
    state: &mut AppState,
    ticks_processed: u32,
    pad_edges: sh2_core::input::CombatEdgeTriggers,
    scratch: &mut CombatSimScratch,
) -> CombatTickFlags {
    let tick_dt = 1.0 / 60.0;
    let ready_held = state.key_ready_held || state.sim_core.input.state.ready_weapon_pressed;
    let atk_held = state.key_attack_held || state.sim_core.input.state.action_pressed;
    let mut atk_pressed = state.key_attack_pressed
        || pad_edges.action_triggered
        || state.sim_core.input.state.action_triggered;
    state.key_attack_pressed = false;
    let (mut guard_pressed, guard_held) = resolve_guard_inputs(
        state.key_guard_pressed,
        state.key_run_held,
        pad_edges.guard_pressed || state.sim_core.input.state.guard_pressed,
        state.sim_core.input.state.guard_held,
    );
    state.key_guard_pressed = false;
    let mut native_light_pressed = pad_edges.native_light_attack_pressed
        || state.sim_core.input.state.native_light_attack_pressed;
    let mut native_heavy_pressed = pad_edges.native_heavy_attack_pressed
        || state.sim_core.input.state.native_heavy_attack_pressed;
    let mut struggle_presses = state.struggle_button_press_count;
    state.struggle_button_press_count = 0;
    let mut flags = CombatTickFlags {
        chainsaw_attack_started: false,
        chainsaw_hit: false,
    };

    sync_pocket_radio_inputs(state, false);
    for _ in 0..ticks_processed {
        state.sim_core.step_player_column_for_combat(
            state.combat_arena.player.mode,
            state.combat_arena.player.weapon,
            false,
        );
        // Keep `enGetPlayerSize` (`SLUS_202.28` `0x00142c80` -> `_DAT_003c81cc`) and
        // `CombatArena` separation radius in exact lockstep with `sim_core.player_column.move_col`
        // (`175.0` mm James / `150.0` mm Maria base) so `sim_core` and `separation.rs` never fight.
        state.combat_arena.ai.player_radius_mm = state.sim_core.player_column.move_col.radius;
        if state.campaign_orchestrator.is_some() {
            state.combat_arena.player_post_flag_timer =
                state.sim_core.player_column.post_flag_timer;
        }
        // While held in a boss grapple (`CombatMode::Held`), `PlayerCheckHuggedPos` (`0x0021bdc0`)
        // owns James's 3D world position (including Y elevation for Flesh Lips / PH / Mary), so do
        // not overwrite `combat_arena.player_position` with `sim_core`'s floor-snapped position.
        if state.combat_arena.player.mode != sh2_core::combat::CombatMode::Held {
            state.combat_arena.player_position = state.sim_core.scenario.player_position;
        }
        state.combat_arena.flashlight_on = state.sim_core.scenario.flashlight_on;
        state.combat_arena.ai.stage_id = state.sim_core.scenario.current_stage;
        state.combat_arena.player.is_maria = state.active_maria;
        state.combat_arena.has_flashlight_item = state.sim_core.scenario.has_flashlight();
        if state.combat_arena.active_room_code != state.sim_core.scenario.current_room {
            state.combat_arena.active_room_code.clear();
            state
                .combat_arena
                .active_room_code
                .push_str(&state.sim_core.scenario.current_room);
        }
        let is_modern_cam = state.sim_core.active_camera_mode().is_modern();
        let is_ready_armed =
            ready_held && state.combat_arena.player.weapon != sh2_core::combat::WeaponGrip::None;
        state.combat_arena.free_aim_mode = is_modern_cam;
        if is_modern_cam && is_ready_armed {
            let (_aim_origin, raw_aim_dir) = state.sim_core.active_aim_ray();
            let aim_dir = if state.sim_core.modern_camera.enable_modern_fps_aiming
                && state.sim_core.active_camera_mode()
                    == sh2_core::modern_camera::GameplayCameraMode::FirstPerson
            {
                let (muzzle_pos, _) = sh2_core::combat::james_weapon_end_ray(
                    state.combat_arena.player.weapon,
                    &state.combat_arena.player_bone_pose,
                    state.combat_arena.player_position,
                    raw_aim_dir,
                    true,
                );
                state
                    .sim_core
                    .converged_fps_aim_dir(muzzle_pos)
                    .unwrap_or(raw_aim_dir)
            } else {
                raw_aim_dir
            };
            let norm_dir = aim_dir.normalize_or_zero();
            state.combat_arena.aim_dir_override =
                (norm_dir.length_squared() > 1e-6).then_some(norm_dir);
            if aim_dir.x.abs() + aim_dir.z.abs() > 1e-4 {
                state.combat_arena.player_yaw = aim_dir.x.atan2(aim_dir.z);
            } else {
                state.combat_arena.player_yaw = state.sim_core.scenario.player_yaw;
            }
        } else {
            state.combat_arena.aim_dir_override = None;
            state.combat_arena.player_yaw = state.sim_core.scenario.player_yaw;
        }

        let is_beginner = state.sim_core.scenario.action_difficulty
            == sh2_core::config::ActionDifficulty::Beginner;
        let is_held = state.combat_arena.player.mode == sh2_core::combat::CombatMode::Held;
        if struggle_presses > 0
            || (is_beginner && (is_held || state.combat_arena.grapple_session.is_some()))
        {
            if state.combat_arena.grapple_session.is_some() {
                state.combat_arena.register_grapple_struggle_input_dt(
                    struggle_presses,
                    tick_dt,
                    is_beginner,
                );
            } else if is_held {
                state.combat_arena.player.process_struggle_inputs(
                    struggle_presses,
                    tick_dt,
                    is_beginner,
                );
            }
            struggle_presses = 0;
        }

        // Keep live `CombatArena` action difficulty synchronized with `ScenarioState` so changing
        // Action Difficulty (Beginner/Easy/Normal/Hard) updates melee wall rebound & enemy tuning immediately.
        state.combat_arena.ai.difficulty = state.sim_core.scenario.action_difficulty.into();

        state
            .combat_arena
            .player
            .apply_control_options(&state.menu_ctrl.options_menu.original_config.controls);

        // `SH2-319`: only feed `r2_analog_pressure` as `attack_pressure` when `R2` (`0x80000`) is
        // bound to `Action` (`actions[5]`) OR Modern FPS aiming remaps `R2 -> Attack`
        // (`remap_gamepad_for_modern_fps_aiming` in `sh2-core`). On PS2 Type 1/2/3 (`actions[5] = Cross`,
        // `actions[10] = R2 = Aim`), holding R2 to ready a melee weapon sets `r2 = 1.0` (`255 >= 193`),
        // which previously bypassed the 200 ms tap/hold timer and forced Heavy melee on every press.
        let action_binding_mask = state
            .menu_ctrl
            .options_menu
            .original_config
            .controls
            .ps2_bindings
            .actions[5];
        let modern_fps_r2_is_attack = state.sim_core.modern_camera.enable_modern_fps_aiming
            && state.sim_core.active_camera_mode()
                == sh2_core::modern_camera::GameplayCameraMode::FirstPerson;
        let attack_pressure = resolve_controller_attack_pressure(
            state.sim_core.input.state.r2_analog_pressure,
            action_binding_mask,
            modern_fps_r2_is_attack,
        );
        let combat_input = sh2_core::combat::CombatInputSnapshot {
            ready_held,
            action_pressed: atk_pressed,
            action_held: atk_held,
            has_downed_enemy_nearby: false,
            is_running: state.sim_core.last_locomotion.state.is_running()
                || state.sim_core.input.state.is_running,
            attack_pressure,
            native_light_pressed,
            native_heavy_pressed,
            guard_pressed,
            guard_held,
            difficulty: state.combat_arena.ai.difficulty.as_index() as u8,
        };

        let prev_shot_discharged = state.combat_arena.player.shot_discharged;
        let prev_attack_sequence = state.combat_arena.player.attack_sequence;
        scratch.prev_enemy_states.clear();
        scratch.prev_enemy_states.extend(
            state
                .combat_arena
                .ai
                .enemies
                .iter()
                .map(|e| (e.controller.health(), e.is_dead())),
        );

        if state.campaign_orchestrator.is_some() {
            let prev_player_hp = state.combat_arena.player.health;
            state.combat_arena.tick_with_collision_input(
                combat_input,
                Some(&state.sim_core.collision),
                tick_dt,
            );
            state.sim_core.player_column.post_flag_timer =
                state.combat_arena.player_post_flag_timer;
            // Record James damage (`GameJamesDamagedCountUp` `0x002904e0` / `sh2pc.exe` `0x00539bb0`)
            // and Maria friendly-fire vs enemy damage (`GameMariaDamagedCountUp` `0x00290500` /
            // `sh2pc.exe` `0x00539bd0`, `SH2-74`).
            if state.combat_arena.player.health < prev_player_hp {
                state
                    .sim_core
                    .scenario
                    .playing_info
                    .record_james_damage(prev_player_hp - state.combat_arena.player.health);
            }
            for (attack_id, dmg) in state.combat_arena.ai.maria.drain_damage_events() {
                state
                    .sim_core
                    .scenario
                    .playing_info
                    .record_maria_damage_by_attack(attack_id, dmg);
            }
            // Keep `ScenarioState` HP in lockstep with live `CombatController` HP (`SH2-226`) so
            // `CampaignOrchestrator`, Inventory Status `look_hp`, Red Cross HUD, BGM situation,
            // Save snapshots, and `[F3]` Playtest telemetry all observe real combat damage/healing.
            state.sim_core.scenario.health = state.combat_arena.player.health;
            state.sim_core.scenario.max_health = state.combat_arena.player.max_health;
            let boss_events = state.combat_arena.ai.consume_boss_events();
            state.sim_core.scenario.apply_boss_events(&boss_events);
        } else {
            state
                .combat_arena
                .tick_isolated_input(combat_input, tick_dt, state.combat_enemy_idx);
        }
        post_tick_fx::apply_post_tick_fx(
            state,
            tick_dt,
            prev_shot_discharged,
            prev_attack_sequence,
            scratch,
            &mut flags,
        );
        atk_pressed = false;
        guard_pressed = false;
        native_light_pressed = false;
        native_heavy_pressed = false;

        state.sim_core.scenario.player_position = state.combat_arena.player_position;
        let mode = state.combat_arena.player.mode;
        let sync_free_aim_yaw = state.combat_arena.free_aim_mode
            && (is_ready_armed
                || matches!(
                    mode,
                    sh2_core::combat::CombatMode::Swing
                        | sh2_core::combat::CombatMode::Shot
                        | sh2_core::combat::CombatMode::Stomp
                ));
        if mode == sh2_core::combat::CombatMode::Held
            || sync_free_aim_yaw
            || (!state.combat_arena.free_aim_mode && state.combat_arena.locked_target_idx.is_some())
        {
            state.sim_core.scenario.player_yaw = state.combat_arena.player_yaw;
        }
    }
    flags
}
