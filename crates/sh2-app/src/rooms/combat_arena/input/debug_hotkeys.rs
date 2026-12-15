//! Test-room keyboard shortcuts for weapons, enemy cycling, audio packs, BGM presets, and textures.

use winit::keyboard::KeyCode;

use crate::state::AppState;

pub(super) fn equip_weapon_shortcut(state: &mut AppState, key_code: KeyCode) {
    use sh2_core::combat::{CombatMode, WeaponGrip};
    let ready_held = state.key_ready_held || state.sim_core.input.state.ready_weapon_pressed;
    let p = &mut state.combat_arena.player;
    match key_code {
        KeyCode::Digit1 => p.weapon = WeaponGrip::WoodenPlank,
        KeyCode::Digit2 => p.weapon = WeaponGrip::SteelPipe,
        KeyCode::Digit3 => {
            p.weapon = WeaponGrip::Handgun;
            (p.loaded_rounds[0], p.spare_rounds[0]) = (10, 50);
        }
        KeyCode::Digit4 => {
            p.weapon = WeaponGrip::Shotgun;
            (p.loaded_rounds[1], p.spare_rounds[1]) = (6, 30);
        }
        KeyCode::Digit5 => {
            p.weapon = WeaponGrip::HuntingRifle;
            (p.loaded_rounds[2], p.spare_rounds[2]) = (4, 20);
        }
        KeyCode::Digit6 => p.weapon = WeaponGrip::GreatKnife,
        KeyCode::Digit7 => p.weapon = WeaponGrip::Chainsaw,
        KeyCode::Digit8 => {
            if p.weapon == WeaponGrip::HyperSpray {
                p.hyper_spray_color = match p.hyper_spray_color {
                    sh2_core::combat::HyperSprayColor::Green => {
                        sh2_core::combat::HyperSprayColor::Yellow
                    }
                    sh2_core::combat::HyperSprayColor::Yellow => {
                        sh2_core::combat::HyperSprayColor::White
                    }
                    sh2_core::combat::HyperSprayColor::White => {
                        sh2_core::combat::HyperSprayColor::Purple
                    }
                    sh2_core::combat::HyperSprayColor::Purple => {
                        sh2_core::combat::HyperSprayColor::Green
                    }
                };
            } else {
                p.weapon = WeaponGrip::HyperSpray;
            }
        }
        _ => {}
    }
    p.clear_active_combat_action();
    p.mode = if ready_held && p.weapon != WeaponGrip::None {
        CombatMode::Ready
    } else {
        CombatMode::Free
    };
    p.anim_frame = 0.0;
    p.anim_ended = false;
    tracing::info!("[Combat] Equipped {:?}", p.weapon);
}

pub(super) fn cycle_and_teleport_active_enemy(state: &mut AppState) {
    let fwd = glam::Vec3::new(
        state.sim_core.scenario.player_yaw.sin(),
        0.0,
        state.sim_core.scenario.player_yaw.cos(),
    );
    let target_pos = state.combat_arena.player_position + fwd * 350.0;
    let facing_yaw = state.sim_core.scenario.player_yaw + std::f32::consts::PI;

    if let Some(prev_idx) = state.combat_arena.grappling_enemy_idx {
        if let Some(prev_enemy) = state.combat_arena.ai.enemies.get_mut(prev_idx) {
            prev_enemy.is_grappling_player = false;
        }
    }
    if let Some(prev_enemy) = state
        .combat_arena
        .ai
        .enemies
        .get_mut(state.combat_enemy_idx)
    {
        prev_enemy.is_grappling_player = false;
    }

    state.combat_enemy_idx = (state.combat_enemy_idx + 1) % state.combat_arena.ai.enemies.len();
    let target_enemy = &mut state.combat_arena.ai.enemies[state.combat_enemy_idx];

    target_enemy.snap_pose(target_pos, facing_yaw);
    target_enemy.force_aggro();

    let target_id = target_enemy.id();
    let target_name = target_enemy.name();

    state.combat_arena.player.clear_active_combat_action();
    state.combat_arena.player.health = state.combat_arena.player.max_health;
    state.combat_arena.player.mode = sh2_core::combat::CombatMode::Free;
    state.combat_arena.player.invulnerability_timer = 0.0;
    state.combat_arena.player.struggle_meter = 0.0;
    state.combat_arena.prev_blade_tip = None;
    state.combat_arena.attack_hit_registered = false;
    state.combat_arena.locked_target_idx = None;
    state.combat_arena.grapple_session = None;
    state.combat_arena.grappling_enemy_idx = None;
    state.sim_core.animation_locked = false;
    state.upper_body_split_active = false;

    tracing::info!(
        "[Combat] Cycled to Enemy #{}: {} (teleported to X:{:.1} Z:{:.1})",
        target_id,
        target_name,
        target_pos.x,
        target_pos.z
    );
}

pub(super) fn toggle_audio_pack_source(state: &mut AppState) {
    let next_source = state
        .bgm_manager
        .audio_pack_source
        .toggle_concrete(&state.menu_ctrl.audio_pack_status);
    if let Err(e) = state
        .bgm_manager
        .set_audio_pack_source(next_source, state.audio_engine.as_mut())
    {
        tracing::warn!("[BGM] Failed to switch audio pack source: {:?}", e);
    } else {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        state.audio_bank = Some(sh2_audio::MenuAudioBank::load_from_dirs_for_source(
            &resolver.data_dir,
            resolver.sh2e_dir.as_deref(),
            next_source,
        ));
        tracing::info!(
            "[Audio] Switched AudioPackSource -> {:?} ({})",
            next_source,
            state.bgm_manager.hud_summary()
        );
    }
}

pub(super) fn cycle_bgm_stage_preset(state: &mut AppState) {
    const STAGE_PRESETS: &[u32] = &[3, 2, 18, 24, 45, 7, 14, 32, 47, 48];
    let current_stage = state.active_bgm_stage_and_flags().0;
    let next_idx = STAGE_PRESETS
        .iter()
        .position(|&s| s == current_stage)
        .map(|i| (i + 1) % STAGE_PRESETS.len())
        .unwrap_or(0);
    let next_stage = STAGE_PRESETS[next_idx];
    state.bgm_stage_override = Some(next_stage);
    let (stg, flags) = state.active_bgm_stage_and_flags();
    state.bgm_manager.event_flags = flags;
    let page = state
        .bgm_manager
        .update_stage_and_position(stg, state.sim_core.scenario.player_position);
    tracing::info!(
        "[BGM] Cycled BGM stage preset -> Stage {} (BGM Page {})",
        stg,
        page
    );
}

pub(super) fn cycle_world_texture_quality(state: &mut AppState) {
    let next = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality
        .next();
    state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality = next;
    state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality = next;
    state.apply_texture_quality_async(next);
    tracing::info!(
        "[4K Textures] Switched Textures -> {:?} ({})",
        next,
        next.label()
    );
}
