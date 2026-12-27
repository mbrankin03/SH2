//! Layer 3 & Layer 4 visual verification test for `SH2-316`:
//! - Bug 2: Real retail `bg/ap/ap34.map` (Butterfly Room, Room 202) + `pic/effect/fly1.tbn2`
//!   rendering the 5 `enSetInsect` (`sh2pc.exe` `0x0059ba66..0x0059ba6d` -> `0x004ab8c0`)
//!   `RoomInsectController` pairs (10 billboards) at `[-22800.0, -700.0, 59200.0]` (`0x008e3254`).
//! - Bug 1: Real retail `bg/ap/ap30.map` (Room 205) verifying `should_emit_raise_dust(0x17, ...)`
//!   is `false` so zero dust clouds render in Room 205.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::ai::creatures::insects::{
    APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM, ROOM_APART_E2F_BUTTERFLY_ID,
    STAGE_APART_E2F_ID,
};
use sh2_core::ai::sensory::PerceivableTarget;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::room_name::room_name_for_stage_pos;
use sh2_core::lighting::should_emit_raise_dust;
use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[test]
fn sh2_316_ap34_butterfly_room_moths_and_ap30_no_dust_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let fly_tex = loader
        .load_texture("pic/effect/fly1.tbn2")
        .expect("decode retail pic/effect/fly1.tbn2");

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

    // --- Part A: Butterfly Room (`ap34`, Room 202) with `enSetInsect` moths ---
    let (ap34_map, ap34_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap34.map", "ap34", false);
    let mut pool = CharacterLightPool::new();
    let ap_env = sh2_core::lighting::lookup_draw_env("AP", 16);

    // Camera positioned at the exact playtest report viewpoint in `ap34` looking toward the
    // `enSetInsect` home cluster `[-22800.0, -700.0, 59200.0]` (`sh2pc.exe` `0x008e3254`).
    let cam_eye = Vec3::new(-21_719.0, -834.0, 59_050.0);
    let cam_target = Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        52.0_f32.to_radians(),
        960.0 / 540.0,
        25.0,
        50_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.02, 0.02, 0.02, 1.0],
        fog_near: 3000.0,
        fog_far: 8000.0,
        density: 0.25,
        ..Default::default()
    });
    let ap34_dir = (cam_target - cam_eye).normalize();
    let mut ap34_spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap_env,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye,
            actor_pos: cam_target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ap34_spot.position = [cam_eye.x, cam_eye.y, cam_eye.z, 1.0];
    ap34_spot.direction_inner = [ap34_dir.x, ap34_dir.y, ap34_dir.z, 0.88];
    ap34_spot.color_outer = [1.3, 1.25, 1.15, 0.55];
    ap34_spot.fill_and_range[1] = 8500.0;
    ctx.update_spotlight(&ap34_spot);

    // Baseline frame without insects.
    ctx.update_billboard_fx_batches(&[], &[]);
    ctx.render_scene(Some(&ap34_map), Some(&ap34_bgs), &[]);
    let ap34_baseline = readback_ldr_rgba8(&ctx);

    // Spawn authentic `EvRoomInit` moths via `EnemyAiManager::apply_room_init_insects(7, 0x16)`
    // and step 30 frames (`0.5s`) with James's flashlight on so they orbit in front of the camera.
    let mut ai = AiSubsystem::default();
    ai.apply_room_init_insects(STAGE_APART_E2F_ID, ROOM_APART_E2F_BUTTERFLY_ID);
    assert_eq!(ai.enemies.len(), APART_E2F_INSECT_COUNT);

    let player_target = PerceivableTarget::new(
        Vec3::new(-21_719.0, -5.0, 59_050.0),
        -72.0_f32.to_radians(),
        true,
        false,
    );
    for _ in 0..30 {
        for enemy in &mut ai.enemies {
            if let ActiveEnemy::RoomInsect(ref mut ctrl) = enemy.controller {
                ctrl.update(&player_target, None, false, 1.0 / 60.0);
            }
        }
    }

    let mut insect_quads = Vec::with_capacity(APART_E2F_INSECT_COUNT * 2);
    for enemy in &ai.enemies {
        if let ActiveEnemy::RoomInsect(ref ctrl) = enemy.controller {
            insect_quads.extend_from_slice(&GpuFxQuad::from_room_insect_pair(ctrl));
        }
    }
    assert_eq!(insect_quads.len(), APART_E2F_INSECT_COUNT * 2);

    ctx.update_billboard_fx_batches(&[], &[(FxTextureSlot::Insect, &insect_quads)]);
    ctx.render_scene(Some(&ap34_map), Some(&ap34_bgs), &[]);
    let ap34_with_moths = readback_ldr_rgba8(&ctx);

    let moth_diff_pixels = ap34_baseline
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ap34_with_moths.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            (i16::from(a[0]) - i16::from(b[0])).abs()
                + (i16::from(a[1]) - i16::from(b[1])).abs()
                + (i16::from(a[2]) - i16::from(b[2])).abs()
                > 10
        })
        .count();
    assert!(
        moth_diff_pixels > 50,
        "ap34 flying moths must visibly render onto the Butterfly Room scene (diff_px={moth_diff_pixels})"
    );

    // --- Part B: Room 205 (`ap30`) confirming raise dust is suppressed ---
    let ap30_room = room_name_for_stage_pos(STAGE_APART_E2F_ID, [-20_708.0, 0.0, 21_890.0]);
    assert_eq!(ap30_room, 0x17);
    assert!(!should_emit_raise_dust(ap30_room, 0.0, false));

    let (ap30_map, ap30_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap30.map", "ap30", false);
    let ap30_eye = Vec3::new(-20_348.0, -651.0, 19_288.0);
    let ap30_target = Vec3::new(-20_708.0, -400.0, 21_890.0);
    let ap30_view = glam::Mat4::look_at_rh(ap30_eye, ap30_target, Vec3::NEG_Y);
    ctx.update_camera(proj * ap30_view, proj.inverse(), ap30_eye);
    let ap30_dir = (ap30_target - ap30_eye).normalize();
    let mut ap30_spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap_env,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: ap30_eye,
            actor_pos: ap30_target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ap30_spot.position = [ap30_eye.x, ap30_eye.y, ap30_eye.z, 1.0];
    ap30_spot.direction_inner = [ap30_dir.x, ap30_dir.y, ap30_dir.z, 0.88];
    ap30_spot.color_outer = [1.3, 1.25, 1.15, 0.55];
    ap30_spot.fill_and_range[1] = 8500.0;
    ctx.update_spotlight(&ap30_spot);
    ctx.update_billboard_fx_batches(&[], &[]);
    ctx.render_scene(Some(&ap30_map), Some(&ap30_bgs), &[]);
    let ap30_clean = readback_ldr_rgba8(&ctx);

    if let Ok(out_dir) = std::env::var("SH2_316_PROOF_DIR") {
        let dir = PathBuf::from(out_dir);
        save_png_rgba(
            &dir.join("sh2_316_ap34_moths_visible.png"),
            960,
            540,
            &ap34_with_moths,
        );
        save_png_rgba(&dir.join("sh2_316_ap30_no_dust.png"), 960, 540, &ap30_clean);
    }
}
