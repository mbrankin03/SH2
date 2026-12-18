//! Headless UI, Cutaway & Menu SFX visual contact-sheet sweep (`--ui-sweep`, `SH2-382`).
//!
//! Renders retail Memo cutaways, Paper Maps, Interactive Puzzle overlays, Inventory, and
//! Save/Load screens at both `4:3` (`640×480`) and `16:9` (`640×360`), runs automated framing
//! border checks (detecting blank frames and 4-sided black borders like `SH2-372`) plus menu SFX
//! dispatch/resolution checks, and writes `report.json` + `index.html`.

pub mod checks;
mod cutaways;
pub mod render;
pub mod report;

use std::path::PathBuf;
use std::time::Instant;

use sh2_assets::AssetPathResolver;

pub use checks::{
    analyze_frame_borders, evaluate_ui_framing, run_menu_sfx_dispatch_checks, FramingBorderMetrics,
    SfxDispatchCheckEntry, UiAnomalyFlag,
};
pub use report::{write_ui_sweep_reports, UiScreenAuditEntry, UiSweepSummary, UiVariantAuditEntry};

/// Default resolutions audited by `--ui-sweep`: native `4:3` (`640×480`) and `16:9` (`640×360`).
pub const DEFAULT_UI_SWEEP_RESOLUTIONS: [(u32, u32); 2] = [(640, 480), (640, 360)];

/// Configuration for [`run_ui_sweep`].
#[derive(Debug, Clone)]
pub struct UiSweepConfig {
    /// Output directory for `report.json`, `index.html`, and `pngs/`.
    pub out_dir: PathBuf,
    /// Viewport resolutions rendered per screen (default: `[(640, 480), (640, 360)]`).
    pub resolutions: Vec<(u32, u32)>,
}

impl Default for UiSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/ui_sweep"),
            resolutions: DEFAULT_UI_SWEEP_RESOLUTIONS.to_vec(),
        }
    }
}

/// Executes the headless UI, Cutaway & Menu SFX sweep and writes `report.json` + `index.html`.
pub fn run_ui_sweep(config: &UiSweepConfig) -> Result<UiSweepSummary, String> {
    let t0 = Instant::now();
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return Err(format!(
            "Retail Silent Hill 2 data/ directory not found at {}",
            resolver.data_dir.display()
        ));
    }

    let font = render::load_sweep_font(&resolver);
    let screens =
        render::render_all_ui_screens(&resolver, &font, &config.resolutions, &config.out_dir);
    let sfx_checks = run_menu_sfx_dispatch_checks(&resolver);

    let total_variants: usize = screens.iter().map(|s| s.variants.len()).sum();
    let passed_variants: usize = screens
        .iter()
        .flat_map(|s| s.variants.iter())
        .filter(|v| v.passed)
        .count();
    let flagged_variants = total_variants.saturating_sub(passed_variants);

    let total_sfx_checks = sfx_checks.len();
    let passed_sfx_checks = sfx_checks.iter().filter(|c| c.passed).count();
    let failed_sfx_checks = total_sfx_checks.saturating_sub(passed_sfx_checks);

    let summary = UiSweepSummary {
        total_screens: screens.len(),
        total_variants,
        passed_variants,
        flagged_variants,
        total_sfx_checks,
        passed_sfx_checks,
        failed_sfx_checks,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        screens,
        sfx_checks,
    };

    write_ui_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
