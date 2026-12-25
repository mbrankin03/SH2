//! Headless offline PCM audio mix, streaming, DSP, occlusion & HRTF sweep (`--audio-sweep`).
//!
//! Decodes real retail `.adx`/`.aix` BGM tracks and `sddata.bin` SFX entries headlessly
//! (no audio hardware required), runs offline 48 kHz PCM buffers through `OcclusionFilterState`
//! and `BinauralHrtfProcessor`, exercises `BgmManager` situation/ducking transitions, and checks
//! for NaN/Inf samples, clipping, silence dropouts, and loop-boundary step discontinuities.

pub mod dsp_checks;
pub mod report;
pub mod stream_checks;

use std::path::PathBuf;
use std::time::Instant;

use sh2_assets::AssetPathResolver;

pub use report::{write_audio_sweep_reports, AudioAuditEntry, AudioSweepSummary};

/// Configuration for [`run_audio_sweep`].
#[derive(Debug, Clone)]
pub struct AudioSweepConfig {
    /// Output directory for `report.json` and `index.html`.
    pub out_dir: PathBuf,
}

impl Default for AudioSweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/audio_sweep"),
        }
    }
}

/// Runs the headless offline audio PCM & streaming sweep and writes `report.json` + `index.html`.
pub fn run_audio_sweep(config: &AudioSweepConfig) -> Result<AudioSweepSummary, String> {
    let t0 = Instant::now();
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return Err(format!(
            "Retail Silent Hill 2 data/ directory not found at {}",
            resolver.data_dir.display()
        ));
    }

    let mut entries = Vec::new();
    entries.extend(stream_checks::audit_bgm_streams_and_pages(&resolver));
    entries.extend(dsp_checks::audit_sfx_and_dsp_pipelines(&resolver));

    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);
    let total_frames_rendered: usize = entries.iter().map(|e| e.frames_rendered).sum();

    let summary = AudioSweepSummary {
        total_checks: entries.len(),
        passed_count,
        failed_count,
        total_frames_rendered,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        entries,
    };

    write_audio_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}
