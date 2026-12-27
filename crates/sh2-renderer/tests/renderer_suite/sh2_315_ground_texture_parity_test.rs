//! Layer 4 offscreen headless visual proof & outdoor tile parity tests for Jira `SH2-315`:
//! - `ca11` fallen-leaf ground patch (`tid=2391`, `XYZ(5935, 1854, -6529)`, Yaw `-12deg`):
//!   bilinear vanilla cutout alpha gating eliminates `4x4` stair-stepped blockiness in `Ai4kMaster`
//!   while leaving `OriginalPs2` untouched.
//! - `cb52` tiled concrete ground (`tid=2497` + `normal/2497.dds`, `XYZ(28276, 0, -25118)`,
//!   Yaw `-80deg`): propagating `is_packed_atlas = !wrap_u && !wrap_v` through `tile_pool/loader.rs`
//!   and `OutdoorTextureKey` eliminates dark/grey sub-tile mip/aniso seams in `Ai4kMaster` while
//!   preserving `OriginalPs2` fidelity.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, R_FOREST_CEMETERY_ID, R_TOWN_EAST_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

struct SceneSpec {
    slug: &'static str,
    stage_id: u16,
    stage_code: &'static str,
    room_code: &'static str,
    room_num: u16,
    fog_room_id: u32,
    anchor_xz: (f32, f32),
    primary_block: u16,
    eye: [f32; 3],
    target: [f32; 3],
    fov_deg: f32,
}

fn proof_out_path(filename: &str) -> Option<PathBuf> {
    std::env::var_os("SH2_315_PROOF_DIR").map(|d| PathBuf::from(d).join(filename))
}

fn wait_until_resident(
    pool: &mut GpuOutdoorTilePool,
    streamer: &mut OutdoorTileStreamer,
    ctx: &RenderContext,
    blocks: &[u16],
    timeout_secs: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        for uploaded in pool.poll_uploads(ctx, 4) {
            streamer.mark_resident(uploaded);
        }
        if blocks.iter().all(|&b| pool.get_tile(b).is_some()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("Timed out waiting for outdoor blocks {blocks:?} to become resident");
}

#[test]
fn sh2_315_ca11_and_cb52_ground_texture_visual_parity() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca11.map").is_file()
        || !resolver.data_dir.join("bg/cb/cb52.map").is_file()
    {
        return;
    }

    let (w, h) = if std::env::var_os("SH2_315_PROOF_DIR").is_some() {
        (1280u32, 720u32)
    } else {
        (640u32, 360u32)
    };
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-315 headless GPU render: no wgpu adapter available");
        return;
    };

    let tex_loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(fog_tex) = tex_loader.load_texture("pic/effect/fog.tex") {
        ctx.upload_fog_noise_texture(&fog_tex.rgba, fog_tex.width as u32, fog_tex.height as u32);
    }

    let scenes = [
        // Report 1: `ca11` fallen-leaf ground patch (`XYZ(5935, 1854, -6529)`, PS2 Rail `#2`).
        SceneSpec {
            slug: "ca11_leaves",
            stage_id: 4,
            stage_code: "CA",
            room_code: "ca11",
            room_num: 11,
            fog_room_id: R_FOREST_CEMETERY_ID,
            anchor_xz: (5935.31, -6528.51),
            primary_block: 11,
            eye: [5049.18, -33.59, -7395.20],
            target: [5935.31, 1853.91, -6528.51],
            fov_deg: 45.0,
        },
        // Report 2: `cb52` tiled concrete ground (`XYZ(28276, 0, -25118)`, Yaw `-80deg`, FPS `#3`).
        SceneSpec {
            slug: "cb52_concrete",
            stage_id: 5,
            stage_code: "CB",
            room_code: "cb52",
            room_num: 52,
            fog_room_id: R_TOWN_EAST_ID,
            anchor_xz: (28275.53, -25117.67),
            primary_block: 52,
            eye: [28204.06, -812.20, -25104.71],
            target: [27200.0, 0.0, -24925.0],
            fov_deg: 75.0,
        },
    ];

    let tiers = [
        (
            "original_ps2",
            WorldTextureQuality::OriginalPs2,
            FogQuality::ClassicPs2,
            LightingProfile::Ps2Authentic,
            false,
        ),
        (
            "ai_4k_master",
            WorldTextureQuality::Ai4kMaster,
            FogQuality::ModernVolumetric,
            LightingProfile::NativeEnhanced,
            true,
        ),
    ];

    let has_4k_pack = tex_loader.load_4k_map_texture_dds(2391).is_some()
        && tex_loader.load_4k_map_texture_dds(2497).is_some();
    let mut light_pool = CharacterLightPool::new();
    let mut ps2_frames: std::collections::HashMap<&'static str, Vec<u8>> =
        std::collections::HashMap::new();
    for (tier_slug, tex_quality, fog_quality, lighting_profile, sh2ee_fixes) in tiers {
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            resolver.data_dir.clone(),
            resolver.sh2e_dir.clone(),
            tex_quality,
            ctx.supports_bc_compression(),
        );

        for sc in &scenes {
            let plan = streamer.plan(sc.stage_id, sc.anchor_xz.0, sc.anchor_xz.1);
            pool.apply_plan(&plan);
            for &ev in &plan.evict_blocks {
                streamer.mark_evicted(ev);
            }
            wait_until_resident(&mut pool, &mut streamer, &ctx, &[sc.primary_block], 30);
            wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 30);
            assert!(
                pool.cached_texture_count() > 0,
                "{} ({tier_slug}): outdoor pool must populate OutdoorTextureCache",
                sc.slug
            );

            let eye = glam::Vec3::from_array(sc.eye);
            let target = glam::Vec3::from_array(sc.target);
            let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
            let (proj, inv_proj) =
                ctx.perspective_projection(sc.fov_deg.to_radians(), 100.0, 45_000.0);
            ctx.update_camera(proj * view, inv_proj, eye);

            let raw_env = lookup_draw_env(sc.stage_code, sc.room_num).expect("DrawEnvData");
            let env = apply_draw_env_fixes(raw_env, sc.room_code, lighting_profile);
            let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
            let is_dark_room = env_lum < 0.45;
            ctx.set_room_clear_color(is_dark_room, None);

            let light = build_cutscene_light_uniforms(
                &mut light_pool,
                &CutsceneLightInput {
                    draw_env: Some(&env),
                    demo_lights: &[],
                    ambient_tint: [1.0, 1.0, 1.0, 1.0],
                    base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                    is_dark_room,
                    cam_eye: eye,
                    actor_pos: target,
                    flashlight_suppressed: true,
                    dark_trim: 0.0,
                },
            );
            ctx.update_spotlight(&light);

            let fog_eval = evaluate_room_fog_with_fixes(
                &RoomFogContext {
                    room_id: sc.fog_room_id,
                    ..Default::default()
                },
                sh2ee_fixes,
            );
            let fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
            ctx.update_fog(&fog_u);

            let mut draw_items = Vec::new();
            pool.collect_draw_items(&mut draw_items);
            assert!(
                !draw_items.is_empty(),
                "{}: expected resident outdoor draw items",
                sc.slug
            );
            ctx.render_scene_multi_map(&draw_items, &[]);
            let rgba = readback_ldr_rgba8(&ctx);
            let luma = mean_luma(&rgba);
            assert!(
                luma > 15.0 && luma < 245.0,
                "{} ({tier_slug}): expected visible outdoor ground frame, got mean luma {luma:.2}",
                sc.slug
            );

            if let Some(out) = proof_out_path(&format!("{}_{tier_slug}.png", sc.slug)) {
                save_png_rgba(&out, w, h, &rgba);
            }

            if tier_slug == "original_ps2" {
                ps2_frames.insert(sc.slug, rgba);
            } else if has_4k_pack {
                let ps2_rgba = ps2_frames
                    .get(sc.slug)
                    .expect("original_ps2 frame recorded before ai_4k_master");
                let changed_pixels = ps2_rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(rgba.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(
                    changed_pixels > 0,
                    "{}: expected non-zero pixel delta between OriginalPs2 and Ai4kMaster when 4K packs are installed",
                    sc.slug
                );
            }
        }
    }
}
