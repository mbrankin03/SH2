//! Tracing initialization, crash panic hook setup, and early-exit CLI commands.

use crate::cli::CliArgs;

/// Default `tracing` filter directive suppressing `wgpu_hal::vulkan` per-frame
/// `Suboptimal present of frame N` & `wgpu_hal::vulkan::conv` present-mode warnings
/// (`VK_PRESENT_MODE_FIFO_LATEST_READY_EXT` = `1000361000` in `wgpu 23.0`) and noisy
/// `naga::back::spv::writer` `Skip function` info logs so the 200-line `BugReporter` ring buffer
/// is never flooded, while keeping `info` and above for the workspace (`SH2-311`, `SH2-404`).
pub(crate) const DEFAULT_LOG_DIRECTIVE: &str =
    "info,wgpu_hal::vulkan=error,naga::back::spv::writer=warn";

/// Builds a [`tracing_subscriber::EnvFilter`] from an optional `RUST_LOG` value, falling back to
/// [`DEFAULT_LOG_DIRECTIVE`] when unset, empty, or invalid (`SH2-311`).
///
/// Note: a valid `RUST_LOG` value fully overrides [`DEFAULT_LOG_DIRECTIVE`] (for example,
/// `RUST_LOG=debug` will re-enable `wgpu_hal::vulkan::conv` warnings unless
/// `RUST_LOG=debug,wgpu_hal::vulkan::conv=error` is specified). When `RUST_LOG` is syntactically
/// invalid, a one-line notice is printed to `stderr` before falling back.
pub(crate) fn build_env_filter(rust_log: Option<&str>) -> tracing_subscriber::EnvFilter {
    if let Some(raw) = rust_log.map(str::trim).filter(|s| !s.is_empty()) {
        match tracing_subscriber::EnvFilter::try_new(raw) {
            Ok(filter) => return filter,
            Err(err) => {
                eprintln!(
                    "[SH2] Invalid RUST_LOG={raw:?} ({err}); falling back to {DEFAULT_LOG_DIRECTIVE:?}."
                );
            }
        }
    }
    tracing_subscriber::EnvFilter::try_new(DEFAULT_LOG_DIRECTIVE)
        .expect("DEFAULT_LOG_DIRECTIVE must be a valid EnvFilter")
}

/// Returns the shared [`tracing_subscriber::EnvFilter`] respecting `RUST_LOG` when set,
/// otherwise defaulting to [`DEFAULT_LOG_DIRECTIVE`] (`SH2-311`).
pub(crate) fn default_env_filter() -> tracing_subscriber::EnvFilter {
    build_env_filter(std::env::var("RUST_LOG").ok().as_deref())
}

/// Initialize tracing subscriber and (under `dev-tools`) the crash panic hook.
pub(crate) fn init_tracing_and_panic_hook() {
    #[cfg(feature = "dev-tools")]
    {
        crate::bug_reporter_hud::init_tracing_with_ring_buffer();
        crate::bug_reporter_hud::install_crash_panic_hook();
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(default_env_filter())
            .try_init();
    }
    tracing::info!(
        "Starting Silent Hill 2 Open Port Interactive Playable Test with Skeletal Mesh Runtime..."
    );
}

/// Execute standalone CLI commands (`--verify-fmv-pack`, `--generate-save-pack`,
/// `--smoke-sweep`) and exit the process if one was requested.
pub(crate) fn handle_cli_early_exit_commands(cli_args: &CliArgs) {
    if cli_args.verify_fmv_pack {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let Some(dir) = resolver.resolve_4k_vsr_fmv_dir() else {
            eprintln!("4K VSR FMV pack directory not found. Set SH2_VSR_DIR or place files in mods/4k_vsr_fmvs/ or sh2e/movie_4k/.");
            std::process::exit(1);
        };
        match sh2_assets::verify_fmv_pack(&dir) {
            Ok(report) => {
                println!(
                    "SH2 4K VSR FMV Pack v{} ({}): {}/{} verified",
                    report.version,
                    dir.display(),
                    report.verified,
                    report.total
                );
                for (name, status) in &report.results {
                    println!("  {name:<28} {status:?}");
                }
                std::process::exit(if report.all_verified() { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Failed to verify FMV pack at {}: {err}", dir.display());
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if cli_args.qa_tour_list {
        print!("{}", sh2_debug::QaTourPlaylistKind::format_playlist_list());
        std::process::exit(0);
    }

    #[cfg(feature = "dev-tools")]
    if cli_args.generate_save_pack {
        let cfg_path = std::path::Path::new("config.json");
        let cfg = sh2_core::config::AppConfig::load_from_file(cfg_path);
        let save_dir = crate::save_paths::resolve_save_dir(cfg_path, &cfg);
        match sh2_debug::generate_checkpoint_save_pack(&save_dir) {
            Ok(count) => {
                println!(
                    "Generated {count} Silent Hill 2 playtest checkpoint saves in {}",
                    save_dir.display()
                );
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("Failed to generate checkpoint save pack: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(ref out_dir) = cli_args.smoke_sweep_out_dir {
        match crate::stage_sweep::run_all_58_stages_smoke_sweep(std::path::Path::new(out_dir)) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("58-stage smoke sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(ref out_dir) = cli_args.campaign_sweep_out_dir {
        let cfg = crate::stage_sweep::CampaignSweepConfig {
            out_dir: std::path::PathBuf::from(out_dir),
            enable_gpu_check: cli_args.campaign_sweep_gpu,
        };
        match crate::stage_sweep::run_campaign_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.total_failed() == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Campaign sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(ref out_dir) = cli_args.visual_sweep_out_dir {
        use crate::stage_sweep::{
            run_visual_sweep_all_rooms, CatalogFilter, VisualSweepConfig, VisualSweepMode,
        };
        let modes = match cli_args
            .visual_sweep_mode
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("vanilla") => vec![VisualSweepMode::VanillaPs2],
            Some("enhanced") => vec![VisualSweepMode::Enhanced],
            _ => vec![VisualSweepMode::VanillaPs2, VisualSweepMode::Enhanced],
        };
        let cfg = VisualSweepConfig {
            out_dir: std::path::PathBuf::from(out_dir),
            modes,
            filter: CatalogFilter {
                include_rooms: cli_args.visual_sweep_rooms.clone(),
                max_rooms: cli_args.visual_sweep_max_rooms,
            },
            sample_png_dir: std::env::var_os("SH2_290_PROOF_DIR").map(std::path::PathBuf::from),
            save_all_frames: cli_args.visual_sweep_save_all_frames,
            ..VisualSweepConfig::default()
        };
        match run_visual_sweep_all_rooms(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.flagged_audits == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Visual room sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(ref out_dir) = cli_args.ui_sweep_out_dir {
        use crate::stage_sweep::{run_ui_sweep, UiSweepConfig};
        let cfg = UiSweepConfig {
            out_dir: std::path::PathBuf::from(out_dir),
            ..UiSweepConfig::default()
        };
        match run_ui_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.all_passed() { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("UI sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(ref out_dir) = cli_args.enemy_sweep_out_dir {
        use crate::stage_sweep::{run_enemy_sweep, EnemySweepConfig};
        let cfg = EnemySweepConfig {
            out_dir: std::path::PathBuf::from(out_dir),
            ..EnemySweepConfig::default()
        };
        match run_enemy_sweep(&cfg) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.all_passed() { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Enemy motion sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    crate::stage_sweep::dispatch::handle_system_sweep_cli(&cli_args.system_sweeps);

    #[cfg(feature = "dev-tools")]
    if let Some(ref trace_path) = cli_args.diff_trace_path {
        use sh2_debug::retail_bridge::diff::{
            load_golden_trace_jsonl, run_headless_trace_diff, strict_vanilla_parity_config,
            TraceDiffTolerances,
        };
        let cfg = match cli_args.diff_trace_config_path {
            Some(ref cfg_path) => {
                let raw = match std::fs::read_to_string(cfg_path) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("Failed to read --diff-config `{cfg_path}`: {err}");
                        std::process::exit(1);
                    }
                };
                match serde_json::from_str::<sh2_core::config::AppConfig>(&raw) {
                    Ok(c) => c,
                    Err(err) => {
                        eprintln!("Invalid JSON in --diff-config `{cfg_path}`: {err}");
                        std::process::exit(1);
                    }
                }
            }
            None => strict_vanilla_parity_config(),
        };
        let parse_non_neg_tol = |flag: &str, raw: &str| -> f32 {
            match raw.parse::<f32>() {
                Ok(v) if v.is_finite() && v >= 0.0 => v,
                _ => {
                    eprintln!("Invalid {flag} value `{raw}` (expected finite non-negative float)");
                    std::process::exit(1);
                }
            }
        };
        let mut tol = TraceDiffTolerances::simulation_core_headless();
        if let Some(ref raw) = cli_args.diff_trace_pos_tol_mm {
            tol.pos_mm = parse_non_neg_tol("--diff-pos-tol", raw);
        }
        if let Some(ref raw) = cli_args.diff_trace_yaw_tol_deg {
            tol.yaw_deg = parse_non_neg_tol("--diff-yaw-tol", raw);
        }
        if let Some(ref raw) = cli_args.diff_trace_cam_tol_mm {
            let v = parse_non_neg_tol("--diff-cam-tol", raw);
            tol.camera_eye_mm = v;
            tol.camera_target_mm = v;
        }
        let trace = match load_golden_trace_jsonl(std::path::Path::new(trace_path)) {
            Ok(t) => t,
            Err(err) => {
                eprintln!("Golden trace diff failed to load `{trace_path}`: {err}");
                std::process::exit(1);
            }
        };
        match run_headless_trace_diff(&trace, trace_path.as_str(), &cfg, &tol) {
            Ok(report) => {
                print!("{report}");
                if let Some(ref json_out) = cli_args.diff_trace_json_out {
                    let json = match serde_json::to_string_pretty(&report) {
                        Ok(j) => j,
                        Err(err) => {
                            eprintln!("Failed to serialize diff report JSON: {err}");
                            std::process::exit(1);
                        }
                    };
                    if let Err(err) = std::fs::write(json_out, json) {
                        eprintln!("Failed to write diff JSON to `{json_out}`: {err}");
                        std::process::exit(1);
                    }
                }
                std::process::exit(if report.passed { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Golden trace diff failed: {err}");
                std::process::exit(1);
            }
        }
    }
}

/// Registers Android internal & external app-private storage paths and resolves the retail
/// Silent Hill 2 `data/` root (`SH2-7`).
///
/// Must be called from `android_main` before spawning worker threads or constructing
/// [`sh2_assets::AssetPathResolver`].
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn configure_android_storage_paths(
    internal_dir: Option<std::path::PathBuf>,
    external_dir: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    if let Some(ref dir) = internal_dir {
        crate::save_paths::set_android_files_dir(dir.clone());
    }
    if let Some(ref dir) = external_dir {
        crate::save_paths::set_android_external_data_dir(dir.clone());
    }
    let env_data_dir = std::env::var("SH2_DATA_DIR").ok();
    let resolved = crate::save_paths::resolve_android_asset_root(
        external_dir.as_deref(),
        internal_dir.as_deref(),
        env_data_dir.as_deref(),
    );
    if let Some(ref asset_root) = resolved {
        if env_data_dir.is_none() {
            std::env::set_var("SH2_DATA_DIR", asset_root);
        }
        tracing::info!(
            "[Android] Resolved retail SH2 asset root at {}",
            asset_root.display()
        );
    } else {
        let expected = external_dir
            .as_deref()
            .or(internal_dir.as_deref())
            .map(|p| p.join("data"));
        tracing::warn!(
            "[Android] Retail Silent Hill 2 `data/` directory not found. Push retail assets via `adb push` to {:?}",
            expected
        );
    }
    resolved
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing::{Event, Level, Subscriber};
    use tracing_subscriber::layer::{Context, SubscriberExt};
    use tracing_subscriber::Layer;

    use super::build_env_filter;

    struct CaptureLayer {
        events: Arc<Mutex<Vec<(Level, String)>>>,
    }

    impl<S: Subscriber> Layer<S> for CaptureLayer {
        fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
            let meta = event.metadata();
            self.events
                .lock()
                .unwrap()
                .push((*meta.level(), meta.target().to_string()));
        }
    }

    fn capture_with_filter(rust_log: Option<&str>, emit: impl FnOnce()) -> Vec<(Level, String)> {
        let events = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::registry()
            .with(build_env_filter(rust_log))
            .with(CaptureLayer {
                events: Arc::clone(&events),
            });
        tracing::subscriber::with_default(subscriber, emit);
        let guard = events.lock().unwrap();
        guard.clone()
    }

    #[test]
    fn test_sh2_311_default_env_filter_suppresses_wgpu_conv_warn_but_allows_app_logs() {
        let recorded = capture_with_filter(None, || {
            tracing::warn!(
                target: "wgpu_hal::vulkan::conv",
                "Unrecognized present mode 1000361000"
            );
            tracing::warn!(target: "wgpu_hal::vulkan", "Suboptimal present of frame 0");
            tracing::info!(target: "naga::back::spv::writer", "Skip function Some(\"foo\")");
            tracing::info!(target: "wgpu_hal::vulkan::conv", "info suppressed");
            tracing::error!(target: "wgpu_hal::vulkan::conv", "real vulkan error");
            tracing::info!(target: "sh2_app", "app info allowed");
            tracing::warn!(target: "sh2_core", "core warn allowed");
            tracing::debug!(target: "sh2_app", "app debug suppressed");
        });

        assert_eq!(
            recorded,
            vec![
                (Level::ERROR, "wgpu_hal::vulkan::conv".to_string()),
                (Level::INFO, "sh2_app".to_string()),
                (Level::WARN, "sh2_core".to_string()),
            ]
        );
    }

    #[test]
    fn test_sh2_311_env_filter_respects_rust_log_override_and_handles_empty() {
        let overridden = capture_with_filter(Some("warn,wgpu_hal::vulkan::conv=warn"), || {
            tracing::warn!(
                target: "wgpu_hal::vulkan::conv",
                "explicitly enabled by RUST_LOG"
            );
            tracing::info!(target: "sh2_app", "info suppressed by RUST_LOG=warn");
            tracing::warn!(target: "sh2_core", "warn allowed");
        });
        assert_eq!(
            overridden,
            vec![
                (Level::WARN, "wgpu_hal::vulkan::conv".to_string()),
                (Level::WARN, "sh2_core".to_string()),
            ]
        );

        // Blank RUST_LOG falls back cleanly to the default filter.
        let fallback = capture_with_filter(Some("   "), || {
            tracing::warn!(target: "wgpu_hal::vulkan::conv", "suppressed");
            tracing::info!(target: "sh2_app", "allowed");
        });
        assert_eq!(fallback, vec![(Level::INFO, "sh2_app".to_string())]);
    }

    #[test]
    fn test_sh2_311_env_filter_falls_back_on_malformed_rust_log() {
        for invalid in ["[unclosed", "sh2_app=not_a_level"] {
            let recorded = capture_with_filter(Some(invalid), || {
                tracing::warn!(
                    target: "wgpu_hal::vulkan::conv",
                    "Unrecognized present mode 1000361000"
                );
                tracing::info!(target: "sh2_app", "app info allowed after fallback");
                tracing::debug!(target: "sh2_app", "app debug suppressed after fallback");
            });
            assert_eq!(
                recorded,
                vec![(Level::INFO, "sh2_app".to_string())],
                "malformed RUST_LOG={invalid:?} should fall back to DEFAULT_LOG_DIRECTIVE"
            );
        }
    }
}
