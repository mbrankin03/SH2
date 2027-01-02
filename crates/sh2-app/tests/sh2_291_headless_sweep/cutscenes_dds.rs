//! Headless sweep of all 104 cataloged `.dds` cutscenes across all 5 catalogs plus parse-only
//! verification of all remaining uncataloged `.dds` files under `data/demo/` and `data/demo2/`
//! (`SH2-291`).
//!
//! Binary parity references (`docs/decomp/`):
//! - `SLUS_202.28` `DramaDemoMain` (`0x001b0f00`, `Event/demoview.c:93-116`) &
//!   `sh2pc.exe` `FUN_004a2110` (`0x004a2110`, `sh2pc_004a0000.c:1413-1441`):
//!   `_demo_status |= 0x80` stream preload, `_demo_status |= 0x100` voice-buffer ready gate
//!   (`shSdStat() & 0xf0 == 0x40` on PS2, `0x10` on PC), `shSetDFZero()` stall while buffering,
//!   and `shResetDF()` on release.
//! - `SLUS_202.28` `DdsPlay` (`0x001b1980`, `Event/demoview.c:580-582`) &
//!   `SubtitlesManager` (`0x001b3500`, `Event/demoview.c:1114-1154`):
//!   normal demos finish at `_demo_frame >= _total_demo_frame`, while `demo_no == 2` (`tenbou`)
//!   holds for Mary's extended letter narration (`voice.afs[118]`) up to frame `3954`.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::Mat4;
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::cls::parse_cls;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::formats::sound::parse_afs_index;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_len, DemoDeltaFrameHook, DemoVoiceBufferState,
    DramaDemoPlayInfo, DramaDemoPlayer, DramaDemoStep,
};
use sh2_core::{CutsceneBorderMode, CutsceneWidescreenMode};

use crate::require_retail_root;

/// Maximum extended narration frame for `demo_no == 2` (`tenbou`, `SUBTITLES_TENBOU`,
/// `SubtitlesManager` `SLUS_202.28` `0x001b3500`).
const TENBOU_NARRATION_END_FRAME: usize = 3954;

/// Native `.dds` cutscene tick rate (30 FPS, `DramaDemoMain` / `DdsPlay`).
const STEP_DT_30FPS: f32 = 1.0 / 30.0;

fn mat4_all_finite(m: &Mat4) -> bool {
    m.to_cols_array().iter().all(|v| v.is_finite())
}

fn skin_matrices_all_finite(mats: &[[[f32; 4]; 4]]) -> bool {
    mats.iter()
        .all(|m| m.iter().all(|row| row.iter().all(|v| v.is_finite())))
}

fn assert_camera_finite(player: &DramaDemoPlayer, label: &str, tick: usize) {
    let cam = &player.camera;
    assert!(
        cam.eye.is_finite()
            && cam.interest.is_finite()
            && cam.roll_radians.is_finite()
            && cam.fov_y_radians.is_finite()
            && cam.fov_y_radians > 0.0
            && cam.fov_y_radians < std::f32::consts::PI,
        "{label} tick {tick}: non-finite or invalid camera state (eye={:?}, interest={:?}, fov={})",
        cam.eye,
        cam.interest,
        cam.fov_y_radians
    );
    let view = cam.view_matrix();
    assert!(
        mat4_all_finite(&view),
        "{label} tick {tick}: non-finite view_matrix()"
    );
}

/// Steps `player` to `DramaDemoStep::Finished` under either immediate `Ready` or a transient
/// `Buffering -> Ready` stall sequence (`DramaDemoMain` `0x001b0f00` `0x80`/`0x100` flags).
fn step_player_to_completion(
    player: &mut DramaDemoPlayer,
    info: &DramaDemoPlayInfo,
    simulate_transient_stall: bool,
    label: &str,
) -> usize {
    let base_frames = usize::from(player.total_frames()).max(1);
    let expected_cap = if info.demo_no == 2 {
        base_frames.max(TENBOU_NARRATION_END_FRAME) + 128
    } else {
        base_frames + 128
    };

    let mut stall_ticks_remaining = if simulate_transient_stall && info.stream_no > 0 {
        3usize
    } else {
        0usize
    };
    let mut saw_freeze = false;
    let mut ticks = 0usize;

    while player.step != DramaDemoStep::Finished && ticks < expected_cap {
        let buf_state =
            if stall_ticks_remaining > 0 && player.scene_frame >= info.stream_start.max(0) as f32 {
                DemoVoiceBufferState::Buffering
            } else {
                DemoVoiceBufferState::Ready
            };
        let hook = player.tick_with_voice_buffer_sync(STEP_DT_30FPS, true, None, buf_state);
        if hook == DemoDeltaFrameHook::FreezeDeltaFrame {
            saw_freeze = true;
            stall_ticks_remaining = stall_ticks_remaining.saturating_sub(1);
        }
        assert_camera_finite(player, label, ticks);
        ticks += 1;
    }

    assert_eq!(
        player.step,
        DramaDemoStep::Finished,
        "{label}: failed to reach Finished within {expected_cap} ticks (scene_frame={}, msg_frame={}, total={})",
        player.scene_frame,
        player.msg_frame,
        player.total_frames()
    );
    if simulate_transient_stall
        && info.stream_no > 0
        && (info.stream_start.max(0) as usize) < base_frames
    {
        assert!(
            saw_freeze,
            "{label}: expected transient FreezeDeltaFrame stall when buffering at stream_start={}",
            info.stream_start
        );
    }
    ticks
}

fn resolve_actor_mdl_path(root: &Path, dds_path: &str, mdl_path: &str) -> Option<PathBuf> {
    if dds_path.starts_with("data/demo2/") {
        if let Some(rest) = mdl_path.strip_prefix("data/chr/") {
            let chr2 = root.join(format!("data/chr2/{rest}"));
            if chr2.is_file() {
                return Some(chr2);
            }
        }
    }
    let primary = root.join(mdl_path);
    if primary.is_file() {
        return Some(primary);
    }
    None
}

fn collect_dds_files_recursive(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_dds_files_recursive(&path, root, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("dds"))
            .unwrap_or(false)
        {
            if let Ok(rel) = path.strip_prefix(root) {
                out.insert(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

#[test]
fn sweep_all_cataloged_dds_cutscenes_playback_camera_voice_and_actors() {
    let Some(root) = require_retail_root() else {
        return;
    };
    let t0 = Instant::now();

    let total_cataloged = drama_demo_catalog_len();
    assert_eq!(
        total_cataloged, 108,
        "Expected 108 cataloged .dds cutscenes across all 5 catalogs (SH2-541: -1 dup fukatsu_d, +2 edi_korosu_c/e)"
    );

    // Load voice.afs index once to verify every voice_afs_index() bound.
    let voice_afs_path = [
        "sh2e/sound/adx/voice/voice.afs",
        "data/sound/adx/voice/voice.afs",
    ]
    .iter()
    .map(|rel| root.join(rel))
    .find(|p| p.is_file())
    .expect("retail voice.afs must exist");
    let voice_afs_header = std::fs::read(&voice_afs_path).expect("read voice.afs");
    let afs_index = parse_afs_index(&voice_afs_header).expect("parse voice.afs index");

    // Cache parsed .mdl files across cutscenes to keep CPU bone sweep fast.
    type CachedMdl = (ModelFile, Vec<[[f32; 4]; 4]>, Vec<[[f32; 4]; 4]>);
    let mut mdl_cache: HashMap<PathBuf, CachedMdl> = HashMap::new();
    let mut pose_scratch: Vec<[[f32; 4]; 4]> = Vec::new();
    let mut skin_scratch: Vec<[[f32; 4]; 4]> = Vec::new();

    let mut total_actors_verified = 0usize;
    let mut total_cls_verified = 0usize;
    let mut total_voice_streams_verified = 0usize;

    for idx in 0..total_cataloged {
        let info = *drama_demo_catalog_get(idx).expect("catalog index in bounds");
        let label = format!("#{} '{}' ({})", info.demo_no, info.id, info.dds_path);

        // 1. Voice AFS bounds check.
        if let Some(afs_idx) = info.voice_afs_index() {
            assert!(
                afs_idx < afs_index.entries.len(),
                "{label}: voice.afs index {afs_idx} out of bounds (len={})",
                afs_index.entries.len()
            );
            total_voice_streams_verified += 1;
        }

        // 2. Parse retail .dds script.
        let dds_full = root.join(info.dds_path);
        let dds_bytes = std::fs::read(&dds_full)
            .unwrap_or_else(|e| panic!("{label}: failed to read {}: {e}", dds_full.display()));
        let script = parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("{label}: parse_demo_dds failed: {e}"));

        // 3a. Pillarbox4x3 + immediate Ready.
        let mut player_4x3 = DramaDemoPlayer::new_with_framing(
            info,
            script.clone(),
            4.0 / 3.0,
            CutsceneWidescreenMode::Pillarbox4x3,
            CutsceneBorderMode::default(),
        );
        step_player_to_completion(&mut player_4x3, &info, false, &format!("{label} [4:3]"));

        // 3b. Sh2eeZoom16x9 + transient Buffering -> Ready stall.
        let mut player_16x9 = DramaDemoPlayer::new_with_framing(
            info,
            script,
            16.0 / 9.0,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
            CutsceneBorderMode::default(),
        );
        step_player_to_completion(
            &mut player_16x9,
            &info,
            true,
            &format!("{label} [16:9 stall]"),
        );

        // 4. Actor .mdl / .anm / .cls resolution & CPU bone evaluation at start/mid/end frames.
        let max_scene_frame = player_4x3.max_scene_frame();
        for actor in &player_4x3.actors {
            let Some(anim_info) = actor.anim_info else {
                continue;
            };
            let mdl_full = resolve_actor_mdl_path(&root, info.dds_path, anim_info.mdl_path)
                .unwrap_or_else(|| {
                    panic!(
                        "{label} actor '{}': missing .mdl '{}' (chr2/chr)",
                        actor.actor_name, anim_info.mdl_path
                    )
                });
            let anm_full = root.join(&actor.anm_path);
            if !anm_full.is_file() {
                continue;
            }

            let (model, bind_locals, inv_bind) =
                mdl_cache.entry(mdl_full.clone()).or_insert_with(|| {
                    let bytes = std::fs::read(&mdl_full).expect("read .mdl");
                    let m = parse_mdl(&bytes)
                        .unwrap_or_else(|e| panic!("parse_mdl {}: {e}", mdl_full.display()));
                    let locals = compute_bind_locals(&m.parents, &m.initial_matrices);
                    let inv = m
                        .initial_matrices
                        .iter()
                        .map(|bm| {
                            let col = Mat4::from_cols_array_2d(bm).transpose();
                            col.inverse().transpose().to_cols_array_2d()
                        })
                        .collect();
                    (m, locals, inv)
                });

            let anm_bytes = std::fs::read(&anm_full).expect("read .anm");
            let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).unwrap_or_else(|e| {
                panic!(
                    "{label} actor '{}': parse_anm {}: {e}",
                    actor.actor_name, actor.anm_path
                )
            });
            assert!(
                !anm.frames.is_empty(),
                "{label} actor '{}': .anm '{}' has 0 frames",
                actor.actor_name,
                actor.anm_path
            );

            let max_gf = actor.global_anm_frame(max_scene_frame);
            assert!(
                max_gf.is_finite() && max_gf >= 0.0 && (max_gf.floor() as usize) < anm.frames.len(),
                "{label} actor '{}': global_anm_frame({max_scene_frame}) = {max_gf} exceeds .anm '{}' frame count {}",
                actor.actor_name,
                actor.anm_path,
                anm.frames.len()
            );
            // Sample start / mid / end global_anm_frame and verify all CPU bone matrices are finite.
            let sample_scene_frames = [0.0f32, max_scene_frame * 0.5, max_scene_frame];
            for sf in sample_scene_frames {
                let gf = actor.global_anm_frame(sf);
                assert!(
                    gf.is_finite() && gf >= 0.0,
                    "{label} actor '{}': invalid global_anm_frame({sf}) = {gf}",
                    actor.actor_name
                );
                let frame_idx = (gf.floor() as usize).min(anm.frames.len() - 1);
                evaluate_pose_into(
                    &model.parents,
                    bind_locals,
                    &anm.frames[frame_idx],
                    &mut pose_scratch,
                );
                compute_skin_matrices_with_inv_into(inv_bind, &pose_scratch, &mut skin_scratch);
                assert!(
                    skin_matrices_all_finite(&skin_scratch),
                    "{label} actor '{}': non-finite bone matrix at scene_frame={sf} (anm_frame={frame_idx})",
                    actor.actor_name
                );
            }

            if let Some(ref cls_rel) = actor.cls_path {
                let cls_full = root.join(cls_rel);
                if cls_full.is_file() {
                    let cls_bytes = std::fs::read(&cls_full).expect("read .cls");
                    let cls = parse_cls(&cls_bytes).unwrap_or_else(|e| {
                        panic!(
                            "{label} actor '{}': parse_cls {cls_rel}: {e}",
                            actor.actor_name
                        )
                    });
                    assert!(
                        !cls.blocks.is_empty(),
                        "{label} actor '{}': .cls '{cls_rel}' parsed with 0 blocks",
                        actor.actor_name
                    );
                    total_cls_verified += 1;
                }
            }

            total_actors_verified += 1;
        }
    }

    assert!(
        total_voice_streams_verified >= 70,
        "Expected >= 70 voice.afs streams verified across 104 cataloged cutscenes, got {total_voice_streams_verified}"
    );
    assert!(
        total_actors_verified >= 250,
        "Expected >= 250 actor .mdl/.anm rigs verified across 104 cataloged cutscenes, got {total_actors_verified}"
    );
    assert!(
        total_cls_verified >= 100,
        "Expected >= 100 .cls facial morph files verified across 104 cataloged cutscenes, got {total_cls_verified}"
    );

    eprintln!(
        "[SH2-291 .dds] Verified {total_cataloged} cataloged cutscenes, {total_voice_streams_verified} voice.afs indices, \
         {total_actors_verified} actor .mdl/.anm rigs (all global_anm_frame within .anm bounds), \
         {total_cls_verified} .cls morph files in {:.2}s",
        t0.elapsed().as_secs_f64()
    );
}

#[test]
fn sweep_uncataloged_retail_dds_files_parse_cleanly() {
    let Some(root) = require_retail_root() else {
        return;
    };

    let mut all_dds = BTreeSet::new();
    collect_dds_files_recursive(&root.join("data/demo"), &root, &mut all_dds);
    collect_dds_files_recursive(&root.join("data/demo2"), &root, &mut all_dds);
    assert!(
        all_dds.len() >= 104,
        "Expected at least 104 .dds files under data/demo + data/demo2, found {}",
        all_dds.len()
    );

    let cataloged: BTreeSet<String> = (0..drama_demo_catalog_len())
        .filter_map(drama_demo_catalog_get)
        .map(|info| info.dds_path.to_string())
        .collect();

    let mut uncataloged_count = 0usize;
    for rel in &all_dds {
        if cataloged.contains(rel) {
            continue;
        }
        let bytes = std::fs::read(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read uncataloged {rel}: {e}"));
        let parsed = parse_demo_dds(&bytes)
            .unwrap_or_else(|e| panic!("parse_demo_dds failed on uncataloged {rel}: {e}"));
        assert!(
            parsed.header.total_frames > 0,
            "uncataloged {rel} has 0 total_frames"
        );
        uncataloged_count += 1;
    }

    // 104 cataloged entries map to 101 unique `.dds` paths on disk + 29 uncataloged = 130 total.
    assert_eq!(
        cataloged.len() + uncataloged_count,
        all_dds.len(),
        "Cataloged unique .dds paths ({}) + uncataloged ({uncataloged_count}) must equal total .dds on disk ({})",
        cataloged.len(),
        all_dds.len()
    );

    eprintln!(
        "[SH2-291 .dds uncataloged] Parsed {uncataloged_count} uncataloged .dds files ({} total on disk)",
        all_dds.len()
    );
}
