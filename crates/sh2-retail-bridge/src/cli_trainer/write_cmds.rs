//! Write-capable headless CLI trainer subcommands (`warp`, `set-hp`, `set-camera`, `flashlight`).

use std::net::SocketAddr;
use std::path::PathBuf;

use crate::control::ControlRequest;
use crate::trainer::import_playtest_telemetry_json;
use crate::{BridgeError, Result};

use super::parse::{parse_f32_arg, parse_socket_arg, parse_u32_arg, parse_vec3};
use super::{run_request, unwrap_ok_message};

pub(super) fn parse_warp_args(
    args: &[String],
) -> Result<(Option<u32>, Option<SocketAddr>, ControlRequest)> {
    let mut pid_opt = None;
    let mut control_opt = None;
    let mut target_stage_id: Option<u8> = None;
    let mut pos_opt: Option<[f32; 3]> = None;
    let mut yaw_opt: Option<f32> = None;
    let mut report_path: Option<PathBuf> = None;
    let mut in_place = false;
    let mut arm_write = false;
    let mut force = false;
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
            "--force" => force = true,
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
    Ok((
        pid_opt,
        control_opt,
        ControlRequest::Warp {
            target_stage_id,
            pos_mm,
            yaw_rad: yaw_opt.unwrap_or(0.0),
            in_place,
            arm_write,
            force,
        },
    ))
}

pub(super) fn cmd_warp(args: &[String]) -> Result<()> {
    let (pid_opt, control_opt, req) = parse_warp_args(args)?;
    let resp = run_request(pid_opt, control_opt, req)?;
    println!("{}", unwrap_ok_message(resp)?);
    Ok(())
}

pub(super) fn cmd_set_hp(args: &[String]) -> Result<()> {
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

pub(super) fn cmd_set_camera(args: &[String]) -> Result<()> {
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

pub(super) fn cmd_flashlight(args: &[String]) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_warp_args_handles_force_flag() {
        let (_, _, req_default) =
            parse_warp_args(&args(&["--arm-write", "--stage", "5", "--pos", "1,2,3"])).unwrap();
        assert_eq!(
            req_default,
            ControlRequest::Warp {
                target_stage_id: Some(5),
                pos_mm: [1.0, 2.0, 3.0],
                yaw_rad: 0.0,
                in_place: false,
                arm_write: true,
                force: false,
            }
        );

        let (_, _, req_forced) = parse_warp_args(&args(&[
            "--arm-write",
            "--stage",
            "5",
            "--pos",
            "1,2,3",
            "--in-place",
            "--force",
        ]))
        .unwrap();
        assert_eq!(
            req_forced,
            ControlRequest::Warp {
                target_stage_id: Some(5),
                pos_mm: [1.0, 2.0, 3.0],
                yaw_rad: 0.0,
                in_place: true,
                arm_write: true,
                force: true,
            }
        );
    }
}
