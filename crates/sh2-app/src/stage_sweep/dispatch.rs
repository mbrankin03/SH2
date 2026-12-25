//! Early-exit CLI dispatchers for the 5 headless system sweeps (`--cutscene-sweep`,
//! `--puzzle-sweep`, `--combat-sweep`, `--audio-sweep`, `--save-ending-sweep`) and
//! `--headless-gameplay`.

use std::path::PathBuf;

use crate::cli::SystemSweepCliFlags;

use super::{
    run_audio_sweep, run_combat_sweep, run_cutscene_sweep, run_headless_gameplay_capture,
    run_puzzle_sweep, run_save_ending_sweep, AudioSweepConfig, CombatSweepConfig,
    CutsceneSweepConfig, PuzzleSweepConfig, SaveEndingSweepConfig,
};

/// Executes any requested system sweep CLI command and exits the process with code `0` (pass)
/// or `1` (failure). Returns immediately if no system sweep flag was provided.
pub fn handle_system_sweep_cli(flags: &SystemSweepCliFlags) {
    if let Some(ref out_dir) = flags.cutscene_sweep_out_dir {
        let cfg = CutsceneSweepConfig {
            out_dir: PathBuf::from(out_dir),
            enable_gpu_check: flags.cutscene_sweep_gpu,
        };
        match run_cutscene_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Cutscene sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(ref out_dir) = flags.puzzle_sweep_out_dir {
        let cfg = PuzzleSweepConfig {
            out_dir: PathBuf::from(out_dir),
        };
        match run_puzzle_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Puzzle sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(ref out_dir) = flags.combat_sweep_out_dir {
        let cfg = CombatSweepConfig {
            out_dir: PathBuf::from(out_dir),
            enable_gpu_capture: flags.combat_sweep_gpu,
        };
        match run_combat_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Combat & boss sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(ref out_dir) = flags.audio_sweep_out_dir {
        let cfg = AudioSweepConfig {
            out_dir: PathBuf::from(out_dir),
        };
        match run_audio_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Audio PCM sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(ref out_dir) = flags.save_ending_sweep_out_dir {
        let cfg = SaveEndingSweepConfig {
            out_dir: PathBuf::from(out_dir),
        };
        match run_save_ending_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Save/load & ending sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(ref route_id) = flags.headless_gameplay_route {
        let out_dir = flags
            .headless_gameplay_out_dir
            .as_deref()
            .unwrap_or("reports/headless_gameplay");
        match run_headless_gameplay_capture(route_id, PathBuf::from(out_dir).as_path()) {
            Ok(summary) => {
                println!(
                    "SH2 Headless Gameplay ({}): {} ticks -> {} 30fps frames | final room={} pos={:?} | out={}",
                    summary.route_id,
                    summary.total_ticks,
                    summary.frames_rendered,
                    summary.final_room,
                    summary.final_pos_mm,
                    summary.out_dir
                );
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("Headless gameplay capture failed: {err}");
                std::process::exit(1);
            }
        }
    }
}
