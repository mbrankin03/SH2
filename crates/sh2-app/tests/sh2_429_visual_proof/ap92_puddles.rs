//! `SH2-429` Note 8 (`ap92` Blue Creek 1F): floor puddle PBR specular scaling proof.

use glam::Vec3;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_renderer::{RenderContext, RendererConfig};

use super::{
    configure_stage_scene, load_map_for_proof, proof_out_dir, readback_ldr_rgba, save_png,
};

#[test]
fn sh2_429_ap92_puddle_specular_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap92.map").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let (_map_ps2, ap92_ps2) = load_map_for_proof(
        &ctx,
        &resolver,
        "bg/ap/ap92.map",
        "ap92",
        WorldTextureQuality::OriginalPs2,
    );
    let (map_4k, ap92_4k) = load_map_for_proof(
        &ctx,
        &resolver,
        "bg/ap/ap92.map",
        "ap92",
        WorldTextureQuality::Ai4kMaster,
    );
    let loader = sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let mut seen = std::collections::HashSet::new();
    let mut pbr_normal_count = 0usize;
    for mat in &map_4k.materials {
        let tid = u32::from(mat.texture_id);
        if seen.insert(tid) {
            let (wu, wv) = map_4k.texture_uv_wrap_axes(tid);
            let is_packed = !wu && !wv;
            if sh2_renderer::prepare_4k_map_normal_cpu(
                &loader,
                tid,
                false,
                ctx.supports_bc_compression(),
                is_packed,
            )
            .is_some()
            {
                pbr_normal_count += 1;
            }
        }
    }
    assert_eq!(
        pbr_normal_count, 0,
        "all ap92.map textures are packed atlases (!wrap_u && !wrap_v) so PBR normals are suppressed (SH2-361)"
    );

    // Exact telemetry from `note_20261228_132630_puddles_still_seem_too_pronounced_excaberated`
    // plus grazing forward flashlight view so wet puddle specular highlights hit the camera.
    let eye = Vec3::new(100_231.17, -1147.5, -57_870.37);
    let target = Vec3::new(100_243.26, -300.0, -58_899.31);
    let out_dir = proof_out_dir();

    for (tag, profile, fog_q, map) in [
        (
            "vanilla",
            LightingProfile::Ps2Authentic,
            FogQuality::ClassicPs2,
            &ap92_ps2,
        ),
        (
            "enhanced",
            LightingProfile::NativeEnhanced,
            FogQuality::ModernVolumetric,
            &ap92_4k,
        ),
    ] {
        configure_stage_scene(
            &ctx, "ap92", "AP", 92, eye, target, 55.0, profile, fog_q, true,
        );
        ctx.render_scene_multi_map(&[map.as_draw_item()], &[]);
        let rgba = readback_ldr_rgba(&ctx);
        let max_luma = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| {
                0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])
            })
            .fold(0.0f32, f32::max);
        let mean_luma = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| {
                0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])
            })
            .sum::<f32>()
            / (rgba.len() / 4) as f32;
        println!("[SH2-429 ap92 {tag}] mean_luma={mean_luma:.2} max_luma={max_luma:.2}");
        if let Some(ref d) = out_dir {
            save_png(
                d,
                &format!("sh2_429_ap92_{tag}.png"),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
        }
    }
    let _ = map_4k;
}
