//! Execution handler for [`ControlRequest`] against any `(MemoryReader, MemoryWriter)` pair.

use crate::poller::RetailPoller;
use crate::process::{MemoryReader, MemoryWriter};
use crate::signatures::GAME_FLAG_BYTES;
use crate::trainer::{
    check_fmv_playback_guard, get_bit, set_actor_hp, set_flashlight, set_game_flag_bit,
    set_item_flag_bit, teleport_player, trigger_stage_room_warp, write_camera_pose,
};
use crate::BridgeError;

use super::{ControlRequest, ControlResponse};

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
        ControlRequest::Actors => {
            poller
                .poll_snapshot(reader, 0, 0)
                .map(|snap| ControlResponse::Actors {
                    player: snap.player,
                    actors: snap.actors,
                })
        }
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
        } => handle_flags(
            poller,
            reader,
            writer,
            set_armed,
            prev_armed,
            is_item_flag,
            bit,
            set_value,
            arm_write,
        ),
        ControlRequest::Warp {
            target_stage_id,
            pos_mm,
            yaw_rad,
            in_place,
            arm_write,
            force,
        } => {
            set_armed(writer, arm_write);
            let out = (|| {
                // Enforce write-arm guard first so disarmed requests return WriteModeDisarmed
                // consistently across gameplay and FMV states.
                if !writer.is_armed() {
                    return Err(BridgeError::WriteModeDisarmed);
                }
                // Guard both clean stage reloads and in-place teleports against opening movie
                // (`DAT_00932174 == 0x0c`) and mid-FMV playback (`DAT_00932178 == 0x0e | 0x0f`).
                if !force {
                    if let Some(msg) = check_fmv_playback_guard(reader, poller.addrs(), true)? {
                        return Err(BridgeError::InvalidArgs(msg));
                    }
                }
                if in_place {
                    let va = poller.read_player_va(reader)?.ok_or_else(|| {
                        BridgeError::InvalidArgs("no active player SubCharacter".into())
                    })?;
                    teleport_player(writer, va, pos_mm, yaw_rad)?;
                    Ok(ControlResponse::Ok {
                        message: format!(
                            "Teleported player in-place -> ({:.1}, {:.1}, {:.1}) mm yaw={:.3}",
                            pos_mm[0], pos_mm[1], pos_mm[2], yaw_rad
                        ),
                    })
                } else {
                    let cur_stage = reader.read_u8(poller.addrs().stage_id)?;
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
                }
            })();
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

#[allow(clippy::too_many_arguments)]
fn handle_flags<R, W, F>(
    poller: &RetailPoller,
    reader: &R,
    writer: &mut W,
    set_armed: &mut F,
    prev_armed: bool,
    is_item_flag: bool,
    bit: Option<usize>,
    set_value: Option<bool>,
    arm_write: bool,
) -> crate::Result<ControlResponse>
where
    R: MemoryReader,
    W: MemoryWriter,
    F: FnMut(&mut W, bool),
{
    if let Some(val) = set_value {
        set_armed(writer, arm_write);
        let out = match bit {
            Some(b) if is_item_flag => set_item_flag_bit(reader, writer, poller.addrs(), b, val)
                .map(|()| ControlResponse::Ok {
                    message: format!("item_flag[{b} / 0x{b:02X}] = {}", u8::from(val)),
                }),
            Some(b) => set_game_flag_bit(reader, writer, poller.addrs(), b, val).map(|()| {
                ControlResponse::Ok {
                    message: format!("game_flag[{b} / 0x{b:04X}] = {}", u8::from(val)),
                }
            }),
            None => Err(BridgeError::InvalidArgs(
                "--set requires --bit <index|0xHEX>".into(),
            )),
        };
        set_armed(writer, prev_armed);
        return out;
    }

    if is_item_flag {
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
