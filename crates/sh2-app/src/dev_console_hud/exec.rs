//! Developer Console command execution, checkpoint/stage warping, and live cheat tick hooks.

use glam::Vec3;

use sh2_core::campaign::{
    collect_stage_key_items, resolve_canonical_stage_entry_pose, resolve_room_id_for_stage_pos,
};
use sh2_core::room_loader::stage_room_descriptor;
use sh2_core::scenario::ScenarioKind;
use sh2_debug::{
    find_checkpoint, generate_checkpoint_save_pack, CheckpointPreset, DevCommand, DevConsoleTab,
};

use crate::state::AppState;

/// Executes a parsed [`DevCommand`] against live [`AppState`].
pub(crate) fn execute_dev_command(state: &mut AppState, cmd: DevCommand) {
    match cmd {
        DevCommand::Help => {
            state.dev_console.set_tab(DevConsoleTab::Commands);
            state.dev_console.push_log(
                "Commands: cp <name>, warp <1..58>, room <code>, keys, skeleton, god, ohk, speed <1|2|3|4>, cutscene_end, cutscene_seek <pct>, noclip, skip, heal",
            );
        }
        DevCommand::Clear => {
            state.dev_console.output_log.clear();
            state.dev_console.mark_dirty();
        }
        DevCommand::Checkpoint(query) => {
            let Some(cp) = find_checkpoint(&query) else {
                state
                    .dev_console
                    .push_log(format!("ERR: Unknown checkpoint '{query}'. See Tab 1."));
                return;
            };
            warp_to_checkpoint(state, cp);
            close_console_after_warp(state);
            state.dev_console.push_log(format!(
                "Warped to checkpoint '{}' (Stage {})",
                cp.id, cp.stage_id
            ));
        }
        DevCommand::WarpStage {
            stage_id,
            pos_override,
        } => {
            let (default_pos, default_yaw) = resolve_canonical_stage_entry_pose(stage_id);
            let pos = pos_override.unwrap_or(default_pos);
            let scenario = if stage_id >= 53 {
                ScenarioKind::BornFromAWish
            } else {
                ScenarioKind::LetterFromSilentHeaven
            };
            warp_to_stage_raw(state, stage_id, None, pos, default_yaw, scenario);
            close_console_after_warp(state);
            let name = stage_room_descriptor(stage_id)
                .map(|d| d.stage_name)
                .unwrap_or("Unknown");
            state.dev_console.push_log(format!(
                "Warped to Stage {stage_id} ({name}) at [{:.0}, {:.0}, {:.0}]",
                pos[0], pos[1], pos[2]
            ));
        }
        DevCommand::LoadRoom(room_code) => {
            let stage_id = state.sim_core.scenario.current_stage.clamp(1, 58);
            let pos = state.sim_core.scenario.player_position.to_array();
            let yaw = state.sim_core.scenario.player_yaw;
            let scenario = if stage_id >= 53 {
                ScenarioKind::BornFromAWish
            } else {
                ScenarioKind::LetterFromSilentHeaven
            };
            warp_to_stage_raw(state, stage_id, Some(room_code.clone()), pos, yaw, scenario);
            close_console_after_warp(state);
            state
                .dev_console
                .push_log(format!("Loaded room '{room_code}' in Stage {stage_id}"));
        }
        DevCommand::Noclip(explicit) => {
            let next = explicit.unwrap_or(!state.dev_console.cheats.noclip);
            state.dev_console.cheats.noclip = next;
            state.dev_console.cheats.noclip_ascend = false;
            state.dev_console.cheats.noclip_descend = false;
            if next {
                state.dev_console.cheats.free_cam.position =
                    state.sim_core.scenario.player_position;
                state.dev_console.cheats.free_cam.yaw = state.sim_core.scenario.player_yaw;
                state.dev_console.cheats.free_cam.speed = 4_000.0;
            }
            state.dev_console.push_log(format!(
                "Noclip [F4]: {}",
                if next {
                    "ON (WASD + Q/E + Shift)"
                } else {
                    "OFF"
                }
            ));
        }
        DevCommand::GodMode(explicit) => {
            let next = explicit.unwrap_or(!state.dev_assists.god_mode);
            state.dev_assists.god_mode = next;
            state.dev_console.cheats.god_mode = next;
            super::assists::sync_dev_assists_to_combat(
                state.dev_console.enabled,
                &state.dev_assists,
                &mut state.combat_arena,
            );
            if next && state.dev_console.enabled {
                state.sim_core.scenario.health = state.sim_core.scenario.max_health;
                state.combat_arena.player.health = state.sim_core.scenario.health;
                state.combat_arena.player.max_health = state.sim_core.scenario.max_health;
                if matches!(
                    state.combat_arena.player.mode,
                    sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
                ) {
                    state.combat_arena.player.mode = sh2_core::combat::CombatMode::Free;
                    state.sim_core.animation_locked = false;
                }
            }
            state.dev_console.push_log(format!(
                "God Mode [F6]: {}",
                if next { "ON" } else { "OFF" }
            ));
        }
        DevCommand::OneHitKill(explicit) => {
            let next = explicit.unwrap_or(!state.dev_assists.one_hit_kill);
            state.dev_assists.one_hit_kill = next;
            super::assists::sync_dev_assists_to_combat(
                state.dev_console.enabled,
                &state.dev_assists,
                &mut state.combat_arena,
            );
            state.dev_console.push_log(format!(
                "1-Hit Kill [ohk]: {}",
                if next { "ON" } else { "OFF" }
            ));
        }
        DevCommand::SkeletonKey(explicit) => {
            let next = explicit.unwrap_or(!state.dev_assists.skeleton_key);
            state.dev_assists.skeleton_key = next;
            state.dev_console.push_log(format!(
                "Skeleton Key [skeleton]: {}",
                if next {
                    "ON (locked doors bypassed)"
                } else {
                    "OFF"
                }
            ));
        }
        DevCommand::Speed(explicit) => {
            let mult = match explicit {
                Some(m) => state.dev_assists.set_sim_speed_multiplier(m),
                None => state.dev_assists.cycle_sim_speed_multiplier(),
            };
            state.dev_console.cheats.speed_multiplier = mult;
            state
                .dev_console
                .push_log(format!("Sim Speed [F7]: {mult:.0}x (hold \\ for 4x)"));
        }
        DevCommand::GiveStageKeys => {
            let stage_id = state.sim_core.scenario.current_stage.clamp(1, 58);
            let keys = collect_stage_key_items(stage_id);
            for &item_id in &keys {
                if !state.sim_core.scenario.inventory_mgr.has_item(item_id) {
                    state.sim_core.scenario.inventory_mgr.give_raw(item_id, 1);
                }
            }
            state.dev_console.push_log(format!(
                "Stage Keys [F8]: granted {} retail Event_List key item(s) for Stage {stage_id} ({keys:?})",
                keys.len()
            ));
        }
        DevCommand::GiveItem { item_id, quantity } => {
            state
                .sim_core
                .scenario
                .inventory_mgr
                .give_raw(item_id, i32::from(quantity));
            state
                .dev_console
                .push_log(format!("Granted item ID {item_id} x{quantity}"));
        }
        DevCommand::Flag { flag_id, value } => {
            if let Some(v) = value {
                state.sim_core.scenario.flags.set(flag_id, v);
                state
                    .dev_console
                    .push_log(format!("Flag {flag_id} set to {}", u8::from(v)));
            } else {
                let cur = state.sim_core.scenario.flags.get(flag_id);
                state
                    .dev_console
                    .push_log(format!("Flag {flag_id} = {}", u8::from(cur)));
            }
        }
        DevCommand::SkipCutscene => {
            state.campaign_pending_input.cancel_pressed = true;
            state.async_loader.pending_fmv = None;
            state.async_loader.pending_cutscene = None;
            crate::qa_tour_hud::release_cutscene_fade_in_on_skip(
                state.campaign_orchestrator.as_mut(),
                &mut state.qa_tour_pending_cutscene_fade_in,
            );
            if state.fmv_session.is_some() {
                crate::rooms::fmv_player::stop_active_fmv_session(state);
            }
            if state.drama_demo_session.is_some() {
                state.drama_demo_session = None;
                if let Some(ref mut eng) = state.audio_engine {
                    eng.stop_voice(std::time::Duration::ZERO);
                }
                state.campaign_ambient_voice.clear();
            }
            state
                .dev_console
                .push_log("Skip Cutscene/FMV [F9] requested.");
        }
        DevCommand::CutsceneEnd => {
            super::assists::jump_active_cutscene_to_end(state);
        }
        DevCommand::CutsceneSeek(pct) => {
            super::assists::seek_active_cutscene_percent(state, pct);
        }
        DevCommand::Heal => {
            state.sim_core.scenario.health = state.sim_core.scenario.max_health;
            state.combat_arena.player.health = state.sim_core.scenario.health;
            state.combat_arena.player.max_health = state.sim_core.scenario.max_health;
            if matches!(
                state.combat_arena.player.mode,
                sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
            ) {
                state.combat_arena.player.mode = sh2_core::combat::CombatMode::Free;
                state.sim_core.animation_locked = false;
            }
            state
                .dev_console
                .push_log("Restored player health to 100%.");
        }
        DevCommand::GenerateSavePack => {
            let save_dir = state.menu_ctrl.save_dir.clone();
            match generate_checkpoint_save_pack(&save_dir) {
                Ok(count) => {
                    let cfg = state.menu_ctrl.options_menu.original_config.clone();
                    state.menu_ctrl.refresh_save_dir(&cfg);
                    state.dev_console.push_log(format!(
                        "Wrote {count} checkpoint saves to {}",
                        save_dir.display()
                    ));
                }
                Err(err) => state.dev_console.push_log(format!("ERR: {err}")),
            }
        }
        DevCommand::Report(note) => {
            crate::bug_reporter_hud::handle_dev_console_report_command(state, note);
        }
        DevCommand::Rosetta(sub) => {
            let msg = state.rosetta_tuner.apply_command(sub);
            state.dev_console.push_log(msg);
        }
        DevCommand::QaTour(arg) => {
            super::qa_launcher::execute_tour_text_command(state, &arg);
        }
        DevCommand::Repro(arg) => {
            super::qa_launcher::execute_repro_text_command(state, &arg);
        }
        DevCommand::Sweep(kind) => {
            super::qa_launcher::execute_qa_launcher_action(
                state,
                sh2_debug::QaLauncherAction::RunSweep(kind),
            );
        }
    }
}

fn close_console_after_warp(state: &mut AppState) {
    state.dev_console.is_open = false;
    state.dev_console_surface = None;
    state.clear_held_gameplay_keys();
    state.sync_cursor_grab_for_camera();
}

/// Warps the live campaign session directly to a curated [`CheckpointPreset`].
pub(crate) fn warp_to_checkpoint(state: &mut AppState, cp: &CheckpointPreset) {
    for &flag_id in cp.preset_flags {
        state.sim_core.scenario.flags.set(flag_id, true);
    }
    for &(item_id, qty) in cp.starter_items {
        if !state.sim_core.scenario.inventory_mgr.has_item(item_id) {
            state
                .sim_core
                .scenario
                .inventory_mgr
                .give_raw(item_id, i32::from(qty));
        }
    }
    state.sim_core.scenario.health = state.sim_core.scenario.max_health;
    let (pos, yaw) = cp.resolve_spawn_pose();
    let scenario = if cp.stage_id >= 53 {
        ScenarioKind::BornFromAWish
    } else {
        ScenarioKind::LetterFromSilentHeaven
    };
    warp_to_stage_raw(
        state,
        cp.stage_id,
        cp.room_override.map(str::to_string),
        pos,
        yaw,
        scenario,
    );
}

/// Warps the live application into `stage_id` via `CampaignRoomController::start_session(state, true)`.
pub(crate) fn warp_to_stage_raw(
    state: &mut AppState,
    stage_id: u16,
    room_override: Option<String>,
    pos: [f32; 3],
    yaw: f32,
    scenario: ScenarioKind,
) {
    let stage_id = stage_id.clamp(1, 58);
    let room_id = room_override
        .or_else(|| resolve_room_id_for_stage_pos(stage_id, pos))
        .or_else(|| stage_room_descriptor(stage_id).map(|d| d.default_room_id.to_string()))
        .unwrap_or_else(|| "er01".to_string());

    state.sim_core.scenario.current_stage = stage_id;
    state.sim_core.scenario.current_room = room_id;
    state
        .sim_core
        .snap_player_transform(Vec3::from_array(pos), yaw);

    // Sync/clear Noclip free-fly state on warp so an active `F4` Noclip session in a previous
    // stage never snaps the player back to stale coordinates on the very next tick (`SH2-405`).
    sync_noclip_state_for_warp(&mut state.dev_console.cheats, Vec3::from_array(pos), yaw);

    state.menu_ctrl.title_sm.selected_scenario = scenario;
    state.menu_ctrl.pause_menu.is_open = false;
    state.ingame_menus.close_all();

    let target = sh2_ui::menu::LaunchTarget::Campaign {
        scenario,
        is_continue: true,
    };
    state.menu_ctrl.title_sm.launch_target = target;
    state.active_launch_target = target;
    state.menu_ctrl.in_game_active = true;

    crate::rooms::campaign_room::CampaignRoomController::start_session(state, true);
    state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
}

/// Applies active playtest cheats & assists (God Mode, 1-Hit Kill, Noclip free-fly) on the current tick.
pub(crate) fn apply_dev_cheats_tick(state: &mut AppState, prev_pos: Vec3, dt_sec: f32) {
    let dev_enabled = state.dev_console.enabled;
    super::assists::sync_dev_assists_to_combat(
        dev_enabled,
        &state.dev_assists,
        &mut state.combat_arena,
    );
    if !dev_enabled {
        return;
    }

    if state.dev_assists.god_mode_active(true) {
        state.sim_core.scenario.health = state.sim_core.scenario.max_health;
        state.combat_arena.player.health = state.sim_core.scenario.health;
    }

    if state.dev_console.cheats.noclip && !state.dev_console.is_open {
        let base_speed = state.dev_console.cheats.free_cam.speed.max(4_000.0);
        let speed_mm_per_sec = base_speed * state.dev_assists.effective_time_scale(true);
        let boost = if state.key_run_held { 2.5 } else { 1.0 };
        let step = speed_mm_per_sec * boost * dt_sec.clamp(0.0, 0.1);
        let yaw = state.sim_core.scenario.player_yaw;
        let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let mut delta = Vec3::ZERO;
        if state.key_forward {
            delta += forward;
        }
        if state.key_backward {
            delta -= forward;
        }
        if state.key_right {
            delta += right;
        }
        if state.key_left {
            delta -= right;
        }
        if state.dev_console.cheats.noclip_ascend {
            delta.y -= 1.0; // PS2 Y-down world: negative Y moves upward
        }
        if state.dev_console.cheats.noclip_descend {
            delta.y += 1.0;
        }
        let next_pos = if delta.length_squared() > 0.0 {
            state.dev_console.cheats.free_cam.position + delta.normalize() * step
        } else {
            state.dev_console.cheats.free_cam.position
        };
        state.dev_console.cheats.free_cam.position = next_pos;
        state.dev_console.cheats.free_cam.yaw = yaw;
        state.sim_core.snap_player_transform(next_pos, yaw);
        let stage_id = state.sim_core.scenario.current_stage;
        let prev_room =
            sh2_core::campaign::room_name::room_name_for_stage_pos(stage_id, prev_pos.to_array());
        let next_room =
            sh2_core::campaign::room_name::room_name_for_stage_pos(stage_id, next_pos.to_array());
        if prev_room != next_room {
            state
                .combat_arena
                .ai
                .apply_room_init_insects(stage_id, next_room);
        }
    }
}

/// Clears active Noclip free-fly flags and snaps `free_cam` to the warp destination so
/// [`apply_dev_cheats_tick`] cannot overwrite a stage/QA warp back to stale coordinates on the
/// next frame (`SH2-405`).
pub(crate) fn sync_noclip_state_for_warp(
    cheats: &mut sh2_debug::DevCheatsState,
    pos: Vec3,
    yaw: f32,
) {
    cheats.noclip = false;
    cheats.noclip_ascend = false;
    cheats.noclip_descend = false;
    cheats.free_cam.position = pos;
    cheats.free_cam.yaw = yaw;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh2_405_warp_clears_noclip_and_syncs_free_cam_pose() {
        let mut cheats = sh2_debug::DevCheatsState {
            noclip: true,
            noclip_ascend: true,
            noclip_descend: true,
            ..Default::default()
        };
        cheats.free_cam.position = Vec3::new(-15_882.2, 2_742.4, 1_656.3);
        cheats.free_cam.yaw = 1.25;

        let dest = Vec3::new(-140_000.0, 0.0, -20_000.0);
        sync_noclip_state_for_warp(&mut cheats, dest, 0.0);

        assert!(!cheats.noclip);
        assert!(!cheats.noclip_ascend);
        assert!(!cheats.noclip_descend);
        assert_eq!(cheats.free_cam.position, dest);
        assert_eq!(cheats.free_cam.yaw, 0.0);
    }
}
