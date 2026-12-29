//! Background worker jobs for [`ParityToolsTabState`]: Golden Trace recording,
//! `sh2-app --diff-trace`, scripted `warp-capture`, and `compare-sweep`.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use crate::process::{LinuxProcessReader, LinuxProcessWriter};
use crate::schema::{GoldenTraceHeader, GoldenTraceWriter, RETAIL_BRIDGE_SCHEMA_VERSION};
use crate::trainer::{check_fmv_playback_guard, trigger_stage_room_warp, write_camera_pose};
use crate::warp_capture::{
    compare_retail_against_sweep_dir, load_plan_from_json, plan_from_sweep_report_json,
    posix_shell_quote, validate_target_id, CapturedReferenceEntry, RetailCaptureManifest,
};

use super::ParityToolsTabState;

impl ParityToolsTabState {
    pub(super) fn start_recording(&mut self, sess: &crate::ui::AttachedSession, poll_hz: u32) {
        let path = PathBuf::from(self.trace_path.trim());
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let header = GoldenTraceHeader {
            record_type: "header".to_string(),
            schema_version: RETAIL_BRIDGE_SCHEMA_VERSION,
            game_version: sess.poller.addrs().version,
            binary_md5: sess.poller.addrs().binary_md5.clone(),
            sample_hz: poll_hz,
            environment: sess.env_info.clone(),
        };
        match File::create(&path)
            .map_err(crate::BridgeError::from)
            .and_then(|f| GoldenTraceWriter::start(BufWriter::new(f), &header))
        {
            Ok(writer) => {
                self.recorder = Some(writer);
                self.recorded_frames = 0;
                self.append_log(format!("Recording Golden Trace to {}...", path.display()));
            }
            Err(err) => self.append_log(format!("[ERROR] Start recording failed: {err}")),
        }
    }

    pub(super) fn spawn_diff_trace_job(&mut self) {
        let trace = self.trace_path.trim().to_string();
        let json_out = self.diff_json_out.trim().to_string();
        let pos_tol = self.pos_tol_mm.trim().to_string();
        let yaw_tol = self.yaw_tol_deg.trim().to_string();
        let cam_tol = self.cam_tol_mm.trim().to_string();

        let (tx, rx) = mpsc::channel();
        self.job_running = true;
        self.job_label = "sh2-app --diff-trace".to_string();
        self.job_rx = Some(rx);

        std::thread::spawn(move || {
            let mut args = vec![
                "--diff-trace".to_string(),
                trace,
                "--diff-pos-tol".to_string(),
                pos_tol,
                "--diff-yaw-tol".to_string(),
                yaw_tol,
                "--diff-cam-tol".to_string(),
                cam_tol,
            ];
            if !json_out.is_empty() {
                args.push("--diff-json".to_string());
                args.push(json_out);
            }
            let output = run_sh2_app_command(&args);
            match output {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    if !stdout.trim().is_empty() {
                        let _ = tx.send(stdout.trim().to_string());
                    }
                    if !stderr.trim().is_empty() {
                        let _ = tx.send(stderr.trim().to_string());
                    }
                    let tag = if out.status.success() {
                        "[DONE]"
                    } else {
                        "[ERROR]"
                    };
                    let _ = tx.send(format!("{tag} --diff-trace exited with {}", out.status));
                }
                Err(err) => {
                    let _ = tx.send(format!("[ERROR] Failed to spawn sh2-app: {err}"));
                }
            }
        });
    }

    pub(super) fn spawn_warp_capture_job(&mut self, sess: &crate::ui::AttachedSession) {
        let Some(pid) = sess.env_info.pid else {
            self.append_log("[ERROR] Attached session has no PID".to_string());
            return;
        };
        let addrs = sess.poller.addrs().clone();
        let sh2ee_loaded = sess.env_info.sh2ee_loaded;
        let use_custom = self.use_custom_plan;
        let src = PathBuf::from(self.source_json_path.trim());
        let rooms: Vec<String> = self
            .rooms_filter
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let settle_ms = self.settle_ms.trim().parse::<u64>().unwrap_or(2500);
        let out_dir = PathBuf::from(self.retail_out_dir.trim());
        let capture_tpl = self.capture_cmd_tpl.trim().to_string();

        let (tx, rx) = mpsc::channel();
        self.job_running = true;
        self.job_label = "warp-capture".to_string();
        self.job_rx = Some(rx);

        std::thread::spawn(move || {
            let plan_res = if use_custom {
                load_plan_from_json(&src)
            } else {
                plan_from_sweep_report_json(&src, &rooms, None)
            };
            let mut plan = match plan_res {
                Ok(p) => p,
                Err(err) => {
                    let _ = tx.send(format!("[ERROR] Plan load failed: {err}"));
                    return;
                }
            };
            plan.settle_ms = settle_ms;
            if plan.targets.is_empty() {
                let _ = tx.send("[ERROR] Warp-capture plan has zero targets".to_string());
                return;
            }
            if let Err(err) = std::fs::create_dir_all(&out_dir) {
                let _ = tx.send(format!("[ERROR] create_dir_all failed: {err}"));
                return;
            }

            let poller = crate::poller::RetailPoller::new(addrs.clone());
            let reader = LinuxProcessReader::new(pid);
            let mut writer = LinuxProcessWriter::new(pid);
            writer.set_armed(true);

            let mut entries = Vec::with_capacity(plan.targets.len());
            for (idx, target) in plan.targets.iter().enumerate() {
                if let Err(err) = validate_target_id(&target.target_id) {
                    let _ = tx.send(format!("[ERROR] {err}"));
                    return;
                }
                let cur = match poller.poll_snapshot(&reader, idx as u64, 0) {
                    Ok(s) => s,
                    Err(err) => {
                        let _ = tx.send(format!("[ERROR] poll failed: {err}"));
                        return;
                    }
                };
                match check_fmv_playback_guard(&reader, &addrs, false) {
                    Ok(Some(msg)) => {
                        let _ = tx.send(format!("[WARN] skipping `{}`: {msg}", target.target_id));
                        continue;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let _ = tx.send(format!("[ERROR] FMV guard read failed: {err}"));
                        return;
                    }
                }
                if let Err(err) = trigger_stage_room_warp(
                    &writer,
                    &addrs,
                    cur.stage_id,
                    target.stage_id,
                    target.pos_mm,
                    target.yaw_rad,
                ) {
                    let _ = tx.send(format!("[ERROR] warp failed: {err}"));
                    return;
                }
                std::thread::sleep(Duration::from_millis(plan.settle_ms));

                let post_warp = match poller.poll_snapshot(&reader, idx as u64, 0) {
                    Ok(s) => s,
                    Err(err) => {
                        let _ = tx.send(format!("[ERROR] post-warp poll failed: {err}"));
                        return;
                    }
                };
                if let (Some(eye), Some(tgt)) = (target.camera_eye_mm, target.camera_target_mm) {
                    let fov = target.camera_fov.unwrap_or(post_warp.camera.fov);
                    if let Err(err) = write_camera_pose(&writer, &addrs, eye, tgt, fov) {
                        let _ = tx.send(format!("[ERROR] camera lock failed: {err}"));
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }

                let settled = match poller.poll_snapshot(&reader, idx as u64, 0) {
                    Ok(s) => s,
                    Err(err) => {
                        let _ = tx.send(format!("[ERROR] settled poll failed: {err}"));
                        return;
                    }
                };
                let png_file = format!("{}_retail.png", target.target_id);
                let png_path = out_dir.join(&png_file);
                if let Err(err) = run_capture_png(&png_path, &capture_tpl) {
                    let _ = tx.send(format!("[ERROR] {err}"));
                    return;
                }
                entries.push(CapturedReferenceEntry {
                    target_id: target.target_id.clone(),
                    stage_id: settled.stage_id,
                    room_id: settled.room_id,
                    player_pos_mm: settled
                        .player
                        .as_ref()
                        .map(|p| p.pos_mm)
                        .unwrap_or(target.pos_mm),
                    camera_eye_mm: settled.camera.eye_mm,
                    camera_target_mm: settled.camera.target_mm,
                    png_file,
                    sh2ee_loaded,
                    event_index: settled.event_index,
                    camera_fov: settled.camera.fov,
                    fog: Some(settled.fog.clone()),
                    bgm_id: settled.audio.bgm_id,
                    actors: settled.actors.clone(),
                    effect2: settled.effect2.clone(),
                });
                let _ = tx.send(format!(
                    "[{}/{}] Captured {} -> {}",
                    idx + 1,
                    plan.targets.len(),
                    target.target_id,
                    png_path.display()
                ));
            }

            let manifest = RetailCaptureManifest {
                game_version: format!("{:?}", addrs.version),
                sh2ee_loaded,
                entries,
            };
            let manifest_path = out_dir.join("retail_capture_manifest.json");
            match serde_json::to_string_pretty(&manifest)
                .map_err(crate::BridgeError::from)
                .and_then(|s| std::fs::write(&manifest_path, s).map_err(crate::BridgeError::from))
            {
                Ok(()) => {
                    let _ = tx.send(format!(
                        "[DONE] Wrote manifest to {}",
                        manifest_path.display()
                    ));
                }
                Err(err) => {
                    let _ = tx.send(format!("[ERROR] Write manifest failed: {err}"));
                }
            }
        });
    }

    pub(super) fn spawn_compare_sweep_job(&mut self) {
        let retail_dir = PathBuf::from(self.retail_out_dir.trim());
        let sweep_dir = PathBuf::from(self.sweep_dir.trim());
        let (tx, rx) = mpsc::channel();
        self.job_running = true;
        self.job_label = "compare-sweep".to_string();
        self.job_rx = Some(rx);

        std::thread::spawn(move || {
            match compare_retail_against_sweep_dir(&retail_dir, &sweep_dir) {
                Ok(report) => {
                    let mut lines = vec![format!(
                        "Matched {} room(s): mean_luma_mae={:.2}, min_psnr={:.2} dB",
                        report.entries.len(),
                        report.mean_luma_mae,
                        report.min_psnr_db
                    )];
                    for e in &report.entries {
                        lines.push(format!(
                            "  {:<16} mae={:>6.2}  psnr={:>5.2} dB  max_tile={:>6.2}",
                            e.target_id,
                            e.metrics.luma_mae,
                            e.metrics.psnr_db,
                            e.metrics.max_tile_luma_delta
                        ));
                    }
                    lines.push("[DONE] compare-sweep complete.".to_string());
                    let _ = tx.send(lines.join("\n"));
                }
                Err(err) => {
                    let _ = tx.send(format!("[ERROR] compare-sweep failed: {err}"));
                }
            }
        });
    }
}

fn run_sh2_app_command(args: &[String]) -> std::io::Result<std::process::Output> {
    if let Ok(exe) = std::env::current_exe() {
        let sibling = exe.with_file_name("sh2-app");
        if sibling.is_file() {
            return Command::new(sibling).args(args).output();
        }
    }
    let mut cmd = Command::new("cargo");
    cmd.args(["run", "--bin", "sh2-app", "--"]);
    cmd.args(args);
    cmd.output()
}

fn run_capture_png(out_path: &Path, capture_tpl: &str) -> Result<(), String> {
    if !capture_tpl.is_empty() {
        let quoted = posix_shell_quote(&out_path.display().to_string());
        let cmd_str = capture_tpl.replace("{out}", &quoted);
        let status = Command::new("sh")
            .arg("-c")
            .arg(&cmd_str)
            .status()
            .map_err(|e| format!("capture command failed: {e}"))?;
        if status.success() {
            return Ok(());
        }
        return Err(format!("capture command exited with {status}"));
    }
    for (bin, args) in [
        ("grim", vec![out_path.to_string_lossy().into_owned()]),
        (
            "scrot",
            vec!["-o".to_string(), out_path.to_string_lossy().into_owned()],
        ),
        (
            "import",
            vec![
                "-window".to_string(),
                "root".to_string(),
                out_path.to_string_lossy().into_owned(),
            ],
        ),
    ] {
        if let Ok(status) = Command::new(bin).args(&args).status() {
            if status.success() {
                return Ok(());
            }
        }
    }
    Err("no screenshot tool (grim/scrot/import) succeeded — set Capture Cmd".to_string())
}
