//! Localhost JSON-line TCP control server & client (`127.0.0.1:47203`, `SH2-402`).
//!
//! Under Linux Yama `ptrace_scope = 1`, `process_vm_readv`/`writev` is only permitted from the
//! parent process that spawned `wine sh2pc.exe` (via `--launch`). By hosting [`ControlServer`]
//! inside `sh2-retail-bridge mirror|inspect|record|trainer`, one-shot CLI subcommands (`actors`,
//! `effect2`, `flags`, `item-flag`, `warp`, `set-hp`, `set-camera`, `flashlight`) run from any
//! other terminal with zero `sysctl` or root changes.

mod exec;
#[cfg(test)]
mod tests;

pub use exec::execute_request;

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::poller::RetailPoller;
use crate::process::{MemoryReader, MemoryWriter};
use crate::schema::{RetailActorSnapshot, RetailEffect2Instance};
use crate::{BridgeError, Result};

/// Default localhost TCP port for the parent-process control server (`127.0.0.1:47203`).
pub const DEFAULT_CONTROL_PORT: u16 = 47_203;

/// Single JSON-line request sent by a one-shot CLI subcommand to [`ControlServer`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ControlRequest {
    /// Poll the active player and all active `SubCharacter` actors (including 1:1 animation
    /// `anim_clip_id`, `anim_frame_abs`, `anim_frame_rel`).
    Actors,
    /// Poll active `Effect2` (`hh_class_manager`) instances.
    Effect2 {
        /// Optional case-insensitive class name / ID substring filter.
        filter: Option<String>,
    },
    /// Read or mutate `GameFlagBitfield` (`ev_flag`) or `ItemFlagBitfield`.
    Flags {
        /// `true` for `ItemFlagBitfield`, `false` for `GameFlagBitfield`.
        is_item_flag: bool,
        /// Optional single bit index.
        bit: Option<usize>,
        /// Optional value to write (requires `arm_write == true`).
        set_value: Option<bool>,
        /// Explicit write-arm guard.
        arm_write: bool,
    },
    /// Clean stage/room warp (`FUN_004017e0`) or in-place teleport.
    Warp {
        /// Optional target stage ID (`1..=58`; defaults to current stage).
        target_stage_id: Option<u8>,
        /// Target world position `[X, Y, Z]` in PS2 mm.
        pos_mm: [f32; 3],
        /// Target facing yaw in radians.
        yaw_rad: f32,
        /// `true` for in-place teleport, `false` for clean `FUN_004017e0` reload.
        in_place: bool,
        /// Explicit write-arm guard.
        arm_write: bool,
        /// Bypass the mid-FMV playback guard (`event_index` `0x0e`/`0x0f` in `FUN_00401fc0`).
        #[serde(default)]
        force: bool,
    },
    /// Write HP on the active player or a specific `SubCharacter` slot (`0..32`).
    SetHp {
        /// `true` to target active player (`PlayerWork.player`).
        target_player: bool,
        /// Slot index when `target_player == false`.
        slot: Option<i32>,
        /// Target HP value.
        hp: f32,
        /// Explicit write-arm guard.
        arm_write: bool,
    },
    /// Write live `vcWork` camera eye, target, and optional `scr_z` FOV.
    SetCamera {
        /// Eye position in PS2 mm.
        eye_mm: [f32; 3],
        /// Look-at target in PS2 mm.
        target_mm: [f32; 3],
        /// Optional projection focal distance `scr_z` (retains current FOV if `None`).
        fov: Option<f32>,
        /// Explicit write-arm guard.
        arm_write: bool,
    },
    /// Toggle `FlashlightSwitch` (`0x01F7A806`).
    Flashlight {
        /// Target flashlight state.
        on: bool,
        /// Explicit write-arm guard.
        arm_write: bool,
    },
}

/// Single JSON-line reply returned by [`ControlServer`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ControlResponse {
    /// Human-readable success summary (used by write commands and single-bit queries).
    Ok {
        /// Summary message.
        message: String,
    },
    /// Active player and `SubCharacter` actor table (including animation clip/frame).
    Actors {
        /// Active player snapshot, if valid.
        player: Option<RetailActorSnapshot>,
        /// All active `SubCharacter` slots.
        actors: Vec<RetailActorSnapshot>,
    },
    /// Structured `Effect2` instance list.
    Effect2 {
        /// Active instances matching the optional filter.
        instances: Vec<RetailEffect2Instance>,
    },
    /// Structured list of set flag bit indices.
    FlagBits {
        /// Bit indices currently set to `1`.
        set_bits: Vec<usize>,
    },
    /// Structured error message.
    Err {
        /// Error detail.
        error: String,
    },
}

/// Non-blocking localhost TCP control server hosted by the parent `sh2-retail-bridge` process.
pub struct ControlServer {
    listener: TcpListener,
    addr: SocketAddr,
}

impl ControlServer {
    /// Bind a non-blocking TCP listener on `addr` (e.g., `127.0.0.1:47203`).
    pub fn bind(addr: SocketAddr) -> Result<Self> {
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let actual = listener.local_addr()?;
        Ok(Self {
            listener,
            addr: actual,
        })
    }

    /// Bound socket address.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Drain all pending localhost client connections without blocking and execute each request
    /// against `(poller, reader, writer)`.
    pub fn poll_once<R, W, F>(
        &self,
        poller: &RetailPoller,
        reader: &R,
        writer: &mut W,
        mut set_armed: F,
    ) where
        R: MemoryReader,
        W: MemoryWriter,
        F: FnMut(&mut W, bool),
    {
        loop {
            match self.listener.accept() {
                Ok((stream, _peer)) => {
                    handle_client(stream, poller, reader, writer, &mut set_armed);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }
}

fn handle_client<R, W, F>(
    mut stream: TcpStream,
    poller: &RetailPoller,
    reader: &R,
    writer: &mut W,
    set_armed: &mut F,
) where
    R: MemoryReader,
    W: MemoryWriter,
    F: FnMut(&mut W, bool),
{
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut line = String::new();
    let read_res = {
        let mut br = BufReader::new(&stream);
        br.read_line(&mut line)
    };
    let resp = match read_res {
        Ok(0) => return,
        Ok(_) => match serde_json::from_str::<ControlRequest>(line.trim()) {
            Ok(req) => execute_request(req, poller, reader, writer, set_armed),
            Err(e) => ControlResponse::Err {
                error: format!("invalid control request JSON: {e}"),
            },
        },
        Err(e) => ControlResponse::Err {
            error: format!("control read error: {e}"),
        },
    };
    if let Ok(mut payload) = serde_json::to_vec(&resp) {
        payload.push(b'\n');
        let _ = stream.write_all(&payload);
        let _ = stream.flush();
    }
}

/// Send a single [`ControlRequest`] to a running [`ControlServer`] at `addr` and return its reply.
///
/// Returns `Ok(None)` if no control server is listening on `addr` (`ConnectionRefused`).
pub fn try_send_control_request(
    addr: SocketAddr,
    req: &ControlRequest,
) -> Result<Option<ControlResponse>> {
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(250)) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(BridgeError::Io(e)),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut payload = serde_json::to_vec(req)?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;

    let mut line = String::new();
    let mut br = BufReader::new(&stream);
    br.read_line(&mut line)?;
    let resp: ControlResponse = serde_json::from_str(line.trim())?;
    Ok(Some(resp))
}
