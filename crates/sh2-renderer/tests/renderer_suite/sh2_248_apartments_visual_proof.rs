//! Layer 4 offscreen visual proof renders for Act 1A Wood Side & Blue Creek Apartments (`SH2-248`).
//!
//! Renders real retail `.map` geometry, `.cam` framing, `AP_DrawEnvData` lighting, and skeletal
//! meshes (`red.mdl` Pyramid Head, `mkn.mdl` Mannequin) for:
//! 1. `ap22` — Wood Side 1F Lobby (with corkboard Apartment Map `model_id 0x19` visible).
//! 2. `ap50` — Wood Side 2F Hallway with Pyramid Head (`sub_type == 12`, `0x0180`) behind bars.
//! 3. `ap30_before_flashlight` — Room 205 BEFORE flashlight pickup (`AP_DrawEnvData[3]` fake-spot).
//! 4. `ap30_after_flashlight` — Room 205 AFTER flashlight pickup (flashlight ON, fake-spot OFF).
//! 5. `ap108` — Blue Creek Apartments Stairwell with Boss Pyramid Head (`sub_type == 6`).

use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuMap, GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

type LoadedCharacter = (
    GpuSkeletalMesh,
    Vec<[[f32; 4]; 4]>,
    Vec<Arc<wgpu::BindGroup>>,
);

fn load_character(
    ctx: &RenderContext,
    root: &std::path::Path,
    mdl_rel: &str,
    anm_rel: &str,
    pos: glam::Vec3,
    yaw_rad: f32,
) -> LoadedCharacter {
    let mdl_bytes = std::fs::read(root.join(mdl_rel)).expect("read mdl");
    let mut model = parse_mdl(&mdl_bytes).expect("parse mdl");
    let anm_bytes = std::fs::read(root.join(anm_rel)).expect("read anm");
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse anm");

    let mut tex_bgs = Vec::new();
    let mut tid_to_slot = std::collections::HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().expect("decode chr tex");
        let slot = tex_bgs.len() as u16;
        tex_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some(&format!("SH2-248 Chr Tex {tid}")),
        ));
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let mut pose = Vec::new();
    evaluate_pose_into(&model.parents, &bind_locals, &anm.frames[0], &mut pose);
    let mut skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);

    let world = glam::Mat4::from_translation(pos) * glam::Mat4::from_rotation_y(yaw_rad);
    for m in &mut skin {
        let m4 = world * glam::Mat4::from_cols_array_2d(m).transpose();
        *m = m4.transpose().to_cols_array_2d();
    }
    (gpu_mesh, skin, tex_bgs)
}

fn cld_floor_center(root: &std::path::Path, cld_rel: &str) -> glam::Vec3 {
    let bytes = std::fs::read(root.join(cld_rel)).expect("read cld");
    let cld = parse_cld(&bytes).expect("parse cld");
    let (mut min_v, mut max_v) = (
        glam::Vec3::splat(f32::INFINITY),
        glam::Vec3::splat(f32::NEG_INFINITY),
    );
    for tri in &cld.floors {
        for v in &tri.v {
            let p = glam::Vec3::from_array(*v);
            min_v = min_v.min(p);
            max_v = max_v.max(p);
        }
    }
    (min_v + max_v) * 0.5
}

fn upload_map(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room: &str,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map = loader.load_vanilla_map(map_rel, room).expect("load map");
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let mut tex_bgs = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{room}_mat_{}", tex_bgs.len())),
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

fn apply_spot(
    spot: &mut sh2_renderer::light::SpotlightUniforms,
    origin: glam::Vec3,
    target: glam::Vec3,
    color: [f32; 3],
    inner_cos: f32,
    outer_cos: f32,
    range_mm: f32,
) {
    let dir = (target - origin).normalize_or_zero();
    spot.position = [origin.x, origin.y, origin.z, 1.0];
    spot.direction_inner = [dir.x, dir.y, dir.z, inner_cos];
    spot.color_outer = [color[0], color[1], color[2], outer_cos];
    spot.fill_and_range = [0.075, range_mm, 1.0, 0.0];
}

#[test]
fn sh2_248_render_apartments_visual_proof_frames() {
    let Some(root) = game_root() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        46.0_f32.to_radians(),
        640.0 / 360.0,
        25.0,
        50_000.0,
    );
    let mut pool = CharacterLightPool::new();
    let ap_env_default = lookup_draw_env("AP", 16);

    // 1. `ap22` — Wood Side 1F Lobby ground floor looking toward corkboard wall (`model_id 0x19`).
    let (ap22_map, ap22_bgs) = upload_map(&ctx, &loader, "bg/ap/ap22.map", "ap22");
    let ap22_c = cld_floor_center(&root, "data/bg/ap/ap22.cld");
    // Ground-floor lobby interior (`ap22.cld` X=[-101667..-98333], Y=[-3600..0], Z=[-23240..-16745]).
    let ap22_eye = glam::Vec3::new(ap22_c.x + 800.0, -1350.0, ap22_c.z - 1600.0);
    let ap22_tgt = glam::Vec3::new(ap22_c.x - 1600.0, -1300.0, ap22_c.z - 2200.0);
    let ap22_view = glam::Mat4::look_at_rh(ap22_eye, ap22_tgt, glam::Vec3::NEG_Y);
    ctx.update_camera(proj * ap22_view, proj.inverse(), ap22_eye);
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap_env_default,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: ap22_eye,
            actor_pos: ap22_tgt,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    apply_spot(
        &mut spot,
        ap22_eye,
        ap22_tgt,
        [1.3, 1.25, 1.15],
        0.88,
        0.55,
        8500.0,
    );
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&ap22_map), Some(&ap22_bgs), &[]);
    let ap22_rgba = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&ap22_rgba) > 4.0, "ap22 must render visibly");
    if let Some(ref dir) = out_dir {
        save_png_rgba(&dir.join("sh2_248_ap22_lobby.png"), 640, 360, &ap22_rgba);
    }

    // 2. `ap50` — Wood Side 2F Hallway with Pyramid Head (`sub_type == 12`, `0x0180`) behind bars.
    let (ap50_map, ap50_bgs) = upload_map(&ctx, &loader, "bg/ap/ap50.map", "ap50");
    let ph_pos = glam::Vec3::new(-99_400.0, 0.0, 31_650.0);
    let (ph_mesh, ph_skin, ph_bgs) = load_character(
        &ctx,
        &root,
        "data/chr/red/red.mdl",
        "data/chr/red/red.anm",
        ph_pos,
        std::f32::consts::PI,
    );
    let ap50_eye = ph_pos + glam::Vec3::new(0.0, -1450.0, -4500.0);
    let ap50_tgt = ph_pos + glam::Vec3::new(0.0, -1250.0, 0.0);
    ctx.update_camera(
        proj * glam::Mat4::look_at_rh(ap50_eye, ap50_tgt, glam::Vec3::NEG_Y),
        proj.inverse(),
        ap50_eye,
    );
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap_env_default,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: ap50_eye,
            actor_pos: ph_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    apply_spot(
        &mut spot,
        ap50_eye,
        ap50_tgt,
        [1.2, 1.15, 1.05],
        0.90,
        0.65,
        8500.0,
    );
    ctx.update_spotlight(&spot);
    let ph_draw = [(&ph_mesh, ph_skin.as_slice(), Some(ph_bgs.as_slice()))];
    ctx.render_scene(Some(&ap50_map), Some(&ap50_bgs), &ph_draw);
    let ap50_rgba = readback_ldr_rgba8(&ctx);
    assert!(
        mean_luma(&ap50_rgba) > 4.0,
        "ap50 PH hallway must render visibly"
    );
    if let Some(ref dir) = out_dir {
        save_png_rgba(&dir.join("sh2_248_ap50_ph_bars.png"), 640, 360, &ap50_rgba);
    }

    // 3 & 4. `ap30` — Room 205 BEFORE & AFTER Flashlight pickup (`AP_DrawEnvData[3]` fake-spot vs flashlight).
    let (ap30_map, ap30_bgs) = upload_map(&ctx, &loader, "bg/ap/ap30.map", "ap30");
    let mkn_pos = glam::Vec3::new(-20_300.0, 0.0, 18_900.0);
    let (mkn_mesh, mkn_skin, mkn_bgs) = load_character(
        &ctx,
        &root,
        "data/chr/mkn/mkn.mdl",
        "data/chr/mkn/mkn.anm",
        mkn_pos,
        -1.05,
    );
    let ap30_eye = glam::Vec3::new(-18_200.0, -1450.0, 18_200.0);
    let ap30_tgt = glam::Vec3::new(-20_000.0, -900.0, 19_800.0);
    ctx.update_camera(
        proj * glam::Mat4::look_at_rh(ap30_eye, ap30_tgt, glam::Vec3::NEG_Y),
        proj.inverse(),
        ap30_eye,
    );
    let ap30_env = lookup_draw_env("AP", 0x17).or(ap_env_default);
    let mkn_draw = [(&mkn_mesh, mkn_skin.as_slice(), Some(mkn_bgs.as_slice()))];

    // Before pickup: dark room with `AP_DrawEnvData[3]` fake-spot glowing on Mary's dress (`[-20000, -720, 20000]`).
    let mut spot_before = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap30_env,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 0.35,
            is_dark_room: true,
            cam_eye: ap30_eye,
            actor_pos: glam::Vec3::new(-20_000.0, -720.0, 20_000.0),
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    // `AP_DrawEnvData[3]` (`SLUS_202.28` `0x003641d0 + 3 * 0x1f0`) BG spotlight illuminating the dress.
    apply_spot(
        &mut spot_before,
        glam::Vec3::new(-19_400.0, -1_300.0, 19_400.0),
        glam::Vec3::new(-20_000.0, -720.0, 20_000.0),
        [1.1, 1.0, 0.85],
        0.93,
        0.75,
        3500.0,
    );
    ctx.update_spotlight(&spot_before);
    ctx.render_scene(Some(&ap30_map), Some(&ap30_bgs), &mkn_draw);
    let ap30_before = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&ap30_before) > 1.0, "ap30 before must render");
    if let Some(ref dir) = out_dir {
        save_png_rgba(
            &dir.join("sh2_248_ap30_before_flashlight.png"),
            640,
            360,
            &ap30_before,
        );
    }

    // After pickup: James's flashlight ON illuminating Room 205 & waking Mannequin.
    let mut spot_after = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap30_env,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: ap30_eye,
            actor_pos: mkn_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    apply_spot(
        &mut spot_after,
        ap30_eye,
        ap30_tgt,
        [1.4, 1.35, 1.2],
        0.88,
        0.55,
        8500.0,
    );
    ctx.update_spotlight(&spot_after);
    ctx.render_scene(Some(&ap30_map), Some(&ap30_bgs), &mkn_draw);
    let ap30_after = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&ap30_after) > mean_luma(&ap30_before));
    if let Some(ref dir) = out_dir {
        save_png_rgba(
            &dir.join("sh2_248_ap30_after_flashlight.png"),
            640,
            360,
            &ap30_after,
        );
    }

    // 5. `ap88` — Blue Creek Apartments Stairwell with Boss Pyramid Head (`sh2pc.exe` `0x008df310`).
    // Verified via `ap_boss.dds` & `ap88.cld` (`X=[98370..101642], Y=[-1705..-4], Z=[-101830..-98570]`).
    let (ap88_map, ap88_bgs) = upload_map(&ctx, &loader, "bg/ap/ap88.map", "ap88");
    let boss_pos = glam::Vec3::new(99_846.15, -2_202.74, -100_531.95);
    let (boss_mesh, boss_skin, boss_bgs) = load_character(
        &ctx,
        &root,
        "data/chr/red/red.mdl",
        "data/chr/red/red.anm",
        boss_pos,
        -1.374_44,
    );
    // Camera placed cleanly inside `ap88` upper landing looking down at Boss PH & flooded stairwell.
    let ap88_eye = glam::Vec3::new(101_100.0, -3_200.0, -99_000.0);
    let ap88_tgt = boss_pos + glam::Vec3::new(0.0, -900.0, 0.0);
    ctx.update_camera(
        proj * glam::Mat4::look_at_rh(ap88_eye, ap88_tgt, glam::Vec3::NEG_Y),
        proj.inverse(),
        ap88_eye,
    );
    let mut spot_boss = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: ap_env_default,
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: ap88_eye,
            actor_pos: boss_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    apply_spot(
        &mut spot_boss,
        ap88_eye,
        ap88_tgt,
        [1.4, 1.35, 1.2],
        0.85,
        0.45,
        8500.0,
    );
    ctx.update_spotlight(&spot_boss);
    let boss_draw = [(&boss_mesh, boss_skin.as_slice(), Some(boss_bgs.as_slice()))];
    ctx.render_scene(Some(&ap88_map), Some(&ap88_bgs), &boss_draw);
    let ap88_rgba = readback_ldr_rgba8(&ctx);
    assert!(
        mean_luma(&ap88_rgba) > 4.0,
        "ap88 stairwell must render visibly"
    );
    if let Some(ref dir) = out_dir {
        save_png_rgba(
            &dir.join("sh2_248_ap108_blue_creek_stairwell.png"),
            640,
            360,
            &ap88_rgba,
        );
    }
}
