//! `SH2-445` visual proofs for:
//! - `ps01` (`note_20261229_132416`): before (chest pocket bug) vs `ClassicPs2Stencil` (`Ps2Authentic`)
//!   vs 2-pass separable bilateral blur (`EnhancedEditionSoft`, `radius = dims.y * 4 / 256`, no 12 px cap).
//! - `ru25` (`note_20261229_131518`): James + held Hunting Rifle (`wp_riflgun.mdl`/`wp_riflgun.kg1`
//!   `0x806`) casting from `RU[5]` `pt[0] = (-20000, -4000, 22000)` instead of backward from chest pocket.

use glam::{Mat4, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::config::ShadowQualityMode;
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::shadow::{
    build_character_shadow_volumes_with_options, resolve_character_shadow_light,
    sh2shd_drop_shadow_light_dir, CharacterShadowBuildInput, CharacterShadowLightInput,
    DropShadowBuildOptions, ShadowCompositeMode, ShadowOffWork, ShadowVolumeScratch,
    ShadowVolumeVertex, PC_DROP_SHADOW_FLOOR_BIAS_MM,
};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

use crate::harness::{
    build_map_gpu, build_weapon_matrices, load_rig, proof_out_dir, readback_ldr,
    room_fill_spotlight, save_png, skin_and_world_bones, stitch_h,
};

fn setup_cam(ctx: &RenderContext, eye: Vec3, target: Vec3, w: u32, h: u32, fov_deg: f32) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(fov_deg.to_radians(), w as f32 / h as f32, 20.0, 40_000.0);
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        flags: 0,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn build_stencil(
    kg: &sh2_assets::formats::kg::KgFile,
    bones: &[[[f32; 4]; 4]],
    chara_id: u16,
    stage_id: i16,
    room_id: i16,
    caller_shadow_type: i16,
    plr: Vec3,
    eye: Vec3,
    light_pos: Vec3,
    spot_dir: Vec3,
    has_valid_point_light: bool,
    point_light_far_mm: Option<f32>,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut drop_dummy = Vec::new();
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg,
            bone_matrices: bones,
            chara_id,
            sub_id: 0,
            stage_id,
            room_id,
            caller_shadow_type,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: plr,
            ground_y_mm: 0.0,
            view_pos_mm: eye,
            light_pos_mm: light_pos,
            parallel_light_dir: None,
            drop_light_dir: sh2shd_drop_shadow_light_dir(0),
            drop_floor_bias_mm: PC_DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        DropShadowBuildOptions {
            spot_light_dir: spot_dir,
            has_valid_point_light,
            point_light_far_mm,
            ..Default::default()
        },
        &mut shadow_off,
        &mut scratch,
        out,
        &mut drop_dummy,
    );
}

#[test]
fn sh2_445_ps01_and_ru25_point_light_direction_and_soft_bilateral_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ps/ps01.map").exists()
        || !resolver.data_dir.join("bg/ru/ru25.map").exists()
    {
        return;
    }
    let (w, h) = (1920u32, 1080u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.update_fog(&FogUniforms::default());

    let jms = load_rig(
        &ctx,
        &resolver,
        "chr/jms/hll_jms.mdl",
        "chr/jms/jms_basic1.anm",
        Some("chr/jms/hhh_jms.kg1"),
    );
    let rifle = load_rig(
        &ctx,
        &resolver,
        "chr/wp/wp_riflgun.mdl",
        "chr/wp/jms_weapon.anm",
        Some("chr/wp/wp_riflgun.kg1"),
    );
    let jms_kg = jms.kg1.as_ref().expect("hhh_jms.kg1");
    let rifle_kg = rifle.kg1.as_ref().expect("wp_riflgun.kg1");

    // === PS01 (`note_20261229_132416`) ===
    let (ps01_map, ps01_bgs) = build_map_gpu(&ctx, &resolver.data_dir, "bg/ps/ps01.map", "ps01");
    let ps01_env = lookup_draw_env("PS", 1).expect("ps01 env");
    let plr = Vec3::new(-20_977.8, 0.0, 21_936.6);
    let yaw = 142.2_f32.to_radians();
    let eye = Vec3::new(-19_860.0, -1509.9, 21_874.0);
    let chest_pos = plr + Vec3::new(yaw.sin() * 95.0, -1100.0, yaw.cos() * 95.0);
    let (jms_skin, jms_bones) = skin_and_world_bones(&jms, 6, plr, yaw);
    let (wp_skin, wp_bones) = build_weapon_matrices(&jms_bones[0x23], &rifle);
    let dir = Vec3::new(yaw.sin(), 0.25, yaw.cos()).normalize();
    setup_cam(&ctx, eye, plr + Vec3::new(0.0, -900.0, 0.0), w, h, 46.0);
    // Illuminate the green wallpaper behind James so both the bug dome & soft blur read clearly.
    ctx.update_spotlight(&room_fill_spotlight(
        chest_pos,
        dir,
        [1.1, 1.0, 0.9, 0.6],
        [3.6, 3.8, 3.2],
        0.55,
    ));

    let resolved = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 0xb,
        room_id: 0x01,
        chara_id: 0x100,
        chara_pos_mm: plr,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(ps01_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: chest_pos,
    });
    assert!(resolved.has_valid_point_light);
    assert!((resolved.light_pos_mm - Vec3::new(-20_597.15, -1600.0, 21_388.4)).length() < 1.0);

    let mut stencil_bug = Vec::new();
    let mut stencil_fix = Vec::new();
    build_stencil(
        jms_kg,
        &jms_bones,
        0x100,
        0xb,
        0x01,
        5,
        plr,
        eye,
        chest_pos,
        dir,
        true,
        None,
        &mut stencil_bug,
    );
    build_stencil(
        rifle_kg,
        &wp_bones,
        0x806,
        0xb,
        0x01,
        5,
        plr,
        eye,
        chest_pos,
        dir,
        true,
        None,
        &mut stencil_bug,
    );
    build_stencil(
        jms_kg,
        &jms_bones,
        0x100,
        0xb,
        0x01,
        resolved.caller_shadow_type,
        plr,
        eye,
        resolved.light_pos_mm,
        dir,
        resolved.has_valid_point_light,
        resolved.point_light_far_mm,
        &mut stencil_fix,
    );
    build_stencil(
        rifle_kg,
        &wp_bones,
        0x806,
        0xb,
        0x01,
        resolved.caller_shadow_type,
        plr,
        eye,
        resolved.light_pos_mm,
        dir,
        resolved.has_valid_point_light,
        resolved.point_light_far_mm.map(|f| f * 1.2),
        &mut stencil_fix,
    );
    println!(
        "[SH2-445 ps01] stencil verts: bug(chest)={} fix(pt[0])={}",
        stencil_bug.len(),
        stencil_fix.len()
    );

    let draws = [
        (&jms.gpu, jms_skin.as_slice(), Some(jms.bgs.as_slice())),
        (&rifle.gpu, wp_skin.as_slice(), Some(rifle.bgs.as_slice())),
    ];
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.78, 0.5);
    ctx.set_shadow_blur_opacity(0.78);
    ctx.update_shadow_volumes(&stencil_bug, &[], 0.78);
    ctx.render_scene(Some(&ps01_map), Some(&ps01_bgs), &draws);
    let p_bug = readback_ldr(&ctx);

    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.78, 1.0);
    ctx.set_shadow_blur_opacity(0.78);
    ctx.update_shadow_volumes(&stencil_fix, &[], 0.78);
    ctx.render_scene(Some(&ps01_map), Some(&ps01_bgs), &draws);
    let p_ps2 = readback_ldr(&ctx);

    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.78, 0.5);
    ctx.set_shadow_blur_opacity(0.78);
    ctx.update_shadow_volumes(&stencil_fix, &[], 0.78);
    ctx.render_scene(Some(&ps01_map), Some(&ps01_bgs), &draws);
    let p_enh = readback_ldr(&ctx);

    let diff_ps2_enh: usize = p_ps2
        .as_chunks::<4>()
        .0
        .iter()
        .zip(p_enh.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    println!("[SH2-445 ps01] ClassicPs2Stencil vs EnhancedEditionSoft diff_px={diff_ps2_enh}");
    assert!(
        diff_ps2_enh > 200,
        "2-pass separable bilateral blur must visibly differ from ClassicPs2Stencil (diff_px={diff_ps2_enh})"
    );

    if let Some(ref d) = proof_out_dir() {
        save_png(d, "sh2_445_ps01_before_chest_bug.png", w, h, &p_bug);
        save_png(d, "sh2_445_ps01_vanilla_ps2.png", w, h, &p_ps2);
        save_png(d, "sh2_445_ps01_enhanced_soft.png", w, h, &p_enh);
        save_png(
            d,
            "sh2_445_ps01_compare.png",
            w * 3,
            h,
            &stitch_h(w, h, &[&p_bug, &p_ps2, &p_enh]),
        );
    }

    // === RU25 (`note_20261229_131518`): James + held Hunting Rifle ===
    let (ru25_map, ru25_bgs) = build_map_gpu(&ctx, &resolver.data_dir, "bg/ru/ru25.map", "ru25");
    let ru25_env = lookup_draw_env("RU", 25).expect("ru25 env");
    let r_plr = Vec3::new(-19_534.7, -25.0, 20_288.6);
    let r_yaw = (-34.3_f32).to_radians();
    let r_eye = Vec3::new(-19_191.1, -1412.5, 19_411.8);
    let r_chest = r_plr + Vec3::new(r_yaw.sin() * 95.0, -1100.0, r_yaw.cos() * 95.0);
    let r_dir = Vec3::new(r_yaw.sin(), 0.25, r_yaw.cos()).normalize();
    let (r_skin, r_bones) = skin_and_world_bones(&jms, 3, r_plr, r_yaw);
    let (r_wp_skin, r_wp_bones) = build_weapon_matrices(&r_bones[0x23], &rifle);
    // Pull back slightly above James so the backward chest-pocket shadow on the rug is clearly framed.
    let r_view_eye = Vec3::new(-18_650.0, -1850.0, 18_850.0);
    setup_cam(
        &ctx,
        r_view_eye,
        r_plr + Vec3::new(0.0, -550.0, 0.0),
        w,
        h,
        50.0,
    );
    ctx.update_spotlight(&room_fill_spotlight(
        r_chest,
        r_dir,
        [1.1, 0.95, 0.85, 0.6],
        [1.5, 1.25, 1.15],
        0.55,
    ));
    let r_res = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 0xd,
        room_id: 0x19,
        chara_id: 0x100,
        chara_pos_mm: r_plr,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(ru25_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: r_chest,
    });
    assert!(r_res.has_valid_point_light);
    assert!((r_res.light_pos_mm - Vec3::new(-20_000.0, -4000.0, 22_000.0)).length() < 1.0);

    let mut ru_bug = Vec::new();
    let mut ru_fix = Vec::new();
    build_stencil(
        jms_kg,
        &r_bones,
        0x100,
        0xd,
        0x19,
        5,
        r_plr,
        r_eye,
        r_chest,
        r_dir,
        true,
        None,
        &mut ru_bug,
    );
    build_stencil(
        rifle_kg,
        &r_wp_bones,
        0x806,
        0xd,
        0x19,
        5,
        r_plr,
        r_eye,
        r_chest,
        r_dir,
        true,
        None,
        &mut ru_bug,
    );
    build_stencil(
        jms_kg,
        &r_bones,
        0x100,
        0xd,
        0x19,
        r_res.caller_shadow_type,
        r_plr,
        r_eye,
        r_res.light_pos_mm,
        r_dir,
        r_res.has_valid_point_light,
        r_res.point_light_far_mm,
        &mut ru_fix,
    );
    build_stencil(
        rifle_kg,
        &r_wp_bones,
        0x806,
        0xd,
        0x19,
        r_res.caller_shadow_type,
        r_plr,
        r_eye,
        r_res.light_pos_mm,
        r_dir,
        r_res.has_valid_point_light,
        r_res.point_light_far_mm.map(|f| f * 1.2),
        &mut ru_fix,
    );
    println!(
        "[SH2-445 ru25] James+rifle stencil verts: bug(chest)={} fix(pt[0])={} light={:?}",
        ru_bug.len(),
        ru_fix.len(),
        r_res.light_pos_mm
    );

    let r_draws = [
        (&jms.gpu, r_skin.as_slice(), Some(jms.bgs.as_slice())),
        (&rifle.gpu, r_wp_skin.as_slice(), Some(rifle.bgs.as_slice())),
    ];
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.78, 0.5);
    ctx.set_shadow_blur_opacity(0.78);
    ctx.update_shadow_volumes(&ru_bug, &[], 0.78);
    ctx.render_scene(Some(&ru25_map), Some(&ru25_bgs), &r_draws);
    let ru_before = readback_ldr(&ctx);
    ctx.update_shadow_volumes(&ru_fix, &[], 0.78);
    ctx.render_scene(Some(&ru25_map), Some(&ru25_bgs), &r_draws);
    let ru_after = readback_ldr(&ctx);
    let ru_diff_px: usize = ru_before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ru_after.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    println!("[SH2-445 ru25] before(chest) vs after(pt[0]) diff_px={ru_diff_px}");
    if let Some(ref d) = proof_out_dir() {
        save_png(d, "sh2_445_ru25_before.png", w, h, &ru_before);
        save_png(d, "sh2_445_ru25_after.png", w, h, &ru_after);
        save_png(
            d,
            "sh2_445_ru25_compare.png",
            w * 2,
            h,
            &stitch_h(w, h, &[&ru_before, &ru_after]),
        );
    }
}
