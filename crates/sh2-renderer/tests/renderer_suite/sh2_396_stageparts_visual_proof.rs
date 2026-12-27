//! Layer 4 offscreen visual proof test for SH2-396:
//! Renders retail `.map` rooms (`ps109.map` Stage 36 Labyrinth Hangman `0x6d`, `ps125.map`
//! Stage 34 Labyrinth `0x7d`) before and after story flags toggle `SetDispOnOffMask` variants.

use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_core::events::stageparts::{stageparts_tick, StagePartsContext, StagePartsState};
use sh2_core::events::EventFlags;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuMap, MapDrawItem, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

fn build_map_bgs(ctx: &RenderContext, map: &MapFile, tag: &str) -> Vec<Arc<wgpu::BindGroup>> {
    map.materials
        .iter()
        .enumerate()
        .map(|(i, mat)| {
            if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
                if let Ok(rgba) = tex.to_rgba() {
                    return ctx.create_texture_bind_group(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        Some(&format!("{tag}_mat_{i}")),
                    );
                }
            }
            Arc::clone(&ctx.default_texture_bind_group)
        })
        .collect()
}

fn variant_bounds(map: &MapFile) -> (glam::Vec3, glam::Vec3) {
    let mut mn = glam::Vec3::splat(f32::INFINITY);
    let mut mx = glam::Vec3::splat(f32::NEG_INFINITY);
    for b in &map.batches {
        if (b.geo_id & 0xff) > 0 {
            mn = mn.min(glam::Vec3::from_array(b.bounds_min));
            mx = mx.max(glam::Vec3::from_array(b.bounds_max));
        }
    }
    if !mn.is_finite() {
        for b in &map.batches {
            mn = mn.min(glam::Vec3::from_array(b.bounds_min));
            mx = mx.max(glam::Vec3::from_array(b.bounds_max));
        }
    }
    (mn, mx)
}

fn mean_abs_diff(a: &[u8], b: &[u8]) -> f32 {
    let sum: f64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| f64::from(x.abs_diff(y)))
        .sum();
    (sum / a.len().max(1) as f64) as f32
}

fn render_map_state(
    ctx: &mut RenderContext,
    gpu: &mut GpuMap,
    bgs: &[Arc<wgpu::BindGroup>],
    eye: glam::Vec3,
    target: glam::Vec3,
    room_no: u16,
    vis: sh2_core::events::stageparts::MapPartVisibilityFilter,
) -> (usize, Vec<u8>) {
    gpu.set_visibility_filter(Some(vis.clone()));
    let vis_count = gpu.visible_batch_count();
    ctx.set_map_visibility_filter(Some(vis));

    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        58.0_f32.to_radians(),
        640.0 / 360.0,
        25.0,
        120_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), eye);

    let draw_env = sh2_core::lighting::lookup_draw_env("PS", room_no);
    let mut pool = CharacterLightPool::new();
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.2,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);
    ctx.render_scene_multi_map(&[MapDrawItem::new(gpu, Some(bgs))], &[]);
    (vis_count, readback_ldr_rgba8(ctx))
}

#[test]
fn sh2_396_stageparts_labyrinth_ps109_and_ps125_visual_proof() {
    let Some(root) = game_root() else {
        eprintln!("Skipping SH2-396 visual proof: retail assets not found.");
        return;
    };
    let out_dir = std::env::var_os("SH2_VISUAL_PROOF_DIR").map(PathBuf::from);
    let mut ctx = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        ..Default::default()
    })
    .expect("headless wgpu");
    let mut sp = StagePartsState::default();

    // 1. Stage 36 Labyrinth North Hangman (`ps109.map`, room 0x8b -> target 0x6d = 109)
    let ps109_bytes = std::fs::read(root.join("data/bg/ps/ps109.map")).expect("read ps109.map");
    let ps109_map = parse_map(&ps109_bytes, "ps109").expect("parse ps109.map");
    let ps109_bgs = build_map_bgs(&ctx, &ps109_map, "ps109");
    let mut ps109_gpu = GpuMap::from_map_with_room_id(&ctx.device, &ps109_map, 0x6d);
    let (mn, mx) = variant_bounds(&ps109_map);
    let center = (mn + mx) * 0.5;
    let eye = glam::Vec3::new(center.x, center.y - 350.0, center.z + 1100.0);
    eprintln!("ps109 variant bounds: min={mn:?} max={mx:?} center={center:?} eye={eye:?}");

    let mut flags = EventFlags::new();
    let vis_before = stageparts_tick(
        &mut sp,
        &StagePartsContext {
            stage_id: 36,
            room_id: 0x8b,
            player_y_mm: 0.0,
            player_pos_xz: [0.0, 0.0],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 0.0,
            flags: &flags,
            has_blue_gem: false,
            enable_sh2ee_fixes: false,
        },
    )
    .visibility;
    let (cnt_before, rgba_before) = render_map_state(
        &mut ctx,
        &mut ps109_gpu,
        &ps109_bgs,
        eye,
        center,
        109,
        vis_before,
    );

    for f in 343..=348 {
        flags.set(f, true);
    }
    let vis_after = stageparts_tick(
        &mut sp,
        &StagePartsContext {
            stage_id: 36,
            room_id: 0x8b,
            player_y_mm: 0.0,
            player_pos_xz: [0.0, 0.0],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 0.0,
            flags: &flags,
            has_blue_gem: false,
            enable_sh2ee_fixes: false,
        },
    )
    .visibility;
    let (cnt_after, rgba_after) = render_map_state(
        &mut ctx,
        &mut ps109_gpu,
        &ps109_bgs,
        eye,
        center,
        109,
        vis_after,
    );

    let diff109 = mean_abs_diff(&rgba_before, &rgba_after);
    eprintln!(
        "ps109: cnt {cnt_before} -> {cnt_after}, luma {:.2} -> {:.2}, diff={diff109:.3}",
        mean_luma(&rgba_before),
        mean_luma(&rgba_after)
    );
    if let Some(ref dir) = out_dir {
        save_png_rgba(
            &dir.join("sh2_396_ps109_hangman_before.png"),
            640,
            360,
            &rgba_before,
        );
        save_png_rgba(
            &dir.join("sh2_396_ps109_hangman_after.png"),
            640,
            360,
            &rgba_after,
        );
    }
    assert!(mean_luma(&rgba_before) > 2.0 && mean_luma(&rgba_after) > 2.0);
    assert!(
        cnt_after > cnt_before,
        "Hangman flags 343..=348 must enable variant batches in ps109.map ({cnt_before} -> {cnt_after})"
    );
    assert!(
        diff109 > 0.05,
        "Hangman SetDispOnOffMask toggle must visibly change ps109.map render (diff={diff109:.4})"
    );

    // 2. Stage 34 Labyrinth West (`ps125.map`, room 0x84 -> target 0x7d = 125, Flag 330)
    let ps125_bytes = std::fs::read(root.join("data/bg/ps/ps125.map")).expect("read ps125.map");
    let ps125_map = parse_map(&ps125_bytes, "ps125").expect("parse ps125.map");
    let ps125_bgs = build_map_bgs(&ctx, &ps125_map, "ps125");
    let mut ps125_gpu = GpuMap::from_map_with_room_id(&ctx.device, &ps125_map, 0x7d);
    let (mn2, mx2) = variant_bounds(&ps125_map);
    let c2 = (mn2 + mx2) * 0.5;
    let eye2 = glam::Vec3::new(c2.x - 1200.0, c2.y - 400.0, c2.z + 1200.0);

    let mut flags34 = EventFlags::new();
    let vis34_a = stageparts_tick(
        &mut sp,
        &StagePartsContext {
            stage_id: 34,
            room_id: 0x84,
            player_y_mm: 0.0,
            player_pos_xz: [0.0, 0.0],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 0.0,
            flags: &flags34,
            has_blue_gem: false,
            enable_sh2ee_fixes: false,
        },
    )
    .visibility;
    let (_, rgba34_a) =
        render_map_state(&mut ctx, &mut ps125_gpu, &ps125_bgs, eye2, c2, 125, vis34_a);

    flags34.set(330, true);
    let vis34_b = stageparts_tick(
        &mut sp,
        &StagePartsContext {
            stage_id: 34,
            room_id: 0x84,
            player_y_mm: 0.0,
            player_pos_xz: [0.0, 0.0],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 0.0,
            flags: &flags34,
            has_blue_gem: false,
            enable_sh2ee_fixes: false,
        },
    )
    .visibility;
    let (_, rgba34_b) =
        render_map_state(&mut ctx, &mut ps125_gpu, &ps125_bgs, eye2, c2, 125, vis34_b);

    assert!(mean_luma(&rgba34_a) > 2.0 && mean_luma(&rgba34_b) > 2.0);
    let diff125 = mean_abs_diff(&rgba34_a, &rgba34_b);
    assert!(
        diff125 > 0.05,
        "Flag 330 SetDispOnOffMask toggle must visibly change ps125.map render (diff={diff125:.4})"
    );
    if let Some(ref dir) = out_dir {
        save_png_rgba(
            &dir.join("sh2_396_ps125_flag330_off.png"),
            640,
            360,
            &rgba34_a,
        );
        save_png_rgba(
            &dir.join("sh2_396_ps125_flag330_on.png"),
            640,
            360,
            &rgba34_b,
        );
    }
}
