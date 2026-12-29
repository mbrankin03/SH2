//! CLI entrypoint for `sh2-retail-bridge` (`verify-pe`, `inspect`, `record`).

use std::path::Path;

use sh2_retail_bridge::pe::PeImage;
use sh2_retail_bridge::signatures::resolve_addresses;
use sh2_retail_bridge::{BridgeError, Result};

#[cfg(target_os = "linux")]
use std::fs::File;
#[cfg(target_os = "linux")]
use std::io::BufWriter;
#[cfg(target_os = "linux")]
use std::net::SocketAddr;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use sh2_retail_bridge::control::{ControlServer, DEFAULT_CONTROL_PORT};
#[cfg(target_os = "linux")]
use sh2_retail_bridge::env::{find_running_sh2pc_pid, inspect_linux_process_env};
#[cfg(target_os = "linux")]
use sh2_retail_bridge::mirror::{RetailMirrorSender, DEFAULT_MIRROR_PORT};
#[cfg(target_os = "linux")]
use sh2_retail_bridge::poller::RetailPoller;
#[cfg(target_os = "linux")]
use sh2_retail_bridge::process::{launch_wine_sh2pc, LinuxProcessReader, LinuxProcessWriter};
#[cfg(target_os = "linux")]
use sh2_retail_bridge::schema::{
    GoldenTraceHeader, GoldenTraceWriter, RetailFrameSnapshot, RETAIL_BRIDGE_SCHEMA_VERSION,
};

fn main() {
    if let Err(err) = run() {
        eprintln!("sh2-retail-bridge error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };

    match cmd {
        "verify-pe" => {
            let Some(path) = args.get(1) else {
                print_usage();
                return Err(BridgeError::InvalidArgs(
                    "verify-pe requires <path/to/sh2pc.exe>".into(),
                ));
            };
            cmd_verify_pe(Path::new(path))
        }
        "inspect" => cmd_live(&args[1..], LiveMode::Inspect),
        "record" => cmd_live(&args[1..], LiveMode::Record),
        "mirror" => cmd_live(&args[1..], LiveMode::Mirror),
        "trainer" | "ui" => cmd_trainer(&args[1..]),
        "actors" | "effect2" | "flags" | "item-flag" | "warp" | "set-hp" | "set-camera"
        | "flashlight" => sh2_retail_bridge::cli_trainer::dispatch_cli_trainer(cmd, &args[1..]),
        "warp-capture" => sh2_retail_bridge::warp_capture::dispatch_warp_capture(&args[1..]),
        "compare-sweep" => sh2_retail_bridge::warp_capture::dispatch_compare_sweep(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => {
            print_usage();
            Err(BridgeError::InvalidArgs(format!(
                "unknown subcommand `{other}`"
            )))
        }
    }
}

fn cmd_verify_pe(path: &Path) -> Result<()> {
    let bytes = std::fs::read(path)?;
    let pe = PeImage::parse(bytes)?;
    let addrs = resolve_addresses(&pe)?;
    let val = serde_json::to_value(&addrs)?;
    let formatted = format_addresses_hex(&val);
    println!("{}", serde_json::to_string_pretty(&formatted)?);
    Ok(())
}

fn format_addresses_hex(val: &serde_json::Value) -> serde_json::Value {
    match val {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                let nv = match v.as_u64() {
                    Some(n) => serde_json::Value::String(format!("0x{n:08X}")),
                    None => v.clone(),
                };
                out.insert(k.clone(), nv);
            }
            serde_json::Value::Object(out)
        }
        other => other.clone(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveMode {
    Inspect,
    Record,
    Mirror,
}

#[cfg(not(target_os = "linux"))]
fn cmd_live(_args: &[String], _mode: LiveMode) -> Result<()> {
    Err(BridgeError::UnsupportedPlatform)
}

#[cfg(target_os = "linux")]
fn cmd_live(args: &[String], mode: LiveMode) -> Result<()> {
    let mut pid_opt: Option<u32> = None;
    let mut launch_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut mirror_target: SocketAddr = SocketAddr::from(([127, 0, 0, 1], DEFAULT_MIRROR_PORT));
    let mut control_addr: SocketAddr = SocketAddr::from(([127, 0, 0, 1], DEFAULT_CONTROL_PORT));
    let mut hz: u32 = if mode == LiveMode::Inspect { 30 } else { 60 };
    let mut max_frames: Option<u64> = None;
    let mut disable_sh2ee = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--pid requires a value".into()))?;
                pid_opt =
                    Some(v.parse().map_err(|_| {
                        BridgeError::InvalidArgs(format!("invalid --pid value `{v}`"))
                    })?);
            }
            "--launch" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--launch requires a path".into()))?;
                launch_path = Some(PathBuf::from(v));
            }
            "--out" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--out requires a path".into()))?;
                out_path = Some(PathBuf::from(v));
            }
            "--target" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--target requires host:port".into())
                })?;
                mirror_target = v.parse().map_err(|_| {
                    BridgeError::InvalidArgs(format!("invalid --target socket address `{v}`"))
                })?;
            }
            "--control" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| {
                    BridgeError::InvalidArgs("--control requires host:port".into())
                })?;
                control_addr = v.parse().map_err(|_| {
                    BridgeError::InvalidArgs(format!("invalid --control socket address `{v}`"))
                })?;
            }
            "--hz" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--hz requires a number".into()))?;
                let parsed: u32 = v
                    .parse()
                    .map_err(|_| BridgeError::InvalidArgs(format!("invalid --hz value `{v}`")))?;
                hz = parsed.clamp(1, 120);
            }
            "--frames" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--frames requires a number".into()))?;
                max_frames = Some(v.parse().map_err(|_| {
                    BridgeError::InvalidArgs(format!("invalid --frames value `{v}`"))
                })?);
            }
            "--once" => {
                max_frames = Some(1);
            }
            "--vanilla" => {
                disable_sh2ee = true;
            }
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }

    let _child = if let Some(ref exe) = launch_path {
        eprintln!("Launching Wine sh2pc.exe (waiting for process)...");
        Some(launch_wine_sh2pc(exe, disable_sh2ee)?)
    } else {
        None
    };

    let pid = match pid_opt {
        Some(p) => p,
        None if launch_path.is_some() => wait_for_sh2pc_pid(Duration::from_secs(20))?,
        None => find_running_sh2pc_pid()?,
    };
    let env_info = if launch_path.is_some() {
        wait_for_sh2pc_env(pid, launch_path.as_deref(), Duration::from_secs(15))?
    } else {
        inspect_linux_process_env(pid, launch_path.as_deref())?
    };
    let pe_bytes = std::fs::read(&env_info.exe_path)?;
    let pe = PeImage::parse(pe_bytes)?;
    let addrs = resolve_addresses(&pe)?;
    let poller = RetailPoller::new(addrs.clone());
    let reader = LinuxProcessReader::new(pid);
    let mut control_writer = LinuxProcessWriter::new(pid);
    let control_server = match ControlServer::bind(control_addr) {
        Ok(srv) => {
            eprintln!("Control RPC listening on {}", srv.local_addr());
            Some(srv)
        }
        Err(err) => {
            eprintln!("Control RPC unavailable on {control_addr} ({err}) — continuing without RPC");
            None
        }
    };

    if launch_path.is_some() {
        wait_for_first_poll(&poller, &reader, Duration::from_secs(30))?;
    }

    let badge = if env_info.sh2ee_loaded {
        "SH2:EE ACTIVE"
    } else {
        "VANILLA sh2pc.exe"
    };
    eprintln!(
        "Attached to PID {pid} ({:?}, MD5 {}, {badge}, {} Hz)",
        addrs.version, addrs.binary_md5, hz
    );

    let sh2ee_loaded = env_info.sh2ee_loaded;
    let mut trace_writer = if mode == LiveMode::Record {
        let path = out_path.unwrap_or_else(|| PathBuf::from("retail_trace.jsonl"));
        let file = File::create(&path)?;
        let header = GoldenTraceHeader {
            record_type: "header".to_string(),
            schema_version: RETAIL_BRIDGE_SCHEMA_VERSION,
            game_version: addrs.version,
            binary_md5: addrs.binary_md5.clone(),
            sample_hz: hz,
            environment: env_info,
        };
        eprintln!("Recording Golden Trace to {}", path.display());
        Some(GoldenTraceWriter::start(BufWriter::new(file), &header)?)
    } else {
        None
    };

    let mirror_sender = if mode == LiveMode::Mirror {
        let sender = RetailMirrorSender::bind(mirror_target)?;
        eprintln!(
            "Streaming live retail snapshots to UDP {} ({hz} Hz)",
            sender.target()
        );
        Some(sender)
    } else {
        None
    };

    let start = Instant::now();
    let interval = Duration::from_secs_f64(1.0 / f64::from(hz));
    let mut frame_idx = 0u64;

    let mut consecutive_read_errors = 0u32;
    loop {
        if let Some(ref srv) = control_server {
            srv.poll_once(&poller, &reader, &mut control_writer, |w, armed| {
                w.set_armed(armed);
            });
        }
        let elapsed_ms = start.elapsed().as_millis() as u64;
        let snap = match poller.poll_snapshot(&reader, frame_idx, elapsed_ms) {
            Ok(s) => {
                consecutive_read_errors = 0;
                s
            }
            Err(BridgeError::MemoryRead { ref reason, .. })
                if reason.contains("No such process") =>
            {
                eprintln!("sh2pc.exe exited — stopping retail bridge cleanly.");
                break;
            }
            Err(BridgeError::MemoryRead { ref reason, .. })
                if reason.contains("Operation not permitted") =>
            {
                return Err(BridgeError::MemoryRead {
                    va: 0,
                    len: 0,
                    reason: reason.clone(),
                });
            }
            Err(err) if mode == LiveMode::Mirror => {
                consecutive_read_errors = consecutive_read_errors.saturating_add(1);
                if consecutive_read_errors == 1 || consecutive_read_errors.is_multiple_of(60) {
                    eprintln!("transient mirror read error (retrying): {err}");
                }
                std::thread::sleep(interval);
                continue;
            }
            Err(err) => return Err(err),
        };
        if let Some(ref mut writer) = trace_writer {
            writer.write_frame(snap)?;
        } else if let Some(ref sender) = mirror_sender {
            let _ = sender.send_snapshot(addrs.version, sh2ee_loaded, snap);
        } else {
            print_compact_snapshot(&snap);
        }
        frame_idx += 1;
        if let Some(limit) = max_frames {
            if frame_idx >= limit {
                break;
            }
        }
        std::thread::sleep(interval);
    }

    if let Some(ref mut writer) = trace_writer {
        writer.flush()?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn print_compact_snapshot(s: &RetailFrameSnapshot) {
    let (px, py, pz, yaw, hp, clip, frame) = s
        .player
        .as_ref()
        .map(|p| {
            (
                p.pos_mm[0],
                p.pos_mm[1],
                p.pos_mm[2],
                p.yaw_rad,
                p.hp,
                p.anim_clip_id,
                p.anim_frame_abs,
            )
        })
        .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0));
    println!(
        "[#{:05} {:>6}ms] room={:#04x} ev={} ch={} pos=({:.1},{:.1},{:.1}) yaw={:.2} hp={:.1} anim={}:{:.2} actors={} cam_fov={:.1} fog=({:.0}..{:.0} n={} sz={:.0} a={} col={:#010x}) se3d={} se2d={}",
        s.frame_idx,
        s.elapsed_ms,
        s.room_id,
        s.event_index,
        s.chapter_id,
        px,
        py,
        pz,
        yaw,
        hp,
        clip,
        frame,
        s.actors.len(),
        s.camera.fov,
        s.fog.near,
        s.fog.far,
        s.fog.env_part_num,
        s.fog.env_size_mm,
        s.fog.env_alpha_u8,
        s.fog.particle_color_argb,
        s.audio.se_3d_channels.len(),
        s.audio.se_2d_channels.len(),
    );
}

#[cfg(target_os = "linux")]
fn wait_for_sh2pc_pid(timeout: Duration) -> Result<u32> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(pid) = find_running_sh2pc_pid() {
            return Ok(pid);
        }
        if Instant::now() >= deadline {
            return find_running_sh2pc_pid();
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(target_os = "linux")]
fn wait_for_sh2pc_env(
    pid: u32,
    fallback_exe: Option<&Path>,
    timeout: Duration,
) -> Result<sh2_retail_bridge::env::RetailEnvironmentInfo> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(info) = inspect_linux_process_env(pid, fallback_exe) {
            return Ok(info);
        }
        if Instant::now() >= deadline {
            return inspect_linux_process_env(pid, fallback_exe);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(target_os = "linux")]
fn wait_for_first_poll(
    poller: &RetailPoller,
    reader: &LinuxProcessReader,
    timeout: Duration,
) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        match poller.poll_snapshot(reader, 0, 0) {
            Ok(_) => return Ok(()),
            Err(BridgeError::MemoryRead { ref reason, .. })
                if reason.contains("Operation not permitted") =>
            {
                return poller.poll_snapshot(reader, 0, 0).map(|_| ());
            }
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(not(all(target_os = "linux", feature = "gui")))]
fn cmd_trainer(_args: &[String]) -> Result<()> {
    Err(BridgeError::UnsupportedPlatform)
}

#[cfg(all(target_os = "linux", feature = "gui"))]
fn cmd_trainer(args: &[String]) -> Result<()> {
    let mut pid_opt: Option<u32> = None;
    let mut launch_path: Option<PathBuf> = None;
    let mut disable_sh2ee = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--pid requires a value".into()))?;
                pid_opt =
                    Some(v.parse().map_err(|_| {
                        BridgeError::InvalidArgs(format!("invalid --pid value `{v}`"))
                    })?);
            }
            "--launch" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| BridgeError::InvalidArgs("--launch requires a path".into()))?;
                launch_path = Some(PathBuf::from(v));
            }
            "--vanilla" => disable_sh2ee = true,
            other => {
                return Err(BridgeError::InvalidArgs(format!(
                    "unrecognized flag `{other}`"
                )));
            }
        }
        i += 1;
    }
    sh2_retail_bridge::ui::launch_trainer_ui(pid_opt, launch_path, disable_sh2ee)
}

fn print_usage() {
    println!(
        "Usage:
  sh2-retail-bridge verify-pe <path/to/sh2pc.exe>
  sh2-retail-bridge inspect [--pid <PID> | --launch <path/to/sh2pc.exe>] [--vanilla] [--hz <30>] [--once | --frames <N>]
  sh2-retail-bridge record  --out <trace.jsonl> [--pid <PID> | --launch <path/to/sh2pc.exe>] [--vanilla] [--hz <60>] [--frames <N>]
  sh2-retail-bridge mirror  [--target <127.0.0.1:47202>] [--pid <PID> | --launch <path/to/sh2pc.exe>] [--vanilla] [--hz <60>] [--frames <N>]
  sh2-retail-bridge trainer    [--pid <PID>] [--launch <path/to/sh2pc.exe>] [--vanilla]
  sh2-retail-bridge actors     [--pid <PID>] [--control <host:port>] [--json]
  sh2-retail-bridge effect2    [--pid <PID>] [--control <host:port>] [--filter <substr>] [--json]
  sh2-retail-bridge flags      [--pid <PID>] (--bit <N|0xHEX> | --only-set) [--set <0|1> --arm-write]
  sh2-retail-bridge item-flag  [--pid <PID>] [--bit <N|0xHEX>] [--set <0|1> --arm-write]
  sh2-retail-bridge warp       --arm-write [--pid <PID>] (--stage <1..58> --pos <x,y,z> [--yaw <rad>] | --report <telemetry.json>) [--in-place] [--force]
  sh2-retail-bridge set-hp     --arm-write [--pid <PID>] (--player | --slot <0..31>) --hp <f32>
  sh2-retail-bridge set-camera --arm-write [--pid <PID>] --eye <x,y,z> --target <x,y,z> [--fov <scr_z>]
  sh2-retail-bridge flashlight --arm-write [--pid <PID>] <on|off>
  sh2-retail-bridge warp-capture --arm-write (--plan <plan.json> | --from-sweep <report.json>) --out-dir <dir> [--capture-cmd \"<cmd> {{out}}\"]
  sh2-retail-bridge compare-sweep --retail-dir <dir> --sweep-dir <reports/sweep> [--out <diff.json>]"
    );
}
