//! Tracing initialization, crash panic hook setup, and early-exit CLI commands.

use crate::cli::CliArgs;

/// Initialize tracing subscriber and (under `dev-tools`) the crash panic hook.
pub(crate) fn init_tracing_and_panic_hook() {
    #[cfg(feature = "dev-tools")]
    {
        crate::bug_reporter_hud::init_tracing_with_ring_buffer();
        crate::bug_reporter_hud::install_crash_panic_hook();
    }
    #[cfg(not(feature = "dev-tools"))]
    tracing_subscriber::fmt::init();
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
