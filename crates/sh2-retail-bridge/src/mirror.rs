//! Localhost UDP sender streaming `RetailFrameSnapshot` packets to `sh2-app --mirror-retail`
//! (`SH2-401`, Phase 2 of `docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md`).

use std::net::{SocketAddr, UdpSocket};

use serde::{Deserialize, Serialize};

use crate::schema::{RetailFrameSnapshot, RETAIL_BRIDGE_SCHEMA_VERSION};
use crate::signatures::GameVersion;
use crate::Result;

/// Default localhost UDP port for live retail shadow mirroring (`127.0.0.1:47202`).
pub const DEFAULT_MIRROR_PORT: u16 = 47_202;

/// Single UDP datagram envelope sent from `sh2-retail-bridge mirror` to `sh2-app --mirror-retail`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailMirrorPacket {
    /// Wire schema version (`RETAIL_BRIDGE_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Detected `sh2pc.exe` binary version.
    pub game_version: GameVersion,
    /// Whether SH2:EE (`d3d8.dll`) is loaded in the retail process (`false` = strict Vanilla).
    pub sh2ee_loaded: bool,
    /// Live snapshot polled from `sh2pc.exe`.
    pub snapshot: RetailFrameSnapshot,
}

/// Non-blocking localhost UDP sender for live retail mirroring.
pub struct RetailMirrorSender {
    socket: UdpSocket,
    target: SocketAddr,
}

impl RetailMirrorSender {
    /// Bind an ephemeral localhost UDP socket targeting `target`.
    pub fn bind(target: SocketAddr) -> Result<Self> {
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket, target })
    }

    /// Destination UDP address.
    pub fn target(&self) -> SocketAddr {
        self.target
    }

    /// Serialize and transmit `packet` as a single UDP datagram.
    pub fn send(&self, packet: &RetailMirrorPacket) -> Result<usize> {
        let payload = serde_json::to_vec(packet)?;
        Ok(self.socket.send_to(&payload, self.target)?)
    }

    /// Convenience helper building a [`RetailMirrorPacket`] and transmitting it.
    pub fn send_snapshot(
        &self,
        game_version: GameVersion,
        sh2ee_loaded: bool,
        snapshot: RetailFrameSnapshot,
    ) -> Result<usize> {
        let packet = RetailMirrorPacket {
            schema_version: RETAIL_BRIDGE_SCHEMA_VERSION,
            game_version,
            sh2ee_loaded,
            snapshot,
        };
        self.send(&packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_version_serializes_as_plain_string_for_sh2_debug_wire_compat() {
        assert_eq!(
            serde_json::to_string(&GameVersion::V10).expect("serialize V10"),
            "\"V10\""
        );
        assert_eq!(
            serde_json::to_string(&GameVersion::V11).expect("serialize V11"),
            "\"V11\""
        );
        assert_eq!(
            serde_json::to_string(&GameVersion::Dc).expect("serialize Dc"),
            "\"Dc\""
        );
    }
}
