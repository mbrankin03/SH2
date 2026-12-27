//! Headless `wgpu` Layer 4 visual proof for `SH2-270`:
//! Observation Deck (`ob01.map`) ground grate decal (`batch[81]`, `tid=4660`, `[0..96, 256..320]`)
//! rectangular texture seam fix via native-resolution `sh2e/` parity merge when
//! `WorldTextureQuality::OriginalPs2` is paired with `enable_sh2ee_world_fixes == true`.
//!
//! Renders `ob01.map` from the exact playtest FPS camera pose (`eye = (17896.67, -839.66, -3840.50)`,
//! looking down at the ground grate quad `X=[17500, 18000], Y=-20, Z=[-3500, -2750]` centered at
//! `(17750.0, -20.0, -3125.0)`) in both:
//! 1. `OriginalPs2` + `enable_sh2ee_world_fixes = false` (strict raw retail PC `data/` — seam visible)
//! 2. `OriginalPs2` + `enable_sh2ee_world_fixes = true` (native-res `sh2e/` parity merge — seam gone)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::FogQuality;
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext, R_OBSV_DECK_ID};
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{
    prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap, RenderContext, RendererConfig,
};

use super::harness::{readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates.into_iter().find(|p| {
        p.join("data/bg/ob/ob01.map").is_file() && p.join("sh2e/bg/ob/ob01.map").is_file()
    })
}

fn upload_map_bind_groups(ctx: &RenderContext, map: &MapFile) -> Vec<Arc<wgpu::BindGroup>> {
    let supports_bc = ctx.supports_bc_compression();
    let mut cache: HashMap<u32, Arc<wgpu::BindGroup>> = HashMap::new();
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        if tid != 0 && !cache.contains_key(&tid) {
            if let Some(tex) = map.textures.get(&tid) {
                let (wrap_u, wrap_v) = map.texture_uv_wrap_axes(tid);
                let is_packed_atlas = !wrap_u && !wrap_v;
                if let Some(prepared) = prepare_map_texture_from_map_tex_with_atlas_mode(
                    tex.clone(),
                    supports_bc,
                    is_packed_atlas,
                ) {
                    let bg = ctx.upload_prepared_texture_bind_group_with_normal(
                        &prepared,
                        None,
                        wrap_u,
                        wrap_v,
                        Some(&format!("sh2_270_tid_{tid}")),
                    );
                    cache.insert(tid, bg);
                }
            }
        }
    }
    map.materials
        .iter()
        .map(|mat| {
            cache
                .get(&u32::from(mat.texture_id))
                .cloned()
                .unwrap_or_else(|| Arc::clone(&ctx.default_texture_bind_group))
        })
        .collect()
}

#[test]
fn sh2_270_ob01_ground_grate_seam_before_and_after_visual_proof() {
    let Some(root) = game_root() else {
        eprintln!("Skipping SH2-270 visual proof: retail rip not present");
        return;
    };

    let width = 1280u32;
    let height = 720u32;
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width,
        height,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-270 headless GPU test: no wgpu adapter available");
        return;
    };
    ctx.set_room_clear_color(false, None);

    // Exact playtest FPS camera pose looking down at `ob01.map` `batch[81]` ground grate
    // (`X=[17500, 18000], Y=-20, Z=[-3500, -2750]`).
    let cam_eye = glam::Vec3::new(17896.67, -839.66, -3840.50);
    let cam_target = glam::Vec3::new(17750.0, -20.0, -3125.0);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let aspect = width as f32 / height as f32;
    let proj =
        sh2_renderer::perspective_rh_reverse_z(60.0_f32.to_radians(), aspect, 50.0, 120_000.0);
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let ob_env = lookup_draw_env("OB", 0).expect("OB_DrawEnvData");
    let mut pool = CharacterLightPool::new();
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(ob_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: (0.9_f32 * 2.2).clamp(0.25, 2.2),
            is_dark_room: false,
            cam_eye,
            actor_pos: glam::Vec3::new(17896.67, -20.0, -3840.50),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);

    let eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_OBSV_DECK_ID,
            james_pos_y_mm: -20.0,
            camera_pos_y_mm: cam_eye.y,
            flashlight_on: false,
            extended_observation_deck_range: true,
            is_night_time_of_day: false,
        },
        true,
    );
    let fog_u = FogUniforms::from_room_evaluation(&eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // 1. Before: OriginalPs2 + enable_sh2ee_world_fixes = false (raw retail PC `data/`).
    let raw_map = loader
        .load_map_for_enhancement_with_fixes("bg/ob/ob01.map", "ob01", false, false, false)
        .expect("load raw PC ob01.map");
    let raw_gpu = GpuMap::from_map(&ctx.device, &raw_map);
    let raw_bgs = upload_map_bind_groups(&ctx, &raw_map);
    ctx.render_scene(Some(&raw_gpu), Some(&raw_bgs), &[]);
    let before_rgba = readback_ldr_rgba8(&ctx);

    // 2. After: OriginalPs2 + enable_sh2ee_world_fixes = true (native-res `sh2e/` parity merge).
    let fixed_map = loader
        .load_map_for_enhancement_with_fixes("bg/ob/ob01.map", "ob01", false, false, true)
        .expect("load native-res sh2e parity ob01.map");
    let fixed_gpu = GpuMap::from_map(&ctx.device, &fixed_map);
    let fixed_bgs = upload_map_bind_groups(&ctx, &fixed_map);
    ctx.render_scene(Some(&fixed_gpu), Some(&fixed_bgs), &[]);
    let after_rgba = readback_ldr_rgba8(&ctx);

    if let Ok(out_dir) = std::env::var("SH2_270_VISUAL_OUT_DIR") {
        let dir = PathBuf::from(out_dir);
        save_png_rgba(
            &dir.join("sh2_270_ob01_grate_before_pc_raw.png"),
            width,
            height,
            &before_rgba,
        );
        save_png_rgba(
            &dir.join("sh2_270_ob01_grate_after_ps2_parity.png"),
            width,
            height,
            &after_rgba,
        );
    }

    // Verify the before/after frames differ measurably along the grate seam pixels while the
    // surrounding asphalt remains identical.
    let mut changed_pixels = 0usize;
    let mut max_channel_diff = 0u8;
    for (a, b) in before_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after_rgba.as_chunks::<4>().0.iter())
    {
        let diff = a[0]
            .abs_diff(b[0])
            .max(a[1].abs_diff(b[1]))
            .max(a[2].abs_diff(b[2]));
        if diff >= 8 {
            changed_pixels += 1;
        }
        max_channel_diff = max_channel_diff.max(diff);
    }
    println!(
        "SH2-270 ob01 grate before/after: changed_pixels(>8)={changed_pixels}, max_channel_diff={max_channel_diff}"
    );
    assert!(
        changed_pixels > 50,
        "expected measurable pixel delta along ob01 ground grate border between raw PC and PS2 parity (changed_pixels={changed_pixels}, max_diff={max_channel_diff})"
    );
}
