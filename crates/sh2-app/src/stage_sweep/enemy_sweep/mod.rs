//! Headless `wgpu` 6-frame enemy motion-strip & gliding-invariant sweep (`--enemy-sweep`, `SH2-382`).
//!
//! Loads all 12 canonical retail `Enemy_List` `.mdl` + `.anm` character rigs (`scu`, `mkn`,
//! `tyu`, `ike`, `pap`, `edi`, `bos`, `nse`, `red`, `oni`, `arm`, `xoo`), renders a 6-frame
//! horizontal motion strip PNG for each species' primary locomotion, attack, and get-up clips,
//! runs the gliding-enemy invariant detector (`gliding.rs`), and writes `report.json` +
//! `index.html`.

pub mod gliding;
pub mod render;
pub mod report;

use std::path::PathBuf;
use std::time::Instant;

use sh2_assets::formats::anm::{compute_bind_locals, parse_anm};
use sh2_assets::formats::enemy_rig::ENEMY_MODEL_SPECS;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_renderer::{RenderContext, RendererConfig};

pub use gliding::{
    check_clip_gliding, check_live_controller_gliding, evaluate_controller_gliding,
    evaluate_gliding_from_poses, pose_max_bone_delta, GlidingCheckConfig, GlidingCheckResult,
};
pub use render::{enemy_clip_catalog, enemy_display_name, EnemyClipSpec};
pub use report::{write_enemy_sweep_reports, EnemyClipAuditEntry, EnemySweepSummary};

use crate::stage_sweep::report::save_rgba_png;

/// Default width (px) of each single pose cell inside a 6-frame motion strip.
pub const DEFAULT_ENEMY_CELL_WIDTH: u32 = 256;
/// Default height (px) of each single pose cell inside a 6-frame motion strip.
pub const DEFAULT_ENEMY_CELL_HEIGHT: u32 = 256;
/// Default number of pose frames per horizontal motion strip.
pub const DEFAULT_ENEMY_STRIP_FRAMES: usize = 6;

/// Configuration for [`run_enemy_sweep`].
#[derive(Debug, Clone)]
pub struct EnemySweepConfig {
    /// Output directory for `report.json`, `index.html`, and `strips/`.
    pub out_dir: PathBuf,
    /// Per-cell width in pixels (default: `256`; 6-frame strip = `1536px` wide).
    pub frame_width: u32,
    /// Per-cell height in pixels (default: `256`).
    pub frame_height: u32,
    /// Number of horizontal frames per motion strip (default: `6`).
    pub strip_frames: usize,
    /// Thresholds for the gliding-enemy invariant detector.
    pub gliding: GlidingCheckConfig,
}

impl Default for EnemySweepConfig {
    fn default() -> Self {
        Self {
            out_dir: PathBuf::from("reports/enemy_sweep"),
            frame_width: DEFAULT_ENEMY_CELL_WIDTH,
            frame_height: DEFAULT_ENEMY_CELL_HEIGHT,
            strip_frames: DEFAULT_ENEMY_STRIP_FRAMES,
            gliding: GlidingCheckConfig::default(),
        }
    }
}

/// Runs the headless `wgpu` 6-frame enemy motion-strip & gliding sweep across all 12 retail
/// `Enemy_List` species and writes `report.json` + `index.html` into `config.out_dir`.
pub fn run_enemy_sweep(config: &EnemySweepConfig) -> Result<EnemySweepSummary, String> {
    let t0 = Instant::now();
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return Err(format!(
            "Retail Silent Hill 2 data/ directory not found at {}",
            resolver.data_dir.display()
        ));
    }

    let ctx = RenderContext::new_headless(RendererConfig {
        width: config.frame_width,
        height: config.frame_height,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
    .ok_or_else(|| "No headless wgpu GPU adapter available for --enemy-sweep".to_string())?;
    let staging = render::create_readback_staging(&ctx);

    let mut clips_out = Vec::new();
    let mut enemies_audited = 0usize;

    for spec in &ENEMY_MODEL_SPECS {
        let mdl_path = resolver.game_root.join(spec.mdl_rel_path);
        let anm_path = resolver.game_root.join(spec.primary_anm_rel_path);
        let enemy_name = enemy_display_name(spec.key);

        let mdl_bytes = match std::fs::read(&mdl_path) {
            Ok(b) => b,
            Err(e) => {
                clips_out.push(make_error_clip(
                    spec.code,
                    enemy_name,
                    spec.mdl_rel_path,
                    spec.primary_anm_rel_path,
                    format!("Failed reading {}: {e}", mdl_path.display()),
                ));
                continue;
            }
        };
        let model = match parse_mdl(&mdl_bytes) {
            Ok(m) => m,
            Err(e) => {
                clips_out.push(make_error_clip(
                    spec.code,
                    enemy_name,
                    spec.mdl_rel_path,
                    spec.primary_anm_rel_path,
                    format!("Failed parsing {}: {e:?}", spec.mdl_rel_path),
                ));
                continue;
            }
        };
        let anm_bytes = match std::fs::read(&anm_path) {
            Ok(b) => b,
            Err(e) => {
                clips_out.push(make_error_clip(
                    spec.code,
                    enemy_name,
                    spec.mdl_rel_path,
                    spec.primary_anm_rel_path,
                    format!("Failed reading {}: {e}", anm_path.display()),
                ));
                continue;
            }
        };
        let anm = match parse_anm(&anm_bytes, model.bone_count, &model.parents) {
            Ok(a) => a,
            Err(e) => {
                clips_out.push(make_error_clip(
                    spec.code,
                    enemy_name,
                    spec.mdl_rel_path,
                    spec.primary_anm_rel_path,
                    format!("Failed parsing {}: {e:?}", spec.primary_anm_rel_path),
                ));
                continue;
            }
        };

        enemies_audited += 1;
        let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
        let (gpu_mesh, tex_bgs) = render::compile_enemy_gpu_mesh(&ctx, &model);
        render::configure_enemy_studio_camera(&ctx, &model);

        let live_loco_gliding =
            check_live_controller_gliding(spec.key, &model, &bind_locals, &anm, &config.gliding);
        let mut live_checked = false;

        for clip_spec in enemy_clip_catalog(spec.key, anm.frames.len()) {
            let strip_rel = format!("strips/{}_{}.png", spec.code, clip_spec.label);
            let render_res = render::render_enemy_motion_strip(
                &ctx,
                &staging,
                &model,
                &bind_locals,
                &anm,
                &gpu_mesh,
                &tex_bgs,
                clip_spec.clip,
                config.strip_frames,
            );

            let gliding_res = if clip_spec.is_locomotion && !live_checked {
                live_checked = true;
                // Flag gliding if EITHER the raw clip OR the live `CreatureAnimationController`
                // locomotion sync exhibits static bones with world displacement (`SH2-373`).
                let raw = check_clip_gliding(
                    &model,
                    &bind_locals,
                    &anm,
                    clip_spec.clip,
                    clip_spec.root_motion_mm_per_frame,
                    &config.gliding,
                );
                if live_loco_gliding.is_gliding {
                    live_loco_gliding
                } else {
                    raw
                }
            } else {
                check_clip_gliding(
                    &model,
                    &bind_locals,
                    &anm,
                    clip_spec.clip,
                    clip_spec.root_motion_mm_per_frame,
                    &config.gliding,
                )
            };

            let mut note = None;
            let mut passed = true;
            match render_res {
                Err(err) => {
                    passed = false;
                    note = Some(err);
                }
                Ok((strip_w, strip_h, strip_rgba, silhouette_px)) => {
                    let save_res = save_rgba_png(
                        &config.out_dir.join(&strip_rel),
                        strip_w,
                        strip_h,
                        &strip_rgba,
                    );
                    if let Err(err) = save_res {
                        passed = false;
                        note = Some(err);
                    } else if silhouette_px < 40 {
                        passed = false;
                        note = Some(format!(
                            "Invisible/empty render silhouette ({silhouette_px} non-bg pixels)"
                        ));
                    } else if clip_spec.is_locomotion && gliding_res.is_gliding {
                        passed = false;
                        note = Some(format!(
                            "GLIDING INVARIANT VIOLATION: root displaced {:.1}mm while max_bone_delta={:.4}",
                            gliding_res.total_root_displacement_mm, gliding_res.max_bone_delta
                        ));
                    }
                }
            }

            clips_out.push(EnemyClipAuditEntry {
                enemy_code: spec.code.to_string(),
                enemy_name: enemy_name.to_string(),
                mdl_rel_path: spec.mdl_rel_path.to_string(),
                anm_rel_path: spec.primary_anm_rel_path.to_string(),
                clip_label: clip_spec.label.to_string(),
                frame_range: (clip_spec.clip.start_frame, clip_spec.clip.end_frame),
                is_locomotion: clip_spec.is_locomotion,
                strip_png_rel: strip_rel,
                gliding: gliding_res,
                passed,
                note,
            });
        }
    }

    let passed_clips = clips_out.iter().filter(|c| c.passed).count();
    let flagged_clips = clips_out.len().saturating_sub(passed_clips);

    let summary = EnemySweepSummary {
        total_enemies: enemies_audited,
        total_clips: clips_out.len(),
        passed_clips,
        flagged_clips,
        elapsed_seconds: t0.elapsed().as_secs_f64(),
        out_dir: config.out_dir.display().to_string(),
        clips: clips_out,
    };

    write_enemy_sweep_reports(&config.out_dir, &summary)?;
    Ok(summary)
}

fn make_error_clip(
    code: &str,
    name: &str,
    mdl_rel: &str,
    anm_rel: &str,
    err: String,
) -> EnemyClipAuditEntry {
    EnemyClipAuditEntry {
        enemy_code: code.to_string(),
        enemy_name: name.to_string(),
        mdl_rel_path: mdl_rel.to_string(),
        anm_rel_path: anm_rel.to_string(),
        clip_label: "load_error".to_string(),
        frame_range: (0, 0),
        is_locomotion: false,
        strip_png_rel: String::new(),
        gliding: GlidingCheckResult::default(),
        passed: false,
        note: Some(err),
    }
}
