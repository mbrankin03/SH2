//! Layer 3 & Layer 4 verification test for `SH2-102`:
//! - Real retail `data/pic/effect/fly1.tbn2` decoding and `BillboardFxPipeline` (`FxTextureSlot::Insect`)
//!   swarm rendering (`en_insect.c` `enEfctDrawInsect` `0x0014f440` + `en_fly.c`).
//! - Pre-fog subtle grime Contact GTAO (`native-upgrade`, `ContactGtaoPipeline`) OFF vs ON
//!   visual and quantitative parity in the Opening Restroom (`er01.map`).

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::ai::creatures::insects::{AmbientFlyController, RoomInsectController};
use sh2_core::ai::sensory::PerceivableTarget;
use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[test]
fn sh2_102_fly1_insect_swarm_and_contact_gtao_parity() {
    let Some(root) = game_root() else {
        return;
    };

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // 1. Decode authentic retail `data/pic/effect/fly1.tbn2` (`enEfctSetInsectTex` `0x0014fa30`).
    let fly_tex = loader
        .load_texture("pic/effect/fly1.tbn2")
        .expect("decode retail pic/effect/fly1.tbn2");
    assert!(
        fly_tex.width >= 32 && fly_tex.height >= 32,
        "fly1.tbn2 must be a valid 2x2 sprite sheet, got {}x{}",
        fly_tex.width,
        fly_tex.height
    );
    let opaque_alpha_pixels = fly_tex
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 32)
        .count();
    assert!(
        opaque_alpha_pixels > 64,
        "fly1.tbn2 must contain visible alpha pixels (got {opaque_alpha_pixels})"
    );

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_room_clear_color(false, None);
    ctx.upload_billboard_fx_texture(
        FxTextureSlot::Insect,
        &fly_tex.rgba,
        fly_tex.width as u32,
        fly_tex.height as u32,
    );

    let (gpu_map, map_tex_bgs) =
        upload_map_for_tier(&ctx, &loader, "bg/er/er01.map", "er01", false);
    let er01_env = sh2_core::lighting::lookup_draw_env("ER", 1).expect("er01 draw env");
    let mut pool = CharacterLightPool::new();

    // Indoor restroom overview looking across stalls, sinks, baseboards, and floor corners.
    let cam_eye = Vec3::new(-19_350.0, -1_420.0, 20_250.0);
    let cam_target = Vec3::new(-18_250.0, -1_020.0, 18_350.0);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        48.0_f32.to_radians(),
        960.0 / 540.0,
        25.0,
        50_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(er01_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.1,
            is_dark_room: false,
            cam_eye,
            actor_pos: cam_target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);

    // 2. Render baseline Vanilla PS2 frame (Contact GTAO OFF, no insects).
    assert!(
        !ctx.is_contact_gtao_enabled(),
        "Contact GTAO must default to false for strict Vanilla PS2"
    );
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    let gtao_off_rgba = readback_ldr_rgba8(&ctx);
    let luma_off = mean_luma(&gtao_off_rgba);
    assert!(
        luma_off > 15.0,
        "er01 baseline frame must be visibly lit (mean_luma={luma_off})"
    );

    // 3. Render Native Enhanced frame (Contact GTAO ON, exact same camera/room/lighting).
    ctx.set_contact_gtao_enabled(true);
    assert!(ctx.is_contact_gtao_enabled());
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    let gtao_on_rgba = readback_ldr_rgba8(&ctx);
    let luma_on = mean_luma(&gtao_on_rgba);

    let darkened_pixels = gtao_off_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(gtao_on_rgba.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            let la = 0.299 * f32::from(a[0]) + 0.587 * f32::from(a[1]) + 0.114 * f32::from(a[2]);
            let lb = 0.299 * f32::from(b[0]) + 0.587 * f32::from(b[1]) + 0.114 * f32::from(b[2]);
            la - lb > 1.5
        })
        .count();
    let rel_drop = (luma_off - luma_on) / luma_off.max(1.0);
    assert!(
        luma_on < luma_off && darkened_pixels > 1_000,
        "Contact GTAO ON must darken crevices (luma_off={luma_off:.2}, luma_on={luma_on:.2}, darkened_px={darkened_pixels})"
    );
    assert!(
        rel_drop > 0.002 && rel_drop < 0.20,
        "Contact GTAO must remain subtle (rel_drop={:.3}, luma_off={luma_off:.2}, luma_on={luma_on:.2})",
        rel_drop
    );

    // 4. Spawn 1:1 `RoomInsectController` (`en_insect.c`) + `AmbientFlyController` (`en_fly.c`)
    //    swarm in front of camera and render with real `fly1.tbn2` (`enEfctDrawInsect` `0x0014f440`).
    ctx.set_contact_gtao_enabled(false);
    let target = PerceivableTarget::new(cam_target, 0.0, false, false);
    let swarm_center = cam_eye.lerp(cam_target, 0.42);
    let mut insects: Vec<RoomInsectController> = (0..12u32)
        .map(|i| {
            let angle = (i as f32) * (std::f32::consts::TAU / 12.0);
            let r = 120.0 + (i % 3) as f32 * 70.0;
            let y_off = ((i as f32) - 5.5) * 32.0;
            let pos = swarm_center + Vec3::new(angle.cos() * r, y_off, angle.sin() * r);
            RoomInsectController::new_ambient_stay(100 + i, pos, angle)
        })
        .collect();
    let mut flies: Vec<AmbientFlyController> = (0..4u32)
        .map(|i| {
            let pos =
                swarm_center + Vec3::new((i as f32 - 1.5) * 90.0, -60.0 + (i as f32) * 35.0, 0.0);
            AmbientFlyController::new(pos, (i as f32) * 0.9)
        })
        .collect();

    for step in 0..10 {
        for bug in &mut insects {
            bug.update(&target, None, false, 1.0 / 60.0);
        }
        for fly in &mut flies {
            let sway = if step % 2 == 0 { 8.0 } else { -8.0 };
            fly.update(sway, 0.015, 1.0 / 60.0);
        }
    }

    let mut insect_quads = Vec::with_capacity(insects.len() * 2 + flies.len());
    for bug in &insects {
        insect_quads.extend_from_slice(&GpuFxQuad::from_room_insect_pair(bug));
    }
    for fly in &flies {
        insect_quads.push(GpuFxQuad::from_ambient_fly(fly));
    }
    ctx.update_billboard_fx_batches(&[], &[(FxTextureSlot::Insect, &insect_quads)]);
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    let swarm_rgba = readback_ldr_rgba8(&ctx);

    let insect_diff_pixels = gtao_off_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(swarm_rgba.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            (i16::from(a[0]) - i16::from(b[0])).abs()
                + (i16::from(a[1]) - i16::from(b[1])).abs()
                + (i16::from(a[2]) - i16::from(b[2])).abs()
                > 12
        })
        .count();
    assert!(
        insect_diff_pixels > 200,
        "fly1.tbn2 insect swarm must visibly render onto the scene (diff_px={insect_diff_pixels})"
    );

    if let Ok(out_dir) = std::env::var("SH2_102_PROOF_DIR") {
        let dir = PathBuf::from(out_dir);
        save_png_rgba(
            &dir.join("sh2_102_gtao_off_vanilla.png"),
            960,
            540,
            &gtao_off_rgba,
        );
        save_png_rgba(
            &dir.join("sh2_102_gtao_on_native.png"),
            960,
            540,
            &gtao_on_rgba,
        );
        save_png_rgba(
            &dir.join("sh2_102_insects_fly1_swarm.png"),
            960,
            540,
            &swarm_rgba,
        );
    }
}
