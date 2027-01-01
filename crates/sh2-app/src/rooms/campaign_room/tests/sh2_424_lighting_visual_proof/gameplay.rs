//! Gameplay visual proofs & diagnostics for `SH2-424`:
//! - `ru21` (Note 19): James standing in burning staircase
//! - `ru49` (Notes 26 & 27): Lakeview Hotel 2F Otherworld PS2 Rail + OTS camera
//! - `ps09` (Notes 11 & 12): Silent Hill Historical Society bookshelf shadow
//! - `hp137` (Note 37): Brookhaven Hospital Roof James vs Maria lighting consistency

use glam::{Mat4, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePreDrawInput, MAP_ID_RU21,
};
use sh2_core::lighting::{evaluate_ps2_flashlight_rgb, PS2_FLASHLIGHT_INNER_COS};
use sh2_renderer::light::{
    CharacterLightPool, ParallelLightParams, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::{
    configure_proof_mode, dark_env_and_profile, load_chr_asset, mean_luma, mean_luma_rect,
    skin_static_actor_at, upload_room_fog, upload_room_kg2_shadow_volume, PROOF_H, PROOF_W,
};
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};

#[allow(clippy::too_many_arguments)]
fn render_gameplay_case(
    ctx: &RenderContext,
    data_dir: &std::path::Path,
    rel_map: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    player_pos: Vec3,
    player_yaw_deg: f32,
    cam_eye: Vec3,
    cam_target: Vec3,
    flashlight_on: bool,
    with_maria_pos: Option<Vec3>,
    out_prefix: &str,
) {
    let Some((james_gpu, james_bgs, james_mdl, james_anm)) = load_chr_asset(
        ctx,
        data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    ) else {
        return;
    };
    let maria = with_maria_pos.and_then(|pos| {
        load_chr_asset(ctx, data_dir, "chr/mar/lll_mar.mdl", "chr/mar/lll_mar.anm")
            .map(|a| (a, pos))
    });

    let james_skin = skin_static_actor_at(
        &james_mdl,
        &james_anm,
        1.0,
        player_pos,
        player_yaw_deg.to_radians(),
    );
    let maria_skin = maria
        .as_ref()
        .map(|((_, _, mdl, anm), pos)| skin_static_actor_at(mdl, anm, 1.0, *pos, 0.0));

    for enhanced in [false, true] {
        let (env_ref, darkness, profile, quality) =
            dark_env_and_profile(room_code, area_prefix, room_no, flashlight_on, enhanced);
        let mut env = *env_ref;
        if room_code == "ru21" || room_code == "ru49" {
            let packed = if room_code == "ru21" {
                MAP_ID_RU21
            } else {
                0x000d_0031
            };
            let mut hook = StageDrawHookState::default();
            let predraw = evaluate_stage_predraw_hooks(
                &mut hook,
                &StagePreDrawInput {
                    packed_map_id: packed,
                    cam_pos_mm: cam_eye.to_array(),
                    player_pos_mm: player_pos.to_array(),
                    ticks_30hz: 1,
                    ..Default::default()
                },
            );
            predraw.apply_to_draw_env(&mut env);
        }

        let map = load_map_for_quality_from_roots_with_fixes(rel_map, room_code, quality, enhanced)
            .expect("load gameplay map");
        let map_assets = MapTierAssets::from_map(ctx, map);

        let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 25.0, 20_000.0);
        ctx.update_camera(proj * view, inv_proj, cam_eye);

        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let amb_scale = (env_lum * 2.2).clamp(0.25, 2.2) * darkness.ambient_scale;
        let spot_pos = player_pos + Vec3::new(0.0, -1350.0, 0.0);
        let yaw = player_yaw_deg.to_radians();
        let spot_dir = Vec3::new(yaw.sin(), 0.05, yaw.cos()).normalize();
        let outer_cos = env.flashlight_outer_rad.cos();

        let mut pool = CharacterLightPool::new();
        for (i, dl) in env.directional_lights.iter().enumerate() {
            let col = Vec3::from_array(env.effective_directional_light_color(i));
            let dir = Vec3::from_array(dl.direction).normalize_or(Vec3::Z);
            if i == 0 || col.max_element() > 1e-4 {
                pool.set_parallel(i, dir, col);
            }
        }
        for (i, pt) in env.active_point_lights().iter().take(4).enumerate() {
            pool.set_point(
                3 + i,
                Vec3::from_array(pt.position),
                Vec3::from_array(pt.color),
                pt.near_dist,
                pt.far_dist,
            );
        }
        let fl_rgb = if flashlight_on {
            evaluate_ps2_flashlight_rgb(Some(&env), 1.0, profile)
        } else {
            [0.0; 3]
        };
        if flashlight_on {
            pool.set_spot(
                8,
                spot_pos,
                spot_dir,
                Vec3::from_array(fl_rgb),
                outer_cos,
                (PS2_DEFAULT_FLASHLIGHT_NEAR_MM, darkness.flashlight_reach_mm),
            );
        }
        let mut aux = [ParallelLightParams::default(); 3];
        for i in 1..3 {
            let col = env.effective_directional_light_color(i);
            if col[0].max(col[1]).max(col[2]) > 1e-4 {
                aux[i] = ParallelLightParams {
                    direction: env.directional_lights[i].direction,
                    color: col,
                    enabled: true,
                };
            }
        }
        let mut spot = SpotlightUniforms {
            position: [spot_pos.x, spot_pos.y, spot_pos.z, 1.0],
            direction_inner: [spot_dir.x, spot_dir.y, spot_dir.z, PS2_FLASHLIGHT_INNER_COS],
            color_outer: [fl_rgb[0], fl_rgb[1], fl_rgb[2], outer_cos],
            ambient_tint: [1.0, 1.0, 1.0, amb_scale],
            fill_and_range: [
                darkness.camera_fill_k,
                darkness.flashlight_reach_mm,
                darkness.flash_level,
                0.0,
            ],
            ..Default::default()
        };
        spot.set_parallel_lights(&aux);
        spot.set_ps2_falloff(
            PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            darkness.flashlight_reach_mm,
            false,
        );
        spot.set_primary_spot_prescaled_2x(flashlight_on);
        spot.set_gun_and_dark_trim(0.0, darkness.flash_level, true);
        spot.set_draw_env_constants(&env, 0.0, darkness.flash_level, true, profile);

        ctx.update_gameplay_character_light_pool(Some((pool, true, false)));
        ctx.update_jms_gun_light(sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
        ctx.update_spotlight(&spot);
        ctx.update_clustered_lights(&[]);
        let sh_verts = if env.shadow_dense != 0 {
            upload_room_kg2_shadow_volume(
                ctx,
                data_dir,
                room_code,
                env.stage_id as i16,
                room_no as i16,
                flashlight_on,
                if flashlight_on {
                    spot_dir.to_array()
                } else {
                    env.directional_lights[0].direction
                },
                spot_pos.to_array(),
                outer_cos,
                cam_eye.to_array(),
                player_pos.z,
                0.5,
            )
        } else {
            ctx.update_shadow_volumes(&[], &[], 0.5);
            0
        };
        ctx.set_room_clear_color(
            true,
            Some(env.effective_clear_color_rgba(true, false, false)),
        );
        configure_proof_mode(ctx, enhanced);
        upload_room_fog(ctx, room_code, cam_eye.y, player_pos.y, enhanced);

        let mut skel_items: Vec<SkeletalDrawItem<'_>> = Vec::new();
        skel_items.push((&james_gpu, &james_skin, Some(&james_bgs)));
        if let (Some(((m_gpu, m_bgs, _, _), _)), Some(ref m_skin)) = (&maria, &maria_skin) {
            skel_items.push((m_gpu, m_skin, Some(m_bgs)));
        }

        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &skel_items,
        );
        let rgba = readback_ldr(ctx, out_prefix);
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        let mean = mean_luma(&rgba);
        let center_l = mean_luma_rect(&rgba, PROOF_W, [220, 100, 420, 260]);
        eprintln!(
            "[SH2-424] {out_prefix}_{tag}: mean={mean:.2} center={center_l:.2} fl={} c19={:?} fill_k={:.5} trim={:.2} sh_verts={} char_amb={:?}",
            flashlight_on,
            [spot.map_ambient_c19[0], spot.map_ambient_c19[1], spot.map_ambient_c19[2]],
            darkness.camera_fill_k,
            darkness.flash_level,
            sh_verts,
            [spot.char_global_ambient[0], spot.char_global_ambient[1], spot.char_global_ambient[2]],
        );
        assert!(
            enhanced || mean > 0.5,
            "{out_prefix}_{tag} rendered unexpectedly blank (mean={mean:.2})"
        );
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("{out_prefix}_{tag}.png"),
            &rgba,
            PROOF_W,
            PROOF_H,
        );

        // Apples-to-apples pre-fix vs post-fix comparison on `hp137` with Maria present in BOTH
        // frames: `2.0 * GUN_LIGHT_JMS_BASE_OFFSET` feeds `(0.15 - 0.075) = 0.075` into James's
        // `gun_and_dark_trim[0]` (reproducing the exact pre-fix `+0.0375` idle boost).
        if out_prefix == "sh2_424_hp137_fl_off" {
            assert!(
                maria.is_some(),
                "hp137 apples-to-apples proof requires Maria (`lll_mar.mdl`/`lll_mar.anm`)"
            );
            ctx.update_jms_gun_light(2.0 * sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel_items,
            );
            let before_rgba = readback_ldr(ctx, "hp137_sim_before");
            ctx.update_jms_gun_light(sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
            let james_rect = [310, 115, 365, 225];
            let l_after = mean_luma_rect(&rgba, PROOF_W, james_rect);
            let l_before = mean_luma_rect(&before_rgba, PROOF_W, james_rect);
            eprintln!(
                "[SH2-424] hp137_{tag} apples-to-apples James rect={james_rect:?}: sim_before={l_before:.2} after={l_after:.2}"
            );
            assert!(
                l_before > l_after,
                "Idle 0.075 subtraction must lower James luma vs pre-fix +0.075 ({tag}: before={l_before:.2}, after={l_after:.2})"
            );
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                &format!("sh2_424_hp137_fl_off_sim_before_{tag}.png"),
                &before_rgba,
                PROOF_W,
                PROOF_H,
            );
        }
    }
}

#[test]
fn sh2_424_gameplay_lighting_proofs() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru49.map").exists()
        || !resolver.data_dir.join("bg/ps/ps09.map").exists()
        || !resolver.data_dir.join("bg/hp/hp137.map").exists()
    {
        eprintln!("[SH2-424] Skipping gameplay proofs: retail assets missing");
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // Note 19: `ru21` James standing in Burning Staircase
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/ru/ru21.map",
        "ru21",
        "RU",
        21,
        Vec3::new(-100_113.125, -5.0, -79_154.05),
        0.8,
        Vec3::new(-100_000.0, -1964.41, -76_900.0),
        Vec3::new(-100_113.125, -1100.0, -79_154.05),
        false,
        None,
        "sh2_424_ru21_james",
    );
    // Note 26: `ru49` PS2 Rail (flashlight OFF)
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/ru/ru49.map",
        "ru49",
        "RU",
        49,
        Vec3::new(98_750.79, 0.0, -19_629.885),
        -114.1,
        Vec3::new(98_707.03, -1254.52, -20_016.541),
        Vec3::new(98_750.79, -1000.0, -19_629.885),
        false,
        None,
        "sh2_424_ru49_rail_off",
    );
    // Note 26: `ru49` PS2 Rail (flashlight ON)
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/ru/ru49.map",
        "ru49",
        "RU",
        49,
        Vec3::new(98_273.95, 0.0, -19_938.2),
        93.5,
        Vec3::new(99_920.96, -1262.50, -20_037.084),
        Vec3::new(98_273.95, -1100.0, -19_938.2),
        true,
        None,
        "sh2_424_ru49_rail_on",
    );
    // Note 27: `ru49` OTS behind James (flashlight OFF)
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/ru/ru49.map",
        "ru49",
        "RU",
        49,
        Vec3::new(98_273.95, 0.0, -19_938.2),
        93.5,
        Vec3::new(96_900.0, -1550.0, -20_020.0),
        Vec3::new(98_273.95, -1150.0, -19_938.2),
        false,
        None,
        "sh2_424_ru49_ots_off",
    );
    // Note 11/12: `ps09` bookshelf shadow (exact playtest pos/cam)
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/ps/ps09.map",
        "ps09",
        "PS",
        9,
        Vec3::new(-11_416.258, 0.0, 117_388.91),
        -177.6,
        Vec3::new(-11_482.12, -1750.0, 118_739.49),
        Vec3::new(-11_416.258, -1100.0, 117_388.91),
        true,
        None,
        "sh2_424_ps09_fl_on",
    );
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/ps/ps09.map",
        "ps09",
        "PS",
        9,
        Vec3::new(-11_416.258, 0.0, 117_388.91),
        -177.6,
        Vec3::new(-11_482.12, -1750.0, 118_739.49),
        Vec3::new(-11_416.258, -1100.0, 117_388.91),
        false,
        None,
        "sh2_424_ps09_fl_off",
    );
    // Note 37: `hp137` Brookhaven Roof (James + Maria)
    render_gameplay_case(
        &ctx,
        &resolver.data_dir,
        "bg/hp/hp137.map",
        "hp137",
        "HP",
        137,
        Vec3::new(16_400.0, 0.0, -23_150.0),
        180.0,
        Vec3::new(16_946.883, -1137.5, -24_917.3),
        Vec3::new(16_500.0, -1050.0, -23_600.0),
        false,
        Some(Vec3::new(16_600.0, 0.0, -23_800.0)),
        "sh2_424_hp137_fl_off",
    );
    // Foggy outdoor close-up (`ob01`, Observation Deck): verifies Pass 2b
    // `TransparentSortedFogged` / `TransparentSortedFoggedFringe` keeps close-up hair dark and
    // preserves distant fog without unfogged holes behind translucent hair cards (`SH2-424`).
    render_ob01_hair_fog_proof(&ctx, &resolver.data_dir);
}

fn render_ob01_hair_fog_proof(ctx: &RenderContext, data_dir: &std::path::Path) {
    let Some((james_gpu, james_bgs, james_mdl, james_anm)) = load_chr_asset(
        ctx,
        data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    ) else {
        panic!("hhh_jms.mdl / jms_basic1.anm missing for ob01 fog proof");
    };
    let player_pos = Vec3::new(2_925.87, 431.67, -867.89);
    let james_skin = skin_static_actor_at(&james_mdl, &james_anm, 1.0, player_pos, 0.0);
    let cam_eye = player_pos + Vec3::new(0.0, -880.0, -520.0);
    let cam_target = player_pos + Vec3::new(0.0, -840.0, 0.0);
    let env = sh2_core::lighting::lookup_draw_env("OB", 1).expect("OB[0] ob01 DrawEnvData");
    for enhanced in [false, true] {
        let profile = if enhanced {
            sh2_core::config::LightingProfile::EnhancedEdition
        } else {
            sh2_core::config::LightingProfile::Ps2Authentic
        };
        let quality = if enhanced {
            sh2_core::config::WorldTextureQuality::Ai4kMaster
        } else {
            sh2_core::config::WorldTextureQuality::OriginalPs2
        };
        let map =
            load_map_for_quality_from_roots_with_fixes("bg/ob/ob01.map", "ob01", quality, enhanced)
                .expect("load ob01.map");
        let map_assets = MapTierAssets::from_map(ctx, map);
        let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 40_000.0);
        ctx.update_camera(proj * view, inv_proj, cam_eye);

        let dir0 = Vec3::from_array(env.directional_lights[0].direction).normalize_or(Vec3::Y);
        let col0 = env.effective_directional_light_color(0);
        let mut spot = SpotlightUniforms {
            position: [
                player_pos.x - dir0.x * 50_000.0,
                player_pos.y - dir0.y * 50_000.0,
                player_pos.z - dir0.z * 50_000.0,
                0.0,
            ],
            direction_inner: [dir0.x, dir0.y, dir0.z, -1.0],
            color_outer: [col0[0], col0[1], col0[2], -1.0],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        };
        spot.set_primary_spot_prescaled_2x(false);
        spot.set_draw_env_constants(env, 0.0, 0.0, false, profile);
        ctx.update_gameplay_character_light_pool(None);
        ctx.update_jms_gun_light(sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
        ctx.update_spotlight(&spot);
        ctx.update_clustered_lights(&[]);
        ctx.update_shadow_volumes(&[], &[], 0.5);
        ctx.set_room_clear_color(
            true,
            Some(env.effective_clear_color_rgba(false, false, false)),
        );
        configure_proof_mode(ctx, enhanced);
        upload_room_fog(ctx, "ob01", cam_eye.y, player_pos.y, enhanced);

        let skel_items: [SkeletalDrawItem<'_>; 1] = [(&james_gpu, &james_skin, Some(&james_bgs))];
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &skel_items,
        );
        let rgba = readback_ldr(ctx, "ob01_hair_fog");
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        let hair_luma = mean_luma_rect(&rgba, PROOF_W, [295, 130, 345, 200]);
        let fog_luma = mean_luma_rect(&rgba, PROOF_W, [235, 130, 285, 185]);
        eprintln!(
            "[SH2-424] sh2_424_ob01_hair_fog_{tag}: hair={hair_luma:.2} bg_fog={fog_luma:.2}"
        );
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("sh2_424_ob01_hair_fog_{tag}.png"),
            &rgba,
            PROOF_W,
            PROOF_H,
        );
        assert!(
            fog_luma > hair_luma + 10.0,
            "ob01_{tag} foggy close-up must keep close hair darker than distant fog (hair={hair_luma:.2}, fog={fog_luma:.2})"
        );
    }
}
