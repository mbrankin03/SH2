//! Layer 3 deterministic golden-vector & Layer 4 headless visual parity tests for `SH2-307`:
//! 1. `#12` (`ap30`): James left-breast pocket flashlight origin (`shGetJamesLightPos_Calc_Chest`
//!    `SLUS_202.28` `0x0010f0f0`, bone 3 + `(60.98, -78.37, 94.97)` mm).
//! 2. `#13` (`ap50`): Expanding enemy death blood pools (`HH_Class_Prefix_Blood_02` `0x00255130`
//!    -> `sh2_SpecularMappingTEX0` `0x0012f0a0` / `mdl_SpecularMappingMakeTexture` `0x0012f0c0`).
//! 3. `#2` (`ca13`): Forest Trail pond water under both strict Vanilla PS2 (`ClassicPs2`) and
//!    `NativeEnhanced` modes (linear HDR caustics + dual-layer scroll + fog attenuation).
//! 4. `#16` (`ap42`): Room 208 wall flickering fix (`sh2pc.exe` `0x0059bc42..0x0059bd05`
//!    `EvDispControlModelEntry` tables `0x008e3264..0x008e327e` separating `geo=260`/`261`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::{decode_texture_bytes, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile, WaterQualityMode};
use sh2_core::effects::{
    BloodEffectSystem, BloodQuadKind, BloodSystemConfig, ForestPondWaterSim,
    FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, FOREST_WATER_LIGHT_ALPHA, FOREST_WATER_LIGHT_BASE_RGB,
    ROOM_FOREST_CEMETERY, WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_core::events::stageparts::DisplayControlList;
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, Act1StageId, Act1VanillaFixesConfig, ACT1_ROOM_APT_E_208,
};
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext, R_FOREST_CEMETERY_ID};
use sh2_core::lighting::{
    apply_draw_env_fixes, evaluate_ps2_lens_flare_4layer_into,
    flashlight_wall_brightness_multiplier, lookup_draw_env, Ps2DirectionalLensFlareInput,
};
use sh2_core::timing::FlashlightSweepState;
use sh2_renderer::effects::{blood_pool_specular_mask, GpuBloodQuad, GpuLensFlareQuad};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::water::ForestWaterUniforms;
use sh2_renderer::{perspective_rh_reverse_z, GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

fn proof_out_path(filename: &str) -> Option<PathBuf> {
    std::env::var_os("SH2_307_PROOF_DIR").map(|d| PathBuf::from(d).join(filename))
}

fn build_ctx(w: u32, h: u32, enable_fog: bool) -> Option<RenderContext> {
    RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog,
        enable_post: true,
    })
}

#[test]
fn sh2_307_golden_vectors_flashlight_blood_and_ap42_visibility() {
    // 1. Flashlight bone-3 `shGetJamesLightPosOriginal` (`SLUS_202.28` `0x0010f0f0`)
    let id_rot = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let bone3_pos = glam::Vec3::new(100.0, -650.0, 200.0);
    let (orig, dir) = FlashlightSweepState::compute_chest_bone_light_original(bone3_pos, &id_rot);
    assert!((orig.x - 160.98).abs() < 1e-3);
    assert!((orig.y - (-728.37)).abs() < 1e-3);
    assert!((orig.z - 294.97).abs() < 1e-3);
    assert!(dir.z > 0.99);

    // Fallback pocket origin at yaw=PI (facing -Z): James's left chest pocket sits at +X (+60.98 mm).
    let fallback =
        FlashlightSweepState::compute_pocket_origin(glam::Vec3::ZERO, std::f32::consts::PI);
    assert!((fallback.x - 60.98).abs() < 1e-2);
    assert!((fallback.z - (-94.97)).abs() < 1e-2);

    // 2. Blood pool radial mask (`SLUS_202.28` `0x0012f0c0` `(1-r^2)^4` + `0x0036e170` contours)
    assert!((blood_pool_specular_mask([0.0, 0.0], 0) - 1.0).abs() < 1e-6);
    assert!((blood_pool_specular_mask([0.5, 0.0], 0) - (0.75_f32).powi(4)).abs() < 1e-5);
    assert_eq!(blood_pool_specular_mask([1.0, 0.0], 0), 0.0);
    assert!(blood_pool_specular_mask([0.0, 1.0], 2) > 0.15);
    assert_eq!(blood_pool_specular_mask([0.0, 1.7], 2), 0.0);

    // BloodEffectSystem emits ExpandingPool items with full [0..1] specular UVs
    let mut blood = BloodEffectSystem::new();
    blood.post_enemy_death_pool(glam::Vec3::ZERO);
    for _ in 0..360 {
        blood.step(
            1.0 / 60.0,
            |_| 0.0,
            glam::Vec3::new(5000.0, 0.0, 5000.0),
            0.0,
            false,
            BloodSystemConfig::default(),
        );
    }
    let mut items = Vec::new();
    blood.build_render_items(BloodSystemConfig::default(), &mut items);
    let pools: Vec<_> = items
        .iter()
        .filter(|it| matches!(it.kind, BloodQuadKind::ExpandingPool { .. }))
        .collect();
    assert_eq!(pools.len(), 3, "3 staggered expanding death pools expected");
    for p in pools {
        assert_eq!(p.uv_rect, [0.0, 0.0, 1.0, 1.0]);
        assert!(p.half_extents_mm[0] > 100.0 && p.half_extents_mm[1] > 100.0);
    }

    // 3. Room 208 (`ap42`) mutually exclusive `EvDispControlModelEntry` (`sh2pc.exe` `0x008e3264..0x008e327e`)
    let puzzle = PuzzleState::default();
    for flag69 in [false, true] {
        let mut flags = EventFlags::default();
        flags.set(69, flag69);
        let snap = act1_eval_alltime_and_room(
            Act1StageId::ApartE2f,
            ACT1_ROOM_APT_E_208,
            [-60099.0, 0.0, 19653.0],
            0,
            true,
            true,
            Act1VanillaFixesConfig::default(),
            &mut flags,
            &puzzle,
        );
        let mut list = DisplayControlList::new();
        for &(room_id, variant) in &snap.door_overrides {
            list.entry(7, u16::from(room_id), i32::from(variant));
        }
        let filter = list.exec();
        assert_ne!(
            filter.is_batch_visible(42, 0, 1),
            filter.is_batch_visible(42, 0, 2)
        );
        assert_ne!(
            filter.is_batch_visible(42, 1, 4),
            filter.is_batch_visible(42, 1, 5)
        );
        assert_ne!(
            filter.is_batch_visible(42, 3, 5),
            filter.is_batch_visible(42, 3, 6)
        );
        assert_eq!(filter.is_batch_visible(42, 1, 4), flag69);
        assert_eq!(filter.is_batch_visible(42, 1, 5), !flag69);
    }
}

struct PosedJamesBone3 {
    mesh: GpuSkeletalMesh,
    skin: Vec<[[f32; 4]; 4]>,
    tex_bgs: Vec<Arc<wgpu::BindGroup>>,
    pocket_pos: glam::Vec3,
}

fn load_james_with_bone3(
    ctx: &RenderContext,
    root: &Path,
    pos: glam::Vec3,
    yaw_rad: f32,
) -> PosedJamesBone3 {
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
            Some(&format!("SH2-307 James Tex {tid}")),
        ));
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let mut gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    gpu_mesh.set_pose_visible(0x15, true);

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

    let b3_world = world * glam::Mat4::from_cols_array_2d(&pose[3]).transpose();
    let b3_rows = b3_world.transpose().to_cols_array_2d();
    let b3_pos = glam::Vec3::new(b3_rows[0][3], b3_rows[1][3], b3_rows[2][3]);
    let b3_rot = [
        [b3_rows[0][0], b3_rows[0][1], b3_rows[0][2]],
        [b3_rows[1][0], b3_rows[1][1], b3_rows[1][2]],
        [b3_rows[2][0], b3_rows[2][1], b3_rows[2][2]],
    ];
    let (pocket_pos, _) = FlashlightSweepState::compute_chest_bone_light_original(b3_pos, &b3_rot);
    PosedJamesBone3 {
        mesh: gpu_mesh,
        skin,
        tex_bgs,
        pocket_pos,
    }
}

#[test]
fn sh2_307_ap30_flashlight_pocket_origin_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let (w, h) = (960, 540);
    let Some(mut ctx) = build_ctx(w, h, true) else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let (gpu_map, map_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap30.map", "ap30", false);

    let flare_path = root.join("data/pic/effect/lens_flare.tbn2");
    let flare_bytes = std::fs::read(&flare_path).expect("read lens_flare.tbn2");
    let flare_tex = decode_texture_bytes(&flare_bytes, &flare_path).expect("decode lens_flare");
    ctx.upload_lens_flare_texture(
        &flare_tex.rgba,
        flare_tex.width as u32,
        flare_tex.height as u32,
    );

    // Exact Report #12 telemetry: `ap30`, player (-20573, 0, 20105), yaw 175.64 deg, cam (-20431, -974, 18763)
    let player_pos = glam::Vec3::new(-20573.28, 0.0, 20105.04);
    let yaw = 175.63751_f32.to_radians();
    let cam_eye = glam::Vec3::new(-20430.95, -974.13, 18762.95);
    let cam_target = player_pos + glam::Vec3::new(0.0, -720.0, 0.0);

    let PosedJamesBone3 {
        mesh: james_mesh,
        skin: james_skin,
        tex_bgs: james_bgs,
        pocket_pos,
    } = load_james_with_bone3(&ctx, &root, player_pos, yaw);

    assert!(
        pocket_pos.x > player_pos.x + 30.0,
        "pocket_pos.x ({}) must sit on James's left breast pocket (+X viewer's right, > {})",
        pocket_pos.x,
        player_pos.x + 30.0
    );

    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let aspect = w as f32 / h as f32;
    let proj = perspective_rh_reverse_z(45.0_f32.to_radians(), aspect, 10.0, 8000.0);
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let env = lookup_draw_env("AP", 30)
        .map(|raw| apply_draw_env_fixes(raw, "ap30", LightingProfile::NativeEnhanced));
    let fl_mul = flashlight_wall_brightness_multiplier(LightingProfile::NativeEnhanced);
    let cam_to_james = (cam_target - cam_eye).normalize();
    let mut spot = SpotlightUniforms {
        position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
        direction_inner: [cam_to_james.x, cam_to_james.y, cam_to_james.z, 0.80],
        color_outer: [1.18 * fl_mul, 1.12 * fl_mul, 0.96 * fl_mul, 0.55],
        ambient_tint: [1.0, 1.0, 1.0, 0.55],
        ..Default::default()
    };
    if let Some(ref e) = env {
        spot.set_draw_env_constants(e, 0.0, 1.0, true, LightingProfile::NativeEnhanced);
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: 30,
            ..RoomFogContext::default()
        },
        true,
    );
    ctx.update_fog(&FogUniforms::from_room_evaluation(
        &fog_eval,
        FogQuality::ModernVolumetric,
        true,
    ));

    let mut flare_quads = Vec::new();
    let fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos()).normalize();
    let flare_input = Ps2DirectionalLensFlareInput {
        light_pos_world: pocket_pos,
        light_dir_world: fwd,
        color: glam::Vec3::ONE,
        brightness_norm: 1.0,
    };
    evaluate_ps2_lens_flare_4layer_into(&flare_input, view, proj, aspect, 1.0, &mut flare_quads);
    assert!(
        !flare_quads.is_empty(),
        "ap30 facing-camera pocket flashlight must emit lens flare quads"
    );
    let gpu_flares: Vec<GpuLensFlareQuad> = flare_quads.into_iter().map(Into::into).collect();
    ctx.update_lens_flares(&gpu_flares);

    let skel_items = [(
        &james_mesh,
        james_skin.as_slice(),
        Some(james_bgs.as_slice()),
    )];
    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &skel_items);

    let rgba = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&rgba) > 4.0, "ap30 frame must not be black");
    if let Some(out) = proof_out_path("sh2_307_ap30_flashlight_origin.png") {
        save_png_rgba(&out, w, h, &rgba);
    }
}

#[test]
fn sh2_307_ap50_expanding_blood_pool_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let (w, h) = (960, 540);
    let Some(mut ctx) = build_ctx(w, h, true) else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let (gpu_map, map_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap50.map", "ap50", false);

    let blood_path = root.join("data/pic/effect/bloodtex0.tbn2");
    let blood_bytes = std::fs::read(&blood_path).expect("read bloodtex0.tbn2");
    let blood_tex = decode_texture_bytes(&blood_bytes, &blood_path).expect("decode bloodtex0");
    ctx.upload_blood_texture(
        &blood_tex.rgba,
        blood_tex.width as u32,
        blood_tex.height as u32,
    );

    let enemy_pos = glam::Vec3::new(-80425.0, -5.0, 18750.0);
    let cam_eye = glam::Vec3::new(-80453.86, -816.6, 18246.57);
    let view = glam::Mat4::look_at_rh(cam_eye, enemy_pos, glam::Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(55.0_f32.to_radians(), w as f32 / h as f32, 10.0, 8000.0);
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let spot_dir = (enemy_pos - cam_eye).normalize();
    let spot = SpotlightUniforms {
        position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
        direction_inner: [spot_dir.x, spot_dir.y, spot_dir.z, 0.85],
        color_outer: [2.2, 2.1, 1.9, 0.50],
        ambient_tint: [1.0, 1.0, 1.0, 1.15],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);

    let mut blood = BloodEffectSystem::new();
    blood.post_enemy_death_pool(enemy_pos);
    for _ in 0..720 {
        blood.step(
            1.0 / 60.0,
            |_| -5.0,
            cam_eye,
            0.0,
            false,
            BloodSystemConfig::default(),
        );
    }
    let mut items = Vec::new();
    blood.build_render_items(BloodSystemConfig::default(), &mut items);
    let gpu_quads: Vec<GpuBloodQuad> = items.iter().map(GpuBloodQuad::from_render_item).collect();
    assert_eq!(gpu_quads.len(), 3);
    ctx.update_blood_quads(&gpu_quads, true);

    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);

    let rgba = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&rgba) > 5.0, "ap50 blood pool frame must be lit");
    if let Some(out) = proof_out_path("sh2_307_ap50_blood_pool.png") {
        save_png_rgba(&out, w, h, &rgba);
    }
}

#[test]
fn sh2_307_ca13_forest_water_vanilla_and_enhanced_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let (w, h) = (960, 540);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    let cam_eye = glam::Vec3::new(-4159.26, 1245.02, 1578.02);
    let cam_target = glam::Vec3::new(-5349.25, 3132.52, 2398.50);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(45.0_f32.to_radians(), w as f32 / h as f32, 10.0, 12_000.0);

    let mut water_sim = ForestPondWaterSim::new();
    for _ in 0..90 {
        water_sim.step(1.0 / 60.0);
    }

    for (label, quality, out_name) in [
        (
            "vanilla",
            WaterQualityMode::ClassicPs2,
            "sh2_307_ca13_water_vanilla.png",
        ),
        (
            "enhanced",
            WaterQualityMode::NativeEnhanced,
            "sh2_307_ca13_water_enhanced.png",
        ),
    ] {
        let Some(ctx) = build_ctx(w, h, true) else {
            return;
        };
        let (gpu_map, map_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/ca/ca13.map", "ca13", false);
        ctx.update_camera(proj * view, proj.inverse(), cam_eye);

        let fog_eval = evaluate_room_fog_with_fixes(
            &RoomFogContext {
                room_id: R_FOREST_CEMETERY_ID,
                ..RoomFogContext::default()
            },
            true,
        );
        let fog_u =
            FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ModernVolumetric, true);
        ctx.update_fog(&fog_u);
        let day_spot = SpotlightUniforms {
            position: [cam_eye.x, cam_eye.y - 5000.0, cam_eye.z, 0.0],
            direction_inner: [0.3, 0.85, 0.4, -1.0],
            color_outer: [0.85, 0.88, 0.82, -1.0],
            ambient_tint: [1.0, 1.0, 1.0, 1.4],
            ..Default::default()
        };
        ctx.update_spotlight(&day_spot);

        let spotlight_rgb = lookup_draw_env("CA", 13)
            .map_or(FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, |e| e.flashlight_color);
        let uv_off =
            sh2_core::effects::water_base_uv_offset(ROOM_FOREST_CEMETERY, 0, 1500, [0.0, 0.0]);
        let water_u = ForestWaterUniforms {
            view_proj: (proj * view).to_cols_array_2d(),
            inv_proj: proj.inverse().to_cols_array_2d(),
            cam_pos: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
            light_rgba: [
                spotlight_rgb[0] * FOREST_WATER_LIGHT_BASE_RGB[0],
                spotlight_rgb[1] * FOREST_WATER_LIGHT_BASE_RGB[1],
                spotlight_rgb[2] * FOREST_WATER_LIGHT_BASE_RGB[2],
                FOREST_WATER_LIGHT_ALPHA,
            ],
            fog_color: [
                fog_u.fog_color[0],
                fog_u.fog_color[1],
                fog_u.fog_color[2],
                1.0,
            ],
            params: [3000.0, 5500.0, 0.0, 0.75],
            enhance_params: [quality.shader_mode(), 0.25, 0.005, 0.04],
            caustics_and_shore: [0.1, 0.85, WATER_SHORELINE_DEPTH_EXTERIOR_MM, 0.0],
            base_uv_offset: [uv_off[0], uv_off[1], WATER_WORLD_SCALE, 0.0],
            ..ForestWaterUniforms::default()
        };
        ctx.update_forest_water(water_u, water_sim.heights_mm(), false);

        ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);

        let rgba = readback_ldr_rgba8(&ctx);
        assert!(
            mean_luma(&rgba) > 10.0,
            "ca13 {label} frame must not be black"
        );
        if let Some(out) = proof_out_path(out_name) {
            save_png_rgba(&out, w, h, &rgba);
        }
    }
}

#[test]
fn sh2_307_ap42_room208_wall_no_flicker_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let (w, h) = (960, 540);
    let Some(ctx) = build_ctx(w, h, true) else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let (gpu_map, map_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap42.map", "ap42", false);

    let mut flags = EventFlags::default();
    flags.set(69, true);
    let snap = act1_eval_alltime_and_room(
        Act1StageId::ApartE2f,
        ACT1_ROOM_APT_E_208,
        [-60098.82, 0.0, 19652.58],
        0,
        true,
        true,
        Act1VanillaFixesConfig::default(),
        &mut flags,
        &PuzzleState::default(),
    );
    ctx.set_map_geo_overrides(7, &snap.door_overrides);

    let cam_eye = glam::Vec3::new(-60018.78, -829.73, 19619.79);
    let yaw = 112.23572_f32.to_radians();
    let fwd = glam::Vec3::new(yaw.sin(), 0.08, yaw.cos()).normalize();
    let view = glam::Mat4::look_at_rh(cam_eye, cam_eye + fwd * 1000.0, glam::Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(75.0_f32.to_radians(), w as f32 / h as f32, 8.0, 8000.0);
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let fl_mul = flashlight_wall_brightness_multiplier(LightingProfile::NativeEnhanced);
    let spot = SpotlightUniforms {
        position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
        direction_inner: [fwd.x, fwd.y, fwd.z, 0.88],
        color_outer: [1.18 * fl_mul, 1.12 * fl_mul, 0.96 * fl_mul, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 0.45],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);

    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);
    let rgba_a = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&rgba_a) > 5.0, "ap42 Room 208 frame must be lit");

    let cam_eye_b = cam_eye + glam::Vec3::new(0.25, 0.0, 0.25);
    let view_b = glam::Mat4::look_at_rh(cam_eye_b, cam_eye_b + fwd * 1000.0, glam::Vec3::NEG_Y);
    ctx.update_camera(proj * view_b, proj.inverse(), cam_eye_b);
    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);
    let rgba_b = readback_ldr_rgba8(&ctx);
    let mean_diff: f64 = rgba_a
        .iter()
        .zip(&rgba_b)
        .map(|(&a, &b)| (f64::from(a) - f64::from(b)).abs())
        .sum::<f64>()
        / rgba_a.len() as f64;
    assert!(
        mean_diff < 1.5,
        "Room 208 wall must be Z-fighting free (mean_diff={mean_diff:.3})"
    );

    if let Some(out) = proof_out_path("sh2_307_ap42_room208_wall.png") {
        save_png_rgba(&out, w, h, &rgba_a);
    }
}
