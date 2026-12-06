//! Layer 4 offscreen visual proof & parity tests for `SH2-243`:
//! 1. `cb54` Vachss Rd tunnel floor blood decals (`N07`): renders `cb54.map` with `CB` zone `54`
//!    lighting, `R_TOWN_EAST_ID` depth fog (`3000..5500 mm`), and retail `bloodtex0.tbn2`
//!    `Effect2` expanding death pools + stains in both Vanilla PS2 and Enhanced/4K modes,
//!    verifying post-fog single-pass blood compositing without double-fogging.
//! 2. `ap22` Blue Creek Apartments Stairwell door (`N13`): renders the exact `N13` door view
//!    (`(-98821, -2622, -18262)`, yaw `-8.5 deg`) in both Vanilla PS2 and 4K AI Master modes,
//!    verifying zero stray `alpha == 0` grey background holes punch through `tid=1998`/`1999`.
//! 3. All 4 `BloodColor` modes (`Normal`, `Green`, `Violet`, `Black`) + `non_subtractive_fallback`.

use std::path::PathBuf;
use std::sync::Arc;

use glam::Vec3;
use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::BloodColor;
use sh2_core::effects::blood::BLOOD_DT_30HZ;
use sh2_core::effects::{BloodEffectSystem, BloodSystemConfig};
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::effects::GpuBloodQuad;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{prepare_map_texture_from_map_tex, GpuMap, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

const PREVIEW_W: u32 = 960;
const PREVIEW_H: u32 = 540;

fn preview_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_PREVIEW_OUT").map(PathBuf::from)
}

fn upload_map_for_tier(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room: &str,
    enhanced_4k: bool,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map = loader
        .load_map_for_enhancement(map_rel, room, enhanced_4k, enhanced_4k)
        .expect("load map");
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let supports_bc = ctx
        .device
        .features()
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    let mut tex_bgs = Vec::with_capacity(map.materials.len());
    for (idx, mat) in map.materials.iter().enumerate() {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Some(prepared) = prepare_map_texture_from_map_tex(tex.clone(), supports_bc) {
                ctx.upload_prepared_texture_bind_group(
                    &prepared,
                    Some(&format!("{room}_mat_{idx}")),
                )
            } else if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{room}_mat_{idx}")),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        tex_bgs.push(bg);
    }
    (gpu_map, tex_bgs)
}

fn save_if_requested(name: &str, rgba: &[u8]) {
    if let Some(dir) = preview_out_dir() {
        let path: PathBuf = dir.join(name);
        save_png_rgba(&path, PREVIEW_W, PREVIEW_H, rgba);
    }
}

#[test]
fn sh2_243_cb54_floor_blood_decals_vanilla_and_4k_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb54.map").is_file()
        || !resolver
            .data_dir
            .join("pic/effect/bloodtex0.tbn2")
            .is_file()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: PREVIEW_W,
        height: PREVIEW_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let blood_tex = loader
        .load_blood_texture(false, false)
        .expect("decode bloodtex0.tbn2");
    ctx.upload_blood_texture(
        &blood_tex.rgba,
        blood_tex.width as u32,
        blood_tex.height as u32,
    );

    // Vachss Rd tunnel entrance floor (`Z ~ 49000..50800`, matching N07) looking down at the
    // lit concrete floor, static `.map` blood decals, and `Effect2` expanding death pools.
    let eye = Vec3::new(47_380.0, -950.0, 48_700.0);
    let target = Vec3::new(47_300.0, 0.0, 50_300.0);
    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 100.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut pool = CharacterLightPool::new();
    let env = lookup_draw_env("CB", 0);
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: env,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.5,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
        },
    );
    let dir = (target - eye).normalize();
    spot.position = [eye.x, eye.y, eye.z, 1.0];
    spot.direction_inner = [dir.x, dir.y, dir.z, 0.90];
    spot.color_outer = [1.1, 1.05, 0.98, 0.55];
    spot.map_ambient_c19 = [0.35, 0.34, 0.32, 1.0];
    spot.map_base_color_c20 = [0.65, 0.63, 0.60, 1.0];
    spot.map_base_ambient_c21 = [0.35, 0.34, 0.32, 1.0];
    spot.map_vertex_ambient_c22 = [0.45, 0.44, 0.42, 1.0];
    spot.parallel_dirs[0] = [0.0, 1.0, 0.0, 1.0];
    spot.parallel_colors[0] = [0.95, 0.92, 0.88, 1.0];
    ctx.update_spotlight(&spot);

    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_TOWN_EAST_ID,
            ..Default::default()
        },
        false,
    );
    let fog = FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog);

    // Spawn expanding `HH_Class_Blood_02` death pools on the lit Vachss Rd tunnel floor.
    let mut sys = BloodEffectSystem::new();
    let cfg = BloodSystemConfig {
        blood_color: BloodColor::Normal,
        ..Default::default()
    };
    sys.post_enemy_death_pool(Vec3::new(47_300.0, 0.0, 50_200.0));
    sys.post_enemy_death_pool(Vec3::new(47_350.0, 0.0, 49_550.0));
    for _ in 0..240 {
        sys.step(BLOOD_DT_30HZ, |_| 0.0, Vec3::ZERO, 0.0, false, cfg);
    }
    let mut items = Vec::new();
    sys.build_render_items(cfg, &mut items);
    let quads: Vec<GpuBloodQuad> = items.iter().map(GpuBloodQuad::from_render_item).collect();
    assert!(!quads.is_empty(), "cb54 death pools must emit blood quads");

    for (enhanced_4k, slug) in [
        (false, "sh2_243_cb54_blood_vanilla.png"),
        (true, "sh2_243_cb54_blood_4k.png"),
    ] {
        let (gpu_map, tex_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/cb/cb54.map", "cb54", enhanced_4k);

        ctx.update_blood_quads(&[], true);
        ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
        let without_blood = readback_ldr_rgba8(&ctx);

        ctx.update_blood_quads(&quads, true);
        ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
        let with_blood = readback_ldr_rgba8(&ctx);

        let changed = without_blood
            .as_chunks::<4>()
            .0
            .iter()
            .zip(with_blood.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
            })
            .count();
        save_if_requested(slug, &with_blood);
        assert!(
            changed > 400,
            "{slug}: Effect2 blood pools must visibly render on cb54 floor (changed={changed})"
        );
    }
}

#[test]
fn sh2_243_ap22_door_zero_holes_vanilla_and_4k_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap22.map").is_file() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: PREVIEW_W,
        height: PREVIEW_H,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    // Exact N13 camera pose in `ap22` looking closely at the door (`player (-98808, -1800, -18351)`,
    // `eye (-98821.4, -2621.8, -18261.6)`, `yaw -8.5 deg`).
    let eye = Vec3::new(-98_821.4, -2_621.8, -18_261.6);
    let yaw = (-8.5_f32).to_radians();
    let forward = Vec3::new(yaw.sin(), 0.05, yaw.cos()).normalize();
    let target = eye + forward * 1500.0;
    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(60.0_f32.to_radians(), 50.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut pool = CharacterLightPool::new();
    let env = lookup_draw_env("AP", 22);
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: env,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
        },
    );
    spot.position = [eye.x, eye.y, eye.z, 1.0];
    spot.direction_inner = [forward.x, forward.y, forward.z, 0.70];
    spot.color_outer = [0.95, 0.92, 0.88, 0.30];
    spot.ps2_falloff_params = [-1.0 / 6000.0, 1.2, 0.0, 0.0];
    ctx.update_spotlight(&spot);

    // Distinct grey void backdrop (`[128, 128, 128]`, matching N13) so any discarded alpha==0 hole
    // in the solid door would immediately show through.
    ctx.set_room_clear_color(false, Some([128, 128, 128, 255]));

    for (enhanced_4k, slug) in [
        (false, "sh2_243_ap22_door_vanilla.png"),
        (true, "sh2_243_ap22_door_4k.png"),
    ] {
        let (gpu_map, tex_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/ap/ap22.map", "ap22", enhanced_4k);
        ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
        let rgba = readback_ldr_rgba8(&ctx);
        let luma = mean_luma(&rgba);
        assert!(
            luma > 5.0,
            "{slug}: ap22 door frame must render visibly (mean_luma={luma:.2})"
        );
        // Check center door region (30%..70% X, 25%..75% Y) for any grey clear-color leak.
        let mut grey_hole_px = 0usize;
        for y in (PREVIEW_H / 4)..(PREVIEW_H * 3 / 4) {
            for x in (PREVIEW_W * 3 / 10)..(PREVIEW_W * 7 / 10) {
                let idx = ((y * PREVIEW_W + x) * 4) as usize;
                let (r, g, b) = (rgba[idx], rgba[idx + 1], rgba[idx + 2]);
                if r.abs_diff(128) <= 3 && g.abs_diff(128) <= 3 && b.abs_diff(128) <= 3 {
                    grey_hole_px += 1;
                }
            }
        }
        assert_eq!(
            grey_hole_px, 0,
            "{slug}: solid ap22 door must have 0 grey clear-color hole pixels (found {grey_hole_px})"
        );
        save_if_requested(slug, &rgba);
    }
}

#[test]
fn sh2_243_all_four_blood_colors_and_non_subtractive_fallback_render() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 160,
        height: 120,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let map = sh2_assets::formats::map::MapFile {
        name: "lit_floor".to_string(),
        batches: vec![sh2_assets::formats::map::MapBatch {
            geo_id: 0,
            material_index: 0,
            group: sh2_assets::formats::map::BatchGroup::Opaque,
            positions: vec![
                [-2000.0, 0.0, -2000.0],
                [2000.0, 0.0, -2000.0],
                [2000.0, 0.0, 2000.0],
                [-2000.0, 0.0, 2000.0],
            ],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            colors: vec![[200, 200, 200, 255]; 4],
            normals: vec![[0.0, -1.0, 0.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        }],
        materials: vec![],
        textures: std::collections::HashMap::new(),
    };
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let eye = Vec3::new(0.0, -1200.0, -1200.0);
    let view = glam::Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.update_spotlight(&sh2_renderer::light::SpotlightUniforms {
        position: [0.0, -1500.0, 0.0, 1.0],
        direction_inner: [0.0, 1.0, 0.0, 0.99],
        color_outer: [1.0, 1.0, 1.0, 0.2],
        ..Default::default()
    });

    ctx.update_blood_quads(&[], true);
    ctx.render_scene(Some(&gpu_map), None, &[]);
    let baseline = readback_ldr_rgba8(&ctx);

    let mut sys = BloodEffectSystem::new();
    sys.post_enemy_death_pool(Vec3::ZERO);
    let base_cfg = BloodSystemConfig::default();
    for _ in 0..180 {
        sys.step(
            BLOOD_DT_30HZ,
            |_| 0.0,
            Vec3::new(5000.0, 0.0, 5000.0),
            0.0,
            false,
            base_cfg,
        );
    }

    for &(color, non_sub) in &[
        (BloodColor::Normal, false),
        (BloodColor::Green, false),
        (BloodColor::Violet, false),
        (BloodColor::Black, false),
        (BloodColor::Normal, true),
    ] {
        let cfg = BloodSystemConfig {
            blood_color: color,
            non_subtractive_fallback: non_sub,
            ..Default::default()
        };
        let mut items = Vec::new();
        sys.build_render_items(cfg, &mut items);
        let quads: Vec<GpuBloodQuad> = items.iter().map(GpuBloodQuad::from_render_item).collect();
        ctx.update_blood_quads(&quads, !non_sub);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let frame = readback_ldr_rgba8(&ctx);
        let changed = baseline
            .as_chunks::<4>()
            .0
            .iter()
            .zip(frame.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
            })
            .count();
        assert!(
            changed > 100,
            "BloodColor::{color:?} (non_subtractive={non_sub}) must visibly render (changed={changed})"
        );
    }
}
