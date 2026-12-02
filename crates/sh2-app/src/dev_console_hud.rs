//! Interactive Developer Console GUI overlay, global playtest hotkeys (`F4`/`F6`/`F7`/`F8`/`F9`),
//! checkpoint warper, and save-pack generator for `sh2-app`.
//!
//! Strictly gated behind `state.dev_console.enabled` (`Options -> Debug -> Developer Console & Cheats`
//! or `--dev`), keeping strict 1:1 Vanilla PS2 play completely untouched (`AGENTS.md` §3.4).

use std::path::Path;

use glam::Vec3;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use sh2_core::campaign::{
    collect_stage_key_items, resolve_canonical_stage_entry_pose, CampaignSaveSnapshot,
    SaveSlotRepository,
};
use sh2_core::room_loader::stage_room_descriptor;
use sh2_core::scenario::ScenarioKind;
use sh2_debug::{
    find_checkpoint, CheckpointPreset, DevCommand, DevConsoleTab, PLAYTEST_CHECKPOINTS,
};
use sh2_ui::{
    draw_dev_console_gui, TextRasterizer, DEV_CONSOLE_HEIGHT, DEV_CONSOLE_VISIBLE_ROWS,
    DEV_CONSOLE_WIDTH,
};

use crate::state::AppState;

/// Lazily-allocated GPU texture for the Developer Console GUI (0 bytes VRAM while closed).
pub(crate) struct DevConsoleSurface {
    pub width: u32,
    pub height: u32,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub last_revision: u64,
    pub last_stage_id: Option<u16>,
    pub last_room_id: String,
}

impl DevConsoleSurface {
    fn new(state: &AppState) -> Self {
        let width = DEV_CONSOLE_WIDTH as u32;
        let height = DEV_CONSOLE_HEIGHT as u32;
        let rasterizer = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Developer Console GUI Texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state
            .blitter
            .create_bind_group(&state.render_ctx.device, &view);
        Self {
            width,
            height,
            rasterizer,
            texture,
            bind_group,
            last_revision: u64::MAX,
            last_stage_id: None,
            last_room_id: String::new(),
        }
    }
}

/// Handles global developer hotkeys (`Backquote`, `F4`, `F6`, `F7`, `F8`, `F9`) when enabled.
///
/// Returns `true` if the key event was consumed.
pub(crate) fn handle_global_dev_hotkeys(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if !state.dev_console.enabled || !pressed || repeat {
        return false;
    }

    match key_code {
        KeyCode::Backquote => {
            let opened = state.dev_console.toggle_open();
            if !opened {
                state.dev_console_surface = None;
            }
            tracing::info!(
                "[DevConsole] Overlay {}",
                if opened { "OPEN" } else { "CLOSED" }
            );
            true
        }
        KeyCode::F4 => {
            execute_dev_command(state, DevCommand::Noclip(None));
            true
        }
        KeyCode::F6 => {
            execute_dev_command(state, DevCommand::GodMode(None));
            true
        }
        KeyCode::F7 => {
            execute_dev_command(state, DevCommand::Speed(None));
            true
        }
        KeyCode::F8 => {
            execute_dev_command(state, DevCommand::GiveStageKeys);
            true
        }
        KeyCode::F9 => {
            execute_dev_command(state, DevCommand::SkipCutscene);
            true
        }
        _ => false,
    }
}

/// Handles keyboard input while the Developer Console GUI is open.
///
/// Returns `true` if the console is open and consumed the event (blocking gameplay input).
pub(crate) fn handle_dev_console_key_event(state: &mut AppState, key_event: &KeyEvent) -> bool {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return false;
    }

    let pressed = key_event.state == ElementState::Pressed;
    if !pressed {
        return true;
    }

    if let PhysicalKey::Code(code) = key_event.physical_key {
        match code {
            KeyCode::Escape | KeyCode::Backquote => {
                state.dev_console.is_open = false;
                state.dev_console_surface = None;
                state.dev_console.mark_dirty();
                return true;
            }
            KeyCode::Tab => {
                state.dev_console.cycle_tab();
                return true;
            }
            KeyCode::ArrowUp => {
                state
                    .dev_console
                    .move_selection(-1, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::ArrowDown => {
                state
                    .dev_console
                    .move_selection(1, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::PageUp => {
                state
                    .dev_console
                    .move_selection(-8, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::PageDown => {
                state
                    .dev_console
                    .move_selection(8, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::Backspace => {
                state.dev_console.backspace();
                return true;
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(res) = state.dev_console.submit() {
                    match res {
                        Ok(cmd) => execute_dev_command(state, cmd),
                        Err(err) => state.dev_console.push_log(format!("ERR: {err}")),
                    }
                }
                return true;
            }
            // Quick-switch tabs via 1/2/3 when the command input line is empty.
            KeyCode::Digit1 if state.dev_console.input_buffer.is_empty() => {
                state.dev_console.set_tab(DevConsoleTab::Checkpoints);
                return true;
            }
            KeyCode::Digit2 if state.dev_console.input_buffer.is_empty() => {
                state.dev_console.set_tab(DevConsoleTab::Stages);
                return true;
            }
            KeyCode::Digit3 if state.dev_console.input_buffer.is_empty() => {
                state.dev_console.set_tab(DevConsoleTab::Commands);
                return true;
            }
            _ => {}
        }
    }

    if let Some(ref text) = key_event.text {
        for ch in text.chars() {
            if ch != '`' && ch != '~' {
                state.dev_console.push_char(ch);
            }
        }
    }

    true
}

/// Executes a parsed [`DevCommand`] against live [`AppState`].
pub(crate) fn execute_dev_command(state: &mut AppState, cmd: DevCommand) {
    match cmd {
        DevCommand::Help => {
            state.dev_console.set_tab(DevConsoleTab::Commands);
            state
                .dev_console
                .push_log("Commands: cp <name>, warp <1..58> [x y z], room <code>, keys, give <id> [qty], flag <id> [0|1], noclip, god, speed <1|2|4>, skip, heal, savepack");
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
            state.dev_console.is_open = false;
            state.dev_console_surface = None;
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
            state.dev_console.is_open = false;
            state.dev_console_surface = None;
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
            state.dev_console.is_open = false;
            state.dev_console_surface = None;
            state
                .dev_console
                .push_log(format!("Loaded room '{room_code}' in Stage {stage_id}"));
        }
        DevCommand::Noclip(explicit) => {
            let next = explicit.unwrap_or(!state.dev_console.cheats.noclip);
            state.dev_console.cheats.noclip = next;
            if next {
                state.dev_console.cheats.free_cam.position =
                    state.sim_core.scenario.player_position;
                state.dev_console.cheats.free_cam.yaw = state.sim_core.scenario.player_yaw;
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
            let next = explicit.unwrap_or(!state.dev_console.cheats.god_mode);
            state.dev_console.cheats.god_mode = next;
            if next {
                state.sim_core.scenario.health = state.sim_core.scenario.max_health;
            }
            state.dev_console.push_log(format!(
                "God Mode [F6]: {}",
                if next { "ON" } else { "OFF" }
            ));
        }
        DevCommand::Speed(explicit) => {
            let mult = match explicit {
                Some(m) => state.dev_console.cheats.set_speed_multiplier(m),
                None => state.dev_console.cheats.cycle_speed_multiplier(),
            };
            state
                .dev_console
                .push_log(format!("Move Speed [F7]: {mult:.1}x"));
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
            if state.fmv_session.is_some() {
                crate::rooms::fmv_player::stop_active_fmv_session(state);
            }
            if state.drama_demo_session.is_some() {
                state.drama_demo_session = None;
            }
            state
                .dev_console
                .push_log("Skip Cutscene/FMV [F9] requested.");
        }
        DevCommand::Heal => {
            state.sim_core.scenario.health = state.sim_core.scenario.max_health;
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
    }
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
        .or_else(|| stage_room_descriptor(stage_id).map(|d| d.default_room_id.to_string()))
        .unwrap_or_else(|| "er01".to_string());

    state.sim_core.scenario.current_stage = stage_id;
    state.sim_core.scenario.current_room = room_id;
    state
        .sim_core
        .snap_player_transform(Vec3::from_array(pos), yaw);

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

    if let Some(ref mut engine) = state.audio_engine {
        engine.set_bgm_paused(false);
    }
    if let Some(ref mut bank) = state.audio_bank {
        bank.set_spatial_handles_paused(false);
    }

    crate::rooms::campaign_room::CampaignRoomController::start_session(state, true);
    state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
}

/// Applies active playtest cheats (God Mode, Noclip free-fly, Speed Multiplier) on the current tick.
pub(crate) fn apply_dev_cheats_tick(state: &mut AppState, prev_pos: Vec3, dt_sec: f32) {
    if !state.dev_console.enabled || !state.dev_console.cheats.any_active() {
        return;
    }

    if state.dev_console.cheats.god_mode {
        state.sim_core.scenario.health = state.sim_core.scenario.max_health;
    }

    if state.dev_console.cheats.noclip && !state.dev_console.is_open {
        let speed_mm_per_sec = 4_000.0 * state.dev_console.cheats.speed_multiplier;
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
        if state.key_pan_up {
            delta.y -= 1.0; // PS2 Y-down world: negative Y moves upward
        }
        if state.key_pan_down {
            delta.y += 1.0;
        }
        if delta.length_squared() > 0.0 {
            let next_pos = prev_pos + delta.normalize() * step;
            state.sim_core.snap_player_transform(next_pos, yaw);
        } else {
            // Keep James anchored at noclip position (ignoring gravity/collision pull).
            state.sim_core.snap_player_transform(prev_pos, yaw);
        }
        return;
    }

    let mult = state.dev_console.cheats.speed_multiplier;
    if mult > 1.05 {
        let cur_pos = state.sim_core.scenario.player_position;
        let disp = cur_pos - prev_pos;
        let horiz = Vec3::new(disp.x, 0.0, disp.z);
        if horiz.length_squared() > 1e-4 && horiz.length() < 400.0 {
            let boosted = cur_pos + horiz * (mult - 1.0);
            let yaw = state.sim_core.scenario.player_yaw;
            state.sim_core.snap_player_transform(boosted, yaw);
        }
    }
}

/// Renders the Developer Console GUI centered over the swapchain view when open.
pub(crate) fn render_dev_console_if_open(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return;
    }

    let stage_id = if state.sim_core.scenario.current_stage > 0 {
        Some(state.sim_core.scenario.current_stage)
    } else {
        None
    };
    let room_id = state.sim_core.scenario.current_room.clone();
    let rev = state.dev_console.dirty_revision;

    if state.dev_console_surface.is_none() {
        state.dev_console_surface = Some(DevConsoleSurface::new(state));
    }

    if let Some(ref mut surf) = state.dev_console_surface {
        let needs_refresh = surf.last_revision != rev
            || surf.last_stage_id != stage_id
            || surf.last_room_id != room_id;
        if needs_refresh {
            draw_dev_console_gui(&state.dev_console, stage_id, &room_id, &mut surf.rasterizer);
            state.render_ctx.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &surf.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &surf.rasterizer.pixels,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(surf.width * 4),
                    rows_per_image: Some(surf.height),
                },
                wgpu::Extent3d {
                    width: surf.width,
                    height: surf.height,
                    depth_or_array_layers: 1,
                },
            );
            surf.last_revision = rev;
            surf.last_stage_id = stage_id;
            surf.last_room_id = room_id;
        }
    }

    let Some(ref surf) = state.dev_console_surface else {
        return;
    };

    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let scale = ((win_w * 0.92) / (surf.width as f32))
        .min((win_h * 0.90) / (surf.height as f32))
        .clamp(0.5, 1.5);
    let draw_w = (surf.width as f32 * scale).min(win_w);
    let draw_h = (surf.height as f32 * scale).min(win_h);
    let vx = ((win_w - draw_w) * 0.5).max(0.0);
    let vy = ((win_h - draw_h) * 0.5).max(0.0);

    state.blitter.render_ldr_with_bind_group_in_viewport(
        encoder,
        &surf.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        (vx, vy, draw_w, draw_h),
    );
}

/// Writes all 24 curated [`PLAYTEST_CHECKPOINTS`] as `CampaignSaveSnapshot` files into `save_dir`
/// (cards 0..2, slots 0..14) so they appear immediately in the normal Load Game menu.
pub fn generate_checkpoint_save_pack(save_dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(save_dir)
        .map_err(|e| format!("Failed to create save dir {}: {e}", save_dir.display()))?;
    let repo = SaveSlotRepository::new(save_dir);
    let mut written = 0usize;

    for (idx, cp) in PLAYTEST_CHECKPOINTS.iter().enumerate() {
        let card = idx / 15;
        let slot = idx % 15;
        let (pos, yaw) = cp.resolve_spawn_pose();
        let room_id = cp
            .room_override
            .map(str::to_string)
            .or_else(|| stage_room_descriptor(cp.stage_id).map(|d| d.default_room_id.to_string()))
            .unwrap_or_else(|| "er01".to_string());
        let mut flags = sh2_core::events::EventFlags::new();
        for &flag_id in cp.preset_flags {
            flags.set(flag_id, true);
        }
        let snap = CampaignSaveSnapshot {
            scenario: if cp.stage_id >= 53 {
                ScenarioKind::BornFromAWish
            } else {
                ScenarioKind::LetterFromSilentHeaven
            },
            stage_id: cp.stage_id,
            room_id,
            player_position: pos,
            player_yaw: yaw,
            action_difficulty: sh2_core::config::ActionDifficulty::Normal,
            riddle_difficulty: sh2_core::config::RiddleDifficulty::Normal,
            play_time_secs: (idx as f64) * 900.0,
            save_count: (idx + 1) as u32,
            save_version: sh2_core::campaign::SAVE_FORMAT_VERSION,
            save_point_name_id: 0,
            secondary_timer_secs: 0.0,
            player_hp: 100.0,
            player_max_hp: 100.0,
            clear_data: sh2_core::ClearData::default(),
            previous_total_rank: 0,
            spray_pow: 0,
            event_flags_words: flags.to_words(),
            inventory_items: cp.starter_items.to_vec(),
            thumbnail_rgba: None,
        };

        repo.write_slot(card, slot, sh2_core::campaign::SaveSlotKind::Manual, &snap)
            .map_err(|e| format!("Failed writing slot card={card} slot={slot}: {e}"))?;
        written += 1;
    }

    Ok(written)
}
