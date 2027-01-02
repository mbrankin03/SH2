//! Thin camera, skeletal head-bone anchor, look-coupled flashlight, and submesh visibility
//! wiring between `AppState`, `SimulationCore`, and `RenderContext` (`SH2-93`).

pub(crate) mod clustered_lights;
mod lighting;

pub(crate) use lighting::{update_spotlight_uniforms, RuntimeShadowPassState};

use crate::state::AppState;
use sh2_core::lighting::{DrawEnvData, PS2_DEFAULT_CLIP_NEAR_MM};
use sh2_core::modern_camera::{
    ExternalCameraHandoff, GameplayCameraMode, PlayerMeshVisibility, STANDARD_NEAR_CLIP_UNITS,
};
use sh2_core::scenario::PlayableCharacter;
use sh2_core::CutsceneCameraSnapshot;
use sh2_ui::menu::TestRoomKind;

/// Synchronizes held desktop keyboard/mouse axes (`WASD`, `IJKL`, `Shift`, `R`/Right-Click) and
/// `.dds` cutscene / 2D cutaway handoffs into `state.sim_core` prior to 60 Hz stepping (`SH2-93`).
pub(crate) fn sync_host_input_and_handoffs(state: &mut AppState) {
    let cutscene_locked = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input())
        || state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| o.player_locked || o.event_camera.script_camera.is_overriding());
    let combat_active = state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some();
    let combat_locked = combat_active && state.combat_arena.player.locks_locomotion();
    let run_disabled = combat_active && state.combat_arena.player.prevents_running();
    // `PlayerCheckAttack` (`SLUS_202.28` `0x0021c920`): weapon ready requires an equipped weapon
    // (`DAT_003c840c != '\0'`), so unarmed Ready must not lock OTS/FPS aiming or zoom-aim (`SH2-242`).
    let can_ready_weapon =
        !combat_active || state.combat_arena.player.weapon != sh2_core::combat::WeaponGrip::None;

    let (move_x, move_y) = if cutscene_locked || combat_locked {
        (0.0, 0.0)
    } else {
        (
            (state.key_right as i8 - state.key_left as i8) as f32,
            (state.key_forward as i8 - state.key_backward as i8) as f32,
        )
    };
    let (look_x, look_y) = if cutscene_locked {
        (0.0, 0.0)
    } else {
        (
            (state.key_look_right as i8 - state.key_look_left as i8) as f32,
            (state.key_look_up as i8 - state.key_look_down as i8) as f32,
        )
    };

    state.sim_core.scenario.character = if state.active_maria {
        PlayableCharacter::Maria
    } else {
        PlayableCharacter::James
    };
    state.sim_core.input.set_run_disabled(run_disabled);
    state.sim_core.input.set_host_keyboard_state(
        move_x,
        move_y,
        look_x,
        look_y,
        state.key_run_held && !cutscene_locked && !combat_locked && !run_disabled,
        state.key_ready_held && !cutscene_locked && can_ready_weapon,
    );
    let is_held =
        combat_active && state.combat_arena.player.mode == sh2_core::combat::CombatMode::Held;
    let (mut gamepad_snapshot, polled_directly) = match state.frame_gamepad_snapshot.take() {
        Some(snap) => (snap, false),
        None => (state.gamepad.poll(), true),
    };
    // `PlayerCheckHuggingButton` (`SLUS_202.28` `0x0021c360` / `sh2pc.exe` `0x00556970`) &
    // `PlayerCheckKeyLStickTrg` (`0x0021c260` / `0x0052e260`): when `sync_host_input_and_handoffs`
    // polls the gamepad directly (outside `poll_and_route_gamepad`), sample struggle triggers from
    // the raw left stick & strafe buttons BEFORE zeroing locomotion axes for `sim_core` (`SH2-408`).
    if polled_directly {
        if is_held {
            let bindings = state
                .menu_ctrl
                .committed_config()
                .controls
                .ps2_bindings
                .actions;
            let count = state
                .gamepad_struggle_tracker
                .sample_struggle_triggers(&gamepad_snapshot, &bindings);
            state.struggle_button_press_count =
                state.struggle_button_press_count.saturating_add(count);
        } else {
            state.gamepad_struggle_tracker.reset();
        }
    }
    let is_armed = state.combat_arena.player.weapon != sh2_core::combat::WeaponGrip::None;
    state
        .sim_core
        .remap_gamepad_snapshot_for_fps(&mut gamepad_snapshot, can_ready_weapon && is_armed);
    if !can_ready_weapon {
        gamepad_snapshot.ready_weapon_pressed = false;
    }
    if cutscene_locked || combat_locked {
        gamepad_snapshot.raw_left_stick_x = 0.0;
        gamepad_snapshot.raw_left_stick_y = 0.0;
        gamepad_snapshot.strafe_left = false;
        gamepad_snapshot.strafe_right = false;
        gamepad_snapshot.quick_turn_pressed = false;
        state.sim_core.input.clear_pending_quick_turn();
    }
    state
        .sim_core
        .input
        .set_host_gamepad_state(gamepad_snapshot);
    state
        .sim_core
        .sync_cutscene_handoff(state.drama_demo_session.as_ref().map(|s| &s.player));
    let cutaway_clone = state.sim_core.scenario.cutaway_overlay.clone();
    state.sim_core.sync_cutaway_handoff(&cutaway_clone);
    if state.campaign_orchestrator.is_none() {
        // Non-campaign rooms (TestRoom / CombatArena) have no `CampaignOrchestrator::step_active_gameplay`,
        // so still yield OTS/FPS to authored `.cam` `RoadType::Event` / warp `Effect` cuts (`SH2-260`).
        state.sim_core.sync_cam_event_road_handoff();
    }
}

/// Synchronizes live room enemies (`AiSubsystem`) into `SimulationCore::camera.nearest_enemy`
/// (`vcSetNearestEnemyDataInVC_WORK` `SLUS_202.28` `0x00196f20`, `SH2-286`) before stepping the
/// 60 Hz camera simulation.
pub(crate) fn sync_camera_enemies_for_tick(state: &mut AppState) {
    let combat_active = state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some();
    if !combat_active {
        state.sim_core.camera.nearest_enemy = None;
        return;
    }
    let suppressed = state.sim_core.scenario.health <= 0.0
        || state
            .drama_demo_session
            .as_ref()
            .is_some_and(|s| s.player.locks_gameplay_input())
        || state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| o.event_camera.script_camera.is_overriding());
    let suppression = if suppressed {
        sh2_core::event_camera::PlayerCameraSuppression::SuppressedByDyingOrEvent
    } else {
        sh2_core::event_camera::PlayerCameraSuppression::Active
    };
    state
        .sim_core
        .sync_camera_enemies_from_ai(&state.combat_arena.ai, suppression);
}

/// Feeds evaluated model-space skeletal bone matrices (`James` / `Maria`) into `SimulationCore`
/// for First-Person head-bone eye anchoring and updates foreground `PlayerMeshVisibility` (`SH2-93`).
pub(crate) fn sync_player_pose_and_visibility(state: &mut AppState) {
    let visibility = state.sim_core.player_mesh_visibility();
    let is_dds_cutscene_active = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input());
    let enable_cutscene_unequip = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_cutscene_unequip;
    let hand_pose_state = match state.combat_arena.player.mode {
        sh2_core::CombatMode::Hurt
        | sh2_core::CombatMode::Held
        | sh2_core::CombatMode::Dying
        | sh2_core::CombatMode::Dead => sh2_core::combat::PlayerHandPoseState::StaggerOrDown,
        sh2_core::CombatMode::Raise
        | sh2_core::CombatMode::Ready
        | sh2_core::CombatMode::Shot
        | sh2_core::CombatMode::Swing
        | sh2_core::CombatMode::Rebound
        | sh2_core::CombatMode::Recover
        | sh2_core::CombatMode::Reload
        | sh2_core::CombatMode::Lower => sh2_core::combat::PlayerHandPoseState::CombatReadyOrAttack,
        sh2_core::CombatMode::Free | sh2_core::CombatMode::Stomp => {
            if state.sim_core.locomotion.speed_mps > 0.05 {
                sh2_core::combat::PlayerHandPoseState::Locomotion
            } else {
                sh2_core::combat::PlayerHandPoseState::Idle
            }
        }
    };
    let is_rowing = !is_dds_cutscene_active
        && sh2_core::campaign::CampaignBoatTracker::is_rowing_active(
            state.sim_core.scenario.current_stage,
            &state.sim_core.scenario.flags,
        );
    let default_right_hand_pose = if sh2_core::should_unequip_weapon_in_cutscene(
        enable_cutscene_unequip,
        is_dds_cutscene_active,
    ) {
        sh2_core::JAMES_EMPTY_RIGHT_HAND_POSE
    } else {
        state
            .combat_arena
            .player
            .weapon
            .right_hand_pose_index_for_state(hand_pose_state)
    };
    let default_left_hand_pose = sh2_core::effective_left_hand_pose(
        state.combat_arena.player.weapon,
        hand_pose_state,
        enable_cutscene_unequip,
        is_dds_cutscene_active,
    );
    let (right_hand_pose, left_hand_pose) = sh2_core::campaign::resolve_james_boat_hand_poses(
        is_rowing,
        default_right_hand_pose,
        default_left_hand_pose,
    );

    if let Some(ref mut jms) = state.character {
        let vis = if state.active_maria && state.maria.is_some() {
            PlayerMeshVisibility::FullBody
        } else {
            visibility
        };
        jms.gpu_mesh.set_player_visibility(vis);
        // `PlayerCheckModelParts` (`SLUS_202.28` `0x00109958`): pocket flashlight (`pose_index == 0x15` = 21)
        // is only shown when James possesses the flashlight item (`item 0x12`, Wood Side Apt Rm 205).
        jms.gpu_mesh
            .set_pose_visible(0x15, state.sim_core.scenario.has_flashlight());
        // `PlayerCheckModelParts` (`0x001098d0` / `sh2pc.exe` `FUN_0052fa50`) + `CutsceneUnequip`
        // (`RemoveWeaponFromCutscene.cpp`): set both right (`3..=13`) and left (`14..=20`) hand poses.
        jms.gpu_mesh.set_right_hand_pose(right_hand_pose);
        jms.gpu_mesh.set_left_hand_pose(left_hand_pose);
    }
    if let Some(ref mut mar) = state.maria {
        let vis = if state.active_maria {
            visibility
        } else {
            PlayerMeshVisibility::FullBody
        };
        mar.gpu_mesh.set_player_visibility(vis);
    }

    let active_char = if state.active_maria {
        state.maria.as_ref().or(state.character.as_ref())
    } else {
        state.character.as_ref().or(state.maria.as_ref())
    };
    let pose_slice = active_char.map(|c| {
        if !c.pose_scratch.is_empty() {
            c.pose_scratch.as_slice()
        } else {
            c.model.initial_matrices.as_slice()
        }
    });
    state.sim_core.set_player_skeleton_pose(pose_slice);
}

/// Uploads the active sub-frame view/projection matrices, FOV, eye position, and perspective
/// near-clip (`DrawEnvData::effective_clip_near()` in Rail/cutscenes, `8.0` FPS, `25.0` OTS)
/// to `RenderContext` (`SH2-93`, `SH2-522`).
pub(crate) fn update_camera_uniforms(
    state: &mut AppState,
    alpha: f32,
    cutscene_camera_override: Option<CutsceneCameraSnapshot>,
) {
    let resolved_near_clip = resolve_active_camera_near_clip_mm(state, alpha);

    #[cfg(feature = "dev-tools")]
    let photo_cam_override = state.photo_mode.active.then(|| {
        let cam = &state.photo_mode.camera;
        (
            cam.view_matrix(),
            cam.fov_y_radians(),
            cam.eye,
            STANDARD_NEAR_CLIP_UNITS,
        )
    });
    #[cfg(not(feature = "dev-tools"))]
    let photo_cam_override: Option<(glam::Mat4, f32, glam::Vec3, f32)> = None;

    #[cfg(feature = "dev-tools")]
    let mirror_cam_override = crate::retail_mirror_hud::active_mirror_camera_override(state)
        .map(|c| (c.view_matrix(), c.fov_y_radians, c.eye, resolved_near_clip));
    #[cfg(not(feature = "dev-tools"))]
    let mirror_cam_override: Option<(glam::Mat4, f32, glam::Vec3, f32)> = None;

    let (view, fov, cam_pos, near_clip) = if let Some(photo_cam) = photo_cam_override {
        photo_cam
    } else if let Some(mirror_cam) = mirror_cam_override {
        mirror_cam
    } else {
        match cutscene_camera_override {
            Some(cs_cam)
                if state.campaign_orchestrator.is_some()
                    || matches!(
                        state.sim_core.modern_camera.handoff,
                        ExternalCameraHandoff::CutsceneLocked { .. }
                    ) =>
            {
                (
                    cs_cam.view_matrix(),
                    cs_cam.fov_y_radians,
                    cs_cam.eye,
                    resolved_near_clip,
                )
            }
            _ => (
                state.sim_core.active_view_matrix(alpha),
                state.sim_core.active_fov_y(alpha),
                state.sim_core.active_camera_eye(alpha),
                resolved_near_clip,
            ),
        }
    };
    let far_clip = resolve_active_camera_far_clip_mm(state);
    let (proj, inv_proj) = state
        .render_ctx
        .perspective_projection(fov, near_clip, far_clip);
    state
        .render_ctx
        .update_camera(proj * view, inv_proj, cam_pos);
}

/// Resolves the active camera perspective near-clip distance in PS2 world mm (`SH2-522`),
/// mirroring [`resolve_active_camera_far_clip_mm`]:
/// - In `ClassicPs2Rail` and locked `DramaDemo` / `ScriptedEventLocked` cutscene cameras, uses
///   [`DrawEnvData::effective_clip_near`] (`SLUS_202.28` `SetupDrawEnvData` `0x00251370:399-402`,
///   `sh2pc.exe` `FUN_0047b990` `0x0047b990:9215-9220`: `DrawEnvData+0x98` or `100.0` mm default).
/// - In `FirstPerson` (`8.0` mm `FIRST_PERSON_NEAR_CLIP_UNITS`) and `OverTheShoulder` (`25.0` mm
///   `STANDARD_NEAR_CLIP_UNITS`), delegates to [`sh2_core::SimulationCore::active_near_clip`].
pub(crate) fn resolve_active_camera_near_clip_mm(state: &AppState, alpha: f32) -> f32 {
    let active_demo = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input());
    let locked_ps2_camera = active_demo.is_some()
        || matches!(
            state.sim_core.modern_camera.handoff,
            ExternalCameraHandoff::CutsceneLocked { .. }
                | ExternalCameraHandoff::ScriptedEventLocked { .. }
        );
    let effective_room_code = active_demo
        .map(|s| s.player.info.stage_name)
        .unwrap_or(state.sim_core.scenario.current_room.as_str());
    resolve_camera_near_clip_mm(
        effective_room_code,
        state.sim_core.active_camera_mode(),
        locked_ps2_camera,
        state.sim_core.active_near_clip(alpha),
    )
}

/// Pure near-clip resolver backing [`resolve_active_camera_near_clip_mm`] (`SH2-522`).
#[inline]
pub(crate) fn resolve_camera_near_clip_mm(
    effective_room_code: &str,
    camera_mode: GameplayCameraMode,
    locked_ps2_camera: bool,
    modern_near_clip: f32,
) -> f32 {
    if locked_ps2_camera || camera_mode == GameplayCameraMode::ClassicPs2Rail {
        let (stage_code, room_num) = parse_ps2_stage_and_room(effective_room_code);
        return sh2_core::lighting::lookup_draw_env(stage_code, room_num)
            .map_or(PS2_DEFAULT_CLIP_NEAR_MM, DrawEnvData::effective_clip_near);
    }
    modern_near_clip
}

/// Resolves the active camera perspective far-clip distance in PS2 world mm for the current room,
/// matching [`update_camera_uniforms`] so GPU Z-buffer occlusion tests (e.g. lens flare
/// `shLensFlareLightCenterIsVisible` `0x00187090`) share the exact Reverse-Z projection (`SH2-420`).
pub(crate) fn resolve_active_camera_far_clip_mm(state: &AppState) -> f32 {
    let active_demo = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input());
    let effective_room_code = active_demo
        .map(|s| s.player.info.stage_name)
        .unwrap_or(state.sim_core.scenario.current_room.as_str());
    let (stage_code, room_num) = parse_ps2_stage_and_room(effective_room_code);
    let draw_env = sh2_core::lighting::lookup_draw_env(stage_code, room_num);
    let cutscene_far_clip_override = active_demo
        .and_then(|s| s.player.atmosphere.far_clip_override)
        .or_else(|| {
            state
                .last_stage_predraw
                .fog_override
                .and_then(|ov| ov.clip_far_mm)
        });
    let enable_sh2ee_world_fixes = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;
    sh2_core::lighting::resolve_room_far_clip_mm(
        draw_env,
        cutscene_far_clip_override,
        enable_sh2ee_world_fixes,
        crate::rooms::DEFAULT_CAMERA_Z_FAR,
    )
}

/// Splits a PS2 room code like `"rr21"` or `"ap108"` into `("rr", 21)` for `DrawEnvData` lookup.
pub(super) fn parse_ps2_stage_and_room(room_code: &str) -> (&str, u16) {
    let split_idx = room_code
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(room_code.len());
    let stage = &room_code[..split_idx];
    let num = room_code[split_idx..].parse::<u16>().unwrap_or(0);
    (stage, num)
}
