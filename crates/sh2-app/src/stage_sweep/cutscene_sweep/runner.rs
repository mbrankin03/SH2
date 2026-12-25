//! Frame-by-frame 60 Hz `DramaDemoPlayer` playback runner for `--cutscene-sweep`.

use std::collections::HashSet;

use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::AssetPathResolver;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_len, DramaDemoPlayInfo, DramaDemoPlayer,
    DramaDemoStep,
};

use super::report::CutscenePlaybackAuditEntry;
use crate::stage_sweep::harness::HeadlessRoomHarness;
use crate::stage_sweep::metrics::SweepThresholds;
use crate::stage_sweep::report::VisualSweepMode;
use crate::stage_sweep::{enumerate_retail_sweep_catalog, CatalogFilter};

/// Fixed 60 Hz simulation timestep matching `sh2-core`.
const FIXED_DT_60HZ: f32 = 1.0 / 60.0;
/// Extra safety ticks beyond `2 * dds_total_frames` (30 fps -> 60 Hz) to detect infinite stalls.
const EXTRA_TICK_MARGIN: usize = 600;

/// Audits every cataloged DramaDemo cutscene by stepping `DramaDemoPlayer` from frame 0 to completion.
pub fn audit_all_cutscenes_playback(
    resolver: &AssetPathResolver,
    enable_gpu_check: bool,
) -> Result<Vec<CutscenePlaybackAuditEntry>, String> {
    let mut gpu_harness = if enable_gpu_check {
        let h = HeadlessRoomHarness::new(resolver.clone()).ok_or_else(|| {
            "No headless wgpu GPU adapter available for --cutscene-sweep-gpu".to_string()
        })?;
        Some(h)
    } else {
        None
    };
    let gpu_targets = if gpu_harness.is_some() {
        enumerate_retail_sweep_catalog(resolver, &CatalogFilter::default())
    } else {
        Vec::new()
    };

    let total = drama_demo_catalog_len();
    let mut entries = Vec::with_capacity(total);
    for idx in 0..total {
        let Some(info) = drama_demo_catalog_get(idx) else {
            continue;
        };
        let entry = audit_single_cutscene(resolver, *info, gpu_harness.as_mut(), &gpu_targets);
        entries.push(entry);
    }
    Ok(entries)
}

fn audit_single_cutscene(
    resolver: &AssetPathResolver,
    info: DramaDemoPlayInfo,
    gpu_harness: Option<&mut HeadlessRoomHarness>,
    gpu_targets: &[crate::stage_sweep::SweepRoomTarget],
) -> CutscenePlaybackAuditEntry {
    let mut notes = Vec::new();
    let dds_rel = info.dds_path.strip_prefix("data/").unwrap_or(info.dds_path);
    let dds_full = resolver.data_dir.join(dds_rel);
    let raw = match std::fs::read(&dds_full) {
        Ok(b) => b,
        Err(err) => {
            notes.push(format!("missing .dds {}: {err}", info.dds_path));
            return CutscenePlaybackAuditEntry::failed_load(&info, notes);
        }
    };
    let script = match parse_demo_dds(&raw) {
        Ok(s) => s,
        Err(err) => {
            notes.push(format!("parse_demo_dds failed: {err}"));
            return CutscenePlaybackAuditEntry::failed_load(&info, notes);
        }
    };

    let dds_total_frames = script.header.total_frames;
    let actor_count = script.header.character_names.len();
    let max_sub_end = info
        .subtitle_windows
        .iter()
        .map(|w| w.end_frame as u32)
        .max()
        .unwrap_or(0);
    let effective_frames = dds_total_frames.max(max_sub_end);
    let max_ticks = (effective_frames as usize).saturating_mul(2) + EXTRA_TICK_MARGIN;

    let mut player = DramaDemoPlayer::new(info, script, false);
    let mut ticks = 0usize;
    let mut camera_cuts = 0usize;
    let mut camera_ok = true;
    let mut actors_ok = true;
    let mut fade_ok = true;
    let mut fade_min = f32::INFINITY;
    let mut fade_max = f32::NEG_INFINITY;
    let mut seen_subtitles: HashSet<u16> = HashSet::new();
    let mut voice_started_ever = false;
    let mut voice_stop_seen = false;

    while ticks < max_ticks {
        if player.camera.is_hard_cut {
            camera_cuts += 1;
        }
        let cam = &player.camera;
        if !(cam.eye.is_finite()
            && cam.interest.is_finite()
            && cam.roll_radians.is_finite()
            && cam.fov_y_radians.is_finite()
            && cam.fov_y_radians > 0.0)
        {
            if camera_ok {
                notes.push(format!(
                    "non-finite or invalid camera at frame {:.2}: fov={}",
                    player.scene_frame, cam.fov_y_radians
                ));
            }
            camera_ok = false;
        }

        for actor in &player.actors {
            let anm_f = actor.global_anm_frame(player.scene_frame);
            let cls_f = actor.global_cls_frame(player.scene_frame);
            if !(actor.position.is_finite()
                && actor.yaw_radians.is_finite()
                && anm_f.is_finite()
                && cls_f.is_finite())
            {
                if actors_ok {
                    notes.push(format!(
                        "non-finite actor '{}' transform/frame at scene_frame {:.2}",
                        actor.actor_name, player.scene_frame
                    ));
                }
                actors_ok = false;
            }
        }

        if !player.fade_alpha.is_finite() || !(0.0..=1.0).contains(&player.fade_alpha) {
            if fade_ok {
                notes.push(format!(
                    "fade_alpha out of [0,1] at scene_frame {:.2}: {}",
                    player.scene_frame, player.fade_alpha
                ));
            }
            fade_ok = false;
        } else {
            fade_min = fade_min.min(player.fade_alpha);
            fade_max = fade_max.max(player.fade_alpha);
        }

        if let Some(msg_id) = player.active_subtitle_msg_id {
            seen_subtitles.insert(msg_id);
        }
        if player.voice_started {
            voice_started_ever = true;
        }
        if player.pending_voice_stop {
            voice_stop_seen = true;
        }

        if player.step == DramaDemoStep::Finished {
            break;
        }

        player.tick(FIXED_DT_60HZ, true);
        ticks += 1;
    }

    let finished_cleanly = player.step == DramaDemoStep::Finished;
    if !finished_cleanly {
        notes.push(format!(
            "did not reach Finished within {max_ticks} ticks (stuck at frame {:.2}/{dds_total_frames})",
            player.scene_frame
        ));
    }

    let voice_lifecycle_ok = if info.stream_no > 0 {
        let preload_ok = player.voice_preload_requested;
        if !preload_ok {
            notes.push(format!(
                "stream_no {} never requested voice preload",
                info.stream_no
            ));
        }
        if voice_started_ever && !voice_stop_seen {
            notes.push(format!(
                "stream_no {} started voice without pending_voice_stop on finish",
                info.stream_no
            ));
        }
        preload_ok && (!voice_started_ever || voice_stop_seen)
    } else {
        true
    };

    let gpu_non_void_ok = if let Some(harness) = gpu_harness {
        let target = gpu_targets.iter().find(|t| {
            t.map_rel_path.eq_ignore_ascii_case(info.stage_map_path)
                || t.map_rel_path
                    .to_ascii_lowercase()
                    .ends_with(&info.stage_map_path.to_ascii_lowercase())
        });
        if let Some(t) = target {
            let (audits, _) = harness.sweep_targets(
                std::slice::from_ref(t),
                &[VisualSweepMode::VanillaPs2],
                2,
                &SweepThresholds::default(),
                None,
                None,
                false,
            );
            let ok = audits
                .first()
                .is_some_and(|a| a.luminance.clear_void_ratio < 0.99);
            if !ok {
                notes.push(format!(
                    "GPU frame check for {} produced >99% void pixels",
                    t.target_id
                ));
            }
            Some(ok)
        } else {
            notes.push(format!(
                "no retail sweep target matched stage_map_path '{}'",
                info.stage_map_path
            ));
            Some(false)
        }
    } else {
        None
    };

    let passed = finished_cleanly
        && camera_ok
        && actors_ok
        && fade_ok
        && voice_lifecycle_ok
        && gpu_non_void_ok.unwrap_or(true);

    CutscenePlaybackAuditEntry {
        demo_no: info.demo_no,
        id: info.id.to_string(),
        title: info.title.to_string(),
        dds_path: info.dds_path.to_string(),
        dds_total_frames,
        actor_count,
        ticks_simulated: ticks,
        camera_cut_count: camera_cuts,
        subtitle_window_count: seen_subtitles.len(),
        fade_min: if fade_min.is_finite() { fade_min } else { 0.0 },
        fade_max: if fade_max.is_finite() { fade_max } else { 0.0 },
        finished_cleanly,
        camera_ok,
        actors_ok,
        fade_ok,
        voice_lifecycle_ok,
        gpu_non_void_ok,
        passed,
        notes,
    }
}
