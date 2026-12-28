//! `SH2-429` Notes 9, 10, and 34 (`cc76`, `cc75`, `cc07` Town West & Rosewater Park).

use glam::Vec3;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::{RenderContext, RendererConfig};

use super::{
    configure_stage_scene, load_map_for_proof, proof_out_dir, readback_ldr_rgba, save_png,
    upload_retail_fog_noise,
};

fn patch_percentile_rgb(rgba: &[u8], w: usize, h: usize, rx: f32, ry: f32) -> [u8; 3] {
    let cx = (rx * w as f32) as usize;
    let cy = (ry * h as f32) as usize;
    let mut vals = [Vec::new(), Vec::new(), Vec::new()];
    for y in cy.saturating_sub(15)..(cy + 15).min(h) {
        for x in cx.saturating_sub(15)..(cx + 15).min(w) {
            let i = (y * w + x) * 4;
            vals[0].push(rgba[i]);
            vals[1].push(rgba[i + 1]);
            vals[2].push(rgba[i + 2]);
        }
    }
    vals.map(|mut v| {
        v.sort_unstable();
        v.get(v.len() * 80 / 100).copied().unwrap_or(0)
    })
}

#[test]
fn sh2_429_cc75_cc76_cc07_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc75.map").exists()
        || !resolver.data_dir.join("bg/cc/cc07.map").exists()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    upload_retail_fog_noise(&mut ctx, &resolver.data_dir);
    let out_dir = proof_out_dir();

    // 1. Note 10 (`cc75` pier grating): compare Note 10 cam #13 + exact live retail cam pose.
    let pier_ps2: Vec<_> = ["cc74", "cc75", "cc76", "cc77"]
        .into_iter()
        .map(|s| {
            load_map_for_proof(
                &ctx,
                &resolver,
                &format!("bg/cc/{s}.map"),
                s,
                WorldTextureQuality::OriginalPs2,
            )
            .1
        })
        .collect();
    let pier_4k: Vec<_> = ["cc74", "cc75", "cc76", "cc77"]
        .into_iter()
        .map(|s| {
            load_map_for_proof(
                &ctx,
                &resolver,
                &format!("bg/cc/{s}.map"),
                s,
                WorldTextureQuality::Ai4kMaster,
            )
            .1
        })
        .collect();
    let pier_poses = [
        (
            "cc75_note10",
            Vec3::new(54_401.15, -1512.5, -60_222.62),
            Vec3::new(56_184.54, 0.0, -59_464.1),
        ),
        (
            "cc75_retail_cam",
            Vec3::new(57_329.82, -1446.42, -59_800.82),
            Vec3::new(52_474.88, -300.0, -59_650.0),
        ),
        (
            "cc77_fps_down",
            Vec3::new(68_464.49, -815.72, -59_866.3),
            Vec3::new(68_464.49, 2750.0, -59_825.0),
        ),
    ];
    for (tag, eye, target) in pier_poses {
        for (mode_tag, profile, fog_q, tiles) in [
            (
                "vanilla",
                LightingProfile::Ps2Authentic,
                FogQuality::ClassicPs2,
                &pier_ps2,
            ),
            (
                "enhanced",
                LightingProfile::NativeEnhanced,
                FogQuality::ModernVolumetric,
                &pier_4k,
            ),
        ] {
            configure_stage_scene(
                &ctx, "cc75", "CC", 75, eye, target, 55.0, profile, fog_q, false,
            );
            let items: Vec<_> = tiles.iter().map(|t| t.as_draw_item()).collect();
            ctx.render_scene_multi_map(&items, &[]);
            let rgba = readback_ldr_rgba(&ctx);
            let p_void = patch_percentile_rgb(&rgba, 960, 540, 0.50, 0.80);
            println!("[SH2-429 {tag} {mode_tag}] subgrate_p80={p_void:?}");
            if let Some(ref d) = out_dir {
                save_png(d, &format!("sh2_429_{tag}_{mode_tag}.png"), 960, 540, &rgba);
            }
        }
    }

    // 2. Note 9 (`cc76`): verify `OutdoorTileStreamer` demands `[76, 77]` at `(79550, -60002.5)`.
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let plan = streamer.plan(14, 79_550.05, -60_002.504);
    assert!(
        plan.desired_blocks.contains(&76) && plan.desired_blocks.contains(&77),
        "cc76 spawn must request both cc76 and cc77, got {:?}",
        plan.desired_blocks
    );
    let cc76_only_items = [pier_4k[2].as_draw_item()];
    let cc76_77_items = [pier_4k[2].as_draw_item(), pier_4k[3].as_draw_item()];
    let c76_eye = Vec3::new(76_922.65, -1512.5, -60_062.47);
    let c76_tgt = Vec3::new(79_550.05, -400.0, -60_002.5);
    configure_stage_scene(
        &ctx,
        "cc76",
        "CC",
        76,
        c76_eye,
        c76_tgt,
        55.0,
        LightingProfile::NativeEnhanced,
        FogQuality::ModernVolumetric,
        false,
    );
    ctx.render_scene_multi_map(&cc76_only_items, &[]);
    let r_single = readback_ldr_rgba(&ctx);
    ctx.render_scene_multi_map(&cc76_77_items, &[]);
    let r_preloaded = readback_ldr_rgba(&ctx);
    if let Some(ref d) = out_dir {
        save_png(d, "sh2_429_cc76_only_missing_cc77.png", 960, 540, &r_single);
        save_png(d, "sh2_429_cc76_preloaded_cc77.png", 960, 540, &r_preloaded);
    }

    // 3. Note 34 (`cc07` Rosewater Park `deai_o` distant foliage): dump cutout texture stats + renders.
    let cc07_ps2_pair = load_map_for_proof(
        &ctx,
        &resolver,
        "bg/cc/cc07.map",
        "cc07",
        WorldTextureQuality::OriginalPs2,
    );
    let cc07_4k_pair = load_map_for_proof(
        &ctx,
        &resolver,
        "bg/cc/cc07.map",
        "cc07",
        WorldTextureQuality::Ai4kMaster,
    );
    let ps2_2862 = cc07_ps2_pair
        .0
        .textures
        .get(&2862)
        .expect("cc07 retail tid=2862");
    assert_eq!((ps2_2862.width, ps2_2862.height), (512, 512));
    let ps2_2862_rgba = ps2_2862.to_rgba().expect("decode PS2 tid=2862");
    assert!(
        ps2_2862_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 0 || p[3] == 255),
        "retail cc07 tid=2862 is strictly binary 0/255 alpha cutout"
    );
    let extra_ps2: Vec<_> = ["cc08", "cc17", "cc18"]
        .into_iter()
        .map(|s| {
            load_map_for_proof(
                &ctx,
                &resolver,
                &format!("bg/cc/{s}.map"),
                s,
                WorldTextureQuality::OriginalPs2,
            )
            .1
        })
        .collect();
    let extra_4k: Vec<_> = ["cc08", "cc17", "cc18"]
        .into_iter()
        .map(|s| {
            load_map_for_proof(
                &ctx,
                &resolver,
                &format!("bg/cc/{s}.map"),
                s,
                WorldTextureQuality::Ai4kMaster,
            )
            .1
        })
        .collect();
    let c07_eye = Vec3::new(6711.367, 2868.2542, 107_473.72);
    let c07_tgt = Vec3::new(4580.87, 2200.0, 103_940.0);
    for (mode_tag, profile, fog_q, head, extras) in [
        (
            "vanilla",
            LightingProfile::Ps2Authentic,
            FogQuality::ClassicPs2,
            &cc07_ps2_pair.1,
            &extra_ps2,
        ),
        (
            "enhanced",
            LightingProfile::NativeEnhanced,
            FogQuality::ModernVolumetric,
            &cc07_4k_pair.1,
            &extra_4k,
        ),
    ] {
        let (mut fog_u, _) = configure_stage_scene(
            &ctx, "cc07", "CC", 7, c07_eye, c07_tgt, 28.0, profile, fog_q, false,
        );
        // Match `note_20261228_134438` `deai_o` cutscene fog bounds (`3000..15000 mm`).
        fog_u.set_depth_fog_bounds(
            3000.0,
            15_000.0,
            fog_u.depth_fog_params[2],
            fog_u.depth_fog_params[3],
        );
        ctx.update_fog(&fog_u);
        let mut items = vec![head.as_draw_item()];
        items.extend(extras.iter().map(|m| m.as_draw_item()));
        ctx.render_scene_multi_map(&items, &[]);
        let rgba = readback_ldr_rgba(&ctx);
        if let Some(ref d) = out_dir {
            save_png(
                d,
                &format!("sh2_429_cc07_foliage_{mode_tag}.png"),
                960,
                540,
                &rgba,
            );
        }
    }
}
