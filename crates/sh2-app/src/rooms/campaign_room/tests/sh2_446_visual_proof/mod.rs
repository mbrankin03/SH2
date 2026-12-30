//! Layer 3/4 offscreen visual proof & retail-asset verification for `SH2-446`:
//! 1. Verifies `x_jlight.mdl` (`0x0705`) front-lens Z vs. `shGetJamesLightInfo` (`0x00187850`)
//!    `flash_pos` and `sh2pc.exe` `FUN_00511520` (`0x00511520`) prism front apex (`+6.0 mm Z`).
//! 2. Proves 1x1 `center_only` self-occludes behind a thin lens while `FUN_00511520` 6-vertex
//!    prism passes Reverse-Z cleanly, and fully occluded prisms discard 100%.
//! 3. Renders playtest poses (`ap30` `131841` & `131936`, `hp01` `132201`) in both
//!    `Ai4kMaster + NativeEnhanced` (binding real 4K `normal/{1503,1244,1245}.dds`) and
//!    `OriginalPs2 + Ps2Authentic`.

mod cb03_neck_seam;
pub(super) mod helpers;

use glam::{Mat4, Vec3};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{
    build_prop_world_matrix, evaluate_room_fake_spot, evaluate_stage_model_props,
};
use sh2_core::events::EventFlags;
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_room_darkness, lookup_draw_env,
    packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::effects::{generate_procedural_lens_flare_rgba, GpuLensFlareQuad};
use sh2_renderer::light::character_pool::{
    is_bg_is_out, populate_common_character_lights, CharacterLightFrameContext,
    CharacterSpotSnapshot,
};
use sh2_renderer::light::{CharacterLightPool, ParallelLightParams, SpotlightUniforms};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::sh2_424_lighting_visual_proof::{
    configure_proof_mode, mean_luma, skin_static_actor_at, upload_room_fog, PROOF_H, PROOF_W,
};
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};
use helpers::{
    load_chr_with_quality, max_channel_diff, mode_profile_quality, print_x_jlight_ray_hits,
    render_ap30_flare_comparison, setup_fps_flashlight, static_prop_skin,
};

#[test]
fn test_sh2_446_prism_flare_and_pbr_matte_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    let Some(base_root) = resolver.data_dir.parent() else {
        return;
    };
    if !resolver.data_dir.join("bg/ap/ap30.map").exists()
        || !resolver.data_dir.join("bg/hp/hp01.map").exists()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        ..Default::default()
    }) else {
        return;
    };

    // Upload authentic retail `pic/effect/lens_flare.tbn2` (fallback procedural 128x128) and
    // dump it to the proof directory to inspect the octagonal halo ring sub-texture directly.
    let flare_tl = TextureLoader::new(resolver.data_dir.clone(), Some(base_root.join("sh2e")));
    if let Ok(tex) = flare_tl.load_texture_for_quality("pic/effect/lens_flare.tbn2", false, false) {
        save_preview_png_in_env_dir(
            "SH2_446_PROOF_DIR",
            "lens_flare_tbn2_atlas.png",
            &tex.rgba,
            tex.width as u32,
            tex.height as u32,
        );
        ctx.upload_lens_flare_texture(&tex.rgba, tex.width as u32, tex.height as u32);
    } else {
        let fb = generate_procedural_lens_flare_rgba(128);
        ctx.upload_lens_flare_texture(&fb, 128, 128);
    }

    // 1. Verify `x_jlight.mdl` (`0x0705`) front-lens Z vs `flash_pos` & `FUN_00511520` apex `v2`.
    let props = evaluate_stage_model_props(7, &EventFlags::new());
    let mne_spawn = props.iter().find(|s| s.kind == 0x0516).expect("0x0516 mne");
    let jl_spawn = props
        .iter()
        .find(|s| s.kind == 0x0705)
        .expect("0x0705 x_jlight");
    let jl_raw =
        parse_mdl(&std::fs::read(resolver.data_dir.join("chr/item/x_jlight.mdl")).unwrap())
            .unwrap();
    let jl_mat = Mat4::from_cols_array_2d(&build_prop_world_matrix(
        jl_spawn.kind,
        jl_spawn.position_mm,
        jl_spawn.rotation_rad,
    ))
    .transpose();
    let ap30_env = lookup_draw_env("AP", 30).expect("AP 30");
    let bg = evaluate_room_fake_spot(7, "ap30", 0x17, false).expect("ap30 bg spot");
    let bg_dir = Vec3::from_array(bg.direction).normalize_or(Vec3::Z);
    let flash_pos = Vec3::new(
        bg.position[0],
        bg.position[1] + bg_dir.y * 50.0 - 3.0,
        bg.position[2] + bg_dir.z * 50.0 - 20.0,
    );
    let mut jl_lens_max_z = f32::NEG_INFINITY;
    for p in &jl_raw.vertices.positions {
        let wp = jl_mat.transform_point3(Vec3::from_array(*p));
        if (wp.x - flash_pos.x).abs() < 15.0 && (wp.y - flash_pos.y).abs() < 15.0 {
            jl_lens_max_z = jl_lens_max_z.max(wp.z);
        }
    }
    assert!(
        flash_pos.z + 6.0 > jl_lens_max_z && jl_lens_max_z > flash_pos.z,
        "FUN_00511520 front apex must clear x_jlight lens_max_z={jl_lens_max_z:.3}"
    );
    print_x_jlight_ray_hits(
        "131841_center",
        &jl_raw,
        jl_mat,
        Vec3::new(-20_550.0, -1_000.0, 21_000.0),
        flash_pos,
    );
    print_x_jlight_ray_hits(
        "closeup_center",
        &jl_raw,
        jl_mat,
        Vec3::new(-20_000.0, -714.06, 20_320.0),
        flash_pos,
    );
    print_x_jlight_ray_hits(
        "closeup_prism_v2",
        &jl_raw,
        jl_mat,
        Vec3::new(-20_000.0, -714.06, 20_320.0),
        flash_pos + Vec3::new(0.0, 3.0, 6.0),
    );
    print_x_jlight_ray_hits(
        "131841_prism_v2",
        &jl_raw,
        jl_mat,
        Vec3::new(-20_550.0, -1_000.0, 21_000.0),
        flash_pos + Vec3::new(0.0, 3.0, 6.0),
    );
    // Also probe ray through exact lens center `y = -688.4` to contrast with `flash_pos.y = -714.06`.
    print_x_jlight_ray_hits(
        "body_center_y688",
        &jl_raw,
        jl_mat,
        Vec3::new(-20_000.0, -688.4, 20_320.0),
        Vec3::new(-20_000.0, -688.4, 20_029.193),
    );

    // 2. Render `ap30` (`131841`, bulb close-up, `131936`) in Vanilla + Enhanced 4K PBR.
    for enhanced in [false, true] {
        let (profile, quality, suffix) = mode_profile_quality(enhanced);
        configure_proof_mode(&ctx, enhanced);
        let map_assets = MapTierAssets::from_map(
            &ctx,
            load_map_for_quality_from_roots_with_fixes("bg/ap/ap30.map", "ap30", quality, enhanced)
                .unwrap(),
        );
        let (jms_gpu, jms_bgs, jms_mdl, jms_anm) = load_chr_with_quality(
            &ctx,
            base_root,
            "chr/jms/hhh_jms.mdl",
            Some("chr/jms/jms_basic1.anm"),
            "hhh_jms.mdl",
            quality,
        )
        .unwrap();
        let (mne_gpu, mne_bgs, mne_mdl, _) = load_chr_with_quality(
            &ctx,
            base_root,
            "chr/item/mne.mdl",
            None,
            "mne.mdl",
            quality,
        )
        .unwrap();
        let (jl_gpu, jl_bgs, jl_mdl, _) = load_chr_with_quality(
            &ctx,
            base_root,
            "chr/item/x_jlight.mdl",
            None,
            "x_jlight.mdl",
            quality,
        )
        .unwrap();
        let mne_skin = static_prop_skin(
            mne_spawn.kind,
            mne_spawn.position_mm,
            mne_spawn.rotation_rad,
            mne_mdl.bone_count,
        );
        let jl_skin = static_prop_skin(
            jl_spawn.kind,
            jl_spawn.position_mm,
            jl_spawn.rotation_rad,
            jl_mdl.bone_count,
        );

        // Pose A (`131841`): before pickup, `bg_spot` ON, `x_jlight` on collar.
        let jms_pos = Vec3::new(-20_000.0, 0.0, 20_377.697);
        let cam_eye = Vec3::new(-20_550.0, -1_000.0, 21_000.0);
        let cam_tgt = Vec3::new(-20_000.0, -760.0, 20_000.0);
        let jms_skin = skin_static_actor_at(
            &jms_mdl,
            jms_anm.as_ref().unwrap(),
            3.25,
            jms_pos,
            std::f32::consts::PI,
        );
        let view = Mat4::look_at_rh(cam_eye, cam_tgt, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 25.0, 20_000.0);
        ctx.update_camera(proj * view, inv_proj, cam_eye);
        let darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id: packed_map_id_from_draw_env(ap30_env),
            room_id: darkness_room_id_from_code("ap30"),
            chapter: ShadowChapter::MainScenario,
            is_dark_room: true,
            has_flashlight: false,
            flashlight_on: false,
            flag_625_set: false,
            world_color_rgb: Some(ap30_env.effective_fog_color_rgb(true)),
            lighting_profile: profile,
        });
        let mut pool = CharacterLightPool::new();
        populate_common_character_lights(&mut pool, Some(ap30_env), true, Vec3::Z, &[], &[]);
        pool.frame_ctx = CharacterLightFrameContext {
            active: true,
            bg_spot: Some(CharacterSpotSnapshot {
                position: Vec3::from_array(bg.position),
                direction: bg_dir,
                color: Vec3::from_array(bg.color),
                inner_cos: PS2_FLASHLIGHT_INNER_COS,
                outer_cos: bg.cos_outer,
                near_mm: bg.near_dist,
                far_mm: bg.far_dist,
            }),
            has_flashlight: false,
            is_day_outdoor: is_bg_is_out(ap30_env.stage_id),
            ..Default::default()
        };
        pool.update_reflections((cam_eye - jms_pos).normalize_or(Vec3::Z), Vec3::NEG_Y);
        let mut u = SpotlightUniforms {
            position: [bg.position[0], bg.position[1], bg.position[2], 1.0],
            direction_inner: [bg_dir.x, bg_dir.y, bg_dir.z, PS2_FLASHLIGHT_INNER_COS],
            color_outer: [bg.color[0], bg.color[1], bg.color[2], bg.cos_outer],
            ambient_tint: [1.0, 1.0, 1.0, darkness.ambient_scale],
            fill_and_range: [0.0, bg.far_dist, darkness.flash_level, 0.0],
            ..Default::default()
        };
        u.set_ps2_falloff(bg.near_dist, bg.far_dist, false);
        u.set_parallel_lights(&[
            ParallelLightParams::default(),
            ParallelLightParams {
                direction: ap30_env.directional_lights[1].direction,
                color: ap30_env.directional_lights[1].color,
                enabled: true,
            },
            ParallelLightParams {
                direction: ap30_env.directional_lights[2].direction,
                color: ap30_env.directional_lights[2].color,
                enabled: true,
            },
        ]);
        u.set_draw_env_constants(ap30_env, 0.0, darkness.flash_level, true, profile);
        ctx.update_spotlight(&u);
        ctx.update_gameplay_character_light_pool(Some((pool, true, false)));
        ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
        ctx.update_clustered_lights(&[]);
        upload_room_fog(&ctx, "ap30", cam_eye.y, jms_pos.y, enhanced);
        let skel: [SkeletalDrawItem<'_>; 3] = [
            (&jms_gpu, &jms_skin, Some(&jms_bgs)),
            (&mne_gpu, &mne_skin, Some(&mne_bgs)),
            (&jl_gpu, &jl_skin, Some(&jl_bgs)),
        ];
        let (_center_img, prism_img, _, p_diff) = render_ap30_flare_comparison(
            &ctx,
            &map_assets,
            &skel,
            proj,
            view,
            flash_pos,
            bg_dir,
            &format!("ap30_131841_{suffix}"),
        );
        assert!(p_diff > 25, "ap30_131841_{suffix} prism flare must render");
        save_preview_png_in_env_dir(
            "SH2_446_PROOF_DIR",
            &format!("ap30_131841_{suffix}.png"),
            &prism_img,
            PROOF_W,
            PROOF_H,
        );

        // Pose B: direct front-on bulb close-up showing glowing white core inside `x_jlight.mdl`.
        let c_eye = Vec3::new(-20_000.0, -714.06, 20_320.0);
        let c_view = Mat4::look_at_rh(c_eye, flash_pos, Vec3::NEG_Y);
        let (c_proj, c_inv) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 20_000.0);
        ctx.update_camera(c_proj * c_view, c_inv, c_eye);
        let c_skel: [SkeletalDrawItem<'_>; 2] = [
            (&mne_gpu, &mne_skin, Some(&mne_bgs)),
            (&jl_gpu, &jl_skin, Some(&jl_bgs)),
        ];
        let (cc_img, cp_img, _, cp_diff) = render_ap30_flare_comparison(
            &ctx,
            &map_assets,
            &c_skel,
            c_proj,
            c_view,
            flash_pos,
            bg_dir,
            &format!("ap30_closeup_{suffix}"),
        );
        assert!(
            cp_diff > 25,
            "ap30_closeup_{suffix} prism flare must render"
        );
        if enhanced {
            save_preview_png_in_env_dir(
                "SH2_446_PROOF_DIR",
                "ap30_bulb_closeup_center_only.png",
                &cc_img,
                PROOF_W,
                PROOF_H,
            );
            save_preview_png_in_env_dir(
                "SH2_446_PROOF_DIR",
                "ap30_bulb_closeup_prism.png",
                &cp_img,
                PROOF_W,
                PROOF_H,
            );
        }

        // Pose C (`131912`): OTS right-shoulder telemetry pose past James's neck toward couch & dress.
        let p_131912 = Vec3::new(-20_481.64, 0.0, 20_684.902);
        let yaw_131912 = 170.82314_f32.to_radians();
        let eye_131912 = Vec3::new(-20_855.943, -908.4907, 21_197.121);
        let fwd_131912 = Vec3::new(yaw_131912.sin(), 0.0, yaw_131912.cos());
        let tgt_131912 = p_131912 + fwd_131912 * 1800.0 + Vec3::new(0.0, -900.0, 0.0);
        let jms_skin_12 = skin_static_actor_at(
            &jms_mdl,
            jms_anm.as_ref().unwrap(),
            2.5,
            p_131912,
            yaw_131912,
        );
        setup_fps_flashlight(
            &ctx,
            ap30_env,
            "ap30",
            eye_131912,
            tgt_131912,
            p_131912,
            bg.cos_outer,
            profile,
            enhanced,
        );
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &[
                (&jms_gpu, &jms_skin_12, Some(&jms_bgs)),
                (&mne_gpu, &mne_skin, Some(&mne_bgs)),
            ],
        );
        let ots_131912 = readback_ldr(&ctx, &format!("ap30_131912_{suffix}"));
        save_preview_png_in_env_dir(
            "SH2_446_PROOF_DIR",
            &format!("ap30_131912_{suffix}.png"),
            &ots_131912,
            PROOF_W,
            PROOF_H,
        );

        // Pose D (`131936`): FPS facing Mary's dress with flashlight ON.
        setup_fps_flashlight(
            &ctx,
            ap30_env,
            "ap30",
            Vec3::new(-20_378.092, -831.441, 20_601.318),
            Vec3::new(-20_000.0, -760.0, 20_000.0),
            Vec3::new(-20_409.008, 0.0, 20_662.193),
            bg.cos_outer,
            profile,
            enhanced,
        );
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &[(&mne_gpu, &mne_skin, Some(&mne_bgs))],
        );
        let dress_rgba = readback_ldr(&ctx, &format!("ap30_131936_{suffix}"));
        assert!(mean_luma(&dress_rgba) > 1.0);
        save_preview_png_in_env_dir(
            "SH2_446_PROOF_DIR",
            &format!("ap30_131936_{suffix}.png"),
            &dress_rgba,
            PROOF_W,
            PROOF_H,
        );
        ctx.update_gameplay_character_light_pool(None);
    }

    // 3. Render `hp01` (`132201` FPS close-up facing Maria `lll_mar.mdl`) in Vanilla + Enhanced.
    let hp_env = lookup_draw_env("HP", 1).expect("HP 1");
    for enhanced in [false, true] {
        let (profile, quality, suffix) = mode_profile_quality(enhanced);
        configure_proof_mode(&ctx, enhanced);
        let map_assets = MapTierAssets::from_map(
            &ctx,
            load_map_for_quality_from_roots_with_fixes("bg/hp/hp01.map", "hp01", quality, enhanced)
                .unwrap(),
        );
        let (mar_gpu, mar_bgs, mar_mdl, mar_anm) = load_chr_with_quality(
            &ctx,
            base_root,
            "chr/mar/lll_mar.mdl",
            Some("chr/mar/lll_mar.anm"),
            "lll_mar.mdl",
            quality,
        )
        .unwrap();
        let mar_pos = Vec3::new(-20_000.0, 0.0, -16_750.0);
        let mar_skin = skin_static_actor_at(&mar_mdl, mar_anm.as_ref().unwrap(), 1.0, mar_pos, 0.0);
        setup_fps_flashlight(
            &ctx,
            hp_env,
            "hp01",
            Vec3::new(-19_999.64, -834.621, -16_366.575),
            Vec3::new(-20_000.0, -834.0, -16_750.0),
            mar_pos,
            0.642,
            profile,
            enhanced,
        );
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &[(&mar_gpu, &mar_skin, Some(&mar_bgs))],
        );
        let maria_rgba = readback_ldr(&ctx, &format!("hp01_132201_{suffix}"));
        assert!(mean_luma(&maria_rgba) > 1.0);
        save_preview_png_in_env_dir(
            "SH2_446_PROOF_DIR",
            &format!("hp01_132201_{suffix}.png"),
            &maria_rgba,
            PROOF_W,
            PROOF_H,
        );
        // 4. Deterministic differential proof against real `hp01.map` Reverse-Z depth:
        //    when 1x1 center fails (`z = 0.001`) while `FUN_00511520` apex `v2` passes (`z = 0.999`),
        //    `with_center_depth` discards 100% and `with_prism_depth` renders bright.
        if enhanced {
            let white_quad =
                GpuLensFlareQuad::from_rect([0.0, 0.0, 0.4, 0.4], [0.0, 0.0, 0.5, 0.5], [1.0; 4]);
            let skel: [SkeletalDrawItem<'_>; 1] = [(&mar_gpu, &mar_skin, Some(&mar_bgs))];
            ctx.update_lens_flares(&[]);
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel,
            );
            let empty_img = readback_ldr(&ctx, "prism_diff_base");
            ctx.update_lens_flares(&[white_quad.with_center_depth([0.5, 0.5], 0.001)]);
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel,
            );
            let center_blocked = readback_ldr(&ctx, "prism_diff_center_blocked");
            let prism_clear = [
                [0.5, 0.5, 0.001, 1.0],
                [0.5, 0.5, 0.001, 1.0],
                [0.5, 0.5, 0.999, 1.0],
                [0.5, 0.5, 0.001, 1.0],
            ];
            ctx.update_lens_flares(&[white_quad.with_prism_depth([0.5, 0.5], 0.001, prism_clear)]);
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel,
            );
            let prism_passed = readback_ldr(&ctx, "prism_diff_v2_passed");
            ctx.update_lens_flares(&[]);
            let cb_diff = max_channel_diff(&empty_img, &center_blocked);
            let pp_diff = max_channel_diff(&empty_img, &prism_passed);
            assert_eq!(cb_diff, 0, "occluded 1x1 center must discard 100%");
            assert!(
                pp_diff > 50,
                "unoccluded FUN_00511520 front apex v2 must render bright (diff={pp_diff})"
            );
            save_preview_png_in_env_dir(
                "SH2_446_PROOF_DIR",
                "ap30_differential_center_blocked.png",
                &center_blocked,
                PROOF_W,
                PROOF_H,
            );
            save_preview_png_in_env_dir(
                "SH2_446_PROOF_DIR",
                "ap30_differential_prism_v2_passed.png",
                &prism_passed,
                PROOF_W,
                PROOF_H,
            );
            eprintln!("[SH2-446] differential prism proof: center_blocked_diff={cb_diff}, prism_v2_passed_diff={pp_diff}");
        }
        ctx.update_gameplay_character_light_pool(None);
    }
}
