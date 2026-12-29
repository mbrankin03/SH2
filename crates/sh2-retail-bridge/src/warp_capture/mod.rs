//! Scripted retail room-warp and reference PNG capture mode (`SH2-403`).
//!
//! Warps `sh2pc.exe` through a JSON plan (or auto-generated targets from
//! `reports/sweep/report.json`), waits for room reload + transition settle, optionally locks
//! camera pose, and captures ground-truth retail reference PNGs + a manifest for automated
//! diffing against `sh2-app --visual-sweep-all-rooms` (`reports/sweep`).

pub mod compare_sweep;

#[cfg(any(target_os = "linux", test))]
mod capture;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::schema::{RetailActorSnapshot, RetailEffect2Instance, RetailFogSnapshot};
use crate::{BridgeError, Result};

pub use compare_sweep::{
    compare_png_pair, compare_retail_against_sweep_dir, ImageDiffMetrics, SweepComparisonReport,
    SweepImageDiffEntry,
};

/// Single target room/pose to warp `sh2pc.exe` into and capture a retail reference PNG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarpCaptureTarget {
    /// Canonical target identifier matching `reports/sweep` (e.g., `"er01"`, `"ob01"`, `"ap22"`).
    pub target_id: String,
    /// Retail 1-based stage ID (`1..=58`, `stg_overlay.c`).
    pub stage_id: u8,
    /// Spawn / teleport world position in PS2 millimeters `[X, Y, Z]`.
    pub pos_mm: [f32; 3],
    /// Player facing yaw in radians.
    #[serde(default)]
    pub yaw_rad: f32,
    /// Optional explicit camera eye override in PS2 millimeters.
    #[serde(default)]
    pub camera_eye_mm: Option<[f32; 3]>,
    /// Optional explicit camera look-at target override in PS2 millimeters.
    #[serde(default)]
    pub camera_target_mm: Option<[f32; 3]>,
    /// Optional explicit camera projection focal distance `scr_z` (`448.0` default).
    #[serde(default)]
    pub camera_fov: Option<f32>,
}

/// Ordered list of retail warp-and-capture targets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarpCapturePlan {
    /// Target settle wait duration after issuing a warp (milliseconds, default `2500`).
    #[serde(default = "default_settle_ms")]
    pub settle_ms: u64,
    /// Targets to visit in order.
    pub targets: Vec<WarpCaptureTarget>,
}

const fn default_settle_ms() -> u64 {
    2500
}

/// Metadata entry recorded in `<out_dir>/retail_capture_manifest.json` per captured PNG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapturedReferenceEntry {
    /// Target identifier matching `reports/sweep`.
    pub target_id: String,
    /// Retail 1-based stage ID observed after settle.
    pub stage_id: u8,
    /// Observed numeric `RoomID` after settle.
    pub room_id: u32,
    /// Observed player position in PS2 mm.
    pub player_pos_mm: [f32; 3],
    /// Observed camera eye in PS2 mm.
    pub camera_eye_mm: [f32; 3],
    /// Observed camera target in PS2 mm.
    pub camera_target_mm: [f32; 3],
    /// Relative PNG filename inside `out_dir` (e.g. `"er01_retail.png"`), or empty in `--telemetry-only` mode.
    pub png_file: String,
    /// `true` if SH2:EE (`d3d8.dll`) was loaded during capture.
    pub sh2ee_loaded: bool,
    /// Observed `EventIndex` (`0x00932178`, `4` = active in-game per `sh2pc.exe` `FUN_00401fc0`).
    #[serde(default)]
    pub event_index: u8,
    /// Observed camera `scr_z` FOV (`0x01F80FC0`).
    #[serde(default)]
    pub camera_fov: f32,
    /// Live retail `FogEnv` / `fogSetColor` snapshot.
    #[serde(default)]
    pub fog: Option<RetailFogSnapshot>,
    /// Live retail BGM track ID (`BgmNow`, `0x01F80BC0`).
    #[serde(default)]
    pub bgm_id: i32,
    /// Active actor snapshots (`SubCharacter` pool).
    #[serde(default)]
    pub actors: Vec<RetailActorSnapshot>,
    /// Active `Effect2` (`hh_class_manager`) VFX instances.
    #[serde(default)]
    pub effect2: Vec<RetailEffect2Instance>,
}

/// Top-level manifest written to `<out_dir>/retail_capture_manifest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailCaptureManifest {
    /// Retail binary version label.
    pub game_version: String,
    /// `true` if SH2:EE (`d3d8.dll`) was loaded in `sh2pc.exe`.
    pub sh2ee_loaded: bool,
    /// Captured room entries.
    pub entries: Vec<CapturedReferenceEntry>,
}

/// Validate that `target_id` is non-empty and contains only safe filename characters
/// (`[A-Za-z0-9_-]`), preventing path traversal (`../`) and shell metacharacter injection.
pub fn validate_target_id(target_id: &str) -> Result<()> {
    if target_id.is_empty()
        || !target_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(BridgeError::InvalidArgs(format!(
            "invalid target_id `{target_id}` (only ASCII alphanumeric, `_`, and `-` allowed)"
        )));
    }
    Ok(())
}

/// Safely quote a path string for POSIX `sh -c` interpolation (`'...'` with `'\''` escaping).
#[must_use]
pub fn posix_shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Load and validate a [`WarpCapturePlan`] from a JSON file.
pub fn load_plan_from_json(path: &Path) -> Result<WarpCapturePlan> {
    let text = std::fs::read_to_string(path)?;
    let plan: WarpCapturePlan = serde_json::from_str(&text)?;
    for target in &plan.targets {
        validate_target_id(&target.target_id)?;
    }
    Ok(plan)
}

/// Minimal view of `reports/sweep/report.json` entries used to build a matching retail capture plan.
#[derive(Debug, Deserialize)]
struct SweepReportSubset {
    entries: Vec<SweepEntrySubset>,
}

#[derive(Debug, Deserialize)]
struct SweepEntrySubset {
    target_id: String,
    stage_id: u16,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    spawn_pos_mm: [f32; 3],
    #[serde(default)]
    initial_yaw_rad: f32,
}

/// Derive a [`WarpCapturePlan`] from a `sh2-app --visual-sweep-all-rooms` `report.json` file,
/// deduplicating `(target_id, stage_id)` pairs and optionally filtering to `room_filter`.
pub fn plan_from_sweep_report_json(
    report_path: &Path,
    room_filter: &[String],
    max_targets: Option<usize>,
) -> Result<WarpCapturePlan> {
    let text = std::fs::read_to_string(report_path)?;
    let parsed: SweepReportSubset = serde_json::from_str(&text)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut targets = Vec::new();

    for entry in parsed.entries {
        if !entry.mode.is_empty() && entry.mode != "VanillaPs2" {
            continue;
        }
        if !room_filter.is_empty()
            && !room_filter
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&entry.target_id))
        {
            continue;
        }
        if !(1..=58).contains(&entry.stage_id) {
            continue;
        }
        if !seen.insert(entry.target_id.clone()) {
            continue;
        }
        targets.push(WarpCaptureTarget {
            target_id: entry.target_id,
            stage_id: entry.stage_id as u8,
            pos_mm: entry.spawn_pos_mm,
            yaw_rad: entry.initial_yaw_rad,
            camera_eye_mm: None,
            camera_target_mm: None,
            camera_fov: None,
        });
        if let Some(cap) = max_targets {
            if targets.len() >= cap {
                break;
            }
        }
    }

    Ok(WarpCapturePlan {
        settle_ms: default_settle_ms(),
        targets,
    })
}

/// Dispatch `sh2-retail-bridge compare-sweep --retail-dir <dir> --sweep-dir <dir> [--out <report.json>]`.
pub fn dispatch_compare_sweep(args: &[String]) -> Result<()> {
    let mut retail_dir: Option<PathBuf> = None;
    let mut sweep_dir: Option<PathBuf> = None;
    let mut out_json: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--retail-dir" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--retail-dir requires a path".into())
                })?;
                retail_dir = Some(PathBuf::from(v));
            }
            "--sweep-dir" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--sweep-dir requires a path".into())
                })?;
                sweep_dir = Some(PathBuf::from(v));
            }
            "--out" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--out requires a path".into()))?;
                out_json = Some(PathBuf::from(v));
            }
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized compare-sweep flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    let retail_dir = retail_dir.ok_or_else(|| {
        BridgeError::InvalidArgs("compare-sweep requires --retail-dir <dir>".into())
    })?;
    let sweep_dir = sweep_dir.ok_or_else(|| {
        BridgeError::InvalidArgs("compare-sweep requires --sweep-dir <dir>".into())
    })?;

    let report = compare_retail_against_sweep_dir(&retail_dir, &sweep_dir)?;
    println!(
        "Retail vs Sweep comparison: {} matched room(s), mean_luma_mae={:.2}, min_psnr={:.2} dB",
        report.entries.len(),
        report.mean_luma_mae,
        report.min_psnr_db
    );
    for entry in &report.entries {
        println!(
            "  {:<16} mae={:>6.2}  rmse={:>6.2}  psnr={:>5.2} dB  max_tile_delta={:>6.2}",
            entry.target_id,
            entry.metrics.luma_mae,
            entry.metrics.luma_rmse,
            entry.metrics.psnr_db,
            entry.metrics.max_tile_luma_delta
        );
    }

    if let Some(out_path) = out_json {
        std::fs::write(&out_path, serde_json::to_string_pretty(&report)?)?;
        println!("Wrote comparison report to {}", out_path.display());
    }
    Ok(())
}

/// Dispatch `sh2-retail-bridge warp-capture` (Linux only).
#[cfg(not(target_os = "linux"))]
pub fn dispatch_warp_capture(_args: &[String]) -> Result<()> {
    Err(BridgeError::UnsupportedPlatform)
}

/// Dispatch `sh2-retail-bridge warp-capture --arm-write (--plan <plan.json> | --from-sweep <report.json>) --out-dir <dir>`.
#[cfg(target_os = "linux")]
pub fn dispatch_warp_capture(args: &[String]) -> Result<()> {
    use std::process::Command;
    use std::time::Duration;

    use crate::env::{find_running_sh2pc_pid, inspect_linux_process_env};
    use crate::pe::PeImage;
    use crate::poller::RetailPoller;
    use crate::process::{LinuxProcessReader, LinuxProcessWriter};
    use crate::signatures::resolve_addresses;
    use crate::trainer::{is_fmv_playback_event_index, trigger_stage_room_warp, write_camera_pose};

    let mut arm_write = false;
    let mut pid_opt: Option<u32> = None;
    let mut plan_path: Option<PathBuf> = None;
    let mut from_sweep: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut capture_cmd_tpl: Option<String> = None;
    let mut settle_override_ms: Option<u64> = None;
    let mut room_filter: Vec<String> = Vec::new();
    let mut max_targets: Option<usize> = None;
    let mut telemetry_only = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--arm-write" => arm_write = true,
            "--pid" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--pid requires a value".into()))?;
                pid_opt = Some(
                    v.parse()
                        .map_err(|_| BridgeError::InvalidArgs(format!("invalid --pid `{v}`")))?,
                );
            }
            "--plan" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--plan requires a path".into()))?;
                plan_path = Some(PathBuf::from(v));
            }
            "--from-sweep" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--from-sweep requires a path".into())
                })?;
                from_sweep = Some(PathBuf::from(v));
            }
            "--out-dir" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--out-dir requires a path".into()))?;
                out_dir = Some(PathBuf::from(v));
            }
            "--capture-cmd" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--capture-cmd requires a command template".into())
                })?;
                capture_cmd_tpl = Some(v.clone());
            }
            "--settle-ms" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--settle-ms requires a number".into())
                })?;
                settle_override_ms =
                    Some(v.parse().map_err(|_| {
                        BridgeError::InvalidArgs(format!("invalid --settle-ms `{v}`"))
                    })?);
            }
            "--rooms" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--rooms requires CSV list".into()))?;
                room_filter.extend(
                    v.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                );
            }
            "--max-rooms" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--max-rooms requires a number".into())
                })?;
                max_targets =
                    Some(v.parse().map_err(|_| {
                        BridgeError::InvalidArgs(format!("invalid --max-rooms `{v}`"))
                    })?);
            }
            "--telemetry-only" => telemetry_only = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized warp-capture flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    if !arm_write {
        return Err(BridgeError::WriteModeDisarmed);
    }
    let out_dir = out_dir.unwrap_or_else(|| PathBuf::from("reports/retail_ref"));
    let mut plan = if let Some(ref p) = plan_path {
        load_plan_from_json(p)?
    } else if let Some(ref s) = from_sweep {
        plan_from_sweep_report_json(s, &room_filter, max_targets)?
    } else {
        return Err(BridgeError::InvalidArgs(
            "warp-capture requires --plan <plan.json> or --from-sweep <report.json>".into(),
        ));
    };
    if let Some(ms) = settle_override_ms {
        plan.settle_ms = ms;
    }
    if plan.targets.is_empty() {
        return Err(BridgeError::InvalidArgs(
            "warp-capture plan contains zero targets".into(),
        ));
    }

    std::fs::create_dir_all(&out_dir)?;

    let pid = match pid_opt {
        Some(p) => p,
        None => find_running_sh2pc_pid()?,
    };
    let env_info = inspect_linux_process_env(pid, None)?;
    let pe_bytes = std::fs::read(&env_info.exe_path)?;
    let pe = PeImage::parse(pe_bytes)?;
    let addrs = resolve_addresses(&pe)?;
    let poller = RetailPoller::new(addrs.clone());
    let reader = LinuxProcessReader::new(pid);
    let mut writer = LinuxProcessWriter::new(pid);
    writer.set_armed(true);

    let mut entries = Vec::with_capacity(plan.targets.len());
    let settle_timeout = Duration::from_millis(plan.settle_ms);
    for (idx, target) in plan.targets.iter().enumerate() {
        let cur = poller.poll_snapshot(&reader, idx as u64, 0)?;
        // Never warp mid-FMV (`event_index` 0x0E/0x0F = Bink video playback in `FUN_00401fc0`).
        if is_fmv_playback_event_index(u32::from(cur.event_index)) {
            eprintln!(
                "[WARN] skipping `{}`: sh2pc.exe is in FMV playback (event_index={:#x})",
                target.target_id, cur.event_index
            );
            continue;
        }

        let prev_room = cur.room_id;
        trigger_stage_room_warp(
            &writer,
            &addrs,
            cur.stage_id,
            target.stage_id,
            target.pos_mm,
            target.yaw_rad,
        )?;
        // Poll until `FUN_00401fc0` reaches `event_index == 4` or `room_id` updates on `target.stage_id`.
        std::thread::sleep(Duration::from_millis(400));
        let deadline = std::time::Instant::now() + settle_timeout;
        let mut post_warp = poller.poll_snapshot(&reader, idx as u64, 0)?;
        while std::time::Instant::now() < deadline {
            if post_warp.stage_id == target.stage_id
                && (post_warp.event_index == 4
                    || (post_warp.room_id != 0 && post_warp.room_id != prev_room))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            post_warp = poller.poll_snapshot(&reader, idx as u64, 0)?;
        }
        // Post-load settle for camera, fog, BGM, and actors to finish first-frame init.
        std::thread::sleep(Duration::from_millis(600));

        if let (Some(eye), Some(tgt)) = (target.camera_eye_mm, target.camera_target_mm) {
            let fov = target.camera_fov.unwrap_or(post_warp.camera.fov);
            write_camera_pose(&writer, &addrs, eye, tgt, fov)?;
            std::thread::sleep(Duration::from_millis(120));
        }

        let settled = poller.poll_snapshot(&reader, idx as u64, 0)?;
        validate_target_id(&target.target_id)?;
        let png_file = if telemetry_only {
            String::new()
        } else {
            let fname = format!("{}_retail.png", target.target_id);
            let png_path = out_dir.join(&fname);
            if let Some(ref tpl) = capture_cmd_tpl {
                let quoted_out = posix_shell_quote(&png_path.display().to_string());
                let cmd_str = tpl.replace("{out}", &quoted_out);
                let status = Command::new("sh").arg("-c").arg(&cmd_str).status()?;
                if !status.success() {
                    return Err(BridgeError::InvalidArgs(format!(
                        "capture command failed for `{}` (exit {:?})",
                        target.target_id,
                        status.code()
                    )));
                }
            } else {
                capture::capture_default_linux_png(&png_path)?;
            }
            fname
        };

        let player_pos_mm = settled
            .player
            .as_ref()
            .map(|p| p.pos_mm)
            .unwrap_or(target.pos_mm);
        entries.push(CapturedReferenceEntry {
            target_id: target.target_id.clone(),
            stage_id: settled.stage_id,
            room_id: settled.room_id,
            player_pos_mm,
            camera_eye_mm: settled.camera.eye_mm,
            camera_target_mm: settled.camera.target_mm,
            png_file: png_file.clone(),
            sh2ee_loaded: env_info.sh2ee_loaded,
            event_index: settled.event_index,
            camera_fov: settled.camera.fov,
            fog: Some(settled.fog.clone()),
            bgm_id: settled.audio.bgm_id,
            actors: settled.actors.clone(),
            effect2: settled.effect2.clone(),
        });
        println!(
            "[{}/{}] Captured {} (stage={}, room={:#04x}, ev={}, fog={:.0}..{:.0}, bgm={}, actors={})",
            idx + 1,
            plan.targets.len(),
            target.target_id,
            settled.stage_id,
            settled.room_id,
            settled.event_index,
            settled.fog.near,
            settled.fog.far,
            settled.audio.bgm_id,
            settled.actors.len(),
        );
    }

    let manifest = RetailCaptureManifest {
        game_version: format!("{:?}", addrs.version),
        sh2ee_loaded: env_info.sh2ee_loaded,
        entries,
    };
    let manifest_path = out_dir.join("retail_capture_manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    println!(
        "Wrote retail capture manifest to {}",
        manifest_path.display()
    );
    Ok(())
}
