//! Localhost JSON-line TCP control server & client (`127.0.0.1:47203`, `SH2-402`).
//!
//! Under Linux Yama `ptrace_scope = 1`, `process_vm_readv`/`writev` is only permitted from the
//! parent process that spawned `wine sh2pc.exe` (via `--launch`). By hosting [`ControlServer`]
//! inside `sh2-retail-bridge mirror|inspect|record|trainer`, one-shot CLI subcommands (`warp`,
//! `effect2`, `flags`, `item-flag`, `set-hp`, `set-camera`, `flashlight`) run from any other
//! terminal with zero `sysctl` or root changes.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::poller::RetailPoller;
use crate::process::{MemoryReader, MemoryWriter};
use crate::schema::RetailEffect2Instance;
use crate::signatures::GAME_FLAG_BYTES;
use crate::trainer::{
    get_bit, set_actor_hp, set_flashlight, set_game_flag_bit, set_item_flag_bit, teleport_player,
    trigger_stage_room_warp, write_camera_pose,
};
use crate::{BridgeError, Result};

/// Default localhost TCP port for the parent-process control server (`127.0.0.1:47203`).
pub const DEFAULT_CONTROL_PORT: u16 = 47_203;

/// Single JSON-line request sent by a one-shot CLI subcommand to [`ControlServer`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ControlRequest {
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
    ///
    /// `set_armed` is invoked to temporarily arm/disarm `writer` strictly according to each
    /// request's explicit `arm_write` flag, then restored to `false` (or the caller's baseline).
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

/// Execute a [`ControlRequest`] directly against `(poller, reader, writer)`.
pub fn execute_request<R, W, F>(
    req: ControlRequest,
    poller: &RetailPoller,
    reader: &R,
    writer: &mut W,
    set_armed: &mut F,
) -> ControlResponse
where
    R: MemoryReader,
    W: MemoryWriter,
    F: FnMut(&mut W, bool),
{
    let prev_armed = writer.is_armed();
    let res = match req {
        ControlRequest::Effect2 { filter } => poller.poll_effect2(reader).map(|mut instances| {
            if let Some(q) = filter.map(|s| s.to_ascii_lowercase()) {
                instances.retain(|inst| {
                    inst.class_name.to_ascii_lowercase().contains(&q)
                        || inst.class_id.to_string().contains(&q)
                });
            }
            ControlResponse::Effect2 { instances }
        }),
        ControlRequest::Flags {
            is_item_flag,
            bit,
            set_value,
            arm_write,
        } => {
            if let Some(val) = set_value {
                set_armed(writer, arm_write);
                let out = match bit {
                    Some(b) if is_item_flag => {
                        set_item_flag_bit(reader, writer, poller.addrs(), b, val).map(|()| {
                            ControlResponse::Ok {
                                message: format!("item_flag[{b} / 0x{b:02X}] = {}", u8::from(val)),
                            }
                        })
                    }
                    Some(b) => {
                        set_game_flag_bit(reader, writer, poller.addrs(), b, val).map(|()| {
                            ControlResponse::Ok {
                                message: format!("game_flag[{b} / 0x{b:04X}] = {}", u8::from(val)),
                            }
                        })
                    }
                    None => Err(BridgeError::InvalidArgs(
                        "--set requires --bit <index|0xHEX>".into(),
                    )),
                };
                set_armed(writer, prev_armed);
                out
            } else if is_item_flag {
                poller.poll_item_flags(reader).map(|items| {
                    if let Some(b) = bit {
                        ControlResponse::Ok {
                            message: format!(
                                "item_flag[{b} / 0x{b:02X}] = {}",
                                u8::from(get_bit(&items, b))
                            ),
                        }
                    } else {
                        let set_bits = (0..items.len() * 8)
                            .filter(|&b| get_bit(&items, b))
                            .collect();
                        ControlResponse::FlagBits { set_bits }
                    }
                })
            } else {
                poller.poll_game_flags(reader).map(|flags| {
                    if let Some(b) = bit {
                        ControlResponse::Ok {
                            message: format!(
                                "game_flag[{b} / 0x{b:04X}] = {}",
                                u8::from(get_bit(&flags, b))
                            ),
                        }
                    } else {
                        let set_bits = (0..GAME_FLAG_BYTES * 8)
                            .filter(|&b| get_bit(&flags, b))
                            .collect();
                        ControlResponse::FlagBits { set_bits }
                    }
                })
            }
        }
        ControlRequest::Warp {
            target_stage_id,
            pos_mm,
            yaw_rad,
            in_place,
            arm_write,
        } => {
            set_armed(writer, arm_write);
            let out = if in_place {
                poller.read_player_va(reader).and_then(|va_opt| {
                    let va = va_opt.ok_or_else(|| {
                        BridgeError::InvalidArgs("no active player SubCharacter".into())
                    })?;
                    teleport_player(writer, va, pos_mm, yaw_rad)?;
                    Ok(ControlResponse::Ok {
                        message: format!(
                            "Teleported player in-place -> ({:.1}, {:.1}, {:.1}) mm yaw={:.3}",
                            pos_mm[0], pos_mm[1], pos_mm[2], yaw_rad
                        ),
                    })
                })
            } else {
                reader
                    .read_u8(poller.addrs().stage_id)
                    .and_then(|cur_stage| {
                        let target = target_stage_id.unwrap_or(cur_stage);
                        trigger_stage_room_warp(
                            writer,
                            poller.addrs(),
                            cur_stage,
                            target,
                            pos_mm,
                            yaw_rad,
                        )?;
                        Ok(ControlResponse::Ok {
                            message: format!(
                                "Triggered clean warp -> stage={target} pos=({:.1}, {:.1}, {:.1}) mm yaw={:.3}",
                                pos_mm[0], pos_mm[1], pos_mm[2], yaw_rad
                            ),
                        })
                    })
            };
            set_armed(writer, prev_armed);
            out
        }
        ControlRequest::SetHp {
            target_player,
            slot,
            hp,
            arm_write,
        } => {
            set_armed(writer, arm_write);
            let out = if target_player {
                poller.read_player_va(reader).and_then(|va_opt| {
                    let va = va_opt.ok_or_else(|| {
                        BridgeError::InvalidArgs("no active player SubCharacter".into())
                    })?;
                    set_actor_hp(writer, va, hp, true)?;
                    Ok(ControlResponse::Ok {
                        message: format!("Set player SubCharacter @ 0x{va:08X} HP = {hp:.1}"),
                    })
                })
            } else if let Some(s) = slot {
                match poller.subchar_slot_va(s) {
                    Some(va) => set_actor_hp(writer, va, hp, false).map(|()| ControlResponse::Ok {
                        message: format!("Set SubCharacter[{s}] @ 0x{va:08X} HP = {hp:.1}"),
                    }),
                    None => Err(BridgeError::InvalidArgs(format!(
                        "slot {s} out of range 0..32"
                    ))),
                }
            } else {
                Err(BridgeError::InvalidArgs(
                    "set-hp requires --player or --slot <0..31>".into(),
                ))
            };
            set_armed(writer, prev_armed);
            out
        }
        ControlRequest::SetCamera {
            eye_mm,
            target_mm,
            fov,
            arm_write,
        } => {
            set_armed(writer, arm_write);
            let out = match fov {
                Some(f) => Ok(f),
                None => reader.read_f32(poller.addrs().camera_fov),
            }
            .and_then(|effective_fov| {
                write_camera_pose(writer, poller.addrs(), eye_mm, target_mm, effective_fov)?;
                Ok(ControlResponse::Ok {
                    message: format!(
                        "Wrote vcWork camera eye={eye_mm:?} target={target_mm:?} fov(scr_z)={effective_fov:.1}"
                    ),
                })
            });
            set_armed(writer, prev_armed);
            out
        }
        ControlRequest::Flashlight { on, arm_write } => {
            set_armed(writer, arm_write);
            let out = set_flashlight(writer, poller.addrs(), on).map(|()| ControlResponse::Ok {
                message: format!("FlashlightSwitch = {}", if on { "ON" } else { "OFF" }),
            });
            set_armed(writer, prev_armed);
            out
        }
    };

    match res {
        Ok(resp) => resp,
        Err(err) => ControlResponse::Err {
            error: err.to_string(),
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::MockMemory;
    use crate::signatures::{GameVersion, ResolvedAddresses};

    fn test_addrs() -> ResolvedAddresses {
        ResolvedAddresses {
            version: GameVersion::V10,
            binary_md5: String::new(),
            stage_id: 0x01DB_BF80,
            room_id: 0x01FB_7DAC,
            event_index: 0x0093_2178,
            stage_load_substep: 0x0093_217C,
            warp_spawn_pos: 0x01DB_9610,
            warp_spawn_yaw: 0x01DB_961C,
            transition_state: 0x01F7_D490,
            chapter_id: 0x01DB_C00C,
            action_difficulty: 0x01DB_BFF4,
            riddle_difficulty: 0x01DB_BFF5,
            cutscene_id: 0x01F7_A7C4,
            cutscene_pos: 0x0094_E064,
            cutscene_timer: 0x01F7_A7B8,
            flashlight_switch: 0x01F7_A806,
            inventory_status: 0x0094_23C0,
            item_flag_bitfield: 0x01F7_A7E0,
            game_flag_bitfield: 0x01F7_A9E0,
            enemy_dead_flag_bitfield: 0x01F7_ADE0,
            subchar_pool_base: 0x01FB_1000,
            subchar_free_head: 0x01FB_6980,
            subchar_active_head: 0x01FB_6984,
            subchar_active_count: 0x01FB_698C,
            player_ptr: 0x01FB_7C80,
            player_is_dying: 0x01FB_8117,
            player_analog_x: 0x01FB_7F18,
            camera_fov: 0x01F8_0FC0,
            camera_eye_xyz: 0x01F8_123C,
            camera_target_xyz: 0x01F8_1278,
            camera_angles_xy: 0x01F8_1290,
            fog_near: 0x0094_2C34,
            fog_far: 0x0094_2C30,
            new_env_fog_rgb: 0x0094_2C20,
            original_env_fog_rgb: 0x01F7_D634,
            fog_speed: 0x01F7_A68C,
            se_3d_channel_data: 0x01D7_E9B8,
            se_2d_manage_data: 0x01D7_EBD8,
            se_3d_channel_max: 0x01F8_0BA0,
            se_3d_channel_number: 0x01D7_EABC,
            effect2_object_group_info: 0x0096_35B0,
            effect2_hierarchy_heads: 0x0096_34C8,
            effect2_instance_table: 0x0095_62F8,
        }
    }

    #[test]
    fn tcp_control_roundtrip_enforces_arm_write_and_executes_warp() {
        use std::rc::Rc;

        struct SharedWriter {
            mem: Rc<MockMemory>,
            armed: bool,
        }
        impl MemoryWriter for SharedWriter {
            fn is_armed(&self) -> bool {
                self.armed
            }
            fn write_bytes(&self, va: u32, bytes: &[u8]) -> Result<()> {
                if !self.armed {
                    return Err(BridgeError::WriteModeDisarmed);
                }
                self.mem.write_bytes_interior(va, bytes);
                Ok(())
            }
        }

        let server = ControlServer::bind(SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
        let addr = server.local_addr();

        let handle = std::thread::spawn(move || {
            let r1 = try_send_control_request(
                addr,
                &ControlRequest::Flashlight {
                    on: true,
                    arm_write: false,
                },
            )
            .expect("send disarmed")
            .expect("connected");
            let r2 = try_send_control_request(
                addr,
                &ControlRequest::Warp {
                    target_stage_id: Some(5),
                    pos_mm: [100.0, 0.0, -250.0],
                    yaw_rad: 1.5,
                    in_place: false,
                    arm_write: true,
                },
            )
            .expect("send armed warp")
            .expect("connected");
            (r1, r2)
        });

        let addrs = test_addrs();
        let mem_init = MockMemory::default();
        mem_init.write_bytes_interior(addrs.stage_id, &[1]);
        let mem = Rc::new(mem_init);
        let mut writer = SharedWriter {
            mem: Rc::clone(&mem),
            armed: false,
        };
        let poller = RetailPoller::new(addrs.clone());

        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !handle.is_finished() && std::time::Instant::now() < deadline {
            server.poll_once(&poller, mem.as_ref(), &mut writer, |w, armed| {
                w.armed = armed;
            });
            std::thread::sleep(Duration::from_millis(5));
        }

        let (r1, r2) = handle.join().expect("client thread");
        assert!(matches!(r1, ControlResponse::Err { ref error } if error.contains("disarmed")));
        assert!(matches!(r2, ControlResponse::Ok { ref message } if message.contains("stage=5")));
        assert_eq!(mem.read_u8(addrs.stage_id).unwrap(), 5);
        assert_eq!(mem.read_u32(addrs.stage_load_substep).unwrap(), 0);
        assert_eq!(mem.read_u32(addrs.event_index).unwrap(), 1);
        assert!(!writer.armed, "server must restore disarmed state");
    }
}
