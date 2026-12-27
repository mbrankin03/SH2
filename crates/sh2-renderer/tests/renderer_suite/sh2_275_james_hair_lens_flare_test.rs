//! Layer 4 headless parity test for `SH2-275`: James's translucent hair (`hhh_jms.mdl`
//! `transp[0]`: bangs + nape fringe) compositing against the additive flashlight lens flare halo
//! in dark `ap30` (Wood Side Apartments Room 205).
//!
//! Verifies 1:1 PS2 pass ordering from `SLUS_202.28` `Spack_All_Draw` (`0x001a0630`) ->
//! `Kari_LensFlare_DrawExec` (`0x00186fd0`, `Lens/kari_lf_draw.c:809`): the additive 7-sprite
//! lens flare pass runs AFTER `draw_skeletal_transparent_post_fog` so translucent hair never
//! overwrites the white flashlight halo with a pitch-black cutout.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::{decode_texture_bytes, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext};
use sh2_core::lighting::{
    apply_draw_env_fixes, evaluate_ps2_lens_flare_4layer_into,
    flashlight_wall_brightness_multiplier, lookup_draw_env, Ps2DirectionalLensFlareInput,
};
use sh2_renderer::effects::GpuLensFlareQuad;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

struct PosedJames {
    mesh: GpuSkeletalMesh,
    skin: Vec<[[f32; 4]; 4]>,
    tex_bgs: Vec<Arc<wgpu::BindGroup>>,
    hair_world: glam::Vec3,
}

fn load_james_posed(
    ctx: &RenderContext,
    root: &std::path::Path,
    pos: glam::Vec3,
    yaw_rad: f32,
) -> PosedJames {
    let mdl_bytes = std::fs::read(root.join("data/chr/jms/hhh_jms.mdl")).expect("read hhh_jms.mdl");
    let mut model = parse_mdl(&mdl_bytes).expect("parse hhh_jms.mdl");
    let anm_bytes =
        std::fs::read(root.join("data/chr/jms/jms_basic1.anm")).expect("read jms_basic1.anm");
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse jms_basic1");

    let mut tex_bgs = Vec::new();
    let mut tid_to_slot = HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().expect("decode James texture");
        let slot = tex_bgs.len() as u16;
        tex_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some(&format!("SH2-275 James Tex {tid}")),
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

    // Shift root upward so feet rest on the `y = 0` floor (`jms_basic1.anm` root is pelvis-centered).
    let world = glam::Mat4::from_translation(pos + glam::Vec3::new(0.0, -880.0, 0.0))
        * glam::Mat4::from_rotation_y(yaw_rad);
    for m in &mut skin {
        let m4 = world * glam::Mat4::from_cols_array_2d(m).transpose();
        *m = m4.transpose().to_cols_array_2d();
    }

    // Compute exact posed world-space center of James's translucent hair (`transp[0]`).
    let mut hair_sum = glam::Vec3::ZERO;
    let mut hair_cnt = 0.0f32;
    for (pi, pr) in model.primitives.iter().enumerate() {
        if !pr.is_transparent {
            continue;
        }
        for &[a, b, c] in &model.primitive_triangles(pi) {
            for vi in [a as usize, b as usize, c as usize] {
                let p = glam::Vec3::from_array(model.vertices.positions[vi]);
                let bi = model.vertices.bone_indices[vi][0] as usize;
                let m4 = glam::Mat4::from_cols_array_2d(&skin[bi.min(skin.len() - 1)]).transpose();
                hair_sum += m4.transform_point3(p);
                hair_cnt += 1.0;
            }
        }
    }
    let hair_world = hair_sum / hair_cnt.max(1.0);
    PosedJames {
        mesh: gpu_mesh,
        skin,
        tex_bgs,
        hair_world,
    }
}

fn px_luma(rgba: &[u8], w: u32, x: u32, y: u32) -> f32 {
    let idx = ((y * w + x) * 4) as usize;
    0.299 * f32::from(rgba[idx])
        + 0.587 * f32::from(rgba[idx + 1])
        + 0.114 * f32::from(rgba[idx + 2])
}

#[test]
fn sh2_275_james_hair_lens_flare_composites_after_transparent_hair_in_ap30() {
    let Some(root) = game_root() else {
        return;
    };
    let width = 640u32;
    let height = 360u32;
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width,
        height,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // Upload authentic retail `data/pic/effect/lens_flare.tbn2` (128x128).
    let flare_path = root.join("data/pic/effect/lens_flare.tbn2");
    if let Ok(flare_bytes) = std::fs::read(&flare_path) {
        if let Ok(tex) = decode_texture_bytes(&flare_bytes, &flare_path) {
            ctx.upload_lens_flare_texture(&tex.rgba, tex.width as u32, tex.height as u32);
        }
    }

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let png_dir = std::env::var("SH2_275_PNG_DIR").ok().map(PathBuf::from);
    let save_no_flare = std::env::var("SH2_275_SAVE_NO_FLARE").is_ok();

    // Exact `note_20261208_142405` coordinates in Wood Side Apartments Room 205 (`ap30`).
    let james_pos = glam::Vec3::new(-21_979.332, 0.0, 22_080.764);
    let james_yaw = 91.705_19_f32.to_radians();

    let PosedJames {
        mesh: james_mesh,
        skin: james_skin,
        tex_bgs: james_bgs,
        hair_world,
    } = load_james_posed(&ctx, &root, james_pos, james_yaw);

    let cam_eye = glam::Vec3::new(-20_550.0, hair_world.y - 420.0, 21_900.0);
    let cam_target = hair_world + glam::Vec3::new(0.0, 520.0, 0.0);

    let aspect = width as f32 / height as f32;
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let proj =
        sh2_renderer::perspective_rh_reverse_z(46.0_f32.to_radians(), aspect, 25.0, 50_000.0);
    let view_proj = proj * view;
    ctx.update_camera(view_proj, proj.inverse(), cam_eye);

    // Project James's translucent hair center to pixel coordinates to locate the bangs ROI.
    let hair_clip = view_proj * hair_world.extend(1.0);
    let hair_ndc = hair_clip.truncate() / hair_clip.w;
    let hx = ((hair_ndc.x * 0.5 + 0.5) * width as f32).clamp(24.0, (width - 25) as f32) as u32;
    let hy = ((0.5 - hair_ndc.y * 0.5) * height as f32).clamp(24.0, (height - 25) as f32) as u32;

    // Chest pocket flashlight pointing forward along James's facing direction toward the camera.
    let fwd = glam::Vec3::new(james_yaw.sin(), 0.0, james_yaw.cos()).normalize();
    let flash_pos = hair_world + fwd * 120.0 + glam::Vec3::new(0.0, 200.0, 0.0);

    let flare_input = Ps2DirectionalLensFlareInput {
        light_pos_world: flash_pos,
        light_dir_world: fwd,
        color: glam::Vec3::ONE,
        brightness_norm: 1.0,
    };
    let mut flare_scratch = Vec::new();
    evaluate_ps2_lens_flare_4layer_into(&flare_input, view, proj, aspect, 1.0, &mut flare_scratch);
    let gpu_flares: Vec<GpuLensFlareQuad> = flare_scratch.iter().map(|&q| q.into()).collect();
    assert!(
        !gpu_flares.is_empty(),
        "ap30 facing-camera flashlight must emit 4-layer PS2 lens flare quads"
    );

    let raw_ap30_env = lookup_draw_env("AP", 30).expect("AP30 DrawEnvData");
    let mut pool = CharacterLightPool::new();

    for (mode_tag, lighting_profile, enhanced_4k, png_name) in [
        (
            "vanilla",
            LightingProfile::Ps2Authentic,
            false,
            "SH2-275_vanilla_ap30.png",
        ),
        (
            "enhanced",
            LightingProfile::EnhancedEdition,
            true,
            "SH2-275_enhanced_ap30.png",
        ),
    ] {
        let (ap30_map, ap30_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/ap/ap30.map", "ap30", enhanced_4k);
        let draw_env = apply_draw_env_fixes(raw_ap30_env, "AP30", lighting_profile);
        let mut spot = build_cutscene_light_uniforms(
            &mut pool,
            &CutsceneLightInput {
                draw_env: Some(&draw_env),
                demo_lights: &[],
                ambient_tint: [1.0; 4],
                base_amb_scale: 1.0,
                is_dark_room: true,
                cam_eye,
                actor_pos: james_pos,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
        );
        let fl_mult = flashlight_wall_brightness_multiplier(lighting_profile);
        spot.position = [flash_pos.x, flash_pos.y, flash_pos.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.88];
        spot.color_outer = [1.0 * fl_mult, 0.98 * fl_mult, 0.92 * fl_mult, 0.55];
        spot.fill_and_range = [0.075, 8500.0, 1.0, 0.0];
        ctx.update_spotlight(&spot);

        let fog_eval = evaluate_room_fog_with_fixes(&RoomFogContext::default(), enhanced_4k);
        let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
        fog_u.fog_near = 3000.0;
        fog_u.fog_far = 8000.0;
        ctx.update_fog(&fog_u);

        let draw_list = [(
            &james_mesh,
            james_skin.as_slice(),
            Some(james_bgs.as_slice()),
        )];

        // 1. Render with `lens_flare = false` (baseline).
        ctx.update_lens_flares(&[]);
        ctx.render_scene(Some(&ap30_map), Some(&ap30_bgs), &draw_list);
        let no_flare_rgba = readback_ldr_rgba8(&ctx);

        // 2. Render with `lens_flare = true` (must composite additively OVER translucent bangs).
        ctx.update_lens_flares(&gpu_flares);
        ctx.render_scene(Some(&ap30_map), Some(&ap30_bgs), &draw_list);
        let flare_rgba = readback_ldr_rgba8(&ctx);

        if let Some(ref dir) = png_dir {
            save_png_rgba(&dir.join(png_name), width, height, &flare_rgba);
            if save_no_flare {
                save_png_rgba(
                    &dir.join(format!("SH2-275_{mode_tag}_ap30_no_flare.png")),
                    width,
                    height,
                    &no_flare_rgba,
                );
            }
        }

        // Measure the 28x28 ROI centered on James's translucent bangs (`transp[0]`).
        let mut base_sum = 0.0f64;
        let mut flare_sum = 0.0f64;
        let mut roi_px = 0u32;
        let mut darkened_px = 0u32;
        for y in (hy - 14)..=(hy + 14) {
            for x in (hx - 14)..=(hx + 14) {
                let l0 = px_luma(&no_flare_rgba, width, x, y);
                let l1 = px_luma(&flare_rgba, width, x, y);
                base_sum += f64::from(l0);
                flare_sum += f64::from(l1);
                roi_px += 1;
                if l1 + 2.0 < l0 {
                    darkened_px += 1;
                }
            }
        }
        let base_mean = (base_sum / f64::from(roi_px)) as f32;
        let flare_mean = (flare_sum / f64::from(roi_px)) as f32;

        assert_eq!(
            darkened_px, 0,
            "{mode_tag}: additive lens flare must never darken pixels in James's bangs ROI ({hx},{hy}); got {darkened_px}/{roi_px}"
        );
        assert!(
            flare_mean > base_mean + 5.0,
            "{mode_tag}: lens flare halo must composite additively OVER James's translucent bangs ({hx},{hy}), got base={base_mean:.2}, flare={flare_mean:.2}"
        );
    }
}
