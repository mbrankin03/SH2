//! Headless `sh2-core` Golden Trace replay driver and per-subsystem comparator (`SH2-403`).
//!
//! Feeds recorded retail inputs (`sh2pc.exe` `FUN_0052e4c0` `0x0052e4c0`, `0x01FB7F0C..0x01FB7F2B`)
//! into [`SimulationCore`] under strict `VanillaParity` isolation and asserts configurable
//! per-subsystem tolerances against the recorded retail [`MirroredSnapshot`] stream.

use std::collections::BTreeSet;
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

use crate::retail_bridge::packet::{MirroredInput, MirroredSnapshot};

use super::parity_guard::validate_vanilla_parity_config;
use super::trace_io::GoldenTraceFile;
use super::{
    FrameDivergence, TraceDiffError, TraceDiffReport, TraceDiffTolerances, TraceSubsystem,
};

/// Active enemy actor snapshot produced by `sh2-core` for per-frame comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct PortEnemyState {
    /// Archetype / kind ID (`SubCharacter.kind`, e.g., `0x200..0x20d`).
    pub kind: i16,
    /// Primary status / FSM state bitfield (`SubCharacter.status`).
    pub status: u32,
    /// Current HP (`SubCharacter.battle.hp`).
    pub hp: f32,
}

/// Complete single-frame state extracted from `sh2-core` (or injected in tests) for comparison
/// against a retail [`MirroredSnapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct PortFrameState {
    /// Active numeric room ID (`RoomID` / `room_id_from_stage_code`).
    pub room_id: u32,
    /// Player world position in PS2 millimeters `[X, Y, Z]`.
    pub player_pos_mm: [f32; 3],
    /// Player facing yaw in radians.
    pub player_yaw_rad: f32,
    /// Camera eye position in PS2 millimeters `[X, Y, Z]`.
    pub camera_eye_mm: [f32; 3],
    /// Camera look-at target in PS2 millimeters `[X, Y, Z]`.
    pub camera_target_mm: [f32; 3],
    /// Camera projection focal distance `scr_z` in pixels (`448.0` default, `FUN_0051d2b0`).
    pub camera_fov_scr_z: f32,
    /// Active enemy actors (excluding the player slot).
    pub enemies: Vec<PortEnemyState>,
    /// Active BGM track/page ID (`0` when silent / not tracked).
    pub bgm_id: i32,
    /// Active 2D/3D SE IDs playing on this frame.
    pub active_se_ids: Vec<i32>,
    /// Active `Effect2` (`hh_class_manager`) class IDs present on this frame.
    pub active_effect2_class_ids: Vec<u32>,
}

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

/// Compare a single retail [`MirroredSnapshot`] against [`PortFrameState`] using `tol`.
///
/// Returns every subsystem divergence detected on this frame, along with numeric error metrics
/// `(pos_err_mm, yaw_err_deg, cam_eye_err_mm)` for aggregate peak-delta tracking.
#[must_use]
pub fn compare_frame(
    retail: &MirroredSnapshot,
    port: &PortFrameState,
    tol: &TraceDiffTolerances,
) -> (Vec<FrameDivergence>, f32, f32, f32) {
    let mut divs = Vec::new();
    let frame_idx = retail.frame_idx;
    let elapsed_ms = retail.elapsed_ms;

    // 1. Room ID (exact)
    if tol.check_room_id && retail.room_id != 0 && port.room_id != retail.room_id {
        divs.push(FrameDivergence {
            frame_idx,
            elapsed_ms,
            subsystem: TraceSubsystem::RoomId,
            expected: format!("{:#04x}", retail.room_id),
            actual: format!("{:#04x}", port.room_id),
            delta: None,
            tolerance: None,
        });
    }

    // 2. Player position & yaw
    let mut pos_err_mm = 0.0f32;
    let mut yaw_err_deg = 0.0f32;
    if let Some(ref player) = retail.player {
        pos_err_mm = vec3_dist_mm(player.pos_mm, port.player_pos_mm);
        if exceeds_tol(pos_err_mm, tol.pos_mm) {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::Position,
                expected: fmt_vec3(player.pos_mm),
                actual: fmt_vec3(port.player_pos_mm),
                delta: Some(pos_err_mm),
                tolerance: Some(tol.pos_mm),
            });
        }

        yaw_err_deg = shortest_angle_delta_deg(player.yaw_rad, port.player_yaw_rad);
        if exceeds_tol(yaw_err_deg, tol.yaw_deg) {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::Yaw,
                expected: format!("{:.3} deg", player.yaw_rad.to_degrees()),
                actual: format!("{:.3} deg", port.player_yaw_rad.to_degrees()),
                delta: Some(yaw_err_deg),
                tolerance: Some(tol.yaw_deg),
            });
        }
    }

    // 3. Camera eye / target / FOV (scr_z)
    let mut cam_eye_err_mm = 0.0f32;
    if tol.check_camera {
        cam_eye_err_mm = vec3_dist_mm(retail.camera.eye_mm, port.camera_eye_mm);
        if exceeds_tol(cam_eye_err_mm, tol.camera_eye_mm) {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::CameraEye,
                expected: fmt_vec3(retail.camera.eye_mm),
                actual: fmt_vec3(port.camera_eye_mm),
                delta: Some(cam_eye_err_mm),
                tolerance: Some(tol.camera_eye_mm),
            });
        }

        let target_err_mm = vec3_dist_mm(retail.camera.target_mm, port.camera_target_mm);
        if exceeds_tol(target_err_mm, tol.camera_target_mm) {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::CameraTarget,
                expected: fmt_vec3(retail.camera.target_mm),
                actual: fmt_vec3(port.camera_target_mm),
                delta: Some(target_err_mm),
                tolerance: Some(tol.camera_target_mm),
            });
        }

        if retail.camera.fov > 0.0 {
            let fov_err = (retail.camera.fov - port.camera_fov_scr_z).abs();
            if exceeds_tol(fov_err, tol.camera_fov_scr_z) {
                divs.push(FrameDivergence {
                    frame_idx,
                    elapsed_ms,
                    subsystem: TraceSubsystem::CameraFov,
                    expected: format!("{:.2}", retail.camera.fov),
                    actual: format!("{:.2}", port.camera_fov_scr_z),
                    delta: Some(fov_err),
                    tolerance: Some(tol.camera_fov_scr_z),
                });
            }
        }
    }

    // 4. Enemies (exclude player slot index 0 / kind < 0x200)
    if tol.check_enemies {
        let retail_enemies: Vec<_> = retail.actors.iter().filter(|a| a.kind >= 0x200).collect();
        if retail_enemies.len() != port.enemies.len() {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::EnemyState,
                expected: format!("{} enemy actor(s)", retail_enemies.len()),
                actual: format!("{} enemy actor(s)", port.enemies.len()),
                delta: None,
                tolerance: None,
            });
        } else {
            for (r, p) in retail_enemies.iter().zip(port.enemies.iter()) {
                if r.kind != p.kind || r.status != p.status {
                    divs.push(FrameDivergence {
                        frame_idx,
                        elapsed_ms,
                        subsystem: TraceSubsystem::EnemyState,
                        expected: format!("kind={:#05x} status={:#x}", r.kind, r.status),
                        actual: format!("kind={:#05x} status={:#x}", p.kind, p.status),
                        delta: None,
                        tolerance: None,
                    });
                }
                let hp_err = (r.hp - p.hp).abs();
                if exceeds_tol(hp_err, tol.enemy_hp) {
                    divs.push(FrameDivergence {
                        frame_idx,
                        elapsed_ms,
                        subsystem: TraceSubsystem::EnemyHp,
                        expected: format!("kind={:#05x} hp={:.2}", r.kind, r.hp),
                        actual: format!("kind={:#05x} hp={:.2}", p.kind, p.hp),
                        delta: Some(hp_err),
                        tolerance: Some(tol.enemy_hp),
                    });
                }
            }
        }
    }

    // 5. Audio BGM & SE IDs
    if tol.check_audio_bgm && retail.audio.bgm_id != 0 && port.bgm_id != retail.audio.bgm_id {
        divs.push(FrameDivergence {
            frame_idx,
            elapsed_ms,
            subsystem: TraceSubsystem::AudioBgm,
            expected: format!("bgm_id={}", retail.audio.bgm_id),
            actual: format!("bgm_id={}", port.bgm_id),
            delta: None,
            tolerance: None,
        });
    }

    if tol.check_audio_se {
        let retail_se: BTreeSet<i32> = retail
            .audio
            .se_2d_channels
            .iter()
            .map(|c| c.se_id)
            .chain(retail.audio.se_3d_channels.iter().map(|c| c.se_id))
            .filter(|&id| id != 0)
            .collect();
        let port_se: BTreeSet<i32> = port
            .active_se_ids
            .iter()
            .copied()
            .filter(|&id| id != 0)
            .collect();
        if retail_se != port_se {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::AudioSe,
                expected: format!("{retail_se:?}"),
                actual: format!("{port_se:?}"),
                delta: None,
                tolerance: None,
            });
        }
    }

    // 6. Effect2 VFX class spawns
    if tol.check_effect2 {
        let retail_fx: BTreeSet<u32> = retail.effect2.iter().map(|e| e.class_id).collect();
        let port_fx: BTreeSet<u32> = port.active_effect2_class_ids.iter().copied().collect();
        if retail_fx != port_fx {
            divs.push(FrameDivergence {
                frame_idx,
                elapsed_ms,
                subsystem: TraceSubsystem::Effect2,
                expected: format!("{retail_fx:?}"),
                actual: format!("{port_fx:?}"),
                delta: None,
                tolerance: None,
            });
        }
    }

    (divs, pos_err_mm, yaw_err_deg, cam_eye_err_mm)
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

    let sample_hz = trace.header.sample_hz.max(1);
    let fallback_frame_dt = Duration::from_secs_f64(1.0 / f64::from(sample_hz));

    let mut divergences = Vec::new();
    let mut first_divergence: Option<FrameDivergence> = None;
    let mut max_pos_err_mm = 0.0f32;
    let mut max_yaw_err_deg = 0.0f32;
    let mut max_cam_eye_err_mm = 0.0f32;
    let mut prev_input: Option<&MirroredInput> = None;
    let mut prev_elapsed_ms = first.elapsed_ms;

    for (idx, retail) in trace.frames.iter().enumerate() {
        if idx > 0 {
            let stage_changed = retail.stage_id > 0 && retail.stage_id != current_stage_id;
            let room_changed =
                retail.stage_id > 0 && retail.room_id != 0 && retail.room_id != current_room_id;
            if stage_changed || room_changed {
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

#[inline]
fn exceeds_tol(err: f32, tol: f32) -> bool {
    !err.is_finite() || err > tol
}

fn vec3_dist_mm(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from_array(a).distance(Vec3::from_array(b))
}

fn shortest_angle_delta_deg(a_rad: f32, b_rad: f32) -> f32 {
    let mut diff = (a_rad - b_rad) % std::f32::consts::TAU;
    if diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    } else if diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    diff.abs().to_degrees()
}

fn fmt_vec3(v: [f32; 3]) -> String {
    format!("({:.2}, {:.2}, {:.2})", v[0], v[1], v[2])
}
