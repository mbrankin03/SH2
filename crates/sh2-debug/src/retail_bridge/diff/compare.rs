//! Single-frame subsystem comparator for headless Golden Trace Diffs (`SH2-403`).
//!
//! Compares a recorded retail [`MirroredSnapshot`] against a [`PortFrameState`] snapshot
//! extracted from `sh2-core` using configurable [`TraceDiffTolerances`].

use std::collections::BTreeSet;

use glam::Vec3;

use crate::retail_bridge::packet::MirroredSnapshot;

use super::{FrameDivergence, TraceDiffTolerances, TraceSubsystem};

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
    /// Active numeric room ID (`RoomID` / `room_name_for_stage_pos`).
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
