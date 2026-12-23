//! Scriptable headless CLI subcommands for `sh2-retail-bridge` (`effect2`, `flags`, `item-flag`,
//! `warp`, `set-hp`, `set-camera`, `flashlight`, `SH2-402`).
//!
//! All write subcommands strictly require `--arm-write` to arm `LinuxProcessWriter`
//! (`process_vm_writev`); omitting `--arm-write` fails with [`BridgeError::WriteModeDisarmed`].

#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use crate::env::{find_running_sh2pc_pid, inspect_linux_process_env};
#[cfg(target_os = "linux")]
use crate::pe::PeImage;
#[cfg(target_os = "linux")]
use crate::poller::RetailPoller;
#[cfg(target_os = "linux")]
use crate::process::{LinuxProcessReader, LinuxProcessWriter};
#[cfg(target_os = "linux")]
use crate::signatures::{resolve_addresses, GAME_FLAG_BYTES};
#[cfg(target_os = "linux")]
use crate::trainer::{
    get_bit, import_playtest_telemetry_json, set_actor_hp, set_flashlight, set_game_flag_bit,
    set_item_flag_bit, teleport_player, trigger_stage_room_warp, write_camera_pose,
};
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
fn attach_for_cli(
    pid_opt: Option<u32>,
    arm_write: bool,
) -> Result<(RetailPoller, LinuxProcessReader, LinuxProcessWriter)> {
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
    writer.set_armed(arm_write);
    Ok((poller, reader, writer))
}

#[cfg(target_os = "linux")]
fn cmd_effect2(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut filter: Option<String> = None;
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
            }
            "--filter" => {
                i += 1;
                filter = Some(
                    args.get(i)
                        .ok_or_else(|| BridgeError::InvalidArgs("--filter requires text".into()))?
                        .to_ascii_lowercase(),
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

    let (poller, reader, _) = attach_for_cli(pid_opt, false)?;
    let mut instances = poller.poll_effect2(&reader)?;
    if let Some(ref q) = filter {
        instances.retain(|inst| {
            inst.class_name.to_ascii_lowercase().contains(q)
                || inst.class_id.to_string().contains(q)
        });
    }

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
    let mut bit_opt: Option<usize> = None;
    let mut set_val: Option<bool> = None;
    let mut only_set = false;
    let mut arm_write = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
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
                set_val = Some(parse_bool_flag(raw)?);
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

    let (poller, reader, writer) = attach_for_cli(pid_opt, arm_write)?;
    if let Some(val) = set_val {
        let bit = bit_opt
            .ok_or_else(|| BridgeError::InvalidArgs("--set requires --bit <index|0xHEX>".into()))?;
        if is_item_flag {
            set_item_flag_bit(&reader, &writer, poller.addrs(), bit, val)?;
            println!("item_flag[{bit} / 0x{bit:02X}] = {}", u8::from(val));
        } else {
            set_game_flag_bit(&reader, &writer, poller.addrs(), bit, val)?;
            println!("game_flag[{bit} / 0x{bit:04X}] = {}", u8::from(val));
        }
        return Ok(());
    }

    if is_item_flag {
        let items = poller.poll_item_flags(&reader)?;
        if let Some(bit) = bit_opt {
            println!(
                "item_flag[{bit} / 0x{bit:02X}] = {}",
                u8::from(get_bit(&items, bit))
            );
        } else {
            let set_bits: Vec<usize> = (0..items.len() * 8)
                .filter(|&b| get_bit(&items, b))
                .collect();
            println!("Set item_flag bits ({}): {:?}", set_bits.len(), set_bits);
        }
    } else {
        let flags = poller.poll_game_flags(&reader)?;
        if let Some(bit) = bit_opt {
            println!(
                "game_flag[{bit} / 0x{bit:04X}] = {}",
                u8::from(get_bit(&flags, bit))
            );
        } else if only_set {
            let set_bits: Vec<usize> = (0..GAME_FLAG_BYTES * 8)
                .filter(|&b| get_bit(&flags, b))
                .collect();
            println!("Set game_flag bits ({}): {:?}", set_bits.len(), set_bits);
        } else {
            return Err(BridgeError::InvalidArgs(
                "specify --bit <N|0xHEX> or --only-set".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_warp(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut stage_opt: Option<u8> = None;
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
            "--stage" => {
                i += 1;
                let v = parse_u32_arg(args.get(i), "--stage")?;
                stage_opt = Some(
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
        if stage_opt.is_none() {
            stage_opt = imp.stage_id;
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
    let yaw_rad = yaw_opt.unwrap_or(0.0);

    let (poller, reader, writer) = attach_for_cli(pid_opt, arm_write)?;
    if in_place {
        let player_va = poller
            .read_player_va(&reader)?
            .ok_or_else(|| BridgeError::InvalidArgs("no active player SubCharacter".into()))?;
        teleport_player(&writer, player_va, pos_mm, yaw_rad)?;
        println!(
            "Teleported player in-place -> ({:.1}, {:.1}, {:.1}) mm yaw={:.3}",
            pos_mm[0], pos_mm[1], pos_mm[2], yaw_rad
        );
    } else {
        let cur_stage = poller.poll_snapshot(&reader, 0, 0)?.stage_id;
        let target_stage = stage_opt.unwrap_or(cur_stage);
        trigger_stage_room_warp(
            &writer,
            poller.addrs(),
            cur_stage,
            target_stage,
            pos_mm,
            yaw_rad,
        )?;
        println!(
            "Triggered clean warp -> stage={} pos=({:.1}, {:.1}, {:.1}) mm yaw={:.3}",
            target_stage, pos_mm[0], pos_mm[1], pos_mm[2], yaw_rad
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_set_hp(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut target_player = false;
    let mut slot_opt: Option<i32> = None;
    let mut hp_opt: Option<f32> = None;
    let mut arm_write = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
            }
            "--player" => target_player = true,
            "--slot" => {
                i += 1;
                slot_opt = Some(parse_u32_arg(args.get(i), "--slot")? as i32);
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
    let (poller, reader, writer) = attach_for_cli(pid_opt, arm_write)?;
    let va = if target_player {
        poller
            .read_player_va(&reader)?
            .ok_or_else(|| BridgeError::InvalidArgs("no active player SubCharacter".into()))?
    } else if let Some(slot) = slot_opt {
        poller
            .subchar_slot_va(slot)
            .ok_or_else(|| BridgeError::InvalidArgs(format!("slot {slot} out of range 0..32")))?
    } else {
        return Err(BridgeError::InvalidArgs(
            "set-hp requires --player or --slot <0..31>".into(),
        ));
    };
    set_actor_hp(&writer, va, hp, target_player)?;
    println!("Set SubCharacter @ 0x{va:08X} HP = {hp:.1}");
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_set_camera(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut eye_opt: Option<[f32; 3]> = None;
    let mut target_opt: Option<[f32; 3]> = None;
    let mut fov_opt: Option<f32> = None;
    let mut arm_write = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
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
                fov_opt = Some(parse_f32_arg(args.get(i), "--fov")?);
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

    let eye = eye_opt
        .ok_or_else(|| BridgeError::InvalidArgs("set-camera requires --eye x,y,z".into()))?;
    let target = target_opt
        .ok_or_else(|| BridgeError::InvalidArgs("set-camera requires --target x,y,z".into()))?;
    let (poller, reader, writer) = attach_for_cli(pid_opt, arm_write)?;
    let fov = match fov_opt {
        Some(f) => f,
        None => poller.poll_snapshot(&reader, 0, 0)?.camera.fov,
    };
    write_camera_pose(&writer, poller.addrs(), eye, target, fov)?;
    println!("Wrote vcWork camera eye={eye:?} target={target:?} fov(scr_z)={fov:.1}");
    Ok(())
}

#[cfg(target_os = "linux")]
fn cmd_flashlight(args: &[String]) -> Result<()> {
    let mut pid_opt = None;
    let mut on_opt: Option<bool> = None;
    let mut arm_write = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                pid_opt = Some(parse_u32_arg(args.get(i), "--pid")?);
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
    let (poller, _, writer) = attach_for_cli(pid_opt, arm_write)?;
    set_flashlight(&writer, poller.addrs(), on)?;
    println!("FlashlightSwitch = {}", if on { "ON" } else { "OFF" });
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
