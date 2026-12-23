//! Thin `sh2-app` runtime hook for Live Retail Shadow Mirror (`--mirror-retail [port]`, `SH2-401`).
//!
//! All UDP packet parsing, `VanillaParity` profile isolation, and delta math live in
//! `sh2_debug::retail_bridge`. This module only wires the receiver into `AppState`:
//! - Forces `MirrorVisualMode::VanillaPs2` (`EnhancedPreset::Ps2Authentic`) on startup so modern
//!   `native-upgrade` features never cause false parity diffs.
//! - Applies mirrored retail player `(x, y, z, yaw)` via `sim_core.snap_player_transform`.
//! - Supplies `CutsceneCameraSnapshot` from retail `vcWork` when `MirrorCameraSource::RetailMirrored`
//!   is selected (`F12` toggles `RetailMirrored` ↔ `LocalVcCalc`).
//! - Cycles the 3-way visual profile on `F11` (`VanillaPs2` → `Sh2eeMatched` → `ModernPreview`).

use glam::Vec3;
use sh2_core::config::AppConfig;
use sh2_core::cutscene::CutsceneCameraSnapshot;
use sh2_debug::{
    build_config_for_mirror_mode, compute_mirror_deltas, format_mirror_hud_lines,
    MirrorCameraSource, MirrorVisualMode, RetailMirrorReceiver, RetailParityBundleData,
};
use winit::keyboard::KeyCode;

use crate::state::AppState;

/// Runtime state attached to [`AppState`] when `--mirror-retail` is active.
pub struct RetailMirrorRuntime {
    /// Non-blocking UDP receiver bound to `127.0.0.1:<port>`.
    pub receiver: RetailMirrorReceiver,
    /// Snapshot of the user's saved `AppConfig` before `VanillaPs2` parity override was applied.
    pub user_saved_config: AppConfig,
    /// Last logged HUD status string (prevents spamming logs every frame).
    last_hud_summary: String,
    /// Last applied `(stage_id, room_id)` pair for automatic stage/room following.
    last_synced_stage_room: Option<(u16, u32)>,
    /// Whether the first packet diagnostic line has been logged.
    logged_first_packet: bool,
}

/// Initialize [`RetailMirrorRuntime`] if `--mirror-retail` was requested, and override
/// `startup_config` to strict [`MirrorVisualMode::VanillaPs2`] (`EnhancedPreset::Ps2Authentic`).
pub(crate) fn init_retail_mirror(
    port: Option<u16>,
    startup_config: &mut AppConfig,
) -> Option<RetailMirrorRuntime> {
    let port = port?;
    let user_saved_config = startup_config.clone();
    *startup_config =
        build_config_for_mirror_mode(MirrorVisualMode::VanillaPs2, &user_saved_config);
    match RetailMirrorReceiver::bind(port) {
        Ok(receiver) => {
            tracing::info!(
                "[SH2 RETAIL MIRROR] Bound UDP 127.0.0.1:{} | {} | F11: Cycle Visual Mode | F12: Toggle Camera Source",
                receiver.port(),
                receiver.visual_mode().hud_badge()
            );
            Some(RetailMirrorRuntime {
                receiver,
                user_saved_config,
                last_hud_summary: String::new(),
                last_synced_stage_room: None,
                logged_first_packet: false,
            })
        }
        Err(err) => {
            tracing::error!("[SH2 RETAIL MIRROR] Failed to bind UDP 127.0.0.1:{port}: {err}");
            None
        }
    }
}

/// Apply `startup_config` (already forced to `VanillaPs2` when `--mirror-retail` is active) to
/// `menu_ctrl.options_menu` so runtime render/fog/lighting/audio flags do not revert to the disk
/// `sh2_config.json` loaded inside `init_menu_and_audio`.
pub(crate) fn sync_retail_mirror_boot_config(
    retail_mirror: Option<&RetailMirrorRuntime>,
    menu_ctrl: &mut crate::menu_controller::AppMenuController,
    startup_config: &AppConfig,
) {
    if retail_mirror.is_some() {
        apply_mirror_config_to_menu(menu_ctrl, startup_config);
    }
}

fn apply_mirror_config_to_menu(
    menu_ctrl: &mut crate::menu_controller::AppMenuController,
    cfg: &AppConfig,
) {
    menu_ctrl.options_menu.original_config = cfg.clone();
    menu_ctrl.options_menu.draft_config = cfg.clone();
    menu_ctrl.config_applied_pending = Some(cfg.clone());
}

/// Poll incoming retail UDP packets once per frame, auto-sync stage/room, mirror James's pose,
/// and log live deltas.
pub(crate) fn step_retail_mirror_frame(state: &mut AppState) {
    let in_game = state.menu_ctrl.in_game_active;
    let (updated, pkt, pending_warp) = {
        let Some(ref mut mirror) = state.retail_mirror else {
            return;
        };
        let updated = mirror.receiver.poll();
        let Some(pkt) = mirror.receiver.latest().cloned() else {
            return;
        };
        let stage_id = u16::from(pkt.snapshot.stage_id);
        let room_id = pkt.snapshot.room_id;
        if !mirror.logged_first_packet {
            mirror.logged_first_packet = true;
            tracing::info!(
                "[SH2 RETAIL MIRROR] First packet received: stage={} room={:#04x} transition={} sh2ee={}",
                stage_id,
                room_id,
                pkt.snapshot.transition_state,
                pkt.sh2ee_loaded
            );
        }
        let stage_valid = (1..=58).contains(&stage_id);
        let changed = !in_game || mirror.last_synced_stage_room != Some((stage_id, room_id));
        let ready = !in_game || pkt.snapshot.transition_state == 0;
        let warp = if updated && stage_valid && changed && ready {
            mirror.last_synced_stage_room = Some((stage_id, room_id));
            Some((stage_id, room_id))
        } else {
            None
        };
        (updated, pkt, warp)
    };

    if let Some((stage_id, room_id)) = pending_warp {
        let player_pos = pkt
            .snapshot
            .player
            .as_ref()
            .map(|p| p.pos_mm)
            .unwrap_or([0.0, 0.0, 0.0]);
        let player_yaw = pkt
            .snapshot
            .player
            .as_ref()
            .map(|p| p.yaw_rad)
            .unwrap_or(0.0);
        let room_code =
            sh2_core::campaign::stage_loader::resolve_room_id_for_stage_pos(stage_id, player_pos);
        let scenario = if stage_id >= 53 {
            sh2_core::ScenarioKind::BornFromAWish
        } else {
            sh2_core::ScenarioKind::LetterFromSilentHeaven
        };
        tracing::info!(
            "[SH2 RETAIL MIRROR] Auto-syncing stage={stage_id} room={room_id:#04x} ({room_code:?})"
        );
        crate::dev_console_hud::warp_to_stage_raw(
            state, stage_id, room_code, player_pos, player_yaw, scenario,
        );
    } else if updated {
        if pkt.snapshot.cutscene_id == 0 {
            skip_local_cutscene_if_active(state);
        }
        if let Some(ref player) = pkt.snapshot.player {
            state
                .sim_core
                .snap_player_transform(Vec3::from_array(player.pos_mm), player.yaw_rad);
        }
    }

    let (local_pos, _) = state.sim_core.interpolated_player_pose(1.0);
    let cam_snap = state.sim_core.active_camera_snapshot(1.0);
    let local_eye = cam_snap.eye;
    let local_fov = cam_snap.fov_y.to_degrees();
    let local_fog_near = state.active_fog_telemetry.fog_near_mm;
    let local_fog_far = state.active_fog_telemetry.fog_far_mm;
    let deltas = compute_mirror_deltas(
        &pkt,
        local_pos.to_array(),
        local_eye.to_array(),
        local_fov,
        local_fog_near,
        local_fog_far,
    );
    if let Some(ref mut mirror) = state.retail_mirror {
        let lines = format_mirror_hud_lines(&mirror.receiver, Some(&deltas));
        let summary = lines.join(" | ");
        if summary != mirror.last_hud_summary && pkt.snapshot.frame_idx.is_multiple_of(30) {
            tracing::info!("{summary}");
            mirror.last_hud_summary = summary;
        }
    }
}

fn skip_local_cutscene_if_active(state: &mut AppState) {
    let mut skipped = false;
    if let Some(mut session) = state.drama_demo_session.take() {
        session.player.skip();
        state.sim_core.sync_cutscene_handoff(None);
        skipped = true;
    }
    if state.fmv_session.take().is_some() {
        state.async_loader.pending_fmv = None;
        skipped = true;
    }
    if let Some(ref mut orch) = state.campaign_orchestrator {
        if matches!(
            orch.phase,
            sh2_core::campaign::CampaignPhase::FmvPlayback { .. }
                | sh2_core::campaign::CampaignPhase::DramaDemo { .. }
        ) {
            orch.phase = sh2_core::campaign::CampaignPhase::ActiveGameplay;
            state.sim_core.sync_cutscene_handoff(None);
            skipped = true;
        }
    }
    if skipped {
        if let Some(ref mut eng) = state.audio_engine {
            eng.stop_voice(std::time::Duration::from_millis(40));
        }
        tracing::info!("[SH2 RETAIL MIRROR] Retail cutscene_id=0 — skipped local FMV/DramaDemo to match gameplay.");
    }
}

/// Build a [`CutsceneCameraSnapshot`] from the latest retail `vcWork` camera when
/// [`MirrorCameraSource::RetailMirrored`] is active.
///
/// Converts `sh2pc.exe` `CameraFOV` (`0x01F80FC0`, PS2 projection focal distance `scr_z` in
/// pixels; default `448.0` per `FUN_0045b2a0` / `ChangeClosetSpawn.cpp:63`) via
/// [`sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped`].
pub(crate) fn active_mirror_camera_override(state: &AppState) -> Option<CutsceneCameraSnapshot> {
    let mirror = state.retail_mirror.as_ref()?;
    if mirror.receiver.camera_source() != MirrorCameraSource::RetailMirrored {
        return None;
    }
    let pkt = mirror.receiver.latest()?;
    let cam = &pkt.snapshot.camera;
    let scr_z = if cam.fov.is_finite() && cam.fov > 1.0 {
        cam.fov
    } else {
        sh2_core::camera::kinematics::PS2_DEFAULT_PROJECTION_SCR_Z
    };
    let fov_y_radians = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(scr_z);
    Some(CutsceneCameraSnapshot {
        eye: Vec3::from_array(cam.eye_mm),
        interest: Vec3::from_array(cam.target_mm),
        roll_radians: 0.0,
        plane: scr_z,
        fov_y_radians,
        is_hard_cut: true,
    })
}

/// Handle `F11` (cycle 3-way visual mode) and `F12` (toggle retail vs local `vc_calc` camera)
/// when `--mirror-retail` is active. Returns `true` if the key was consumed.
pub(crate) fn handle_retail_mirror_key(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if !pressed || repeat {
        return false;
    }
    let Some(ref mut mirror) = state.retail_mirror else {
        return false;
    };
    match key_code {
        KeyCode::F11 => {
            let mode = mirror.receiver.cycle_visual_mode();
            let cfg = build_config_for_mirror_mode(mode, &mirror.user_saved_config);
            apply_mirror_config_to_menu(&mut state.menu_ctrl, &cfg);
            tracing::info!(
                "[SH2 RETAIL MIRROR] Visual mode -> {} (parity_valid={})",
                mode.hud_badge(),
                mode.is_parity_valid()
            );
            true
        }
        KeyCode::F12 => {
            let src = mirror.receiver.toggle_camera_source();
            tracing::info!("[SH2 RETAIL MIRROR] Camera source -> {}", src.label());
            true
        }
        _ => false,
    }
}

/// Convert a mirrored retail `SubCharacter` animation frame (`FUN_00539360` / `FUN_00539480`)
/// into a `(frame_a, frame_b, frac)` `.anm` sampling cursor.
pub(crate) fn mirror_anim_cursor_from_actor(
    player: &sh2_debug::MirroredActor,
) -> Option<(u32, u32, f32)> {
    let abs = player.anim_frame_abs;
    if !abs.is_finite() || abs < 0.0 || (player.anim_clip_id == 0 && abs == 0.0) {
        return None;
    }
    let f0 = abs.floor() as u32;
    let frac = (abs - f0 as f32).clamp(0.0, 1.0);
    Some((f0, f0.saturating_add(1), frac))
}

/// Return a 1:1 retail player `.anm` frame cursor `(frame_a, frame_b, frac)` when `--mirror-retail`
/// is active and the latest retail packet reports a valid base-layer `SubCharacter` animation
/// frame (`FUN_00539360` / `FUN_00539480`, `SH2-402`).
pub(crate) fn active_mirror_player_anim_cursor(state: &AppState) -> Option<(u32, u32, f32)> {
    let mirror = state.retail_mirror.as_ref()?;
    let pkt = mirror.receiver.latest()?;
    let player = pkt.snapshot.player.as_ref()?;
    mirror_anim_cursor_from_actor(player)
}

/// Snapshot the active retail mirror packet and live comparison deltas for attachment to an `F10`
/// Playtest Bug Reporter bundle (`SH2-402`).
pub(crate) fn build_retail_parity_bundle_data(state: &AppState) -> Option<RetailParityBundleData> {
    let mirror = state.retail_mirror.as_ref()?;
    let pkt = mirror.receiver.latest()?.clone();
    let (local_pos, _) = state.sim_core.interpolated_player_pose(1.0);
    let cam_snap = state.sim_core.active_camera_snapshot(1.0);
    let deltas = compute_mirror_deltas(
        &pkt,
        local_pos.to_array(),
        cam_snap.eye.to_array(),
        cam_snap.fov_y.to_degrees(),
        state.active_fog_telemetry.fog_near_mm,
        state.active_fog_telemetry.fog_far_mm,
    );
    Some(RetailParityBundleData {
        visual_mode: mirror.receiver.visual_mode().hud_badge().to_string(),
        camera_source: mirror.receiver.camera_source().label().to_string(),
        deltas,
        retail_packet: pkt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::anm::{interpolate_frames_into, parse_anm};
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_debug::MirroredActor;

    fn sample_actor(clip: i16, abs_frame: f32) -> MirroredActor {
        MirroredActor {
            index: 0,
            status: 1,
            kind: 0x0100,
            pos_mm: [0.0; 3],
            yaw_rad: 0.0,
            hp: 100.0,
            pending_damage: 0.0,
            anim_clip_id: clip,
            anim_frame_abs: abs_frame,
            anim_frame_rel: 0.0,
        }
    }

    #[test]
    fn mirror_anim_cursor_decodes_q12_fractional_frames_and_samples_retail_jms_anm() {
        assert_eq!(mirror_anim_cursor_from_actor(&sample_actor(0, 0.0)), None);
        assert_eq!(
            mirror_anim_cursor_from_actor(&sample_actor(0x0161, 112.5)),
            Some((112, 113, 0.5))
        );
        assert_eq!(
            mirror_anim_cursor_from_actor(&sample_actor(1, f32::NAN)),
            None
        );

        let james_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/chr/james",
        );
        let mdl_path = james_dir.join("lll_jms.mdl");
        let anm_path = james_dir.join("jms.anm");
        if !mdl_path.is_file() || !anm_path.is_file() {
            return;
        }
        let mdl_bytes = std::fs::read(&mdl_path).expect("read retail lll_jms.mdl");
        let mdl = parse_mdl(&mdl_bytes).expect("parse retail lll_jms.mdl");
        let anm_bytes = std::fs::read(&anm_path).expect("read retail jms.anm");
        let anm = parse_anm(&anm_bytes, mdl.bone_count as usize, &mdl.parents)
            .expect("parse retail jms.anm");
        let (f0, f1, frac) =
            mirror_anim_cursor_from_actor(&sample_actor(0x0161, 12.25)).expect("valid cursor");
        assert!((f1 as usize) < anm.frames.len());
        let mut out = anm.frames[0].clone();
        interpolate_frames_into(
            &anm.frames[f0 as usize],
            &anm.frames[f1 as usize],
            frac,
            &mut out,
        );
        assert_eq!(out.bones.len(), anm.frames[f0 as usize].bones.len());
        assert!(!out.bones.is_empty());
    }
}
