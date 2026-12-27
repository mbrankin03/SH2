//! Layer 4 offscreen visual proof test for SH2-259:
//! 1. `bw01` DramaDemo #25 (`bp_edi_1`): `flashlight_suppressed: true` preserves `BW_DrawEnvData` (`0x00363820`).
//! 2. `bw01` DramaDemo #26 (`bp_edi_2`): static `piz.mdl` (`0x055c`, `ACT1_BOWLING_MODEL_LIST[0]` `0x008daaf0`) visible.
//! 3. `bw01` Post-cutscene gameplay: seated Eddie (`0x0108`, `0x008dac24`) + `b_piz` (`0x042e`, `0x008dac64`).
//! 4. `hp01` Brookhaven Hospital 1F: Stage 14 -> Stage 18 canonical entry pose `[-19587.5, 0.0, -16050.0]`.
//! 5. `ru73` Catwalk at `Y = -2500.0`: metal grating floor visible via `stg_end_recovery` `EvAllTime` (`0x00440968`).
//! 6. `ru73` + companion `ru74` Rooftop (`DramaDemo #88` `mry_yarinaoshi_a`): indoor `2x2` companion map rendered.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, mat4_mul,
    parse_anm,
};
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::campaign::{
    build_prop_world_matrix, evaluate_stage_model_props, evaluate_stage_room_npcs,
    resolve_canonical_stage_entry_pose,
};
use sh2_core::events::stageparts::{stageparts_tick, StagePartsContext, StagePartsState};
use sh2_core::events::EventFlags;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{
    GpuMap, GpuSkeletalMesh, MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem,
};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

fn build_map_bind_groups(
    ctx: &RenderContext,
    map: &MapFile,
    label_prefix: &str,
) -> Vec<Arc<wgpu::BindGroup>> {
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
                        Some(&format!("{label_prefix}_mat_{i}")),
                    );
                }
            }
            Arc::clone(&ctx.default_texture_bind_group)
        })
        .collect()
}

fn load_skeletal_mesh(
    ctx: &RenderContext,
    root: &Path,
    mdl_rel: &str,
) -> (ModelFile, GpuSkeletalMesh, Vec<Arc<wgpu::BindGroup>>) {
    let bytes = std::fs::read(root.join(mdl_rel)).unwrap_or_else(|e| panic!("read {mdl_rel}: {e}"));
    let mut mdl = parse_mdl(&bytes).unwrap_or_else(|e| panic!("parse {mdl_rel}: {e}"));
    let mut bgs: Vec<Arc<wgpu::BindGroup>> = Vec::new();
    let mut tid_to_slot = std::collections::HashMap::new();
    let mut tids: Vec<u32> = mdl.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        if let Some(tex) = mdl.textures.get(&tid) {
            if let Ok(rgba) = tex.to_rgba() {
                let slot = bgs.len() as u16;
                bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{mdl_rel}_tex_{tid}")),
                ));
                tid_to_slot.insert(tid, slot);
            }
        }
    }
    for pr in &mut mdl.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let gpu = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &mdl,
    );
    (mdl, gpu, bgs)
}

fn evaluate_npc_frame0_skins(
    mdl: &ModelFile,
    anm_bytes: &[u8],
    pos_mm: [f32; 3],
    yaw_rad: f32,
) -> Vec<[[f32; 4]; 4]> {
    let anm = parse_anm(anm_bytes, mdl.bone_count, &mdl.parents).expect("parse npc anm");
    let bind_locals = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut pose = Vec::new();
    let mut skins = Vec::new();
    evaluate_pose_into(&mdl.parents, &bind_locals, &anm.frames[0], &mut pose);
    compute_skin_matrices_with_inv_into(&pose, &mdl.inv_initial_matrices, &mut skins);
    let (sy, cy) = yaw_rad.sin_cos();
    let [px, py, pz] = pos_mm;
    let world = [
        [cy, 0.0, sy, px],
        [0.0, 1.0, 0.0, py],
        [-sy, 0.0, cy, pz],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for m in &mut skins {
        *m = mat4_mul(world, *m);
    }
    skins
}

fn setup_camera_and_lighting(
    ctx: &RenderContext,
    eye: glam::Vec3,
    target: glam::Vec3,
    area_prefix: &str,
    room_no: u16,
    flashlight_suppressed: bool,
    is_dark_room: bool,
) {
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        58.0_f32.to_radians(),
        640.0 / 360.0,
        25.0,
        120_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), eye);

    let draw_env = sh2_core::lighting::lookup_draw_env(area_prefix, room_no);
    let mut pool = CharacterLightPool::new();
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.2,
            is_dark_room,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);
}

#[test]
fn sh2_259_visual_proof_bw01_hp01_and_ru73_ru74() {
    let Some(root) = game_root() else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.set_room_clear_color(true, None);
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);

    // 1. Pete's Bowl-O-Rama (`bw01.map`) — Demo #25 (`bp_edi_1`) lighting with `flashlight_suppressed: true`.
    let bw01_map = loader
        .load_vanilla_map("bg/bw/bw01.map", "bw01")
        .expect("load bw01.map");
    let bw01_gpu = GpuMap::from_map(&ctx.device, &bw01_map);
    let bw01_bgs = build_map_bind_groups(&ctx, &bw01_map, "bw01");
    let bw_eye = glam::Vec3::new(14_050.0, -1_400.0, 16_500.0);
    let bw_target = glam::Vec3::new(15_148.0, -600.0, 17_450.0);
    setup_camera_and_lighting(&ctx, bw_eye, bw_target, "bw", 1, true, false);
    ctx.render_scene(Some(&bw01_gpu), Some(&bw01_bgs), &[]);
    let rgba_demo25 = readback_ldr_rgba8(&ctx);
    let luma_demo25 = mean_luma(&rgba_demo25);
    assert!(
        luma_demo25 > 12.0,
        "bw01 Demo #25 with flashlight_suppressed=true must not be pitch black (luma={luma_demo25:.2})"
    );
    if let Some(ref d) = out_dir {
        save_png_rgba(
            &d.join("sh2_259_bw01_demo25_lighting.png"),
            640,
            360,
            &rgba_demo25,
        );
    }

    // 2. Pete's Bowl-O-Rama — Demo #26 (`bp_edi_2`) static `piz.mdl` (`0x055c`) prop.
    let flags_bw_pre = EventFlags::new();
    let bw_props = evaluate_stage_model_props(15, &flags_bw_pre);
    let piz_prop = bw_props
        .iter()
        .find(|p| p.kind == 0x055c)
        .expect("Stage 15 must emit piz.mdl (0x055c) before flag 251");
    let (piz_mdl, piz_gpu, piz_bgs) = load_skeletal_mesh(&ctx, &root, piz_prop.mdl_rel_path);
    let piz_world =
        build_prop_world_matrix(piz_prop.kind, piz_prop.position_mm, piz_prop.rotation_rad);
    let piz_skins = vec![piz_world; piz_mdl.bone_count.max(1)];
    let piz_pos = glam::Vec3::from_array(piz_prop.position_mm);
    setup_camera_and_lighting(
        &ctx,
        piz_pos + glam::Vec3::new(-900.0, -700.0, -900.0),
        piz_pos,
        "bw",
        1,
        false,
        false,
    );
    let piz_draw: [SkeletalDrawItem<'_>; 1] = [(&piz_gpu, &piz_skins, Some(&piz_bgs))];
    ctx.render_scene(Some(&bw01_gpu), Some(&bw01_bgs), &piz_draw);
    let rgba_demo26 = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&rgba_demo26) > 12.0);
    if let Some(ref d) = out_dir {
        save_png_rgba(
            &d.join("sh2_259_bw01_demo26_pizza_prop.png"),
            640,
            360,
            &rgba_demo26,
        );
    }

    // 3. Pete's Bowl-O-Rama — Post-`bp_edi_1` seated Eddie (`0x0108`) + `b_piz` (`0x042e`).
    let mut flags_bw_post = EventFlags::new();
    flags_bw_post.set(159, true);
    let bw_npcs = evaluate_stage_room_npcs(15, &flags_bw_post);
    assert_eq!(bw_npcs.len(), 2);
    let (edi_mdl, edi_gpu, edi_bgs) =
        load_skeletal_mesh(&ctx, &root, bw_npcs[0].kind.mdl_rel_path());
    let edi_anm_bytes =
        std::fs::read(root.join(bw_npcs[0].anm_rel_path)).expect("read bp_edi_2/hhh_edi.anm");
    let edi_skins = evaluate_npc_frame0_skins(
        &edi_mdl,
        &edi_anm_bytes,
        bw_npcs[0].position_mm,
        bw_npcs[0].yaw_rad,
    );

    let (bpiz_mdl, bpiz_gpu, bpiz_bgs) =
        load_skeletal_mesh(&ctx, &root, bw_npcs[1].kind.mdl_rel_path());
    let bpiz_anm_bytes =
        std::fs::read(root.join(bw_npcs[1].anm_rel_path)).expect("read bp_edi_2/b_piz.anm");
    let bpiz_skins = evaluate_npc_frame0_skins(
        &bpiz_mdl,
        &bpiz_anm_bytes,
        bw_npcs[1].position_mm,
        bw_npcs[1].yaw_rad,
    );

    setup_camera_and_lighting(&ctx, bw_eye, bw_target, "bw", 1, false, false);
    let post_draws: [SkeletalDrawItem<'_>; 3] = [
        (&edi_gpu, &edi_skins, Some(&edi_bgs)),
        (&bpiz_gpu, &bpiz_skins, Some(&bpiz_bgs)),
        (&piz_gpu, &piz_skins, Some(&piz_bgs)),
    ];
    ctx.render_scene(Some(&bw01_gpu), Some(&bw01_bgs), &post_draws);
    let rgba_eddie = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&rgba_eddie) > 12.0);
    if let Some(ref d) = out_dir {
        save_png_rgba(
            &d.join("sh2_259_bw01_post_cutscene_eddie.png"),
            640,
            360,
            &rgba_eddie,
        );
    }

    // 4. Brookhaven Hospital 1F (`hp01.map`) — Stage 14 -> Stage 18 canonical entry pose.
    let hp01_map = loader
        .load_vanilla_map("bg/hp/hp01.map", "hp01")
        .expect("load hp01.map");
    let hp01_gpu = GpuMap::from_map(&ctx.device, &hp01_map);
    let hp01_bgs = build_map_bind_groups(&ctx, &hp01_map, "hp01");
    let (hp_pos, _) = resolve_canonical_stage_entry_pose(18);
    let hp_eye = glam::Vec3::new(hp_pos[0] + 1_200.0, -1_600.0, hp_pos[2] + 1_800.0);
    let hp_target = glam::Vec3::new(hp_pos[0], -1_000.0, hp_pos[2]);
    setup_camera_and_lighting(&ctx, hp_eye, hp_target, "hp", 1, false, false);
    ctx.render_scene(Some(&hp01_gpu), Some(&hp01_bgs), &[]);
    let rgba_hp01 = readback_ldr_rgba8(&ctx);
    let luma_hp01 = mean_luma(&rgba_hp01);
    assert!(
        luma_hp01 > 8.0,
        "hp01 canonical spawn view must show lobby geometry, not pitch-black void (luma={luma_hp01:.2})"
    );
    if let Some(ref d) = out_dir {
        save_png_rgba(&d.join("sh2_259_hp01_spawn.png"), 640, 360, &rgba_hp01);
    }

    // 5. Lakeview Hotel Final Boss (`ru73.map` + companion `ru74.map`):
    //    (a) Catwalk metal grating at Y = -2500.0 mm
    //    (b) Rooftop final boss arena at Y = -14500.0 mm with companion `ru74.map` (`DramaDemo #88`).
    let ru73_map = loader
        .load_vanilla_map("bg/ru/ru73.map", "ru73")
        .expect("load ru73.map");
    let mut ru74_map = loader
        .load_vanilla_map("bg/ru/ru74.map", "ru74")
        .expect("load ru74.map");
    if ru74_map.textures.is_empty() {
        for mat in &ru74_map.materials {
            let tid = u32::from(mat.texture_id);
            if let Some(tex) = ru73_map.textures.get(&tid) {
                ru74_map.textures.entry(tid).or_insert_with(|| tex.clone());
            }
        }
    }
    let ru73_gpu = GpuMap::from_map(&ctx.device, &ru73_map);
    let ru73_bgs = build_map_bind_groups(&ctx, &ru73_map, "ru73");
    let ru74_gpu = GpuMap::from_map(&ctx.device, &ru74_map);
    let ru74_bgs = build_map_bind_groups(&ctx, &ru74_map, "ru74");

    let (ru73_min, ru73_max) = {
        let mut mn = glam::Vec3::splat(f32::INFINITY);
        let mut mx = glam::Vec3::splat(f32::NEG_INFINITY);
        for b in &ru73_map.batches {
            for &p in &b.positions {
                let v = glam::Vec3::from_array(p);
                mn = mn.min(v);
                mx = mx.max(v);
            }
        }
        (mn, mx)
    };
    let (ru74_min, ru74_max) = {
        let mut mn = glam::Vec3::splat(f32::INFINITY);
        let mut mx = glam::Vec3::splat(f32::NEG_INFINITY);
        for b in &ru74_map.batches {
            for &p in &b.positions {
                let v = glam::Vec3::from_array(p);
                mn = mn.min(v);
                mx = mx.max(v);
            }
        }
        (mn, mx)
    };
    let ru73_center = (ru73_min + ru73_max) * 0.5;
    let ru74_center = (ru74_min + ru74_max) * 0.5;

    let mut sp_state = StagePartsState::default();
    let empty_flags = EventFlags::new();
    let catwalk_vis = stageparts_tick(
        &mut sp_state,
        &StagePartsContext {
            stage_id: 48,
            room_id: 0x49,
            player_y_mm: -2500.0,
            player_pos_xz: [0.0, 0.0],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 0.0,
            flags: &empty_flags,
            has_blue_gem: false,
            enable_sh2ee_fixes: false,
        },
    )
    .visibility;
    ctx.set_map_visibility_filter(Some(catwalk_vis));
    let cat_eye = glam::Vec3::new(ru73_center.x - 1_500.0, -4_200.0, ru73_center.z + 2_200.0);
    let cat_target = glam::Vec3::new(ru73_center.x, -2_500.0, ru73_center.z);
    setup_camera_and_lighting(&ctx, cat_eye, cat_target, "ru", 73, false, false);
    let maps_both = [
        MapDrawItem::new(&ru73_gpu, Some(&ru73_bgs)),
        MapDrawItem::new(&ru74_gpu, Some(&ru74_bgs)),
    ];
    ctx.render_scene_multi_map(&maps_both, &[]);
    let rgba_catwalk = readback_ldr_rgba8(&ctx);
    assert!(
        mean_luma(&rgba_catwalk) > 4.0,
        "ru73 catwalk at Y=-2500 must render visible grating (luma={:.2})",
        mean_luma(&rgba_catwalk)
    );
    if let Some(ref d) = out_dir {
        save_png_rgba(
            &d.join("sh2_259_ru73_catwalk_y_neg2500.png"),
            640,
            360,
            &rgba_catwalk,
        );
    }

    let roof_vis = stageparts_tick(
        &mut sp_state,
        &StagePartsContext {
            stage_id: 48,
            room_id: 0x49,
            player_y_mm: -14_500.0,
            player_pos_xz: [0.0, 0.0],
            cutscene_id: 0,
            cutscene_frame: 0.0,
            dt_secs: 0.0,
            flags: &empty_flags,
            has_blue_gem: false,
            enable_sh2ee_fixes: false,
        },
    )
    .visibility;
    ctx.set_map_visibility_filter(Some(roof_vis));
    let roof_eye = glam::Vec3::new(
        ru74_center.x - 2_000.0,
        ru74_center.y - 1_800.0,
        ru74_center.z + 3_500.0,
    );
    let roof_target = glam::Vec3::new(ru74_center.x, ru74_center.y, ru74_center.z);
    setup_camera_and_lighting(&ctx, roof_eye, roof_target, "ru", 73, false, false);
    ctx.render_scene_multi_map(&maps_both, &[]);
    let rgba_rooftop = readback_ldr_rgba8(&ctx);
    assert!(
        mean_luma(&rgba_rooftop) > 4.0,
        "ru73+ru74 rooftop must render companion ru74 geometry (luma={:.2})",
        mean_luma(&rgba_rooftop)
    );
    if let Some(ref d) = out_dir {
        save_png_rgba(
            &d.join("sh2_259_ru73_ru74_rooftop_demo88.png"),
            640,
            360,
            &rgba_rooftop,
        );
    }
}
