//! Headless Silent Hill 2 Deterministic Campaign Replay & Per-Tick State-Diff CLI (`SH2-327`).
//!
//! Zero GPU, windowing, or audio dependencies — designed for local regression hunting and CI:
//! - `sh2-replay run <route.replay | built-in-id> --out <dump.json.gz>`
//! - `sh2-replay compare <baseline.dump.json.gz> <candidate.dump.json.gz>`
//! - `sh2-replay verify-determinism <route.replay | built-in-id | --all>`
//! - `sh2-replay list-routes`
//! - `sh2-replay export-routes <out-dir>`

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sh2_assets::AssetPathResolver;
use sh2_core::campaign::replay::{
    built_in_replay_routes, compare_dumps, encode_dump_gzip, find_built_in_route, fnv1a_64_hex,
    read_dump_file, verify_double_run_determinism, write_dump_file, CampaignReplayRunner,
    ReplayError, ReplayRecording, ReplayRunConfig,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match run_cli(&args) {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::from(2)
        }
    }
}

fn run_cli(args: &[String]) -> Result<ExitCode, String> {
    if args.len() < 2 || matches!(args[1].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return Ok(ExitCode::SUCCESS);
    }

    match args[1].as_str() {
        "run" => cmd_run(&args[2..]),
        "compare" => cmd_compare(&args[2..]),
        "verify-determinism" => cmd_verify_determinism(&args[2..]),
        "list-routes" => cmd_list_routes(),
        "export-routes" => cmd_export_routes(&args[2..]),
        other => {
            print_usage();
            Err(format!("unknown subcommand '{other}'"))
        }
    }
}

fn print_usage() {
    println!(
        "sh2-replay — Silent Hill 2 Deterministic Campaign Replay & State-Diff CLI (SH2-327)\n\
         \n\
         USAGE:\n\
           sh2-replay run <route.replay | built-in-id> [--out <dump.json.gz>]\n\
           sh2-replay compare <baseline.dump.json[.gz]> <candidate.dump.json[.gz]>\n\
           sh2-replay verify-determinism <route.replay | built-in-id | --all>\n\
           sh2-replay list-routes\n\
           sh2-replay export-routes <out-dir>"
    );
}

fn load_recording_arg(target: &str) -> Result<ReplayRecording, String> {
    let path = Path::new(target);
    if path.exists() {
        return ReplayRecording::load_from_file(path).map_err(|e| e.to_string());
    }
    if let Some(spec) = find_built_in_route(target) {
        return Ok(spec.recording);
    }
    Err(format!(
        "route '{target}' not found on disk and is not a built-in route (run `sh2-replay list-routes`)"
    ))
}

fn cmd_run(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() {
        return Err("missing <route.replay | built-in-id> argument for `run`".to_string());
    }
    let target = &args[0];
    let mut out_path: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--out" || args[i] == "-o" {
            let Some(p) = args.get(i + 1) else {
                return Err("missing path after --out".to_string());
            };
            out_path = Some(PathBuf::from(p));
            i += 2;
        } else if let Some(p) = args[i].strip_prefix("--out=") {
            out_path = Some(PathBuf::from(p));
            i += 1;
        } else {
            return Err(format!("unexpected argument '{}' for `run`", args[i]));
        }
    }

    let recording = load_recording_arg(target)?;
    let resolver = AssetPathResolver::resolve();
    let exec = CampaignReplayRunner::run_with_state_dump(
        &recording,
        &resolver,
        &ReplayRunConfig::default(),
    )
    .map_err(|e| e.to_string())?;

    let gz_bytes = encode_dump_gzip(&exec.dump).map_err(|e| e.to_string())?;
    let digest = fnv1a_64_hex(&gz_bytes);

    if let Some(ref path) = out_path {
        write_dump_file(path, &exec.dump).map_err(|e| e.to_string())?;
        println!(
            "Wrote state dump '{}' ({} ticks, {} bytes gzip mtime=0, fnv1a={digest})",
            path.display(),
            exec.dump.ticks.len(),
            gz_bytes.len()
        );
    } else {
        println!(
            "Executed '{}' ({} ticks, stage={}, room={}, cld_walls={}, cam={}, finite={}, fnv1a={digest})",
            recording.name,
            exec.outcome.ticks_executed,
            exec.outcome.final_stage_id,
            exec.outcome.final_room_id,
            exec.loaded_cld_walls,
            exec.loaded_cam_file,
            exec.outcome.all_transforms_finite,
        );
    }

    Ok(if exec.outcome.all_transforms_finite {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn cmd_compare(args: &[String]) -> Result<ExitCode, String> {
    if args.len() != 2 {
        return Err(
            "usage: sh2-replay compare <baseline.dump.json[.gz]> <candidate.dump.json[.gz]>"
                .to_string(),
        );
    }
    let baseline = read_dump_file(Path::new(&args[0])).map_err(|e| e.to_string())?;
    let candidate = read_dump_file(Path::new(&args[1])).map_err(|e| e.to_string())?;
    let report = compare_dumps(&baseline, &candidate);
    println!("{report}");
    Ok(if report.is_identical() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn cmd_verify_determinism(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() {
        return Err(
            "missing <route.replay | built-in-id | --all> argument for `verify-determinism`"
                .to_string(),
        );
    }
    let resolver = AssetPathResolver::resolve();
    let cfg = ReplayRunConfig::default();

    let recordings: Vec<ReplayRecording> = if args[0] == "--all" {
        built_in_replay_routes()
            .into_iter()
            .map(|s| s.recording)
            .collect()
    } else {
        vec![load_recording_arg(&args[0])?]
    };

    let mut all_passed = true;
    for rec in &recordings {
        let rep = verify_double_run_determinism(rec, &resolver, &cfg)
            .map_err(|e: ReplayError| e.to_string())?;
        if rep.passed() {
            println!(
                "PASS  {:<26} {:>4} ticks  {:>6} B gz (mtime=0)  fnv1a={}",
                rep.route_name, rep.ticks_executed, rep.gzip_bytes_a, rep.digest_a
            );
        } else {
            all_passed = false;
            println!(
                "FAIL  {:<26} byte_identical={}  {}",
                rep.route_name, rep.byte_identical, rep.compare_report
            );
        }
    }

    Ok(if all_passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn cmd_list_routes() -> Result<ExitCode, String> {
    for spec in built_in_replay_routes() {
        println!(
            "{:<26} stage={:<2} frames={:<4} {}",
            spec.id,
            spec.recording.start_stage_id,
            spec.recording.frames.len(),
            spec.description
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_export_routes(args: &[String]) -> Result<ExitCode, String> {
    let Some(dir_arg) = args.first() else {
        return Err("missing <out-dir> argument for `export-routes`".to_string());
    };
    let out_dir = Path::new(dir_arg);
    for spec in built_in_replay_routes() {
        let out_path = out_dir.join(format!("{}.replay", spec.id));
        spec.recording
            .save_to_file(&out_path)
            .map_err(|e| e.to_string())?;
        println!("Exported {}", out_path.display());
    }
    Ok(ExitCode::SUCCESS)
}
