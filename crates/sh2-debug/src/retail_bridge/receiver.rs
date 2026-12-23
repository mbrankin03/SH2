//! Non-blocking localhost UDP receiver and live delta calculator for `sh2-app --mirror-retail`.

use std::io;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

use crate::retail_bridge::packet::{RetailMirrorPacket, RETAIL_MIRROR_SCHEMA_VERSION};
use crate::retail_bridge::profile::{MirrorCameraSource, MirrorVisualMode};

/// Duration after which a silent retail mirror stream is marked [`MirrorConnectionStatus::Stale`].
pub const STALE_TIMEOUT: Duration = Duration::from_secs(2);
const UDP_RECV_BUF_BYTES: usize = 65_535;

/// Live connection state of the retail mirror UDP receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorConnectionStatus {
    /// Socket bound, awaiting first packet from `sh2-retail-bridge mirror`.
    Waiting,
    /// Receiving fresh packets within [`STALE_TIMEOUT`].
    Connected,
    /// Previously received packets, but none arrived within [`STALE_TIMEOUT`].
    Stale,
}

/// Live comparison deltas between retail `sh2pc.exe` and local `sh2-app` state.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MirrorDeltaMetrics {
    /// Euclidean player position delta in PS2 millimeters.
    pub delta_pos_mm: f32,
    /// Euclidean camera eye delta in PS2 millimeters.
    pub delta_cam_eye_mm: f32,
    /// Camera FOV delta (`local - retail`) in degrees.
    pub delta_fov_deg: f32,
    /// Depth-fog near plane delta (`local - retail`) in PS2 millimeters.
    pub delta_fog_near_mm: f32,
    /// Depth-fog far plane delta (`local - retail`) in PS2 millimeters.
    pub delta_fog_far_mm: f32,
}

/// Retail mirror context attached to `F10` Playtest Bug Reporter bundles when `--mirror-retail`
/// is active (`SH2-402`), serialized both inside `telemetry.json` and as `retail_snapshot.json`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RetailParityBundleData {
    /// Active visual parity mode label (`VanillaPs2`, `Sh2eeMatched`, or `ModernPreview`).
    pub visual_mode: String,
    /// Active camera source label (`RetailMirrored` or `LocalVcCalc`).
    pub camera_source: String,
    /// Live local-vs-retail comparison deltas at the moment `F10` was pressed.
    pub deltas: MirrorDeltaMetrics,
    /// Complete mirrored retail packet captured at the moment `F10` was pressed.
    pub retail_packet: RetailMirrorPacket,
}

/// Non-blocking localhost UDP receiver draining packets each frame and keeping the newest state.
pub struct RetailMirrorReceiver {
    socket: UdpSocket,
    port: u16,
    visual_mode: MirrorVisualMode,
    camera_source: MirrorCameraSource,
    latest: Option<RetailMirrorPacket>,
    last_received_at: Option<Instant>,
    packets_received: u64,
    schema_mismatches: u64,
    recv_buf: Vec<u8>,
}

impl RetailMirrorReceiver {
    /// Bind a non-blocking UDP socket on `127.0.0.1:<port>`.
    pub fn bind(port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind(("127.0.0.1", port))?;
        socket.set_nonblocking(true)?;
        let actual_port = socket.local_addr()?.port();
        Ok(Self {
            socket,
            port: actual_port,
            visual_mode: MirrorVisualMode::VanillaPs2,
            camera_source: MirrorCameraSource::RetailMirrored,
            latest: None,
            last_received_at: None,
            packets_received: 0,
            schema_mismatches: 0,
            recv_buf: vec![0u8; UDP_RECV_BUF_BYTES],
        })
    }

    /// Bound localhost UDP port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Active visual parity mode (`VanillaPs2` by default).
    #[must_use]
    pub const fn visual_mode(&self) -> MirrorVisualMode {
        self.visual_mode
    }

    /// Cycle the 3-way visual mode and return the new mode.
    pub fn cycle_visual_mode(&mut self) -> MirrorVisualMode {
        self.visual_mode = self.visual_mode.next();
        self.visual_mode
    }

    /// Active camera source (`RetailMirrored` or `LocalVcCalc`).
    #[must_use]
    pub const fn camera_source(&self) -> MirrorCameraSource {
        self.camera_source
    }

    /// Toggle camera source and return the new source.
    pub fn toggle_camera_source(&mut self) -> MirrorCameraSource {
        self.camera_source = self.camera_source.toggle();
        self.camera_source
    }

    /// Most recently received valid retail packet, if any.
    #[must_use]
    pub fn latest(&self) -> Option<&RetailMirrorPacket> {
        self.latest.as_ref()
    }

    /// Total valid packets received since bind.
    #[must_use]
    pub const fn packets_received(&self) -> u64 {
        self.packets_received
    }

    /// Current connection status (`Waiting`, `Connected`, or `Stale`).
    #[must_use]
    pub fn status(&self) -> MirrorConnectionStatus {
        match self.last_received_at {
            None => MirrorConnectionStatus::Waiting,
            Some(ts) if ts.elapsed() <= STALE_TIMEOUT => MirrorConnectionStatus::Connected,
            Some(_) => MirrorConnectionStatus::Stale,
        }
    }

    /// Drain all queued UDP packets without blocking, retaining the newest valid packet.
    /// Returns `true` if at least one new valid packet arrived during this poll.
    pub fn poll(&mut self) -> bool {
        let mut updated = false;
        loop {
            match self.socket.recv(&mut self.recv_buf) {
                Ok(n) => {
                    if let Ok(pkt) =
                        serde_json::from_slice::<RetailMirrorPacket>(&self.recv_buf[..n])
                    {
                        if pkt.schema_version == RETAIL_MIRROR_SCHEMA_VERSION {
                            self.latest = Some(pkt);
                            self.last_received_at = Some(Instant::now());
                            self.packets_received = self.packets_received.saturating_add(1);
                            updated = true;
                        } else {
                            self.schema_mismatches = self.schema_mismatches.saturating_add(1);
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        updated
    }
}

/// Compute live position, camera, and fog deltas between a retail snapshot and local `sh2-app`.
#[must_use]
pub fn compute_mirror_deltas(
    retail: &RetailMirrorPacket,
    local_player_mm: [f32; 3],
    local_cam_eye_mm: [f32; 3],
    local_fov_deg: f32,
    local_fog_near_mm: f32,
    local_fog_far_mm: f32,
) -> MirrorDeltaMetrics {
    let delta_pos_mm = retail
        .snapshot
        .player
        .as_ref()
        .map(|p| dist3(local_player_mm, p.pos_mm))
        .unwrap_or(0.0);
    let delta_cam_eye_mm = dist3(local_cam_eye_mm, retail.snapshot.camera.eye_mm);
    let retail_fov_deg = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(
        retail.snapshot.camera.fov,
    )
    .to_degrees();
    let delta_fov_deg = local_fov_deg - retail_fov_deg;
    let delta_fog_near_mm = local_fog_near_mm - retail.snapshot.fog.near;
    let delta_fog_far_mm = local_fog_far_mm - retail.snapshot.fog.far;
    MirrorDeltaMetrics {
        delta_pos_mm,
        delta_cam_eye_mm,
        delta_fov_deg,
        delta_fog_near_mm,
        delta_fog_far_mm,
    }
}

/// Format compact HUD overlay lines summarizing mirror status, parity badge, and live deltas.
#[must_use]
pub fn format_mirror_hud_lines(
    receiver: &RetailMirrorReceiver,
    deltas: Option<&MirrorDeltaMetrics>,
) -> Vec<String> {
    let mut lines = Vec::with_capacity(4);
    lines.push(format!(
        "[RETAIL MIRROR :{}] {} | {}",
        receiver.port(),
        receiver.visual_mode().hud_badge(),
        receiver.camera_source().label()
    ));

    match (receiver.status(), receiver.latest()) {
        (MirrorConnectionStatus::Waiting, _) => {
            lines.push(format!(
                "WAITING FOR sh2-retail-bridge mirror --target 127.0.0.1:{}",
                receiver.port()
            ));
        }
        (status, Some(pkt)) => {
            let retail_env = if pkt.sh2ee_loaded {
                "RETAIL: SH2:EE"
            } else {
                "RETAIL: VANILLA"
            };
            let state_tag = if status == MirrorConnectionStatus::Stale {
                "STALE"
            } else {
                "LIVE"
            };
            lines.push(format!(
                "{state_tag} | {retail_env} ({}) | stg={} room={:#04x} ev={} ch={} actors={} se3d={} se2d={}",
                pkt.game_version,
                pkt.snapshot.stage_id,
                pkt.snapshot.room_id,
                pkt.snapshot.event_index,
                pkt.snapshot.chapter_id,
                pkt.snapshot.actors.len(),
                pkt.snapshot.audio.se_3d_channels.len(),
                pkt.snapshot.audio.se_2d_channels.len(),
            ));
            if let Some(d) = deltas {
                lines.push(format!(
                    "DELTAS: dPos={:.1}mm dCamEye={:.1}mm dFOV={:+.2}deg dFogNear={:+.0}mm dFogFar={:+.0}mm",
                    d.delta_pos_mm,
                    d.delta_cam_eye_mm,
                    d.delta_fov_deg,
                    d.delta_fog_near_mm,
                    d.delta_fog_far_mm,
                ));
            }
        }
        (MirrorConnectionStatus::Stale | MirrorConnectionStatus::Connected, None) => {}
    }
    lines
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retail_bridge::packet::{
        MirroredActor, MirroredAudio, MirroredCamera, MirroredFog, MirroredSnapshot,
    };

    fn sample_packet(frame_idx: u64) -> RetailMirrorPacket {
        RetailMirrorPacket {
            schema_version: RETAIL_MIRROR_SCHEMA_VERSION,
            game_version: "V10".to_string(),
            sh2ee_loaded: false,
            snapshot: MirroredSnapshot {
                frame_idx,
                elapsed_ms: frame_idx * 16,
                stage_id: 3,
                room_id: 0x05,
                event_index: 1,
                chapter_id: 0,
                transition_state: 0,
                action_difficulty: 1,
                riddle_difficulty: 1,
                cutscene_id: 0,
                cutscene_pos: 0.0,
                cutscene_timer: 0.0,
                flashlight_on: true,
                inventory_status: 0,
                player_is_dying: 0,
                player_analog_x: 128,
                player: Some(MirroredActor {
                    index: 0,
                    status: 1,
                    kind: 0x0100,
                    pos_mm: [100.0, 0.0, 200.0],
                    yaw_rad: 1.5,
                    hp: 100.0,
                    pending_damage: 0.0,
                    anim_clip_id: 0,
                    anim_frame_abs: 0.0,
                    anim_frame_rel: 0.0,
                }),
                actors: vec![],
                camera: MirroredCamera {
                    eye_mm: [100.0, -1500.0, 2200.0],
                    target_mm: [100.0, -1200.0, 200.0],
                    angles_xy_rad: [0.0, 0.0],
                    fov: 448.0,
                },
                fog: MirroredFog {
                    near: 800.0,
                    far: 18_000.0,
                    active_rgb: 0x0080_8080,
                    base_rgb: 0x0080_8080,
                    speed: 1.0,
                },
                audio: MirroredAudio {
                    bgm_id: 0,
                    se_3d_active_count: 0,
                    se_3d_channels: vec![],
                    se_2d_channels: vec![],
                },
                input: None,
                effect2: vec![],
            },
        }
    }

    #[test]
    fn udp_receiver_drains_queue_and_computes_deltas() {
        let mut rx = RetailMirrorReceiver::bind(0).expect("bind ephemeral port");
        assert_eq!(rx.status(), MirrorConnectionStatus::Waiting);

        let tx = UdpSocket::bind("127.0.0.1:0").expect("bind tx");
        let dst = ("127.0.0.1", rx.port());
        for frame in 1..=3 {
            let bytes = serde_json::to_vec(&sample_packet(frame)).expect("serialize");
            tx.send_to(&bytes, dst).expect("send udp");
        }

        // Brief spin so kernel delivers loopback datagrams
        let mut got = false;
        for _ in 0..20 {
            if rx.poll() {
                got = true;
                if rx.latest().is_some_and(|p| p.snapshot.frame_idx == 3) {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(got);
        assert_eq!(rx.status(), MirrorConnectionStatus::Connected);
        let latest = rx.latest().expect("latest packet");
        assert_eq!(latest.snapshot.frame_idx, 3);

        let retail_fov_deg =
            sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(448.0).to_degrees();
        let d = compute_mirror_deltas(
            latest,
            [103.0, 0.0, 204.0],
            [100.0, -1500.0, 2200.0],
            retail_fov_deg + 2.0,
            1000.0,
            18_000.0,
        );
        assert!((d.delta_pos_mm - 5.0).abs() < 1e-3);
        assert!(d.delta_cam_eye_mm < 1e-3);
        assert!((d.delta_fov_deg - 2.0).abs() < 1e-3);
        assert!((d.delta_fog_near_mm - 200.0).abs() < 1e-3);

        let lines = format_mirror_hud_lines(&rx, Some(&d));
        assert!(lines[0].contains("VANILLA PS2 PARITY (1:1)"));
        assert!(lines[2].contains("dPos=5.0mm"));
    }
}
