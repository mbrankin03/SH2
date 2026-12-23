//! Scriptable headless CLI subcommands for `sh2-retail-bridge` (`actors`, `effect2`, `flags`,
//! `item-flag`, `warp`, `set-hp`, `set-camera`, `flashlight`, `SH2-402`).
//!
//! Automatically routes through a running parent `ControlServer` (`127.0.0.1:47203`) when
//! available so commands work under Linux Yama `ptrace_scope = 1` with zero `sysctl` changes.

mod parse;
#[cfg(target_os = "linux")]
mod write_cmds;

pub use parse::{parse_bit_index, parse_bool_flag, parse_vec3};

#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::net::SocketAddr;

#[cfg(target_os = "linux")]
use crate::control::{
    execute_request, try_send_control_request, ControlRequest, ControlResponse,
    DEFAULT_CONTROL_PORT,
};
#[cfg(target_os = "linux")]
use crate::env::{find_running_sh2pc_pid, inspect_linux_process_env};
#[cfg(target_os = "linux")]
use crate::pe::PeImage;
#[cfg(target_os = "linux")]
use crate::poller::RetailPoller;
#[cfg(target_os = "linux")]
use crate::process::{LinuxProcessReader, LinuxProcessWriter};
#[cfg(target_os = "linux")]
use crate::signatures::resolve_addresses;
use crate::{BridgeError, Result};

#[cfg(target_os = "linux")]
use self::parse::{parse_socket_arg, parse_u32_arg};

/// Dispatch one of the headless trainer CLI subcommands.
#[cfg(not(target_os = "linux"))]
pub fn dispatch_cli_trainer(_cmd: &str, _args: &[String]) -> Result<()> {
    Err(BridgeError::UnsupportedPlatform)
}

/// Dispatch one of the headless trainer CLI subcommands on Linux.
#[cfg(target_os = "linux")]
pub fn dispatch_cli_trainer(cmd: &str, args: &[String]) -> Result<()> {
    match cmd {
        "actors" => cmd_actors(args),
        "effect2" => cmd_effect2(args),
        "flags" => cmd_flags(args, false),
        "item-flag" => cmd_flags(args, true),
        "warp" => write_cmds::cmd_warp(args),
        "set-hp" => write_cmds::cmd_set_hp(args),
        "set-camera" => write_cmds::cmd_set_camera(args),
        "flashlight" => write_cmds::cmd_flashlight(args),
        other => Err(BridgeError::InvalidArgs(format!(
            "unknown trainer CLI subcommand `{other}`"
        ))),
    }
}

#[cfg(target_os = "linux")]
pub(super) fn run_request(
    pid_opt: Option<u32>,
    control_opt: Option<SocketAddr>,
    req: ControlRequest,
) -> Result<ControlResponse> {
    let should_try_control = control_opt.is_some() || pid_opt.is_none();
    if should_try_control {
        let addr =
            control_opt.unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], DEFAULT_CONTROL_PORT)));
        if let Some(resp) = try_send_control_request(addr, &req)? {
            return Ok(resp);
        }
        if control_opt.is_some() {
            return Err(BridgeError::InvalidArgs(format!(
                "no sh2-retail-bridge control server listening on {addr}"
            )));
        }
    }

    let pid = match pid_opt {
        Some(p) => p,
        None => find_running_sh2pc_pid()?,
    };
    let env_info = inspect_linux_process_env(pid, None)?;
    let pe_bytes = std::fs::read(&env_info.exe_path)?;
    let pe = PeImage::parse(pe_bytes)?;
    let addrs = resolve_addresses(&pe)?;
    let poller = RetailPoller::new(addrs);
    let reader = LinuxProcessReader::new(pid);
    let mut writer = LinuxProcessWriter::new(pid);
    Ok(execute_request(
        req,
        &poller,
        &reader,
        &mut writer,
        &mut |w, a| {
            w.set_armed(a);
        },
    ))
}

#[cfg(target_os = "linux")]
pub(super) fn unwrap_ok_message(resp: ControlResponse) -> Result<String> {
    match resp {
        ControlResponse::Ok { message } => Ok(message),
        ControlResponse::Err { error } => Err(BridgeError::InvalidArgs(error)),
        other => Err(BridgeError::InvalidArgs(format!(
            "unexpected control response: {other:?}"
        ))),
    }
}

#[cfg(target_os = "linux")]
fn cmd_actors(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
            }
            "--control" => {
                i += 1;
                control_opt = Some(parse_socket_arg(args.get(i), "--control")?);
            }
            "--json" => as_json = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    let (player, actors) = match run_request(pid_opt, control_opt, ControlRequest::Actors)? {
        ControlResponse::Actors { player, actors } => (player, actors),
        ControlResponse::Err { error } => return Err(BridgeError::InvalidArgs(error)),
        other => {
            return Err(BridgeError::InvalidArgs(format!(
                "unexpected response: {other:?}"
            )));
        }
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "player": player,
                "actors": actors,
            }))?
        );
        return Ok(());
    }

    println!("Active SubCharacter actors: {}", actors.len());
    for a in &actors {
        let is_player = player.as_ref().is_some_and(|p| p.index == a.index);
        let tag = if is_player { "*" } else { " " };
        println!(
            "{tag}[{:02}] kind={:#06x} hp={:6.1} status={:#06x} pos=({:8.1},{:7.1},{:8.1}) yaw={:+.3} anim_clip={} frame_abs={:.2} frame_rel={:.2}",
            a.index,
            a.kind,
            a.hp,
            a.status,
            a.pos_mm[0],
            a.pos_mm[1],
            a.pos_mm[2],
            a.yaw_rad,
            a.anim_clip_id,
            a.anim_frame_abs,
            a.anim_frame_rel,
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_effect2(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut filter: Option<String> = None;
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
            }
            "--control" => {
                i += 1;
                control_opt = Some(parse_socket_arg(args.get(i), "--control")?);
            }
            "--filter" => {
                i += 1;
                filter = Some(
                    args.get(i)
                        .ok_or_else(|| BridgeError::InvalidArgs("--filter requires text".into()))?
                        .clone(),
                );
            }
            "--json" => as_json = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    let instances = match run_request(pid_opt, control_opt, ControlRequest::Effect2 { filter })? {
        ControlResponse::Effect2 { instances } => instances,
        ControlResponse::Err { error } => return Err(BridgeError::InvalidArgs(error)),
        other => {
            return Err(BridgeError::InvalidArgs(format!(
                "unexpected response: {other:?}"
            )));
        }
    };

    if as_json {
        println!("{}", serde_json::to_string_pretty(&instances)?);
        return Ok(());
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for inst in &instances {
        *counts.entry(inst.class_name.as_str()).or_insert(0) += 1;
    }
    println!("Active Effect2 instances: {}", instances.len());
    for (name, count) in counts {
        println!("  {name}: {count}");
    }
    for inst in &instances {
        println!(
            "  class={:02} ({}) handle={} pos=({:.1}, {:.1}, {:.1}) mm timer={:.2}s",
            inst.class_id,
            inst.class_name,
            inst.handle,
            inst.pos_mm[0],
            inst.pos_mm[1],
            inst.pos_mm[2],
            inst.timer_s
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_flags(args: &[String], is_item_flag: bool) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut bit_opt: Option<usize> = None;
    let mut set_value: Option<bool> = None;
    let mut only_set = false;
    let mut arm_write = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
            }
            "--control" => {
                i += 1;
                control_opt = Some(parse_socket_arg(args.get(i), "--control")?);
            }
            "--bit" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--bit requires an index".into()))?;
                bit_opt = Some(parse_bit_index(raw)?);
            }
            "--set" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--set requires 0 or 1".into()))?;
                set_value = Some(parse_bool_flag(raw)?);
            }
            "--only-set" => only_set = true,
            "--arm-write" => arm_write = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    if !is_item_flag && bit_opt.is_none() && set_value.is_none() && !only_set {
        return Err(BridgeError::InvalidArgs(
            "specify --bit <N|0xHEX> or --only-set".into(),
        ));
    }

    let resp = run_request(
        pid_opt,
        control_opt,
        ControlRequest::Flags {
            is_item_flag,
            bit: bit_opt,
            set_value,
            arm_write,
        },
    )?;
    match resp {
        ControlResponse::Ok { message } => println!("{message}"),
        ControlResponse::FlagBits { set_bits } => {
            let label = if is_item_flag {
                "item_flag"
            } else {
                "game_flag"
            };
            println!("Set {label} bits ({}): {:?}", set_bits.len(), set_bits);
        }
        ControlResponse::Err { error } => return Err(BridgeError::InvalidArgs(error)),
        other => {
            return Err(BridgeError::InvalidArgs(format!(
                "unexpected response: {other:?}"
            )));
        }
    }
    Ok(())
}
