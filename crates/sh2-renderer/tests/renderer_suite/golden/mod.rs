//! Golden SSIM visual regression test suite for `sh2-renderer` (`SH2-293`).
//!
//! Renders canonical Silent Hill 2 rooms in Vanilla PS2 and Enhanced modes at 640×360,
//! comparing against gitignored baselines in `$SH2_GOLDEN_DIR` (default `tests/golden_baselines/`).
//!
//! Environment controls:
//! - `UPDATE_GOLDEN=1`: generate or refresh baseline PNGs instead of asserting against them.
//! - `SH2_GOLDEN_STRICT=1`: fail if a baseline PNG is missing (default skips missing baselines).
//! - `SH2_FORCE_SOFTWARE_ADAPTER=1`: pin Mesa Lavapipe / software fallback for deterministic SSIM.
//! - `SH2_GOLDEN_DIR=<path>`: override baseline directory.

pub mod baseline;
pub mod diff_image;
pub mod ssim;

mod scenes_act1;
mod scenes_act2;
mod scenes_enhanced;

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::cam::parse_cam;
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, upload_parsed_map_for_tier};
use baseline::{assert_golden_rgba, GoldenTier};

/// Canonical render dimensions for 3D golden regression frames (exact multiples of 8).
pub const GOLDEN_WIDTH: u32 = 640;
pub const GOLDEN_HEIGHT: u32 = 360;

/// Specification for one canonical 3D golden regression scene.
#[derive(Debug, Clone, Copy)]
pub struct GoldenSceneSpec {
    /// Unique baseline filename stem (e.g. `"er01_restroom_vanilla"`).
    pub id: &'static str,
    /// Relative path under `data/` (e.g. `"bg/er/er01.map"`).
    pub map_rel: &'static str,
    /// Optional relative `.cam` path under `data/`.
    pub cam_rel: Option<&'static str>,
    /// Short room code (e.g. `"er01"`).
    pub room_code: &'static str,
    /// Two-letter `draw_env` area prefix (e.g. `"ER"`).
    pub area_prefix: &'static str,
    /// Numeric room index within `area_prefix`.
    pub room_no: u16,
    /// Whether the room uses a dark indoor clear color.
    pub is_dark: bool,
    /// Whether to load 4K enhanced textures and enable enhanced renderer features.
    pub enhanced: bool,
    /// Optional explicit `(eye, target)` camera override in PS2 world mm.
    pub camera_override: Option<([f32; 3], [f32; 3])>,
}

/// Locates the retail Silent Hill 2 root directory (containing `data/`), or `None` in public CI.
///
/// Resolves relative `SH2_DATA` paths against [`baseline::workspace_root()`] as well as the
/// current working directory so `cargo nextest` (which runs tests with `CWD = crates/<crate>`)
/// always locates workspace-relative retail data paths cleanly.
#[must_use]
pub fn retail_game_root() -> Option<PathBuf> {
    let ws = baseline::workspace_root();
    if let Ok(sh2_data) = std::env::var("SH2_DATA") {
        let raw = PathBuf::from(sh2_data.trim());
        let candidates = if raw.is_absolute() {
            vec![raw]
        } else {
            vec![raw.clone(), ws.join(&raw)]
        };
        for p in candidates {
            if p.join("bg").is_dir() {
                if let Some(parent) = p.parent() {
                    return Some(parent.to_path_buf());
                }
            }
            if p.join("data").is_dir() {
                return Some(p);
            }
        }
    }
    let candidates = [
        ws.join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        ws.join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates.into_iter().find(|p| p.join("data").is_dir())
}

fn map_aabb(map: &MapFile) -> (Vec3, Vec3) {
    let mut min_v = Vec3::splat(f32::INFINITY);
    let mut max_v = Vec3::splat(f32::NEG_INFINITY);
    for batch in &map.batches {
        for &pos in &batch.positions {
            let p = Vec3::from_array(pos);
            min_v = min_v.min(p);
            max_v = max_v.max(p);
        }
    }
    if !min_v.is_finite() || !max_v.is_finite() {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    (min_v, max_v)
}

fn resolve_camera(root: &Path, spec: &GoldenSceneSpec, map: &MapFile) -> (Vec3, Vec3) {
    if let Some((eye, target)) = spec.camera_override {
        return (Vec3::from_array(eye), Vec3::from_array(target));
    }

    let (bmin, bmax) = map_aabb(map);
    let center = (bmin + bmax) * 0.5;
    let extent = (bmax - bmin).max(Vec3::splat(500.0));

    if let Some(cam_rel) = spec.cam_rel {
        if let Some(pair) = std::fs::read(root.join("data").join(cam_rel))
            .ok()
            .and_then(|bytes| parse_cam(&bytes).ok())
            .and_then(|cam| {
                cam.records.first().map(|e| {
                    let target = Vec3::new(
                        (e.lim_sw.x0 + e.lim_sw.x1) * 0.5,
                        -1_200.0,
                        (e.lim_sw.z0 + e.lim_sw.z1) * 0.5,
                    );
                    let eye = Vec3::new(
                        (e.lim_rd.x0 + e.lim_rd.x1) * 0.5,
                        ((e.lim_rd.min_hy + e.lim_rd.max_hy) * 0.5).clamp(-2_600.0, -900.0),
                        (e.lim_rd.z0 + e.lim_rd.z1) * 0.5,
                    );
                    let eye = if eye.distance(target) < 300.0 {
                        target + Vec3::new(2_400.0, -400.0, 2_400.0)
                    } else {
                        eye
                    };
                    (eye, target)
                })
            })
        {
            return pair;
        }
    }

    let eye = Vec3::new(
        center.x - extent.x * 0.14,
        bmax.y - (extent.y * 0.40).min(1_800.0),
        center.z - extent.z * 0.14,
    );
    let target = Vec3::new(
        center.x + extent.x * 0.16,
        bmax.y - (extent.y * 0.28).min(1_150.0),
        center.z + extent.z * 0.16,
    );
    (eye, target)
}

/// Renders a list of [`GoldenSceneSpec`] scenes and asserts each against its golden SSIM baseline.
pub fn run_golden_scene_batch(scenes: &[GoldenSceneSpec], enhanced_mode: bool) {
    let Some(root) = retail_game_root() else {
        if baseline::is_strict_mode() {
            panic!(
                "SH2_GOLDEN_STRICT=1: retail Silent Hill 2 data directory not found. \
                 Set SH2_DATA or symlink Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip."
            );
        }
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: GOLDEN_WIDTH,
        height: GOLDEN_HEIGHT,
        enable_fog: enhanced_mode,
        enable_post: true,
        ..Default::default()
    }) else {
        if baseline::is_strict_mode() {
            panic!(
                "SH2_GOLDEN_STRICT=1: failed to initialize headless wgpu RenderContext \
                 (check GPU or Mesa Lavapipe software adapter)."
            );
        }
        return;
    };

    let tier = if ctx.is_software_adapter() {
        GoldenTier::Software3d
    } else {
        GoldenTier::HardwareGpu
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    for spec in scenes {
        let map = loader
            .load_map_for_enhancement(spec.map_rel, spec.room_code, spec.enhanced, spec.enhanced)
            .unwrap_or_else(|e| panic!("golden `{}` load {}: {e:?}", spec.id, spec.map_rel));
        let (eye, target) = resolve_camera(&root, spec, &map);
        let (gpu_map, tex_bgs) =
            upload_parsed_map_for_tier(&ctx, &loader, &map, spec.room_code, spec.enhanced);

        ctx.set_room_clear_color(spec.is_dark, None);
        let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let proj = sh2_renderer::perspective_rh_reverse_z(
            50.0_f32.to_radians(),
            GOLDEN_WIDTH as f32 / GOLDEN_HEIGHT as f32,
            25.0,
            180_000.0,
        );
        ctx.update_camera(proj * view, proj.inverse(), eye);

        let draw_env = sh2_core::lighting::lookup_draw_env(spec.area_prefix, spec.room_no);
        let mut pool = CharacterLightPool::new();
        let spot = build_cutscene_light_uniforms(
            &mut pool,
            &CutsceneLightInput {
                draw_env,
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: if spec.enhanced { 1.35 } else { 1.25 },
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&spot);
        ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);

        let rgba = readback_ldr_rgba8(&ctx);
        let luma = mean_luma(&rgba);
        assert!(
            luma > 2.0 && luma < 252.0,
            "golden `{}` rendered degenerate frame (mean_luma={luma:.2})",
            spec.id
        );
        assert_golden_rgba(spec.id, GOLDEN_WIDTH, GOLDEN_HEIGHT, &rgba, tier);
    }
}
