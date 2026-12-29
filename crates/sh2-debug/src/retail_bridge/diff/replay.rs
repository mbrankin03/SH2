//! Headless `sh2-core` Golden Trace replay driver (`SH2-403`).
//!
//! Feeds recorded retail inputs (`sh2pc.exe` `FUN_0052e4c0` `0x0052e4c0`, `0x01FB7F0C..0x01FB7F2B`)
//! into [`SimulationCore`] under strict `VanillaParity` isolation and asserts configurable
//! per-subsystem tolerances against the recorded retail
//! [`crate::retail_bridge::packet::MirroredSnapshot`] stream via
//! [`super::compare::compare_frame`].

use std::time::Duration;

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{resolve_room_id_for_stage_pos, resolve_stage_manifest, room_area_dir};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::AppConfig;
use sh2_core::event_camera::ps2_projection_from_fov_y;
use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::input::GamepadSnapshot;
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

use crate::retail_bridge::packet::MirroredInput;

pub use super::compare::{compare_frame, PortEnemyState, PortFrameState};
use super::parity_guard::validate_vanilla_parity_config;
use super::trace_io::GoldenTraceFile;
use super::{FrameDivergence, TraceDiffError, TraceDiffReport, TraceDiffTolerances};

/// Convert a recorded `sh2pc.exe` 32-byte `key_now` input block (`FUN_0052e4c0` `0x0052e4c0`,
/// `sh2pc_00520000.c:7725-8060`) into a [`GamepadSnapshot`] for [`SimulationCore`].
///
/// Exact retail axis polarity & scaling:
/// - `stick_x` (`DAT_01fb7f18`, `i8`): clamped to `[-85, 85]` and divided by `85.0`
///   (`sh2pc_00520000.c:7842-7877`), or digital `dpad_left`/`dpad_right` (`-1.0`/`+1.0`).
/// - `stick_y` (`DAT_01fb7f19`, `i8`): negative is forward (`sh2pc_00540000.c:7842`), positive
///   is backward (`sh2pc_00540000.c:7966`), clamped to `[-100, 100]` and divided by `100.0`
///   (`sh2pc_00520000.c:7878-7901`), inverted to `sh2-core`'s positive-forward convention.
/// - Quick turn triggers on rising edge when both `strafe_left` (`L1`, `0x01FB7F26`) and
///   `strafe_right` (`R1`, `0x01FB7F27`) are held simultaneously (`sh2pc_00520000.c:8025-8039`).
#[must_use]
pub fn retail_input_to_gamepad_snapshot(
    input: &MirroredInput,
    prev_input: Option<&MirroredInput>,
) -> GamepadSnapshot {
    let raw_left_stick_x = if input.dpad_left && !input.dpad_right {
        -1.0
    } else if input.dpad_right && !input.dpad_left {
        1.0
    } else {
        (f32::from(input.stick_x).clamp(-85.0, 85.0)) / 85.0
    };

    // Retail `DAT_01fb7f19` is negative for forward; `GamepadSnapshot::raw_left_stick_y` is positive for forward.
    let raw_left_stick_y = if input.dpad_up && !input.dpad_down {
        1.0
    } else if input.dpad_down && !input.dpad_up {
        -1.0
    } else {
        -(f32::from(input.stick_y).clamp(-100.0, 100.0)) / 100.0
    };

    // Right stick scaling: `sh2pc_00520000.c:7902-7949` (`(clamp(|v|, 38, 104) - 38) / 66.0`).
    let norm_rstick = |v: i8| -> f32 {
        let abs = f32::from(v).abs();
        if abs <= 38.0 {
            0.0
        } else {
            let mag = ((abs.min(104.0) - 38.0) / 66.0).clamp(0.0, 1.0);
            if v < 0 {
                -mag
            } else {
                mag
            }
        }
    };

    let both_strafe_now = input.strafe_left && input.strafe_right;
    let both_strafe_prev = prev_input.is_some_and(|p| p.strafe_left && p.strafe_right);

    let mut dpad_held_mask = 0u32;
    if input.dpad_up {
        dpad_held_mask |= PROG_KEY_UP;
    }
    if input.dpad_down {
        dpad_held_mask |= PROG_KEY_DOWN;
    }
    if input.dpad_left {
        dpad_held_mask |= PROG_KEY_LEFT;
    }
    if input.dpad_right {
        dpad_held_mask |= PROG_KEY_RIGHT;
    }

    GamepadSnapshot {
        connected: true,
        raw_left_stick_x,
        raw_left_stick_y,
        raw_right_stick_x: norm_rstick(input.rstick_x),
        raw_right_stick_y: -norm_rstick(input.rstick_y),
        action_triggered: input.action_pressed,
        action_pressed: input.action_held,
        ready_weapon_pressed: input.aim_held,
        strafe_left: input.strafe_left,
        strafe_right: input.strafe_right,
        quick_turn_pressed: both_strafe_now && !both_strafe_prev,
        guard_held: input.run_held,
        search_view_pressed: input.search_view_held,
        dpad_held_mask,
        ..GamepadSnapshot::default()
    }
}

/// Replay a [`GoldenTraceFile`] headlessly through [`SimulationCore`] under strict `VanillaParity`
/// mode and return a [`TraceDiffReport`].
///
/// Fails fast with [`TraceDiffError::VanillaParityViolation`] if any `native-upgrade` or SH2:EE
/// override is enabled on `cfg`.
pub fn run_headless_trace_diff(
    trace: &GoldenTraceFile,
    trace_label: impl Into<String>,
    cfg: &AppConfig,
    tol: &TraceDiffTolerances,
) -> Result<TraceDiffReport, TraceDiffError> {
    validate_vanilla_parity_config(cfg)?;
    if trace.frames.is_empty() {
        return Err(TraceDiffError::EmptyTrace);
    }

    let first = &trace.frames[0];
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.input.config.stick_deadzone = 0.0; // Retail `key_now` is already deadzone-filtered.

    let start_pos = first
        .player
        .as_ref()
        .map(|p| Vec3::from_array(p.pos_mm))
        .unwrap_or(sim.scenario.player_position);
    let start_yaw = first
        .player
        .as_ref()
        .map(|p| p.yaw_rad)
        .unwrap_or(sim.scenario.player_yaw);

    let resolver = AssetPathResolver::resolve();
    let mut current_stage_id = first.stage_id;
    let mut current_room_id = first.room_id;
    if first.stage_id > 0 {
        transition_sim_to_trace_room(
            &mut sim,
            &resolver,
            u16::from(first.stage_id),
            start_pos,
            start_yaw,
        );
    } else {
        sim.snap_player_transform(start_pos, start_yaw);
        sim.camera.reset_to_player(start_pos, start_yaw);
    }
    seed_frame0_camera_if_within_deadband(&mut sim, Vec3::from_array(first.camera.eye_mm));

    let sample_hz = trace.header.sample_hz.max(1);
    let fallback_frame_dt = Duration::from_secs_f64(1.0 / f64::from(sample_hz));

    let mut divergences = Vec::new();
    let mut first_divergence: Option<FrameDivergence> = None;
    let mut max_pos_err_mm = 0.0f32;
    let mut max_yaw_err_deg = 0.0f32;
    let mut max_cam_eye_err_mm = 0.0f32;
    let mut prev_input: Option<&MirroredInput> = None;
    let mut prev_elapsed_ms = first.elapsed_ms;
    // `sh2pc.exe` (`Event/event.c` `event_index`: `1=EV_STAGE_INIT`, `2=EV_LOAD`, `3=EV_FADE_IN`,
    // `4=EV_IN_GAME`) staggers `stage_id`, `player.pos_mm`, and `room_id` across ~6 frames while
    // `event_index` drops from `4` into `1..=3` and gameplay simulation is paused. Track active
    // gameplay (`seen_ev_in_game`) so synthetic unit traces with `event_index == 1` are unaffected
    // while real retail stage transitions skip loading frames and resync once `ev=4` resumes.
    let mut seen_ev_in_game = first.event_index == 4;
    let mut pending_transition_resync = false;

    for (idx, retail) in trace.frames.iter().enumerate() {
        if retail.event_index == 4 {
            seen_ev_in_game = true;
        }
        let is_loading_frame = seen_ev_in_game && matches!(retail.event_index, 1..=3);
        if is_loading_frame {
            pending_transition_resync = true;
            prev_elapsed_ms = retail.elapsed_ms;
            prev_input = retail.input.as_ref();
            continue;
        }

        if idx > 0 {
            let stage_changed = retail.stage_id > 0 && retail.stage_id != current_stage_id;
            let room_changed =
                retail.stage_id > 0 && retail.room_id != 0 && retail.room_id != current_room_id;
            if pending_transition_resync || stage_changed || room_changed {
                pending_transition_resync = false;
                current_stage_id = retail.stage_id;
                current_room_id = retail.room_id;
                let entry_pos = retail
                    .player
                    .as_ref()
                    .map(|p| Vec3::from_array(p.pos_mm))
                    .unwrap_or(sim.scenario.player_position);
                let entry_yaw = retail
                    .player
                    .as_ref()
                    .map(|p| p.yaw_rad)
                    .unwrap_or(sim.scenario.player_yaw);
                transition_sim_to_trace_room(
                    &mut sim,
                    &resolver,
                    u16::from(retail.stage_id),
                    entry_pos,
                    entry_yaw,
                );
            } else {
                if let Some(ref input) = retail.input {
                    let snap = retail_input_to_gamepad_snapshot(input, prev_input);
                    sim.input.set_host_gamepad_state(snap);
                } else {
                    sim.input.set_host_gamepad_state(GamepadSnapshot::default());
                }
                let dt = if retail.elapsed_ms > prev_elapsed_ms {
                    let delta_ms = (retail.elapsed_ms - prev_elapsed_ms).min(250);
                    Duration::from_millis(delta_ms)
                } else {
                    fallback_frame_dt
                };
                sim.update(dt);
            }
        }
        prev_elapsed_ms = retail.elapsed_ms;
        prev_input = retail.input.as_ref();

        let port_state = extract_port_frame_state(&sim);
        let (frame_divs, pos_err, yaw_err, cam_err) = compare_frame(retail, &port_state, tol);
        max_pos_err_mm = max_pos_err_mm.max(pos_err);
        max_yaw_err_deg = max_yaw_err_deg.max(yaw_err);
        max_cam_eye_err_mm = max_cam_eye_err_mm.max(cam_err);

        for d in frame_divs {
            if first_divergence.is_none() {
                first_divergence = Some(d.clone());
            }
            if tol.max_divergences == 0 || divergences.len() < tol.max_divergences {
                divergences.push(d);
            }
        }
    }

    Ok(TraceDiffReport {
        trace_label: trace_label.into(),
        game_version: trace.header.game_version.clone(),
        sh2ee_loaded_in_trace: trace.header.environment.sh2ee_loaded,
        frames_replayed: trace.frames.len(),
        passed: first_divergence.is_none(),
        first_divergence,
        divergences,
        max_pos_err_mm,
        max_yaw_err_deg,
        max_cam_eye_err_mm,
    })
}

/// Seeds `sim.camera`'s Frame-0 eye position from `retail_eye` strictly when it lies within
/// `vcRenewalCamData`'s XZ arrival deadband (`SLUS_202.28` `0x0019c840` / `sh2pc.exe` `FUN_0051c100`
/// `0x0051c100`: `0.1 / 0.002 = 50.0` mm plus single-tick IEEE-754 `f32` ULP stall margin) and
/// matches `ideal_eye.y` within half an `f32` ULP.
///
/// Bails out for `SelfView` (where `vcRenewalCamData` skips the deadband under `VC_WARP_CAM_F`
/// `0x04` at `view/vc_main.c:3417` / `sh2pc_00510000.c:8861-8873` and `step/mod.rs` forces
/// `warp_cam = true`) and for non-finite `retail_eye` or `ideal_eye`. Larger offsets are left
/// unseeded so genuine Frame-0 camera bugs still fail loud.
pub(super) fn seed_frame0_camera_if_within_deadband(sim: &mut SimulationCore, retail_eye: Vec3) {
    if sim.camera.mv_type == sh2_core::camera::CameraMovementType::SelfView {
        return;
    }
    let ideal_eye = sim.camera.curr_snapshot.eye;
    if !retail_eye.is_finite() || !ideal_eye.is_finite() {
        return;
    }
    let half_ulp_y =
        sh2_core::camera::kinematics::f32_half_ulp(ideal_eye.y.abs().max(retail_eye.y.abs()));
    if (retail_eye.y - ideal_eye.y).abs() > half_ulp_y {
        return;
    }
    let dist_xz = (retail_eye.x - ideal_eye.x).hypot(retail_eye.z - ideal_eye.z);
    let stall_radius_mm = sim.camera.vc_renewal_xz_stall_radius_mm(retail_eye);
    if dist_xz <= stall_radius_mm {
        sim.camera.seed_trace_initial_eye(retail_eye);
    }
}

/// Resolves the canonical retail `.cld` relative path for `room_id` (e.g. `"er01"` ->
/// `"bg/er/er01.cld"`, `"ma01"` -> `"bg2/ma/ma01.cld"`).
///
/// Note: `room_area_dir(room)` already includes the `"bg/"` or `"bg2/"` prefix.
#[must_use]
pub(super) fn resolve_trace_room_cld_path(room_id: &str) -> String {
    let area = room_area_dir(room_id);
    format!("{area}/{room_id}.cld")
}

/// Transitions `sim` to the exact retail room for `(stage_id, entry_pos, entry_yaw)`, resolving
/// the indoor/outdoor room code for `.cam` loading and loading its `.cld` collision world.
fn transition_sim_to_trace_room(
    sim: &mut SimulationCore,
    resolver: &AssetPathResolver,
    stage_id: u16,
    entry_pos: Vec3,
    entry_yaw: f32,
) {
    let resolved_room = resolve_room_id_for_stage_pos(stage_id, entry_pos.to_array());
    let manifest = resolve_stage_manifest(stage_id, resolved_room.as_deref(), false, false);
    sim.transition_stage_with_camera(
        stage_id,
        "trace_transition",
        Some(manifest.room_id.as_str()),
        entry_pos,
        entry_yaw,
        false,
    );
    load_room_cld_into_sim(sim, resolver);
}

fn load_room_cld_into_sim(sim: &mut SimulationCore, resolver: &AssetPathResolver) {
    let room = sim.scenario.current_room.as_str();
    let rel = resolve_trace_room_cld_path(room);
    if let Some(path) = resolver.resolve_file(&rel) {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(cld) = parse_cld(&bytes) {
                sim.collision = CollisionWorld::from_cld(&cld);
            }
        }
    }
}

fn extract_port_frame_state(sim: &SimulationCore) -> PortFrameState {
    let cam = &sim.camera.curr_snapshot;
    let pos_arr = sim.scenario.player_position.to_array();
    let by_pos = u32::from(sh2_core::campaign::room_name::room_name_for_stage_pos(
        sim.scenario.current_stage,
        pos_arr,
    ));
    let room_id = if by_pos != 0 {
        by_pos
    } else {
        sh2_core::fog::room_id_from_stage_code(&sim.scenario.current_room)
    };
    PortFrameState {
        room_id,
        player_pos_mm: pos_arr,
        player_yaw_rad: sim.scenario.player_yaw,
        camera_eye_mm: cam.eye.to_array(),
        camera_target_mm: cam.target.to_array(),
        camera_fov_scr_z: ps2_projection_from_fov_y(cam.fov_y),
        enemies: Vec::new(),
        bgm_id: 0,
        active_se_ids: Vec::new(),
        active_effect2_class_ids: Vec::new(),
    }
}
