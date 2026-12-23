//! Scriptable headless CLI subcommands for `sh2-retail-bridge` (`effect2`, `flags`, `item-flag`,
//! `warp`, `set-hp`, `set-camera`, `flashlight`, `SH2-402`).
//!
//! When a parent `sh2-retail-bridge` session (`mirror`, `inspect`, `record`, or `trainer`) is
//! running on `127.0.0.1:47203` (overridable via `--control <host:port>`), commands automatically
//! execute through that parent process so `process_vm_readv`/`writev` works under default Linux
//! Yama `ptrace_scope = 1` with zero `sysctl` changes. Otherwise they attach directly via PID.
//!
//! All write operations strictly require `--arm-write`.

#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::net::SocketAddr;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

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
#[cfg(target_os = "linux")]
use crate::trainer::import_playtest_telemetry_json;
use crate::{BridgeError, Result};

/// Dispatch one of the headless trainer CLI subcommands.
#[cfg(not(target_os = "linux"))]
pub fn dispatch_cli_trainer(_cmd: &str, _args: &[String]) -> Result<()> {
    Err(BridgeError::UnsupportedPlatform)
}

/// Dispatch one of the headless trainer CLI subcommands on Linux.
#[cfg(target_os = "linux")]
pub fn dispatch_cli_trainer(cmd: &str, args: &[String]) -> Result<()> {
    match cmd {
        "effect2" => cmd_effect2(args),
        "flags" => cmd_flags(args, false),
        "item-flag" => cmd_flags(args, true),
        "warp" => cmd_warp(args),
        "set-hp" => cmd_set_hp(args),
        "set-camera" => cmd_set_camera(args),
        "flashlight" => cmd_flashlight(args),
        other => Err(BridgeError::InvalidArgs(format!(
            "unknown trainer CLI subcommand `{other}`"
        ))),
    }
}

#[cfg(target_os = "linux")]
fn run_request(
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
fn unwrap_ok_message(resp: ControlResponse) -> Result<String> {
    match resp {
        ControlResponse::Ok { message } => Ok(message),
        ControlResponse::Err { error } => Err(BridgeError::InvalidArgs(error)),
        other => Err(BridgeError::InvalidArgs(format!(
            "unexpected control response: {other:?}"
        ))),
    }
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

#[cfg(target_os = "linux")]
fn cmd_warp(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut target_stage_id: Option<u8> = None;
    let mut pos_opt: Option<[f32; 3]> = None;
    let mut yaw_opt: Option<f32> = None;
    let mut report_path: Option<PathBuf> = None;
    let mut in_place = false;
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
            "--stage" => {
                i += 1;
                let v = parse_u32_arg(args.get(i), "--stage")?;
                target_stage_id = Some(
                    u8::try_from(v)
                        .map_err(|_| BridgeError::InvalidArgs("--stage must be 1..=58".into()))?,
                );
            }
            "--pos" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--pos requires x,y,z".into()))?;
                pos_opt = Some(parse_vec3(raw)?);
            }
            "--yaw" => {
                i += 1;
                yaw_opt = Some(parse_f32_arg(args.get(i), "--yaw")?);
            }
            "--report" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--report requires a path".into()))?;
                report_path = Some(PathBuf::from(raw));
            }
            "--in-place" => in_place = true,
            "--arm-write" => arm_write = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    if let Some(ref path) = report_path {
        let imp = import_playtest_telemetry_json(path)?;
        if target_stage_id.is_none() {
            target_stage_id = imp.stage_id;
        }
        if pos_opt.is_none() {
            pos_opt = Some(imp.player_pos_mm);
        }
        if yaw_opt.is_none() {
            yaw_opt = Some(imp.resolved_yaw_rad());
        }
    }

    let pos_mm = pos_opt.ok_or_else(|| {
        BridgeError::InvalidArgs("warp requires --pos <x,y,z> or --report <telemetry.json>".into())
    })?;
    let resp = run_request(
        pid_opt,
        control_opt,
        ControlRequest::Warp {
            target_stage_id,
            pos_mm,
            yaw_rad: yaw_opt.unwrap_or(0.0),
            in_place,
            arm_write,
        },
    )?;
    println!("{}", unwrap_ok_message(resp)?);
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_set_hp(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut target_player = false;
    let mut slot: Option<i32> = None;
    let mut hp_opt: Option<f32> = None;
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
            "--player" => target_player = true,
            "--slot" => {
                i += 1;
                slot = Some(parse_u32_arg(args.get(i), "--slot")? as i32);
            }
            "--hp" => {
                i += 1;
                hp_opt = Some(parse_f32_arg(args.get(i), "--hp")?);
            }
            "--arm-write" => arm_write = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    let hp = hp_opt.ok_or_else(|| BridgeError::InvalidArgs("set-hp requires --hp <f32>".into()))?;
    let resp = run_request(
        pid_opt,
        control_opt,
        ControlRequest::SetHp {
            target_player,
            slot,
            hp,
            arm_write,
        },
    )?;
    println!("{}", unwrap_ok_message(resp)?);
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_set_camera(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut eye_opt: Option<[f32; 3]> = None;
    let mut target_opt: Option<[f32; 3]> = None;
    let mut fov: Option<f32> = None;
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
            "--eye" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--eye requires x,y,z".into()))?;
                eye_opt = Some(parse_vec3(raw)?);
            }
            "--target" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--target requires x,y,z".into()))?;
                target_opt = Some(parse_vec3(raw)?);
            }
            "--fov" => {
                i += 1;
                fov = Some(parse_f32_arg(args.get(i), "--fov")?);
            }
            "--arm-write" => arm_write = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    let eye_mm = eye_opt
        .ok_or_else(|| BridgeError::InvalidArgs("set-camera requires --eye x,y,z".into()))?;
    let target_mm = target_opt
        .ok_or_else(|| BridgeError::InvalidArgs("set-camera requires --target x,y,z".into()))?;
    let resp = run_request(
        pid_opt,
        control_opt,
        ControlRequest::SetCamera {
            eye_mm,
            target_mm,
            fov,
            arm_write,
        },
    )?;
    println!("{}", unwrap_ok_message(resp)?);
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_flashlight(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut on_opt: Option<bool> = None;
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
            "--arm-write" => arm_write = true,
            "on" | "1" | "true" => on_opt = Some(true),
            "off" | "0" | "false" => on_opt = Some(false),
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized argument `{other}`"
                )));
            }
        }
        i += 1;
    }
    let on = on_opt
        .ok_or_else(|| BridgeError::InvalidArgs("flashlight requires `on` or `off`".into()))?;
    let resp = run_request(
        pid_opt,
        control_opt,
        ControlRequest::Flashlight { on, arm_write },
    )?;
    println!("{}", unwrap_ok_message(resp)?);
    Ok(())
}

/// Parse a `x,y,z` comma-separated 3D vector in PS2 millimeters.
pub fn parse_vec3(raw: &str) -> Result<[f32; 3]> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != 3 {
        return Err(BridgeError::InvalidArgs(format!(
            "expected `x,y,z`, got `{raw}`"
        )));
    }
    let x = parts[0]
        .trim()
        .parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid x float `{}`", parts[0])))?;
    let y = parts[1]
        .trim()
        .parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid y float `{}`", parts[1])))?;
    let z = parts[2]
        .trim()
        .parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid z float `{}`", parts[2])))?;
    Ok([x, y, z])
}

/// Parse a decimal or `0x`-prefixed hexadecimal flag bit index.
pub fn parse_bit_index(raw: &str) -> Result<usize> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        usize::from_str_radix(hex, 16)
            .map_err(|_| BridgeError::InvalidArgs(format!("invalid hex bit `{raw}`")))
    } else {
        trimmed
            .parse::<usize>()
            .map_err(|_| BridgeError::InvalidArgs(format!("invalid bit index `{raw}`")))
    }
}

/// Parse a boolean flag (`0`/`1`/`true`/`false`/`on`/`off`).
pub fn parse_bool_flag(raw: &str) -> Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" => Ok(true),
        "0" | "false" | "off" => Ok(false),
        _ => Err(BridgeError::InvalidArgs(format!(
            "expected 0|1|true|false, got `{raw}`"
        ))),
    }
}

#[cfg(target_os = "linux")]
fn parse_u32_arg(arg: Option<&String>, flag: &str) -> Result<u32> {
    let v = arg.ok_or_else(|| BridgeError::InvalidArgs(format!("{flag} requires a value")))?;
    v.parse::<u32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid {flag} value `{v}`")))
}

#[cfg(target_os = "linux")]
fn parse_f32_arg(arg: Option<&String>, flag: &str) -> Result<f32> {
    let v = arg.ok_or_else(|| BridgeError::InvalidArgs(format!("{flag} requires a float")))?;
    v.parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid {flag} value `{v}`")))
}

#[cfg(target_os = "linux")]
fn parse_socket_arg(arg: Option<&String>, flag: &str) -> Result<SocketAddr> {
    let v = arg.ok_or_else(|| BridgeError::InvalidArgs(format!("{flag} requires host:port")))?;
    v.parse::<SocketAddr>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid {flag} address `{v}`")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vec3_and_bit_indices() {
        assert_eq!(
            parse_vec3("-1250.5, 0, 4320.25").unwrap(),
            [-1250.5, 0.0, 4320.25]
        );
        assert!(parse_vec3("1,2").is_err());
        assert_eq!(parse_bit_index("37").unwrap(), 37);
        assert_eq!(parse_bit_index("0x25").unwrap(), 37);
        assert!(parse_bool_flag("1").unwrap());
        assert!(!parse_bool_flag("off").unwrap());
    }
}
