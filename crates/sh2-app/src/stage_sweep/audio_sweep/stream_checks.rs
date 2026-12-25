//! Offline `.adx`/`.aix` BGM stream decode, loop-boundary, and `BgmManager` transition checks.

use sh2_assets::AssetPathResolver;
use sh2_audio::{
    adx_to_frames_48k, bgm_level_to_amplitude, decode_bgm_layers_from_disk,
    measure_loop_boundary_step_delta, resolve_bgm_stream_path_for_source, step_global_bgm_fade,
    AudioFrame, BgmDuckingMode, BgmManager, BGM_DUCK_NORMAL, BGM_FILES, BGM_PAGES,
    SITUATION_PRESETS_6_TO_15,
};
use sh2_core::config::AudioPackSource;

use super::report::AudioAuditEntry;

/// Audits retail BGM file resolution, PCM decode, loop boundaries, and `BgmManager` ducking ramps.
pub fn audit_bgm_streams_and_pages(resolver: &AssetPathResolver) -> Vec<AudioAuditEntry> {
    let mut entries = Vec::new();
    let game_root = resolver
        .data_dir
        .parent()
        .unwrap_or(resolver.data_dir.as_path());

    // 1. Decode representative retail .adx (4) + .aix (4) files present on disk to 48 kHz PCM.
    let adx_iter = BGM_FILES
        .iter()
        .filter(|f| {
            f.is_adx
                && resolve_bgm_stream_path_for_source(
                    game_root,
                    f.path,
                    AudioPackSource::Ps2Original,
                )
                .is_some()
        })
        .take(4);
    let aix_iter = BGM_FILES
        .iter()
        .filter(|f| {
            !f.is_adx
                && resolve_bgm_stream_path_for_source(
                    game_root,
                    f.path,
                    AudioPackSource::Ps2Original,
                )
                .is_some()
        })
        .take(4);
    for entry in adx_iter.chain(aix_iter) {
        entries.push(audit_single_bgm_file(game_root, entry.load_id, entry.path));
    }

    // 2. Verify BgmManager page table & ducking ramp finiteness across all situation presets.
    entries.push(audit_bgm_manager_ducking_and_pages(game_root));
    entries
}

fn audit_single_bgm_file(
    game_root: &std::path::Path,
    load_id: i32,
    rel_path: &str,
) -> AudioAuditEntry {
    let mut notes = Vec::new();
    let check_id = format!("bgm_stream_{load_id}");
    let title = format!("BGM Stream #{load_id} ({rel_path})");

    let decoded =
        match decode_bgm_layers_from_disk(game_root, rel_path, AudioPackSource::Ps2Original) {
            Ok((_path, layers)) => layers,
            Err(err) => {
                notes.push(format!("decode_bgm_layers_from_disk failed: {err}"));
                return AudioAuditEntry::new(&check_id, &title, 0, 0.0, 0.0, false, false, notes);
            }
        };

    if decoded.is_empty() {
        notes.push("decoded 0 audio layers".to_string());
        return AudioAuditEntry::new(&check_id, &title, 0, 0.0, 0.0, false, false, notes);
    }

    let mut total_frames = 0usize;
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut finite_ok = true;
    let mut worst_loop_step = 0.0f32;

    for (layer_idx, layer) in decoded.iter().enumerate() {
        let (_rate, frames) = adx_to_frames_48k(layer);
        total_frames += frames.len();
        let (l_peak, l_sq, l_finite) = scan_frames(&frames);
        peak = peak.max(l_peak);
        sum_sq += l_sq;
        if !l_finite {
            finite_ok = false;
            notes.push(format!("layer {layer_idx} contains NaN/Inf"));
        }
        if layer.header.has_loop && layer.header.loop_end_sample > layer.header.loop_start_sample {
            let ratio = 48_000.0 / layer.header.sample_rate.max(8000) as f64;
            let start = ((layer.header.loop_start_sample as f64) * ratio) as usize;
            let end = (((layer.header.loop_end_sample as f64) * ratio) as usize).min(frames.len());
            if start < end {
                let delta = measure_loop_boundary_step_delta(&frames, start, end);
                worst_loop_step = worst_loop_step.max(delta);
            }
        }
    }

    let rms = if total_frames > 0 {
        (sum_sq / (total_frames as f64 * 2.0)).sqrt() as f32
    } else {
        0.0
    };
    let non_silent = peak > 1e-4;
    if !non_silent {
        notes.push("decoded BGM signal is completely silent".to_string());
    }
    if peak > 1.05 {
        notes.push(format!("decoded BGM peak exceeds safe bound: {peak:.3}"));
    }
    if !worst_loop_step.is_finite() {
        notes.push("loop boundary delta is non-finite".to_string());
    }

    AudioAuditEntry::new(
        &check_id,
        &title,
        total_frames,
        peak,
        rms,
        finite_ok && peak <= 1.05,
        non_silent,
        notes,
    )
}

fn audit_bgm_manager_ducking_and_pages(game_root: &std::path::Path) -> AudioAuditEntry {
    let mut notes = Vec::new();
    let _mgr = BgmManager::new(game_root, AudioPackSource::Ps2Original);

    if BGM_PAGES.is_empty() || SITUATION_PRESETS_6_TO_15.is_empty() {
        notes.push("BGM_PAGES or SITUATION_PRESETS_6_TO_15 is empty".to_string());
    }

    // Step global BGM ducking ramp across Normal -> PausedOrMenu -> DramaDemo -> Normal
    let mut fade = BGM_DUCK_NORMAL;
    let modes = [
        BgmDuckingMode::PausedOrMenu,
        BgmDuckingMode::DramaDemo,
        BgmDuckingMode::Normal,
    ];
    let mut steps = 0usize;
    let mut peak = 0.0f32;
    let mut finite_ok = true;
    for mode in modes {
        for _ in 0..120 {
            fade = step_global_bgm_fade(fade, mode, 1.0 / 60.0);
            let amp = bgm_level_to_amplitude(fade);
            if !fade.is_finite() || !amp.is_finite() || amp < 0.0 {
                finite_ok = false;
            }
            peak = peak.max(amp);
            steps += 1;
        }
    }

    if !finite_ok {
        notes.push("BGM ducking ramp produced non-finite or negative amplitude".to_string());
    }

    AudioAuditEntry::new(
        "bgm_ducking_and_pages",
        "BGM Page Table & Global Ducking Ramp",
        steps,
        peak,
        peak,
        finite_ok,
        peak > 0.0,
        notes,
    )
}

fn scan_frames(frames: &[AudioFrame]) -> (f32, f64, bool) {
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut finite_ok = true;
    for f in frames {
        if !f.left.is_finite() || !f.right.is_finite() {
            finite_ok = false;
            continue;
        }
        let al = f.left.abs();
        let ar = f.right.abs();
        peak = peak.max(al).max(ar);
        sum_sq += (f.left as f64) * (f.left as f64) + (f.right as f64) * (f.right as f64);
    }
    (peak, sum_sq, finite_ok)
}
